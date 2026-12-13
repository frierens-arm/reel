//! Torrent streaming into RAM through transmission-daemon.
//!
//! Reel adds a torrent, waits for its metadata, and serves the largest video
//! file over a local HTTP stream. The stream blocks until the contiguous
//! downloaded prefix covers the byte the player wants, so playback starts
//! after the first pieces and keeps reading while the rest arrives.
//!
//! The download folder is `/run/reel/torrents` (tmpfs, RAM). Nothing is
//! written to the USB stick.

use crate::settings::Settings;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const RPC_PORT: u16 = 9091;
const DOWNLOAD_DIR: &str = "/run/reel/torrents";
const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "m2ts", "mts", "flv", "wmv", "mpg", "mpeg",
    "ogv", "3gp", "vob", "divx",
];

static DAEMON: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

/// Stream a magnet, a torrent URL, or a local .torrent file.
/// Returns a localhost URL that can be given to mpv.
pub fn stream(settings: &Settings, uri: &str) -> Result<String, String> {
    let uri = uri.trim();
    if uri.is_empty() {
        return Err("paste a magnet link or a torrent URL first".into());
    }
    let local_torrent = Path::new(uri).is_file();
    if !local_torrent
        && !(uri.starts_with("magnet:?")
            || uri.starts_with("http://")
            || uri.starts_with("https://"))
    {
        return Err("that is not a magnet link, a torrent URL or a .torrent file".into());
    }

    let mut rpc = ensure_daemon(settings)?;
    let (id, _name) = add_torrent(&mut rpc, uri, local_torrent)?;
    set_sequential(&mut rpc, id);

    let deadline = Instant::now() + Duration::from_secs(90);
    let info = loop {
        let value = torrent_info(&mut rpc, id)?;
        let files = value.get("files").and_then(|f| f.as_array());
        let has_pieces = text(&value, &["pieces"])
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let piece_size = number(&value, &["piece_size", "pieceSize"]).unwrap_or(0.0);
        if files.map(|f| !f.is_empty()).unwrap_or(false) && has_pieces && piece_size > 0.0 {
            break value;
        }
        let err = number(&value, &["error"]).unwrap_or(0.0) as i64;
        if err != 0 {
            let reason = text(&value, &["error_string", "errorString"]).unwrap_or("unknown error");
            return Err(format!("torrent error: {reason}"));
        }
        if Instant::now() > deadline {
            return Err("timed out waiting for the torrent metadata".into());
        }
        thread::sleep(Duration::from_millis(500));
    };

    let files = info
        .get("files")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    let mut file_offset = 0u64;
    let mut best_video: Option<(usize, u64, String, u64)> = None;
    let mut best_any: Option<(usize, u64, String, u64)> = None;
    for (index, file) in files.iter().enumerate() {
        let length = file.get("length").and_then(|l| l.as_u64()).unwrap_or(0);
        let name = file.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if !name.is_empty() && length > 0 {
            let is_video = Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
                .unwrap_or(false);
            if best_any.as_ref().map(|b| length > b.1).unwrap_or(true) {
                best_any = Some((index, length, name.to_string(), file_offset));
            }
            if is_video && best_video.as_ref().map(|b| length > b.1).unwrap_or(true) {
                best_video = Some((index, length, name.to_string(), file_offset));
            }
        }
        file_offset += length;
    }
    let Some((index, file_length, file_name, offset)) = best_video.or(best_any) else {
        return Err("the torrent has no playable video file".into());
    };

    let dir = text(&info, &["download_dir", "downloadDir"])
        .unwrap_or(DOWNLOAD_DIR)
        .to_string();
    let path = safe_path(&dir, &file_name)?;
    let piece_size = number(&info, &["piece_size", "pieceSize"]).unwrap_or(0.0) as u64;
    if piece_size == 0 {
        return Err("the torrent has no piece size".into());
    }

    let source = Arc::new(Source {
        id,
        file_length,
        file_offset: offset,
        piece_size,
        path,
    });
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("cannot open the stream port: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let source_for_thread = source.clone();
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let source = source_for_thread.clone();
            thread::spawn(move || {
                let _ = handle_client(client, source);
            });
        }
    });

    Ok(format!("http://127.0.0.1:{port}/stream/{id}/{index}"))
}

struct Source {
    id: i64,
    file_length: u64,
    file_offset: u64,
    piece_size: u64,
    path: PathBuf,
}

