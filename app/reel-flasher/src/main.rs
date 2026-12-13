// SPDX-License-Identifier: GPL-3.0-or-later
//! Flash a Reel image to a USB stick.
//!
//! A Reel stick can hold one architecture or both. One image contains the
//! whole EFI System Partition, so the firmware picks `BOOTX64.EFI` or
//! `BOOTAA64.EFI` from the same partition. The flasher never joins two raw
//! images by hand: `--both` writes the single image that `./build.sh --usb`
//! produces.
//!
//! This program writes raw bytes to a block device. It refuses the disk that
//! holds `/`, any disk with a mounted partition, and any disk that is too
//! small. A checksum file next to the image is verified before the first
//! byte is written.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

const USAGE: &str = "\
reel-flasher - write a Reel image to a USB stick

Usage:
  reel-flasher --list
  reel-flasher --device DEVICE [--image FILE] [--yes]
  reel-flasher --device DEVICE --both [--yes]

Options:
  --list           List block devices and show which one holds the system.
  --device PATH    Whole disk to erase, for example /dev/sdX or /dev/nvme0n1.
                   A partition such as /dev/sdX1 is refused.
  --image FILE     Raw image to write. Default: dist/reel-<hostarch>.img.
  --both           Write dist/reel-usb.img, which boots on x86_64 and arm64.
                   Make it with: ./build.sh --usb
  --yes, -y        Do not ask for the device path. Use with care.
  --help, -h       Show this text.

The write erases the whole device and every partition on it. Watch state
lives at /reel/reel-state on the stick; copy that folder first if you want
to keep your watch positions.
";

const MIB: u64 = 1024 * 1024;
const BUFFER_BYTES: usize = 4 * 1024 * 1024;
const PROGRESS_EVERY: u64 = 256 * MIB;

#[derive(Debug, PartialEq)]
enum Action {
    Help,
    List,
    Flash(FlashOptions),
}

#[derive(Debug, PartialEq)]
struct FlashOptions {
    image: Option<PathBuf>,
    device: PathBuf,
    both: bool,
    yes: bool,
}

