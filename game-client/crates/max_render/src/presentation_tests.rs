//! Unit tests A3 of `window-resolutions.md`: the geometry of the nine targets —
//! content rectangle, letterbox bars, fractional round-trip and click rejection
//! in the bars — plus the historical DPI/HD geometry that must stay unchanged.

use super::*;
use crate::window_resolution::TargetResolution;

/// Widescreen W1: the window's logical frame is the wide `(W, 480)` frame, so
/// a click at the right edge is still inside it, and a native 640×480 screen
/// centered in that frame maps to its own coordinates (`--widescreen` + HD).
#[test]
fn widescreen_geometry_maps_clicks_to_the_wide_frame_and_its_centered_native_screen() {
    let wide = ScreenGeometry::fit((854, 480), (854, 480), 854, 480);
    assert_eq!(wide.frame_size(), (854, 480));
    assert_eq!(wide.window_to_frame(853, 479), Some((853, 479)));
    assert_eq!(
        wide.window_to_frame(854, 0),
        None,
        "right of the wide frame"
    );
    // The native frame's right edge is no longer the edge of the logical frame.
    assert_eq!(wide.window_to_frame(639, 479), Some((639, 479)));

    // The 2× legacy window of the wide frame: window points are logical × 2.
    let twice = ScreenGeometry::fit((1708, 960), (1708, 960), 854, 480);
    assert_eq!(twice.window_to_frame(1150, 356), Some((575, 178)));
    assert_eq!(twice.window_to_frame(1707, 959), Some((853, 479)));
    assert_eq!(twice.window_to_frame(1708, 0), None);

    // HD: the render frame is wide·S even for a native screen, which is
    // centered inside it at logical x = (854 − 640) / 2 = 107. The mouse must
    // reach the native screen's pixels, not the wide frame's.
    let hd =
        ScreenGeometry::fit_with_render_scale((1708, 960), (1708, 960), 854, 480, RenderScale::Hd2);
    assert_eq!(hd.frame_size(), (854, 480));
    assert_eq!(hd.render_frame_size(), (1708, 960));
    assert_eq!(
        hd.window_to_centered_frame(2 * (107 + 485), 2 * 189, 640, 480),
        Some((485, 189)),
        "the centered native menu click"
    );
    assert_eq!(
        hd.window_to_frame(2 * (107 + 485), 2 * 189),
        Some((592, 189)),
        "the session's wide mapping is unchanged"
    );
    assert_eq!(
        hd.window_to_centered_frame(2 * 106, 2 * 240, 640, 480),
        None,
        "the background left of the native screen rejects the click"
    );
    assert_eq!(
        hd.window_to_centered_frame(2 * (107 + 640), 2 * 240, 640, 480),
        None,
        "the background right of the native screen rejects the click"
    );

    // Native 640×480 (no widescreen): the centered sub-frame is the whole
    // logical frame, so every mapping is the historical one.
    let native =
        ScreenGeometry::fit_with_render_scale((1280, 960), (1280, 960), 640, 480, RenderScale::Hd2);
    assert_eq!(
        native.window_to_centered_frame(970, 378, 640, 480),
        Some((485, 189))
    );
    assert_eq!(native.window_to_frame(970, 378), Some((485, 189)));
}

#[test]
fn hundred_percent_dpi_is_the_identity_geometry() {
    let geometry = ScreenGeometry::native((1280, 960), (1280, 960));

    assert_eq!(geometry.pixel_ratio(), 1.0);
    assert_eq!(geometry.scale(), 2);
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 1280, 960));
    assert!(geometry.fills_output());
    assert_eq!(geometry.window_to_frame(640, 480), Some((320, 240)));
    // A click on the right/bottom edge is still inside the frame.
    assert_eq!(geometry.window_to_frame(1279, 959), Some((639, 479)));
}

/// DPI ≠ 100% is a fractional **fill** (owner decision of 2026-11-28): a
/// 640×480-point window has a 960×720 drawable, and the frame covers it at
/// `k = 1.5` without the integer letterbox of the old layout.
#[test]
fn hundred_fifty_percent_dpi_fills_the_drawable_fractionally() {
    let geometry = ScreenGeometry::native((640, 480), (960, 720));

    assert!((geometry.pixel_ratio() - 1.5).abs() < 1e-6);
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 960, 720));
    assert!(geometry.fills_output(), "no bars from the DPI rounding");
    assert_eq!(geometry.fractional_frame_scale().integer_scale(), None);

    // Points are pixels / 1.5, then the fractional frame transform.
    assert_eq!(geometry.point_to_output(106, 80), (159, 120));
    assert_eq!(geometry.window_to_frame(106, 80), Some((106, 80)));
    assert_eq!(geometry.window_to_frame(107, 80), Some((106, 80)));
    assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
    // The centre of the window is the centre of the frame.
    assert_eq!(geometry.window_to_frame(320, 240), Some((320, 240)));
}

