use super::*;
use crate::layout::MAIN_MAP;
use crate::viewport::Viewport;

/// 640×480 frame with a unique color per pixel: `r`/`g` encode
/// the coordinates, so any shift/interpolation is visible.
fn coded_frame() -> RgbaBuffer {
    let mut frame = RgbaBuffer::new(FRAME_WIDTH, FRAME_HEIGHT);

    for y in 0..FRAME_HEIGHT {
        for x in 0..FRAME_WIDTH {
            frame.set(
                x as i32,
                y as i32,
                Rgba::rgb((x % 256) as u8, (y % 256) as u8, 7),
            );
        }
    }

    frame
}

#[test]
fn double_upscale_replicates_every_pixel_as_a_two_by_two_block() {
    let frame = coded_frame();
    let scale = FrameScale::native(1280, 960);

    assert_eq!(scale.scale(), 2);
    assert_eq!(scale.offset(), (0, 0));

    let window = scale.upscale(&frame);

    assert_eq!((window.width(), window.height()), (1280, 960));

    // Every source pixel is exactly a 2×2 block, without blending.
    for (x, y) in [(0, 0), (1, 0), (255, 127), (639, 479), (320, 240)] {
        let expected = frame.get(x, y).expect("пиксель кадра");
        let block = scale.frame_to_window(x, y);

        for dy in 0..2 {
            for dx in 0..2 {
                assert_eq!(
                    window.get(block.0 + dx, block.1 + dy),
                    Some(expected),
                    "пиксель ({x},{y}) должен быть блоком 2×2 в {block:?}"
                );
            }
        }
    }

    // Neighboring blocks differ — so this is not a fill with one color.
    assert_ne!(window.get(0, 0), window.get(2, 0));
    assert_ne!(window.get(0, 0), window.get(0, 2));
}

#[test]
fn generic_upscale_is_pure_nearest_neighbour() {
    let mut frame = RgbaBuffer::new(2, 2);
    let red = Rgba::rgb(255, 0, 0);
    let green = Rgba::rgb(0, 255, 0);
    let blue = Rgba::rgb(0, 0, 255);
    let white = Rgba::rgb(255, 255, 255);

    frame.set(0, 0, red);
    frame.set(1, 0, green);
    frame.set(0, 1, blue);
    frame.set(1, 1, white);

    let doubled = upscale_nearest(&frame, 4, 4);

    assert_eq!(doubled.get(0, 0), Some(red));
    assert_eq!(doubled.get(1, 1), Some(red));
    assert_eq!(doubled.get(2, 0), Some(green));
    assert_eq!(doubled.get(3, 1), Some(green));
    assert_eq!(doubled.get(0, 2), Some(blue));
    assert_eq!(doubled.get(1, 3), Some(blue));
    assert_eq!(doubled.get(2, 2), Some(white));
    assert_eq!(doubled.get(3, 3), Some(white));
    // No intermediate colors.
    for pixel in doubled.pixels().chunks_exact(4) {
        assert!(
            [red, green, blue, white]
                .iter()
                .any(|color| pixel == color.to_rgba()),
            "появился интерполированный цвет {pixel:?}"
        );
    }
}

#[test]
fn odd_window_letterboxes_and_centres_the_frame() {
    // 1000×700: integer scale 1, bars at (180,110).
    let scale = FrameScale::native(1000, 700);

    assert_eq!(scale.scale(), 1);
    assert_eq!(scale.offset(), (180, 110));
    assert_eq!(scale.content_rect(), PixelRect::new(180, 110, 640, 480));

    // A frame point is translated to the window and back.
    for (x, y) in [(0, 0), (639, 479), (320, 240)] {
        let window = scale.frame_to_window(x, y);
        assert_eq!(scale.window_to_frame(window.0, window.1), Some((x, y)));
    }

    // Bars do not accept clicks: (10, 10) is outside the frame.
    assert_eq!(scale.window_to_frame(10, 10), None);
    assert_eq!(scale.window_to_frame(999, 699), None);
    assert_eq!(scale.window_to_frame(180, 110), Some((0, 0)));
}

