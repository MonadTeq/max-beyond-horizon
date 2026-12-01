use super::*;

/// Screen 512×384 at scale 64: half the screen is (256, 192) world
/// pixels, so the center of the map (3584, 3584) gives an exact cell corner
/// (3328, 3392) = (52, 53).
fn test_viewport() -> Viewport {
    Viewport::new(512, 384)
}

#[test]
fn default_viewport_shows_the_map_centre_at_native_zoom() {
    let viewport = test_viewport();

    assert_eq!(viewport.screen(), (512, 384));
    assert_eq!(viewport.zoom(), DEFAULT_ZOOM);
    assert!(viewport.is_native_zoom());
    assert_eq!(viewport.tile_pixels(), 64);
    // Center of the map 112*64/2 = 3584.
    assert_eq!(viewport.center(), (3584, 3584));
    assert_eq!(viewport.origin(), (3328, 3392));
    assert_eq!(viewport.grid_to_screen(52, 53), (0, 0));
    assert_eq!(viewport.grid_to_screen(53, 53), (64, 0));

    // Cells 52..=59 in x and 53..=58 in y are visible (8 × 6 = 48 cells).
    let range = viewport.visible_tiles().unwrap();

    assert_eq!((range.x0, range.y0, range.x1, range.y1), (52, 53, 59, 58));
    assert_eq!(range.count(), 48);
    assert!(viewport.is_tile_visible(52, 53));
    assert!(!viewport.is_tile_visible(51, 53));
    assert!(!viewport.is_tile_visible(52, 59));
}

#[test]
fn zoom_scales_tiles_and_changes_the_visible_range() {
    let mut viewport = test_viewport();

    assert_eq!(viewport.zoom_out(), 32);
    assert_eq!(viewport.tile_pixels(), 32);
    // At zoom 32 the frame fits 512/32 = 16 cells in x and 384/32 = 12 in y.
    let range = viewport.visible_tiles().unwrap();

    assert_eq!(range.width(), 16);
    assert_eq!(range.height(), 12);
    assert_eq!((range.x0, range.y0), (48, 50));

    assert_eq!(viewport.zoom_in(), 64);
    assert_eq!(viewport.zoom_in(), 128);
    assert_eq!(viewport.zoom_in(), MAX_ZOOM, "масштаб клампится сверху");
    assert_eq!(viewport.zoom_out(), 64);
    assert_eq!(viewport.set_zoom(1), MIN_ZOOM, "масштаб клампится снизу");
    assert_eq!(viewport.set_zoom(1000), MAX_ZOOM);
}

#[test]
fn tile_rects_and_screen_to_grid_roundtrip() {
    let viewport = test_viewport();

    let rect = viewport.tile_rect(52, 53);

    assert_eq!(rect, PixelRect::new(0, 0, 64, 64));
    assert_eq!(viewport.screen_to_grid(0, 0), (52, 53));
    assert_eq!(viewport.screen_to_grid(63, 63), (52, 53));
    assert_eq!(viewport.screen_to_grid(64, 64), (53, 54));
    assert!(viewport.is_rect_visible(rect));

    // A cell beyond the right edge of the screen is not visible.
    assert_eq!(viewport.tile_rect(60, 53), PixelRect::new(512, 0, 64, 64));
    assert!(!viewport.is_rect_visible(viewport.tile_rect(60, 53)));
    assert!(!viewport.is_rect_visible(PixelRect::new(1000, 1000, 64, 64)));
    assert!(!viewport.is_tile_visible(10, 10));
}

#[test]
fn camera_clamps_to_the_map() {
    let mut viewport = test_viewport();

    viewport.center_on_grid(0, 0);
    // Half the screen is (256, 192) world pixels, no closer to the edge allowed.
    assert_eq!(viewport.origin(), (0, 0));
    assert_eq!(viewport.center(), (256, 192));

    viewport.center_on_grid(MAP_WIDTH - 1, MAP_HEIGHT - 1);
    let range = viewport.visible_tiles().unwrap();

    assert_eq!(range.x1, MAP_WIDTH - 1);
    assert_eq!(range.y1, MAP_HEIGHT - 1);

    // A shift beyond the map is clamped too.
    viewport.scroll_by_screen(-100_000, -100_000);
    assert_eq!(viewport.origin(), (0, 0));
}

