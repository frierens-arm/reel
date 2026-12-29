//! GPU probe and compatibility mode.
//!
//! The old failure on AMD laptops came from a probe that opened the DRM
//! render node read-only. VA-API needs read-write, so this probe opens the
//! node with O_RDWR and asks the DRM driver for its version. A failure is
//! not fatal: Reel falls back to software decoding and records the reason.
//!
//! AMD GPUs that use the radeonsi driver can still fail video decode with
//! libva error -13. Compatibility mode is turned on for them automatically
//! unless the user chose On or Off in Settings.

use crate::settings::{CompatMode, Settings};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SOURCE_AUTO_AMD: &str = "auto-amd";
pub const SOURCE_MANUAL: &str = "manual";
pub const SOURCE_BOOT_MENU: &str = "boot-menu";
pub const SOURCE_FAILURES: &str = "failures";
pub const SOURCE_MANUAL_OFF: &str = "manual-off";
pub const SOURCE_NONE: &str = "none";

fn default_source() -> String {
    SOURCE_NONE.into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GpuReport {
    pub arch: String,
    pub vendor: String,
    pub device: String,
    pub driver: String,
    pub render_node: String,
    pub opened_read_write: bool,
    pub drm_version: String,
    /// Hardware decoding is allowed only when the probe is clean.
    pub hardware_decode: bool,
    pub software_only: bool,
    /// True when the GPU is an AMD card that needs the radeonsi workaround.
    #[serde(default)]
    pub amd_workaround: bool,
    /// True when Compatibility mode is active for this start.
    #[serde(default)]
    pub compat_enabled: bool,
    /// Why the mode was chosen: auto-amd, manual, manual-off, boot-menu,
    /// failures or none.
    #[serde(default = "default_source")]
    pub compat_source: String,
    pub reason: String,
    pub kernel: String,
}

impl Default for GpuReport {
    fn default() -> Self {
        GpuReport {
            arch: std::env::consts::ARCH.into(),
            vendor: "unknown".into(),
            device: "unknown".into(),
            driver: "none".into(),
            render_node: "none".into(),
            opened_read_write: false,
            drm_version: String::new(),
            hardware_decode: false,
            software_only: true,
            amd_workaround: false,
            compat_enabled: false,
            compat_source: SOURCE_NONE.into(),
            reason: "no GPU probe".into(),
            kernel: kernel_release(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatDecision {
    pub enabled: bool,
    pub source: String,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct ProbeOptions {
    pub manual: CompatMode,
    pub force_software: bool,
    pub force_reason: Option<String>,
    pub force_source: Option<String>,
}

pub fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string()
}

fn timestamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn env_flag(name: &str) -> bool {
    std::env::var(name).map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false)
}

fn read_uevent(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn driver_name(dir: &Path) -> String {
    fs::read_link(dir.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "unknown".into())
}

/// True for an AMD GPU that uses the radeonsi userspace driver (kernel
/// `amdgpu` or `radeon`). Those cards need Compatibility mode when libva
/// fails with error -13. `device` is the PCI id (`1002:1638`) when available.
pub fn needs_amd_workaround(device: &str, vendor: &str, driver: &str) -> bool {
    let driver = driver.trim().to_ascii_lowercase();
    if !matches!(driver.as_str(), "amdgpu" | "radeon" | "radeonsi") {
        return false;
    }
    let vendor_id = device
        .split(':')
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches("0x")
        .to_ascii_lowercase();
    vendor_id == "1002" || vendor.trim().eq_ignore_ascii_case("AMD")
}

/// Pick the Compatibility mode for this start.
///
/// Precedence: boot menu entry, manual On, earlier failure fallback, manual
/// Off, then automatic AMD detection. Manual Off beats automatic detection.
pub fn decide_compat(
    manual: CompatMode,
    boot_request: bool,
    failure: Option<&str>,
    amd_workaround: bool,
    driver: &str,
) -> CompatDecision {
    if boot_request {
        return CompatDecision {
            enabled: true,
            source: SOURCE_BOOT_MENU.into(),
            reason: "Compatibility mode was selected in the boot menu.".into(),
        };
    }
    if manual == CompatMode::On {
        return CompatDecision {
            enabled: true,
            source: SOURCE_MANUAL.into(),
            reason: "Compatibility mode is on in Settings.".into(),
        };
    }
    if let Some(failure) = failure.map(str::trim).filter(|f| !f.is_empty()) {
        return CompatDecision {
            enabled: true,
            source: SOURCE_FAILURES.into(),
            reason: failure.to_string(),
        };
    }
    if manual == CompatMode::Off {
        return CompatDecision {
            enabled: false,
            source: SOURCE_MANUAL_OFF.into(),
            reason: "Compatibility mode is off in Settings.".into(),
        };
    }
    if amd_workaround {
        let drv = if driver.trim().is_empty() { "radeonsi" } else { driver.trim() };
        return CompatDecision {
            enabled: true,
            source: SOURCE_AUTO_AMD.into(),
            reason: format!("AMD GPU ({drv}) needs the radeonsi workaround (libva error -13)."),
        };
    }
    CompatDecision {
        enabled: false,
        source: SOURCE_NONE.into(),
        reason: String::new(),
    }
}

/// Open the render node read-write and issue DRM_IOCTL_VERSION.
/// `DRM_IOCTL_VERSION` is `_IOWR('d', 0x00, struct drm_version)`, 0xc0406400
/// on 64-bit Linux.
fn probe_render_node(node: &Path) -> (bool, bool, String) {
    let file = OpenOptions::new().read(true).write(true).open(node);
    let file = match file {
        Ok(f) => f,
        Err(e) => {
            return (false, false, format!("cannot open {} read-write: {e}", node.display()));
        }
    };
    #[repr(C)]
    struct DrmVersion {
        version_major: i32,
        version_minor: i32,
        version_patchlevel: i32,
        name_len: usize,
        name: *mut u8,
        date_len: usize,
        date: *mut u8,
        desc_len: usize,
        desc: *mut u8,
    }
    let mut version = DrmVersion {
        version_major: 0,
        version_minor: 0,
        version_patchlevel: 0,
        name_len: 0,
        name: std::ptr::null_mut(),
        date_len: 0,
        date: std::ptr::null_mut(),
        desc_len: 0,
        desc: std::ptr::null_mut(),
    };
    use std::os::unix::io::AsRawFd;
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), 0xc0406400u64, &mut version as *mut _) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        return (
            true,
            false,
            format!(
                "render node {} opened read-write, but the driver refused a version query: {err}",
                node.display()
            ),
        );
    }
    (
        true,
        true,
        format!(
            "DRM {}.{}.{}",
            version.version_major, version.version_minor, version.version_patchlevel
        ),
    )
}

/// Inspect the system hardware. This does not apply Compatibility mode.
fn probe_hardware() -> GpuReport {
    let mut report = GpuReport::default();
    let mut reason = String::new();
    let mut candidate: Option<(String, PathBuf)> = None;

    // Prefer a render node that belongs to a real card (not a control node).
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        let mut nodes: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        nodes.sort();
        for node in nodes {
            let name = node.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !name.starts_with("renderD") {
                continue;
            }
            let dev = node.join("device");
            let uevent = read_uevent(&dev.join("uevent")).unwrap_or_default();
            let vendor_id = uevent
                .lines()
                .find_map(|l| l.strip_prefix("PCI_ID="))
                .and_then(|v| v.split(':').next())
                .map(|v| v.to_ascii_lowercase())
                .unwrap_or_default();
            report.vendor = match vendor_id.as_str() {
                "1002" => "AMD".into(),
                "8086" => "Intel".into(),
                "10de" => "NVIDIA".into(),
                "13b5" | "0000" => "ARM/SoC".into(),
                "" => read_uevent(&dev.join("uevent"))
                    .unwrap_or_default()
                    .lines()
                    .find_map(|l| l.strip_prefix("OF_COMPATIBLE_0="))
                    .unwrap_or("unknown")
                    .to_string(),
                other => format!("PCI {other}"),
            };
            report.device = uevent
                .lines()
                .find_map(|l| l.strip_prefix("PCI_ID="))
                .map(|v| v.to_string())
                .unwrap_or_default();
            report.driver = driver_name(&dev);
            let devpath = PathBuf::from("/dev/dri").join(&name);
            if devpath.exists() {
                candidate = Some((name.clone(), devpath));
                report.render_node = format!("/dev/dri/{name}");
                break;
            }
        }
    }

    let node = match candidate {
        Some((_, p)) => p,
        None => {
            reason.push_str("no DRM render node found");
            report.reason = reason;
            report.software_only = true;
            return report;
        }
    };

    let (rw_ok, version_ok, msg) = probe_render_node(&node);
    report.opened_read_write = rw_ok;
    report.drm_version = msg.clone();
    if !rw_ok || !version_ok {
        reason = msg;
        report.software_only = true;
        report.reason = reason;
        return report;
    }

    // ARM GPU drivers are not trusted for VA-API yet, as the design asks.
    let arm = std::env::consts::ARCH == "aarch64" || std::env::consts::ARCH == "arm";
    if arm {
        report.software_only = true;
        report.reason = format!("{} on ARM: hardware decoding stays off until the driver is validated", report.driver);
        return report;
    }
    // NVIDIA's DRM node is fine, but Reel does not bundle NVENC/NVDEC VA-API.
    if report.driver.contains("nvidia") || report.vendor.starts_with("NVIDIA") {
        report.software_only = true;
        report.reason = "NVIDIA has no supported VA-API driver in Reel".into();
        return report;
    }
    // A clean render node with a Mesa VA-API driver is the normal case.
    let vaapi_driver = Path::new("/usr/lib/dri").exists();
    if !vaapi_driver {
        report.software_only = true;
        report.reason = "Mesa VA-API drivers are not installed".into();
        return report;
    }
    report.hardware_decode = true;
    report.software_only = false;
    report.reason = format!("{} render node opened read-write", report.driver);
    report
}

fn forced_decision(report: &GpuReport, opts: &ProbeOptions) -> CompatDecision {
    let source = opts
        .force_source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(SOURCE_MANUAL)
        .to_string();
    let reason = opts
        .force_reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if source == SOURCE_AUTO_AMD {
                decide_compat(CompatMode::Auto, false, None, true, &report.driver).reason
            } else {
                "Compatibility mode was requested.".into()
            }
        });
    CompatDecision { enabled: true, source, reason }
}

