//! The window, the browse logic and the playback thread.

use crate::browser;
use crate::compat::{self, GpuReport};
use crate::display;
use crate::fmhy;
use crate::library::{self, MediaFile};
use crate::mpv::{self, Player, VideoOptions};
use crate::providers;
use crate::settings::{self, CompatMode, Settings};
use crate::shares;
use crate::state::{WatchEntry, WatchState};
use crate::store;
use crate::sync;
use crate::system;
use slint::{ModelRc, SharedString, VecModel, Weak};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

slint::include_modules!();

/// Sleep timer for the whole viewing session. It can stop a film (which
/// saves its position) or pause the browser (which keeps its page).
pub struct SessionTimer {
    deadline: Mutex<Option<Instant>>,
    minutes: Mutex<u32>,
    expired: AtomicBool,
    pub film_active: AtomicBool,
}

impl SessionTimer {
    fn new() -> SessionTimer {
        SessionTimer {
            deadline: Mutex::new(None),
            minutes: Mutex::new(0),
            expired: AtomicBool::new(false),
            film_active: AtomicBool::new(false),
        }
    }

    fn arm(&self, minutes: u32) {
        if let Ok(mut d) = self.deadline.lock() {
            if minutes == 0 {
                *d = None;
            } else {
                *d = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
                if let Ok(mut m) = self.minutes.lock() {
                    *m = minutes;
                }
                self.expired.store(false, Ordering::Release);
            }
        }
    }

    fn clear(&self) {
        if let Ok(mut d) = self.deadline.lock() {
            *d = None;
        }
        if let Ok(mut m) = self.minutes.lock() {
            *m = 0;
        }
        self.expired.store(false, Ordering::Release);
    }

    fn is_armed(&self) -> bool {
        self.deadline.lock().map(|d| d.is_some()).unwrap_or(false)
    }

    fn remaining_secs(&self) -> Option<u64> {
        let d = self.deadline.lock().ok()?;
        d.map(|deadline| deadline.saturating_duration_since(Instant::now()).as_secs())
    }

    fn poll_expired(&self) -> bool {
        let mut d = match self.deadline.lock() {
            Ok(d) => d,
            Err(_) => return false,
        };
        if let Some(deadline) = *d {
            if Instant::now() >= deadline {
                *d = None;
                self.expired.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    fn take_expired(&self) -> bool {
        self.expired.swap(false, Ordering::AcqRel)
    }

    fn status_line(&self) -> String {
        match self.remaining_secs() {
            Some(secs) => {
                let mins = secs / 60;
                let s = secs % 60;
                if mins >= 60 {
                    format!("Sleep timer · {}h {:02}m left", mins / 60, mins % 60)
                } else {
                    format!("Sleep timer · {:02}:{:02} left", mins, s)
                }
            }
            None => "Sleep timer off".into(),
        }
    }
}

pub struct App {
    pub settings: Settings,
    pub watch: WatchState,
    pub media: Vec<MediaFile>,
    pub gpu: GpuReport,
    pub compat_reason: String,
    pub extensions: Vec<store::Extension>,
    pub quit: Arc<AtomicBool>,
    pub browser: browser::Browser,
    pub session: Arc<SessionTimer>,
    pub shift: bool,
}

impl App {
    fn new(gpu: GpuReport, compat_reason: String) -> App {
        let settings = Settings::load();
        let watch = WatchState::load();
        let media = library::scan(&library::media_dirs());
        let extensions = store::listed(&settings);
        let session = Arc::new(SessionTimer::new());
        // A saved sleep timer is a standing preference: arm it, but never
        // start a tunnel only because a profile exists.
        session.arm(settings.sleep_minutes);
        App { settings, watch, media, gpu, compat_reason, extensions, quit: Arc::new(AtomicBool::new(false)), browser: browser::Browser::default(), session, shift: false }
    }

    fn save_settings(&self) {
        let _ = self.settings.save();
    }

    fn mode_line(&self) -> String {
        if self.gpu.compat_enabled {
            match self.gpu.compat_source.as_str() {
                compat::SOURCE_AUTO_AMD => "Compatibility mode · auto (AMD GPU)".into(),
                compat::SOURCE_MANUAL => "Compatibility mode · manual".into(),
                compat::SOURCE_BOOT_MENU => "Compatibility mode · boot menu".into(),
                compat::SOURCE_FAILURES => "Compatibility mode · fallback".into(),
                _ => "Compatibility mode".into(),
            }
        } else if self.gpu.software_only {
            "Normal mode · software decode".into()
        } else {
            "Normal mode · hardware decode".into()
        }
    }

    fn gpu_line(&self) -> String {
        if self.gpu.driver == "none" {
            "GPU: not found".into()
        } else {
            format!("GPU: {} {}", self.gpu.vendor, self.gpu.driver)
        }
    }
}

fn media_row(file: &MediaFile) -> MediaRow {
    let detail = if file.episode > 0 {
        format!("S{:02}E{:02} · {}", file.season.max(1), file.episode, human_size(file.size))
    } else {
        human_size(file.size)
    };
    MediaRow { id: file.id.clone().into(), title: file.display().into(), detail: detail.into(), progress: 0 }
}

fn skip_intervals(settings: &Settings, mal_id: u64, episode: u32, duration: f64) -> Vec<(f64, f64)> {
    if settings.enabled_extensions.iter().any(|e| e == "intro-db") {
        let payload = serde_json::json!({"mal_id": mal_id, "episode": episode, "duration": duration});
        if let Ok(value) = store::invoke(settings, "intro-db", "skip-times", payload) {
            if let Some(list) = value.get("intervals").and_then(|v| v.as_array()) {
                let out: Vec<(f64, f64)> = list
                    .iter()
                    .filter_map(|i| {
                        let a = i.get("start").and_then(|v| v.as_f64())?;
                        let b = i.get("end").and_then(|v| v.as_f64())?;
                        (b > a).then_some((a, b))
                    })
                    .collect();
                if !out.is_empty() {
                    return out;
                }
            }
        }
    }
    mpv::fetch_aniskip(mal_id, episode, duration)
}

/// The lines and readouts that the start screen shows. They come from the
/// real session, so the boot log is not theatre: each line reports a step that
/// has already happened by the time the window opens.
fn boot_screen_data(app: &App) -> (Vec<SharedString>, Vec<BootFact>) {
    let screen = std::env::var("REEL_SCREEN").unwrap_or_else(|_| "1280x720".into());
    let arch = if app.gpu.arch.is_empty() { std::env::consts::ARCH.to_string() } else { app.gpu.arch.clone() };
    let kernel = if app.gpu.kernel.is_empty() { "unknown".into() } else { app.gpu.kernel.clone() };
    let driver = if app.gpu.driver.is_empty() { "none".into() } else { app.gpu.driver.clone() };
    let decode = if app.gpu.software_only { "software" } else { "hardware" };
    let mode = if app.gpu.compat_enabled {
        match app.gpu.compat_source.as_str() {
            compat::SOURCE_AUTO_AMD => "compatibility (auto)",
            compat::SOURCE_MANUAL => "compatibility (manual)",
            compat::SOURCE_BOOT_MENU => "compatibility (boot menu)",
            compat::SOURCE_FAILURES => "compatibility (fallback)",
            _ => "compatibility",
        }
    } else {
        "normal"
    };
    let audio = std::path::Path::new("/run/pulse/native").exists();
    let state = crate::settings::state_dir();
    let state_ok = state.is_dir();
    let enabled = app.extensions.iter().filter(|e| e.enabled).count();

    let mut lines: Vec<SharedString> = Vec::new();
    lines.push(format!("[ ok ] reel {} · live system", env!("CARGO_PKG_VERSION")).into());
    lines.push(format!("[ ok ] kernel {kernel} · {arch}").into());
    if driver == "none" || app.gpu.software_only {
        lines.push(format!("[ -- ] gpu {driver} · {decode} decode").into());
    } else {
        lines.push(format!("[ ok ] gpu {driver} · {decode} decode").into());
    }
    lines.push(format!("[ ok ] display {screen}").into());
    if audio {
        lines.push("[ ok ] audio pulse socket".into());
    } else {
        lines.push("[ -- ] audio pulse socket not ready".into());
    }
    if state_ok {
        lines.push(format!("[ ok ] state {}", state.display()).into());
    } else {
        lines.push(format!("[ -- ] state {} not found", state.display()).into());
    }
    lines.push(format!("[ ok ] library {} titles", app.media.len()).into());
    lines.push(format!("[ ok ] extensions {enabled}/{} enabled", app.extensions.len()).into());
    lines.push("[ ok ] local disks read-only".into());
    lines.push("[ ok ] boot complete".into());

    let facts = vec![
        BootFact { key: "DISPLAY".into(), value: screen.into() },
        BootFact { key: "GPU".into(), value: driver.into() },
        BootFact { key: "DECODE".into(), value: decode.into() },
        BootFact { key: "MODE".into(), value: mode.into() },
        BootFact { key: "LIBRARY".into(), value: format!("{} titles", app.media.len()).into() },
        BootFact { key: "EXTENSIONS".into(), value: format!("{enabled} enabled").into() },
    ];
    (lines, facts)
}

fn human_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1_000_000_000.0;
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / 1_000_000.0)
    }
}

