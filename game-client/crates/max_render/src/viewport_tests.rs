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
    let layers = [DrawLayer::new(1, 0), DrawLayer::new(0, 0)];

    assert_eq!(draw_order(&units), vec![0, 1]);
    assert_eq!(draw_order_layered(&units, &layers), vec![1, 0]);

    // Inside one layer the ground/x order and the stable source order apply.
    let units = [(10, 5), (3, 9), (7, 5), (10, 5)];
    let layers = [
        DrawLayer::new(1, 0),
        DrawLayer::new(0, 0),
        DrawLayer::new(1, 0),
        DrawLayer::new(0, 0),
    ];
    assert_eq!(
        draw_order_layered(&units, &layers),
        vec![3, 1, 2, 0],
        "layer 0 first (y, x, original order), then layer 1"
    );

    // A missing layer entry is layer 0 with sub-layer 0.
    assert_eq!(
        draw_order_layered(&units, &[DrawLayer::new(2, 0)]),
        vec![2, 3, 1, 0]
    );

    // A sub-layer re-orders only inside its coarse layer: the platform
    // (sub-layer 1) stays below the constructor (sub-layer 6) even when its
    // row is greater; the coarse layer still wins over the sub-layer.
    let units = [(10, 11), (10, 10), (10, 12)];
    let layers = [
        DrawLayer::new(0, 1),
        DrawLayer::new(0, 6),
        DrawLayer::new(1, 0),
    ];
    assert_eq!(
        draw_order_layered(&units, &layers),
        vec![0, 1, 2],
        "sub-layer first, then the coarse layer"
    );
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
        let viewport = Viewport::with_center(width as u32, height as u32, (3584, 3584), zoom);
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
        assert_eq!(
            hd.center(),
            viewport.center(),
            "the camera center is unchanged"
        );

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

/// Cell the series steers to: `(59, 57)`, centre `(3808, 3680)` — 3.5 cells right
/// of and 1.5 cells below the camera centre of these tests.
const ANCHOR_CELL: (i16, i16) = (59, 57);
/// World centre of [`ANCHOR_CELL`].
const ANCHOR_CENTRE: (i32, i32) = (3808, 3680);

/// Distance between two world points in pixels (`max` of the axes).
fn distance(from: (i32, i32), to: (i32, i32)) -> i32 {
    (to.0 - from.0).abs().max((to.1 - from.1).abs())
}

/// One step covers the share of the remaining zoom path,
/// `k = (z' - z) / (64 - z)`, of the distance to the cell centre: the camera moves
/// the same world distance per zoom level, and the step that reaches 1:1 covers
/// the whole rest and lands exactly on the centre.
#[test]
fn zoom_in_to_cell_covers_the_remaining_zoom_path() {
    let mut viewport = Viewport::with_center(448, 448, (3584, 3584), 32);

    assert_eq!(viewport.zoom_in_to_cell(40, ANCHOR_CELL), 40);
    // 8 of the 32 remaining zoom levels are 1/4 of (224, 96) = (56, 24).
    assert_eq!(viewport.center(), (3640, 3608));

    // Wheel notches of 3 levels: every notch is 3 / (64 - z) of what is left,
    // i.e. (21, 9) world px at any zoom — the glide is linear in the zoom, not an
    // asymptotic approach with a growing last jump.
    let mut zoom = 40;

    while zoom < DEFAULT_ZOOM {
        let before = viewport.center();

        zoom = (zoom + 3).min(DEFAULT_ZOOM);
        viewport.zoom_in_to_cell(zoom, ANCHOR_CELL);

        assert_eq!(
            (
                viewport.center().0 - before.0,
                viewport.center().1 - before.1
            ),
            (21, 9),
            "zoom {zoom}: the step must cover its share of the remaining path"
        );
    }

    assert_eq!(viewport.zoom(), DEFAULT_ZOOM);
    assert_eq!(
        viewport.center(),
        ANCHOR_CENTRE,
        "the 1:1 step covers the whole remaining path (k = 1)"
    );
}

/// The step moves the camera toward the cell, and a cell already at the camera
/// centre keeps it there.
#[test]
fn zoom_in_to_cell_moves_the_camera_toward_the_cell() {
    let centre = (3584, 3584);

    let mut right = Viewport::with_center(448, 448, centre, 32);
    right.zoom_in_to_cell(DEFAULT_ZOOM, ANCHOR_CELL);
    assert!(
        right.center().0 > centre.0 && right.center().1 > centre.1,
        "a cell right/below the centre pans the camera right/down: {:?}",
        right.center()
    );

    let mut left = Viewport::with_center(448, 448, centre, 32);
    left.zoom_in_to_cell(DEFAULT_ZOOM, (49, 55));
    assert!(
        left.center().0 < centre.0 && left.center().1 < centre.1,
        "a cell left/above the centre pans the camera left/up: {:?}",
        left.center()
    );

    let mut aligned = Viewport::with_center(448, 448, ANCHOR_CENTRE, 32);
    assert_eq!(aligned.zoom_in_to_cell(48, ANCHOR_CELL), 48);
    assert_eq!(
        aligned.center(),
        ANCHOR_CENTRE,
        "a cell at the camera centre is not moved"
    );
}

