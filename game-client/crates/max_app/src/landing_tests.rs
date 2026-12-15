use super::*;

#[path = "../tests/support/original_data.rs"]
mod original_data;

/// Game assets from the repository; `None` if the data is not nearby.
fn real_assets() -> Option<crate::assets::Assets> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let max_res = root.join("origins/max-original/MAX.RES");
    let color_pal = root.join("origins/max-original/COLOR.PAL");
    let patches = root.join("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        return None;
    }

    Some(
        crate::assets::Assets::load(&crate::AppConfig {
            max_res,
            color_pal,
            patches_res: patches,
            ..Default::default()
        })
        .expect("game assets"),
    )
}

/// Map: all land except a vertical water strip in columns 50..52.
fn surface() -> SurfaceMap {
    let mut surface = SurfaceMap::new();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let tile = if (50..53).contains(&x) {
                Surface::WATER
            } else {
                Surface::LAND
            };
            *surface
                .tiles_mut()
                .get_mut(y as usize * MAP_WIDTH as usize + x as usize)
                .unwrap() = tile;
        }
    }

    surface
}

#[test]
fn landing_accepts_only_4x4_land() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());

    landing.cursor = Point::new(20, 20);
    assert!(landing.cursor_valid());
    assert_eq!(landing.confirm(), LandingAction::Confirm);
    assert!(landing.site_selected, "a valid confirmation is a selection");

    landing.cursor = Point::new(51, 20);
    assert!(!landing.cursor_valid());
    assert_eq!(landing.confirm(), LandingAction::None);
    assert!(landing.status.contains("Invalid"));
}

#[test]
fn clicks_map_frame_coordinates_to_grid() {
    assert_eq!(
        LandingScreen::screen_to_grid(LANDING_AREA.ulx, LANDING_AREA.uly),
        Some(Point::new(0, 0))
    );
    assert_eq!(
        LandingScreen::screen_to_grid(LANDING_AREA.ulx + 4 * 10, LANDING_AREA.uly + 4 * 20),
        Some(Point::new(10, 20))
    );
    assert_eq!(LandingScreen::screen_to_grid(0, 0), None, "вне карты");
}

#[test]
fn valid_click_confirms_and_invalid_click_only_moves() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());

    let x = LANDING_AREA.ulx + 30 * LANDING_CELL + 2;
    let y = LANDING_AREA.uly + 22 * LANDING_CELL + 2;

    // A valid cell — C++ confirms the choice immediately. The port first plays
    // the proximity ring expansion, so the confirmation is pending.
    assert_eq!(landing.click(x, y), LandingAction::Expanding);
    assert_eq!(landing.cursor, Point::new(30, 22));
    assert!(landing.site_selected);

    // An invalid one — only moves the point.
    let water_x = LANDING_AREA.ulx + 51 * LANDING_CELL + 2;
    assert_eq!(landing.click(water_x, y), LandingAction::None);
    assert_eq!(landing.cursor, Point::new(51, 22));
    assert!(landing.status.contains("Invalid"));

    // Outside the map area — ignore.
    assert_eq!(landing.click(0, 0), LandingAction::None);
    assert_eq!(landing.cursor, Point::new(51, 22));
}

#[test]
fn arrows_move_the_cursor_within_the_map() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());

    landing.cursor = Point::new(5, 5);
    landing.step(1, 0);
    assert_eq!(landing.cursor, Point::new(6, 5));
    assert!(
        landing.site_selected,
        "an arrow step chooses a candidate point"
    );

    landing.step(-100, -100);
    assert_eq!(landing.cursor, Point::new(1, 1), "кламп по краю карты");
}

#[test]
fn default_cursor_is_a_valid_site() {
    let landing = LandingScreen::new(TeamId::BLUE, 0, surface());

    assert!(
        landing.cursor_valid(),
        "find_valid_starting_position обязан дать валидную точку"
    );
}

#[test]
fn cursor_id_matches_the_cpp_validity_check() {
    let landing = LandingScreen::new(TeamId::RED, 0, surface());
    let center = |grid: Point| {
        (
            LANDING_AREA.ulx + i32::from(grid.x) * LANDING_CELL + LANDING_CELL / 2,
            LANDING_AREA.uly + i32::from(grid.y) * LANDING_CELL + LANDING_CELL / 2,
        )
    };

    let (x, y) = center(Point::new(30, 22));
    assert_eq!(
        cursor_for_screen_point(&landing, x, y),
        Some(crate::cursor::CursorId::UnitGo),
        "CURSOR_UNIT_GO над валидной клеткой"
    );

    let (x, y) = center(Point::new(51, 22));
    assert_eq!(
        cursor_for_screen_point(&landing, x, y),
        Some(crate::cursor::CursorId::UnitNoGo),
        "CURSOR_UNIT_NO_GO над невалидной клеткой"
    );

    assert_eq!(
        cursor_for_screen_point(&landing, 0, 0),
        None,
        "вне карты — HANDPTR (SDL-слой)"
    );
}

