//! Live system state: time, battery, Wi-Fi, Bluetooth, CPU and memory.
//!
//! A live stick has no desktop and no second console, so this module is how
//! the player reaches NetworkManager and BlueZ. Every external call has a
//! timeout. A missing tool or adapter reads as "off", never as a crash.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetState {
    pub wifi_on: bool,
    pub ssid: String,
    pub signal: i32,
    pub wired: bool,
    pub ip: String,
    /// Interface name, kind ("wifi", "ethernet" or "none") and link state.
    pub iface: String,
    pub iface_kind: String,
    pub iface_state: String,
    /// IPv4 address with prefix, for example 192.168.1.42/24.
    pub addr: String,
    /// Separate facts: DHCP or static method, gateway and DNS servers.
    pub dhcp_method: String,
    pub gateway: String,
    pub dns: String,
    /// HTTP reachability probe. None means not measured yet.
    pub probe_ok: Option<bool>,
    pub probe_code: i32,
    pub probe_at: String,
    pub probe_detail: String,
    /// Last measured probe, kept so an offline screen can show its time.
    pub last_ok: Option<bool>,
    pub last_at: String,
    pub last_detail: String,
    /// WireGuard interface state. An up interface is not proof that all
    /// traffic uses the tunnel; the internet probe is reported separately.
    pub wg_iface: String,
    pub wg_text: String,
    pub wg_up: bool,
    /// NetworkManager's general connectivity: full, limited, portal or none.
    pub connectivity: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub clock: String,
    pub date: String,
    pub battery_pct: i32,
    pub battery_charging: bool,
    pub battery_text: String,
    pub has_battery: bool,
    pub ac_online: Option<bool>,
    pub wifi_on: bool,
    pub wifi_strength: i32,
    pub bt_on: bool,
    pub cpu_pct: i32,
    pub mem_pct: i32,
    pub mem_text: String,
    pub uptime_text: String,
    pub net_text: String,
    pub ip: String,
    pub iface_text: String,
    pub iface_kind: String,
    pub addr_text: String,
    pub dhcp_text: String,
    pub internet_text: String,
    pub internet_short: String,
    pub probe_ok: Option<bool>,
    pub probe_at: String,
    pub last_probe_text: String,
    pub wg_text: String,
    pub wg_up: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: i32,
    pub security: String,
    pub active: bool,
    pub secured: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BtDevice {
    pub mac: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
}

// -- command helpers ----------------------------------------------------------

/// Run a command with a hard time limit and return its stdout on success.
fn run(args: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .arg("8")
        .args(args)
        .env("LANG", "C")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

/// Run a command, write `input` to its stdin and return stdout+stderr.
/// NetworkManager and BlueZ both need a hard time limit.
fn run_input(args: &[&str], input: &str, secs: &str) -> Result<String, String> {
    let mut child = Command::new("timeout")
        .arg(secs)
        .args(args)
        .env("LANG", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", args.first().copied().unwrap_or("")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok(text)
    } else if out.status.code() == Some(124) {
        Err("the command timed out".into())
    } else {
        Err(last_line(&text))
    }
}

fn last_line(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches("Error:").trim())
        .filter(|l| !l.is_empty())
        .next_back()
        .unwrap_or("the command failed");
    line.chars().take(140).collect()
}

// -- parsers ------------------------------------------------------------------

/// Split one `nmcli -t` line. Values escape `:` and `\` with a backslash.
fn split_terse(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            current.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ':' {
            out.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    out.push(current);
    out
}

fn parse_wifi_list(text: &str) -> Vec<WifiNetwork> {
    let mut out: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let fields = split_terse(line);
        if fields.len() < 3 {
            continue;
        }
        let ssid = fields[1].trim().to_string();
        if ssid.is_empty() {
            continue;
        }
        let signal = fields[2].trim().parse::<i32>().unwrap_or(0).clamp(0, 100);
        let security = fields.get(3).map(|s| s.trim().to_string()).unwrap_or_default();
        let active = matches!(fields[0].trim(), "*" | "yes");
        if let Some(existing) = out.iter_mut().find(|n| n.ssid == ssid) {
            if signal > existing.signal {
                existing.signal = signal;
                existing.security = security.clone();
            }
            existing.active |= active;
            continue;
        }
        out.push(WifiNetwork { secured: !security.is_empty() && security != "--", ssid, signal, security, active });
    }
    out.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)).then(a.ssid.cmp(&b.ssid)));
    out
}

fn parse_bt_devices(paired: &str, connected: &str) -> Vec<BtDevice> {
    let mut out: Vec<BtDevice> = Vec::new();
    for (text, flag) in [(paired, 0u8), (connected, 1u8)] {
        for line in text.lines() {
            let mut parts = line.trim().splitn(3, ' ');
            if parts.next() != Some("Device") {
                continue;
            }
            let Some(mac) = parts.next() else { continue };
            let name = parts.next().unwrap_or("").trim().to_string();
            if !is_mac(mac) {
                continue;
            }
            if let Some(device) = out.iter_mut().find(|d| d.mac == mac) {
                device.paired |= flag == 0;
                device.connected |= flag == 1;
                if device.name.is_empty() {
                    device.name = name;
                }
                continue;
            }
            out.push(BtDevice {
                mac: mac.to_string(),
                name: if name.is_empty() { mac.to_string() } else { name },
                paired: flag == 0,
                connected: flag == 1,
            });
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.paired.cmp(&a.paired)).then(a.name.cmp(&b.name)));
    out
}

