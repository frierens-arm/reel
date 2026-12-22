//! mpv control over its JSON IPC socket. Reel starts mpv as a child process,
//! so a broken decoder or GPU can never take down the browser UI.

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playback {
    pub active: bool,
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    pub title: String,
    pub path: String,
    pub eof: bool,
    pub error: String,
    pub chapters: Vec<(f64, String)>,
}

#[derive(Clone, Debug)]
pub struct VideoOptions {
    pub software: bool,
    pub start_secs: f64,
    pub subtitle_font: String,
    pub subtitle_size: u32,
    pub subtitle_color: String,
    pub subtitle_outline: u32,
    pub audio_language: String,
    pub subtitle_language: String,
    pub skip_script: Option<PathBuf>,
}

impl Default for VideoOptions {
    fn default() -> Self {
        VideoOptions {
            software: false,
            start_secs: 0.0,
            subtitle_font: "Sans".into(),
            subtitle_size: 44,
            subtitle_color: "#FFFFFFFF".into(),
            subtitle_outline: 2,
            audio_language: String::new(),
            subtitle_language: String::new(),
            skip_script: None,
        }
    }
}

pub struct Player {
    child: Arc<Mutex<Option<Child>>>,
    stream: Arc<Mutex<Option<UnixStream>>>,
    pub playback: Arc<Mutex<Playback>>,
    pub socket: PathBuf,
    pub software: bool,
    stop: Arc<AtomicBool>,
}