#[test]
fn two_hundred_percent_dpi_uses_the_fractional_scale_in_pixels() {
    // 640×480 points at 200% -> 1280×960 px: an exact 2× frame, so the mapping
    // is the historical `w / 2` one.
    let geometry = ScreenGeometry::native((640, 480), (1280, 960));

    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 1280, 960));
    assert_eq!(geometry.fractional_frame_scale().integer_scale(), Some(2));
    assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(319, 239), Some((319, 239)));
    assert_eq!(geometry.window_to_frame(639, 479), Some((639, 479)));
}

#[test]
fn fractional_windows_keep_the_4_by_3_content() {
    for (points, content, bars) in [
        ((1920, 1080), (1440, 1080), 240),
        ((3840, 2160), (2880, 2160), 480),
        ((1366, 768), (1024, 768), 171),
        ((2560, 1440), (1920, 1440), 320),
    ] {
        let geometry = ScreenGeometry::native(points, points);

        assert_eq!(
            geometry.content_rect(),
            PixelRect::new(bars, 0, content.0, content.1),
            "{points:?}"
        );
        assert_eq!(
            geometry.fractional_frame_scale().content_size(),
            (content.0 as u32, content.1 as u32),
            "{points:?}"
        );
        assert!(!geometry.fills_output(), "{points:?}");
        // The bar is rejected, the first content pixel maps to (0, 0).
        assert_eq!(geometry.window_to_frame(bars - 1, 0), None, "{points:?}");
        assert_eq!(
            geometry.window_to_frame(bars, 0),
            Some((0, 0)),
            "{points:?}"
        );
        assert_eq!(
            geometry.window_to_frame(bars + content.0 - 1, content.1 - 1),
            Some((639, 479)),
            "{points:?}"
        );
        assert_eq!(
            geometry.window_to_frame(bars + content.0, 0),
            None,
            "{points:?}"
        );
    }
}

#[test]
fn letterbox_bars_reject_clicks_at_any_scale() {
    // 1280×720: content 960×720, 160 px side bars.
    let geometry = ScreenGeometry::native((1280, 720), (1280, 720));

    assert_eq!(
        geometry.scale(),
        1,
        "the legacy integer layout keeps its factor"
    );
    assert_eq!(geometry.content_rect(), PixelRect::new(160, 0, 960, 720));
    assert!(!geometry.fills_output());
    assert_eq!(geometry.window_to_frame(0, 0), None);
    assert_eq!(geometry.window_to_frame(159, 719), None);
    assert_eq!(geometry.window_to_frame(160, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(1119, 719), Some((639, 479)));
    assert_eq!(geometry.window_to_frame(1120, 0), None);
}

#[test]
fn a_small_window_shows_the_whole_frame_reduced() {
    // A window smaller than the frame is reduced (k = 0.5), centred and shown
    // whole — the owner decision of 2026-11-30 replaced the 1:1 crop.
    let geometry = ScreenGeometry::native((320, 240), (320, 240));

    assert_eq!(geometry.scale(), 1);
    assert!(
        geometry.downscales(),
        "the render frame is larger than the drawable"
    );
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 320, 240));
    assert!(geometry.fills_output(), "no crop, no bars");
    assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(319, 239), Some((638, 478)));
    assert_eq!(geometry.window_to_frame(-1, 0), None);
    // The legacy integer accessor keeps the historical crop layout; drawing and
    // hit testing use the fractional layout above.
    assert_eq!(geometry.frame_scale().offset(), (-160, -120));
}

#[test]
fn downscales_reports_whether_the_render_frame_is_reduced() {
    for (drawable, scale, expected) in [
        ((640, 480), RenderScale::PixelPerfect, false),
        ((1280, 960), RenderScale::Hd2, false),
        ((1920, 1080), RenderScale::Hd2, false),
        ((1920, 1080), RenderScale::Hd4, true),
        ((2560, 1440), RenderScale::Hd4, true),
        ((320, 240), RenderScale::PixelPerfect, true),
    ] {
        let geometry = ScreenGeometry::fit_with_render_scale(
            drawable,
            drawable,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            scale,
        );

        assert_eq!(
            geometry.downscales(),
            expected,
            "{drawable:?} at {}",
            scale.label()
        );
    }
}