/// Palette with the two window colors of the proximity bands (`COLOR_RED` and
/// `COLOR_YELLOW`); every other slot stays black.
fn zone_palette() -> crate::panels::UiPalette {
    let mut colors = [[0u8, 0, 0]; 256];
    colors[usize::from(crate::overlays::COLOR_RED)] = [220, 0, 0];
    colors[usize::from(crate::overlays::COLOR_YELLOW)] = [255, 255, 0];
    crate::panels::UiPalette::from_colors(colors)
}

#[test]
fn the_landing_site_gets_the_red_and_yellow_proximity_circles() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());
    landing.cursor = Point::new(30, 22);

    let palette = zone_palette();
    let background = Rgba::rgb(1, 2, 3);
    let mut frame = RgbaBuffer::filled(640, 480, background);

    let painted = landing.draw_proximity_zones(&mut frame, &palette);
    assert!(painted > 0, "the proximity bands are drawn");

    // The `MASTER` center at zoom 4: `grid × 4 + 2` inside `MAIN_MAP`.
    let half = LANDING_CELL / 2;
    let cx = LANDING_AREA.ulx + i32::from(landing.cursor.x) * LANDING_CELL + half;
    let cy = LANDING_AREA.uly + i32::from(landing.cursor.y) * LANDING_CELL + half;

    // `exclude_range` (3 cells) × zoom 4 — the red RANGE ring.
    assert_eq!(
        frame.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy),
        Some(palette.rgba(crate::overlays::COLOR_RED)),
        "the red range ring is 3 cells from the site"
    );
    // `proximity_range` (14 cells) × zoom 4 + 1 — the yellow SCAN ring.
    assert_eq!(
        frame.get(cx + PROXIMITY_RANGE * LANDING_CELL + 1, cy),
        Some(palette.rgba(crate::overlays::COLOR_YELLOW)),
        "the yellow scan ring is 14 cells from the site"
    );
    // The space between the two bands is untouched.
    assert_eq!(
        frame.get(cx + 30, cy),
        Some(background),
        "the bands are outlines, not a filled disc"
    );
}

#[test]
fn a_clicked_site_expands_the_proximity_circles_one_cell_per_tick() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());
    let palette = zone_palette();
    let x = LANDING_AREA.ulx + 30 * LANDING_CELL + 2;
    let y = LANDING_AREA.uly + 22 * LANDING_CELL + 2;

    assert_eq!(landing.click(x, y), LandingAction::Expanding);
    assert!(landing.ring_expansion_running());

    let half = LANDING_CELL / 2;
    let cx = LANDING_AREA.ulx + 30 * LANDING_CELL + half;
    let cy = LANDING_AREA.uly + 22 * LANDING_CELL + half;
    let red = palette.rgba(crate::overlays::COLOR_RED);
    let yellow = palette.rgba(crate::overlays::COLOR_YELLOW);

    // The frame at `dt = 0` (QA/golden/headless) keeps the settled picture.
    let mut settled = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    landing.draw_proximity_zones(&mut settled, &palette);
    assert_eq!(
        settled.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy),
        Some(red)
    );
    assert_eq!(
        settled.get(cx + PROXIMITY_RANGE * LANDING_CELL + 1, cy),
        Some(yellow)
    );

    // One step: both rings are one cell from the site.
    assert_eq!(landing.advance_ring_expansion(0.02), Some(1));
    let mut first = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    landing.draw_proximity_zones(&mut first, &palette);
    assert_eq!(
        first.get(cx + LANDING_CELL, cy),
        Some(red),
        "the red RANGE ring starts at one cell"
    );
    assert_eq!(
        first.get(cx + LANDING_CELL + 1, cy),
        Some(yellow),
        "the yellow SCAN ring starts at one cell plus one pixel"
    );
    assert_eq!(
        first.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy),
        Some(Rgba::rgb(1, 2, 3)),
        "the settled radii are not drawn yet"
    );

    // Three steps: the red ring reaches `exclude_range`; the yellow still grows.
    landing.advance_ring_expansion(0.064);
    let mut third = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    landing.draw_proximity_zones(&mut third, &palette);
    assert_eq!(
        third.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy),
        Some(red),
        "the red RANGE ring stops at exclude_range"
    );
    assert_eq!(
        third.get(cx + 3 * LANDING_CELL + 1, cy),
        Some(yellow),
        "the yellow SCAN ring is at three cells"
    );

    // Four steps: the red ring stays at three cells, the yellow goes on.
    landing.advance_ring_expansion(0.042);
    let mut fourth = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    landing.draw_proximity_zones(&mut fourth, &palette);
    assert_eq!(fourth.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy), Some(red));
    assert_eq!(
        fourth.get(cx + 4 * LANDING_CELL + 1, cy),
        Some(yellow),
        "the yellow SCAN ring keeps one-cell steps"
    );

    // The full sequence: 14 steps held for 42 ms each.
    landing.advance_ring_expansion(0.6);
    assert!(!landing.ring_expansion_running());
    let mut end = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    landing.draw_proximity_zones(&mut end, &palette);
    assert_eq!(end.get(cx + EXCLUDE_RANGE * LANDING_CELL, cy), Some(red));
    assert_eq!(
        end.get(cx + PROXIMITY_RANGE * LANDING_CELL + 1, cy),
        Some(yellow)
    );
}

