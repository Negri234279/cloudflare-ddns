//! Minimal logger that prints local-time timestamps plus an emoji level marker,
//! matching the style of the previous shell implementation. Uses `chrono::Local`,
//! which honours the `TZ` environment variable (with tzdata installed).

use chrono::Local;

fn now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Informational message (stdout).
pub fn info(emoji: &str, msg: impl AsRef<str>) {
    println!("{} {} {}", now(), emoji, msg.as_ref());
}

/// Warning message (stderr).
pub fn warn(msg: impl AsRef<str>) {
    eprintln!("{} ⚠️ {}", now(), msg.as_ref());
}

/// Error message (stderr).
pub fn error(msg: impl AsRef<str>) {
    eprintln!("{} ❌ {}", now(), msg.as_ref());
}
