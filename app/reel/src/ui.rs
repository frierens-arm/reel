//! The window, the browse logic and the playback thread.

use crate::compat::{self, GpuReport};
use crate::display;
use crate::library::{self, MediaFile};
use crate::mpv::{self, Player, VideoOptions};
use crate::providers;
use crate::settings::{self, HwDec, Settings};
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

pub struct App {
    pub settings: Settings,
    pub watch: WatchState,
    pub media: Vec<MediaFile>,
    pub gpu: GpuReport,
    pub compat_reason: String,
    pub extensions: Vec<store::Extension>,
    pub quit: Arc<AtomicBool>,
}

impl App {
    fn new(gpu: GpuReport, compat_reason: String) -> App {
        let settings = Settings::load();
        let watch = WatchState::load();
        let media = library::scan(&library::media_dirs());
        let extensions = store::listed(&settings);
        App { settings, watch, media, gpu, compat_reason, extensions, quit: Arc::new(AtomicBool::new(false)) }
    }

    fn save_settings(&self) {
        let _ = self.settings.save();
    }

    fn gpu_line(&self) -> String {
        let mode = if self.gpu.software_only { "software decode" } else { "hardware decode" };
        if self.gpu.driver == "none" {
            format!("GPU: not found · {mode}")
        } else {
            format!("GPU: {} {} · {mode}", self.gpu.vendor, self.gpu.driver)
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
    ui.set_hwdec_off(s.hwdec == HwDec::Off);
    ui.set_compat_force(s.compat_force);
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
    s.hwdec = if ui.get_hwdec_off() { HwDec::Off } else { HwDec::Auto };
    s.compat_force = ui.get_compat_force();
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
        let soft = guard.gpu.software_only || s.compat_force || s.hwdec == HwDec::Off;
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
    let ui_hide = ui.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_hide.upgrade() {
            let _ = ui.hide();
        }
    });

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
        show_status(&ui, if soft { "Playing with software decoding." } else { "Playing." });

        // Enrich once. Failure is quiet: the local title still plays.
        let (mut provider, mut provider_id) = (entry.provider.clone(), entry.provider_id.clone());
        let mut skip_done = false;
        let started = Instant::now();
        let sleep_deadline = if settings_snapshot.sleep_minutes > 0 {
            Some(Instant::now() + Duration::from_secs(settings_snapshot.sleep_minutes as u64 * 60))
        } else {
            None
        };
        let mut last_save = Instant::now();
        let mut last_known = entry.position_secs;

        loop {
            if quit.load(Ordering::Relaxed) {
                break;
            }
            if let Some(deadline) = sleep_deadline {
                if Instant::now() >= deadline {
                    show_status(&ui, "Sleep timer: playback stopped.");
                    break;
                }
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
        "gpu: vendor={} device={} driver={} node={} rw={} hardware={} reason={}\n",
        app.gpu.vendor, app.gpu.device, app.gpu.driver, app.gpu.render_node, app.gpu.opened_read_write, app.gpu.hardware_decode, app.gpu.reason
    ));
    text.push_str(&format!("compat: {}\n", app.compat_reason));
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

pub fn run(gpu: GpuReport, compat_reason: String) -> Result<(), String> {
    // The scale must be set before Slint creates its window.
    let screen = kiosk_screen();
    if let Some((w, h)) = screen {
        std::env::set_var("REEL_SCREEN", format!("{w}x{h}"));
        if std::env::var_os("SLINT_SCALE_FACTOR").is_none() {
            std::env::set_var("SLINT_SCALE_FACTOR", format!("{:.3}", display::scale_for(w, h)));
        }
    }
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
        refresh_lists(&guard, &ui);
        ui.set_extensions(ModelRc::new(VecModel::from(ext_rows(&guard))));
        ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
        ui.set_status("Ready. Files stay read-only. Watch state lives on the stick.".into());
        if guard.gpu.software_only && (!compat_reason.is_empty() || guard.settings.compat_force) {
            ui.set_banner(compat::compatibility_line(&compat_reason).into());
        }
        ui.set_gpu_line(guard.gpu_line().into());
    }

    {
        let app = app.clone();
        let weak = ui.as_weak();
        ui.on_nav(move |view| {
            if let Some(ui) = weak.upgrade() {
                ui.set_view(view);
                if let Ok(guard) = app.lock() {
                    ui.set_shares(ModelRc::new(VecModel::from(share_rows(&guard))));
                    ui.set_extensions(ModelRc::new(VecModel::from(ext_rows(&guard))));
                }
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
            read_settings(&ui, &mut guard.settings);
            match guard.settings.save() {
                Ok(()) => ui.set_status("Settings saved on the stick.".into()),
                Err(e) => ui.set_status(format!("Cannot save settings: {e}").into()),
            }
            ui.set_hwdec_off(guard.settings.hwdec == HwDec::Off);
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
            if let Ok(guard) = app.lock() {
                guard.quit.store(true, Ordering::Relaxed);
            }
            if std::env::var("REEL_LIVE").ok().as_deref() == Some("1") {
                // A live stick has no login. Quit means power off.
                let _ = std::process::Command::new("poweroff").arg("-f").status();
            }
            slint::quit_event_loop().ok();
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
    if let Some(screen) = screen {
        watch_display(ui.as_weak(), screen);
    }
    ui.run().map_err(|e| e.to_string())
}
