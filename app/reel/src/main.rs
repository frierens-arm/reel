//! Reel: a live-boot player. This binary is the whole OS from the user's
//! point of view: library, metadata, shares, extension store and playback.

mod browser;
mod compat;
mod display;
mod fmhy;
mod http;
mod library;
mod mpv;
mod providers;
mod settings;
mod shares;
mod state;
mod store;
mod sync;
mod system;
mod torrent;
mod ui;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("reel {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    if args.iter().any(|a| a == "--compat-plan") {
        let plan = compat::boot_plan();
        println!("compat={}", if plan.enabled { 1 } else { 0 });
        println!("source={}", plan.source);
        println!("reason={}", plan.reason.replace('\n', " "));
        return ExitCode::SUCCESS;
    }

    let manual = settings::Settings::load().compat_preference();
    let force_software = args.iter().any(|a| a == "--compat")
        || std::env::var("REEL_FORCE_COMPAT").map(|v| v == "1").unwrap_or(false);
    let force_reason = std::env::var("REEL_COMPAT_REASON").ok().filter(|s| !s.trim().is_empty());
    let force_source = std::env::var("REEL_COMPAT_SOURCE").ok().filter(|s| !s.trim().is_empty());
    let report = compat::probe(compat::ProbeOptions { manual, force_software, force_reason, force_source });
    compat::write_report(&report);

    if args.iter().any(|a| a == "--check") {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(e) => eprintln!("cannot encode probe: {e}"),
        }
        return ExitCode::SUCCESS;
    }

    let compat_reason = std::env::var("REEL_COMPAT_REASON").unwrap_or_default();
    match ui::run(report, compat_reason) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("reel: cannot start the UI: {e}");
            // Exit code 3 tells the session supervisor that the player did
            // not start, so it can count the failure and switch to compat.
            ExitCode::from(3)
        }
    }
}
