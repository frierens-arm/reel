//! GPU probe and compatibility mode.
//!
//! The old failure on AMD laptops came from a probe that opened the DRM
//! render node read-only. VA-API needs read-write, so this probe opens the
//! node with O_RDWR and asks the DRM driver for its version. A failure is
//! not fatal: Reel falls back to software decoding and records the reason.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
            reason: "no GPU probe".into(),
            kernel: kernel_release(),
        }
    }
}

pub fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string()
}

fn timestamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn read_uevent(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn attr(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn driver_name(dir: &Path) -> String {
    fs::read_link(dir.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "unknown".into())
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

/// Inspect the system and decide how to play. The probe never assumes that
/// a GPU works: on ARM it stays off until the driver is proven.
pub fn probe(force_software: bool) -> GpuReport {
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
            return finish(report, force_software);
        }
    };

    let (rw_ok, version_ok, msg) = probe_render_node(&node);
    report.opened_read_write = rw_ok;
    report.drm_version = msg.clone();
    if !rw_ok || !version_ok {
        reason = msg;
        report.software_only = true;
        report.reason = reason;
        return finish(report, force_software);
    }

    // ARM GPU drivers are not trusted for VA-API yet, as the design asks.
    let arm = std::env::consts::ARCH == "aarch64" || std::env::consts::ARCH == "arm";
    if arm {
        report.software_only = true;
        report.reason = format!("{} on ARM: hardware decoding stays off until the driver is validated", report.driver);
        return finish(report, force_software);
    }
    // NVIDIA's DRM node is fine, but Reel does not bundle NVENC/NVDEC VA-API.
    if report.driver.contains("nvidia") || report.vendor.starts_with("NVIDIA") {
        report.software_only = true;
        report.reason = "NVIDIA has no supported VA-API driver in Reel".into();
        return finish(report, force_software);
    }
    // A clean render node with a Mesa VA-API driver is the normal case.
    let vaapi_driver = Path::new("/usr/lib/dri").exists();
    if !vaapi_driver {
        report.software_only = true;
        report.reason = "Mesa VA-API drivers are not installed".into();
        return finish(report, force_software);
    }
    report.hardware_decode = true;
    report.software_only = false;
    report.reason = format!("{} render node opened read-write", report.driver);
    finish(report, force_software)
}

fn finish(mut report: GpuReport, force_software: bool) -> GpuReport {
    if force_software && !report.software_only {
        report.software_only = true;
        report.hardware_decode = false;
        report.reason = "Compatibility mode was requested".into();
    }
    report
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
            "--- {} ---\narch={} kernel={} vendor={} device={} driver={} node={} rw={} drm={} hardware={} compat={} reason={}",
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