#[test]
fn window_smaller_than_frame_crops_instead_of_shrinking() {
    let scale = FrameScale::native(320, 240);

    assert_eq!(scale.scale(), 1);
    assert_eq!(scale.offset(), (-160, -120));
    // The center of the frame is visible, the edges are cropped.
    assert_eq!(scale.window_to_frame(0, 0), Some((160, 120)));
    assert_eq!(scale.window_to_frame(-1, 0), None);
    assert_eq!(scale.window_to_frame(320, 240), None);
    assert_eq!(scale.window_to_frame(159, 119), Some((319, 239)));
    assert_eq!(scale.window_to_frame(639, 479), None);
}

#[test]
fn clicks_in_a_1280x960_window_map_to_the_same_map_cell() {
    // The 448×448 map in a 640×480 window starts at (180,18).
    let viewport = Viewport::with_center(
        MAIN_MAP.width as u32,
        MAIN_MAP.height as u32,
        (32 * 64 + 32, 32 * 64 + 32),
        64,
    );
    let scale = FrameScale::native(1280, 960);

    assert_eq!(scale.scale(), 2);

    // Local map point (224,160) is cell (32,31).
    let frame_click = (MAIN_MAP.ulx + 224, MAIN_MAP.uly + 160);
    let expected_grid = viewport.screen_to_grid(224, 160);

    assert_eq!(expected_grid, (32, 31));

    // A click in a 1280×960 window inside the corresponding 2×2 block.
    let window_click = scale.frame_to_window(frame_click.0, frame_click.1);
    let frame_point = scale
        .window_to_frame(window_click.0 + 1, window_click.1 + 1)
        .expect("клик внутри кадра");

    assert_eq!(frame_point, frame_click);

    let map_point = (frame_point.0 - MAIN_MAP.ulx, frame_point.1 - MAIN_MAP.uly);

    assert_eq!(
        viewport.screen_to_grid(map_point.0, map_point.1),
        expected_grid
    );

    // A corner click of the same block gives the same cell — the scale does not "eat"
    // a pixel at the boundary.
    let corner = scale
        .window_to_frame(window_click.0, window_click.1)
        .expect("левый верхний пиксель блока");
    assert_eq!(corner, frame_click);
}

#[test]
fn scale_is_clamped_and_never_zero() {
    assert_eq!(FrameScale::native(0, 0).scale(), 1);
    assert_eq!(FrameScale::native(639, 479).scale(), 1);
    assert_eq!(FrameScale::native(100_000, 100_000).scale(), MAX_SCALE);
}

// ---------------------------------------------------------------------------
// FractionalFrameScale (`window-resolutions.md`, unit tests A2/A4)
// ---------------------------------------------------------------------------

/// A2: on an integer window (`window = 640·N × 480·N`) the fractional layout is
/// **identical** to [`FrameScale`] — the invariant that keeps the golden 1:1 and
/// the `--scale`/`--hd-scale` window path byte-for-byte unchanged.
#[test]
fn the_fractional_fit_equals_the_integer_scale_on_exact_multiples() {
    for integer in 1..=MAX_SCALE {
        let window = (FRAME_WIDTH * integer, FRAME_HEIGHT * integer);
        let fractional = FractionalFrameScale::native(window.0, window.1);
        let legacy = FrameScale::native(window.0, window.1);

        assert_eq!(fractional.integer_scale(), Some(integer), "{window:?}");
        assert_eq!(fractional.content_size(), window, "{window:?}");
        assert_eq!(
            fractional.content_rect(),
            legacy.content_rect(),
            "{window:?}"
        );
        assert_eq!(fractional.offset(), legacy.offset(), "{window:?}");
        assert_eq!(legacy.scale(), integer, "{window:?}");

        for (x, y) in [(0, 0), (1, 0), (0, 1), (255, 127), (639, 479), (320, 240)] {
            assert_eq!(
                fractional.frame_to_window(x, y),
                legacy.frame_to_window(x, y),
                "{window:?}: frame ({x},{y})"
            );
        }

        for (x, y) in [
            (0i32, 0i32),
            (1, 1),
            (integer as i32 - 1, integer as i32 - 1),
            (320 * integer as i32, 240 * integer as i32),
            (window.0 as i32 - 1, window.1 as i32 - 1),
        ] {
            assert_eq!(
                fractional.window_to_frame(x, y),
                legacy.window_to_frame(x, y),
                "{window:?}: window ({x},{y})"
            );
        }
    }
}

