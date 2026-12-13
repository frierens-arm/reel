//! Network shares. Reel mounts them read-only under /media/reel.
//!
//! All mounts are done with the distribution's helpers. This module never
//! writes to a share, never prints a password, and removes its temporary
//! credential files from /run as soon as the mount has been made.

use crate::settings::Share;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = "/media/reel";

pub fn mount_point(share: &Share) -> PathBuf {
    let mut safe = String::new();
    for c in share.name.chars().take(48) {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            safe.push(c);
        } else if !c.is_whitespace() {
            safe.push('-');
        }
    }
    let safe = safe.trim_matches('-').to_string();
    PathBuf::from(ROOT).join(if safe.is_empty() { "share" } else { &safe })
}

pub fn mounted(share: &Share) -> bool {
    let mp = mount_point(share);
    mount_table_has(&mp)
}

fn mount_table_has(mp: &Path) -> bool {
    let wanted = mp.display().to_string();
    fs::read_to_string("/proc/mounts")
        .map(|text| {
            text.lines().any(|l| {
                let mut parts = l.split_whitespace();
                let _source = parts.next();
                parts
                    .next()
                    .map(|p| unescape_mount_path(p) == wanted)
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn unescape_mount_path(raw: &str) -> String {
    // /proc/mounts escapes space and friends as \040. Mount paths here are
    // sanitized to [A-Za-z0-9_-], so only handle the common cases.
    raw.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

fn validate(share: &Share) -> Result<String, String> {
    let protocol = share.protocol.trim().to_ascii_lowercase();
    if !matches!(protocol.as_str(), "smb" | "nfs" | "sftp" | "ftp" | "webdav") {
        return Err(format!("unknown share protocol '{}'", share.protocol));
    }
    for (name, value) in [
        ("location", &share.location),
        ("share", &share.share),
        ("username", &share.username),
        ("password", &share.password),
        ("name", &share.name),
    ] {
        if value.chars().any(|c| c.is_control()) {
            return Err(format!("{name} contains a control character"));
        }
        if value.trim_start().starts_with('-') {
            return Err(format!("{name} cannot start with '-'"));
        }
        if value.contains("..") {
            return Err(format!("{name} cannot contain '..'"));
        }
    }
    if share.location.trim().is_empty() {
        return Err("a share needs a server or URL".into());
    }
    Ok(protocol)
}

/// Split "server/share/path" or "smb://server/share" without a URL parser.
fn split_smb(location: &str, share: &str) -> Result<(String, String), String> {
    let mut location = location.trim().to_string();
    for prefix in ["smb://", "cifs://"] {
        if let Some(rest) = location.strip_prefix(prefix) {
            location = rest.to_string();
        }
    }
    let location = location.trim_matches('/');
    if !share.trim().is_empty() {
        return Ok((location.to_string(), share.trim_matches('/').to_string()));
    }
    match location.split_once('/') {
        Some((server, path)) if !server.is_empty() && !path.is_empty() => {
            Ok((server.to_string(), path.to_string()))
        }
        _ => Err("SMB needs a server and a share name, for example nas.local/media".into()),
    }
}

fn split_host_path(location: &str, share: &str, default_path: &str) -> (String, String, String) {
    // Accept [user@]host[:/path] and a separate share field.
    let mut rest = location.trim().trim_end_matches('/');
    for prefix in ["sftp://", "ftp://", "http://", "https://"] {
        if let Some(r) = rest.strip_prefix(prefix) {
            rest = r;
        }
    }
    let (authority, mut path) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{p}")),
        None => (rest, String::new()),
    };
    let (user, host) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u.to_string()), h),
        None => (None, authority),
    };
    if !share.trim().is_empty() {
        path = format!("/{}", share.trim().trim_matches('/'));
    }
    if path.is_empty() {
        path = default_path.to_string();
    }
    (user.unwrap_or_default(), host.to_string(), path)
}

pub fn mount(share: &Share) -> Result<PathBuf, String> {
    let protocol = validate(share)?;
    let mp = mount_point(share);
    if mounted(share) {
        return Ok(mp);
    }
    fs::create_dir_all(&mp).map_err(|e| format!("cannot create {}: {e}", mp.display()))?;

    let result = match protocol.as_str() {
        "smb" => mount_smb(share, &mp),
        "nfs" => mount_nfs(share, &mp),
        "sftp" => mount_sftp(share, &mp),
        "ftp" => mount_ftp(share, &mp),
        "webdav" => mount_webdav(share, &mp),
        _ => unreachable!(),
    };
    if result.is_err() {
        let _ = fs::remove_dir(&mp);
    }
    result.map(|()| mp)
}

fn run(mut command: Command, what: &str) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|e| format!("{what}: cannot run helper: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    Err(format!(
        "{what}: {}",
        if line.is_empty() {
            "helper failed"
        } else {
            line
        }
    ))
}