fn is_mac(value: &str) -> bool {
    value.len() == 17 && value.chars().all(|c| c.is_ascii_hexdigit() || c == ':') && value.matches(':').count() == 5
}

fn parse_cpu_line(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse::<u64>().ok())
        .collect();
    if values.len() < 4 {
        return None;
    }
    let total: u64 = values.iter().take(8).sum();
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    Some((idle, total))
}

fn parse_meminfo(text: &str) -> (u64, u64) {
    let mut total = 0;
    let mut available = 0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let value = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => total = value,
            "MemAvailable:" => available = value,
            _ => {}
        }
    }
    (total, available)
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let minutes = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

/// Read the first global IPv4 address from `ip -4 -o addr show`.
fn pick_ipv4(text: &str) -> String {
    let mut tokens = text.split_whitespace();
    while let Some(token) = tokens.next() {
        if token != "inet" {
            continue;
        }
        let Some(addr) = tokens.next() else { break };
        let ip = addr.split('/').next().unwrap_or("");
        let parts: Vec<&str> = ip.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            return ip.to_string();
        }
    }
    String::new()
}

// -- clock, battery and resources --------------------------------------------

fn clock_now() -> (String, String) {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let secs = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&secs, &mut tm) };
    if ok.is_null() {
        return (String::new(), String::new());
    }
    let clock = format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
    let date = format!(
        "{} {} {}",
        DAYS[(tm.tm_wday.rem_euclid(7)) as usize],
        tm.tm_mday,
        MONTHS[(tm.tm_mon.rem_euclid(12)) as usize]
    );
    (clock, date)
}

fn read_number(path: &std::path::Path) -> Option<i64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub fn battery() -> BatteryInfo {
    let mut percent: Option<i32> = None;
    let mut charging = false;
    let mut status = String::new();
    let mut ac_online: Option<bool> = None;
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let base = entry.path();
            let kind = fs::read_to_string(base.join("type")).unwrap_or_default();
            let kind = kind.trim();
            if kind == "Mains" || kind == "USB" {
                if let Some(online) = read_number(&base.join("online")) {
                    let on = online > 0;
                    ac_online = Some(ac_online.unwrap_or(false) || on);
                }
                continue;
            }
            if kind != "Battery" {
                continue;
            }
            let capacity = read_number(&base.join("capacity"))
                .map(|v| v as i32)
                .or_else(|| {
                    let now = read_number(&base.join("energy_now"))?;
                    let full = read_number(&base.join("energy_full"))?;
                    (full > 0).then_some((now * 100 / full) as i32)
                })
                .or_else(|| {
                    // Some laptops report charge instead of energy.
                    let now = read_number(&base.join("charge_now"))?;
                    let full = read_number(&base.join("charge_full"))?;
                    (full > 0).then_some((now * 100 / full) as i32)
                });
            if let Some(c) = capacity {
                percent = Some(match percent {
                    Some(p) => (p + c) / 2,
                    None => c,
                });
            }
            let text = fs::read_to_string(base.join("status")).unwrap_or_default().trim().to_string();
            if text.eq_ignore_ascii_case("charging") {
                charging = true;
            }
            if status.is_empty() {
                status = text;
            }
        }
    }
    match percent {
        Some(p) => {
            let lower = status.to_lowercase();
            if lower == "charging" || lower == "full" {
                charging = lower == "charging";
            }
            let state = match lower.as_str() {
                "" => String::new(),
                "discharging" => "discharging".into(),
                "not charging" => "not charging".into(),
                other => other.to_string(),
            };
            BatteryInfo { has_battery: true, percent: p.clamp(0, 100), charging, status: state, ac_online }
        }
        None => BatteryInfo { has_battery: false, percent: -1, charging: false, status: String::new(), ac_online },
    }
}

// -- internet probe -----------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct Probe {
    ok: Option<bool>,
    code: i32,
    at: String,
    detail: String,
}

static PROBE: Mutex<Option<Probe>> = Mutex::new(None);
static PROBE_RUNNING: AtomicBool = AtomicBool::new(false);
const PROBE_TTL: Duration = Duration::from_secs(15);
const PROBE_URL: &str = "https://connectivitycheck.gstatic.com/generate_204";

fn now_hm() -> String {
    clock_now().0
}