/// A4: 640×480 is the identity — the historical window, the golden 1:1 frame.
#[test]
fn the_fractional_fit_of_640x480_is_the_identity() {
    let layout = FractionalFrameScale::native(640, 480);

    assert_eq!(layout.content_rect(), PixelRect::new(0, 0, 640, 480));
    assert_eq!(layout.integer_scale(), Some(1));

    for y in 0..FRAME_HEIGHT as i32 {
        for x in 0..FRAME_WIDTH as i32 {
            assert_eq!(layout.frame_to_window(x, y), (x, y), "frame ({x},{y})");
            assert_eq!(
                layout.window_to_frame(x, y),
                Some((x, y)),
                "window ({x},{y})"
            );
        }
    }
}

/// The fractional fit of the 16:9 targets letterboxes the centred frame and
/// rejects clicks in the side bars (the `1260×720` example of the design).
#[test]
fn the_fractional_fit_letterboxes_and_rejects_bar_clicks() {
    // 1280×720: the 4:3 frame at k = 1.5 -> 960×720 content, 160 px sides.
    let layout = FractionalFrameScale::native(1280, 720);

    assert_eq!(layout.content_size(), (960, 720));
    assert_eq!(layout.content_rect(), PixelRect::new(160, 0, 960, 720));
    assert_eq!(layout.integer_scale(), None);

    assert_eq!(layout.window_to_frame(0, 0), None, "left bar");
    assert_eq!(layout.window_to_frame(159, 719), None, "left bar edge");
    assert_eq!(layout.window_to_frame(160, 0), Some((0, 0)));
    assert_eq!(layout.window_to_frame(1119, 719), Some((639, 479)));
    assert_eq!(layout.window_to_frame(1120, 0), None, "right bar");

    // Every frame pixel round-trips exactly at a fractional factor.
    for y in 0..FRAME_HEIGHT as i32 {
        for x in 0..FRAME_WIDTH as i32 {
            let (window_x, window_y) = layout.frame_to_window(x, y);

            assert_eq!(
                layout.window_to_frame(window_x, window_y),
                Some((x, y)),
                "frame ({x},{y}) at {window_x},{window_y}"
            );

            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if let Some(back) = layout.window_to_frame(window_x + dx, window_y + dy) {
                    assert!(
                        (back.0 == x || back.0 == x + 1) && (back.1 == y || back.1 == y + 1),
                        "a neighbour of frame ({x},{y}) maps to {back:?}"
                    );
                }
            }
        }
    }
}

/// A window smaller than the frame is **reduced** to fit, not cropped (owner
/// decision of 2026-11-30, `adaptive-scale.md`): the whole picture stays
/// visible, centred, and the hit test keeps returning valid frame pixels.
#[test]
fn the_fractional_fit_downscales_a_small_window_without_cropping() {
    // 320×240 window: the 640×480 frame at k = 0.5, no bars, no crop.
    let layout = FractionalFrameScale::native(320, 240);

    assert_eq!(layout.content_size(), (320, 240));
    assert_eq!(layout.content_rect(), PixelRect::new(0, 0, 320, 240));
    assert_eq!(layout.offset(), (0, 0));
    assert_eq!(
        layout.integer_scale(),
        None,
        "a downscale is not an integer upscale"
    );

    // The first window pixel presents the first frame pixel; the last one
    // presents the nearest sampled frame pixel (the final frame pixel is not
    // reachable at a non-injective downscale — that is the granularity).
    assert_eq!(layout.window_to_frame(0, 0), Some((0, 0)));
    assert_eq!(layout.window_to_frame(319, 239), Some((638, 478)));
    assert_eq!(layout.window_to_frame(320, 240), None);
    assert_eq!(layout.frame_to_window(0, 0), (0, 0));
    assert_eq!(layout.frame_to_window(639, 479), (319, 239));

    // Every output pixel maps to a frame pixel, and every frame pixel maps
    // back into the content rectangle at or before its own presentation pixel.
    for y in 0..240 {
        for x in 0..320 {
            let frame = layout
                .window_to_frame(x, y)
                .unwrap_or_else(|| panic!("window ({x},{y})"));

            assert!((0..640).contains(&frame.0) && (0..480).contains(&frame.1));
            let back = layout.frame_to_window(frame.0, frame.1);

            assert!(
                back.0 <= x && back.1 <= y,
                "({x},{y}) -> {frame:?} -> {back:?}"
            );
            assert_eq!(
                layout.window_to_frame(back.0, back.1),
                Some(frame),
                "the first presentation pixel of {frame:?}"
            );
        }
    }

    for y in (0..480).step_by(37).chain([479]) {
        for x in (0..640).step_by(53).chain([639]) {
            let window = layout.frame_to_window(x, y);
            let back = layout
                .window_to_frame(window.0, window.1)
                .unwrap_or_else(|| panic!("frame ({x},{y})"));

            // The first presentation pixel is at or after the frame pixel; the
            // last frame pixels may be dropped by the reduction, in which case
            // the clamped end of the content stands for them.
            if window.0 < 319 {
                assert!(back.0 >= x, "frame ({x},{y}) -> {window:?} -> {back:?}");
            }
            if window.1 < 239 {
                assert!(back.1 >= y, "frame ({x},{y}) -> {window:?} -> {back:?}");
            }
        }
    }
}

