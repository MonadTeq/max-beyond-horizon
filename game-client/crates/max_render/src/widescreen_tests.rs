use super::*;
use crate::layout;
use crate::viewport::Viewport;

#[test]
fn the_native_layout_is_the_640x480_identity() {
    let layout = WideLayout::native();

    assert!(layout.is_native());
    assert_eq!(layout.frame_size(), (640, 480));
    assert_eq!(layout.map_rect(), layout::MAIN_MAP);
    assert_eq!(layout.map_rect(), PixelRect::new(180, 18, 448, 448));
    assert_eq!(layout.right_shift(), 0);
    assert_eq!(layout.bottom_shift(), 0);
    assert_eq!(layout.end_turn_button(), layout::END_TURN_BUTTON);
    assert_eq!(layout.turn_counter(), layout::TURN_COUNTER);
    assert_eq!(layout.turn_timer(), layout::TURN_TIMER);
    assert_eq!(layout.modal_turn_timer(), layout::MODAL_TURN_TIMER);
    assert_eq!(layout.coordinates(), layout::COORDINATES);
    assert_eq!(layout.unit_description(), layout::UNIT_DESCRIPTION);
    assert_eq!(layout.full_tiles(), (7, 7));
    assert_eq!(WideLayout::default(), layout);
    assert_eq!(NATIVE, layout);
}

#[test]
fn w1_aspect_fit_matches_the_design_table() {
    // §F1.2 of the design: W1 keeps H = 480 and widens only.
    for (window, expected_width, expected_tiles) in [
        ((640, 480), 640, (7, 7)),
        ((800, 600), 640, (7, 7)),
        ((1920, 1440), 640, (7, 7)),
        ((1280, 800), 768, (9, 7)),
        ((1280, 720), 854, (10, 7)),
        ((1366, 768), 854, (10, 7)),
        ((1600, 900), 854, (10, 7)),
        ((1920, 1080), 854, (10, 7)),
        ((2520, 1080), 1120, (14, 7)),
    ] {
        let layout = WideLayout::for_aspect(window.0, window.1);

        assert_eq!(
            layout.frame_size(),
            (expected_width, 480),
            "window {window:?}"
        );
        assert_eq!(layout.full_tiles(), expected_tiles, "window {window:?}");
    }
}

#[test]
fn the_map_window_is_the_klei_leftover() {
    for width in [640_u32, 768, 854, 1120, 1920] {
        let layout = WideLayout::for_frame(width, 480);
        let map = layout.map_rect();

        assert_eq!(map.ulx, 180);
        assert_eq!(map.uly, 18);
        assert_eq!(map.width, width as i32 - 192);
        assert_eq!(map.height, 448);
        // `lrx`/`lry` are exclusive: the inclusive Klei last pixel is
        // `(W − 13, 465)`.
        assert_eq!(map.lrx(), width as i32 - 12);
        assert_eq!(map.lry(), 466);
        assert_eq!(layout.frame_size(), (width, 480));
    }
}

#[test]
fn w2_frame_formula_is_available_but_not_wired() {
    // The map rect formula of model W2 (full-area): H grows with the window.
    let layout = WideLayout::for_frame(1280, 720);

    assert_eq!(layout.frame_size(), (1280, 720));
    assert_eq!(layout.map_rect(), PixelRect::new(180, 18, 1088, 688));
    assert_eq!(layout.full_tiles(), (17, 10));
    assert!(!layout.is_native());
}

#[test]
fn the_chrome_is_anchored_not_stretched() {
    let layout = WideLayout::for_aspect(1920, 1080);
    let shift = layout.right_shift();

    assert_eq!(shift, 854 - 640);
    // Right cluster: same size, x moved by the frame widening.
    assert_eq!(
        layout.end_turn_button(),
        PixelRect::new(layout::END_TURN_BUTTON.ulx + shift, 2, 72, 21)
    );
    assert_eq!(
        layout.turn_counter(),
        PixelRect::new(layout::TURN_COUNTER.ulx + shift, 2, 61, 21)
    );
    assert_eq!(
        layout.turn_timer(),
        PixelRect::new(layout::TURN_TIMER.ulx + shift, 2, 61, 21)
    );
    assert_eq!(
        layout.modal_turn_timer(),
        PixelRect::new(layout::MODAL_TURN_TIMER.ulx + shift, 10, 62, 24)
    );
    assert_eq!(
        layout.top_strip_dest(),
        PixelRect::new(854 - 256, 0, 256, 24)
    );
    assert_eq!(
        layout.right_strip_dest(),
        PixelRect::new(854 - 12, 0, 12, 480)
    );
    // Left panel, minimap and the panel controls stay at the top-left.
    assert_eq!(layout.left_panel(), PixelRect::new(0, 0, 178, 480));
    assert_eq!(layout.map_rect().ulx, layout::MAIN_MAP.ulx);
    // Bottom strip: same size, centered under the wide map.
    let bottom = layout.bottom_shift();
    assert_eq!(bottom, (layout.map_rect().width - 448) / 2);
    assert_eq!(
        layout.coordinates(),
        PixelRect::new(layout::COORDINATES.ulx + bottom, 456, 90, 21)
    );
    assert_eq!(
        layout.unit_description(),
        PixelRect::new(layout::UNIT_DESCRIPTION.ulx + bottom, 456, 222, 21)
    );
    // Nothing overlaps the map: the bottom strip stays inside the frame and the
    // map stays inside the frame.
    assert!(layout.coordinates().lrx() <= layout.frame_size().0 as i32);
    assert!(layout.unit_description().lrx() <= layout.frame_size().0 as i32);
    assert!(layout.map_rect().lry() < layout.frame_size().1 as i32);
}

#[test]
fn the_wide_viewport_shows_more_tiles() {
    // `Viewport::set_view_size` is the only camera change: the wide map window
    // shows more cells at the same 64 px/cell zoom.
    let native = WideLayout::native();
    let wide = WideLayout::for_aspect(1920, 1080);

    let mut viewport = Viewport::with_center(448, 448, (1024, 1024), 64);
    let native_range = viewport.visible_tiles().expect("native tiles");
    let native_count = native_range.count();

    assert!(native_range.width() >= native.full_tiles().0 as i16);
    viewport.set_view_size(wide.map_rect().width as u32, wide.map_rect().height as u32);
    let wide_range = viewport.visible_tiles().expect("wide tiles");

    assert!(
        wide_range.width() >= wide.full_tiles().0 as i16,
        "wide viewport shows at least the full-tile table count"
    );
    assert!(wide_range.count() > native_count);
    assert_eq!(viewport.view_size(), (662, 448));
}

#[test]
fn a_degenerate_aspect_falls_back_to_native() {
    assert_eq!(WideLayout::for_aspect(0, 0), WideLayout::native());
    assert_eq!(WideLayout::for_aspect(16, 0), WideLayout::native());
    // A portrait target is clamped to the original 4:3 width.
    assert_eq!(WideLayout::for_aspect(480, 640), WideLayout::native());
}
