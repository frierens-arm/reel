//! Extension store. Extensions are separate processes: the UI only sends
//! JSON over a pipe to `reel-ext-host`. Nothing from an extension is loaded
//! into the player process.
//!
//! Reel ships no content sources. The bundled list contains two small,
//! harmless utilities; community entries come from an index URL that the
//! user supplies. A community entry must carry a SHA-256 and is extracted
//! only after the archive is checked for absolute paths and `..` segments.

use crate::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MAX_INDEX_BYTES: usize = 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_INDEX_ENTRIES: usize = 500;
const INVOKE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub version: String,
    /// "bundled" or "community"
    pub source: String,
    pub enabled: bool,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct IndexEntry {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    permissions: Vec<String>,
    url: String,
    sha256: String,
}

pub fn bundled_dir() -> PathBuf {
    PathBuf::from(std::env::var("REEL_EXTENSIONS_DIR").unwrap_or_else(|_| "/usr/share/reel/extensions".into()))
}

fn cached_index_path() -> PathBuf {
    settings::state_dir().join("store-index.json")
}

fn installed_dir(id: &str) -> PathBuf {
    settings::state_dir().join("extensions").join(id)
}

/// An id is the only user-supplied value that becomes a directory name.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .chars()
            .next()
            .map(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .unwrap_or(false)
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Bundled curated extensions plus anything from the cached community index.
pub fn listed(settings: &Settings) -> Vec<Extension> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(bundled_dir()) {
        let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            if let Some(ext) = read_extension(&dir, "bundled", settings) {
                out.push(ext);
            }
        }
    }
    if let Ok(text) = fs::read_to_string(cached_index_path()) {
        if let Ok(index) = serde_json::from_str::<Value>(&text) {
            if let Ok(entries) = parse_index(&index) {
                for item in entries {
                    if out.iter().any(|e| e.id == item.id) {
                        continue;
                    }
                    let installed = installed_dir(&item.id);
                    let from_disk = read_extension(&installed, "community", settings);
                    if let Some(ext) = from_disk {
                        out.push(ext);
                    } else {
                        out.push(Extension {
                            enabled: settings.enabled_extensions.iter().any(|e| e == &item.id),
                            id: item.id,
                            name: item.name,
                            description: item.description,
                            category: if item.category.is_empty() { "community".into() } else { item.category },
                            version: if item.version.is_empty() { "0".into() } else { item.version },
                            source: "community".into(),
                            path: installed.display().to_string(),
                        });
                    }
                }
            }
        }
    }
    out
}

fn read_extension(dir: &Path, source: &str, settings: &Settings) -> Option<Extension> {
    let text = fs::read_to_string(dir.join("extension.json")).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    let id = json.get("id")?.as_str()?.to_string();
    if !valid_id(&id) {
        return None;
    }
    Some(Extension {
        enabled: settings.enabled_extensions.iter().any(|e| e == &id),
        id,
        name: json.get("name").and_then(|v| v.as_str()).unwrap_or("Extension").to_string(),
        description: json.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        category: json.get("category").and_then(|v| v.as_str()).unwrap_or("general").to_string(),
        version: json.get("version").and_then(|v| v.as_str()).unwrap_or("0").to_string(),
        source: source.into(),
        path: dir.display().to_string(),
    })
}

fn is_loopback_authority(authority: &str) -> bool {
    let host = authority.split(':').next().unwrap_or("");
    let port = authority.split_once(':').map(|(_, p)| p).unwrap_or("");
    let port_ok = port.is_empty() || port.chars().all(|c| c.is_ascii_digit());
    port_ok && (host == "127.0.0.1" || host == "localhost")
}

fn allowed_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    if let Some(rest) = url.strip_prefix("https://") {
        return !rest.is_empty() && (rest.contains('.') || rest.starts_with("localhost"));
    }
    // A local test server may use plain HTTP. Nothing else may.
    if let Some(rest) = url.strip_prefix("http://") {
        let authority = rest.split('/').next().unwrap_or("");
        return is_loopback_authority(authority);
    }
    false
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_entry(entry: &IndexEntry) -> bool {
    valid_id(&entry.id)
        && !entry.name.trim().is_empty()
        && entry.name.len() <= 120
        && entry.description.len() <= 500
        && entry.category.len() <= 40
        && entry.version.len() <= 40
        && entry.permissions.len() <= 16
        && entry.permissions.iter().all(|p| p.len() <= 64)
        && allowed_url(&entry.url)
        && valid_sha256(&entry.sha256)
}