/// A non-4:3 window smaller than the frame keeps the aspect: the reduced
/// content is centred with bars, and the bars reject clicks (no crop).
#[test]
fn a_small_wide_window_still_letterboxes_the_reduced_frame() {
    // 300×100: the 640×480 frame is reduced to 133×100 (height-limited), 83 px
    // left and 84 px right bars.
    let layout = FractionalFrameScale::native(300, 100);

    assert_eq!(layout.content_size(), (133, 100));
    assert_eq!(layout.content_rect(), PixelRect::new(83, 0, 133, 100));
    assert_eq!(layout.window_to_frame(82, 0), None, "left bar");
    assert_eq!(layout.window_to_frame(83, 0), Some((0, 0)));
    assert_eq!(layout.window_to_frame(83 + 132, 99), Some((635, 475)));
    assert_eq!(layout.window_to_frame(83 + 133, 0), None, "right bar");
    assert_eq!(layout.frame_to_window(639, 479), (83 + 132, 99));
}

/// `1920×1080` at `S = 2` (render frame 1280×960) is the design's 9/8 case:
/// 1440×1080 content, 240 px sides.
#[test]
fn the_fractional_fit_handles_a_render_frame_that_is_not_the_logical_one() {
    let layout = FractionalFrameScale::fit(1920, 1080, 1280, 960);

    assert_eq!(layout.content_size(), (1440, 1080));
    assert_eq!(layout.content_rect(), PixelRect::new(240, 0, 1440, 1080));
    assert_eq!(layout.integer_scale(), None);
    assert_eq!(layout.window_to_frame(239, 0), None);
    assert_eq!(layout.window_to_frame(240, 0), Some((0, 0)));
    assert_eq!(layout.window_to_frame(1679, 1079), Some((1279, 959)));
    assert_eq!(layout.window_to_frame(1680, 0), None);
}

/// Task 1.4.2 / golden gate: upscaling is a pure presentation transform.
///
/// The 640×480 frame stays the reference (the golden is rendered into it,
/// never into a scaled buffer), and every window/DPI profile produces a
/// derived image without touching a single source byte.
#[test]
fn upscale_does_not_touch_the_source_frame() {
    let frame = coded_frame();
    let before = frame.pixels().to_vec();
    let native = FrameScale::native(FRAME_WIDTH, FRAME_HEIGHT);

    assert_eq!(native.scale(), 1);
    assert_eq!(native.upscale(&frame).pixels(), before.as_slice());

    for (width, height) in [(1280, 960), (1920, 1080), (2560, 1440), (3840, 2160)] {
        let scale = FrameScale::native(width, height);
        let window = scale.upscale(&frame);

        assert_eq!((window.width(), window.height()), (width, height));
        assert_eq!(
            frame.pixels(),
            before.as_slice(),
            "the source frame changed at {width}x{height}"
        );
    }
}