fn mount_smb(share: &Share, mp: &Path) -> Result<(), String> {
    let (server, path) = split_smb(&share.location, &share.share)?;
    let cred_file = PathBuf::from("/run/reel").join(format!(
        "cifs-{}-{}.conf",
        std::process::id(),
        share
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(12)
            .collect::<String>()
    ));
    fs::create_dir_all("/run/reel").ok();
    let body = format!("username={}\npassword={}\n", share.username, share.password);
    fs::write(&cred_file, body).map_err(|e| format!("cannot write temporary credentials: {e}"))?;
    let _ = crate::settings::restrict(&cred_file, 0o600);

    let mut command = Command::new("mount");
    command
        .arg("-t")
        .arg("cifs")
        .arg(format!("//{server}/{path}"))
        .arg(mp)
        .arg("-o")
        .arg(format!(
            "ro,credentials={},iocharset=utf8{}",
            cred_file.display(),
            if share.username.is_empty() {
                ",guest"
            } else {
                ""
            }
        ));
    let result = run(command, "SMB mount");
    let _ = fs::remove_file(&cred_file);
    result
}

fn mount_nfs(share: &Share, mp: &Path) -> Result<(), String> {
    let location = share.location.trim();
    let source = if location.contains(':') {
        location.to_string()
    } else if !share.share.trim().is_empty() {
        format!("{location}:/{}", share.share.trim().trim_matches('/'))
    } else {
        return Err("NFS needs a server:/export path".into());
    };
    let mut command = Command::new("mount");
    command
        .arg("-t")
        .arg("nfs")
        .arg("-o")
        .arg("ro,soft,timeo=30,retrans=3")
        .arg(&source)
        .arg(mp);
    run(command, "NFS mount")
}

fn mount_sftp(share: &Share, mp: &Path) -> Result<(), String> {
    let (user, host, path) = split_host_path(&share.location, &share.share, "/");
    let user = if share.username.is_empty() {
        user
    } else {
        share.username.clone()
    };
    if host.is_empty() {
        return Err("SFTP needs a host".into());
    }
    let target = if user.is_empty() {
        host
    } else {
        format!("{user}@{host}")
    };
    let remote = format!("{target}:{path}");

    let mut command = if share.password.is_empty() {
        Command::new("sshfs")
    } else {
        let mut c = Command::new("sshpass");
        c.env("SSHPASS", &share.password).arg("-e").arg("sshfs");
        c
    };
    command
        .arg(&remote)
        .arg(mp)
        .arg("-o")
        .arg("ro,StrictHostKeyChecking=accept-new,reconnect,ServerAliveInterval=15");
    run(command, "SFTP mount")
}

fn mount_ftp(share: &Share, mp: &Path) -> Result<(), String> {
    let (user, host, path) = split_host_path(&share.location, &share.share, "/");
    if host.is_empty() {
        return Err("FTP needs a host".into());
    }
    let user = if share.username.is_empty() {
        user
    } else {
        share.username.clone()
    };
    let url = format!("ftp://{host}{path}");
    let mut command = Command::new("curlftpfs");
    command.arg(&url).arg(mp);
    if !user.is_empty() || !share.password.is_empty() {
        command
            .arg("-o")
            .arg(format!("user={user}:{}", share.password));
    }
    command.arg("-o").arg("ro");
    run(command, "FTP mount")
}