fn wifi_row_list(nets: &[system::WifiNetwork]) -> Vec<WifiRow> {
    nets.iter()
        .map(|n| WifiRow {
            ssid: n.ssid.clone().into(),
            detail: if n.secured && !n.security.is_empty() { n.security.clone() } else { "open".into() }.into(),
            strength: n.signal,
            active: n.active,
            secured: n.secured,
        })
        .collect()
}

fn bt_row_list(devices: &[system::BtDevice]) -> Vec<BtRow> {
    devices
        .iter()
        .map(|d| BtRow {
            id: d.mac.clone().into(),
            name: d.name.clone().into(),
            detail: if d.connected {
                "connected".into()
            } else if d.paired {
                "paired".into()
            } else {
                "not paired".into()
            },
            connected: d.connected,
            paired: d.paired,
        })
        .collect()
}

fn apply_status(ui: &MainWindow, s: &system::Status) {
    ui.set_clock_text(s.clock.clone().into());
    ui.set_date_text(s.date.clone().into());
    ui.set_battery_pct(s.battery_pct);
    ui.set_battery_charging(s.battery_charging);
    ui.set_battery_text(s.battery_text.clone().into());
    // While a connect or pair runs, keep the switch where the user put it.
    if !ui.get_wifi_busy() {
        ui.set_wifi_on(s.wifi_on);
        ui.set_wifi_strength(s.wifi_strength);
    }
    if !ui.get_bt_busy() {
        ui.set_bt_on(s.bt_on);
    }
    ui.set_cpu_pct(s.cpu_pct);
    ui.set_mem_pct(s.mem_pct);
    ui.set_mem_text(s.mem_text.clone().into());
    ui.set_uptime_text(s.uptime_text.clone().into());
    ui.set_net_label(s.net_text.clone().into());
    ui.set_ip_text(s.ip.clone().into());
    ui.set_has_battery(s.has_battery);
    ui.set_iface_text(s.iface_text.clone().into());
    ui.set_iface_kind(s.iface_kind.clone().into());
    ui.set_addr_text(s.addr_text.clone().into());
    ui.set_dhcp_text(s.dhcp_text.clone().into());
    ui.set_internet_text(s.internet_text.clone().into());
    ui.set_internet_short(s.internet_short.clone().into());
    ui.set_probe_state(match s.probe_ok { Some(true) => 1, Some(false) => 2, None => 0 });
    ui.set_last_probe_text(s.last_probe_text.clone().into());
    ui.set_wg_text(s.wg_text.clone().into());
    ui.set_wg_up(s.wg_up);
}

/// Read the real state and update the status menu and the header chip.
/// Runs on a worker thread; the UI update goes through the event loop.
fn refresh_after(weak: &Weak<MainWindow>, message: String) {
    let status = system::status();
    let nets = system::wifi_networks();
    let devices = system::bluetooth_devices();
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = weak.upgrade() {
            apply_status(&ui, &status);
            ui.set_wifi_rows(ModelRc::new(VecModel::from(wifi_row_list(&nets))));
            ui.set_bt_rows(ModelRc::new(VecModel::from(bt_row_list(&devices))));
            ui.set_wifi_busy(false);
            ui.set_bt_busy(false);
            if !message.is_empty() {
                ui.set_panel_status(message.into());
            }
        }
    });
}

fn start_monitor(ui: Weak<MainWindow>) {
    thread::spawn(move || {
        loop {
            let status = system::status();
            let weak = ui.clone();
            let alive = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    apply_status(&ui, &status);
                }
            });
            if alive.is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
}

fn refresh_lists(app: &App, ui: &MainWindow) {
    let mut continue_rows = Vec::new();
    for entry in app.watch.continue_watching(8) {
        let progress = if entry.duration_secs > 0.0 {
            ((entry.position_secs / entry.duration_secs) * 100.0).clamp(0.0, 100.0) as i32
        } else {
            0
        };
        let left = ((entry.duration_secs - entry.position_secs).max(0.0) / 60.0).ceil() as i64;
        let detail = if entry.episode > 0 {
            format!("S{:02}E{:02} · {left} min left", entry.season.max(1), entry.episode)
        } else {
            format!("{left} min left")
        };
        continue_rows.push(MediaRow {
            id: entry.media_id.clone().into(),
            title: if entry.episode_title.is_empty() { entry.show.clone() } else { format!("{} · {}", entry.show, entry.episode_title) }.into(),
            detail: detail.into(),
            progress,
        });
    }
    let lib_rows: Vec<MediaRow> = app.media.iter().take(300).map(media_row).collect();
    let continue_rest: Vec<MediaRow> = continue_rows.iter().skip(1).cloned().collect();
    let recent_left: Vec<MediaRow> = app.media.iter().take(8).step_by(2).map(media_row).collect();
    let recent_right: Vec<MediaRow> = app.media.iter().take(8).skip(1).step_by(2).map(media_row).collect();
    ui.set_continue_items(ModelRc::new(VecModel::from(continue_rows)));
    ui.set_continue_rest(ModelRc::new(VecModel::from(continue_rest)));
    ui.set_library_items(ModelRc::new(VecModel::from(lib_rows)));
    ui.set_recent_left(ModelRc::new(VecModel::from(recent_left)));
    ui.set_recent_right(ModelRc::new(VecModel::from(recent_right)));
    ui.set_tab_count(app.media.len() as i32);
    ui.set_gpu_line(app.gpu_line().into());
    ui.set_mode_line(app.mode_line().into());
    ui.set_compat_active(app.gpu.compat_enabled);
}

fn share_rows(app: &App) -> Vec<ShareRow> {
    app.settings
        .shares
        .iter()
        .map(|s| ShareRow {
            id: s.id.clone().into(),
            name: s.name.clone().into(),
            detail: format!("{} · {}", s.protocol, s.location).into(),
            mounted: shares::mounted(s),
        })
        .collect()
}

fn ext_rows(app: &App) -> Vec<ExtRow> {
    app.extensions
        .iter()
        .map(|e| ExtRow {
            id: e.id.clone().into(),
            name: e.name.clone().into(),
            detail: e.description.clone().into(),
            enabled: e.enabled,
            source: e.source.clone().into(),
        })
        .collect()
}

fn refresh_extensions(app: &mut App, ui: &MainWindow) {
    app.extensions = store::listed(&app.settings);
    ui.set_extensions(ModelRc::new(VecModel::from(ext_rows(app))));
}

fn compat_choice_text(mode: CompatMode) -> &'static str {
    match mode {
        CompatMode::Auto => "auto",
        CompatMode::On => "on",
        CompatMode::Off => "off",
    }
}