#[test]
fn scroll_by_screen_moves_the_origin_by_the_delta() {
    let mut viewport = test_viewport();
    let before = viewport.origin();

    viewport.scroll_by_screen(64, 32);

    assert_eq!(viewport.origin(), (before.0 + 64, before.1 + 32));
    assert_eq!(viewport.center(), (3584 + 64, 3584 + 32));

    // At zoom 32 one screen pixel is two world pixels.
    viewport.set_zoom(32);
    let before = viewport.origin();

    viewport.scroll_by_screen(32, 0);

    assert_eq!(viewport.origin(), (before.0 + 64, before.1));
}

#[test]
fn draw_order_is_by_ground_then_x() {
    let units = [(10, 5), (3, 9), (7, 5), (1, 9), (0, 1)];

    // y = 1: (0,1); y = 5: (7,5) and (10,5); y = 9: (1,9) and (3,9).
    assert_eq!(draw_order(&units), vec![4, 2, 0, 3, 1]);
}

#[test]
fn layered_draw_order_puts_air_over_every_ground_unit() {
    // `UnitInfoGroup::RenderGroups` (`unitinfogroup.cpp:181-237`): aircraft are
    // drawn after the ground/sea/stationary groups, whatever cell they stand in.
    // The air unit here is in the row **above** the ground unit, so a plain
    // `draw_order` would draw it first.
    let units = [(10, 5), (10, 6)];
    let layers = [1, 0];

    assert_eq!(draw_order(&units), vec![0, 1]);
    assert_eq!(draw_order_layered(&units, &layers), vec![1, 0]);

    // Inside one layer the ground/x order and the stable source order apply.
    let units = [(10, 5), (3, 9), (7, 5), (10, 5)];
    let layers = [1, 0, 1, 0];
    assert_eq!(
        draw_order_layered(&units, &layers),
        vec![3, 1, 2, 0],
        "layer 0 first (y, x, original order), then layer 1"
    );

    // A missing layer entry is layer 0.
    assert_eq!(draw_order_layered(&units, &[2]), vec![2, 3, 1, 0]);
}

#[test]
fn visible_units_filters_and_orders() {
    let viewport = test_viewport();

    // Cells 52..=59 x 53..=58 are visible.
    let units = [
        (55, 55), // visible
        (10, 10), // not visible
        (52, 57), // visible, below
        (56, 54), // visible, above
        (52, 53), // visible (corner)
        (60, 55), // beyond the right edge
    ];

    let visible = viewport.visible_units(&units, 0);

    assert_eq!(visible, vec![4, 3, 0, 2]);
    // With a one-cell margin the unit at x = 60 appears (same y, further along x).
    assert_eq!(viewport.visible_units(&units, 1), vec![4, 3, 0, 5, 2]);
}

#[test]
fn tile_range_iterates_row_major() {
    let range = TileRange::new(2, 3, 3, 4).unwrap();
    let cells: Vec<(i16, i16)> = range.cells().collect();

    assert_eq!(cells, vec![(2, 3), (3, 3), (2, 4), (3, 4)]);
    assert_eq!(range.width(), 2);
    assert_eq!(range.height(), 2);
    assert!(TileRange::new(3, 3, 2, 4).is_none());
}