/// A whole series from the minimum zoom approaches the cell centre at every step
/// and ends **exactly** on it at 1:1 (owner decision: the camera stands on the
/// centre of the pointed cell at the maximum zoom).
#[test]
fn a_zoom_in_series_lands_on_the_cell_centre_at_one_to_one() {
    let mut viewport = Viewport::with_center(448, 448, (3584, 3584), MIN_ZOOM);
    let mut zoom = MIN_ZOOM;
    let mut previous = distance(viewport.center(), ANCHOR_CENTRE);

    assert!(previous > 0);

    while zoom < DEFAULT_ZOOM {
        zoom = (zoom + 3).min(DEFAULT_ZOOM);
        viewport.zoom_in_to_cell(zoom, ANCHOR_CELL);

        let current = distance(viewport.center(), ANCHOR_CENTRE);

        assert!(
            current < previous,
            "zoom {zoom}: the camera must approach the cell centre \
             ({previous} px left, then {current} px)"
        );
        previous = current;
    }

    assert_eq!(viewport.zoom(), DEFAULT_ZOOM);
    assert_eq!(
        viewport.center(),
        ANCHOR_CENTRE,
        "at 1:1 the camera stands exactly on the centre of the pointed cell"
    );

    // The pointed cell is drawn at the centre of the map window.
    let (width, height) = viewport.view_size();
    let (x, y) = viewport.grid_to_screen(ANCHOR_CELL.0, ANCHOR_CELL.1);

    assert_eq!(
        (
            x + viewport.tile_pixels() / 2,
            y + viewport.tile_pixels() / 2
        ),
        (width as i32 / 2, height as i32 / 2)
    );
}

/// Zooming out (or a step that does not change the scale) is **not** anchored: it
/// keeps the plain [`Viewport::set_zoom`] behaviour.
#[test]
fn zoom_out_and_a_same_zoom_step_are_not_anchored() {
    let mut viewport = Viewport::with_center(448, 448, (3608, 3600), 32);
    let before = viewport.center();

    assert_eq!(viewport.zoom_in_to_cell(MIN_ZOOM, ANCHOR_CELL), MIN_ZOOM);
    assert_eq!(
        viewport.center(),
        before,
        "zooming out keeps the map-view centre (standard behaviour)"
    );

    let same = viewport.zoom();
    assert_eq!(viewport.zoom_in_to_cell(same, ANCHOR_CELL), same);
    assert_eq!(viewport.center(), before);
}

/// At a map edge the centre of the border cell lies outside the legal camera
/// range: the target is clamped, so the camera stops at the map border and never
/// leaves the map. The corner cell stays the destination of every step.
#[test]
fn zoom_in_to_cell_stops_at_the_map_edge() {
    let mut viewport = Viewport::with_center(448, 448, (0, 0), MIN_ZOOM);

    assert_eq!(viewport.center(), (1792, 1792), "top-left camera clamp");
    assert_eq!(viewport.origin(), (0, 0));

    let mut previous = viewport.center();

    for target in [11u32, 16, 24, 32, 48, DEFAULT_ZOOM] {
        viewport.zoom_in_to_cell(target, (0, 0));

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

    // At 1:1 the centre of cell (0, 0) — (32, 32) — is 192 px outside the legal
    // range `[224, 6944]`: the camera stops on the nearest legal centre, 3 cells
    // short of the cell centre. That is the map-edge clamp, not a lost target.
    assert_eq!(viewport.center(), (224, 224));
}

/// The same camera in the `×S` HD frame: the pointed cell is at the centre of the
/// HD map window as well (`scaled` is presentation only).
#[test]
fn the_anchored_camera_is_the_same_view_in_the_hd_frame() {
    let mut viewport = Viewport::with_center(448, 448, (3584, 3584), 32);
    let mut zoom = 32;

    while zoom < DEFAULT_ZOOM {
        zoom = (zoom + 3).min(DEFAULT_ZOOM);
        viewport.zoom_in_to_cell(zoom, ANCHOR_CELL);
    }

    let hd = viewport.scaled(2);
    let (hd_width, hd_height) = hd.view_size();

    assert_eq!(hd.zoom(), 128, "S = 2 doubles the render scale");
    assert_eq!(
        hd.center(),
        viewport.center(),
        "the camera is presentation-indifferent"
    );
    assert_eq!(
        hd.screen_to_grid(hd_width as i32 / 2, hd_height as i32 / 2),
        ANCHOR_CELL,
        "the pointed cell is at the centre of the HD frame"
    );
}

/// The player's zoom series ends at 1:1; a camera at (or past) that level is not
/// anchored — it keeps the plain centre zoom (the HD path uses [`Viewport::scaled`]).
#[test]
fn zooming_past_one_to_one_keeps_the_centre() {
    let mut viewport = Viewport::with_center(448, 448, (3608, 3600), DEFAULT_ZOOM);
    let before = viewport.center();

    assert_eq!(viewport.zoom_in_to_cell(MAX_ZOOM, ANCHOR_CELL), MAX_ZOOM);
    assert_eq!(viewport.center(), before);
}