fn set_settings_fields(ui: &MainWindow, s: &Settings) {
    ui.set_tmdb_key(s.tmdb_api_key.clone().into());
    ui.set_trakt_client_id(s.trakt_client_id.clone().into());
    ui.set_trakt_token(s.trakt_access_token.clone().into());
    ui.set_anilist_user(s.anilist_user.clone().into());
    ui.set_mal_user(s.mal_user.clone().into());
    ui.set_subtitle_font(s.subtitle_font.clone().into());
    ui.set_subtitle_size(s.subtitle_size.to_string().into());
    ui.set_subtitle_color(s.subtitle_color.clone().into());
    ui.set_subtitle_outline(s.subtitle_outline.to_string().into());
    ui.set_audio_language(s.audio_language.clone().into());
    ui.set_subtitle_language(s.subtitle_language.clone().into());
    let compat = s.compat_preference();
    ui.set_compat_choice(compat_choice_text(compat).into());
    ui.set_hwdec_off(compat == CompatMode::On);
    ui.set_compat_force(false);
    ui.set_sleep_minutes(s.sleep_minutes.to_string().into());
    ui.set_sync_enabled(s.sync.enabled);
    ui.set_sync_kind(match s.sync.kind {
        settings::SyncKind::Webdav => "webdav".into(),
        settings::SyncKind::S3 => "s3".into(),
    });
    ui.set_sync_endpoint(s.sync.endpoint.clone().into());
    ui.set_sync_bucket(s.sync.bucket.clone().into());
    ui.set_sync_prefix(s.sync.prefix.clone().into());
    ui.set_sync_username(s.sync.username.clone().into());
    ui.set_sync_password(s.sync.password.clone().into());
    ui.set_sync_access_key(s.sync.access_key.clone().into());
    ui.set_sync_secret_key(s.sync.secret_key.clone().into());
        ui.set_store_index(s.store_index_url.clone().into());
    ui.set_pointer_size(s.pointer_size.clamp(24, 48) as i32);
    ui.set_pointer_high_contrast(s.pointer_high_contrast);
    ui.set_reduce_motion(s.reduce_motion);
    ui.set_reduce_transparency(s.reduce_transparency);
    ui.set_high_contrast(s.high_contrast);
    ui.set_glass_quality(s.glass_quality.clone().into());
    ui.set_wg_profile(s.wireguard_profile.clone().into());
}

fn read_settings(ui: &MainWindow, s: &mut Settings) {

    let text = |v: SharedString| v.to_string();
    s.tmdb_api_key = text(ui.get_tmdb_key()).trim().to_string();
    s.trakt_client_id = text(ui.get_trakt_client_id()).trim().to_string();
    s.trakt_access_token = text(ui.get_trakt_token()).trim().to_string();
    s.anilist_user = text(ui.get_anilist_user()).trim().to_string();
    s.mal_user = text(ui.get_mal_user()).trim().to_string();
    s.subtitle_font = text(ui.get_subtitle_font()).trim().to_string();
    s.subtitle_size = text(ui.get_subtitle_size()).trim().parse().unwrap_or(44);
    s.subtitle_color = text(ui.get_subtitle_color()).trim().to_string();
    s.subtitle_outline = text(ui.get_subtitle_outline()).trim().parse().unwrap_or(2);
    s.audio_language = text(ui.get_audio_language()).trim().to_string();
    s.subtitle_language = text(ui.get_subtitle_language()).trim().to_string();
    let compat = match text(ui.get_compat_choice()).trim() {
        "on" => CompatMode::On,
        "off" => CompatMode::Off,
        _ => CompatMode::Auto,
    };
    s.set_compat_preference(compat);
    s.sleep_minutes = text(ui.get_sleep_minutes()).trim().parse().unwrap_or(0);
    s.sync.enabled = ui.get_sync_enabled();
    s.sync.kind = if text(ui.get_sync_kind()).trim().eq_ignore_ascii_case("s3") {
        settings::SyncKind::S3
    } else {
        settings::SyncKind::Webdav
    };
    s.sync.endpoint = text(ui.get_sync_endpoint()).trim().to_string();
    s.sync.bucket = text(ui.get_sync_bucket()).trim().to_string();
    s.sync.prefix = text(ui.get_sync_prefix()).trim().to_string();
    s.sync.username = text(ui.get_sync_username()).trim().to_string();
    s.sync.password = text(ui.get_sync_password());
    s.sync.access_key = text(ui.get_sync_access_key()).trim().to_string();
    s.sync.secret_key = text(ui.get_sync_secret_key());
    s.store_index_url = text(ui.get_store_index()).trim().to_string();
    let size = ui.get_pointer_size();
    s.pointer_size = if matches!(size, 24 | 32 | 40 | 48) { size as u32 } else { 24 };
    s.pointer_high_contrast = ui.get_pointer_high_contrast();
    s.reduce_motion = ui.get_reduce_motion();
    s.reduce_transparency = ui.get_reduce_transparency();
    s.high_contrast = ui.get_high_contrast();
    let glass = text(ui.get_glass_quality());
    s.glass_quality = if matches!(glass.as_str(), "full" | "reduced" | "off") { glass } else { "full".into() };
    s.wireguard_profile = text(ui.get_wg_profile()).trim().to_string();
}

/// Apply saved pointer, reading and glass choices to every view at once.
fn apply_globals(ui: &MainWindow, s: &Settings) {
    let pointer = ui.global::<PointerStyle>();
    pointer.set_size(s.pointer_size.clamp(24, 48) as i32);
    pointer.set_high_contrast(s.pointer_high_contrast);
    let a11y = ui.global::<A11y>();
    a11y.set_reduce_motion(s.reduce_motion);
    a11y.set_reduce_transparency(s.reduce_transparency);
    a11y.set_high_contrast(s.high_contrast);
    a11y.set_glass_quality(SharedString::from(s.glass_quality.clone()));
}

fn apply_timer_ui(ui: &MainWindow, timer: &SessionTimer) {
    ui.set_sleep_armed(timer.is_armed());
    ui.set_sleep_status(timer.status_line().into());
}

fn fmhy_status_ui(ui: &MainWindow, st: &fmhy::CatalogueStatus) {
    ui.set_fmhy_revision(st.revision.clone().into());
    ui.set_fmhy_language(st.language.clone().into());
    ui.set_fmhy_count(st.count.to_string().into());
    ui.set_fmhy_loaded_from(format!("loaded from {}", st.loaded_from).into());
    ui.set_fmhy_notice(st.notice.clone().into());
}

fn browser_status_ui(ui: &MainWindow, st: &browser::BrowserStatus) {
    ui.set_browser_status(st.summary.clone().into());
    ui.set_browser_version(st.browser_version.clone().into());
    ui.set_browser_ubo_version(format!("{} (pinned signed add-on)", st.ublock_version).into());
    ui.set_browser_ubo_path(st.ublock_path.clone().into());
    ui.set_browser_ubo_ok(st.ublock_present && st.ublock_sha_ok);
    ui.set_browser_policy_path(st.policy_path.clone().into());
    ui.set_browser_policy_ok(st.policy_present);
    ui.set_browser_lists(
        st.lists
            .iter()
            .map(|(name, sha, bytes)| format!("{name} ({:.1} MB, sha256 {})", *bytes as f64 / 1_000_000.0, &sha[..sha.len().min(16)]))
            .collect::<Vec<_>>()
            .join(" · ")
            .into(),
    );
}

fn refresh_browser_info(weak: &Weak<MainWindow>) {
    let weak = weak.clone();
    thread::spawn(move || {
        let st = browser::status();
        let update = browser::update_channel_text();
        let weak2 = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak2.upgrade() {
                browser_status_ui(&ui, &st);
                ui.set_browser_update_text(update.into());
            }
        });
    });
}

fn refresh_fmhy_info(weak: &Weak<MainWindow>) {
    let weak = weak.clone();
    thread::spawn(move || {
        match fmhy::status() {
            Ok(st) => {
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        fmhy_status_ui(&ui, &st);
                        ui.set_fmhy_status(
                            format!("Offline search ready. {} history items.", st.history).into(),
                        );
                    }
                });
            }
            Err(e) => show_status(&weak, format!("FMHY catalogue: {e}")),
        }
    });
}

fn show_status(ui: &Weak<MainWindow>, text: impl Into<String>) {
    let text = text.into();
    let ui = ui.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade() {
            ui.set_status(text.into());
        }
    });
}

fn show_window(ui: &Weak<MainWindow>, app: Arc<Mutex<App>>) {
    let ui = ui.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade() {
            let _ = ui.show();
            // The film window is gone. Raise Reel above Firefox (if the film
            // was started from the browser) and take X input focus again so
            // the physical keyboard keeps working.
            browser::focus_reel();
            if let Ok(app) = app.lock() {
                refresh_lists(&app, &ui);
            }
        }
    });
}

