//! Persistent settings. Secrets live on the USB stick, never in this repo.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Where Reel keeps state. On a booted stick this is `/reel/reel-state`,
/// a writable FAT directory on the stick. In a dev run it is under XDG.
pub fn state_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("REEL_STATE_DIR") {
        return PathBuf::from(p);
    }
    let stick = Path::new("/reel/reel-state");
    if stick.parent().map(|p| p.exists()).unwrap_or(false) {
        return stick.to_path_buf();
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("reel")
}

pub fn ensure_state_dir() -> std::io::Result<PathBuf> {
    let dir = state_dir();
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn log_dir() -> PathBuf {
    state_dir().join("logs")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum HwDec {
    #[default]
    Auto,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SyncKind {
    #[default]
    Webdav,
    S3,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SyncSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub kind: SyncKind,
    /// WebDAV collection URL, or S3 endpoint (for example https://s3.example.net).
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub bucket: String,
    /// Prefix inside the bucket or WebDAV collection.
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub access_key: String,
    #[serde(default)]
    pub secret_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Share {
    pub id: String,
    pub name: String,
    /// smb, nfs, sftp, ftp or webdav
    pub protocol: String,
    /// Server or full URL, for example `nas.local` or `https://dav.example.net/me`.
    pub location: String,
    #[serde(default)]
    pub share: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default)]
    pub tmdb_api_key: String,
    #[serde(default)]
    pub trakt_client_id: String,
    #[serde(default)]
    pub trakt_access_token: String,
    #[serde(default)]
    pub anilist_user: String,
    #[serde(default)]
    pub mal_user: String,
    #[serde(default = "default_font")]
    pub subtitle_font: String,
    #[serde(default = "default_sub_size")]
    pub subtitle_size: u32,
    #[serde(default = "default_sub_color")]
    pub subtitle_color: String,
    #[serde(default = "default_sub_outline")]
    pub subtitle_outline: u32,
    #[serde(default)]
    pub audio_language: String,
    #[serde(default)]
    pub subtitle_language: String,
    #[serde(default)]
    pub hwdec: HwDec,
    #[serde(default)]
    pub sleep_minutes: u32,
    #[serde(default)]
    pub sync: SyncSettings,
    #[serde(default)]
    pub shares: Vec<Share>,
    /// Last Wi-Fi network. The password is kept so Reel can rejoin at boot.
    #[serde(default)]
    pub wifi_ssid: String,
    #[serde(default)]
    pub wifi_password: String,
    #[serde(default)]
    pub store_index_url: String,
    #[serde(default)]
    pub enabled_extensions: Vec<String>,
    #[serde(default)]
    pub compat_force: bool,
    #[serde(default)]
    pub remember_last: bool,
}

fn default_font() -> String {
    "Sans".into()
}
fn default_sub_size() -> u32 {
    44
}
fn default_sub_color() -> String {
    "#FFFFFFFF".into()
}
fn default_sub_outline() -> u32 {
    2
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tmdb_api_key: String::new(),
            trakt_client_id: String::new(),
            trakt_access_token: String::new(),
            anilist_user: String::new(),
            mal_user: String::new(),
            subtitle_font: default_font(),
            subtitle_size: default_sub_size(),
            subtitle_color: default_sub_color(),
            subtitle_outline: default_sub_outline(),
            audio_language: String::new(),
            subtitle_language: String::new(),
            hwdec: HwDec::Auto,
            sleep_minutes: 0,
            sync: SyncSettings::default(),
            shares: Vec::new(),
            wifi_ssid: String::new(),
            wifi_password: String::new(),
            store_index_url: String::new(),
            enabled_extensions: Vec::new(),
            compat_force: false,
            remember_last: true,
        }
    }
}

impl Settings {
    pub fn path() -> PathBuf {
        state_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        match fs::read_to_string(Self::path()) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = ensure_state_dir()?;
        let path = dir.join("settings.json");
        let tmp = dir.join("settings.json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(&tmp, text)?;
        restrict(&tmp, 0o600)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

/// Best effort chmod. FAT on the stick has no modes; that is fine.
pub fn restrict(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).ok();
    }
    let _ = mode;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV: Mutex<()> = Mutex::new(());

    #[test]
    fn roundtrip_and_defaults() {
        let _g = ENV.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("reel-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("REEL_STATE_DIR", &dir);
        let mut s = Settings::default();
        assert_eq!(s.subtitle_size, 44);
        s.tmdb_api_key = "x".into();
        s.wifi_ssid = "home".into();
        s.wifi_password = "secret".into();
        s.enabled_extensions.push("intro-db".into());
        s.save().unwrap();
        let back = Settings::load();
        assert_eq!(back.tmdb_api_key, "x");
        assert_eq!(back.wifi_ssid, "home");
        assert_eq!(back.wifi_password, "secret");
        assert_eq!(back.enabled_extensions, vec!["intro-db".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
        std::env::remove_var("REEL_STATE_DIR");
    }
}