fn apply_compat(mut report: GpuReport, decision: CompatDecision) -> GpuReport {
    report.compat_enabled = decision.enabled;
    report.compat_source = decision.source;
    if decision.enabled {
        report.software_only = true;
        report.hardware_decode = false;
        report.reason = decision.reason;
    }
    report
}

/// Inspect the system and decide how to play. The probe never assumes that
/// a GPU works: on ARM it stays off until the driver is proven. An AMD card
/// that needs the radeonsi workaround turns Compatibility mode on by itself
/// unless the manual setting says otherwise.
pub fn probe(opts: ProbeOptions) -> GpuReport {
    let mut report = probe_hardware();
    report.amd_workaround = needs_amd_workaround(&report.device, &report.vendor, &report.driver);
    let decision = if opts.force_software {
        forced_decision(&report, &opts)
    } else {
        decide_compat(opts.manual, false, None, report.amd_workaround, &report.driver)
    };
    apply_compat(report, decision)
}

/// Decide the boot mode for the session script (`reel --compat-plan`).
/// The script passes the boot menu request, earlier failure and the legacy
/// force-compat file through the environment.
pub fn boot_plan() -> CompatDecision {
    let settings = Settings::load();
    let mut manual = settings.compat_preference();
    if env_flag("REEL_FORCE_COMPAT_FILE") || env_flag("REEL_FORCE_COMPAT") {
        manual = CompatMode::On;
    }
    let boot_request = env_flag("REEL_BOOT_REQUEST");
    let failure = std::env::var("REEL_LAST_FAILURE").ok().filter(|s| !s.trim().is_empty());
    let report = probe_hardware();
    let amd = needs_amd_workaround(&report.device, &report.vendor, &report.driver);
    decide_compat(manual, boot_request, failure.as_deref(), amd, &report.driver)
}