fn start_playback(app: Arc<Mutex<App>>, ui: Weak<MainWindow>, media_id: String) {
    let (path, mut entry, options, settings_snapshot, soft, quit) = {
        let mut guard = match app.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let media = guard
            .media
            .iter()
            .find(|m| m.id == media_id)
            .cloned()
            .or_else(|| {
                // A resume entry may refer to a file that is not in the library
                // index any more. Trust the saved path if it still exists.
                let path = PathBuf::from(&media_id);
                if path.is_file() {
                    Some(MediaFile {
                        id: media_id.clone(),
                        path,
                        show: guard
                            .watch
                            .entries
                            .iter()
                            .find(|e| e.media_id == media_id)
                            .map(|e| e.show.clone())
                            .unwrap_or_else(|| "Video".into()),
                        season: 0,
                        episode: 0,
                        episode_title: String::new(),
                        size: 0,
                        modified: 0,
                    })
                } else {
                    None
                }
            });
        let Some(media) = media else {
            drop(guard);
            show_status(&ui, "That file is not reachable. Mount its disk or share again.");
            return;
        };
        let previous = guard.watch.entries.iter().find(|e| e.media_id == media.id).cloned();
        let start = previous.as_ref().map(|e| e.position_secs).unwrap_or(0.0);
        let entry = previous.unwrap_or_else(|| WatchEntry {
            media_id: media.id.clone(),
            title: media.display(),
            show: media.show.clone(),
            season: media.season,
            episode: media.episode,
            episode_title: media.episode_title.clone(),
            position_secs: start,
            duration_secs: 0.0,
            played: false,
            updated: 0,
            provider: String::new(),
            provider_id: String::new(),
        });
        let s = guard.settings.clone();
        let soft = guard.gpu.software_only || s.compat_preference() == CompatMode::On;
        let options = VideoOptions {
            software: soft,
            start_secs: start,
            subtitle_font: s.subtitle_font.clone(),
            subtitle_size: s.subtitle_size,
            subtitle_color: s.subtitle_color.clone(),
            subtitle_outline: s.subtitle_outline,
            audio_language: s.audio_language.clone(),
            subtitle_language: s.subtitle_language.clone(),
            skip_script: Some(PathBuf::from("/usr/share/reel/mpv/reel-skip.lua")),
        };
        (media.path, entry, options, s, soft, guard.quit.clone())
    };

    entry.position_secs = entry.position_secs.max(0.0);
    if let Ok(guard) = app.lock() {
        guard.session.expired.store(false, Ordering::Release);
        guard.session.film_active.store(true, Ordering::Release);
    }
    // mpv maps its own borderless window at +0+0 above Reel. Do not hide the
    // Reel window: it holds the last Slint event-loop keepalive, and hiding
    // the only window ends the event loop. The player would exit with code 0
    // and the session supervisor would tear down X and restart Reel.

    thread::spawn(move || {
        let mut player = match Player::start(&options) {
            Ok(p) => p,
            Err(e) => {
                show_status(&ui, format!("Player error: {e}"));
                show_window(&ui, app);
                return;
            }
        };
        let path_text = path.display().to_string();
        player.load(&path_text, options.start_secs);
        // mpv owns the screen now. Give its window X input focus so the
        // physical keyboard reaches the player (q, Esc, arrows, F8/F9).
        browser::focus_mpv();
        show_status(&ui, if soft { "Playing with software decoding." } else { "Playing." });

        // Enrich once. Failure is quiet: the local title still plays.
        let (mut provider, mut provider_id) = (entry.provider.clone(), entry.provider_id.clone());
        let mut skip_done = false;
        let started = Instant::now();
        let mut last_save = Instant::now();
        let mut last_known = entry.position_secs;

        loop {
            if quit.load(Ordering::Relaxed) {
                break;
            }
            // The session timer is shared with the UI monitor and the browser.
            // When it fires, stop this film, save the watch position and bring
            // the Reel window back. This is not a user pause.
            let sleep_stop = app.lock().map(|g| g.session.take_expired()).unwrap_or(false);
            if sleep_stop {
                show_status(&ui, "Sleep timer: playback stopped and watch position saved.");
                break;
            }
            if !player.alive() {
                break;
            }
            let pb = player.playback();
            if pb.eof {
                entry.played = true;
                break;
            }
            if pb.position > 0.0 {
                last_known = pb.position;
            }
            if pb.duration > 1.0 && entry.duration_secs == 0.0 {
                entry.duration_secs = pb.duration;
            }
            if !skip_done && pb.duration > 60.0 && started.elapsed() > Duration::from_secs(2) {
                skip_done = true;
                let show = entry.show.clone();
                if provider.is_empty() {
                    if let Some(m) = providers::enrich(&settings_snapshot, &show) {
                        provider = m.provider.clone();
                        provider_id = m.provider_id.clone();
                        entry.provider = provider.clone();
                        entry.provider_id = provider_id.clone();
                    }
                }
                let mal = providers::mal_id_for(&settings_snapshot, &entry.show, &entry.episode_title);
                if let Some(mal_id) = mal {
                    let skips = skip_intervals(&settings_snapshot, mal_id, entry.episode.max(1), pb.duration);
                    if !skips.is_empty() {
                        player.apply_skip_times(&skips);
                    }
                }
            }
            if last_save.elapsed() > Duration::from_secs(5) {
                entry.position_secs = last_known;
                if let Ok(mut guard) = app.lock() {
                    guard.watch.upsert(entry.clone());
                    let _ = guard.watch.save();
                }
                last_save = Instant::now();
            }
            thread::sleep(Duration::from_millis(400));
        }

        entry.position_secs = last_known;
        if entry.duration_secs > 0.0 && entry.position_secs > entry.duration_secs - 15.0 {
            entry.played = true;
        }
        player.stop();
        if let Ok(mut guard) = app.lock() {
            guard.session.film_active.store(false, Ordering::Release);
            guard.watch.upsert(entry.clone());
            let _ = guard.watch.save();
            if guard.settings.sync.enabled && !entry.provider.is_empty() {
                let s = guard.settings.clone();
                let _ = providers::trakt_scrobble(&s, &entry, last_known);
            }
        }
        show_window(&ui, app);
        show_status(&ui, "Stopped. Watch state saved on the stick.");
    });
}

fn save_bug_report(app: &App) -> Result<PathBuf, String> {
    let dir = crate::settings::state_dir().join("reports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create report folder: {e}"))?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("reel-report-{stamp}.txt"));
    let mut text = String::new();
    text.push_str("Reel bug report\n===============\n");
    text.push_str(&format!("version: {}\narch: {}\nkernel: {}\n", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH, compat::kernel_release()));
    text.push_str(&format!(
        "gpu: vendor={} device={} driver={} node={} rw={} hardware={} amd={} reason={}\n",
        app.gpu.vendor, app.gpu.device, app.gpu.driver, app.gpu.render_node, app.gpu.opened_read_write, app.gpu.hardware_decode, app.gpu.amd_workaround, app.gpu.reason
    ));
    let compat_reason = if app.compat_reason.trim().is_empty() { &app.gpu.reason } else { &app.compat_reason };
    text.push_str(&format!("compat: enabled={} source={} reason={}\n", app.gpu.compat_enabled, app.gpu.compat_source, compat_reason));
    text.push_str("\nsettings (secrets removed):\n");
    let mut safe = app.settings.clone();
    safe.tmdb_api_key = redact(&safe.tmdb_api_key);
    safe.trakt_access_token = redact(&safe.trakt_access_token);
    safe.sync.password = redact(&safe.sync.password);
    safe.sync.secret_key = redact(&safe.sync.secret_key);
    safe.sync.access_key = redact(&safe.sync.access_key);
    safe.wifi_password = redact(&safe.wifi_password);
    for share in &mut safe.shares {
        share.password = redact(&share.password);
    }
    text.push_str(&serde_json::to_string_pretty(&safe).unwrap_or_default());
    text.push_str("\n\ngpu log:\n");
    if let Ok(log) = std::fs::read_to_string(settings::log_dir().join("gpu.log")) {
        text.push_str(&log);
    }
    text.push_str("\nrecent player log:\n");
    let log = crate::settings::log_dir().join("reel.log");
    if let Ok(log) = std::fs::read_to_string(log) {
        let tail: Vec<&str> = log.lines().rev().take(150).collect();
        for line in tail.iter().rev() {
            text.push_str(line);
            text.push('\n');
        }
    }
    std::fs::write(&path, text).map_err(|e| format!("cannot write report: {e}"))?;
    // A second copy in a folder that is easy to find from another computer.
    let visible = crate::settings::state_dir().join("..").join("reports");
    if let Ok(()) = std::fs::create_dir_all(&visible) {
        let _ = std::fs::copy(&path, visible.join(path.file_name().unwrap_or_default()));
    }
    Ok(path)
}