/// Run one reachability probe. This is the only test that claims the internet
/// works; an interface state or a WireGuard handshake alone is not enough.
pub fn run_probe() -> (bool, i32, String) {
    let out = run(&["curl", "-sS", "-L", "-m", "6", "-o", "/dev/null", "-w", "%{http_code}", PROBE_URL]);
    let result = match out {
        Some(text) => {
            let code: i32 = text.trim().parse().unwrap_or(0);
            if code == 204 || code == 200 {
                (true, code, format!("Internet reachable (HTTP {code})"))
            } else if code >= 300 && code < 400 {
                (false, code, format!("No internet: redirect (HTTP {code}); sign-in or captive portal?"))
            } else {
                (false, code, format!("No internet: HTTP {code}"))
            }
        }
        None => (false, 0, "No internet: probe got no response".to_string()),
    };
    let at = now_hm();
    if let Ok(mut guard) = PROBE.lock() {
        *guard = Some(Probe { ok: Some(result.0), code: result.1, at, detail: result.2.clone() });
    }
    result
}

/// Ask a background thread for a fresh probe when the cached one is old.
/// Never blocks the caller, so the drawing thread and status worker stay quick.
pub fn request_probe() {
    let stale = PROBE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|p| p.at.clone()))
        .map(|_| {
            // Store the instant separately; comparing minute strings is enough
            // for the display but not for TTL, so use the running flag + age.
            false
        })
        .unwrap_or(true);
    let old = LAST_PROBE_START
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|at| at.elapsed() >= PROBE_TTL)
        .unwrap_or(true);
    if (!stale && !old) || PROBE_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Ok(mut g) = LAST_PROBE_START.lock() {
        *g = Some(Instant::now());
    }
    std::thread::spawn(|| {
        let _ = run_probe();
        PROBE_RUNNING.store(false, Ordering::SeqCst);
    });
}

static LAST_PROBE_START: Mutex<Option<Instant>> = Mutex::new(None);

/// Start the slow background checks (internet reachability and WireGuard)
/// once per session. They never run on the UI thread.
pub fn start_background_probes() {
    request_probe();
    // Refresh it for as long as the process lives.
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(4));
        request_probe();
    });
}

fn probe_snapshot() -> Option<Probe> {
    PROBE.lock().ok().and_then(|g| g.clone())
}

fn read_dns() -> String {
    let mut out: Vec<String> = Vec::new();
    if let Ok(text) = fs::read_to_string("/etc/resolv.conf") {
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("nameserver") {
                let addr = rest.trim();
                if !addr.is_empty() && !out.iter().any(|x| x == addr) {
                    out.push(addr.to_string());
                }
            }
            if out.len() >= 3 {
                break;
            }
        }
    }
    out.join(", ")
}

fn pick_cidr(text: &str) -> String {
    let mut tokens = text.split_whitespace();
    while let Some(token) = tokens.next() {
        if token == "inet" {
            if let Some(addr) = tokens.next() {
                if addr.contains('.') {
                    return addr.to_string();
                }
            }
        }
    }
    String::new()
}

fn default_gateway(iface: &str) -> String {
    let mut args = vec!["ip", "-4", "route", "show", "default"];
    if !iface.is_empty() {
        args.extend(["dev", iface]);
    }
    if let Some(text) = run(&args) {
        let tokens: Vec<&str> = text.split_whitespace().collect();
        for pair in tokens.windows(2) {
            if pair[0] == "via" {
                return pair[1].to_string();
            }
        }
    }
    String::new()
}

fn interface_fallback() -> (String, String, String) {
    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name != "lo" {
                names.push(name);
            }
        }
    }
    names.sort();
    // Prefer an interface that is up and has an IPv4 address.
    let mut best: Option<(String, String, String)> = None;
    for name in names {
        let base = format!("/sys/class/net/{name}");
        let kind = if std::path::Path::new(&format!("{base}/wireless")).exists() { "wifi" } else { "ethernet" };
        let state = fs::read_to_string(format!("{base}/operstate")).unwrap_or_default().trim().to_string();
        let addr = run(&["ip", "-4", "-o", "addr", "show", "dev", &name, "scope", "global"])
            .map(|t| pick_cidr(&t))
            .unwrap_or_default();
        let candidate = (name.clone(), kind.to_string(), state.clone());
        if !addr.is_empty() && state == "up" {
            return candidate;
        }
        if best.is_none() && (state == "up" || !addr.is_empty() || kind == "ethernet") {
            best = Some(candidate);
        }
    }
    best.unwrap_or((String::new(), "none".into(), "unavailable".into()))
}

/// Read WireGuard's observable state. `wg show` reports whether an interface
/// exists and when its last handshake happened; it does not prove that all
/// traffic, DNS or WebRTC queries use the tunnel.
pub fn wireguard_state() -> (String, bool, String) {
    let Some(text) = run(&["wg", "show", "interfaces"]) else {
        return (String::new(), false, "WireGuard not available".into());
    };
    let iface = text.split_whitespace().next().unwrap_or("").to_string();
    if iface.is_empty() {
        return (String::new(), false, "WireGuard off (no tunnel interface)".into());
    }
    let mut newest: u64 = 0;
    if let Some(hs) = run(&["wg", "show", &iface, "latest-handshakes"]) {
        for line in hs.lines() {
            if let Some(value) = line.split_whitespace().last().and_then(|v| v.parse::<u64>().ok()) {
                newest = newest.max(value);
            }
        }
    }
    let now = unsafe { libc::time(std::ptr::null_mut()) }.max(0) as u64;
    let handshake = if newest == 0 {
        "no handshake yet".to_string()
    } else {
        let age = now.saturating_sub(newest);
        if age < 120 {
            format!("handshake {age}s ago")
        } else {
            format!("last handshake {}m ago", age / 60)
        }
    };
    (
        iface.clone(),
        true,
        format!("WireGuard interface {iface} up · {handshake} · traffic route is not proven; internet probe is separate"),
    )
}

