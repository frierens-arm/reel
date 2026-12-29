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

/// Compatibility mode preference. `Auto` lets Reel detect an AMD GPU that
/// needs the radeonsi workaround; `On` and `Off` are manual choices and win
/// over automatic detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CompatMode {
    #[default]
    Auto,
    On,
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
    /// None keeps files from older builds working: they used `compat_force`
    /// and `hwdec` for the manual choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compat_mode: Option<CompatMode>,
    #[serde(default)]
    pub remember_last: bool,
    /// Pointer size in logical pixels at 1x display scale. 24 is the
    /// conventional desktop size; 32 and 40 help on a TV or touch screen.
    #[serde(default = "default_pointer_size")]
    pub pointer_size: u32,
    /// Draw the higher-contrast pointer (white/yellow on a dark keyline).
    #[serde(default)]
    pub pointer_high_contrast: bool,
    /// Accessibility and glass preferences. They are saved on the stick so
    /// they survive a restart and apply to every view.
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub reduce_transparency: bool,
    #[serde(default)]
    pub high_contrast: bool,
    /// "full", "reduced" or "off". Controls the liquid-glass renderer.
    #[serde(default = "default_glass")]
    pub glass_quality: String,
    /// Last WireGuard profile the user started. An empty value never starts
    /// a tunnel; a profile on the stick alone is not enough.
    #[serde(default)]
    pub wireguard_profile: String,
}

fn default_pointer_size() -> u32 {
    24
}
fn default_glass() -> String {
    "full".into()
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
            compat_mode: None,
            remember_last: true,
            pointer_size: default_pointer_size(),
            pointer_high_contrast: false,
            reduce_motion: false,
            reduce_transparency: false,
            high_contrast: false,
            glass_quality: default_glass(),
            wireguard_profile: String::new(),
        }
    }
}

impl Settings {
    /// The Compatibility mode choice. Old settings files that turned
    /// Software decoding on still mean On.
    pub fn compat_preference(&self) -> CompatMode {
        if let Some(mode) = self.compat_mode {
            return mode;
        }
        if self.compat_force || self.hwdec == HwDec::Off {
            CompatMode::On
        } else {
            CompatMode::Auto
        }
    }

    /// Save an explicit manual/auto choice and keep the older playback field
    /// in step for any code that still reads it.
    pub fn set_compat_preference(&mut self, mode: CompatMode) {
        self.compat_mode = Some(mode);
        self.hwdec = if mode == CompatMode::On { HwDec::Off } else { HwDec::Auto };
        self.compat_force = false;
    }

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
        s.pointer_size = 32;
        s.pointer_high_contrast = true;
        s.reduce_motion = true;
        s.reduce_transparency = true;
        s.high_contrast = true;
        s.glass_quality = "reduced".into();
        s.save().unwrap();
        let back = Settings::load();
        assert_eq!(back.tmdb_api_key, "x");
        assert_eq!(back.wifi_ssid, "home");
        assert_eq!(back.wifi_password, "secret");
        assert_eq!(back.enabled_extensions, vec!["intro-db".to_string()]);
        assert_eq!(back.pointer_size, 32);
        assert!(back.pointer_high_contrast && back.reduce_motion && back.reduce_transparency && back.high_contrast);
        assert_eq!(back.glass_quality, "reduced");
        // Older settings files have none of the new keys and still load.
        let old = r#"{"subtitle_font":"Sans","subtitle_size":44}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.pointer_size, 24);
        assert_eq!(parsed.glass_quality, "full");
        assert!(!parsed.reduce_motion);
        assert_eq!(parsed.compat_preference(), CompatMode::Auto);
        let _ = std::fs::remove_dir_all(&dir);
        std::env::remove_var("REEL_STATE_DIR");
    }

    #[test]
    fn compat_preference_migrates_and_roundtrips() {
        let mut old = Settings::default();
        old.hwdec = HwDec::Off;
        assert_eq!(old.compat_preference(), CompatMode::On);
        old.hwdec = HwDec::Auto;
        old.compat_force = true;
        assert_eq!(old.compat_preference(), CompatMode::On);

        let mut s = Settings::default();
        s.set_compat_preference(CompatMode::Off);
        assert_eq!(s.compat_preference(), CompatMode::Off);
        assert_eq!(s.hwdec, HwDec::Auto);
        let text = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.compat_preference(), CompatMode::Off);

        s.set_compat_preference(CompatMode::On);
        assert_eq!(s.compat_preference(), CompatMode::On);
        assert_eq!(s.hwdec, HwDec::Off);
    }
}
