//! Unit tests of the automatic render-scale rule (`adaptive-scale.md`).
//!
//! Owner decision 2026-12-10: the automatic mode is **pixel-perfect**. HD is an
//! explicit presentation choice only, so the rule must answer `S = 1` for every
//! drawable — a huge window, a tiny one, a 16:9 one, and a zero-sized one — and
//! the automatic ceiling (`ADAPTIVE_MAX_SCALE`) must stay `1`.

use super::*;
use crate::frame_scale::{FractionalFrameScale, FRAME_HEIGHT, FRAME_WIDTH};
use crate::render_scale::{HD_SCALE_X2, HD_SCALE_X4};

#[test]
fn the_automatic_mode_is_pixel_perfect_for_every_content_area() {
    for (content_w, content_h) in [
        (0, 0),
        (1, 1),
        (320, 240),
        (640, 480),
        (641, 481),
        (1024, 768),
        (1280, 960),
        (1440, 1080),
        (1920, 1440),
        (2560, 1920),
        (3840, 2160),
    ] {
        assert_eq!(
            adaptive_scale(content_w, content_h),
            RenderScale::PixelPerfect,
            "content {content_w}x{content_h} must stay 1:1"
        );
    }
}

#[test]
fn the_automatic_mode_is_pixel_perfect_for_every_drawable() {
    for (window_w, window_h) in [
        (0, 0),
        (640, 480),
        (800, 600),
        (1024, 768),
        (1280, 720),
        (1280, 960),
        (1366, 768),
        (1600, 900),
        (1920, 1080),
        (1920, 1440),
        (2560, 1440),
        (2560, 1600),
        (3840, 2160),
    ] {
        assert_eq!(
            adaptive_scale_for_window(window_w, window_h),
            RenderScale::PixelPerfect,
            "window {window_w}x{window_h} must stay 1:1"
        );
    }
}

#[test]
fn the_automatic_ceiling_is_the_pixel_perfect_frame() {
    assert_eq!(ADAPTIVE_MAX_SCALE, 1);
    assert_eq!(ADAPTIVE_SCALES, [1]);

    // The rule can never turn HD back on, not even on a 4K drawable.
    for width in (0..=8000).step_by(97) {
        for height in (0..=6000).step_by(89) {
            let chosen = adaptive_scale(width, height);

            assert_eq!(
                chosen,
                RenderScale::PixelPerfect,
                "content {width}x{height} must not become HD automatically"
            );
            assert!(chosen.scale() <= ADAPTIVE_MAX_SCALE);
        }
    }

    // HD stays an explicit presentation choice (`--hd-scale 2`/`4`,
    // `display.scale: 2`/`4`, the standard HD targets, the Setup dialog).
    assert_eq!(RenderScale::from_scale(HD_SCALE_X2), Some(RenderScale::Hd2));
    assert_eq!(RenderScale::from_scale(HD_SCALE_X4), Some(RenderScale::Hd4));
}

#[test]
fn the_content_area_is_still_measured_for_the_fractional_fit() {
    // The window entry point uses the same 4:3 content area as the frame fit:
    // the automatic multiplier ignores it now, but the geometry it describes is
    // the one the pixel-perfect frame is fitted into.
    for (window_w, window_h, content_w, content_h) in [
        (1366, 768, 1024, 768),
        (1280, 720, 960, 720),
        (1600, 900, 1200, 900),
        (1920, 1080, 1440, 1080),
        (2560, 1440, 1920, 1440),
        (2560, 1600, 2133, 1600),
    ] {
        let layout = FractionalFrameScale::fit(window_w, window_h, FRAME_WIDTH, FRAME_HEIGHT);

        assert_eq!(
            layout.content_size(),
            (content_w, content_h),
            "{window_w}x{window_h}"
        );
        assert_eq!(
            adaptive_scale_for_window(window_w, window_h),
            adaptive_scale(content_w, content_h),
            "{window_w}x{window_h}"
        );
    }
}