/// wg-quick looks for `/etc/wireguard/<interface>.conf` when an interface
/// name is used. The profile itself stays in the state folder; link it there
/// so both `up <interface>` and `down <interface>` find the same file.
fn link_wireguard_profile(profile: &str) -> Option<String> {
    let path = crate::settings::state_dir().join(profile);
    if !path.is_file() {
        return None;
    }
    let stem = std::path::Path::new(profile).file_stem()?.to_str()?.to_string();
    if stem.is_empty() {
        return None;
    }
    let dir = std::path::PathBuf::from("/etc/wireguard");
    if fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let link = dir.join(format!("{stem}.conf"));
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&path, &link).ok()?;
    Some(stem)
}

pub fn wireguard_up(profile: &str) -> Result<String, String> {
    let profile = profile.trim();
    if profile.is_empty() || profile.contains("..") || profile.starts_with('/') {
        return Err("profile name is not valid".into());
    }
    let path = crate::settings::state_dir().join(profile);
    if !path.is_file() {
        return Err(format!("profile {profile} was not found in the state folder"));
    }
    match link_wireguard_profile(profile) {
        Some(iface) => {
            run_input(&["wg-quick", "up", &iface], "", "20")?;
            Ok(format!("WireGuard started from {profile}. The internet probe is reported separately."))
        }
        None => {
            run_input(&["wg-quick", "up", path.to_string_lossy().as_ref()], "", "20")?;
            Ok(format!("WireGuard started from {profile}. The internet probe is reported separately."))
        }
    }
}

pub fn wireguard_down() -> Result<String, String> {
    let (iface, up, _) = wireguard_state();
    if !up || iface.is_empty() {
        return Ok("WireGuard is already off.".into());
    }
    // Make sure the interface config link still exists in /etc/wireguard so
    // wg-quick down can remove addresses, routes and the interface.
    let wireguard_dir = std::path::PathBuf::from("/etc/wireguard");
    if !wireguard_dir.join(format!("{iface}.conf")).is_file() {
        let _ = link_wireguard_profile(&format!("{iface}.conf"));
    }
    run_input(&["wg-quick", "down", &iface], "", "20")?;
    Ok(format!("WireGuard interface {iface} stopped."))
}

pub fn wireguard_profiles() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(crate::settings::state_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".conf") {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

#[derive(Clone, Debug, Default)]
pub struct BatteryInfo {
    pub has_battery: bool,
    pub percent: i32,
    pub charging: bool,
    pub status: String,
    pub ac_online: Option<bool>,
}

impl BatteryInfo {
    pub fn text(&self) -> String {
        if self.has_battery {
            let state = if self.charging {
                "charging".to_string()
            } else if self.status.is_empty() {
                "on battery".to_string()
            } else {
                self.status.clone()
            };
            format!("{}% · {state}", self.percent)
        } else if self.ac_online == Some(true) {
            "AC power · No battery".to_string()
        } else {
            "No battery".to_string()
        }
    }
}

static CPU_LAST: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn cpu_percent() -> i32 {
    let Ok(text) = fs::read_to_string("/proc/stat") else { return 0 };
    let Some((idle, total)) = parse_cpu_line(&text) else { return 0 };
    let mut guard = CPU_LAST.lock().unwrap_or_else(|e| e.into_inner());
    let pct = match *guard {
        Some((prev_idle, prev_total)) if total > prev_total => {
            let d_total = total - prev_total;
            let d_idle = idle.saturating_sub(prev_idle);
            ((d_total.saturating_sub(d_idle)) as f64 / d_total as f64 * 100.0).round() as i32
        }
        _ => 0,
    };
    *guard = Some((idle, total));
    pct.clamp(0, 100)
}

fn memory() -> (i32, String) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (total_kb, available_kb) = parse_meminfo(&text);
    if total_kb == 0 {
        return (0, String::new());
    }
    let used_kb = total_kb.saturating_sub(available_kb);
    let pct = (used_kb as f64 / total_kb as f64 * 100.0).round() as i32;
    (pct.clamp(0, 100), format!("{:.1} / {:.1} GB", used_kb as f64 / 1_048_576.0, total_kb as f64 / 1_048_576.0))
}

fn uptime_text() -> String {
    let text = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let secs = text.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    format_uptime(secs as u64)
}

// -- network state ------------------------------------------------------------

static NET_CACHE: Mutex<Option<(Instant, NetState)>> = Mutex::new(None);

