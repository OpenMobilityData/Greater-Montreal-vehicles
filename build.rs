//! Sets the version stamp of the build, `YYYY-MM-DD-hh-mm-ss`, in the time
//! of America/Toronto: the app shows it in its method view and on the charts
//! it exports (`env!("GMV_BUILD_STAMP")`).
//!
//! The time is asked of the system's `date` command (present on macOS and
//! Linux, where the app is built); without it the stamp says so.
//!
//! No `rerun-if-changed` line on purpose: cargo then runs this script again
//! whenever a file of the package has changed, so that a build that compiles
//! anything anew carries the time of that build.

use std::process::Command;

fn main() {
    let stamp = Command::new("date")
        .env("TZ", "America/Toronto")
        .arg("+%Y-%m-%d-%H-%M-%S")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 19 && s.chars().all(|c| c.is_ascii_digit() || c == '-'))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=GMV_BUILD_STAMP={stamp}");
}