/// Parse and validate an index. Bad entries are skipped; an index with no
/// valid entries is an error. Ids must be unique.
fn parse_index(value: &Value) -> Result<Vec<IndexEntry>, String> {
    let version = value.get("version").and_then(|v| v.as_u64()).ok_or("index has no version")?;
    if version != 1 {
        return Err(format!("unsupported index version {version}"));
    }
    let list = value
        .get("extensions")
        .and_then(|v| v.as_array())
        .ok_or("index has no extensions list")?;
    if list.len() > MAX_INDEX_ENTRIES {
        return Err("index has too many extensions".into());
    }
    let mut out: Vec<IndexEntry> = Vec::new();
    for item in list {
        let Ok(entry) = serde_json::from_value::<IndexEntry>(item.clone()) else {
            continue;
        };
        if !valid_entry(&entry) || out.iter().any(|e| e.id == entry.id) {
            continue;
        }
        out.push(entry);
    }
    if out.is_empty() && !list.is_empty() {
        return Err("index has no valid extensions".into());
    }
    Ok(out)
}

fn bundled_count() -> usize {
    let Ok(entries) = fs::read_dir(bundled_dir()) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.path().join("extension.json").is_file())
        .filter(|e| {
            read_extension(&e.path(), "bundled", &Settings::default())
                .map(|ext| valid_id(&ext.id))
                .unwrap_or(false)
        })
        .count()
}