pub fn forget_network() {
    *NET_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn read_network() -> NetState {
    let mut net = NetState::default();
    if let Some(text) = run(&["nmcli", "-t", "-f", "WIFI", "general"]) {
        net.wifi_on = text.trim().eq_ignore_ascii_case("enabled");
    }
    if let Some(text) = run(&["nmcli", "-t", "-f", "CONNECTIVITY", "general"]) {
        net.connectivity = text.trim().to_lowercase();
    }
    if let Some(text) = run(&["nmcli", "-t", "-f", "IN-USE,SSID,SIGNAL", "device", "wifi", "list", "--rescan", "no"]) {
        for row in parse_wifi_list(&text) {
            if row.active && !row.ssid.is_empty() {
                net.ssid = row.ssid;
                net.signal = row.signal;
                net.wifi_on = true;
                break;
            }
        }
    }
    let mut connection = String::new();
    if let Some(text) = run(&["nmcli", "-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device", "status"]) {
        for line in text.lines() {
            let f = split_terse(line);
            if f.len() < 3 {
                continue;
            }
            let connected_kind = match f[1].as_str() {
                "ethernet" => "ethernet",
                "wifi" => "wifi",
                _ => continue,
            };
            let state = f[2].to_lowercase();
            if state.starts_with("connected") || (state == "connected" ) {
                if connected_kind == "ethernet" {
                    net.wired = true;
                }
                if net.iface.is_empty() || connected_kind == "ethernet" {
                    net.iface = f[0].clone();
                    net.iface_kind = connected_kind.to_string();
                    net.iface_state = if state.starts_with("connected (externally)") { "connected (externally)".into() } else { "connected".into() };
                    connection = f.get(3).cloned().unwrap_or_default();
                }
            } else if net.iface.is_empty() && f[1] == "wifi" && state.contains("disconnected") {
                net.iface = f[0].clone();
                net.iface_kind = "wifi".into();
                net.iface_state = "disconnected".into();
            } else if net.iface.is_empty() && f[1] == "ethernet" && (state == "unavailable" || state == "unmanaged") {
                // Keep as a candidate only when no interface has been found.
                if net.iface_kind.is_empty() {
                    net.iface = f[0].clone();
                    net.iface_kind = "ethernet".into();
                    net.iface_state = state.clone();
                }
            }
        }
    }
    if net.iface.is_empty() {
        let (iface, kind, state) = interface_fallback();
        net.iface = iface;
        net.iface_kind = kind;
        net.iface_state = state;
        if net.iface_kind == "ethernet" && net.iface_state == "up" {
            net.wired = true;
        }
    }
    if net.iface_kind.is_empty() {
        net.iface_kind = "none".into();
    }
    // Address: ask for the chosen interface first so a second NIC cannot hide
    // the real link address. Even when DHCP fails, a static or link-local
    // address is shown as its own fact.
    let addr_text = if !net.iface.is_empty() {
        run(&["ip", "-4", "-o", "addr", "show", "dev", &net.iface])
            .or_else(|| run(&["ip", "-4", "-o", "addr", "show", "scope", "global"]))
            .unwrap_or_default()
    } else {
        run(&["ip", "-4", "-o", "addr", "show", "scope", "global"]).unwrap_or_default()
    };
    net.addr = pick_cidr(&addr_text);
    net.ip = net.addr.split('/').next().unwrap_or("").to_string();
    if net.ip.is_empty() && (net.wired || !net.ssid.is_empty()) {
        if let Some(text) = run(&["hostname", "-I"]) {
            net.ip = text
                .split_whitespace()
                .find(|t| t.parse::<std::net::Ipv4Addr>().is_ok())
                .unwrap_or("")
                .to_string();
            net.addr = net.ip.clone();
        }
    }
    net.gateway = if net.addr.is_empty() && !net.iface_state.starts_with("connected") {
        String::new()
    } else {
        default_gateway(&net.iface)
    };
    net.dns = if net.addr.is_empty() { String::new() } else { read_dns() };
    net.dhcp_method = if connection.is_empty() {
        String::new()
    } else {
        run(&["nmcli", "-t", "-f", "ipv4.method", "connection", "show", &connection])
            .map(|t| t.trim().trim_start_matches("ipv4.method:").to_string())
            .unwrap_or_default()
    };
    let probe = probe_snapshot().unwrap_or_default();
    net.probe_ok = probe.ok;
    net.probe_code = probe.code;
    net.probe_at = probe.at.clone();
    net.probe_detail = probe.detail.clone();
    if probe.ok.is_some() {
        net.last_ok = probe.ok;
        net.last_at = probe.at.clone();
        net.last_detail = probe.detail.clone();
    }
    let (wg_iface, wg_up, wg_text) = wireguard_state();
    net.wg_iface = wg_iface;
    net.wg_up = wg_up;
    net.wg_text = wg_text;
    net
}

/// Human-readable separate network facts for the status panel and bug report.
pub fn network_facts(net: &NetState) -> (String, String, String, String, String, String) {
    let iface = if net.iface.is_empty() {
        "No network interface".to_string()
    } else {
        let kind = match net.iface_kind.as_str() {
            "wifi" => "Wi-Fi",
            "ethernet" => "Ethernet",
            _ => "network",
        };
        let state = if net.iface_state.is_empty() { "unknown" } else { &net.iface_state };
        format!("{} ({}) · {}", net.iface, kind, state)
    };
    let addr = if net.addr.is_empty() {
        if net.iface.is_empty() { "No address".to_string() } else { "No IPv4 address".to_string() }
    } else {
        net.addr.clone()
    };
    let method = match net.dhcp_method.as_str() {
        "auto" => "DHCP (automatic)".to_string(),
        "manual" => "Static (manual)".to_string(),
        "disabled" => "IPv4 disabled".to_string(),
        "" => "DHCP method unknown".to_string(),
        other => other.to_string(),
    };
    let mut extra: Vec<String> = Vec::new();
    if !net.gateway.is_empty() { extra.push(format!("gateway {}", net.gateway)); }
    if !net.dns.is_empty() { extra.push(format!("DNS {}", net.dns)); }
    let dhcp = if net.iface.is_empty() {
        "No DHCP lease".to_string()
    } else if net.addr.is_empty() {
        if net.dhcp_method == "manual" { "Static address missing".to_string() } else { format!("{method} · DHCP gave no lease") }
    } else if extra.is_empty() {
        method
    } else {
        format!("{method} · {}", extra.join(" · "))
    };
    let probe_known = net.probe_ok.is_some();
    let (internet, short) = if net.iface.is_empty() || net.addr.is_empty() {
        let last = if net.last_at.is_empty() {
            String::new()
        } else {
            let what = match net.last_ok { Some(true) => "reachable", Some(false) => "not reachable", None => "not measured" };
            format!(" Last measured: {what} at {}.", net.last_at)
        };
        (format!("No connection.{last}"), "No connection".to_string())
    } else if !probe_known {
        ("Not measured yet".to_string(), "Checking".to_string())
    } else if net.probe_ok == Some(true) {
        (format!("{} at {}", net.probe_detail, net.probe_at), "Online".to_string())
    } else {
        (format!("{} at {}. Last measured reachable: {}.", net.probe_detail, net.probe_at, if net.last_at.is_empty() { "never".into() } else { net.last_at.clone() }), "No internet".to_string())
    };
    let wg = if net.wg_text.is_empty() { "WireGuard not checked".to_string() } else { net.wg_text.clone() };
    (iface, addr, dhcp, internet, short, wg)
}

pub fn network() -> NetState {
    let mut guard = NET_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, value)) = guard.as_ref() {
        if at.elapsed() < TTL {
            return value.clone();
        }
    }
    let value = read_network();
    *guard = Some((Instant::now(), value.clone()));
    value
}

