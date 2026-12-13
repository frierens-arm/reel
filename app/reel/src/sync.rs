//! Optional watch-state sync to a user's own WebDAV folder or S3 bucket.
//!
//! The state stays a single small JSON file. Reel pulls it, merges by the
//! `updated` timestamp, saves locally and pushes the merged document. No
//! account or server is included with Reel.

use crate::settings::{Settings, SyncKind};
use crate::state::WatchState;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

const REMOTE_NAME: &str = "reel-watch.json";
const REGION: &str = "us-east-1";
const SERVICE: &str = "s3";

type HmacSha256 = Hmac<Sha256>;

pub fn sync(settings: &Settings) -> Result<String, String> {
    if !settings.sync.enabled {
        return Err("sync is turned off".into());
    }
    if settings.sync.endpoint.trim().is_empty() {
        return Err("set the sync endpoint first".into());
    }
    let local = WatchState::load();
    let remote = pull(settings)?;
    let had_remote = remote.is_some();
    let mut merged = local;
    if let Some(remote) = remote {
        merged.merge(remote);
    }
    merged
        .save()
        .map_err(|e| format!("cannot save the merged watch state: {e}"))?;
    let payload = serde_json::to_vec_pretty(&merged).map_err(|e| e.to_string())?;
    push(settings, &payload)?;
    let kind = match settings.sync.kind {
        SyncKind::Webdav => "WebDAV folder",
        SyncKind::S3 => "S3 bucket",
    };
    if had_remote {
        Ok(format!(
            "Merged {} entries with your {kind}.",
            merged.entries.len()
        ))
    } else {
        Ok(format!(
            "Pushed {} entries to your {kind}.",
            merged.entries.len()
        ))
    }
}

fn pull(settings: &Settings) -> Result<Option<WatchState>, String> {
    let (status, body) = match settings.sync.kind {
        SyncKind::Webdav => {
            let url = webdav_url(settings)?;
            let mut request = crate::http::Request::get(url).timeout(25);
            if !settings.sync.username.is_empty() {
                request = request.header(
                    "Authorization",
                    &basic_auth(&settings.sync.username, &settings.sync.password),
                );
            }
            let response = request.send()?;
            (response.status, response.body)
        }
        SyncKind::S3 => s3_request(settings, "GET", &[])?,
    };
    match status {
        200 => {
            let state = serde_json::from_slice::<WatchState>(&body)
                .map_err(|e| format!("the sync file is not valid Reel watch state: {e}"))?;
            Ok(Some(state))
        }
        404 => Ok(None),
        other => Err(format!("cannot read the sync file (HTTP {other})")),
    }
}

fn push(settings: &Settings, payload: &[u8]) -> Result<(), String> {
    let (status, _body) = match settings.sync.kind {
        SyncKind::Webdav => {
            let url = webdav_url(settings)?;
            let mut request = crate::http::Request::get(url)
                .timeout(30)
                .body(payload.to_vec())
                .header("Content-Type", "application/json");
            request.method = "PUT".into();
            if !settings.sync.username.is_empty() {
                request = request.header(
                    "Authorization",
                    &basic_auth(&settings.sync.username, &settings.sync.password),
                );
            }
            let response = request.send()?;
            (response.status, response.body)
        }
        SyncKind::S3 => s3_request(settings, "PUT", payload)?,
    };
    if matches!(status, 200 | 201 | 204) {
        Ok(())
    } else {
        Err(format!("cannot write the sync file (HTTP {status})"))
    }
}

fn object_key(settings: &Settings) -> String {
    let prefix = settings.sync.prefix.trim().trim_matches('/');
    if prefix.is_empty() {
        REMOTE_NAME.into()
    } else if prefix.ends_with(".json") {
        prefix.into()
    } else {
        format!("{prefix}/{REMOTE_NAME}")
    }
}

fn webdav_url(settings: &Settings) -> Result<String, String> {
    let base = settings.sync.endpoint.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("the WebDAV endpoint must start with http:// or https://".into());
    }
    Ok(format!("{base}/{}", encode_path(&object_key(settings))))
}

fn s3_url(settings: &Settings) -> Result<(String, String, String), String> {
    let endpoint = settings.sync.endpoint.trim().trim_end_matches('/');
    if !(endpoint.starts_with("http://") || endpoint.starts_with("https://")) {
        return Err("the S3 endpoint must start with http:// or https://".into());
    }
    let bucket = settings.sync.bucket.trim();
    if bucket.is_empty() {
        return Err("set the S3 bucket name first".into());
    }
    let key = object_key(settings);
    let url = format!(
        "{endpoint}/{}/{}",
        encode_segment(bucket),
        encode_path(&key)
    );
    let (host, path) = split_url(&url)?;
    Ok((url, host, path))
}