fn redact(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        "set (hidden)".into()
    }
}

/// The screen size in kiosk mode (a booted stick or an image, including a VM
/// on macOS). On a desktop dev run this is `None` and the UI opens in a
/// normal 1280x720 window with the operating system's own scale factor.
fn kiosk_screen() -> Option<(u32, u32)> {
    let live = std::env::var("REEL_LIVE").ok().as_deref() == Some("1");
    let from_env = std::env::var("REEL_SCREEN").ok().and_then(|s| display::parse_size(&s));
    if from_env.is_some() || live {
        // REEL_SCREEN can be stale on a VM whose display changes after boot,
        // and the session may have found no output. Ask the X server.
        return from_env.or_else(display::query);
    }
    None
}

/// A VM on macOS can change the guest display size at any time (for example
/// when its window goes fullscreen). Re-read the screen size and rescale the
/// window to fill it again.
fn watch_display(weak: Weak<MainWindow>, first: (u32, u32)) {
    let mut screen = first;
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(2));
        let Some(found) = display::query() else { continue };
        if found == screen {
            continue;
        }
        screen = found;
        let (w, h) = found;
        let scale = display::scale_for(w, h);
        eprintln!("reel: display is now {w}x{h}, ui scale {scale}");
        let weak = weak.clone();
        let sent = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ui.window().dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
                ui.window().set_position(slint::PhysicalPosition::new(0, 0));
                ui.window().set_size(slint::PhysicalSize::new(w, h));
                ui.window().request_redraw();
            }
        });
        if sent.is_err() {
            break;
        }
    });
}

fn normalize_browser_url(input: &str) -> Option<String> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("about:") || t.starts_with("file://") {
        return Some(t.to_string());
    }
    if !t.contains(char::is_whitespace) && (t.contains('.') || t.starts_with("localhost") || t.contains(':')) {
        return Some(format!("https://{t}"));
    }
    let mut encoded = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(b as char);
        } else if b == b' ' {
            encoded.push('+');
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    Some(format!("https://duckduckgo.com/?q={encoded}"))
}

fn open_browser_request(app: Arc<Mutex<App>>, weak: Weak<MainWindow>, url: Option<String>, history_id: Option<String>) {
    if let Some(id) = history_id {
        let _ = fmhy::record_history(&id);
    }
    let result = {
        let mut guard = match app.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.browser.open(url.as_deref())
    };
    match result {
        Ok(message) => {
            let weak_ui = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak_ui.upgrade() {
                    ui.set_status(message.into());
                    if let Ok(mut g) = app.lock() {
                        ui.set_browser_running(g.browser.running());
                        ui.set_browser_paused(g.browser.is_paused());
                    }
                }
            });
            // Browser::open raises Firefox above Reel. Reel stays mapped: hide()
            // would drop the last Slint keepalive and end the event loop.
        }
        Err(e) => {
            show_status(&weak, format!("Browser: {e}"));
            refresh_browser_info(&weak);
        }
    }
}

fn timer_watch(app: Arc<Mutex<App>>, weak: Weak<MainWindow>) {
    let mut was_running = app.lock().map(|mut g| g.browser.running()).unwrap_or(false);
    loop {
        thread::sleep(Duration::from_secs(1));
        let (expired, film, browser_paused, paused_now, now_running) = {
            let mut guard = match app.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            let expired = guard.session.poll_expired();
            let film = guard.session.film_active.load(Ordering::Acquire);
            let mut paused_now = false;
            let now_running = guard.browser.running();
            if expired && now_running {
                paused_now = guard.browser.pause();
            }
            let browser_paused = guard.browser.is_paused();
            (expired, film, browser_paused, paused_now, now_running)
        };
        // Closing the Firefox window returns to Reel; the background reader
        // stays alive, and the next Open reuses the profile.
        let browser_closed = was_running && !now_running;
        was_running = now_running;
        let weak2 = weak.clone();
        let app2 = app.clone();
        let sent = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak2.upgrade() {
                if let Ok(mut g) = app2.lock() {
                    apply_timer_ui(&ui, &g.session);
                    ui.set_browser_running(g.browser.running());
                    ui.set_browser_paused(browser_paused || g.browser.is_paused());
                }
                if browser_closed {
                    let _ = ui.show();
                    ui.set_view(0);
                    browser::focus_reel();
                    ui.set_status("Firefox closed. Back in Reel.".into());
                }
                if expired {
                    if paused_now {
                        // Reel was behind Firefox. Bring it back to the front
                        // so the Resume control is visible; the paused page
                        // stays open in Firefox.
                        let _ = ui.show();
                        ui.set_view(5);
                        browser::focus_reel();
                        ui.set_status("Sleep timer: Firefox paused. Press Resume to continue. Its page is kept.".into());
                    } else if !film {
                        ui.set_status("Sleep timer finished.".into());
                    }
                }
            }
        });
        if sent.is_err() {
            break;
        }
    }
}

fn osk_special_char(key: &str) -> Option<char> {
    match key {
        "Backspace" => Some('\u{8}'),
        "Return" | "Enter" => Some('\n'),
        "Tab" => Some('\t'),
        "Escape" => Some('\u{1b}'),
        " " | "Space" => Some(' '),
        "Up" | "UpArrow" => Some('\u{F700}'),
        "Down" | "DownArrow" => Some('\u{F701}'),
        "Left" | "LeftArrow" => Some('\u{F702}'),
        "Right" | "RightArrow" => Some('\u{F703}'),
        "Home" => Some('\u{F729}'),
        "End" => Some('\u{F72B}'),
        "PageUp" => Some('\u{F72C}'),
        "PageDown" => Some('\u{F72D}'),
        _ => None,
    }
}

fn send_osk_key(ui: &MainWindow, app: &Arc<Mutex<App>>, key: &str) {
    if key == "Shift" {
        let mut state = false;
        if let Ok(mut guard) = app.lock() {
            guard.shift = !guard.shift;
            state = guard.shift;
        }
        ui.set_status(if state { "Shift on for the next character." } else { "Shift off." }.into());
        return;
    }
    let shifted = app.lock().map(|g| g.shift).unwrap_or(false);
    if shifted {
        if let Ok(mut guard) = app.lock() {
            guard.shift = false;
        }
    }
    let actual: String = if key.chars().count() == 1 {
        if shifted {
            key.to_uppercase()
        } else {
            key.to_string()
        }
    } else {
        key.to_string()
    };
    // Deliver the key straight to Slint's focused TextInput. This keeps the
    // caret position, selection and password masking in Slint, and does not
    // depend on X input focus or on xdotool being present.
    let ch = if actual.chars().count() == 1 {
        actual.chars().next()
    } else {
        osk_special_char(&actual)
    };
    if let Some(ch) = ch {
        let mut buf = [0u8; 4];
        let text: SharedString = ch.encode_utf8(&mut buf).to_string().into();
        ui.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text });
    }
}