#[test]
fn the_proximity_circles_stay_inside_the_map_window() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());
    // A cell near the left edge: the 14-cell scan ring would leave the map.
    landing.cursor = Point::new(1, 30);

    let palette = zone_palette();
    let background = Rgba::rgb(1, 2, 3);
    let mut frame = RgbaBuffer::filled(640, 480, background);

    landing.draw_proximity_zones(&mut frame, &palette);

    let half = LANDING_CELL / 2;
    let cx = LANDING_AREA.ulx + i32::from(landing.cursor.x) * LANDING_CELL + half;
    let cy = LANDING_AREA.uly + i32::from(landing.cursor.y) * LANDING_CELL + half;

    // `Gfx_RenderCircle` clips to the map window; the port must not paint the
    // left panel with the ring.
    assert_eq!(
        frame.get(cx - PROXIMITY_RANGE * LANDING_CELL, cy),
        Some(background),
        "the scan ring is clipped at the map's left edge"
    );
    assert_eq!(
        frame.get(cx + PROXIMITY_RANGE * LANDING_CELL + 1, cy),
        Some(palette.rgba(crate::overlays::COLOR_YELLOW)),
        "the scan ring is still drawn where it lies inside the map"
    );
}

#[test]
fn message_box_is_one_line_and_darkens_the_map() {
    let landing = LandingScreen::new(TeamId::RED, 0, surface());
    let mut colors = [[0u8, 0, 0]; 256];
    colors[usize::from(MESSAGE_TEXT_COLOR)] = [255, 255, 255];
    colors[1] = [52, 60, 72];
    let palette = crate::panels::UiPalette::from_colors(colors);
    let water = Rgba::rgb(80, 128, 164);
    let mut frame = RgbaBuffer::filled(640, 480, water);

    let painted = landing.draw_message(&mut frame, &palette);

    assert!(painted > 0);
    // Exactly one line high: `20 + 10` (`MessageManager_MessageBox_Height`).
    let rect = PixelRect::new(
        LANDING_AREA.ulx,
        LANDING_AREA.uly + MESSAGE_TOP_OFFSET,
        GnwFontId::Font5.font().text_width(MESSAGE_TEXT) + MESSAGE_TEXT_LEFT * 2,
        MESSAGE_BASE_HEIGHT + MESSAGE_LINE_HEIGHT,
    );
    assert_ne!(
        frame.get(rect.ulx, rect.uly),
        Some(water),
        "фон окна затемнён по палитре"
    );
    assert_eq!(
        frame.get(rect.ulx - 1, rect.uly),
        Some(water),
        "за окном карта не тронута"
    );
}

