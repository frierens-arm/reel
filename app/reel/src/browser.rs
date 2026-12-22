//! Browser mode: Firefox with the full uBlock Origin extension, launched as a
//! separate process with its own persistent profile on the stick.
//!
//! Why Firefox: full uBlock Origin is a Firefox extension. Its blocking engine,
//! filter lists, dashboard and per-site controls are the real upstream
//! extension. Reel pins a signed build from addons.mozilla.org and deploys it
//! with Firefox enterprise policies before the first web request.
//!
//! What is isolated: Firefox runs as its own process with its own profile in
//! `reel-state/browser-profile`. Reel's FMHY extension host never receives
//! that profile, its cookies, passwords, blocking rules or saved site
//! settings. This is process separation, not a hardened security sandbox;
//! Firefox's own content-process sandbox is whatever the shipped Firefox
//! build enables.

use crate::settings;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub const UBLOCK_ID: &str = "uBlock0@raymondhill.net";
pub const UBLOCK_VERSION: &str = "1.77.4";
pub const UBLOCK_FILE: &str = "ublock-origin-1.77.4.xpi";
pub const UBLOCK_SHA256: &str = "5ffd52b863d5a02a639423e90252f7a7f8866c5599e360970f4d1f69dfc4b74a";
pub const UBLOCK_URL: &str = "https://addons.mozilla.org/firefox/downloads/file/5316374/ublock_origin-1.77.4.xpi";
pub const FMHY_URL: &str = "https://fmhy.net/";
pub const BRIDGE_PORT: u16 = 38123;

/// Lists that the pinned uBlock Origin 1.77.4 package carries inside its XPI
/// (verified from assets/ublock and assets/thirdparties). They load with the
/// extension, so a first start while offline still has network, cosmetic and
/// scriptlet filtering. Online, uBO updates these and the other official
/// lists it subscribes to from their published sources.
pub const BUNDLED_LISTS: &[(&str, &str, u64)] = &[
    ("uBlock filters", "assets/ublock/filters.min.txt", 1_945_082),
    ("uBlock filters – Badware risks", "assets/ublock/badware.min.txt", 164_341),
    ("uBlock filters – Privacy", "assets/ublock/privacy.min.txt", 140_989),
    ("uBlock filters – Quick fixes", "assets/ublock/quick-fixes.min.txt", 73_373),
    ("uBlock filters – Unbreak", "assets/ublock/unbreak.min.txt", 178_828),
    ("EasyList", "assets/thirdparties/easylist/easylist.txt", 2_085_675),
    ("EasyPrivacy", "assets/thirdparties/easylist/easyprivacy.txt", 1_512_485),
    ("URL Haus filters", "assets/thirdparties/urlhaus-filter/urlhaus-filter-online.txt", 13_030_498),
];