/// The Wi-Fi interface name, for disconnect.
fn wifi_device() -> Option<String> {
    let text = run(&["nmcli", "-t", "-f", "DEVICE,TYPE,STATE", "device", "status"])?;
    for line in text.lines() {
        let f = split_terse(line);
        if f.len() >= 3 && f[1] == "wifi" && f[2] != "unavailable" {
            return Some(f[0].clone());
        }
    }
    None
}

pub fn wifi_radio(on: bool) -> Result<(), String> {
    forget_network();
    let state = if on { "on" } else { "off" };
    match run(&["nmcli", "radio", "wifi", state]) {
        Some(_) => {
            forget_network();
            Ok(())
        }
        None => Err("NetworkManager did not answer".into()),
    }
}

pub fn wifi_connect(ssid: &str, password: &str) -> Result<String, String> {
    let ssid = ssid.trim();
    if ssid.is_empty() {
        return Err("pick a network first".into());
    }
    // Reel boots from a read-only root, so every profile lives in RAM. A
    // leftover profile from a failed try can keep a wrong password; remove it
    // by name (NetworkManager names Wi-Fi profiles after the SSID).
    let _ = run_input(&["nmcli", "connection", "delete", "id", ssid], "", "10");
    // `--ask` is documented as interactive only, so the passphrase goes on the
    // command line. It is visible to root in ps for the length of the connect;
    // the same secret is stored in settings.json on the stick.
    let result = if password.trim().is_empty() {
        run_input(&["nmcli", "device", "wifi", "connect", ssid], "", "40")
    } else {
        run_input(&["nmcli", "device", "wifi", "connect", ssid, "password", password], "", "40")
    };
    forget_network();
    result.map(|_| format!("Connected to {ssid}."))
}

pub fn wifi_disconnect() -> Result<String, String> {
    let Some(device) = wifi_device() else {
        return Err("no Wi-Fi interface".into());
    };
    let result = run_input(&["nmcli", "device", "disconnect", &device], "", "15");
    forget_network();
    result.map(|_| "Wi-Fi disconnected.".to_string())
}

/// Ask NetworkManager for a fresh scan. The scan itself is asynchronous.
pub fn wifi_rescan() {
    let _ = run_input(&["nmcli", "device", "wifi", "rescan"], "", "20");
}

pub fn wifi_networks() -> Vec<WifiNetwork> {
    run(&["nmcli", "-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list"])
        .map(|text| {
            let mut list = parse_wifi_list(&text);
            list.truncate(14);
            list
        })
        .unwrap_or_default()
}

