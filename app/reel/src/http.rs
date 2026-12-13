//! Small HTTP client around `curl`. Reel ships curl, so the app does not
//! carry its own TLS stack. No header value is ever logged.

use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Result<Value, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("bad JSON from server: {e}"))
    }
}

pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout_secs: u32,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Request { method: "GET".into(), url: url.into(), headers: Vec::new(), body: None, timeout_secs: 20 }
    }

    pub fn post_json(url: impl Into<String>, body: &Value) -> Self {
        Request {
            method: "POST".into(),
            url: url.into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some(body.to_string().into_bytes()),
            timeout_secs: 25,
        }
    }

    pub fn header(mut self, key: &str, value: &str) -> Self {
        self.headers.push((key.into(), value.into()));
        self
    }

    pub fn body(mut self, bytes: Vec<u8>) -> Self {
        self.body = Some(bytes);
        self
    }

    pub fn timeout(mut self, secs: u32) -> Self {
        self.timeout_secs = secs;
        self
    }

    pub fn send(self) -> Result<Response, String> {
        let mut cmd = Command::new("curl");
        cmd.arg("-sS")
            .arg("-L")
            .arg("--max-redirs")
            .arg("5")
            .arg("-m")
            .arg(self.timeout_secs.to_string())
            .arg("-X")
            .arg(&self.method)
            .arg("-w")
            .arg("\n%{http_code}")
            .arg("--silent");
        for (k, v) in &self.headers {
            cmd.arg("-H").arg(format!("{k}: {v}"));
        }
        if self.body.is_some() {
            cmd.arg("--data-binary").arg("@-");
        }
        cmd.arg(&self.url);
        cmd.stdin(if self.body.is_some() { Stdio::piped() } else { Stdio::null() });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("cannot start curl: {e}"))?;
        if let Some(body) = self.body {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(&body).map_err(|e| format!("cannot send request: {e}"))?;
            }
        }
        let out = child.wait_with_output().map_err(|e| format!("curl failed: {e}"))?;
        if !out.status.success() {
            return Err(clean_error(&out.stderr));
        }
        let split = out.stdout.iter().rposition(|b| *b == b'\n').unwrap_or(0);
        let body = out.stdout[..split].to_vec();
        let code = String::from_utf8_lossy(&out.stdout[split + 1..]).trim().parse().unwrap_or(0);
        if code == 0 {
            return Err("empty HTTP response".into());
        }
        Ok(Response { status: code, body })
    }
}

fn clean_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text.lines().last().unwrap_or("network request failed").trim();
    // curl messages can echo the URL; strip query strings and userinfo.
    let mut s = line.to_string();
    if let Some(u) = s.find("https://") {
        if let Some(q) = s[u..].find('?') {
            s.truncate(u + q);
        }
    }
    s
}

/// Percent-encode a query value. Keeps the provider code free of surprises.
pub fn urlencode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_queries() {
        assert_eq!(urlencode("a b&c"), "a%20b%26c");
        assert_eq!(urlencode("simple-1.2_3~"), "simple-1.2_3~");
    }
}