/// Append the report to the stick. The file is plain text so a user can
/// attach it to a bug report without any tools.
pub fn write_report(report: &GpuReport) {
    let dir = crate::settings::log_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("gpu.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "--- {} ---\narch={} kernel={} vendor={} device={} driver={} node={} rw={} drm={} hardware={} compat={} amd={} compat_mode={} source={} reason={}",
            timestamp(),
            report.arch,
            report.kernel,
            report.vendor,
            report.device,
            report.driver,
            report.render_node,
            report.opened_read_write,
            report.drm_version,
            report.hardware_decode,
            report.software_only,
            report.amd_workaround,
            report.compat_enabled,
            report.compat_source,
            report.reason
        );
    }
}

/// One short line for the UI when Reel starts in Compatibility mode.
pub fn compatibility_line(reason: &str) -> String {
    if reason.trim().is_empty() {
        "Compatibility mode: software decoding is on.".into()
    } else {
        format!("Compatibility mode: software decoding is on. {reason}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_amd_radeonsi_cards() {
        assert!(needs_amd_workaround("1002:1638", "AMD", "amdgpu"));
        assert!(needs_amd_workaround("1002:15d8", "", "radeon"));
        assert!(needs_amd_workaround("", "AMD", "amdgpu"));
        assert!(needs_amd_workaround("0x1002:744c", "", "amdgpu"));
        assert!(!needs_amd_workaround("8086:9a49", "Intel", "i915"));
        assert!(!needs_amd_workaround("10de:25a0", "NVIDIA", "nouveau"));
        assert!(!needs_amd_workaround("1af4:1050", "PCI 1af4", "virtio_gpu"));
        assert!(!needs_amd_workaround("", "ARM/SoC", "msm"));
        assert!(!needs_amd_workaround("1002:1638", "AMD", "amdgpu-pro"));
    }

    #[test]
    fn auto_mode_enables_only_for_amd() {
        let amd = decide_compat(CompatMode::Auto, false, None, true, "amdgpu");
        assert!(amd.enabled);
        assert_eq!(amd.source, SOURCE_AUTO_AMD);
        assert!(amd.reason.contains("radeonsi"));
        let intel = decide_compat(CompatMode::Auto, false, None, false, "i915");
        assert!(!intel.enabled);
        assert_eq!(intel.source, SOURCE_NONE);
        assert!(intel.reason.is_empty());
    }

    #[test]
    fn manual_setting_wins_over_auto_detection() {
        let on = decide_compat(CompatMode::On, false, None, false, "i915");
        assert!(on.enabled);
        assert_eq!(on.source, SOURCE_MANUAL);
        let off = decide_compat(CompatMode::Off, false, None, true, "amdgpu");
        assert!(!off.enabled);
        assert_eq!(off.source, SOURCE_MANUAL_OFF);
    }

    #[test]
    fn boot_menu_and_failure_fallback_still_work() {
        let boot = decide_compat(CompatMode::Off, true, None, false, "i915");
        assert!(boot.enabled);
        assert_eq!(boot.source, SOURCE_BOOT_MENU);
        let failed = decide_compat(CompatMode::Auto, false, Some("player exited"), false, "i915");
        assert!(failed.enabled);
        assert_eq!(failed.source, SOURCE_FAILURES);
        assert_eq!(failed.reason, "player exited");
        assert!(!decide_compat(CompatMode::Auto, false, Some("  "), false, "i915").enabled);
    }
}