/// The adaptive 1440p fullscreen case (`S = 4`, k = 0.75): the whole interface
/// stays visible (1920×1440 content with 320 px side bars) and a click maps
/// into the logical 640×480 frame.
#[test]
fn a_downscaled_hd_fullscreen_keeps_the_whole_logical_frame() {
    let geometry =
        ScreenGeometry::native_with_render_scale((2560, 1440), (2560, 1440), RenderScale::Hd4);

    assert!(geometry.downscales());
    assert_eq!(geometry.render_frame_size(), (2560, 1920));
    assert_eq!(geometry.content_rect(), PixelRect::new(320, 0, 1920, 1440));
    assert!(!geometry.fills_output(), "a 16:9 window keeps side bars");
    assert_eq!(geometry.window_to_frame(319, 0), None, "left bar");
    assert_eq!(geometry.window_to_frame(320, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(320 + 1919, 1439), Some((639, 479)));
    assert_eq!(geometry.window_to_frame(2240, 0), None, "right bar");
    assert_eq!(geometry.window_to_frame(0, 1440), None);
}

#[test]
fn zero_sized_window_is_handled_without_panicking() {
    let geometry = ScreenGeometry::native((0, 0), (0, 0));

    assert_eq!(geometry.pixel_ratio(), 0.0);
    assert_eq!(geometry.scale(), 1);
    assert_eq!(geometry.window_to_frame(0, 0), None);
}

// ---------------------------------------------------------------------------
// A3: the nine targets of `window-resolutions.md`
// ---------------------------------------------------------------------------

/// The design table: (target, content width, content height, side bars) at
/// 100% DPI. Transcribed independently of the geometry code.
const TARGET_TABLE: [(TargetResolution, i32, i32, i32); 9] = [
    (TargetResolution::R640x480, 640, 480, 0),
    (TargetResolution::R800x600, 800, 600, 0),
    (TargetResolution::R1024x768, 1024, 768, 0),
    (TargetResolution::R1280x960, 1280, 960, 0),
    (TargetResolution::R1280x720, 960, 720, 160),
    (TargetResolution::R1366x768, 1024, 768, 171),
    (TargetResolution::R1600x900, 1200, 900, 200),
    (TargetResolution::R1920x1080, 1440, 1080, 240),
    (TargetResolution::R1920x1440, 1920, 1440, 0),
];

/// Geometry of a target window with a 100% DPI drawable of its exact size.
fn target_geometry(target: TargetResolution) -> ScreenGeometry {
    let (width, height) = target.size();

    ScreenGeometry::fit_with_render_scale(
        (width, height),
        (width, height),
        FRAME_WIDTH,
        FRAME_HEIGHT,
        target.render_scale(),
    )
}

#[test]
fn the_nine_targets_have_the_designed_content_and_bars() {
    assert_eq!(TARGET_TABLE.len(), TargetResolution::COUNT);

    for (target, content_w, content_h, bars) in TARGET_TABLE {
        let (width, height) = target.size();
        let geometry = target_geometry(target);

        assert_eq!(geometry.render_scale(), target.render_scale(), "{target:?}");
        assert_eq!(
            geometry.render_frame_size(),
            target.render_size(),
            "{target:?}"
        );
        assert_eq!(
            geometry.content_rect(),
            PixelRect::new(bars, 0, content_w, content_h),
            "{target:?}: content rectangle"
        );
        assert_eq!(
            geometry.fractional_frame_scale().content_size(),
            (content_w as u32, content_h as u32),
            "{target:?}"
        );

        // The bars are exactly the mirror of the 16:9 targets: 4:3 fills.
        assert_eq!(bars > 0, target.is_wide(), "{target:?}");
        assert_eq!((bars + content_w) as u32, width - bars as u32, "{target:?}");
        assert_eq!(content_h as u32, height, "{target:?}");
    }
}

#[test]
fn every_target_maps_frame_corners_and_rejects_clicking_the_bars() {
    for (target, content_w, content_h, bars) in TARGET_TABLE {
        let geometry = target_geometry(target);

        // Frame (0,0) starts at the first content pixel.
        assert_eq!(
            geometry.window_to_frame(bars, 0),
            Some((0, 0)),
            "{target:?}"
        );
        // The bottom-right frame pixel is the bottom-right content pixel.
        assert_eq!(
            geometry.window_to_frame(bars + content_w - 1, content_h - 1),
            Some((FRAME_WIDTH as i32 - 1, FRAME_HEIGHT as i32 - 1)),
            "{target:?}"
        );

        if bars > 0 {
            assert_eq!(geometry.window_to_frame(0, 0), None, "{target:?}: left bar");
            assert_eq!(
                geometry.window_to_frame(bars - 1, content_h - 1),
                None,
                "{target:?}: left bar"
            );
            assert_eq!(
                geometry.window_to_frame(bars + content_w, 0),
                None,
                "{target:?}: right bar"
            );
            assert_eq!(
                geometry.window_to_frame(target.width() as i32 - 1, 0),
                None,
                "{target:?}: right bar"
            );
        }

        // Outside the window is never a frame point.
        assert_eq!(geometry.window_to_frame(-1, 0), None, "{target:?}");
        assert_eq!(
            geometry.window_to_frame(0, target.height() as i32),
            None,
            "{target:?}"
        );
    }
}

/// Round-trip of the nine targets: `frame_to_window` → `window_to_frame` returns
/// the same logical frame pixel at every `S` and every fractional `k`.
#[test]
fn every_target_round_trips_its_frame_points() {
    for target in TargetResolution::ALL {
        let geometry = target_geometry(target);
        let layout = geometry.fractional_frame_scale();
        let factor = target.render_scale().scale() as i32;
        let mut samples = 0u32;

        for logical_y in (0..FRAME_HEIGHT as i32)
            .step_by(23)
            .chain([FRAME_HEIGHT as i32 - 1])
        {
            for logical_x in (0..FRAME_WIDTH as i32)
                .step_by(23)
                .chain([FRAME_WIDTH as i32 - 1])
            {
                let (window_x, window_y) =
                    layout.frame_to_window(logical_x * factor, logical_y * factor);
                let (render_x, render_y) = layout
                    .window_to_frame(window_x, window_y)
                    .unwrap_or_else(|| panic!("{target:?}: frame ({logical_x},{logical_y})"));

                assert_eq!(
                    (render_x / factor, render_y / factor),
                    (logical_x, logical_y),
                    "{target:?}: round-trip of ({logical_x},{logical_y})"
                );
                samples += 1;
            }
        }

        assert!(samples >= 300, "{target:?}: too few samples");
    }
}

/// The legacy 2560×1920 alias opens the `×4` render frame at `k = 1` — the
/// historical `--hd-scale 4` window.
#[test]
fn the_legacy_target_is_the_x4_render_frame() {
    let target = TargetResolution::Legacy2560x1920;
    let geometry = target_geometry(target);

    assert_eq!(geometry.render_scale(), RenderScale::Hd4);
    assert_eq!(geometry.render_frame_size(), (2560, 1920));
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 2560, 1920));
    assert!(geometry.fills_output());
    assert_eq!(geometry.window_to_frame(2559, 1919), Some((639, 479)));
}