fn safe_path(dir: &str, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() {
        return Err("torrent file has no name".into());
    }
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return Err("torrent file name is not safe".into());
        }
    }
    Ok(Path::new(dir).join(name))
}

fn text<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(|v| v.as_str()))
}

fn number(value: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(|v| v.as_f64()))
}

fn set_sequential(rpc: &mut Rpc, id: i64) {
    // Transmission 4.1 renamed several RPC fields to snake_case. Try both.
    if rpc
        .call(
            "torrent-set",
            json!({"ids": [id], "sequential_download": true}),
        )
        .is_err()
    {
        let _ = rpc.call(
            "torrent-set",
            json!({"ids": [id], "sequentialDownload": true}),
        );
    }
}

fn ensure_daemon(_settings: &Settings) -> Result<Rpc, String> {
    let mut rpc = Rpc::new(RPC_PORT);
    if rpc.call("session-get", json!({})).is_ok() {
        return Ok(rpc);
    }
    let download = PathBuf::from(DOWNLOAD_DIR);
    fs::create_dir_all(&download)
        .map_err(|e| format!("cannot create the RAM download folder: {e}"))?;
    // Keep the daemon's own metadata in RAM too: no torrent bookkeeping on
    // the USB stick.
    let state = PathBuf::from("/run/reel/transmission");
    fs::create_dir_all(&state)
        .map_err(|e| format!("cannot create the transmission folder: {e}"))?;
    let config = state.join("settings.json");
    if !config.exists() {
        let settings_json = json!({
            "rpc-enabled": true,
            "rpc-bind-address": "127.0.0.1",
            "rpc-port": RPC_PORT,
            "rpc-authentication-required": false,
            "rpc-whitelist-enabled": false,
            "rpc-host-whitelist-enabled": false,
            "download-dir": DOWNLOAD_DIR,
            "incomplete-dir-enabled": false,
            "port-forwarding-enabled": false,
            "peer-port": 51413,
            "start-added-torrents": true,
            "ratio-limit-enabled": false,
            "speed-limit-down-enabled": false,
            "speed-limit-up-enabled": false,
            "trash-original-torrent-files": true
        });
        fs::write(
            &config,
            serde_json::to_vec_pretty(&settings_json).unwrap_or_default(),
        )
        .map_err(|e| format!("cannot write the transmission config: {e}"))?;
    }

    let mut command = Command::new("transmission-daemon");
    command
        .arg("-g")
        .arg(&state)
        .arg("-f")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command
        .spawn()
        .map_err(|e| format!("transmission-daemon is not installed or cannot start: {e}"))?;
    let slot = DAEMON.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        if let Some(mut old) = guard.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        *guard = Some(child);
    }

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        rpc.session = None;
        if rpc.call("session-get", json!({})).is_ok() {
            return Ok(rpc);
        }
        if Instant::now() > deadline {
            return Err("transmission-daemon did not answer on 127.0.0.1:9091".into());
        }
        thread::sleep(Duration::from_millis(400));
    }
}

fn add_torrent(rpc: &mut Rpc, uri: &str, local: bool) -> Result<(i64, String), String> {
    let mut args = json!({"paused": false, "download-dir": DOWNLOAD_DIR});
    if local {
        let bytes = fs::read(uri).map_err(|e| format!("cannot read the torrent file: {e}"))?;
        args["metainfo"] = Value::String(base64(&bytes));
    } else {
        args["filename"] = Value::String(uri.to_string());
    }
    let reply = match rpc.call("torrent-add", args.clone()) {
        Ok(reply) => reply,
        Err(_) => {
            // Older releases use download_dir in requests.
            if let Some(obj) = args.as_object_mut() {
                if let Some(dir) = obj.remove("download-dir") {
                    obj.insert("download_dir".into(), dir);
                }
            }
            rpc.call("torrent-add", args)?
        }
    };
    let added = reply
        .get("arguments")
        .and_then(|a| {
            a.get("torrent-added")
                .or_else(|| a.get("torrent_added"))
                .or_else(|| a.get("torrent-duplicate"))
                .or_else(|| a.get("torrent_duplicate"))
        })
        .cloned()
        .ok_or_else(|| "transmission did not add the torrent".to_string())?;
    let id = added
        .get("id")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "transmission returned no torrent id".to_string())?;
    let name = added
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok((id, name))
}