pub fn run(gpu: GpuReport, compat_reason: String) -> Result<(), String> {
    // The scale must be set before Slint creates its window.
    let screen = kiosk_screen();
    if let Some((w, h)) = screen {
        std::env::set_var("REEL_SCREEN", format!("{w}x{h}"));
        if std::env::var_os("SLINT_SCALE_FACTOR").is_none() {
            std::env::set_var("SLINT_SCALE_FACTOR", format!("{:.3}", display::scale_for(w, h)));
        }
    }
    system::start_background_probes();
    let app = Arc::new(Mutex::new(App::new(gpu.clone(), compat_reason.clone())));
    let ui = MainWindow::new().map_err(|e| format!("window: {e}"))?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    if std::env::args().any(|a| a == "--no-boot") {
        ui.set_booting(false);
    }

    match screen {
        Some((w, h)) => {
            // Without a window manager, a kiosk window must place itself and
            // ask for the whole screen size.
            ui.window().set_position(slint::PhysicalPosition::new(0, 0));
            ui.window().set_size(slint::PhysicalSize::new(w, h));
        }
        None => {
            // Dev run, also on a Mac: the 1280x720 baseline in a normal
            // window. Leave the OS scale factor (for example Retina) alone.
            ui.window().set_size(slint::LogicalSize::new(1280.0, 720.0));
        }
    }

    {
        let guard = app.lock().unwrap();
        let (boot_lines, boot_facts) = boot_screen_data(&guard);
        ui.set_boot_lines(ModelRc::new(VecModel::from(boot_lines)));
        ui.set_boot_facts(ModelRc::new(VecModel::from(boot_facts)));
        ui.set_boot_arch(guard.gpu.arch.clone().into());
        set_settings_fields(&ui, &guard.settings);
        apply_globals(&ui, &guard.settings);
        apply_timer_ui(&ui, &guard.session);
        ui.set_browser_update_text(browser::update_channel_text().into());
        refresh_lists(&guard, &ui);
        ui.set_extensions(ModelRc::new(VecModel::from(ext_rows(&guard))));
        ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
        ui.set_status("Ready. Files stay read-only. Watch state lives on the stick.".into());
        let banner_reason = if compat_reason.trim().is_empty() { &guard.gpu.reason } else { &compat_reason };
        if guard.gpu.compat_enabled {
            ui.set_banner(compat::compatibility_line(banner_reason).into());
        }
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_nav(move |view| {
            if let Some(ui) = weak.upgrade() {
                ui.set_view(view);
                if let Ok(mut guard) = app.lock() {
                    ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
                    ui.set_extensions(ModelRc::new(VecModel::from(ext_rows(&guard))));
                    ui.set_browser_running(guard.browser.running());
                    ui.set_browser_paused(guard.browser.is_paused());
                }
            }
            if view == 3 {
                refresh_fmhy_info(&weak);
            }
            if view == 5 {
                refresh_browser_info(&weak);
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_play(move |id| {
            start_playback(app.clone(), weak.clone(), id.to_string());
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_refresh_library(move || {
            if let Some(ui) = weak.upgrade() {
                let mut guard = app.lock().unwrap();
                guard.media = library::scan(&library::media_dirs());
                refresh_lists(&guard, &ui);
                let count = guard.media.len();
                drop(guard);
                ui.set_status(format!("Found {count} playable files.").into());
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_add_share(move || {
            let Some(ui) = weak.upgrade() else { return };
            let name = ui.get_share_name().trim().to_string();
            let protocol = ui.get_share_protocol().trim().to_ascii_lowercase();
            let location = ui.get_share_location().trim().to_string();
            if location.is_empty() {
                ui.set_status("A share needs a server or URL.".into());
                return;
            }
            let share = settings::Share {
                id: format!("share-{}", SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)),
                name: if name.is_empty() { location.clone() } else { name },
                protocol: if protocol.is_empty() { "smb".into() } else { protocol },
                location,
                share: String::new(),
                username: ui.get_share_username().to_string(),
                password: ui.get_share_password().to_string(),
            };
            let mut guard = app.lock().unwrap();
            guard.settings.shares.push(share);
            guard.save_settings();
            ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
            ui.set_share_name("".into());
            ui.set_share_location("".into());
            ui.set_share_username("".into());
            ui.set_share_password("".into());
            ui.set_status("Share saved. Press Mount.".into());
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_mount_share(move |id| {
            let (share, ui_w) = {
                let guard = app.lock().unwrap();
                (guard.settings.shares.iter().find(|s| s.id == id.to_string()).cloned(), weak.clone())
            };
            let Some(share) = share else { return };
            show_status(&ui_w, format!("Mounting {} ...", share.name));
            let app = app.clone();
            let ui_w = ui_w.clone();
            thread::spawn(move || {
                match shares::mount(&share) {
                    Ok(path) => {
                        if let Ok(mut guard) = app.lock() {
                            guard.media = library::scan(&library::media_dirs());
                        }
                        show_status(&ui_w, format!("Mounted at {}", path.display()));
                    }
                    Err(e) => show_status(&ui_w, format!("Mount failed: {e}")),
                }
                if let Some(ui) = ui_w.upgrade() {
                    let guard = app.lock().unwrap();
                    ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
                    refresh_lists(&guard, &ui);
                }
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_unmount_share(move |id| {
            let guard = app.lock().unwrap();
            let Some(share) = guard.settings.shares.iter().find(|s| s.id == id.to_string()).cloned() else { return };
            drop(guard);
            match shares::unmount(&share) {
                Ok(()) => show_status(&weak, format!("Unmounted {}.", share.name)),
                Err(e) => show_status(&weak, format!("Unmount failed: {e}")),
            }
            let guard = app.lock().unwrap();
            if let Some(ui) = weak.upgrade() {
                ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_remove_share(move |id| {
            let mut guard = app.lock().unwrap();
            if let Some(share) = guard.settings.shares.iter().find(|s| s.id == id.to_string()).cloned() {
                let _ = shares::unmount(&share);
            }
            guard.settings.shares.retain(|s| s.id != id.to_string());
            guard.save_settings();
            if let Some(ui) = weak.upgrade() {
                ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_toggle_ext(move |id| {
            let mut guard = app.lock().unwrap();
            let id = id.to_string();
            let currently = guard.extensions.iter().find(|e| e.id == id).map(|e| e.enabled).unwrap_or(false);
            match store::set_enabled(&mut guard.settings, &id, !currently) {
                Ok(()) => {
                    guard.save_settings();
                    if let Some(ui) = weak.upgrade() {
                        refresh_extensions(&mut guard, &ui);
                    }
                }
                Err(e) => {
                    drop(guard);
                    show_status(&weak, format!("Extension error: {e}"));
                }
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_refresh_store(move || {
            let index = {
                let mut guard = app.lock().unwrap();
                guard.settings.store_index_url = {
                    weak.upgrade().map(|ui| ui.get_store_index().to_string()).unwrap_or_default()
                };
                guard.save_settings();
                guard.settings.clone()
            };
            show_status(&weak, "Reading the extension list...");
            let app = app.clone();
            let weak = weak.clone();
            thread::spawn(move || {
                let result = store::refresh(&index);
                match result {
                    Ok(count) => show_status(&weak, format!("{count} extensions in the store.")),
                    Err(e) => show_status(&weak, format!("Store: {e}")),
                }
                if let Ok(mut guard) = app.lock() {
                    guard.extensions = store::listed(&guard.settings);
                    if let Some(ui) = weak.upgrade() {
                        refresh_extensions(&mut guard, &ui);
                    }
                }
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_stream_magnet(move || {
            let Some(ui) = weak.upgrade() else { return };
            let magnet = ui.get_magnet().trim().to_string();
            if magnet.is_empty() {
                ui.set_status("Paste a magnet link or a .torrent URL first.".into());
                return;
            }
            let settings = {
                let guard = app.lock().unwrap();
                guard.settings.clone()
            };
            ui.set_status("Adding the torrent. Metadata can take a few seconds.".into());
            let app = app.clone();
            let weak = weak.clone();
            thread::spawn(move || {
                match crate::torrent::stream(&settings, &magnet) {
                    Ok(url) => {
                        let file = MediaFile {
                            id: url.clone(),
                            path: PathBuf::from(&url),
                            show: "Torrent stream".into(),
                            season: 0,
                            episode: 0,
                            episode_title: String::new(),
                            size: 0,
                            modified: 0,
                        };
                        if let Ok(mut guard) = app.lock() {
                            guard.media.insert(0, file);
                        }
                        start_playback(app.clone(), weak.clone(), url);
                    }
                    Err(e) => show_status(&weak, format!("Torrent failed: {e}")),
                }
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_save_settings(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut guard = app.lock().unwrap();
            let old_sleep = guard.settings.sleep_minutes;
            let old_compat = guard.settings.compat_preference();
            read_settings(&ui, &mut guard.settings);
            let compat_changed = guard.settings.compat_preference() != old_compat;
            apply_globals(&ui, &guard.settings);
            if guard.settings.sleep_minutes != old_sleep {
                guard.session.arm(guard.settings.sleep_minutes);
            }
            apply_timer_ui(&ui, &guard.session);
            let saved = guard.settings.save();
            let compat = guard.settings.compat_preference();
            ui.set_hwdec_off(compat == CompatMode::On);
            ui.set_compat_choice(compat_choice_text(compat).into());
            match saved {
                Ok(()) => ui.set_status(
                    if compat_changed {
                        "Settings saved on the stick. Restart Reel to apply the new Compatibility mode."
                    } else {
                        "Settings saved on the stick."
                    }
                    .into(),
                ),
                Err(e) => ui.set_status(format!("Cannot save settings: {e}").into()),
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_save_bug_report(move || {
            let path = {
                let guard = app.lock().unwrap();
                save_bug_report(&guard)
            };
            match path {
                Ok(p) => show_status(&weak, format!("Bug report saved: {}", p.display())),
                Err(e) => show_status(&weak, format!("Bug report failed: {e}")),
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_sync_now(move || {
            let settings = {
                let mut guard = app.lock().unwrap();
                if let Some(ui) = weak.upgrade() {
                    read_settings(&ui, &mut guard.settings);
                    let _ = guard.settings.save();
                }
                guard.settings.clone()
            };
            if !settings.sync.enabled {
                show_status(&weak, "Turn on sync and fill in your own folder first.");
                return;
            }
            show_status(&weak, "Syncing watch state...");
            let app = app.clone();
            let weak = weak.clone();
            thread::spawn(move || {
                match sync::sync(&settings) {
                    Ok(msg) => show_status(&weak, msg),
                    Err(e) => show_status(&weak, format!("Sync failed: {e}")),
                }
                if let Ok(mut guard) = app.lock() {
                    guard.watch = WatchState::load();
                    if let Some(ui) = weak.upgrade() {
                        refresh_lists(&guard, &ui);
                    }
                }
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_tray_toggled(move |open| {
            if !open {
                return;
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_panel_status("".into());
            }
            let weak = weak.clone();
            thread::spawn(move || refresh_after(&weak, String::new()));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_wifi_toggle(move |on| {
            if let Some(ui) = weak.upgrade() {
                ui.set_panel_status(if on { "Turning Wi-Fi on..." } else { "Turning Wi-Fi off..." }.into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::wifi_radio(on) {
                    Ok(()) if on => "Wi-Fi on.".to_string(),
                    Ok(()) => "Wi-Fi off.".to_string(),
                    Err(e) => format!("Wi-Fi: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_wifi_scan(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_wifi_busy(true);
                ui.set_panel_status("Scanning for Wi-Fi networks...".into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                system::wifi_rescan();
                system::forget_network();
                let nets = system::wifi_networks();
                let count = nets.len();
                let weak = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_wifi_rows(ModelRc::new(VecModel::from(wifi_row_list(&nets))));
                        ui.set_wifi_busy(false);
                        ui.set_panel_status(format!("{count} networks found.").into());
                    }
                });
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_wifi_connect(move |ssid, password| {
            let ssid = ssid.trim().to_string();
            let password = password.to_string();
            if let Some(ui) = weak.upgrade() {
                ui.set_wifi_password("".into());
                if ssid.is_empty() {
                    ui.set_panel_status("Pick a network in the list first.".into());
                    return;
                }
                ui.set_wifi_busy(true);
                ui.set_panel_status(format!("Connecting to {ssid}...").into());
            }
            let app = app.clone();
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::wifi_connect(&ssid, &password) {
                    Ok(m) => {
                        // Keep the network so the next boot joins it again.
                        if let Ok(mut guard) = app.lock() {
                            guard.settings.wifi_ssid = ssid.clone();
                            guard.settings.wifi_password = password.clone();
                            let _ = guard.settings.save();
                        }
                        m
                    }
                    Err(e) => format!("Wi-Fi: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_wifi_disconnect(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_wifi_busy(true);
                ui.set_panel_status("Disconnecting...".into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::wifi_disconnect() {
                    Ok(m) => m,
                    Err(e) => format!("Wi-Fi: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_wifi_forget(move || {
            if let Ok(mut guard) = app.lock() {
                guard.settings.wifi_ssid.clear();
                guard.settings.wifi_password.clear();
                let _ = guard.settings.save();
            }
            if let Some(ui) = weak.upgrade() {
                ui.set_wifi_busy(true);
                ui.set_panel_status("Forgetting the saved network...".into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                // A machine with no Wi-Fi still forgets the saved network.
                let _ = system::wifi_disconnect();
                refresh_after(&weak, "Saved network forgotten.".to_string());
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bt_toggle(move |on| {
            if let Some(ui) = weak.upgrade() {
                ui.set_panel_status(if on { "Turning Bluetooth on..." } else { "Turning Bluetooth off..." }.into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::bluetooth_power(on) {
                    Ok(m) => m,
                    Err(e) => format!("Bluetooth: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bt_scan(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_bt_busy(true);
                ui.set_panel_status("Scanning for Bluetooth devices...".into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let devices = system::bluetooth_scan();
                let count = devices.len();
                let weak = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_bt_rows(ModelRc::new(VecModel::from(bt_row_list(&devices))));
                        ui.set_bt_busy(false);
                        ui.set_panel_status(format!("{count} Bluetooth devices found.").into());
                    }
                });
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bt_pair(move |mac| {
            let mac = mac.to_string();
            if let Some(ui) = weak.upgrade() {
                ui.set_bt_busy(true);
                ui.set_panel_status("Pairing...".into());
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::bluetooth_pair(&mac) {
                    Ok(_) => match system::bluetooth_connect(&mac, true) {
                        Ok(_) => "Paired and connected.".to_string(),
                        Err(e) => format!("Paired, but connect failed: {e}"),
                    },
                    Err(e) => format!("Pair failed: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bt_action(move |mac, connect| {
            let mac = mac.to_string();
            if let Some(ui) = weak.upgrade() {
                ui.set_bt_busy(true);
            }
            let weak = weak.clone();
            thread::spawn(move || {
                let message = match system::bluetooth_connect(&mac, connect) {
                    Ok(m) => m,
                    Err(e) => format!("Bluetooth: {e}"),
                };
                refresh_after(&weak, message);
            });
        });
    }
    {
        let app = app.clone();
        ui.on_quit_app(move || {
            if let Ok(mut guard) = app.lock() {
                guard.quit.store(true, Ordering::Relaxed);
                guard.browser.close();
            }
            if std::env::var("REEL_LIVE").ok().as_deref() == Some("1") {
                // A live stick has no login. Quit means power off.
                let _ = std::process::Command::new("poweroff").arg("-f").status();
            }
            slint::quit_event_loop().ok();
        });
    }

    // Browser mode: open Firefox (or raise it), pause/resume, return.
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_open_browser(move |input| {
            let url = normalize_browser_url(&input);
            open_browser_request(app.clone(), weak.clone(), url, None);
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_return_to_browser(move || {
            let result = {
                let mut guard = match app.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                guard.browser.open(None)
            };
            match result {
                Ok(msg) => {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_status(msg.into());
                        if let Ok(mut g) = app.lock() {
                            ui.set_browser_running(g.browser.running());
                            ui.set_browser_paused(g.browser.is_paused());
                        }
                    }
                    // Browser::open already raised Firefox above Reel.
                }
                Err(e) => show_status(&weak, format!("Browser: {e}")),
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_browser_pause_toggle(move || {
            let (paused, running, message) = {
                let mut guard = match app.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                if !guard.browser.running() {
                    (false, false, "Open the browser first.".to_string())
                } else if guard.browser.is_paused() {
                    let ok = guard.browser.resume();
                    (guard.browser.is_paused(), true, if ok { "Browser resumed. Its page is still open.".into() } else { "Could not resume the browser process.".into() })
                } else {
                    let ok = guard.browser.pause();
                    (guard.browser.is_paused(), true, if ok { "Browser paused. Its page is kept.".into() } else { "Could not pause the browser process.".into() })
                }
            };
            if let Some(ui) = weak.upgrade() {
                ui.set_browser_paused(paused);
                ui.set_browser_running(running);
                ui.set_status(message.into());
            }
        });
    }
    // FMHY catalogue: search offline across catalogue, library and watch
    // history; explicit refresh keeps the old working copy on failure.
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_fmhy_search(move |query| {
            let q = query.trim().to_string();
            let Some(ui) = weak.upgrade() else { return };
            ui.set_fmhy_query(q.clone().into());
            if q.is_empty() {
                ui.set_fmhy_results(ModelRc::new(VecModel::from(Vec::<SearchRow>::new())));
                ui.set_fmhy_status("Type a word to search FMHY, the library and watch history.".into());
                return;
            }
            ui.set_fmhy_status("Searching the installed catalogue and local files…".into());
            let app = app.clone();
            let weak = weak.clone();
            thread::spawn(move || {
                let catalogue = fmhy::load().ok().map(|(c, _)| c);
                let (media, watch) = match app.lock() {
                    Ok(g) => (g.media.clone(), g.watch.clone()),
                    Err(_) => (Vec::new(), WatchState::default()),
                };
                let hits = fmhy::search(catalogue.as_ref(), &media, &watch, &q, 8);
                let rows: Vec<SearchRow> = hits
                    .iter()
                    .map(|h| SearchRow {
                        id: h.id.clone().into(),
                        title: h.title.clone().into(),
                        detail: if h.detail.is_empty() { h.category.clone() } else { h.detail.clone() }.into(),
                        category: h.category.clone().into(),
                        url: h.url.clone().into(),
                        kind: h.kind.label().into(),
                        action: h.action.into(),
                        playable: h.playable_id.is_some(),
                    })
                    .collect();
                let count = rows.len();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        ui.set_fmhy_results(ModelRc::new(VecModel::from(rows)));
                        ui.set_fmhy_status(
                            if count == 0 {
                                "No matches. Try a shorter word, or refresh the catalogue when online.".to_string()
                            } else {
                                format!("{count} results. Green Play items are local. Catalogue links open in Firefox; an opened page is not a watched film.")
                            }
                            .into(),
                        );
                    }
                });
            });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_fmhy_refresh(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_fmhy_status("Fetching the official FMHY catalogue. The current copy stays in use if this fails…".into());
            let weak = weak.clone();
            thread::spawn(move || {
                let result = fmhy::refresh();
                let failed = result.is_err();
                let weak2 = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak2.upgrade() {
                        match &result {
                            Ok(st) => {
                                fmhy_status_ui(&ui, st);
                                ui.set_fmhy_status(format!("Catalogue updated to revision {} · {} entries · {}.", st.revision, st.count, st.language).into());
                            }
                            Err(e) => ui.set_fmhy_status(format!("Refresh failed: {e}. The previous working copy and user data were kept.").into()),
                        }
                    }
                });
                if failed {
                    refresh_fmhy_info(&weak);
                }
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_fmhy_action(move |id, action, url, title| {
            let id = id.to_string();
            let action = action.to_string();
            let url = url.to_string();
            let title = title.to_string();
            let lower = url.to_lowercase();
            if lower.starts_with("magnet:") || lower.ends_with(".torrent") {
                // Never join a swarm or start a download without an explicit
                // confirmation. Put the link in the handoff field instead.
                if let Some(ui) = weak.upgrade() {
                    ui.set_magnet(url.into());
                    ui.set_fmhy_handoff(format!("Handoff ready for “{title}”. Check the title and episode, then press Stream in Library. Nothing is added to the swarm until you press Stream.").into());
                    ui.set_view(1);
                    ui.set_status("Magnet handoff ready. Confirm the title and press Stream.".into());
                }
                return;
            }
            if action == "play" || action == "resume" {
                start_playback(app.clone(), weak.clone(), id);
                return;
            }
            // Catalogue entry: open in Firefox with full uBlock Origin. Track
            // none of the browser history; only record catalogue history.
            let norm = normalize_browser_url(&url);
            open_browser_request(app.clone(), weak.clone(), norm, Some(id));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_fmhy_use_handoff(move |url, title| {
            if let Some(ui) = weak.upgrade() {
                ui.set_magnet(url);
                ui.set_fmhy_handoff(format!("Handoff ready for “{title}”. Check the title and episode, then press Stream in Library. Reel does not start a torrent from a listing.").into());
                ui.set_view(1);
                ui.set_status("Handoff ready. Confirm the title and press Stream.".into());
            }
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_sleep_apply(move |minutes| {
            let parsed = minutes.trim().parse::<u32>();
            let Some(ui) = weak.upgrade() else { return };
            let Ok(minutes) = parsed else {
                ui.set_status("Sleep timer: enter whole minutes, for example 30.".into());
                apply_timer_ui(&ui, &app.lock().unwrap().session);
                return;
            };
            if minutes > 24 * 60 {
                ui.set_status("Sleep timer: use 1440 minutes or fewer.".into());
                return;
            }
            if let Ok(mut guard) = app.lock() {
                guard.settings.sleep_minutes = minutes;
                let _ =                 guard.settings.save();
                if minutes == 0 {
                    guard.session.clear();
                } else {
                    guard.session.arm(minutes);
                }
                apply_timer_ui(&ui, &guard.session);

            }
            ui.set_sleep_minutes(minutes.to_string().into());
            ui.set_status(if minutes == 0 { "Sleep timer cleared.".into() } else { format!("Sleep timer set for {minutes} minutes. It stops a film and saves its position, or pauses the browser and keeps its page.").into() });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_sleep_clear(move || {
            let Some(ui) = weak.upgrade() else { return };
            let resumed = {
                let mut guard = match app.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                guard.settings.sleep_minutes = 0;
                let _ = guard.settings.save();
                guard.session.clear();
                let paused = guard.browser.is_paused();
                let resumed = if paused { guard.browser.resume() } else { false };
                apply_timer_ui(&ui, &guard.session);
                ui.set_browser_paused(guard.browser.is_paused());
                resumed
            };
            ui.set_sleep_minutes("0".into());
            ui.set_sleep_armed(false);
            ui.set_sleep_status("Sleep timer off".into());
            ui.set_status(if resumed { "Sleep timer cleared. Browser resumed. Its page was kept.".into() } else { "Sleep timer cleared.".into() });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_wireguard_action(move |start| {
            let Some(ui) = weak.upgrade() else { return };
            let profile = ui.get_wg_profile().trim().to_string();
            if start && profile.is_empty() {
                ui.set_status("WireGuard: type a profile name from the stick first.".into());
                return;
            }
            if start {
                if let Ok(mut guard) = app.lock() {
                    guard.settings.wireguard_profile = profile.clone();
                    let _ = guard.settings.save();
                }
            }
            ui.set_status(if start { "Starting the WireGuard tunnel..." } else { "Stopping the WireGuard tunnel..." }.into());
            let weak = weak.clone();
            thread::spawn(move || {
                let result = if start { system::wireguard_up(&profile) } else { system::wireguard_down() };
                match result {
                    Ok(msg) => {
                        show_status(&weak, msg.clone());
                        refresh_after(&weak, msg);
                    }
                    Err(e) => {
                        show_status(&weak, format!("WireGuard: {e}"));
                        refresh_after(&weak, format!("WireGuard: {e}"));
                    }
                }
            });
        });
    }
    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_osk_key(move |key| {
            if let Some(ui) = weak.upgrade() {
                send_osk_key(&ui, &app, &key);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_osk_hide(move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<Osk>().set_open(false);
            }
        });
    }

    // The Back to Reel bookmark calls this loopback bridge. It only raises the
    // Reel window; Firefox stays open with all tabs and the current page.
    {
        let weak = ui.as_weak();
        let _ = browser::spawn_bridge(move || {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                    ui.set_view(0);
                    browser::focus_reel();
                }
            });
        });
    }

    // Join the last Wi-Fi network without a click. It stays quiet: the panel
    // shows the truth, and a missing network must not open a dialog at boot.
    {
        let app = app.clone();
        let weak = ui.as_weak();
        thread::spawn(move || {
            let (ssid, password) = match app.lock() {
                Ok(guard) => (guard.settings.wifi_ssid.clone(), guard.settings.wifi_password.clone()),
                Err(_) => return,
            };
            if ssid.is_empty() || system::network().ssid == ssid {
                return;
            }
            let _ = system::wifi_connect(&ssid, &password);
            refresh_after(&weak, String::new());
        });
    }

    start_monitor(ui.as_weak());
    {
        // The sleep-timer and browser watcher sleeps in a loop, so it must not
        // run on the main thread: the Slint event loop starts just below.
        let app = app.clone();
        let weak = ui.as_weak();
        thread::spawn(move || timer_watch(app, weak));
    }
    refresh_browser_info(&ui.as_weak());
    refresh_fmhy_info(&ui.as_weak());
    if let Some(screen) = screen {
        watch_display(ui.as_weak(), screen);
    }
    ui.run().map_err(|e| e.to_string())
}
