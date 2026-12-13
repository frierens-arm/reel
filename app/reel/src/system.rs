//! Live system state: time, battery, Wi-Fi, Bluetooth, CPU and memory.
//!
//! A live stick has no desktop and no second console, so this module is how
//! the player reaches NetworkManager and BlueZ. Every external call has a
//! timeout. A missing tool or adapter reads as "off", never as a crash.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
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
    pub wifi_on: bool,
    pub wifi_strength: i32,
    pub bt_on: bool,
    pub cpu_pct: i32,
    pub mem_pct: i32,
    pub mem_text: String,
    pub uptime_text: String,
    pub net_text: String,
    pub ip: String,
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

fn battery() -> (i32, bool, String) {
    let mut percent: Option<i32> = None;
    let mut charging = false;
    let mut status = String::new();
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let base = entry.path();
            let kind = fs::read_to_string(base.join("type")).unwrap_or_default();
            if kind.trim() != "Battery" {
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
        Some(p) => (p.clamp(0, 100), charging, status.to_lowercase()),
        None => (-1, false, "AC power".into()),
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
    if let Some(text) = run(&["nmcli", "-t", "-f", "DEVICE,TYPE,STATE", "device", "status"]) {
        for line in text.lines() {
            let f = split_terse(line);
            if f.len() >= 3 && f[1] == "ethernet" && f[2] == "connected" {
                net.wired = true;
            }
        }
    }
    if net.wired || !net.ssid.is_empty() {
        let text = run(&["ip", "-4", "-o", "addr", "show", "scope", "global"])
            .or_else(|| run(&["hostname", "-I"]))
            .unwrap_or_default();
        net.ip = pick_ipv4(&text);
        if net.ip.is_empty() {
            net.ip = text
                .split_whitespace()
                .find(|t| t.parse::<std::net::Ipv4Addr>().is_ok())
                .unwrap_or("")
                .to_string();
        }
    }
    net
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
    let (battery_pct, battery_charging, battery_status) = battery();
    let net = network();
    let cpu_pct = cpu_percent();
    let (mem_pct, mem_text) = memory();
    let battery_text = if battery_pct >= 0 {
        format!("{battery_pct}% · {}", if battery_charging { "charging".to_string() } else { battery_status })
    } else {
        battery_status
    };
    // "full" is the only healthy value; say so when the link works but the
    // internet does not, which is the case a user cannot see otherwise.
    let note = if net.connectivity.is_empty() || net.connectivity == "full" || net.connectivity == "unknown" {
        String::new()
    } else {
        format!(" · {}", net.connectivity)
    };
    let net_text = if !net.ssid.is_empty() {
        format!("Wi-Fi · {} · {}%{note}", net.ssid, net.signal)
    } else if net.wired {
        format!("Ethernet{}{note}", if net.ip.is_empty() { String::new() } else { format!(" · {}", net.ip) })
    } else if net.wifi_on {
        "Wi-Fi on · no network".to_string()
    } else {
        "Offline".to_string()
    };
    Status {
        clock,
        date,
        battery_pct,
        battery_charging,
        battery_text,
        wifi_on: net.wifi_on,
        wifi_strength: if net.ssid.is_empty() { -1 } else { net.signal },
        bt_on: bluetooth_powered(),
        cpu_pct,
        mem_pct,
        mem_text,
        uptime_text: uptime_text(),
        net_text,
        ip: net.ip,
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
