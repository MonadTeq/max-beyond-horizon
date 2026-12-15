use super::*;
use max_render::buffer::PixelRect;
use max_render::layout::{END_TURN_BUTTON, FILES_BUTTON, MAIN_MAP};
use max_render::presentation::ScreenGeometry;
use max_render::widescreen::WideLayout;

#[test]
fn the_native_layout_is_the_default() {
    let app = App::new(AppConfig::default());

    assert!(app.wide_layout().is_native());
    assert_eq!(app.map_rect(), MAIN_MAP);
    assert_eq!(app.viewport().screen(), (640, 480));
    assert_eq!(
        app.panel_button_at(END_TURN_BUTTON.ulx + 1, END_TURN_BUTTON.uly + 1),
        Some(crate::panels::PanelButton::EndTurn)
    );
    assert_eq!(app.screen_to_map(MAIN_MAP.ulx, MAIN_MAP.uly), Some((0, 0)));
}

#[test]
fn the_wide_layout_moves_the_map_window_and_the_right_cluster() {
    let mut app = App::new(AppConfig::default());
    let wide = WideLayout::for_aspect(1920, 1080);

    app.set_wide_layout(wide);

    // The logical frame is the W1 wide frame; the map window is the Klei
    // leftover `(180, 18) … (W − 13, H − 15)`.
    assert_eq!(app.viewport().screen(), (854, 480));
    assert_eq!(app.map_rect(), PixelRect::new(180, 18, 662, 448));
    assert_eq!(app.screen_to_map(180, 18), Some((0, 0)));
    assert_eq!(app.screen_to_map(841, 465), Some((661, 447)));
    assert_eq!(
        app.screen_to_map(842, 465),
        None,
        "the right margin is not map"
    );
    assert_eq!(
        app.screen_to_map(844, 300),
        None,
        "the right scroll strip is not map"
    );

    // The End Turn button follows the right edge; its old (native) position is
    // no longer a button (the map covers it).
    let end_turn = wide.end_turn_button();
    assert_eq!(end_turn.ulx, END_TURN_BUTTON.ulx + 214);
    assert_eq!(
        app.panel_button_at(end_turn.ulx + 1, end_turn.uly + 1),
        Some(crate::panels::PanelButton::EndTurn)
    );
    assert_eq!(
        app.panel_button_at(END_TURN_BUTTON.ulx + 1, END_TURN_BUTTON.uly + 1),
        None
    );
    // Left-panel buttons stay at the top-left.
    assert_eq!(
        app.panel_button_at(FILES_BUTTON.ulx + 1, FILES_BUTTON.uly + 1),
        Some(crate::panels::PanelButton::Files)
    );
}

/// A window click in widescreen lands on the cell under the pointer and on the
/// right-anchored End Turn button: the window geometry maps points into the
/// wide logical frame, the same frame the map and the panels are drawn in.
#[test]
fn a_wide_window_click_hits_the_cell_and_the_panel() {
    let mut app = App::new(AppConfig::default());
    let wide = WideLayout::for_aspect(1920, 1080);
    app.set_wide_layout(wide);
    let (frame_width, frame_height) = wide.frame_size();
    // 2× window of the wide frame (the legacy widescreen window layout).
    let geometry = ScreenGeometry::fit(
        (frame_width * 2, frame_height * 2),
        (frame_width * 2, frame_height * 2),
        frame_width,
        frame_height,
    );

    // A point in the middle of the wide map window: the click maps to the same
    // wide frame point and to the same cell the map camera shows there.
    let map = app.map_rect();
    let viewport = app.map_viewport();
    let local = (map.width / 2 + 5, map.height / 2 + 7);
    let expected_cell = viewport.screen_to_grid(local.0, local.1);
    let frame_point = (map.ulx + local.0, map.uly + local.1);
    let mapped = geometry
        .window_to_frame(frame_point.0 * 2, frame_point.1 * 2)
        .expect("the click is inside the wide frame");
    assert_eq!(
        mapped, frame_point,
        "the click maps to the wide, not native, frame"
    );
    let (map_x, map_y) = app
        .screen_to_map(mapped.0, mapped.1)
        .expect("the wide map window contains the point");
    assert_eq!(viewport.screen_to_grid(map_x, map_y), expected_cell);

    // End Turn moved with the right frame edge: its wide position hits it...
    let end_turn = wide.end_turn_button();
    let button = (
        end_turn.ulx + end_turn.width / 2,
        end_turn.uly + end_turn.height / 2,
    );
    let mapped = geometry
        .window_to_frame(button.0 * 2, button.1 * 2)
        .expect("the button is inside the wide frame");
    assert_eq!(
        app.panel_button_at(mapped.0, mapped.1),
        Some(crate::panels::PanelButton::EndTurn)
    );
    // ...and its old native position is part of the wide map, not a button.
    assert_eq!(
        app.panel_button_at(END_TURN_BUTTON.ulx + 1, END_TURN_BUTTON.uly + 1),
        None
    );
    // The left panel stays at the top-left: its buttons are unchanged.
    let files = (FILES_BUTTON.ulx + 1, FILES_BUTTON.uly + 1);
    assert_eq!(
        app.panel_button_at(files.0, files.1),
        Some(crate::panels::PanelButton::Files)
    );

    // Native 640×480: the same point and the same button are the historical
    // mapping, so the pixel-perfect path is untouched.
    let native = ScreenGeometry::native((640, 480), (640, 480));
    assert_eq!(native.window_to_frame(files.0, files.1), Some(files));
    assert_eq!(
        app.panel_button_at(files.0, files.1),
        Some(crate::panels::PanelButton::Files)
    );
}

#[test]
fn the_wide_map_window_shows_more_tiles() {
    let mut app = App::new(AppConfig::default());
    // The native chrome view is the 448×448 map window.
    app.viewport_mut()
        .set_view_size(MAIN_MAP.width as u32, MAIN_MAP.height as u32);
    let native = app
        .viewport()
        .visible_tiles()
        .expect("native map window tiles");

    let wide = WideLayout::for_aspect(1920, 1080);
    app.set_wide_layout(wide);
    // Without loaded assets the full-screen fallback covers the whole frame;
    // the chrome view is the resolved map window (the production path).
    app.viewport_mut()
        .set_view_size(wide.map_rect().width as u32, wide.map_rect().height as u32);
    let wide_tiles = app.map_viewport().visible_tiles().expect("wide tiles");

    assert!(wide_tiles.count() > native.count());
    assert!(wide_tiles.width() > native.width());
    assert_eq!(wide_tiles.height(), native.height());
    assert_eq!(app.viewport().view_size(), (662, 448));
}

/// A match install replaces the world and resets the per-match application
/// state; the wide presentation resolved for the window target must survive it
/// (the session starts from the same application after the game start).
#[test]
fn the_wide_layout_survives_a_match_install() {
    let mut app = App::new(AppConfig::default());
    app.apply_widescreen_layout(
        crate::settings::WidescreenSetting::Auto,
        Some(max_render::window_resolution::TargetResolution::R1600x900),
    );
    let wide = WideLayout::for_aspect(1600, 900);
    assert_eq!(app.wide_layout(), &wide);

    app.adopt_universe(max_core::universe::GameUniverse::default());

    assert_eq!(app.wide_layout(), &wide);
    assert_eq!(app.viewport().screen(), wide.frame_size());
    assert_eq!(app.map_rect(), wide.map_rect());
}