// -- bluetooth ----------------------------------------------------------------

static BT_CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

pub fn bluetooth_powered() -> bool {
    let mut guard = BT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, value)) = guard.as_ref() {
        if at.elapsed() < TTL {
            return *value;
        }
    }
    let on = run(&["bluetoothctl", "show"])
        .map(|text| text.lines().any(|l| l.replace(' ', "").eq_ignore_ascii_case("Powered:yes")))
        .unwrap_or(false);
    *guard = Some((Instant::now(), on));
    on
}

pub fn bluetooth_power(on: bool) -> Result<String, String> {
    *BT_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let state = if on { "on" } else { "off" };
    run_input(&["bluetoothctl", "power", state], "", "10")
        .map(|_| if on { "Bluetooth on.".to_string() } else { "Bluetooth off.".to_string() })
}

pub fn bluetooth_devices() -> Vec<BtDevice> {
    let paired = run(&["bluetoothctl", "devices", "Paired"]).unwrap_or_default();
    let connected = run(&["bluetoothctl", "devices", "Connected"]).unwrap_or_default();
    let mut list = parse_bt_devices(&paired, &connected);
    list.truncate(8);
    list
}

pub fn bluetooth_scan() -> Vec<BtDevice> {
    // 6 s of discovery, then the device cache that Bluetooth keeps.
    let _ = run_input(&["bluetoothctl", "--timeout", "6", "scan", "on"], "", "12");
    let mut list = bluetooth_devices();
    if let Some(text) = run(&["bluetoothctl", "devices"]) {
        let extra = parse_bt_devices(&text, "");
        for device in extra {
            if list.len() >= 8 {
                break;
            }
            if !list.iter().any(|d| d.mac == device.mac) {
                list.push(device);
            }
        }
    }
    list
}

pub fn bluetooth_pair(mac: &str) -> Result<String, String> {
    if !is_mac(mac) {
        return Err("not a Bluetooth address".into());
    }
    // BlueZ needs an agent before it will pair. NoInputNoOutput accepts the
    // Just Works flow that headsets use; a device that needs a typed PIN is
    // reported as refused instead of pretending to work.
    let script = format!("agent NoInputNoOutput\ndefault-agent\npair {mac}\ntrust {mac}\nquit\n");
    let text = run_input(&["bluetoothctl"], &script, "40")?;
    if text.contains("Failed to pair") || text.contains("AuthenticationFailed") || text.contains("not available") {
        return Err("the device refused the pairing".into());
    }
    Ok("Paired.".to_string())
}

pub fn bluetooth_connect(mac: &str, connect: bool) -> Result<String, String> {
    if !is_mac(mac) {
        return Err("not a Bluetooth address".into());
    }
    let action = if connect { "connect" } else { "disconnect" };
    run_input(&["bluetoothctl", action, mac], "", "20")
        .map(|_| if connect { "Connected.".to_string() } else { "Disconnected.".to_string() })
}

// -- one snapshot -------------------------------------------------------------

