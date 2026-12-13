//! Isolated extension host. Reads one JSON request on stdin, runs the
//! extension's provider program inside a clean environment and writes one
//! JSON response on stdout. The UI never gets more than that line.
//!
//! Isolation model:
//! * a separate process with an empty environment except PATH, HOME,
//!   REEL_EXT_DIR, TMPDIR and the C locale;
//! * one request and one reply, both JSON, no inherited file descriptors;
//! * the provider is stopped after ten seconds;
//! * no settings, API keys or watch state are passed to it.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MAX_INPUT: usize = 64 * 1024;
const MAX_OUTPUT: usize = 64 * 1024;
// Slightly under the parent's ten seconds, so this process can stop the
// provider and clean up before the parent kills it.
const TIMEOUT: Duration = Duration::from_secs(9);

fn main() {
    let (dir, selftest) = match parse_args() {
        Ok(v) => v,
        Err(e) => {
            print_error(&e);
            std::process::exit(2);
        }
    };

    if selftest {
        match run_selftest() {
            Ok(()) => {
                println!("{{\"selftest\":\"ok\"}}");
                return;
            }
            Err(e) => {
                print_error(&e);
                std::process::exit(1);
            }
        }
    }

    let Some(dir) = dir else {
        print_error("missing --dir");
        std::process::exit(2);
    };
    let mut input = String::new();
    let stdin = std::io::stdin();
    if let Err(e) = stdin.lock().take(MAX_INPUT as u64 + 1).read_to_string(&mut input) {
        print_error(&format!("cannot read request: {e}"));
        return;
    }
    if input.len() > MAX_INPUT {
        print_error("request is too large");
        return;
    }
    let request: serde_json::Value = match serde_json::from_str(&input) {
        Ok(v) => v,
        Err(e) => {
            print_error(&format!("bad request: {e}"));
            return;
        }
    };
    match run(&dir, &request) {
        Ok(reply) => println!("{reply}"),
        Err(e) => print_error(&e),
    }
}

fn parse_args() -> Result<(Option<PathBuf>, bool), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = None;
    let mut selftest = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                i += 1;
                let value = args.get(i).ok_or("--dir needs a path")?;
                dir = Some(PathBuf::from(value));
            }
            "--selftest" => selftest = true,
            "--help" | "-h" => {
                eprintln!("usage: reel-ext-host --dir <extension folder> | --selftest");
                std::process::exit(0);
            }
            other if !other.starts_with('-') && dir.is_none() => dir = Some(PathBuf::from(other)),
            other => return Err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    Ok((dir, selftest))
}

fn manifest_entry(dir: &Path) -> Result<String, String> {
    let text = fs::read_to_string(dir.join("extension.json"))
        .map_err(|e| format!("cannot read extension.json: {e}"))?;
    let manifest: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("extension.json is invalid: {e}"))?;
    let entry = manifest.get("entry").and_then(|v| v.as_str()).unwrap_or("./provider");
    if entry.is_empty() || entry.starts_with('/') || entry.split('/').any(|p| p == "..") {
        return Err("extension entry must stay inside the extension folder".into());
    }
    Ok(entry.to_string())
}

fn run(dir: &Path, request: &serde_json::Value) -> Result<String, String> {
    let dir = fs::canonicalize(dir).map_err(|e| format!("cannot open extension folder: {e}"))?;
    if !dir.is_dir() {
        return Err("extension folder is not a directory".into());
    }
    let entry = manifest_entry(&dir)?;
    let program = dir.join(&entry);
    let program = fs::canonicalize(&program).map_err(|e| format!("cannot find the extension provider: {e}"))?;
    if !program.starts_with(&dir) || !program.is_file() {
        return Err("extension provider is outside its folder".into());
    }

    let action = request.get("action").and_then(|v| v.as_str()).unwrap_or("");
    let payload = request.get("payload").cloned().unwrap_or(serde_json::Value::Null);
    let message = serde_json::json!({"action": action, "payload": payload});

    let mut child = Command::new(&program)
        .current_dir(&dir)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", &dir)
        .env("REEL_EXT_DIR", &dir)
        .env("TMPDIR", "/tmp")
        .env("LANG", "C.UTF-8")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run the extension provider: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(message.to_string().as_bytes());
    }

    let stdout = child.stdout.take().ok_or("cannot read the extension provider")?;
    let reader = thread::spawn(move || -> Result<String, String> {
        let mut text = String::new();
        stdout
            .take(MAX_OUTPUT as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|e| format!("cannot read the extension output: {e}"))?;
        if text.len() > MAX_OUTPUT {
            return Err("extension output is too large".into());
        }
        Ok(text)
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(format!("cannot wait for the extension: {e}"));
            }
        }
        if started.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err("extension took too long and was stopped".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    let output = reader.join().map_err(|_| "extension reader stopped".to_string())??;
    if !status.success() {
        return Err(format!("extension provider stopped with {status}"));
    }
    let trimmed = output.trim();
    let value: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|_| "extension returned invalid JSON")?;
    if let Some(error) = value.get("error").and_then(|v| v.as_str()) {
        return Err(error.to_string());
    }
    Ok(trimmed.to_string())
}

fn run_selftest() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("reel-ext-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("selftest folder: {e}"))?;
    let result = (|| -> Result<(), String> {
        fs::write(
            dir.join("extension.json"),
            "{\"id\":\"selftest\",\"name\":\"Self test\",\"entry\":\"./provider\"}\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(dir.join("provider"), "#!/bin/sh\ncat >/dev/null\nprintf '{\"ok\":true}\\n'\n")
            .map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.join("provider"), fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        let request = serde_json::json!({"action":"selftest","payload":{}});
        let reply = run(&dir, &request)?;
        if reply != "{\"ok\":true}" {
            return Err(format!("unexpected selftest reply: {reply}"));
        }
        // The provider must not see any secret from the parent.
        std::env::set_var("REEL_SELFTEST_SECRET", "do-not-leak");
        fs::write(
            dir.join("provider"),
            "#!/bin/sh\ncat >/dev/null\nif [ -n \"$REEL_SELFTEST_SECRET\" ]; then printf '{\"error\":\"leaked\"}\\n'; else printf '{\"ok\":true}\\n'; fi\n",
        )
        .map_err(|e| e.to_string())?;
        let reply = run(&dir, &request)?;
        if reply != "{\"ok\":true}" {
            return Err("the extension saw an inherited secret".into());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&dir);
    std::env::remove_var("REEL_SELFTEST_SECRET");
    result
}

fn print_error(message: &str) {
    println!("{}", serde_json::json!({"error": message}));
}