#[test]
fn hd2_renders_a_1280x960_frame_but_keeps_the_logical_frame() {
    // A 1280x960 point window with a 1280x960 drawable: the render frame is
    // exactly 1280x960, so the window-level integer scale is 1 and no letterbox
    // remains.
    let geometry =
        ScreenGeometry::native_with_render_scale((1280, 960), (1280, 960), RenderScale::Hd2);

    assert_eq!(geometry.render_scale(), RenderScale::Hd2);
    assert_eq!(geometry.frame_size(), (640, 480), "UI stays logical");
    assert_eq!(geometry.render_frame_size(), (1280, 960));
    assert_eq!(geometry.scale(), 1);
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 1280, 960));
    assert!(geometry.fills_output());

    // A point maps through the render frame and is divided by S.
    assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(1279, 959), Some((639, 479)));
    // Every 2x2 render block belongs to the same logical pixel.
    assert_eq!(geometry.window_to_frame(11, 11), Some((5, 5)));
    assert_eq!(geometry.window_to_frame(13, 13), Some((6, 6)));
}

#[test]
fn hd4_renders_a_2560x1920_frame() {
    let geometry =
        ScreenGeometry::native_with_render_scale((2560, 1920), (2560, 1920), RenderScale::Hd4);

    assert_eq!(geometry.render_frame_size(), (2560, 1920));
    assert_eq!(geometry.scale(), 1);
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 2560, 1920));
    assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(2559, 1919), Some((639, 479)));
    assert_eq!(
        geometry.window_to_frame(4095, 4095),
        None,
        "outside the frame"
    );
}

#[test]
fn hd_letterbox_still_rejects_clicks() {
    // A 1920x1080 drawable fits the 1280x960 render frame at 9/8: 1440x1080
    // content, 240 px bars left/right.
    let geometry =
        ScreenGeometry::native_with_render_scale((1920, 1080), (1920, 1080), RenderScale::Hd2);

    assert_eq!(geometry.content_rect(), PixelRect::new(240, 0, 1440, 1080));
    assert!(!geometry.fills_output());
    assert_eq!(geometry.window_to_frame(239, 0), None, "left bar");
    assert_eq!(geometry.window_to_frame(240, 0), Some((0, 0)));
    assert_eq!(geometry.window_to_frame(1679, 1079), Some((639, 479)));
    assert_eq!(geometry.window_to_frame(1680, 0), None, "right bar");
}