#[test]
fn grid_lines_close_the_playable_area() {
    // `WINDOW_MAIN_MAP` is 448×448 — exactly 7×7 cells; the next cell boundary
    // (448) is one pixel past the buffer. The camera is cell-aligned here.
    let viewport = Viewport::with_center(448, 448, (3616, 3616), 64);
    let lines = viewport.grid_lines(448, 448);

    assert!(!lines.is_empty());
    assert_eq!(lines.xs.first(), Some(&0), "left edge of the map window");
    assert_eq!(lines.xs.last(), Some(&447), "the last column is closed");
    assert_eq!(lines.ys.last(), Some(&447), "the last row is closed");
    assert_eq!(
        &lines.xs[..lines.xs.len() - 1],
        &[0, 64, 128, 192, 256, 320, 384],
            "7 cell boundaries of the 7×7 map window"
    );
    assert_eq!(
        &lines.ys[..lines.ys.len() - 1],
        &[0, 64, 128, 192, 256, 320, 384]
    );
    assert_eq!(lines.xs.len(), 8, "7 cell boundaries + the closing edge");
    assert_eq!(lines.ys.len(), 8);
    assert!(
        (447 - lines.xs[lines.xs.len() - 2]).abs() < 64,
            "the closing edge belongs to the last cell"
    );
}