fn s3_request(settings: &Settings, method: &str, payload: &[u8]) -> Result<(u16, Vec<u8>), String> {
    if settings.sync.access_key.is_empty() || settings.sync.secret_key.is_empty() {
        return Err("set the S3 access key and secret key first".into());
    }
    let (url, host, path) = s3_url(settings)?;
    let payload_hash = sha256_hex(payload);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (date, amz_date) = utc_parts(now);
    let headers = sign_v4_at(
        method,
        &host,
        &path,
        &settings.sync.access_key,
        &settings.sync.secret_key,
        REGION,
        &date,
        &amz_date,
        &payload_hash,
        &[],
    );
    let mut request = crate::http::Request::get(url.clone())
        .timeout(35)
        .header("Host", &host)
        .header("x-amz-date", &amz_date)
        .header("x-amz-content-sha256", &payload_hash)
        .header("Authorization", &headers);
    if method == "PUT" {
        request.method = "PUT".into();
        request = request
            .header("Content-Type", "application/json")
            .body(payload.to_vec());
    }
    let response = request.send()?;
    Ok((response.status, response.body))
}

fn basic_auth(user: &str, password: &str) -> String {
    let mut raw = Vec::with_capacity(user.len() + password.len() + 1);
    raw.extend_from_slice(user.as_bytes());
    raw.push(b':');
    raw.extend_from_slice(password.as_bytes());
    format!("Basic {}", base64(&raw))
}

fn split_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| "sync endpoint must start with http:// or https://".to_string())?;
    match rest.split_once('/') {
        Some((host, path)) => Ok((host.to_string(), format!("/{path}"))),
        None => Ok((rest.to_string(), "/".into())),
    }
}

#[allow(clippy::too_many_arguments)]
fn sign_v4_at(
    method: &str,
    host: &str,
    path: &str,
    access_key: &str,
    secret_key: &str,
    region: &str,
    date: &str,
    amz_date: &str,
    payload_hash: &str,
    extra: &[(&str, &str)],
) -> String {
    let mut headers: Vec<(String, String)> = vec![
        ("host".into(), host.into()),
        ("x-amz-content-sha256".into(), payload_hash.into()),
        ("x-amz-date".into(), amz_date.into()),
    ];
    for (k, v) in extra {
        headers.push((k.to_ascii_lowercase(), v.trim().to_string()));
    }
    headers.sort_by(|a, b| a.0.cmp(&b.0));
    let signed_headers = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers = headers
        .iter()
        .map(|(k, v)| format!("{k}:{v}\n"))
        .collect::<String>();
    let canonical_request =
        format!("{method}\n{path}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}");
    let canonical_hash = sha256_hex(canonical_request.as_bytes());
    let scope = format!("{date}/{region}/{SERVICE}/aws4_request");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{canonical_hash}");

    let mut key = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date.as_bytes());
    key = hmac_sha256(&key, region.as_bytes());
    key = hmac_sha256(&key, SERVICE.as_bytes());
    key = hmac_sha256(&key, b"aws4_request");
    let signature = hex(&hmac_sha256(&key, string_to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    )
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn utc_parts(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    let date = format!("{y:04}{m:02}{d:02}");
    let stamp = format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    );
    (date, stamp)
}

/// Howard Hinnant's days-from-civil, inverted. Days are counted from 1970.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn encode_segment(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn encode_path(value: &str) -> String {
    value
        .split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b"user:pass"), "dXNlcjpwYXNz");
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
    }

    #[test]
    fn utc_parts_are_correct() {
        let (date, stamp) = utc_parts(1_369_353_600);
        assert_eq!(date, "20130524");
        assert_eq!(stamp, "20130524T000000Z");
    }

    #[test]
    fn aws_sigv4_get_object_reference_vector() {
        // AWS S3 documentation, "Example: GET Object". These are public
        // example keys, not credentials.
        let auth = sign_v4_at(
            "GET",
            "examplebucket.s3.amazonaws.com",
            "/test.txt",
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "us-east-1",
            "20130524",
            "20130524T000000Z",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            &[("range", "bytes=0-9")],
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
    }

    #[test]
    fn object_key_uses_prefix() {
        let mut s = Settings::default();
        assert_eq!(object_key(&s), "reel-watch.json");
        s.sync.prefix = "reel/".into();
        assert_eq!(object_key(&s), "reel/reel-watch.json");
        s.sync.prefix = "backup/store.json".into();
        assert_eq!(object_key(&s), "backup/store.json");
    }
}
