use super::*;
use max_render::buffer::PixelRect;
use max_render::layout::{END_TURN_BUTTON, FILES_BUTTON, MAIN_MAP};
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