#[test]
fn grid_lines_follow_the_viewport_edges_at_every_zoom() {
    for (width, height, zoom) in [
        (448i32, 448i32, 64u32),
        (448, 448, 128),
        (448, 448, 32),
        (512, 384, 48),
    ] {
        let viewport =
            Viewport::with_center(width as u32, height as u32, (3584, 3584), zoom);
        let lines = viewport.grid_lines(width, height);

        assert_eq!(
            lines.xs.first(),
            Some(&0),
                "zoom {zoom}: left edge is closed"
        );
        assert_eq!(
            lines.ys.first(),
            Some(&0),
                "zoom {zoom}: top edge is closed"
        );
        assert!(
            lines.xs.last() == Some(&(width - 1)),
                "zoom {zoom}: right edge is closed"
        );
        assert!(
            lines.ys.last() == Some(&(height - 1)),
                "zoom {zoom}: bottom edge is closed"
        );
        assert!(
            lines.xs.iter().all(|x| (0..width).contains(x)),
                "zoom {zoom}: columns stay inside the buffer: {:?}",
            lines.xs
        );
        assert!(
            lines.ys.iter().all(|y| (0..height).contains(y)),
                "zoom {zoom}: rows stay inside the buffer: {:?}",
            lines.ys
        );
        assert!(lines.xs.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(lines.ys.windows(2).all(|pair| pair[0] < pair[1]));
    }
}

/// Defect 7, second pass: when the camera is **not** cell-aligned, the first
/// cell boundary lies inside the map window. The previous fix closed only the
/// right/bottom edges, so the outer strip of the left/top border cells had no
/// line against the abutting UI panel and looked cut off. All four window
/// edges must be closed (`grid_lines`), with the interior boundaries kept.
#[test]
fn grid_lines_close_all_four_edges_for_a_non_aligned_camera() {
    // Map pixel 3520 is the first cell boundary at screen x = 12:
    // origin = 3732 - 224 = 3508, 3508 / 64 = 54.8125.
    let viewport = Viewport::with_center(448, 448, (3732, 3732), 64);
    let lines = viewport.grid_lines(448, 448);

    assert_eq!(lines.xs.first(), Some(&0), "left window edge is closed");
    assert_eq!(lines.ys.first(), Some(&0), "top window edge is closed");
    assert_eq!(lines.xs.last(), Some(&447), "right window edge is closed");
    assert_eq!(lines.ys.last(), Some(&447), "bottom window edge is closed");
    assert_eq!(
        &lines.xs[1..4],
        &[12, 76, 140],
            "interior cell boundaries are preserved after the closing edge"
    );
    assert_eq!(&lines.ys[1..4], &[12, 76, 140]);
    assert_eq!(
        lines.xs.len(),
        9,
            "closing edge + 7 boundaries + closing edge"
    );
}

#[test]
fn grid_lines_of_an_empty_viewport_are_empty() {
    let viewport = test_viewport();

    assert!(viewport.grid_lines(0, 480).is_empty());
    assert!(viewport.grid_lines(640, 0).is_empty());
    assert!(viewport.grid_lines(-1, -1).is_empty());
}

#[test]
fn scaled_viewport_keeps_the_world_view_at_s_times_the_pixels() {
    let viewport = Viewport::with_center(448, 448, (3584, 3584), 64);

    for factor in [2u32, 4] {
        let hd = viewport.scaled(factor);

        assert_eq!(hd.screen(), (448 * factor, 448 * factor));
        assert_eq!(hd.zoom(), 64 * factor);
        assert_eq!(hd.center(), viewport.center(), "the camera center is unchanged");

        // A cell corner maps to exactly `factor` times the logical pixel.
        let logical = viewport.grid_to_screen(52, 53);
        let scaled = hd.grid_to_screen(52, 53);

        assert_eq!(
            scaled,
            (logical.0 * factor as i32, logical.1 * factor as i32)
        );
        // The view shows the same cells: only the resolution changed.
        assert_eq!(hd.visible_tiles(), viewport.visible_tiles());
        // A cell is `64 * factor` render pixels wide.
        assert_eq!(hd.tile_rect(52, 53).width, 64 * factor as i32);
    }
}

#[test]
fn scaled_by_one_is_the_identity_and_zero_is_ignored() {
    let viewport = test_viewport();

    assert_eq!(viewport.scaled(1), viewport);
    assert_eq!(viewport.scaled(0), viewport);
}

#[test]
fn scaled_zoom_is_not_clamped_by_max_zoom() {
    let viewport = Viewport::with_center(448, 448, (3584, 3584), MAX_ZOOM);
    let hd = viewport.scaled(4);

    // The HD multiplier is a presentation scale, not a zoom level the player
    // reaches: `S = 4` at the maximum 1:1 zoom needs 512.
    assert_eq!(hd.zoom(), MAX_ZOOM * 4);
}

/// The 1:1 window chrome draws the map into a 448×448 window of the 640×480 frame
/// (`WINDOW_MAIN_MAP`). The camera must clamp against that window, otherwise it
/// stops 96 px short of the map's left/top edge and the first cell (`001-001`) is
/// never inside the map window.
#[test]
fn a_smaller_map_view_lets_the_camera_reach_the_map_edge() {
    // Full-frame camera: the leftmost/topmost center is half of the 640×480 frame.
    let mut full = Viewport::with_center(640, 480, (0, 0), 64);
    full.center_on_world(0, 0);
    assert_eq!(
        full.origin(),
        (320 - 320, 240 - 240),
        "full-frame clamp: the origin can reach 0"
    );

    // The same frame with the 448×448 map window: the center may go down to 224
    // (448 / 2), i.e. the world origin is reachable as well.
    let mut window = Viewport::with_center(640, 480, (0, 0), 64);
    window.set_view_size(448, 448);
    window.center_on_world(0, 0);

    assert_eq!(window.view_size(), (448, 448));
    assert_eq!(window.screen(), (640, 480), "the frame stays 640×480");
    assert_eq!(window.center(), (224, 224));
    assert_eq!(window.origin(), (0, 0));

    // Scrolling cannot go further: the origin stays at the map edge.
    window.scroll_by_screen(-100_000, -100_000);
    assert_eq!(window.origin(), (0, 0));

    // ... and the first cell fills the top-left corner of the map window.
    let cell = window.tile_rect(0, 0);
    assert_eq!((cell.ulx, cell.uly), (0, 0));
    assert_eq!(window.tile_rect(0, 0).width, 64);

    // The bottom-right end: the last cell ends exactly at the window edge.
    window.center_on_world(i32::from(MAP_WIDTH) * 64, i32::from(MAP_HEIGHT) * 64);
    let last = window.tile_rect(MAP_WIDTH - 1, MAP_HEIGHT - 1);
    assert_eq!((last.lrx(), last.lry()), (448, 448));
}

// ---------------------------------------------------------------------------
// Cursor-anchored zoom-in (owner decision 2026-12-01)
// ---------------------------------------------------------------------------

/// Pointer 100 px right of and 40 px below the centre of a 448×448 map window.
const ANCHOR_SCREEN: (i32, i32) = (324, 264);

/// One step applies exactly [`ZOOM_ANCHOR_PERCENT`] of the correction that pins
/// the world point under the pointer to its screen pixel: the step is smooth,
/// and the whole correction is never applied at once.
#[test]
fn zoom_in_anchored_applies_the_documented_share_of_the_pin_correction() {
    let mut viewport = Viewport::with_center(448, 448, (3584, 3584), 32);
    // Before: origin = 3584 - 448 = 3136, so the pointer is at world (3784, 3664).
    assert_eq!(viewport.origin(), (3136, 3136));
    assert_eq!(
        viewport.screen_to_world(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1),
        (3784, 3664)
    );

    assert_eq!(
        viewport.zoom_in_anchored(DEFAULT_ZOOM, ANCHOR_SCREEN),
        DEFAULT_ZOOM
    );

    // Exact pin at 1:1: (3784 - 324 + 224, 3664 - 264 + 224) = (3684, 3624).
    // 75 % of (3684 - 3584, 3624 - 3584) = (75, 30) — not the whole correction.
    assert_eq!(viewport.center(), (3659, 3614));
}

/// The pin target moves the camera toward the pointer side; a pointer exactly at
/// the centre of the map window pins the current centre and moves nothing.
#[test]
fn zoom_in_anchored_moves_the_camera_toward_the_pointer_side() {
    let centre = (3584, 3584);

    let mut right = Viewport::with_center(448, 448, centre, 32);
    right.zoom_in_anchored(DEFAULT_ZOOM, (324, 264));
    assert!(
        right.center().0 > centre.0 && right.center().1 > centre.1,
        "a pointer right/below the centre pans the camera right/down: {:?}",
        right.center()
    );

    let mut left = Viewport::with_center(448, 448, centre, 32);
    left.zoom_in_anchored(DEFAULT_ZOOM, (124, 184));
    assert!(
        left.center().0 < centre.0 && left.center().1 < centre.1,
        "a pointer left/above the centre pans the camera left/up: {:?}",
        left.center()
    );

    let mut aligned = Viewport::with_center(448, 448, centre, 32);
    aligned.zoom_in_anchored(DEFAULT_ZOOM, (224, 224));
    assert_eq!(
        aligned.center(),
        centre,
        "a pointer at the centre of the view is already pinned"
    );
}

/// A series of zoom-in steps with a fixed pointer keeps the cell under the
/// pointer and converges: the leftover screen error of the anchor shrinks with
/// every step. The start is a cell centre, so the transient of the fractional
/// correction stays inside the cell.
#[test]
fn a_zoom_in_series_converges_on_the_cell_under_the_pointer() {
    // The camera puts the pointer exactly on the centre of cell (59, 57).
    let mut viewport = Viewport::with_center(448, 448, (3608, 3600), 32);
    let cell = viewport.screen_to_grid(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1);

    assert_eq!(cell, (59, 57));
    assert_eq!(
        viewport.screen_to_world(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1),
        (59 * 64 + 32, 57 * 64 + 32),
        "the pointer starts on the centre of its cell"
    );

    let mut first_residual = None;
    let mut last_residual = 0;
    let mut zoom = 32;

    while zoom < DEFAULT_ZOOM {
        zoom = (zoom + 3).min(DEFAULT_ZOOM);

        let (anchor_x, anchor_y) = viewport.screen_to_world(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1);
        viewport.zoom_in_anchored(zoom, ANCHOR_SCREEN);

        // The leftover error of this step: where the anchor of the step ended up
        // on screen (0 means it is pinned under the pointer).
        let (after_x, _) = viewport.world_to_screen(anchor_x, anchor_y);
        let residual = after_x - ANCHOR_SCREEN.0;

        assert!(
            (0..=4).contains(&residual),
            "zoom {zoom}: the step must leave a small part of the correction, got {residual} px"
        );
        assert_eq!(
            viewport.screen_to_grid(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1),
            cell,
            "zoom {zoom}: the cell under the pointer must stay the same"
        );

        first_residual.get_or_insert(residual);
        last_residual = residual;
    }

    assert_eq!(zoom, DEFAULT_ZOOM);
    assert!(
        last_residual < first_residual.unwrap_or_default(),
        "the series converges: the last residual {last_residual} px must be below \
         the first {first_residual:?} px"
    );
}

/// Zooming out (or a step that does not change the scale) is **not** anchored:
/// it keeps the plain [`Viewport::set_zoom`] behaviour.
#[test]
fn zoom_out_and_a_same_zoom_step_are_not_anchored() {
    let mut viewport = Viewport::with_center(448, 448, (3608, 3600), 32);
    let before = viewport.center();

    assert_eq!(viewport.zoom_in_anchored(MIN_ZOOM, ANCHOR_SCREEN), MIN_ZOOM);
    assert_eq!(
        viewport.center(),
        before,
        "zooming out keeps the map-view centre (standard behaviour)"
    );

    let same = viewport.zoom();
    assert_eq!(viewport.zoom_in_anchored(same, ANCHOR_SCREEN), same);
    assert_eq!(viewport.center(), before);
}

/// At a map edge the exact pin is clamped to the legal camera range (it is
/// itself unreachable only for out-of-view pointers): the step never leaves the
/// map, and it keeps approaching the corner cell.
#[test]
fn zoom_in_anchored_stays_inside_the_map_at_the_edge() {
    let mut viewport = Viewport::with_center(448, 448, (0, 0), MIN_ZOOM);

    assert_eq!(viewport.center(), (1792, 1792), "top-left camera clamp");
    assert_eq!(viewport.origin(), (0, 0));

    let mut previous = viewport.center();

    for target in [11u32, 16, 24, 32, 48, DEFAULT_ZOOM] {
        viewport.zoom_in_anchored(target, (0, 0));

        let half = 448 * 64 / (2 * viewport.zoom() as i32);

        assert!(
            (half..=i32::from(MAP_WIDTH) * 64 - half).contains(&viewport.center().0)
                && (half..=i32::from(MAP_HEIGHT) * 64 - half).contains(&viewport.center().1),
            "zoom {target}: the center stays inside the map clamp"
        );
        assert!(
            viewport.origin().0 >= 0 && viewport.origin().1 >= 0,
            "zoom {target}: the view stays inside the map"
        );
        assert!(
            viewport.center().0 <= previous.0 && viewport.center().1 <= previous.1,
            "zoom {target}: a top-left corner pointer pans the camera to the corner"
        );

        previous = viewport.center();
    }
}

/// The same camera in the `×S` HD frame: the anchored cell is still under the
/// pointer, and the HD camera shows the same view (`scaled` is presentation
/// only).
#[test]
fn the_anchored_camera_is_the_same_view_in_the_hd_frame() {
    let mut viewport = Viewport::with_center(448, 448, (3608, 3600), 32);
    let cell = viewport.screen_to_grid(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1);

    viewport.zoom_in_anchored(48, ANCHOR_SCREEN);

    let hd = viewport.scaled(2);
    let hd_screen = (ANCHOR_SCREEN.0 * 2, ANCHOR_SCREEN.1 * 2);

    assert_eq!(hd.zoom(), 96, "S = 2 doubles the render scale");
    assert_eq!(
        hd.center(),
        viewport.center(),
        "the camera is presentation-indifferent"
    );
    assert_eq!(
        hd.screen_to_grid(hd_screen.0, hd_screen.1),
        viewport.screen_to_grid(ANCHOR_SCREEN.0, ANCHOR_SCREEN.1),
        "the logical and the HD frame show the same cell under the pointer"
    );
    assert_eq!(
        hd.screen_to_grid(hd_screen.0, hd_screen.1),
        cell,
        "the anchored cell survives the HD scale"
    );
}