#[test]
fn wait_message_is_two_lines_over_the_confirmed_site() {
    let landing = LandingScreen::new(TeamId::RED, 0, surface());
    let mut colors = [[0u8, 0, 0]; 256];
    colors[usize::from(MESSAGE_TEXT_COLOR)] = [255, 255, 255];
    colors[1] = [52, 60, 72];
    let palette = crate::panels::UiPalette::from_colors(colors);
    let water = Rgba::rgb(80, 128, 164);
    let mut frame = RgbaBuffer::filled(640, 480, water);

    let painted = landing.draw_message_block(&mut frame, &palette, &WAITING_TEXT);

    assert!(painted > 0);
    // `_MessageManager_WrapText` adds one `Text_GetHeight` per row over the base 20
    // (`message_manager.cpp:72,178`): the wait box is two lines, not one.
    let width = WAITING_TEXT
        .iter()
        .map(|line| GnwFontId::Font5.font().text_width(line))
        .max()
        .unwrap()
        + MESSAGE_TEXT_LEFT * 2;
    let rect = PixelRect::new(
        LANDING_AREA.ulx,
        LANDING_AREA.uly + MESSAGE_TOP_OFFSET,
        width,
        MESSAGE_BASE_HEIGHT + 2 * MESSAGE_LINE_HEIGHT,
    );
    assert_ne!(
        frame.get(rect.ulx, rect.lry() - 1),
        Some(water),
        "the bottom row of the two-line box is darkened"
    );

    // The second line carries text of the message color.
    let second_line = rect.uly + MESSAGE_TEXT_TOP + MESSAGE_LINE_HEIGHT;
    let text = (rect.ulx..rect.lrx())
        .filter(|&x| frame.get(x, second_line + 2) == Some(Rgba::rgb(255, 255, 255)))
        .count();
    assert!(text > 0, "the second message line is drawn");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_site_select_covers_the_panel_and_marks_the_chosen_cell() {
    if original_data::original_data_missing() {
        return;
    }

    let Some(assets) = real_assets() else {
        return;
    };
    let chrome = assets.chrome.as_ref().expect("FRAMEPIC chrome");
    assert!(chrome.is_ready());
    assert!(
        chrome.panel_top.is_some() && chrome.panel_bottom.is_some(),
        "PANELTOP/PANELBTM are the cover plates"
    );

    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());
    landing.cursor = Point::new(30, 22);

    // The panel cover: the plates replace the interface the `FRAMEPIC` chrome
    // paints in the left column (`MenuLandingSequence::Init`). The minimap area
    // (`(15,356) 112x112`) is interface the plates must hide.
    let mut frame = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    chrome.draw(&mut frame);
    let interface = frame.get(40, 400);
    let painted = landing.draw_panel_cover(&mut frame, chrome);
    assert!(painted > 0, "the cover plates are drawn");
    assert_ne!(
        frame.get(40, 400),
        interface,
        "the panel area no longer shows the open interface"
    );

    // The `MASTER` site marker: the team marker plus the selection frame at the
    // chosen cell. The center pixel is the team colour; the frame corners are the
    // 1-px selector lines.
    let mut marker = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    let painted = landing.draw_site_marker(&mut marker, chrome);
    assert!(painted > 0, "the site marker is drawn");

    let half = LANDING_CELL / 2;
    let cx = LANDING_AREA.ulx + i32::from(landing.cursor.x) * LANDING_CELL + half;
    let cy = LANDING_AREA.uly + i32::from(landing.cursor.y) * LANDING_CELL + half;
    // The selection frame draws its nested corners over the marker's centre; the
    // marker's outer ring (radius 2 at the landing zoom) stays the team colour.
    assert_eq!(
        marker.get(cx + 2, cy + 2),
        Some(crate::render::MARKER_COLORS[usize::from(TeamId::RED.0)]),
        "the marker carries the selecting team's colour"
    );
    assert_eq!(
        marker.get(cx + 40, cy),
        Some(Rgba::rgb(1, 2, 3)),
        "the marker stays on the chosen cell"
    );
}

#[test]
fn the_site_selection_waits_for_the_first_click() {
    let mut landing = LandingScreen::new(TeamId::RED, 0, surface());
    assert!(
        !landing.site_selected,
        "the default cell is not a selection"
    );

    let palette = zone_palette();
    let mut frame = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    assert_eq!(
        landing.draw_site_selection(&mut frame, &palette, None),
        0,
        "no marker and no proximity bands before the first click"
    );

    // A click on a water cell is invalid for the landing (the point still moves),
    // but it is the player's choice: the marker and the bands become visible.
    let x = LANDING_AREA.ulx + 51 * LANDING_CELL + 2;
    let y = LANDING_AREA.uly + 22 * LANDING_CELL + 2;
    assert_eq!(landing.click(x, y), LandingAction::None);
    assert!(landing.site_selected);
    assert!(
        landing.draw_site_selection(&mut frame, &palette, None) > 0,
        "the chosen cell gets the marker and the proximity bands"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_window_draw_path_does_not_paint_the_software_cursor() {
    if original_data::original_data_missing() {
        return;
    }

    let Some(assets) = real_assets() else {
        return;
    };
    let landing = LandingScreen::new(TeamId::RED, 0, surface());
    let stage = crate::pregame::PreGameStage::Landing(landing);

    let mouse = Some((
        LANDING_AREA.ulx + 30 * LANDING_CELL + 2,
        LANDING_AREA.uly + 22 * LANDING_CELL + 2,
    ));
    let mut headless = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    let mut window = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));
    let mut no_mouse = RgbaBuffer::filled(640, 480, Rgba::rgb(1, 2, 3));

    crate::pregame::draw_stage_with_cursor(&mut headless, &stage, Some(&assets), "", mouse, true);
    crate::pregame::draw_stage_with_cursor(&mut window, &stage, Some(&assets), "", mouse, false);
    crate::pregame::draw_stage_with_cursor(&mut no_mouse, &stage, Some(&assets), "", None, false);

    assert_eq!(
        window.pixels(),
        no_mouse.pixels(),
        "the interactive window path must not paint a second (software) cursor"
    );
    assert_ne!(
        headless.pixels(),
        window.pixels(),
        "a headless capture still gets the software cursor for its golden frame"
    );
}