#[test]
fn pixel_perfect_geometry_is_the_same_through_either_constructor() {
    for (points, pixels) in [
        ((640, 480), (640, 480)),
        ((1920, 1080), (1920, 1080)),
        ((640, 480), (960, 720)),
        ((2560, 1440), (2560, 1440)),
    ] {
        let legacy = ScreenGeometry::native(points, pixels);
        let explicit =
            ScreenGeometry::native_with_render_scale(points, pixels, RenderScale::PixelPerfect);

        assert_eq!(legacy, explicit, "{points:?} / {pixels:?}");
        assert_eq!(explicit.render_frame_size(), (640, 480));
        assert_eq!(explicit.scale(), legacy.scale());
    }
}

#[test]
fn hd_window_opens_at_the_render_frame_so_the_interface_fits() {
    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let factor = scale.scale();
        let render = (FRAME_WIDTH * factor, FRAME_HEIGHT * factor);
        let points = window_points_for(FRAME_WIDTH, FRAME_HEIGHT, scale, 1);

        // The window is exactly the render frame (1280×960 at S = 2), never the
        // 640·S² frame that results from applying S twice.
        assert_eq!(points, render, "[{}]", scale.label());

        let geometry = ScreenGeometry::native_with_render_scale(points, points, scale);

        // The whole interface is in the window: the content rectangle is the
        // drawable itself, not a larger frame cropped to its centre.
        assert_eq!(geometry.render_frame_size(), render, "[{}]", scale.label());
        assert_eq!(
            geometry.content_rect(),
            PixelRect::new(0, 0, render.0 as i32, render.1 as i32),
            "[{}] the interface is cropped by the window",
            scale.label()
        );
        assert!(geometry.fills_output(), "[{}]", scale.label());

        // Hit test: the window point arrives at the UI as the logical 640×480
        // point (`/S` exactly once, no half-screen shift).
        assert_eq!(geometry.window_to_frame(0, 0), Some((0, 0)));
        assert_eq!(
            geometry.window_to_frame(render.0 as i32 - 1, render.1 as i32 - 1),
            Some((FRAME_WIDTH as i32 - 1, FRAME_HEIGHT as i32 - 1)),
            "[{}] the bottom-right window point",
            scale.label()
        );
        assert_eq!(
            geometry.window_to_frame((render.0 / 2) as i32, (render.1 / 2) as i32),
            Some(((FRAME_WIDTH / 2) as i32, (FRAME_HEIGHT / 2) as i32)),
            "[{}] the window centre",
            scale.label()
        );
    }
}

#[test]
fn hd_window_scale_multiplies_the_render_frame() {
    // `--scale 2` on the HD window: twice the render frame, every render pixel
    // an exact 2×2 output block — the logical frame is still 640×480.
    let points = window_points_for(FRAME_WIDTH, FRAME_HEIGHT, RenderScale::Hd2, 2);

    assert_eq!(points, (2560, 1920));

    let geometry = ScreenGeometry::native_with_render_scale(points, points, RenderScale::Hd2);

    assert_eq!(geometry.scale(), 2);
    assert_eq!(geometry.content_rect(), PixelRect::new(0, 0, 2560, 1920));
    assert_eq!(geometry.window_to_frame(2559, 1919), Some((639, 479)));
    assert_eq!(geometry.window_to_frame(1280, 960), Some((320, 240)));
}

#[test]
fn pixel_perfect_window_points_are_the_historical_sizes() {
    // `S = 1` keeps the historical `new_scaled` rule: the window is the logical
    // frame times the integer window scale.
    for (scale, expected) in [(1, (640, 480)), (2, (1280, 960)), (4, (2560, 1920))] {
        assert_eq!(
            window_points_for(FRAME_WIDTH, FRAME_HEIGHT, RenderScale::PixelPerfect, scale),
            expected
        );
    }

    // A zero window scale is the logical frame itself (defensive clamp).
    assert_eq!(
        window_points_for(FRAME_WIDTH, FRAME_HEIGHT, RenderScale::PixelPerfect, 0),
        (640, 480)
    );
    assert_eq!(
        window_points_for(FRAME_WIDTH, FRAME_HEIGHT, RenderScale::Hd2, 0),
        (1280, 960)
    );
}
