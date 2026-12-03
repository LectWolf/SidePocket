use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let git_sha = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "dev".to_string());

    let build_channel = std::env::var("SIDEPOCKET_BUILD_CHANNEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "stable".to_string());

    let build_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string());

    println!("cargo:rustc-env=SIDEPOCKET_GIT_SHA={git_sha}");
    println!("cargo:rustc-env=SIDEPOCKET_BUILD_CHANNEL={build_channel}");
    println!("cargo:rustc-env=SIDEPOCKET_BUILD_TIME={build_time}");
    println!("cargo:rerun-if-env-changed=SIDEPOCKET_BUILD_CHANNEL");

    tauri_build::build();
}
