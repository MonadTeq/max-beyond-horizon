//! Keyboard map zoom — `KP+`/`=` (zoom in) and `KP-`/`-` (zoom out).
//!
//! Oracle: `GameManager_ProcessInput` (`game_manager.cpp:5489-5500`) passes
//! `Gfx_ZoomLevel + 1` to `GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, …)` for
//! `GNW_KB_KEY_KP_PLUS`/`GNW_KB_KEY_EQUALS` and `Gfx_ZoomLevel - 1` for
//! `GNW_KB_KEY_KP_MINUS`; `GameManager_ZoomMainMapView` (`:1700`) clamps the level to
//! `MainmapZoomLimit`…64. The keypad pair carries the ASCII codes of the printable
//! `+`/`-` (`input.cpp:185-200`, `:260-272`), which is exactly what the SDL layer
//! maps `Keycode::KpPlus`/`KpMinus` onto, so the session contract is exercised here
//! through [`handle_session_input`].
//!
//! A real zoom change is a `MAP_VIEW_ZOOM` update: it closes the command popup
//! (`GameManager_DeinitPopupButtons`, `game_manager.cpp:1769`) and, zooming **in**
//! with the pointer over the map, it steers the camera toward the cell under the
//! pointer (`App::zoom_to`, owner decision 2026-12-01).

use max_app::{handle_session_input, App, AppConfig, InputEvent, Key, Transition};
use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::team::TeamId;

/// A bare application (no game data): the camera is at 1:1 in a 640×480 frame.
fn app() -> App {
    let mut app = App::new(AppConfig::default());
    app.universe_mut().set_player_team(TeamId::RED);

    app
}

/// A RED unit whose command popup is open — the `GameManager_PopupButtons` state a
/// real match has after selecting a unit.
fn app_with_unit_menu() -> App {
    let mut app = app();
    let id = app
        .universe_mut()
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(56, 56), 0)
        .expect("tank");

    app.select_unit(Some(id));
    assert!(app.open_unit_menu(), "the command menu opens");

    app
}

/// `KP-` steps the zoom out by one level, `KP+` and `=` step it back in by one —
/// the oracle's switch puts `KP_PLUS`/`EQUALS` in one case and `KP_MINUS` in another.
#[test]
fn the_keyboard_zoom_keys_step_the_map_zoom_by_one() {
    let mut app = app();
    assert_eq!(app.viewport().zoom(), 64, "the default camera is 1:1");

    // `KP-` (`GNW_KB_KEY_KP_MINUS`, 45) — `Gfx_ZoomLevel - 1` (`:5496-5500`).
    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Char('-'))),
        Transition::None
    );
    assert_eq!(app.viewport().zoom(), 63, "KP- zooms out one level");

    // One level of the 4…64 `Gfx_ZoomLevel` range per press, not a panel-sized step.
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('-')));
    assert_eq!(app.viewport().zoom(), 62, "one level per key press");

    // `KP+` (`GNW_KB_KEY_KP_PLUS`, 43) — `Gfx_ZoomLevel + 1` (`:5489-5494`).
    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Char('+'))),
        Transition::None
    );
    assert_eq!(app.viewport().zoom(), 63, "KP+ zooms in one level");

    // `=` (`GNW_KB_KEY_EQUALS`, 61) is the same case as `KP+` in the oracle.
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('=')));
    assert_eq!(app.viewport().zoom(), 64, "= zooms in like KP+");
}

/// The keys respect the viewport range — `GameManager_ZoomMainMapView` clamps to
/// `MainmapZoomLimit`…64; the port's `MIN_ZOOM` is 8 (the original allows 4).
#[test]
fn the_keyboard_zoom_keeps_the_viewport_range() {
    let mut app = app();

    // A key at the top clamp changes nothing: the view is already 1:1.
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('+')));
    assert_eq!(app.viewport().zoom(), 64);

    for _ in 0..100 {
        let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('-')));
    }
    assert_eq!(
        app.viewport().zoom(),
        max_render::viewport::MIN_ZOOM,
        "KP- stops at the viewport minimum"
    );

    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('+')));
    assert_eq!(
        app.viewport().zoom(),
        max_render::viewport::MIN_ZOOM + 1,
        "KP+ steps back up from the minimum"
    );
}