fn mount_webdav(share: &Share, mp: &Path) -> Result<(), String> {
    let location = share.location.trim();
    let url = if location.starts_with("http://") || location.starts_with("https://") {
        location.to_string()
    } else {
        format!("https://{}", location.trim_end_matches('/'))
    };
    let secret = PathBuf::from("/run/reel").join(format!(
        "dav-{}-{}.secrets",
        std::process::id(),
        share
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(12)
            .collect::<String>()
    ));
    fs::create_dir_all("/run/reel").ok();
    if !share.username.is_empty() {
        fs::write(
            &secret,
            format!("{url} {} {}\n", share.username, share.password),
        )
        .map_err(|e| format!("cannot write temporary credentials: {e}"))?;
        let _ = crate::settings::restrict(&secret, 0o600);
    }
    let mut command = Command::new("mount");
    command.arg("-t").arg("davfs").arg("-o");
    if share.username.is_empty() {
        command.arg("ro,uid=0,gid=0");
    } else {
        command.arg(format!("ro,uid=0,gid=0,secrets={}", secret.display()));
    }
    command.arg(&url).arg(mp);
    let result = run(command, "WebDAV mount");
    let _ = fs::remove_file(&secret);
    result
}

pub fn unmount(share: &Share) -> Result<(), String> {
    let mp = mount_point(share);
    if !mp.exists() {
        return Ok(());
    }
    if mount_table_has(&mp) {
        let mut command = Command::new("umount");
        command.arg(&mp);
        match run(command, "unmount") {
            Ok(()) => {}
            Err(e) => {
                // A busy mount is not an error worth hiding.
                if !e.contains("not mounted") && !e.contains("no mount point") {
                    return Err(e);
                }
            }
        }
    }
    let empty = fs::read_dir(&mp)
        .map(|mut d| d.next().is_none())
        .unwrap_or(false);
    if empty {
        let _ = fs::remove_dir(&mp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(name: &str) -> Share {
        Share {
            id: "abc123".into(),
            name: name.into(),
            protocol: "smb".into(),
            location: "nas.local/media".into(),
            share: String::new(),
            username: String::new(),
            password: String::new(),
        }
    }

    #[test]
    fn mount_point_is_safe() {
        assert_eq!(
            mount_point(&share("Living Room / USB"))
                .display()
                .to_string(),
            "/media/reel/LivingRoom-USB"
        );
        assert_eq!(
            mount_point(&share("../../etc/passwd"))
                .display()
                .to_string(),
            "/media/reel/etc-passwd"
        );
        assert_eq!(
            mount_point(&share("   ")).display().to_string(),
            "/media/reel/share"
        );
        assert!(!mount_point(&share("x"))
            .display()
            .to_string()
            .contains(".."));
    }

    #[test]
    fn split_smb_forms() {
        assert_eq!(
            split_smb("nas.local/media", "").unwrap(),
            ("nas.local".into(), "media".into())
        );
        assert_eq!(
            split_smb("smb://nas.local/media", "").unwrap(),
            ("nas.local".into(), "media".into())
        );
        assert_eq!(
            split_smb("nas.local", "films").unwrap(),
            ("nas.local".into(), "films".into())
        );
        assert!(split_smb("nas.local", "").is_err());
    }

    #[test]
    fn rejects_path_traversal_and_unknown_protocol() {
        let mut s = share("x");
        s.share = "../../etc".into();
        assert!(validate(&s).is_err());
        let mut s = share("x");
        s.protocol = "gopher".into();
        assert!(validate(&s).is_err());
        let mut s = share("x");
        s.password = "a\nb".into();
        assert!(validate(&s).is_err());
    }

    #[test]
    fn host_path_forms() {
        assert_eq!(
            split_host_path("me@media.lan/films", "", "/"),
            ("me".into(), "media.lan".into(), "/films".into())
        );
        assert_eq!(
            split_host_path("media.lan", "films", "/"),
            ("".into(), "media.lan".into(), "/films".into())
        );
        assert_eq!(
            split_host_path("sftp://media.lan", "", "/"),
            ("".into(), "media.lan".into(), "/".into())
        );
    }
}
