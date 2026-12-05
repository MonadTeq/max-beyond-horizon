//! Explicit switch for the port's own on-screen diagnostics.
//!
//! The original game screens carry no status/help line. The Rust client draws a
//! few of them for development and manual runs — the `LOCAL · turn … · tick=…`
//! line, "New game: choose a mission category", the mobilization "Clan: …" line,
//! the HUD message log and the `PATH n steps` row. They are presentation only
//! (never part of the snapshot/CRC), but they *are* text on the screen, and a
//! normal launch must show the original picture without them.
//!
//! Every one of those strings goes through [`status`], which returns an empty
//! string unless the operator asked for the diagnostics explicitly:
//!
//! * `--debug-text` on the command line, or
//! * `MAXBRH_DEBUG_TEXT=1|true|yes|on` in the environment
//!   (the same truthiness as `MAXBRH_TRACY`).
//!
//! The flag is a process-wide switch read at draw time: the drawing code has no
//! `App` at hand (the screens and the panels are free functions), and the state
//! is presentation only, so an atomic is enough.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether the port's diagnostic text is drawn.
static ENABLED: AtomicBool = AtomicBool::new(false);

/// Enables or disables the diagnostic text (launch flags, tests).
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

/// Whether the diagnostic text is drawn right now.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The text to draw: `text` with the flag on, nothing otherwise.
pub fn status(text: &str) -> &str {
    if enabled() {
        text
    } else {
        ""
    }
}

/// `MAXBRH_DEBUG_TEXT=1|true|yes|on` — the environment form of `--debug-text`.
pub fn env_enabled() -> bool {
    std::env::var("MAXBRH_DEBUG_TEXT")
        .map(|value| is_on(&value))
        .unwrap_or(false)
}

/// The truthiness of [`env_enabled`] (`MAXBRH_TRACY` uses the same words).
pub fn is_on(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

#[cfg(test)]
#[path = "debug_text_tests.rs"]
mod tests;