fn main() -> ExitCode {
    let action = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("reel-flasher: {e}");
            eprintln!("\nRun `reel-flasher --help` for the full instructions.");
            return ExitCode::FAILURE;
        }
    };
    let result = match action {
        Action::Help => {
            // Do not panic when the output is piped into `head`.
            let _ = writeln!(io::stdout(), "{USAGE}");
            Ok(())
        }
        Action::List => list_devices(),
        Action::Flash(options) => flash(options),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("reel-flasher: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Pure argument parser. Unit tests use this directly.
fn parse_args<I>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let mut image: Option<PathBuf> = None;
    let mut device: Option<PathBuf> = None;
    let mut both = false;
    let mut yes = false;
    let mut list = false;
    let mut help = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--image" => image = Some(next_value(&mut args, "--image")?),
            "--device" => device = Some(next_value(&mut args, "--device")?),
            "--both" => both = true,
            "--list" => list = true,
            "--yes" | "-y" => yes = true,
            "--help" | "-h" => help = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`"));
            }
            other => {
                return Err(format!("unexpected argument `{other}`"));
            }
        }
    }

    if help {
        return Ok(Action::Help);
    }
    if list {
        if device.is_some() || image.is_some() || both {
            return Err("--list works on its own".into());
        }
        return Ok(Action::List);
    }
    if both && image.is_some() {
        return Err("use either --image or --both, not both".into());
    }
    let device = device.ok_or_else(|| "missing --device. Run `reel-flasher --list` first.".to_string())?;
    Ok(Action::Flash(FlashOptions { image, device, both, yes }))
}

fn next_value<I>(args: &mut I, flag: &str) -> Result<PathBuf, String>
where
    I: Iterator<Item = String>,
{
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| format!("{flag} needs a value"))
}

/// Pick the image for this machine. `dist/reel-usb.img` is used with
/// `--both`; otherwise the host architecture decides, with a fallback when
/// only one image exists.
fn select_image(
    explicit: Option<&Path>,
    both: bool,
    dist: &Path,
    host_arch: &str,
) -> Result<PathBuf, String> {
    select_image_with(explicit, both, dist, host_arch, &|p| p.is_file())
}

fn select_image_with(
    explicit: Option<&Path>,
    both: bool,
    dist: &Path,
    host_arch: &str,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if both {
        let path = dist.join("reel-usb.img");
        if !exists(&path) {
            return Err(format!(
                "{} is missing. Build the two-architecture image with `./build.sh --usb`.",
                path.display()
            ));
        }
        return Ok(path);
    }

    const ARCHES: [&str; 2] = ["x86_64", "aarch64"];
    let host = normalize_arch(host_arch);
    if let Some(arch) = host {
        let path = dist.join(format!("reel-{arch}.img"));
        if exists(&path) {
            return Ok(path);
        }
    }
    let present: Vec<&str> = ARCHES
        .iter()
        .copied()
        .filter(|a| exists(&dist.join(format!("reel-{a}.img"))))
        .collect();
    match present.as_slice() {
        [only] => Ok(dist.join(format!("reel-{only}.img"))),
        [] => Err(format!(
            "no image in {}. Run `./build.sh` first.",
            dist.display()
        )),
        _ => Err(format!(
            "both x86_64 and arm64 images are in {}, but this host is `{host_arch}`. Pass --image or --both.",
            dist.display()
        )),
    }
}

fn normalize_arch(arch: &str) -> Option<&'static str> {
    match arch.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "x86-64" | "amd64" | "x64" => Some("x86_64"),
        "aarch64" | "arm64" | "arm64e" => Some("aarch64"),
        _ => None,
    }
}

fn flash(options: FlashOptions) -> Result<(), String> {
    if cfg!(not(target_os = "linux")) {
        return Err(
            "reel-flasher runs on Linux. On Windows use Rufus in DD mode, on macOS use \
             `dd if=reel-x86_64.img of=/dev/rdiskN bs=4m`."
                .into(),
        );
    }

    let dist = Path::new("dist");
    let image = select_image(
        options.image.as_deref(),
        options.both,
        dist,
        std::env::consts::ARCH,
    )?;
    let image_size = validate_image(&image)?;
    let target = resolve_target(&options.device)?;

    if let Some(root) = root_disk() {
        if root == target.name {
            return Err(format!(
                "/dev/{} holds the running system and cannot be flashed.",
                target.name
            ));
        }
    }

    let mounts = disk_mounts(&target.name);
    if !mounts.is_empty() {
        return Err(format!(
            "/dev/{} has this mounted: {}. Unmount every partition first.",
            target.name,
            mounts.join(", ")
        ));
    }
    if disk_has_holders(&target.name) {
        return Err(format!(
            "/dev/{} holds an active LVM or RAID member. Deactivate it first.",
            target.name
        ));
    }
    if target.size < image_size {
        return Err(format!(
            "/dev/{} is {} but the image is {}. Use a larger stick.",
            target.name,
            human(target.size),
            human(image_size)
        ));
    }

    verify_checksum(&image)?;

    eprintln!("Image:  {} ({})", image.display(), human(image_size));
    eprintln!(
        "Device: /dev/{} ({}, {}{})",
        target.name,
        human(target.size),
        if target.removable { "removable" } else { "not removable" },
        if target.model.is_empty() { String::new() } else { format!(", {}", target.model) }
    );
    if !target.removable {
        eprintln!("Warning: this is not a removable disk.");
    }
    if !options.yes {
        eprintln!("\nThis erases /dev/{} and every partition on it.", target.name);
        eprintln!("Type /dev/{} to continue:", target.name);
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|e| format!("cannot read the answer: {e}"))?;
        let typed = answer.trim();
        if typed != target.path.display().to_string()
            && typed != format!("/dev/{}", target.name)
        {
            return Err("cancelled; nothing was written".into());
        }
    }

    let started = Instant::now();
    let mut input =
        std::fs::File::open(&image).map_err(|e| format!("open {}: {e}", image.display()))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .open(&target.path)
        .map_err(|e| format!("open /dev/{}: {e} (run as root)", target.name))?;

    eprintln!("Writing...");
    let mut buffer = vec![0u8; BUFFER_BYTES];
    let mut written = 0u64;
    let mut next_mark = PROGRESS_EVERY;
    loop {
        let n = input
            .read(&mut buffer)
            .map_err(|e| format!("read {}: {e}", image.display()))?;
        if n == 0 {
            break;
        }
        output
            .write_all(&buffer[..n])
            .map_err(|e| format!("write /dev/{}: {e} (the stick is incomplete)", target.name))?;
        written += n as u64;
        if written >= next_mark && written < image_size {
            eprintln!("  {} / {}", human(written), human(image_size));
            next_mark += PROGRESS_EVERY;
        }
    }
    output
        .flush()
        .map_err(|e| format!("flush /dev/{}: {e}", target.name))?;
    output
        .sync_all()
        .map_err(|e| format!("sync /dev/{}: {e}", target.name))?;
    drop(output);

    let sync = Command::new("sync").status();
    if let Ok(status) = sync {
        if !status.success() {
            eprintln!("warning: `sync` exited with {status}");
        }
    }

    if written != image_size {
        return Err(format!(
            "wrote {written} bytes but the image has {image_size}. Flash the stick again."
        ));
    }
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    eprintln!(
        "\nFlashed {} to /dev/{}: {} in {:.1}s ({:.1} MiB/s).",
        image.display(),
        target.name,
        human(written),
        seconds,
        written as f64 / MIB as f64 / seconds
    );
    eprintln!("You can remove the stick after its activity light stops.");
    Ok(())
}

fn validate_image(path: &Path) -> Result<u64, String> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    for (suffix, tool) in [
        (".xz", "xz -dk"),
        (".gz", "gzip -dk"),
        (".zst", "zstd -dk"),
        (".bz2", "bzip2 -dk"),
    ] {
        if name.ends_with(suffix) {
            return Err(format!(
                "{} is compressed. Decompress it first (`{tool} {}`) and flash the .img.",
                path.display(),
                path.display()
            ));
        }
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("image {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    if meta.len() < MIB {
        return Err(format!(
            "{} is only {} bytes, so it is not a Reel image",
            path.display(),
            meta.len()
        ));
    }
    Ok(meta.len())
}

#[derive(Debug)]
struct Target {
    path: PathBuf,
    name: String,
    size: u64,
    removable: bool,
    model: String,
}

fn resolve_target(path: &Path) -> Result<Target, String> {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{} has no device name", path.display()))?
        .to_string();
    if name.starts_with("loop") || name.starts_with("ram") || name.starts_with("zram") {
        return Err(format!("/dev/{name} is not a USB disk"));
    }
    let sys = Path::new("/sys/block").join(&name);
    if !sys.is_dir() {
        let class = Path::new("/sys/class/block").join(&name);
        if class.join("partition").exists() {
            return Err(format!(
                "/dev/{name} is a partition. Pass the whole disk, for example /dev/{}.",
                name.trim_end_matches(|c: char| c.is_ascii_digit())
            ));
        }
        return Err(format!("{} is not a block device", path.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if let Ok(meta) = std::fs::metadata(&canonical) {
            if !meta.file_type().is_block_device() {
                return Err(format!("{} is not a block device", canonical.display()));
            }
        }
    }
    let size = sys_u64(&sys.join("size"))
        .map(|sectors| sectors.saturating_mul(512))
        .ok_or_else(|| format!("cannot read the size of /dev/{name}"))?;
    let removable = std::fs::read_to_string(sys.join("removable"))
        .map(|v| v.trim() == "1")
        .unwrap_or(false);
    let model = std::fs::read_to_string(sys.join("device/model"))
        .map(|v| v.trim().to_string())
        .unwrap_or_default();
    Ok(Target { path: PathBuf::from(format!("/dev/{name}")), name, size, removable, model })
}

fn list_devices() -> Result<(), String> {
    if cfg!(not(target_os = "linux")) {
        return Err("device listing needs Linux (/sys/block)".into());
    }
    let root = root_disk();
    let entries = std::fs::read_dir("/sys/block").map_err(|e| format!("/sys/block: {e}"))?;
    let mut disks: Vec<Target> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_interesting_disk(&name) {
            continue;
        }
        let path = entry.path();
        let size = sys_u64(&path.join("size"))
            .map(|s| s.saturating_mul(512))
            .unwrap_or(0);
        if size == 0 {
            continue;
        }
        let removable = std::fs::read_to_string(path.join("removable"))
            .map(|v| v.trim() == "1")
            .unwrap_or(false);
        let model = std::fs::read_to_string(path.join("device/model"))
            .map(|v| v.trim().to_string())
            .unwrap_or_else(|_| "virtual".into());
        disks.push(Target { path: PathBuf::from(format!("/dev/{name}")), name, size, removable, model });
    }
    disks.sort_by(|a, b| a.name.cmp(&b.name));

    println!(
        "{:<12} {:>10}  {:<9} {:<28} {}",
        "DEVICE", "SIZE", "REMOVABLE", "MODEL", "MOUNTS"
    );
    for disk in &disks {
        let mut mounts = disk_mounts(&disk.name);
        if disk_has_holders(&disk.name) {
            mounts.push("LVM/RAID member".into());
        }
        let is_root = root.as_deref() == Some(disk.name.as_str());
        if is_root {
            mounts.push("holds / (unsafe)".into());
        }
        let mounts = if mounts.is_empty() { "unmounted".to_string() } else { mounts.join(", ") };
        println!(
            "{:<12} {:>10}  {:<9} {:<28} {}",
            format!("/dev/{}", disk.name),
            human(disk.size),
            if disk.removable { "yes" } else { "no" },
            truncate(&disk.model, 28),
            mounts
        );
    }
    println!("\nPass one whole disk with --device. Never write to the disk that holds /.");
    Ok(())
}

fn is_interesting_disk(name: &str) -> bool {
    if ["loop", "zram", "ram", "dm-", "md", "sr", "fd", "nbd", "rbd"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return false;
    }
    if name.ends_with("boot0") || name.ends_with("boot1") || name.ends_with("rpmb") {
        return false;
    }
    true
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn sys_u64(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn read_mounts() -> Vec<(String, String)> {
    std::fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let source = fields.next()?.to_string();
            let mount = fields.next()?.to_string();
            Some((source, mount))
        })
        .collect()
}

/// Name of the whole disk that backs a device or partition.
fn disk_of_source(source: &str) -> Option<String> {
    let canonical = std::fs::canonicalize(source).unwrap_or_else(|_| PathBuf::from(source));
    let name = canonical.file_name()?.to_str()?.to_string();
    let class = Path::new("/sys/class/block").join(&name);
    if !class.exists() {
        return None;
    }
    if class.join("partition").exists() {
        let real = std::fs::canonicalize(&class).ok()?;
        return real
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
    }
    Some(name)
}

fn disk_mounts(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (source, mount) in read_mounts() {
        if disk_of_source(&source).as_deref() == Some(name) {
            out.push(mount);
        }
    }
    if let Ok(swaps) = std::fs::read_to_string("/proc/swaps") {
        for line in swaps.lines().skip(1) {
            if let Some(source) = line.split_whitespace().next() {
                if disk_of_source(source).as_deref() == Some(name) {
                    out.push("swap".into());
                }
            }
        }
    }
    out
}

fn root_disk() -> Option<String> {
    if let Some((source, _)) = read_mounts().into_iter().find(|(_, mount)| mount == "/") {
        disk_of_source(&source)
    } else {
        None
    }
}

fn disk_has_holders(name: &str) -> bool {
    let block = Path::new("/sys/block").join(name);
    if holders_nonempty(&block) {
        return true;
    }
    if let Ok(children) = std::fs::read_dir(&block) {
        for child in children.flatten() {
            let path = child.path();
            if path.join("partition").exists() && holders_nonempty(&path) {
                return true;
            }
        }
    }
    false
}

fn holders_nonempty(path: &Path) -> bool {
    std::fs::read_dir(path.join("holders"))
        .map(|mut dir| dir.next().is_some())
        .unwrap_or(false)
}

fn verify_checksum(image: &Path) -> Result<(), String> {
    let sidecar = PathBuf::from(format!("{}.sha256", image.display()));
    if !sidecar.is_file() {
        return Ok(());
    }
    let text =
        std::fs::read_to_string(&sidecar).map_err(|e| format!("read {}: {e}", sidecar.display()))?;
    let expected = text
        .split_whitespace()
        .next()
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{} does not start with a SHA-256 value", sidecar.display()))?;
    eprintln!("Checking the SHA-256 checksum...");
    let actual = sha256_file(image)?;
    if actual != expected {
        return Err(format!(
            "checksum mismatch for {}.\n  expected {expected}\n  actual   {actual}\nThe image is incomplete or changed. Build it again.",
            image.display()
        ));
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_a_plain_flash() {
        let action = parse_args(args(&["--device", "/dev/sdz", "--yes"])).unwrap();
        assert_eq!(
            action,
            Action::Flash(FlashOptions {
                image: None,
                device: PathBuf::from("/dev/sdz"),
                both: false,
                yes: true,
            })
        );
    }

    #[test]
    fn parses_image_and_device() {
        let action = parse_args(args(&["--image", "dist/custom.img", "--device", "/dev/sdz"])).unwrap();
        match action {
            Action::Flash(o) => {
                assert_eq!(o.image, Some(PathBuf::from("dist/custom.img")));
                assert!(!o.yes);
            }
            _ => panic!("wrong action"),
        }
    }

    #[test]
    fn requires_a_device() {
        let err = parse_args(args(&["--yes"])).unwrap_err();
        assert!(err.contains("--device"));
    }

    #[test]
    fn rejects_image_with_both() {
        let err = parse_args(args(&["--device", "/dev/sdz", "--image", "x.img", "--both"]))
            .unwrap_err();
        assert!(err.contains("--image or --both"));
    }

    #[test]
    fn rejects_list_with_a_device() {
        let err = parse_args(args(&["--list", "--device", "/dev/sdz"])).unwrap_err();
        assert!(err.contains("on its own"));
    }

    #[test]
    fn rejects_a_missing_value() {
        let err = parse_args(args(&["--device"])).unwrap_err();
        assert!(err.contains("needs a value"));
    }

    #[test]
    fn help_wins_over_other_flags() {
        assert_eq!(parse_args(args(&["--help"])).unwrap(), Action::Help);
    }

    #[test]
    fn select_image_uses_the_host_arch() {
        let dist = Path::new("/dist");
        let exists = |p: &Path| p.ends_with("reel-x86_64.img");
        let got = select_image_with(None, false, dist, "x86_64", &exists).unwrap();
        assert_eq!(got, PathBuf::from("/dist/reel-x86_64.img"));
    }

    #[test]
    fn select_image_maps_arm64_names() {
        let dist = Path::new("/dist");
        let exists = |p: &Path| p.ends_with("reel-aarch64.img");
        let got = select_image_with(None, false, dist, "arm64", &exists).unwrap();
        assert_eq!(got, PathBuf::from("/dist/reel-aarch64.img"));
    }

    #[test]
    fn select_image_falls_back_to_the_only_image() {
        let dist = Path::new("/dist");
        let exists = |p: &Path| p.ends_with("reel-aarch64.img");
        let got = select_image_with(None, false, dist, "x86_64", &exists).unwrap();
        assert_eq!(got, PathBuf::from("/dist/reel-aarch64.img"));
    }

    #[test]
    fn select_image_needs_a_choice_when_both_exist() {
        let dist = Path::new("/dist");
        let exists = |p: &Path| p.ends_with("reel-x86_64.img") || p.ends_with("reel-aarch64.img");
        let err = select_image_with(None, false, dist, "riscv64", &exists).unwrap_err();
        assert!(err.contains("--image or --both"));
    }

    #[test]
    fn host_arch_wins_when_both_exist() {
        let dist = Path::new("/dist");
        let exists = |p: &Path| p.ends_with("reel-x86_64.img") || p.ends_with("reel-aarch64.img");
        let got = select_image_with(None, false, dist, "x86_64", &exists).unwrap();
        assert_eq!(got, PathBuf::from("/dist/reel-x86_64.img"));
    }

    #[test]
    fn select_both_requires_the_usb_image() {
        let err = select_image(None, true, Path::new("/dist"), "x86_64").unwrap_err();
        assert!(err.contains("--usb"));
    }

    #[test]
    fn explicit_image_wins() {
        let dist = Path::new("/dist");
        let got = select_image(Some(Path::new("some.img")), false, dist, "x86_64").unwrap();
        assert_eq!(got, PathBuf::from("some.img"));
    }

    #[test]
    fn human_sizes_are_readable() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1024 * 1024), "1.0 MiB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn truncates_long_models() {
        assert_eq!(truncate("short", 10), "short");
        assert!(truncate("a very long model name here", 10).chars().count() <= 10);
    }

    #[test]
    fn filters_virtual_disks() {
        assert!(!is_interesting_disk("loop0"));
        assert!(!is_interesting_disk("zram0"));
        assert!(!is_interesting_disk("dm-1"));
        assert!(is_interesting_disk("sda"));
        assert!(is_interesting_disk("nvme0n1"));
        assert!(is_interesting_disk("mmcblk0"));
    }
}