/// Refresh the community index. An empty URL keeps the bundled list only and
/// makes no network request.
pub fn refresh(settings: &Settings) -> Result<usize, String> {
    let url = settings.store_index_url.trim();
    if url.is_empty() {
        // Keep only the curated, bundled list. A stale community index must
        // not survive after the user clears the URL.
        let _ = fs::remove_file(cached_index_path());
        return Ok(bundled_count());
    }
    if !allowed_url(url) {
        return Err("the store index must use https://".into());
    }
    let response = crate::http::Request::get(url).timeout(15).send()?;
    if !(200..300).contains(&response.status) {
        return Err(format!("the index server returned HTTP {}", response.status));
    }
    if response.body.len() > MAX_INDEX_BYTES {
        return Err("the index is too large".into());
    }
    let value: Value = response.json()?;
    let entries = parse_index(&value)?;
    let normalized = json!({
        "version": 1,
        "extensions": entries.iter().map(|e| json!({
            "id": e.id,
            "name": e.name,
            "description": e.description,
            "category": e.category,
            "version": e.version,
            "permissions": e.permissions,
            "url": e.url,
            "sha256": e.sha256,
        })).collect::<Vec<_>>(),
    });
    let dir = settings::ensure_state_dir().map_err(|e| format!("cannot write the store index: {e}"))?;
    let path = dir.join("store-index.json");
    let tmp = dir.join("store-index.json.tmp");
    let text = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| format!("cannot write the store index: {e}"))?;
    settings::restrict(&tmp, 0o600).map_err(|e| format!("cannot set index permissions: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("cannot save the store index: {e}"))?;
    Ok(entries.len())
}

fn cached_entry(id: &str) -> Option<IndexEntry> {
    let text = fs::read_to_string(cached_index_path()).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    parse_index(&value).ok()?.into_iter().find(|e| e.id == id)
}

fn safe_archive_names(listing: &str) -> Result<(), String> {
    let mut count = 0usize;
    for line in listing.lines() {
        let name = line.trim_end_matches('\r');
        if name.is_empty() {
            continue;
        }
        count += 1;
        if count > 20_000 {
            return Err("extension archive has too many entries".into());
        }
        if name.starts_with('/') || name.starts_with('\\') || name.contains('\0') {
            return Err("extension archive has an absolute path".into());
        }
        if name.split('/').any(|part| part == "..") {
            return Err("extension archive has a path traversal entry".into());
        }
    }
    Ok(())
}

fn safe_archive_types(listing: &str) -> Result<(), String> {
    for line in listing.lines() {
        let Some(first) = line.chars().next() else { continue };
        match first {
            // Regular files and directories only. Links could point anywhere.
            '-' | 'd' => {}
            'l' | 'h' => return Err("extension archive contains a link".into()),
            _ => return Err("extension archive contains a special file".into()),
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("cannot read the download: {e}"))?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("cannot read the download: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn run_tar(path: &Path, verbose: bool) -> Result<String, String> {
    let mut cmd = Command::new("tar");
    cmd.arg(if verbose { "-tvzf" } else { "-tzf" }).arg(path);
    let out = cmd.output().map_err(|e| format!("cannot run tar: {e}"))?;
    if !out.status.success() {
        return Err("extension archive is not a valid .tar.gz".into());
    }
    if out.stdout.len() > 2 * 1024 * 1024 {
        return Err("extension archive listing is too large".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Install one extension from the cached index into the state folder.
/// The archive is checked before anything is extracted.
pub fn install(_settings: &mut Settings, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("extension id is not valid".into());
    }
    if installed_dir(id).join("extension.json").is_file() {
        return Ok(());
    }
    let entry = cached_entry(id).ok_or_else(|| format!("extension {id} is not in the cached index"))?;
    let dir = settings::ensure_state_dir().map_err(|e| format!("cannot create the state folder: {e}"))?;
    let archive = dir.join(format!(".reel-ext-{id}.tar.gz"));
    let temp = dir.join(format!(".reel-ext-{id}-{}.tmp", std::process::id()));
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&temp);

    let result = (|| -> Result<(), String> {
        let out = Command::new("curl")
            .args(["-fsSL", "--max-redirs", "5", "--max-filesize", "67108864", "-m", "60", "-o"])
            .arg(&archive)
            .arg(&entry.url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("cannot start the download: {e}"))?;
        if !out.status.success() {
            let reason = String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("download failed").to_string();
            return Err(format!("cannot download the extension: {reason}"));
        }
        let size = fs::metadata(&archive).map_err(|e| e.to_string())?.len();
        if size == 0 || size > MAX_ARCHIVE_BYTES {
            return Err("extension download has an unexpected size".into());
        }
        let digest = sha256_file(&archive)?;
        if !digest.eq_ignore_ascii_case(&entry.sha256) {
            return Err("extension checksum does not match the index".into());
        }
        safe_archive_names(&run_tar(&archive, false)?)?;
        safe_archive_types(&run_tar(&archive, true)?)?;

        fs::create_dir_all(&temp).map_err(|e| format!("cannot create a temporary folder: {e}"))?;
        let out = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive)
            .arg("-C")
            .arg(&temp)
            .args(["--no-same-owner", "--no-same-permissions"])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot extract the extension: {e}"))?;
        if !out.status.success() {
            return Err("cannot extract the extension archive".into());
        }

        // Accept either a flat archive or one wrapping folder.
        let mut root = None;
        if temp.join("extension.json").is_file() {
            root = Some(temp.clone());
        } else {
            for item in fs::read_dir(&temp).map_err(|e| e.to_string())?.flatten() {
                if item.path().is_dir() && item.path().join("extension.json").is_file() {
                    if root.is_some() {
                        return Err("extension archive has more than one root folder".into());
                    }
                    root = Some(item.path());
                }
            }
        }
        let root = root.ok_or("extension archive has no extension.json")?;
        let manifest: Value = serde_json::from_str(&fs::read_to_string(root.join("extension.json")).map_err(|e| e.to_string())?)
            .map_err(|_| "extension.json is not valid JSON")?;
        if manifest.get("id").and_then(|v| v.as_str()) != Some(id) {
            return Err("extension.json does not match the index id".into());
        }
        let installed = installed_dir(id);
        if installed.exists() {
            fs::remove_dir_all(&installed).map_err(|e| format!("cannot replace the installed extension: {e}"))?;
        }
        fs::create_dir_all(installed.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
        fs::rename(&root, &installed).map_err(|e| format!("cannot install the extension: {e}"))?;
        Ok(())
    })();

    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&temp);
    result
}

/// Turn an extension on or off. Community extensions are installed on first
/// enable. Returns an error when the id is unknown.
pub fn set_enabled(settings: &mut Settings, id: &str, enabled: bool) -> Result<(), String> {
    if !valid_id(id) {
        return Err("extension id is not valid".into());
    }
    if enabled {
        let bundled = bundled_dir().join(id).join("extension.json").is_file();
        if !bundled && !installed_dir(id).join("extension.json").is_file() {
            install(settings, id)?;
        }
        if !settings.enabled_extensions.iter().any(|e| e == id) {
            settings.enabled_extensions.push(id.to_string());
        }
    } else {
        settings.enabled_extensions.retain(|e| e != id);
    }
    Ok(())
}

fn extension_dir(id: &str) -> Option<PathBuf> {
    if !valid_id(id) {
        return None;
    }
    let bundled = bundled_dir().join(id);
    if bundled.join("extension.json").is_file() {
        return Some(bundled);
    }
    let installed = installed_dir(id);
    if installed.join("extension.json").is_file() {
        return Some(installed);
    }
    None
}

/// Call an extension. The host process gets only the action and payload; it
/// is killed after ten seconds and its reply must be one JSON value.
pub fn invoke(settings: &Settings, id: &str, action: &str, payload: Value) -> Result<Value, String> {
    if !settings.enabled_extensions.iter().any(|e| e == id) {
        return Err("extension is off".into());
    }
    let dir = extension_dir(id).ok_or("extension is not installed")?;
    let host = host_binary();
    let mut child = Command::new(&host)
        .arg("--dir")
        .arg(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the extension host: {e}"))?;

    let request = json!({"action": action, "payload": payload}).to_string();
    if request.len() > 64 * 1024 {
        let _ = child.kill();
        let _ = child.wait();
        return Err("extension request is too large".into());
    }
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(request.as_bytes());
    }

    let stdout = child.stdout.take().ok_or("cannot read the extension reply")?;
    let reader = thread::spawn(move || -> Result<String, String> {
        let mut text = String::new();
        stdout
            .take(64 * 1024 + 1)
            .read_to_string(&mut text)
            .map_err(|e| format!("cannot read the extension reply: {e}"))?;
        if text.len() > 64 * 1024 {
            return Err("extension reply is too large".into());
        }
        Ok(text)
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(format!("extension host failed: {e}"));
            }
        }
        if started.elapsed() > INVOKE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err("extension took too long and was stopped".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    let reply = reader.join().map_err(|_| "extension reader stopped".to_string())??;
    if !status.success() {
        return Err(format!("extension host stopped with {}", status));
    }
    let trimmed = reply.trim();
    let value: Value = serde_json::from_str(trimmed).map_err(|_| "extension returned invalid JSON")?;
    if let Some(error) = value.get("error").and_then(|v| v.as_str()) {
        return Err(error.to_string());
    }
    Ok(value)
}

/// The host binary. A dev build finds the sibling binary; the image installs
/// it at /usr/bin/reel-ext-host.
pub fn host_binary() -> PathBuf {
    if let Ok(value) = std::env::var("REEL_EXT_HOST") {
        return PathBuf::from(value);
    }
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name("reel-ext-host");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("/usr/bin/reel-ext-host")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_strict() {
        assert!(valid_id("intro-db"));
        assert!(valid_id("next2"));
        assert!(!valid_id(""));
        assert!(!valid_id("../root"));
        assert!(!valid_id("Upper"));
        assert!(!valid_id("with_underscore"));
        assert!(!valid_id("with/slash"));
        assert!(!valid_id(&"a".repeat(41)));
    }

    #[test]
    fn urls_must_be_https_or_loopback() {
        assert!(allowed_url("https://extensions.example.org/index.json"));
        assert!(allowed_url("http://127.0.0.1:8080/index.json"));
        assert!(allowed_url("http://localhost/index.json"));
        assert!(!allowed_url("http://localhost.evil.example/index.json"));
        assert!(!allowed_url("http://example.org/index.json"));
        assert!(!allowed_url("file:///etc/passwd"));
        assert!(!allowed_url("https://example.org/a b"));
    }

    #[test]
    fn index_is_validated() {
        let good = json!({
            "version": 1,
            "extensions": [{
                "id": "intro-db",
                "name": "Intro database",
                "description": "Skips openings.",
                "category": "playback",
                "version": "1.0.0",
                "permissions": ["network:aniskip.com"],
                "url": "https://example.org/intro.tar.gz",
                "sha256": "a".repeat(64),
            }]
        });
        let parsed = parse_index(&good).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "intro-db");

        let duplicates = json!({"version":1,"extensions":[serde_json::to_value(&parsed[0]).unwrap(), serde_json::to_value(&parsed[0]).unwrap()]});
        assert_eq!(parse_index(&duplicates).unwrap().len(), 1);

        let bad_version = json!({"version": 2, "extensions": []});
        assert!(parse_index(&bad_version).is_err());

        let no_valid = json!({"version":1,"extensions":[{"id":"Bad/Id","name":"x","url":"https://e.org/a","sha256":"a".repeat(64)}]});
        assert!(parse_index(&no_valid).is_err());
    }

    #[test]
    fn traversal_is_rejected() {
        assert!(safe_archive_names("intro/extension.json\nintro/provider\n").is_ok());
        assert!(safe_archive_names("../escape\n").is_err());
        assert!(safe_archive_names("intro/../../escape\n").is_err());
        assert!(safe_archive_names("/absolute\n").is_err());
        assert!(safe_archive_types("-rw-r--r-- 0 0 0 2020-01-01 00:00 intro/provider\n").is_ok());
        assert!(safe_archive_types("lrwxrwxrwx 0 0 0 2020-01-01 00:00 intro/link -> /etc\n").is_err());
        assert!(safe_archive_types("hrw-r--r-- 0 0 0 2020-01-01 00:00 intro/hard\n").is_err());
    }
}