impl Player {
    pub fn start(options: &VideoOptions) -> Result<Player, String> {
        // The IPC socket needs a filesystem that can create Unix sockets. The
        // live state partition is FAT, which cannot, so use the session runtime
        // directory (tmpfs) and fall back to the temp directory.
        let socket_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let socket = socket_dir.join(format!("mpv-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);

        let mut cmd = Command::new("mpv");
        cmd.arg("--no-config")
            .arg("--idle=yes")
            .arg("--force-window=yes")
            .arg("--terminal=no")
            .arg("--really-quiet")
            // mpv 0.42 takes --input-ipc-server=PATH in one argument and
            // rejects "--no-input-default-bindings=no" as a fatal option.
            .arg("--input-default-bindings=yes")
            .arg(format!("--input-ipc-server={}", socket.display()))
            .arg("--osd-level=1")
            .arg("--osc=yes")
            .arg("--save-position-on-quit=no")
            .arg("--keep-open=no")
            .arg("--no-border")
            .arg("--geometry=+0+0")
            .arg("--autofit=100%x100%")
            .arg("--no-window-dragging")
            .arg(format!("--sub-font={}", options.subtitle_font))
            .arg(format!("--sub-font-size={}", options.subtitle_size))
            .arg(format!("--sub-color={}", options.subtitle_color))
            .arg(format!("--sub-border-size={}", options.subtitle_outline))
            .arg("--sub-border-color=#FF000000")
            .arg("--sub-shadow-offset=0")
            .arg("--sub-bold=no")
            .arg("--volume=85");
        if options.software {
            cmd.arg("--hwdec=no").arg("--vd-lavc-threads=0").arg("--vo=x11");
        } else {
            cmd.arg("--hwdec=vaapi").arg("--vo=gpu");
        }
        if !options.audio_language.is_empty() {
            cmd.arg(format!("--alang={}", options.audio_language));
        }
        if !options.subtitle_language.is_empty() {
            cmd.arg(format!("--slang={}", options.subtitle_language));
        }
        if let Some(script) = &options.skip_script {
            if script.exists() {
                cmd.arg(format!("--script={}", script.display()));
            }
        }
        let controls = PathBuf::from("/usr/share/reel/mpv/reel-controls.lua");
        if controls.exists() {
            cmd.arg(format!("--script={}", controls.display()));
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

        let child = cmd.spawn().map_err(|e| format!("cannot start mpv: {e}"))?;
        let playback = Arc::new(Mutex::new(Playback { active: true, ..Default::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let stream = Arc::new(Mutex::new(None));

        let player = Player {
            child: Arc::new(Mutex::new(Some(child))),
            stream: stream.clone(),
            playback: playback.clone(),
            socket: socket.clone(),
            software: options.software,
            stop: stop.clone(),
        };

        // Connect to the socket and start the reader thread.
        let sock = wait_for_socket(&socket, Duration::from_secs(5))?;
        let reader_stream = sock.try_clone().map_err(|e| e.to_string())?;
        *stream.lock().unwrap() = Some(sock);
        // mpv sends property-change events only for observed properties.
        for (id, name) in [
            (1, "time-pos"),
            (2, "duration"),
            (3, "pause"),
            (4, "media-title"),
            (5, "eof-reached"),
            (6, "chapter-list"),
        ] {
            player.command(json!(["observe_property", id, name]));
        }
        let pb = playback.clone();
        let stop_reader = stop.clone();
        thread::spawn(move || read_events(reader_stream, pb, stop_reader));

        if options.start_secs > 1.0 {
            player.command(json!(["set_property", "start", format!("+{}", options.start_secs as i64)]));
        }
        Ok(player)
    }

    pub fn command(&self, value: Value) {
        if let Ok(mut guard) = self.stream.lock() {
            if let Some(stream) = guard.as_mut() {
                // mpv's JSON IPC takes commands as {"command": [...]} objects.
                let line = command_line(&value);
                let _ = stream.write_all(line.as_bytes());
                let _ = stream.flush();
            }
        }
    }

    pub fn load(&self, path: &str, start: f64) {
        // mpv 0.42 rejects an empty options argument in loadfile.
        if start > 1.0 {
            self.command(json!(["loadfile", path, "replace", format!("start={start:.0}")]));
        } else {
            self.command(json!(["loadfile", path, "replace"]));
        }
        if let Ok(mut p) = self.playback.lock() {
            p.active = true;
            p.path = path.into();
            p.position = start;
            p.error.clear();
            p.eof = false;
        }
    }

    pub fn pause_toggle(&self) {
        self.command(json!(["cycle", "pause"]));
    }

    pub fn seek(&self, seconds: f64) {
        self.command(json!(["seek", seconds, "relative"]));
    }

    pub fn set_property(&self, name: &str, value: Value) {
        self.command(json!(["set_property", name, value]));
    }

    pub fn apply_skip_times(&self, intervals: &[(f64, f64)]) {
        let list: Vec<Value> = intervals
            .iter()
            .map(|(a, b)| json!({"start": a, "end": b}))
            .collect();
        self.set_property("user-data/reel-skips", Value::Array(list));
    }

    pub fn playback(&self) -> Playback {
        self.playback.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// False when mpv exited, for example because the user pressed q.
    pub fn alive(&self) -> bool {
        let mut child = self.child.lock().unwrap();
        match child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.command(json!(["quit"]));
        let mut child = self.child.lock().unwrap();
        if let Some(mut c) = child.take() {
            thread::sleep(Duration::from_millis(150));
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_file(&self.socket);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wait_for_socket(path: &Path, timeout: Duration) -> Result<UnixStream, String> {
    let start = Instant::now();
    loop {
        if let Ok(s) = UnixStream::connect(path) {
            let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
            return Ok(s);
        }
        if start.elapsed() > timeout {
            return Err(format!("mpv did not create its control socket at {}", path.display()));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn read_events(stream: UnixStream, playback: Arc<Mutex<Playback>>, stop: Arc<AtomicBool>) {
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Ok(mut p) = playback.lock() {
            apply_event(&value, &mut p);
        }
    }
}

fn command_line(command: &Value) -> String {
    let mut line = json!({ "command": command }).to_string();
    line.push('\n');
    line
}

/// Apply one mpv JSON IPC event to the shared playback state.
fn apply_event(value: &Value, p: &mut Playback) {
    let event = value.get("event").and_then(|e| e.as_str()).unwrap_or("");
    if event == "end-file" {
        // After eof-reached turns true, mpv unloads the file and sends
        // eof-reached with no data, which would clear the flag before the
        // playback loop sees it. The end-file event is the reliable signal.
        if value.get("reason").and_then(|r| r.as_str()) == Some("eof") {
            p.eof = true;
        }
        return;
    }
    if event != "property-change" {
        return;
    }
    let Some(name) = value.get("name").and_then(|n| n.as_str()) else {
        return;
    };
    let data = value.get("data").cloned().unwrap_or(Value::Null);
    match name {
        "time-pos" => p.position = data.as_f64().unwrap_or(0.0),
        "duration" => p.duration = data.as_f64().unwrap_or(0.0),
        "pause" => p.paused = data.as_bool().unwrap_or(false),
        "media-title" => p.title = data.as_str().unwrap_or_default().to_string(),
        "eof-reached" => {
            if let Some(v) = data.as_bool() {
                p.eof = v;
            }
        }
        "chapter-list" => {
            p.chapters = data
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| {
                            (
                                c.get("time").and_then(|t| t.as_f64()).unwrap_or(0.0),
                                c.get("title").and_then(|t| t.as_str()).unwrap_or_default().to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        _ => {}
    }
}

/// Parse AniSkip's response into (start, end) intervals.
#[derive(Deserialize)]
struct SkipEntry {
    interval: SkipInterval,
}

#[derive(Deserialize)]
struct SkipInterval {
    start_time: f64,
    end_time: f64,
}

pub fn parse_aniskip(body: &str) -> Vec<(f64, f64)> {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };
    let Some(results) = value.get("results").and_then(|r| r.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in results {
        if let Ok(e) = serde_json::from_value::<SkipEntry>(entry.clone()) {
            let (a, b) = (e.interval.start_time, e.interval.end_time);
            if b > a && a >= 0.0 {
                out.push((a, b));
            }
        }
    }
    out
}

/// Find AniSkip timings for one episode. AniSkip needs a MAL id and length.
pub fn fetch_aniskip(mal_id: u64, episode: u32, duration: f64) -> Vec<(f64, f64)> {
    if mal_id == 0 {
        return Vec::new();
    }
    let url = format!(
        "https://api.aniskip.com/v2/skip-times/{mal_id}/{episode}?types=op&types=ed&episodeLength={}",
        duration.max(0.0) as u64
    );
    match crate::http::Request::get(url).timeout(8).send() {
        Ok(r) if r.status == 200 => parse_aniskip(&r.text()),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skip_intervals() {
        let text = r#"{"results":[{"interval":{"start_time":5.0,"end_time":95.0}},{"interval":{"start_time":1330.0,"end_time":1420.0}}]}"#;
        assert_eq!(parse_aniskip(text), vec![(5.0, 95.0), (1330.0, 1420.0)]);
        assert!(parse_aniskip("nope").is_empty());
    }

    #[test]
    fn builds_json_ipc_command_envelope() {
        let line = command_line(&json!(["loadfile", "/media/Test Film.avi", "replace"]));
        assert!(line.ends_with('\n'));
        let parsed: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed["command"][0], "loadfile");
        assert_eq!(parsed["command"][1], "/media/Test Film.avi");
        assert_eq!(parsed["command"][2], "replace");
    }

    #[test]
    fn applies_property_and_end_file_events() {
        let mut p = Playback::default();
        apply_event(&json!({"event":"property-change","name":"duration","data":16.0}), &mut p);
        apply_event(&json!({"event":"property-change","name":"time-pos","data":4.5}), &mut p);
        apply_event(&json!({"event":"property-change","name":"media-title","data":"Film"}), &mut p);
        assert_eq!(p.duration, 16.0);
        assert_eq!(p.position, 4.5);
        assert_eq!(p.title, "Film");
        apply_event(&json!({"event":"property-change","name":"eof-reached","data":true}), &mut p);
        // mpv sends eof-reached with no data when it unloads the file.
        apply_event(&json!({"event":"property-change","name":"eof-reached"}), &mut p);
        assert!(p.eof);
        let mut fresh = Playback::default();
        apply_event(&json!({"event":"end-file","reason":"quit"}), &mut fresh);
        assert!(!fresh.eof);
        apply_event(&json!({"event":"end-file","reason":"eof"}), &mut fresh);
        assert!(fresh.eof);
    }
}
