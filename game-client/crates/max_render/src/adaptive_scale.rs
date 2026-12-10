//! Adaptive render scale `S` of the automatic window mode.
//!
//! In **auto mode** — a launch that named neither a render scale nor a window
//! target (`--hd`/`--hd-scale`, `--resolution`, `display.scale`,
//! `display.resolution`, `window.scale`/`--scale N`, or a `Setup` video choice)
//! — the window no longer stretches a fixed frame: the window keeps its size and
//! the finished `640×480` frame is fitted into its 4:3 content area by the
//! uniform fractional scale ([`crate::frame_scale::FractionalFrameScale`]).
//!
//! # The automatic multiplier is `1` (owner decision 2026-12-10)
//!
//! The automatic mode used to pick the largest `S ∈ {1, 2}` whose frame covered
//! the content area, i.e. every window larger than `640×480` silently ran the
//! `1280×960` HD frame. The owner removed the HD default: the game starts
//! pixel-perfect (`S = 1`), and HD is an **explicit** presentation choice only
//! (`display.scale: 2`/`4`, `--hd`, `--hd-scale N`, `--resolution`,
//! `display.resolution`, the `Setup` dialog). The rule therefore always answers
//! `S = 1`: a larger window upscales the pixel-perfect frame with the nearest
//! neighbour (the historical SDL path), and a smaller window (possible only on
//! a resized window) downscales it with the linear filter.
//!
//! The previous cap (`S ≤ 2`, `ADAPTIVE_MAX_SCALE`) is kept as the API contract
//! of the automatic mode: it is now `1`, so an automatic launch can never turn
//! HD back on. The `S = 2`/`S = 4` frames stay reachable through the explicit
//! switches above and are not part of this module.
//!
//! The module is pure integer arithmetic (no SDL, no window), so the rule is
//! unit-tested without a display.

use crate::frame_scale::{FRAME_HEIGHT, FRAME_WIDTH};
use crate::render_scale::{RenderScale, PIXEL_PERFECT_SCALE};

/// The presentation multipliers the automatic rule may choose.
///
/// `1` only: the automatic mode is the pixel-perfect presentation since
/// 2026-12-10, HD is an explicit choice (`adaptive-scale.md`).
pub const ADAPTIVE_SCALES: [u32; 1] = [PIXEL_PERFECT_SCALE];

/// The largest automatic multiplier (`×1` — the pixel-perfect frame).
pub const ADAPTIVE_MAX_SCALE: u32 = PIXEL_PERFECT_SCALE;

/// Automatic `S` for a **content area** of `content_w × content_h` pixels.
///
/// Always [`RenderScale::PixelPerfect`]: the automatic mode is 1:1 and the
/// fractional fit of the frame fills the content area. The arguments are kept
/// so the window code and its tests have one stable entry point and a future
/// presentation rule can use the measured area again.
pub fn adaptive_scale(content_w: u32, content_h: u32) -> RenderScale {
    let _ = (content_w, content_h, FRAME_WIDTH, FRAME_HEIGHT);

    RenderScale::PixelPerfect
}

/// Automatic `S` for a `window_w × window_h` drawable.
///
/// The content area is the largest 4:3 rectangle that fits the drawable — the
/// exact area the frame occupies in the window (the same uniform fit as
/// [`crate::frame_scale::FractionalFrameScale`]) — but the automatic mode is
/// pixel-perfect for every window, so the measurement only documents the entry
/// point; see [`adaptive_scale`].
pub fn adaptive_scale_for_window(window_w: u32, window_h: u32) -> RenderScale {
    adaptive_scale(window_w, window_h)
}

#[cfg(test)]
#[path = "adaptive_scale_tests.rs"]
mod tests;