pub fn xpi_path() -> PathBuf {
    if let Some(p) = std::env::var_os("REEL_UBLOCK_XPI") {
        return PathBuf::from(p);
    }
    let image = PathBuf::from("/usr/share/reel/browser").join(UBLOCK_FILE);
    if image.is_file() {
        return image;
    }
    // Development build: the asset next to the repository's image/ folder.
    if let Ok(exe) = std::env::current_exe() {
        for up in exe.ancestors().skip(1).take(5) {
            let candidate = up.join("image/browser").join(UBLOCK_FILE);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    image
}

pub fn profile_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("REEL_BROWSER_PROFILE") {
        return PathBuf::from(p);
    }
    settings::state_dir().join("browser-profile")
}

pub fn downloads_dir() -> PathBuf {
    settings::state_dir().join("browser-downloads")
}

pub fn home_page_path() -> PathBuf {
    if let Some(p) = std::env::var_os("REEL_BROWSER_HOME") {
        return PathBuf::from(p);
    }
    PathBuf::from("/usr/share/reel/browser/home.html")
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

pub fn ublock_installed_ok() -> bool {
    sha256_file(&xpi_path())
        .map(|h| h.eq_ignore_ascii_case(UBLOCK_SHA256))
        .unwrap_or(false)
}

/// Firefox enterprise policy deployed into the image at
/// /usr/lib/firefox/distribution/policies.json. It force-installs the local
/// signed uBlock Origin XPI (never turned off at startup), pins a toolbar
/// entry for it, opens the FMHY start page on Home and adds a permanent
/// "Back to Reel" bookmark on the bookmarks toolbar.
pub fn policies_json() -> String {
    let home = format!("file://{}", home_page_path().display());
    let back = format!("http://127.0.0.1:{BRIDGE_PORT}/return");
    let xpi = format!("file://{}", xpi_path().display());
    serde_json::to_string_pretty(&serde_json::json!({
        "policies": {
            "DisableTelemetry": true,
            "DisableFirefoxStudies": true,
            "DisablePocket": true,
            "ExtensionSettings": {
                UBLOCK_ID: {
                    "installation_mode": "force_installed",
                    "install_url": xpi,
                    "updates_disabled": false
                }
            },
            "Homepage": {
                "URL": home,
                "StartPage": "homepage",
                "Locked": false
            },
            "ShowHomeButton": true,
            "ManagedBookmarks": [
                {"toplevel_name": "Reel"},
                {"name": "Back to Reel", "url": back},
                {"name": "FMHY", "url": FMHY_URL}
            ],
            "DisplayBookmarksToolbar": "always",
            "Preferences": {
                "browser.sessionstore.restore_on_demand": {"Value": true, "Status": "default"},
                "browser.sessionstore.restore_pinned_tabs_on_demand": {"Value": true, "Status": "default"},
                "browser.tabs.warnOnClose": {"Value": true, "Status": "default"},
                "browser.download.useDownloadDir": {"Value": false, "Status": "default"},
                "extensions.autoDisableScopes": {"Value": 0, "Status": "default"},
                "extensions.enabledScopes": {"Value": 15, "Status": "default"}
            }
        }
    }))
    .unwrap_or_default()
}

/// user.js is refreshed on every launch so defaults stay correct. Firefox
/// keeps history, cookies, passwords, sessions, uBO settings and per-site
/// switches in the profile itself; Reel never copies them to its settings.
pub fn user_js(home: &Path) -> String {
    let home_url = format!("file://{}", home.display());
    format!(
        r#"// Generated by Reel. Firefox profile prefs for browser mode.
user_pref("browser.startup.page", 3);
user_pref("browser.startup.homepage", "{home_url}");
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.sessionstore.restore_on_demand", true);
user_pref("browser.sessionstore.restore_pinned_tabs_on_demand", true);
user_pref("browser.sessionstore.resume_from_crash", true);
user_pref("browser.tabs.warnOnClose", true);
user_pref("browser.download.useDownloadDir", false);
user_pref("browser.download.folderList", 2);
user_pref("browser.download.dir", "{dl}");
user_pref("extensions.autoDisableScopes", 0);
user_pref("extensions.enabledScopes", 15);
user_pref("extensions.update.enabled", true);
user_pref("extensions.update.autoUpdateDefault", true);
user_pref("browser.search.suggest.enabled", false);
user_pref("browser.urlbar.suggest.searches", false);
user_pref("app.shield.optoutstudies.enabled", false);
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("toolkit.telemetry.enabled", false);
user_pref("network.trr.mode", 0);
"#,
        home_url = home_url,
        dl = downloads_dir().display()
    )
}

/// Prepare the persistent Firefox profile. Does not launch anything.
pub fn ensure_profile() -> Result<PathBuf, String> {
    let dir = profile_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create the browser profile: {e}"))?;
    let _ = fs::create_dir_all(downloads_dir());
    let home = home_page_path();
    fs::write(dir.join("user.js"), user_js(&home)).map_err(|e| format!("cannot write browser prefs: {e}"))?;
    // Sideload the same pinned XPI into the profile as a second deployment
    // path for builds where the enterprise policy file is not found. Only
    // copy it when missing so an online uBO update in the profile is kept.
    let ext_dir = dir.join("extensions");
    fs::create_dir_all(&ext_dir).map_err(|e| e.to_string())?;
    let dest = ext_dir.join(format!("{UBLOCK_ID}.xpi"));
    if !dest.is_file() {
        let src = xpi_path();
        if src.is_file() {
            fs::copy(&src, &dest).map_err(|e| format!("cannot install uBlock Origin into the profile: {e}"))?;
        }
    }
    Ok(dir)
}

/// Installed browser and blocker facts shown in Reel. No success is claimed
/// unless the pinned package is present and its checksum matches.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BrowserStatus {
    pub browser_installed: bool,
    pub browser_version: String,
    pub engine_name: String,
    pub ublock_version: String,
    pub ublock_path: String,
    pub ublock_present: bool,
    pub ublock_sha_ok: bool,
    pub profile: String,
    pub profile_ready: bool,
    pub lists: Vec<(String, String, u64)>,
    pub policy_path: String,
    pub policy_present: bool,
    pub summary: String,
}

pub fn firefox_version() -> (bool, String) {
    let bin = std::env::var("REEL_BROWSER").unwrap_or_else(|_| "firefox".into());
    match Command::new(&bin).arg("--version").stdin(Stdio::null()).output() {
        Ok(o) if o.status.success() => (true, String::from_utf8_lossy(&o.stdout).trim().to_string()),
        _ => (false, String::new()),
    }
}

pub fn status() -> BrowserStatus {
    let (installed, version) = firefox_version();
    let xpi = xpi_path();
    let present = xpi.is_file();
    let sha_ok = present && ublock_installed_ok();
    let policy_candidates = [
        PathBuf::from("/usr/lib/firefox/distribution/policies.json"),
        PathBuf::from("/usr/lib64/firefox/distribution/policies.json"),
        PathBuf::from("/usr/lib/firefox-esr/distribution/policies.json"),
        PathBuf::from("/etc/firefox/policies/policies.json"),
    ];
    let policy = policy_candidates.iter().find(|p| p.is_file()).cloned().unwrap_or(policy_candidates[0].clone());
    let profile = profile_dir();
    let ready = profile.join("user.js").is_file();
    let summary = if !present {
        "uBlock Origin package is missing. Blocking is not active.".to_string()
    } else if !sha_ok {
        "uBlock Origin checksum does not match the pinned package. Reinstall the image.".to_string()
    } else if !installed {
        "Firefox is not installed. Browser mode is not available.".to_string()
    } else if !policy.is_file() {
        "uBlock Origin is present, but the Firefox install policy file was not found. Open Firefox and check the extension button before relying on blocking.".to_string()
    } else {
        format!(
            "Firefox + full uBlock Origin {UBLOCK_VERSION} (signed XPI, checksum verified). Install policy is present; Firefox must still show the active uBlock Origin button on first start."
        )
    };
    BrowserStatus {
        browser_installed: installed,
        browser_version: version,
        engine_name: "Firefox".into(),
        ublock_version: UBLOCK_VERSION.into(),
        ublock_path: xpi.display().to_string(),
        ublock_present: present,
        ublock_sha_ok: sha_ok,
        profile: profile.display().to_string(),
        profile_ready: ready,
        lists: BUNDLED_LISTS.iter().map(|(n, f, s)| (n.to_string(), f.to_string(), *s)).collect(),
        policy_path: policy.display().to_string(),
        policy_present: policy.is_file(),
        summary,
    }
}

/// Spawn one Firefox process on the dedicated profile. The first call starts
/// the browser; later calls use `--new-tab` and Firefox forwards the request
/// to the already running instance through the profile lock.
fn spawn_firefox(profile: &Path, args: &[&str]) -> Result<Child, String> {
    let bin = std::env::var("REEL_BROWSER").unwrap_or_else(|_| "firefox".into());
    let log_path = settings::log_dir();
    let _ = fs::create_dir_all(&log_path);
    let log = fs::OpenOptions::new().create(true).append(true).open(log_path.join("browser.log")).ok();
    let err = log.as_ref().and_then(|l| l.try_clone().ok());
    let mut cmd = Command::new(&bin);
    // No --no-remote: Firefox must be able to receive new tabs from Reel.
    cmd.arg("--profile").arg(profile).args(args);
    cmd.env("HOME", settings::state_dir())
        .env("MOZ_CRASHREPORTER_DISABLE", "1")
        .stdin(Stdio::null());
    if let Some(l) = log {
        cmd.stdout(Stdio::from(l));
    } else {
        cmd.stdout(Stdio::null());
    }
    if let Some(e) = err {
        cmd.stderr(Stdio::from(e));
    } else {
        cmd.stderr(Stdio::null());
    }
    // Own process group, so the sleep timer can pause/resume the whole
    // browser process tree without closing pages or discarding tabs.
    cmd.process_group(0);
    cmd.spawn().map_err(|e| format!("cannot start Firefox: {e}"))
}

/// Launch the browser with the local Reel start page or the requested URL.
pub fn start_browser(url: Option<&str>) -> Result<Child, String> {
    let profile = ensure_profile()?;
    let home = format!("file://{}", home_page_path().display());
    let target = url.map(str::trim).filter(|u| !u.is_empty()).unwrap_or(&home);
    spawn_firefox(&profile, &[target])
}

/// Ask the already running Firefox instance to open a URL in a new tab.
fn forward_url(url: &str) -> Result<(), String> {
    let profile = ensure_profile()?;
    let mut child = spawn_firefox(&profile, &["--new-tab", url])?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn run_quiet(args: &[&str]) -> Option<String> {
    let out = Command::new("timeout").arg("4").args(args).stdin(Stdio::null()).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

/// Raise Firefox above Reel, fit its window to the display, and give it X
/// input focus. Firefox creates its main window a moment after start, so a
/// single early search can miss it. Retry in the background for up to 30
/// seconds. With no window manager on the live image, XRaiseWindow,
/// XConfigureWindow and XSetInputFocus are the reliable operations.
pub fn focus_browser() {
    let _ = std::thread::Builder::new().name("focus-browser".into()).spawn(|| {
        let screen = run_quiet(&["xdotool", "getdisplaygeometry"]).and_then(|out| {
            let mut parts = out.split_whitespace();
            let w = parts.next()?.parse::<u32>().ok()?;
            let h = parts.next()?.parse::<u32>().ok()?;
            (w > 0 && h > 0).then_some((w, h))
        });
        for _ in 0..300 {
            let Some(ids) = run_quiet(&["xdotool", "search", "--onlyvisible", "--class", "firefox"]) else {
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            };
            let mut found = false;
            for id in ids.split_whitespace() {
                if run_quiet(&["xdotool", "windowraise", id]).is_none() {
                    continue;
                }
                found = true;
                if let Some((w, h)) = screen {
                    let w = w.to_string();
                    let h = h.to_string();
                    let _ = run_quiet(&["xdotool", "windowsize", id, &w, &h]);
                    let _ = run_quiet(&["xdotool", "windowmove", id, "0", "0"]);
                }
                let _ = run_quiet(&["xdotool", "windowfocus", "--sync", id]);
            }
            if found {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// Give the Reel window X input focus, retrying until it is viewable.
/// With no window manager on the live image, winit drops physical key events
/// until the window gets an X FocusIn. After the window maps, after a film
/// ends or after Firefox closes, it can take a moment to be viewable, so a
/// single xdotool search can miss it. Retry in the background and wait for
/// the same window title the session script focuses at startup.
pub fn focus_reel() {
    let _ = std::thread::Builder::new().name("focus-reel".into()).spawn(|| {
        for _ in 0..50 {
            if let Some(ids) = run_quiet(&["xdotool", "search", "--onlyvisible", "--name", "^Reel$"]) {
                let mut found = false;
                for id in ids.split_whitespace() {
                    let _ = run_quiet(&["xdotool", "windowraise", id]);
                    let _ = run_quiet(&["xdotool", "windowfocus", "--sync", id]);
                    found = true;
                }
                if found {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// Raise the mpv film window and give it X input focus so the physical
/// keyboard controls (q, Esc, arrows, F8/F9) reach the player. With no window
/// manager a new window does not get focus by itself, and Reel stays mapped
/// behind it. mpv creates its window a moment after start, so retry.
pub fn focus_mpv() {
    let _ = std::thread::Builder::new().name("focus-mpv".into()).spawn(|| {
        for _ in 0..100 {
            if let Some(ids) = run_quiet(&["xdotool", "search", "--onlyvisible", "--class", "mpv"]) {
                let mut found = false;
                for id in ids.split_whitespace() {
                    let _ = run_quiet(&["xdotool", "windowraise", id]);
                    let _ = run_quiet(&["xdotool", "windowfocus", "--sync", id]);
                    found = true;
                }
                if found {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

pub fn pause_pid(pid: i32) -> bool {
    unsafe { libc::kill(-pid, libc::SIGSTOP) == 0 || libc::kill(pid, libc::SIGSTOP) == 0 }
}

pub fn resume_pid(pid: i32) -> bool {
    unsafe { libc::kill(-pid, libc::SIGCONT) == 0 || libc::kill(pid, libc::SIGCONT) == 0 }
}

/// Process-local browser handle kept by the UI.
#[derive(Default)]
pub struct Browser {
    child: Option<Child>,
    paused: bool,
}

impl Browser {
    pub fn running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                Ok(Some(_)) | Err(_) => {
                    self.child = None;
                    self.paused = false;
                }
            }
        }
        false
    }

    pub fn pid(&self) -> Option<i32> {
        self.child.as_ref().map(|c| c.id() as i32)
    }

    pub fn open(&mut self, url: Option<&str>) -> Result<String, String> {
        if self.running() {
            if self.paused {
                self.resume();
            }
            if let Some(target) = url.map(str::trim).filter(|u| !u.is_empty()) {
                if let Err(e) = forward_url(target) {
                    focus_browser();
                    return Ok(format!("Firefox is already open. Could not send the new link: {e}"));
                }
                focus_browser();
                return Ok("Firefox opened the link in a new tab.".into());
            }
            focus_browser();
            return Ok("Firefox is already open. Brought its window back.".into());
        }
        match start_browser(url) {
            Ok(child) => {
                focus_browser();
                let msg = format!("Firefox opened with uBlock Origin {UBLOCK_VERSION} and FMHY start page.");
                self.child = Some(child);
                self.paused = false;
                Ok(msg)
            }
            Err(e) => Err(e),
        }
    }

    pub fn pause(&mut self) -> bool {
        if !self.running() || self.paused {
            return false;
        }
        let Some(pid) = self.pid() else { return false };
        if pause_pid(pid) {
            self.paused = true;
            true
        } else {
            false
        }
    }

    pub fn resume(&mut self) -> bool {
        if !self.running() || !self.paused {
            return false;
        }
        let Some(pid) = self.pid() else { return false };
        if resume_pid(pid) {
            self.paused = false;
            true
        } else {
            false
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn close(&mut self) {
        if let Some(mut child) = self.child.take() {
            let pid = child.id() as i32;
            let _ = resume_pid(pid);
            // Firefox has content and utility children in the same group.
            unsafe {
                libc::kill(-pid, libc::SIGTERM);
            }
            let _ = child.kill();
            for _ in 0..20 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    self.paused = false;
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        self.paused = false;
    }
}

/// Loopback HTTP bridge used by the "Back to Reel" bookmark button in
/// Firefox. It listens on 127.0.0.1 only and performs one action: raise Reel.
pub fn spawn_bridge<F: Fn() + Send + 'static>(on_return: F) -> Option<u16> {
    let listener = TcpListener::bind(("127.0.0.1", BRIDGE_PORT)).ok()?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = handle_bridge(stream, &on_return);
        }
    });
    Some(BRIDGE_PORT)
}

fn handle_bridge<F: Fn()>(mut stream: TcpStream, on_return: &F) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 2048];
    let n = stream.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
    let (code, body) = if path.starts_with("/return") || path.starts_with("/?return") {
        on_return();
        (
            "200 OK",
            "<!doctype html><meta charset=utf-8><title>Reel</title><body style=\"background:#0a101b;color:#f4f7fb;font:20px sans-serif;padding:40px\"><h1>Back to Reel</h1><p>The Reel window is in front again. You can close this tab or keep browsing.</p></body>",
        )
    } else if path.starts_with("/health") {
        ("200 OK", "reel browser bridge")
    } else {
        ("404 Not Found", "not found")
    };
    let reply = format!(
        "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(reply.as_bytes())?;
    stream.flush()
}

/// Observable browser security and update channel facts for Settings.
pub fn update_channel_text() -> String {
    "uBlock Origin updates its filter lists from official published sources when online and keeps its cached lists offline. Browser security updates arrive with a newer Reel image. Firefox profile data (passwords, sessions, downloads) stays in the profile and is controlled by Firefox.".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policies_force_pin_the_signed_ublock_build() {
        let p = policies_json();
        let v: serde_json::Value = serde_json::from_str(&p).unwrap();
        let settings = &v["policies"]["ExtensionSettings"][UBLOCK_ID];
        assert_eq!(settings["installation_mode"], "force_installed");
        assert!(settings["install_url"].as_str().unwrap().ends_with(UBLOCK_FILE));
        assert!(v["policies"]["Homepage"]["URL"].as_str().unwrap().starts_with("file://"));
        let marks = v["policies"]["ManagedBookmarks"].as_array().unwrap();
        assert!(marks.iter().any(|m| m["name"] == "Back to Reel" && m["url"].as_str().unwrap().contains("/return")));
        assert!(marks.iter().any(|m| m["name"] == "FMHY"));
    }

    #[test]
    fn user_js_turns_protection_on_and_keeps_user_downloads() {
        let prefs = user_js(Path::new("/usr/share/reel/browser/home.html"));
        assert!(prefs.contains("extensions.autoDisableScopes\", 0"));
        assert!(prefs.contains("browser.sessionstore.restore_on_demand\", true"));
        assert!(prefs.contains("browser.download.useDownloadDir\", false"));
        // Security-relevant Telemetry is off, but uBO updates stay on.
        assert!(!prefs.contains("extensions.update.enabled\", false"));
        assert!(prefs.contains("extensions.update.enabled\", true"));
        assert!(prefs.contains("network.trr.mode\", 0"));
    }

    #[test]
    fn pinned_version_and_lists_are_named() {
        assert_eq!(UBLOCK_VERSION, "1.77.4");
        assert_eq!(UBLOCK_SHA256.len(), 64);
        assert!(BUNDLED_LISTS.iter().any(|(n, _, _)| *n == "EasyList"));
        assert!(BUNDLED_LISTS.iter().any(|(n, _, _)| n.contains("Quick fixes")));
        assert!(update_channel_text().contains("updates"));
    }

    #[test]
    fn bridge_paths_are_loopback_only_actions() {
        let port = BRIDGE_PORT;
        assert_eq!(port, 38123);
        let src = policies_json();
        assert!(src.contains("http://127.0.0.1:38123/return"));
        assert!(!src.contains("0.0.0.0"));
    }
}
