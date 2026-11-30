//! Adaptive render scale `S` of the automatic window mode.
//!
//! In **auto mode** — a launch that named neither a render scale nor a window
//! target (`--hd`/`--hd-scale`, `--resolution`, `display.scale`,
//! `display.resolution`, `window.scale`/`--scale N`, or a `Setup` video choice)
//! — the window does not stretch a fixed frame. Every layout refresh (start,
//! window resize, fullscreen enter/leave) picks `S` from the 4:3 **content
//! area** the window offers, so the final blit is `1:1` or a **downscale**
//! (`k <= 1`, super-sampling), never a blurry upscale.
//!
//! The rule is the largest `S ∈ {1, 2, 4}` whose render frame
//! `640·S × 480·S` satisfies both:
//!
//! * **cover** — `frame_w >= content_w` and `frame_h >= content_h`, i.e. the
//!   frame fits at `k <= 1`;
//! * **oversampling bound** — `frame_w < 2·content_w` and
//!   `frame_h < 2·content_h`. A frame of exactly twice the content is the next
//!   multiplier and the smaller `S` is used instead: `640×480` renders at
//!   `S = 1` (not the exactly-2× frame of `S = 2`), and `1280×960` renders at
//!   `S = 2` (not the exactly-2× frame of `S = 4`). The bound is exclusive on
//!   purpose — it is the only reading that matches the owner's examples
//!   (`adaptive-scale.md`).
//!
//! Examples (drawable at 100% DPI, `k` relative to the render frame):
//!
//! | Drawable | Content (4:3) | `S` | `k` |
//! |---|---|---|---|
//! | 640×480 | 640×480 | 1 | 1.0 |
//! | 1024×768 | 1024×768 | 2 | 0.8 |
//! | 1280×960 | 1280×960 | 2 | 1.0 |
//! | 1920×1080 | 1440×1080 | 4 | 0.5625 |
//! | 2560×1440 | 1920×1440 | 4 | 0.75 |
//!
//! A window that fits neither condition (under half the base frame, or larger
//! than the `×4` frame) falls back to the multiplier whose fit is closest to
//! `1`: `S = 1` for a tiny content area, `S = 4` for a 4K-class window. The
//! fallback is presentation only and still goes through the uniform fractional
//! fit ([`crate::frame_scale::FractionalFrameScale`]).
//!
//! The module is pure integer arithmetic (no SDL, no window), so the rule and
//! its examples are unit-tested without a display.

use crate::frame_scale::{FractionalFrameScale, FRAME_HEIGHT, FRAME_WIDTH};
use crate::render_scale::{RenderScale, HD_SCALE_X2, HD_SCALE_X4, PIXEL_PERFECT_SCALE};

/// The presentation multipliers the rule may choose, largest first.
pub const ADAPTIVE_SCALES: [u32; 3] = [HD_SCALE_X4, HD_SCALE_X2, PIXEL_PERFECT_SCALE];

/// Render frame size of a multiplier (`640·S × 480·S`).
const fn frame_size(scale: u32) -> (u32, u32) {
    (FRAME_WIDTH * scale, FRAME_HEIGHT * scale)
}

/// Adaptive `S` for a **content area** of `content_w × content_h` pixels.
///
/// Returns the largest shipped multiplier whose render frame covers the content
/// (`frame >= content` on both axes) and stays under the oversampling bound
/// (`frame < 2·content` on both axes). When no multiplier satisfies both, see
/// the module documentation for the fallback.
pub fn adaptive_scale(content_w: u32, content_h: u32) -> RenderScale {
    let content_w = u64::from(content_w);
    let content_h = u64::from(content_h);

    for scale in ADAPTIVE_SCALES {
        let (frame_w, frame_h) = frame_size(scale);
        let frame_w = u64::from(frame_w);
        let frame_h = u64::from(frame_h);
        let covers = frame_w >= content_w && frame_h >= content_h;
        // Exclusive on purpose: a frame exactly twice the content is the next
        // multiplier (`640×480` -> S=1, `1280×960` -> S=2).
        let within_budget = frame_w < 2 * content_w && frame_h < 2 * content_h;

        if covers && within_budget {
            return RenderScale::from_scale(scale).expect("a shipped multiplier");
        }
    }

    // No multiplier matches both conditions. A content area under half of the
    // 640×480 frame cannot be covered without over-rendering on the other
    // bound either, so the smallest multiplier (a pure downscale) is kept; a
    // window larger than the ×4 frame has to upscale and takes the largest
    // multiplier, which keeps that upscale minimal.
    if content_w <= u64::from(FRAME_WIDTH / 2) || content_h <= u64::from(FRAME_HEIGHT / 2) {
        RenderScale::PixelPerfect
    } else {
        RenderScale::Hd4
    }
}

/// Adaptive `S` for a `window_w × window_h` drawable.
///
/// The content area is the largest 4:3 rectangle that fits the drawable — the
/// exact area the frame occupies in the window (the same uniform fit as
/// [`crate::frame_scale::FractionalFrameScale`]), so a 16:9 window is judged by
/// its `1440×1080` content and not by its wider drawable.
pub fn adaptive_scale_for_window(window_w: u32, window_h: u32) -> RenderScale {
    let content =
        FractionalFrameScale::fit(window_w, window_h, FRAME_WIDTH, FRAME_HEIGHT).content_size();

    adaptive_scale(content.0, content.1)
}

#[cfg(test)]
#[path = "adaptive_scale_tests.rs"]
mod tests;