/// A real change is a `MAP_VIEW_ZOOM` update: it closes the command popup
/// (`GameManager_DeinitPopupButtons`, `game_manager.cpp:1769`).
#[test]
fn the_keyboard_zoom_closes_the_command_popup() {
    let mut app = app_with_unit_menu();
    assert!(app.unit_menu().is_some(), "the popup is open");

    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('-')));
    assert_eq!(app.viewport().zoom(), 63);
    assert!(
        app.unit_menu().is_none(),
        "a keyboard zoom is a MAP_VIEW_ZOOM update and closes the popup"
    );
}

/// Zooming **in** with the pointer over the map inherits the cursor anchor of
/// [`App::zoom_to`]: the camera glides to the centre of the cell under the
/// pointer, so a series of key steps to 1:1 ends exactly on that centre. (The
/// oracle only re-centers on the same map cell — presentation-only difference.)
#[test]
fn zooming_in_with_the_pointer_over_the_map_centres_the_pointer_cell() {
    let mut app = app();

    // The pointer in the upper-left part of the map window.
    let _ = handle_session_input(&mut app, InputEvent::MouseMove(100, 100));

    // Zoom out with the keys: the camera keeps its center (no anchor on zoom-out).
    let before_center = app.viewport().center();
    for _ in 0..32 {
        let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('-')));
    }
    assert_eq!(app.viewport().zoom(), 32);
    assert_eq!(
        app.viewport().center(),
        before_center,
        "zooming out keeps the center"
    );

    // The cell under the pointer at the start of the series: the first step
    // latches it and the following ones keep it (any pointer move would start a
    // new series at the new cell).
    let cell = app.map_viewport().screen_to_grid(100, 100);
    let target = (i32::from(cell.0) * 64 + 32, i32::from(cell.1) * 64 + 32);
    let distance = |app: &App| {
        let (x, y) = app.viewport().center();
        (x - target.0).abs().max((y - target.1).abs())
    };

    let mut previous = distance(&app);
    assert!(
        previous > 0,
        "the camera does not start on the pointer cell"
    );

    // The first step pans the camera towards the upper-left pointer cell.
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('+')));
    assert_eq!(app.viewport().zoom(), 33, "KP+ steps the zoom in");
    assert!(
        app.viewport().center().0 < before_center.0 && app.viewport().center().1 < before_center.1,
        "the camera steers toward the upper-left cell under the pointer: \
         {before_center:?} -> {:?}",
        app.viewport().center()
    );

    let mut steps = 1;

    while app.viewport().zoom() < 64 {
        let zoom = app.viewport().zoom();
        let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('+')));

        assert_eq!(app.viewport().zoom(), zoom + 1, "KP+ steps the zoom in");

        let current = distance(&app);
        assert!(
            current < previous,
            "zoom {}: the camera must approach the pointer cell centre \
             ({previous} px left, then {current} px)",
            app.viewport().zoom()
        );

        previous = current;
        steps += 1;
    }

    assert_eq!(steps, 32, "one key step per zoom level");
    assert_eq!(app.viewport().zoom(), 64, "the 1:1 clamp is reached");
    assert_eq!(
        app.viewport().center(),
        target,
        "at 1:1 the camera stands exactly on the centre of the cell under the pointer"
    );
}

/// The chat line owns the keyboard while it is open: `-` is typed, not zoomed
/// (`GameManager_ProcessKey` gives the key to the text input first).
#[test]
fn the_chat_line_keeps_the_zoom_keys_as_text() {
    let mut app = app();

    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('t')));
    assert!(app.hud().chat.is_active(), "the chat line is open");

    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Char('-')));
    assert_eq!(
        app.hud().chat.message(),
        "-",
        "the key goes into the message"
    );
    assert_eq!(app.viewport().zoom(), 64, "the map zoom is untouched");
}