pub fn status() -> Status {
    let (clock, date) = clock_now();
    let battery = battery();
    let net = network();
    let cpu_pct = cpu_percent();
    let (mem_pct, mem_text) = memory();
    let (iface_text, addr_text, dhcp_text, internet_text, internet_short, wg_text) = network_facts(&net);
    let last_probe_text = if net.last_at.is_empty() {
        "No probe measured yet".to_string()
    } else {
        let what = match net.last_ok { Some(true) => "reachable", Some(false) => "not reachable", None => "not measured" };
        format!("{what} at {}", net.last_at)
    };
    let net_text = if !net.ssid.is_empty() {
        format!("Wi-Fi · {} · {}% · {}", net.ssid, net.signal, internet_short)
    } else if net.wired || net.iface_kind == "ethernet" {
        format!("Ethernet · {}", internet_short)
    } else if net.wifi_on {
        format!("Wi-Fi on · {}", internet_short)
    } else {
        format!("Offline · {}", net.iface_state)
    };
    Status {
        clock,
        date,
        battery_pct: if battery.has_battery { battery.percent } else { -1 },
        battery_charging: battery.charging,
        battery_text: battery.text(),
        has_battery: battery.has_battery,
        ac_online: battery.ac_online,
        wifi_on: net.wifi_on,
        wifi_strength: if net.ssid.is_empty() { -1 } else { net.signal },
        bt_on: bluetooth_powered(),
        cpu_pct,
        mem_pct,
        mem_text,
        uptime_text: uptime_text(),
        net_text,
        ip: net.ip,
        iface_text,
        iface_kind: net.iface_kind.clone(),
        addr_text,
        dhcp_text,
        internet_text,
        internet_short,
        probe_ok: net.probe_ok,
        probe_at: net.probe_at,
        last_probe_text,
        wg_text,
        wg_up: net.wg_up,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_fields_unescape_separators() {
        assert_eq!(split_terse("a:b:c"), vec!["a", "b", "c"]);
        assert_eq!(split_terse(r":Cafe\:Nord:82:WPA2"), vec!["", "Cafe:Nord", "82", "WPA2"]);
        assert_eq!(split_terse(r"x:back\\slash:1"), vec!["x", "back\\slash", "1"]);
    }

    #[test]
    fn wifi_list_merges_and_sorts() {
        let text = "*:Home:88:WPA2\n :Home:40:WPA2\n :Cafe\\:Nord:61:\n :Guest:20:WPA1 WPA2";
        let list = parse_wifi_list(text);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].ssid, "Home");
        assert!(list[0].active);
        assert_eq!(list[0].signal, 88);
        assert_eq!(list[1].ssid, "Cafe:Nord");
        assert!(!list[1].secured);
        assert_eq!(list[2].security, "WPA1 WPA2");
    }

    #[test]
    fn bluetooth_devices_merge_flags() {
        let paired = "Device AA:BB:CC:DD:EE:01 TV\nDevice AA:BB:CC:DD:EE:02 Headset\n";
        let connected = "Device AA:BB:CC:DD:EE:02 Headset\n";
        let list = parse_bt_devices(paired, connected);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Headset");
        assert!(list[0].connected && list[0].paired);
        assert!(list[1].paired && !list[1].connected);
    }

    #[test]
    fn bluetooth_rejects_bad_addresses() {
        assert!(is_mac("AA:BB:CC:DD:EE:FF"));
        assert!(!is_mac("not-a-mac"));
        assert!(!is_mac("AA:BB:CC:DD:EE"));
        assert!(!is_mac("AA:BB:CC:DD:EE:FF; rm -rf /"));
    }

    #[test]
    fn cpu_and_mem_parsing() {
        let stat = "cpu  10 2 3 50 5 0 0 0 0 0\ncpu0 1 1 1 1";
        assert_eq!(parse_cpu_line(stat), Some((55, 70)));
        let mem = "MemTotal: 8000000 kB\nMemFree: 100 kB\nMemAvailable: 2000000 kB\n";
        assert_eq!(parse_meminfo(mem), (8_000_000, 2_000_000));
    }

    #[test]
    fn network_facts_keep_iface_address_and_internet_separate() {
        let mut net = NetState::default();
        net.iface = "wlan0".into();
        net.iface_kind = "wifi".into();
        net.iface_state = "connected".into();
        net.addr = "192.168.1.42/24".into();
        net.dhcp_method = "auto".into();
        net.gateway = "192.168.1.1".into();
        net.dns = "1.1.1.1".into();
        net.probe_ok = Some(false);
        net.probe_at = "12:40".into();
        net.probe_detail = "No internet: probe got no response".into();
        net.last_at = "12:40".into();
        let (iface, addr, dhcp, internet, short, _) = network_facts(&net);
        assert!(iface.contains("wlan0") && iface.contains("Wi-Fi"));
        assert_eq!(addr, "192.168.1.42/24");
        assert!(dhcp.contains("DHCP (automatic)") && dhcp.contains("gateway 192.168.1.1") && dhcp.contains("DNS 1.1.1.1"));
        assert!(internet.contains("No internet") && internet.contains("12:40"));
        assert_eq!(short, "No internet");
        // DHCP failure must not hide the interface or an address that exists.
        net.addr = String::new();
        let (_, addr, dhcp, _, short, _) = network_facts(&net);
        assert_eq!(addr, "No IPv4 address");
        assert!(dhcp.contains("DHCP gave no lease"));
        assert_eq!(short, "No connection");
        // No adapter at all is its own state.
        let empty = NetState::default();
        let (iface, addr, dhcp, internet, short, _) = network_facts(&empty);
        assert_eq!(iface, "No network interface");
        assert_eq!(addr, "No address");
        assert_eq!(dhcp, "No DHCP lease");
        assert!(internet.starts_with("No connection"));
        assert_eq!(short, "No connection");
    }

    #[test]
    fn battery_text_never_invents_a_reading() {
        assert_eq!(BatteryInfo::default().text(), "No battery");
        let ac = BatteryInfo { has_battery: false, ac_online: Some(true), ..Default::default() };
        assert_eq!(ac.text(), "AC power · No battery");
        let bat = BatteryInfo { has_battery: true, percent: 73, charging: true, ..Default::default() };
        assert!(bat.text().contains("73%") && bat.text().contains("charging"));
    }

    #[test]
    fn cidr_pick_and_dhcp_probe_parsing() {
        let out = "2: wlan0    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n";
        assert_eq!(pick_cidr(out), "192.168.1.20/24");
        assert_eq!(pick_cidr(""), "");
    }

    #[test]
    fn uptime_and_ip_formatting() {
        assert_eq!(format_uptime(45), "0m");
        assert_eq!(format_uptime(3_900), "1h 5m");
        assert_eq!(format_uptime(180_000), "2d 2h");
        let route = "2: wlan0    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n";
        assert_eq!(pick_ipv4(route), "192.168.1.20");
        assert_eq!(pick_ipv4("1: eth0    inet 10.0.0.5/8 brd 10.255.255.255 scope global eth0\n"), "10.0.0.5");
        assert_eq!(pick_ipv4(""), "");
    }
}