fn torrent_info(rpc: &mut Rpc, id: i64) -> Result<Value, String> {
    let snake = json!([
        "id",
        "name",
        "piece_size",
        "piece_count",
        "pieces",
        "files",
        "download_dir",
        "status",
        "percent_done",
        "error",
        "error_string"
    ]);
    let camel = json!([
        "id",
        "name",
        "pieceSize",
        "pieceCount",
        "pieces",
        "files",
        "downloadDir",
        "status",
        "percentDone",
        "error",
        "errorString"
    ]);
    let mut last = String::new();
    for fields in [snake, camel] {
        match rpc.call("torrent-get", json!({"ids": [id], "fields": fields})) {
            Ok(reply) => {
                let torrent = reply
                    .get("arguments")
                    .and_then(|a| a.get("torrents"))
                    .and_then(|t| t.get(0))
                    .cloned();
                if let Some(torrent) = torrent {
                    return Ok(torrent);
                }
                last = "transmission returned no torrent".into();
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn availability(rpc: &mut Rpc, id: i64) -> Result<(Vec<u8>, u64, i64), String> {
    let snake = json!(["pieces", "piece_size", "error"]);
    let camel = json!(["pieces", "pieceSize", "error"]);
    let mut last = String::new();
    for fields in [snake, camel] {
        match rpc.call("torrent-get", json!({"ids": [id], "fields": fields})) {
            Ok(reply) => {
                let torrent = match reply
                    .get("arguments")
                    .and_then(|a| a.get("torrents"))
                    .and_then(|t| t.get(0))
                {
                    Some(t) => t,
                    None => continue,
                };
                let bits = torrent
                    .get("pieces")
                    .and_then(|p| p.as_str())
                    .map(decode_base64)
                    .unwrap_or_default();
                let piece_size =
                    number(torrent, &["piece_size", "pieceSize"]).unwrap_or(0.0) as u64;
                let error = number(torrent, &["error"]).unwrap_or(0.0) as i64;
                return Ok((bits.clone(), piece_size, error));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

struct Rpc {
    port: u16,
    session: Option<String>,
}

impl Rpc {
    fn new(port: u16) -> Rpc {
        Rpc {
            port,
            session: None,
        }
    }

    fn call(&mut self, method: &str, arguments: Value) -> Result<Value, String> {
        let payload = json!({"method": method, "arguments": arguments, "tag": 1}).to_string();
        let mut last = String::new();
        for _ in 0..2 {
            let (code, session, body) = http_post(self.port, &payload, self.session.as_deref())?;
            if code == 409 {
                if let Some(session) = session {
                    self.session = Some(session);
                    continue;
                }
                return Err("transmission refused the request without a session id".into());
            }
            if code != 200 {
                return Err(format!("transmission RPC returned HTTP {code}"));
            }
            let value: Value =
                serde_json::from_str(&body).map_err(|e| format!("bad transmission reply: {e}"))?;
            if value.get("result").and_then(|r| r.as_str()) != Some("success") {
                let reason = value
                    .get("result")
                    .and_then(|r| r.as_str())
                    .unwrap_or("unknown error");
                last = format!("transmission: {reason}");
                if reason.contains("session") {
                    continue;
                }
                return Err(last);
            }
            return Ok(value);
        }
        Err(if last.is_empty() {
            "transmission session failed".into()
        } else {
            last
        })
    }
}

fn http_post(
    port: u16,
    body: &str,
    session: Option<&str>,
) -> Result<(u16, Option<String>, String), String> {
    let address: SocketAddr = format!("127.0.0.1:{port}")
        .parse()
        .map_err(|_| "bad RPC address")?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(4))
        .map_err(|e| format!("cannot reach transmission-daemon: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(8))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(8))).ok();
    let mut request = format!(
        "POST /transmission/rpc HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(session) = session {
        request.push_str(&format!("X-Transmission-Session-Id: {session}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let split =
        find_bytes(&raw, b"\r\n\r\n").ok_or_else(|| "bad transmission response".to_string())?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| "bad transmission status".to_string())?;
    let mut session = None;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("x-transmission-session-id") {
                session = Some(value.trim().to_string());
            }
        }
    }
    Ok((
        status,
        session,
        String::from_utf8_lossy(&raw[split + 4..]).into_owned(),
    ))
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn handle_client(mut client: TcpStream, source: Arc<Source>) -> Result<(), String> {
    client.set_read_timeout(Some(Duration::from_secs(10))).ok();
    client.set_write_timeout(Some(Duration::from_secs(30))).ok();
    let mut request = Vec::new();
    let mut buf = [0u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        if request.len() > 16 * 1024 {
            return Err("request too large".into());
        }
        let n = client.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        request.extend_from_slice(&buf[..n]);
    }
    let head = String::from_utf8_lossy(&request);
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let mut range = None;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
    if method != "GET" && method != "HEAD" {
        let _ = client.write_all(
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return Ok(());
    }
    let length = source.file_length;
    if length == 0 {
        let _ = client
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return Ok(());
    }
    let requested = match parse_range(range.as_deref(), length) {
        Ok(r) => r,
        Err(_) => {
            let _ = client.write_all(
                format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{length}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
            );
            return Ok(());
        }
    };
    let (start, end) = requested.unwrap_or((0, length - 1));
    if start > end || end >= length {
        let _ = client.write_all(
            b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return Ok(());
    }
    let status_line = if requested.is_some() {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let content_type = content_type_for(&source.path);
    let mut headers = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n",
        end - start + 1
    );
    if requested.is_some() {
        headers.push_str(&format!("Content-Range: bytes {start}-{end}/{length}\r\n"));
    }
    headers.push_str("\r\n");
    client
        .write_all(headers.as_bytes())
        .map_err(|e| e.to_string())?;
    if method == "HEAD" {
        return Ok(());
    }

    let mut rpc = Rpc::new(RPC_PORT);
    let mut file: Option<File> = None;
    let mut pos = start;
    let mut last_progress = Instant::now();
    let mut best_available = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    while pos <= end {
        if file.is_none() {
            match File::open(&source.path) {
                Ok(f) => file = Some(f),
                Err(_) => {
                    if last_progress.elapsed() > Duration::from_secs(120) {
                        return Err("torrent file never appeared in RAM".into());
                    }
                    thread::sleep(Duration::from_millis(300));
                    continue;
                }
            }
        }
        let want = (end + 1 - pos).min(buf.len() as u64);
        let available = wait_for_prefix(&mut rpc, &source, pos + want, &mut best_available)?;
        if available < pos + want {
            // The helper only returns when enough is available or on a timeout.
            return Err("torrent stream stalled".into());
        }
        let f = file.as_mut().unwrap();
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        let n = f
            .read(&mut buf[..want as usize])
            .map_err(|e| e.to_string())?;
        if n == 0 {
            if last_progress.elapsed() > Duration::from_secs(120) {
                return Err("torrent file is empty for 120 seconds".into());
            }
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        client.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        pos += n as u64;
        last_progress = Instant::now();
    }
    Ok(())
}

fn wait_for_prefix(
    rpc: &mut Rpc,
    source: &Source,
    needed: u64,
    best: &mut u64,
) -> Result<u64, String> {
    let mut idle = Instant::now();
    loop {
        let (bits, piece_size, error) = availability(rpc, source.id)?;
        if error != 0 {
            return Err(format!("torrent stopped with error {error}"));
        }
        let size = if piece_size == 0 {
            source.piece_size
        } else {
            piece_size
        };
        let available = contiguous_file_bytes(source.file_offset, source.file_length, size, &bits);
        if available > *best {
            *best = available;
            idle = Instant::now();
        }
        if available >= needed {
            return Ok(available);
        }
        if idle.elapsed() > Duration::from_secs(120) {
            return Err("no torrent data arrived for 120 seconds".into());
        }
        thread::sleep(Duration::from_millis(400));
    }
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("mkv") => "video/x-matroska",
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        Some("ts") | Some("m2ts") | Some("mts") => "video/mp2t",
        _ => "application/octet-stream",
    }
}

fn parse_range(header: Option<&str>, length: u64) -> Result<Option<(u64, u64)>, String> {
    if length == 0 {
        return Err("empty file".into());
    }
    let Some(header) = header else {
        return Ok(None);
    };
    let value = header.trim();
    let Some(rest) = value.strip_prefix("bytes=") else {
        return Err("unsupported range unit".into());
    };
    if rest.contains(',') {
        return Err("multiple ranges are not supported".into());
    }
    let (start_text, end_text) = rest
        .split_once('-')
        .ok_or_else(|| "bad range".to_string())?;
    if start_text.is_empty() {
        let suffix: u64 = end_text
            .trim()
            .parse()
            .map_err(|_| "bad suffix range".to_string())?;
        if suffix == 0 {
            return Err("empty suffix range".into());
        }
        let start = length.saturating_sub(suffix);
        return Ok(Some((start, length - 1)));
    }
    let start: u64 = start_text
        .trim()
        .parse()
        .map_err(|_| "bad range start".to_string())?;
    if start >= length {
        return Err("range starts after the file".into());
    }
    let end = if end_text.trim().is_empty() {
        length - 1
    } else {
        let end: u64 = end_text
            .trim()
            .parse()
            .map_err(|_| "bad range end".to_string())?;
        if end < start {
            return Err("range ends before it starts".into());
        }
        end.min(length - 1)
    };
    Ok(Some((start, end)))
}

fn piece_available(bits: &[u8], piece: u64) -> bool {
    let byte = (piece / 8) as usize;
    match bits.get(byte) {
        Some(value) => value & (0x80 >> (piece % 8)) != 0,
        None => false,
    }
}

/// Bytes from the start of one file that are backed by a contiguous run of
/// completed pieces. The first piece may begin before the file.
fn contiguous_file_bytes(file_offset: u64, file_length: u64, piece_size: u64, bits: &[u8]) -> u64 {
    if file_length == 0 || piece_size == 0 {
        return 0;
    }
    let start_piece = file_offset / piece_size;
    let end_piece = (file_offset + file_length - 1) / piece_size;
    let mut piece = start_piece;
    while piece <= end_piece && piece_available(bits, piece) {
        piece += 1;
    }
    if piece == start_piece {
        return 0;
    }
    let covered_end = (piece * piece_size).min(file_offset + file_length);
    covered_end.saturating_sub(file_offset)
}

fn decode_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return Vec::new(),
        } as u32;
        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitfield_prefix_counts_only_contiguous_pieces() {
        // Eight pieces. File starts in piece 1, length covers pieces 1..3.
        let bits = [0b0100_0000];
        assert_eq!(contiguous_file_bytes(100, 300, 100, &bits), 100);
        let bits = [0b0111_0000];
        assert_eq!(contiguous_file_bytes(100, 300, 100, &bits), 300);
        let bits = [0b1111_1111];
        assert_eq!(contiguous_file_bytes(0, 300, 100, &bits), 300);
        let bits = [0b0100_0000];
        assert_eq!(contiguous_file_bytes(0, 300, 100, &bits), 0);
        assert_eq!(contiguous_file_bytes(0, 0, 100, &bits), 0);
        assert_eq!(contiguous_file_bytes(0, 10, 0, &bits), 0);
    }

    #[test]
    fn bitfield_order_is_msb_first() {
        assert!(piece_available(&[0b1000_0000], 0));
        assert!(!piece_available(&[0b1000_0000], 1));
        assert!(piece_available(&[0b0000_0001], 7));
        assert!(!piece_available(&[], 0));
    }

    #[test]
    fn ranges_parse_and_clamp() {
        assert_eq!(parse_range(None, 100).unwrap(), None);
        assert_eq!(parse_range(Some("bytes=0-9"), 100).unwrap(), Some((0, 9)));
        assert_eq!(parse_range(Some("bytes=10-"), 100).unwrap(), Some((10, 99)));
        assert_eq!(
            parse_range(Some("bytes=90-500"), 100).unwrap(),
            Some((90, 99))
        );
        assert_eq!(parse_range(Some("bytes=-10"), 100).unwrap(), Some((90, 99)));
        assert!(parse_range(Some("bytes=100-"), 100).is_err());
        assert!(parse_range(Some("bytes=0-1,3-4"), 100).is_err());
        assert!(parse_range(Some("items=0-1"), 100).is_err());
    }

    #[test]
    fn base64_round_trip() {
        assert_eq!(base64(b"reel"), "cmVlbA==");
        assert_eq!(decode_base64("cmVlbA=="), b"reel");
        assert_eq!(decode_base64("AAEC"), vec![0, 1, 2]);
    }

    #[test]
    fn safe_paths_reject_traversal() {
        assert!(safe_path("/run/reel/torrents", "Show/S01E01.mkv").is_ok());
        assert!(safe_path("/run/reel/torrents", "../etc/passwd").is_err());
        assert!(safe_path("/run/reel/torrents", "/etc/passwd").is_err());
    }
}
