//! Playtest defects of the in-game UI (2026-11-26):
//!
//! * the unit route preview (`GameManager_RenderScanRangeIndicators` в†’
//!   `GroundPath::Draw`) вЂ” green markers are reachable this turn, blue ones in the
//!   following turns, and the unit walks the queued path when the turn is closed;
//! * scrolling/zooming the map closes the open command popup
//!   (`GameManager_UpdateMainMapView` в†’ `GameManager_DeinitPopupButtons`);
//! * the mouse cursor over UI windows: the hand over an actionable element, the
//!   "no" sign (`CURSOR_UNIT_NO_GO`) over an element that cannot be activated.
//!
//! The tests use real frames (`Assets`/`.WRL`), require the game data next to the
//! repository вЂ” like `unit_menu.rs` and `move_input.rs`.

use std::path::{Path, PathBuf};

use max_app::cursor::{session_cursor, CursorId};
use max_app::local::LocalSetup;
use max_app::{App, AppConfig};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::{GroundPath, UnitId, UnitPath};
use max_render::layout::MAIN_MAP;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// One human RED team, the rest вЂ” AI/empty.
fn single_human() -> LocalSetup {
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    setup
}

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("max-original/MAX.RES");
    let color_pal = repo_path("max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("playtest_fixes: no game data next to the repository");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("game assets");

    Some(app)
}

/// A local match through `App::start_local_game` вЂ” the same interactive loop as in
/// the window (`local_update`, `local_end_turn`, HUD orders).
fn game_app() -> Option<App> {
    let mut app = app_with_assets()?;
    let mut setup = single_human();
    setup.timer = 0;
    app.start_local_game(&setup).expect("local match");

    Some(app)
}

/// A free land cell next to the RED mine.
fn free_grid(app: &App) -> Point {
    for radius in 1..8 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if app.state_ref().units_at(grid).is_empty()
                    && app.state_ref().map().surface_at(grid.x, grid.y).bits()
                        & max_core::enums::Surface::LAND.bits()
                        != 0
                {
                    return grid;
                }
            }
        }
    }

    Point::new(23, 23)
}

/// Adds a RED unit to a free cell and puts the camera on it.
fn spawn(app: &mut App, unit_type: UnitType) -> UnitId {
    let grid = free_grid(app);
    let flags = max_core::access::unit_type_flags(unit_type);
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("unit spawned");

    app.viewport_mut().center_on_grid(grid.x, grid.y);
    app.select_unit(Some(id));
    id
}

/// Gives the unit a ready movement order along `steps` with an explicit speed,
/// so that the route spans several turns.
fn give_route(app: &mut App, id: UnitId, steps: Vec<PathStep>, speed: u16) {
    let mut unit = app.state_ref().unit(id).cloned().expect("unit");
    let mut end = unit.grid;

    for step in &steps {
        end = Point::new(end.x + i16::from(step.x), end.y + i16::from(step.y));
    }

    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.speed = speed;
    unit.path = Some(UnitPath::Ground(GroundPath {
        end_x: end.x,
        end_y: end.y,
        step_index: 0,
        steps,
    }));

    app.universe_mut().write_unit(id, unit);
}

fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = max_app::hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

/// `GameManager_InitPopupButtons` for the selected unit (`game_manager.cpp:3568`).
fn open_menu(app: &mut App, id: UnitId) {
    app.close_unit_menu();
    app.select_unit(Some(id));
    assert!(app.open_unit_menu(), "the command menu opens");
}

// ---------------------------------------------------------------------------
// Defect 2: route arrows and the end-of-turn movement
// ---------------------------------------------------------------------------

/// `GroundPath::Draw` (`groundpath.cpp:436-556`): one marker per remaining route
/// cell, green while the current movement points last (`COLOR_GREEN`), blue for the
/// cells of the following turns (`COLOR_BLUE`); the destination is always green.
#[test]
fn route_arrows_split_this_turn_from_later_turns() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    // 12 cells east; a tank with 2 movement points reaches ~2 cells per turn.
    give_route(&mut app, id, vec![PathStep::new(1, 0); 12], 2);

    let unit = app.state_ref().unit(id).cloned().expect("unit");
    let markers = app.state_ref().path_markers(&unit);

    assert_eq!(markers.len(), 13, "12 steps + the destination marker");

    let green = markers.iter().filter(|marker| marker.this_turn).count();
    let blue = markers.iter().filter(|marker| !marker.this_turn).count();

    assert!(green >= 1, "near cells are green (this turn): {markers:?}");
    assert!(
        blue >= 1,
        "far cells are blue (the following turns): {markers:?}"
    );
    assert!(
        markers.last().is_some_and(|marker| marker.this_turn),
        "the destination marker is always green (`groundpath.cpp:496`)"
    );

    // The marker geometry points along the route: east = direction 2
    // (`Paths_8DirPointsArrayMarker*`).
    assert!(
        markers.iter().all(|marker| marker.angle == 2),
        "an eastbound route вЂ” every arrow points right: {markers:?}"
    );

    // The frame paints the arrows (`GameManager_RenderScanRangeIndicators`).
    let (frame, stats) = app.render_frame_with_stats();
    assert!(
        stats.route_markers >= 1,
        "the arrows are drawn into the frame"
    );

    let palette = max_app::render::window_palette(app.assets().expect("assets"));
    let green_rgb = &palette[usize::from(max_app::render::PATH_MARKER_GREEN_INDEX)][..3];
    let blue_rgb = &palette[usize::from(max_app::render::PATH_MARKER_BLUE_INDEX)][..3];
    let pixels = frame.pixels();
    let has = |rgb: &[u8]| pixels.chunks_exact(4).any(|pixel| &pixel[..3] == rgb);

    assert!(has(green_rgb), "the frame holds COLOR_GREEN (2)");
    assert!(has(blue_rgb), "the frame holds COLOR_BLUE (3)");
}

/// The ordered route: the arrows of the selected unit show the queued path, and the
/// order is not lost by closing the turn вЂ” the unit walks the route through the turn
/// end (`GameManager_ProcessTick` в†’ `UnitsManager_ProcessOrders` в†’ `GroundPath::Execute`).
///
/// Note: the port's local loop ticks the simulation during the player's turn, so the
/// order starts executing right away; in the oracle `GAME_STATE_11_TURN_ACTIVE` gates
/// `UnitsManager_ProcessOrders` and the unit waits for the turn end. The divergence is
/// recorded in the defect report (turn-model task), the oracle-relevant part вЂ” the
/// route arrows and that the turn end neither cancels nor rolls back the order вЂ” is
/// covered here.
#[test]
fn an_ordered_route_survives_the_turn_end_and_is_walked() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    let start = app.state_ref().unit(id).expect("unit").grid;
    let land = max_core::enums::Surface::LAND.bits();
    let target = (1..4)
        .flat_map(|radius| {
            (-radius..=radius).flat_map(move |dy| (-radius..=radius).map(move |dx| (dx, dy)))
        })
        .map(|(dx, dy)| Point::new(start.x + dx, start.y + dy))
        .find(|cell| {
            app.state_ref().units_at(*cell).is_empty()
                && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
        })
        .expect("a free neighbouring cell");

    // LMB on the destination вЂ” a `ORDER_MOVE` order (packet 38) with a route.
    let point = screen_point(&app, target);
    let _ =
        lmb(&mut app, point.0, point.1);

    // The arrows appear for the queued path (`GameManager_RenderScanRangeIndicators`).
    let mut arrows = 0;
    let mut queued = false;
    for _ in 0..40 {
        app.local_update(1.0 / 60.0);
        queued |= app.hud().preview.is_some()
            || app
                .state_ref()
                .unit(id)
                .is_some_and(|unit| unit.path.is_some());
        arrows = arrows.max(
            app.state_ref()
                .unit(id)
                .map(|unit| app.state_ref().path_markers(unit).len())
                .unwrap_or(0),
        );
    }

    assert!(queued, "the move order is queued (route/preview)");
    assert!(
        arrows >= 1,
        "the route arrows are shown for the queued path"
    );

    // End Turn does not lose the order: the unit walks the path to the target.
    let end_turn = max_render::layout::END_TURN_BUTTON;
    let button = (
        end_turn.ulx + end_turn.width / 2,
        end_turn.uly + end_turn.height / 2,
    );
    let _ = max_app::handle_session_input(
        &mut app,
        max_app::InputEvent::MouseClick(button.0, button.1),
    );

    for _ in 0..900 {
        app.local_update(1.0 / 60.0);
    }

    let position = app.state_ref().unit(id).map(|unit| unit.grid);
    assert!(
        position != Some(start),
        "the unit walks the ordered route through the turn end"
    );
}

/// The same route, but with movement points left when the human closes the turn:
/// `GameManager_RefreshOrders` → `GAME_STATE_9_END_TURN` → the pending-task loop
/// (`GameManager_TeamTurnTurnBased`, `game_manager.cpp:488-490`) walks the route
/// **before** the next team starts, spending `speed` per cell.
///
/// In the port's local loop the simulation also ticks during the planning turn
/// (`TurnActive` gating is a separate turn-model task), so a route is normally
/// already walked there; this test pins the turn-close drain itself.
#[test]
fn end_turn_walks_the_remaining_route_of_the_closing_team() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    let start = app.state_ref().unit(id).expect("unit").grid;
    let land = max_core::enums::Surface::LAND.bits();
    // A cardinal lane of two free land cells away from the base buildings: the
    // cells the route has to enter within one turn of speed 2.
    let direction = [
        Point::new(1, 0),
        Point::new(-1, 0),
        Point::new(0, 1),
        Point::new(0, -1),
    ]
    .into_iter()
    .find(|step| {
        [1i16, 2].into_iter().all(|distance| {
            let cell = Point::new(start.x + step.x * distance, start.y + step.y * distance);
            app.state_ref().units_at(cell).is_empty()
                && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
        })
    })
    .expect("a free two-cell land lane next to the unit");

    let steps = vec![PathStep::new(direction.x as i8, direction.y as i8); 4];
    give_route(&mut app, id, steps, 2);
    // A queued route of a team that has not spent its points yet: the state the
    // path manager leaves after `PathRequest::Finish` (`ORDER_STATE_IN_PROGRESS`).
    app.universe_mut().unit_mut(id).expect("unit").state = UnitOrderState::InProgress;

    assert_eq!(app.state_ref().active_turn_team(), TeamId::RED);

    app.local_end_turn();

    // The turn close is incremental (`max_core::ClosingTurn`): `local_end_turn`
    // marks the closing team and the local clock ticks the drain while the routes
    // walk (`LocalPhase::Advancing`, one visual budget window per cell).
    assert!(
        app.turn_close_pending(),
        "the turn close must wait for the queued route"
    );

    let mut frames = 0usize;
    while app.turn_close_pending() {
        app.local_update(1.0 / 60.0);
        frames += 1;
        assert!(frames < 400, "the turn close did not finish: {frames} frames");
    }

    let unit = app.state_ref().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(start.x + direction.x * 2, start.y + direction.y * 2),
        "the turn close walks two cells (speed 2, one point per land cell)"
    );
    assert_eq!(unit.speed, 0, "the remaining speed is spent");
    assert!(unit.path.is_some(), "the rest of the route is kept");
    assert_eq!(
        unit.path.as_ref().map(UnitPath::remaining_steps),
        Some(2)
    );
}

// ---------------------------------------------------------------------------
// Defect 3: scrolling closes the command popup
// ---------------------------------------------------------------------------

/// `GameManager_UpdateMainMapView` (`game_manager.cpp:1745-1775`) calls
/// `GameManager_DeinitPopupButtons(false)` after a successful
/// `MAP_VIEW_SCROLL`: an open command menu must close when the map scrolls.
#[test]
fn scrolling_the_map_closes_the_unit_menu() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, id);
    assert!(app.unit_menu().is_some());

    // The pointer in the top scroll strip (`WINDOW_SCROLL_UP_WINDOW`, 50..590 Г— 0..8)
    // and a few frames of edge scrolling. The default `click_scroll` scrolls only
    // while the LMB is held (`GameManager_SetGridOffset`, `game_manager.cpp:6352`).
    app.note_mouse_move(300, 2);
    app.note_mouse_click(300, 2);

    let before = app.viewport().center();
    let mut scrolled = false;
    for _ in 0..60 {
        if app.update_scroll(1.0 / 60.0).is_some() {
            scrolled = true;
            break;
        }
    }

    assert!(scrolled, "the edge scroll moved the camera");
    assert_ne!(app.viewport().center(), before);
    assert!(
        app.unit_menu().is_none(),
        "scrolling the map closes the command menu (`DeinitPopupButtons`)"
    );
}

/// No scrolling вЂ” no closing: the popup stays while the camera does not move
/// (`GameManager_UpdateMainMapView` returns early when the view did not change).
#[test]
fn a_hover_without_scrolling_keeps_the_menu_open() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, id);

    // The pointer in the middle of the map вЂ” no scroll strip.
    app.note_mouse_move(400, 200);

    for _ in 0..10 {
        let _ = app.update_scroll(1.0 / 60.0);
    }

    assert!(
        app.unit_menu().is_some(),
        "without scrolling the menu stays open"
    );
}

/// Zooming is a `MAP_VIEW_ZOOM` update: it closes the popup too
/// (`game_manager.cpp:1769`).
#[test]
fn zooming_closes_the_unit_menu() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, id);

    // The panel zoom button goes through `session_panel_button`
    // в†’ `GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, вЂ¦)`.
    let plus = max_render::layout::ZOOM_PLUS;
    let point = (plus.ulx + plus.width / 2, plus.uly + plus.height / 2);
    let _ =
        lmb(&mut app, point.0, point.1);

    assert!(
        app.unit_menu().is_none(),
        "zooming closes the command menu (`DeinitPopupButtons`)"
    );
}

/// The mouse wheel zooms the map — `GameManager_ProcessInput`
/// (`game_manager.cpp:6404-6414`): the wheel delta is added to `Gfx_ZoomLevel`,
/// one notch being `mouse_wheel_sensitivity` = 3 (`settings.cpp:109`), clamped to
/// the original 4…64 range (the port's viewport: 8…64). Like every
/// `MAP_VIEW_ZOOM` the change closes the command popup (`:1769`).
#[test]
fn the_mouse_wheel_zooms_the_map() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, id);

    let start = app.viewport().zoom();
    assert_eq!(start, 64, "the default camera is 1:1");

    // One notch down: −3 zoom levels.
    let _ = max_app::handle_session_input(&mut app, max_app::InputEvent::MouseWheel(-1));
    assert_eq!(app.viewport().zoom(), start - 3);
    assert!(
        app.unit_menu().is_none(),
        "a wheel zoom is a `MAP_VIEW_ZOOM` update and closes the popup"
    );

    // One notch up: back to 1:1.
    let _ = max_app::handle_session_input(&mut app, max_app::InputEvent::MouseWheel(1));
    assert_eq!(app.viewport().zoom(), start);

    // The top clamp is 64: further notches up change nothing (and keep the popup
    // state untouched — the oracle does not call `DeinitPopupButtons` when
    // `GameManager_ZoomMainMapView` returns `false`).
    let _ = max_app::handle_session_input(&mut app, max_app::InputEvent::MouseWheel(10));
    assert_eq!(app.viewport().zoom(), 64);

    // The bottom clamp is the viewport minimum (8, the oracle's 4 is not
    // reachable in the port).
    let _ = max_app::handle_session_input(&mut app, max_app::InputEvent::MouseWheel(-100));
    assert_eq!(
        app.viewport().zoom(),
        max_render::viewport::MIN_ZOOM,
        "the wheel respects the viewport zoom range"
    );
}

// ---------------------------------------------------------------------------
// Defects 4/5: the hand over actionable elements, the "no" sign over the rest
// ---------------------------------------------------------------------------

/// Over the command popup: the hand over an enabled item, `CURSOR_UNIT_NO_GO` over
/// a disabled one (`Cursor_GetDefaultWindowCursor`, `cursor.cpp:57-73`; the popup
/// buttons are `CURSOR_HAND` windows вЂ” `popupmenu.cpp:40`).
#[test]
fn the_cursor_is_a_hand_over_enabled_menu_items_and_no_go_over_disabled() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    open_menu(&mut app, id);

    let menu = app.unit_menu().expect("menu").clone();
    let enabled = menu
        .items
        .iter()
        .position(|item| item.enabled)
        .expect("an enabled item exists");
    let disabled = menu.items.iter().position(|item| !item.enabled);

    let point_of = |index: usize| {
        let rect = menu.button_rect(index);

        (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
    };

    let (cursor, _) = session_cursor(&app, Some(point_of(enabled)));
    assert_eq!(cursor, CursorId::Hand, "an enabled item вЂ” the hand");

    if let Some(disabled) = disabled {
        let (cursor, _) = session_cursor(&app, Some(point_of(disabled)));
        assert_eq!(
            cursor,
            CursorId::UnitNoGo,
            "a disabled item вЂ” the forbidden cursor"
        );
    }
}

/// Panel buttons are clickable - the hand; the statistics/log/coordinates areas
/// of the window are not clickable, but they are window areas too, and
/// `Cursor_GetDefaultWindowCursor` (`cursor.cpp:63-73`) gives every window except
/// the map (index 38, `CURSOR_MAP`) and the scroll strips the blue hand. The
/// forbidden cursor stays where the oracle shows it: an inactive popup item
/// (`open_window_cursor`) and an impossible order on the map (`window_cursor`).
#[test]
fn the_cursor_is_a_hand_over_panel_buttons_and_inactive_areas() {
    let Some(mut app) = game_app() else {
        return;
    };

    // `PanelButton::EndTurn` / `Center` / `Minimap2x` вЂ” real buttons of the 1:1 chrome.
    for button in [
        max_app::panels::PanelButton::EndTurn,
        max_app::panels::PanelButton::Center,
        max_app::panels::PanelButton::Minimap2x,
    ] {
        let rect = button.rect();
        let (cursor, _) = session_cursor(
            &app,
            Some((rect.ulx + rect.width / 2, rect.uly + rect.height / 2)),
        );
        assert_eq!(cursor, CursorId::Hand, "{button:?}: a button вЂ” the hand");
    }

    // The statistics display (`STAT_WINDOW`) is not clickable, but it is still a
    // window: `Cursor_GetDefaultWindowCursor` gives it the hand, not the "no" sign.
    let stat = max_render::layout::STAT_WINDOW;
    let (cursor, _) = session_cursor(
        &app,
        Some((stat.ulx + stat.width / 2, stat.uly + stat.height / 2)),
    );
    assert_eq!(
        cursor,
        CursorId::Hand,
        "a non-interactive panel is still a window - the blue hand"
    );

    // Hovering a map cell still gives a map cursor (not the panel one).
    let id = spawn(&mut app, UnitType::Tank);
    let grid = app.state_ref().unit(id).expect("unit").grid;
    let (cursor, _) = session_cursor(&app, Some(screen_point(&app, grid)));
    assert_ne!(
        cursor,
        CursorId::UnitNoGo,
        "over an own unit - not the forbidden cursor"
    );
}

/// The corner portrait (`WINDOW_CORNER_FLIC`) — the hand, not the "no" sign.
///
/// Oracle: `GameManager_ProcessInput` (`game_manager.cpp:6430-6468`) picks the
/// topmost window under the mouse and asks `Cursor_GetDefaultWindowCursor`
/// (`cursor.cpp:63-73`); `WINDOW_CORNER_FLIC` is index 6 of
/// `window_manager.hpp:30-91`, and its entry in `Cursor_DefaultWindowCursorLut` is
/// `CURSOR_HAND`. The window is interactive: its top 14 px is the
/// `Gamemanager_FlicButton` rename strip (`game_manager.cpp:4088-4092`,
/// `:3992-4030`) and a left click below it toggles the FLC playback
/// (`:6637-6642`), so the whole 128×128 window is the hand.
#[test]
fn the_cursor_is_a_hand_over_the_corner_portrait() {
    let Some(app) = game_app() else {
        return;
    };

    // The portrait window exists only in the 1:1 chrome layout, like the panel
    // buttons above.
    assert!(app.chrome_active(), "the 1:1 chrome is loaded");

    let portrait = max_render::layout::CORNER_FLIC;
    let center_x = portrait.ulx + portrait.width / 2;

    // The rename strip (`Gamemanager_FlicButton`, 14 px high) and the animation
    // area below it are rows of the same window.
    for (label, y) in [
        (
            "rename strip",
            portrait.uly + max_app::portrait::NAME_STRIP_HEIGHT / 2,
        ),
        (
            "animation",
            portrait.uly + max_app::portrait::NAME_STRIP_HEIGHT + 20,
        ),
    ] {
        let (cursor, _) = session_cursor(&app, Some((center_x, y)));
        assert_eq!(
            cursor,
            CursorId::Hand,
            "{label}: the portrait window вЂ” the hand"
        );
    }

    // The corners of the C++ rect (10,29)-(137,156): `lrx`/`lry` are inclusive in
    // the oracle, and the port's `PixelRect` covers them (`lrx - 1`/`lry - 1`).
    for (x, y) in [
        (portrait.ulx, portrait.uly),
        (portrait.lrx() - 1, portrait.lry() - 1),
    ] {
        assert_eq!(
            session_cursor(&app, Some((x, y))).0,
            CursorId::Hand,
            "({x},{y}): the portrait window вЂ” the hand"
        );
    }

    // Leaving the portrait keeps the window rule: the statistics display right
    // below it is another window area, and `Cursor_GetDefaultWindowCursor`
    // (`cursor.cpp:63-73`) gives every window except the map the blue hand.
    let stat = max_render::layout::STAT_WINDOW;
    assert_eq!(
        session_cursor(&app, Some((stat.ulx + 5, stat.uly + 5))).0,
        CursorId::Hand,
        "below the portrait — a window area, the hand"
    );
}

/// A complete left click — `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`
/// and `:6705-6964`): the press only arms the rectangle selection, the release in the
/// same cell runs the map action (select / attack / move / activate).
fn lmb(app: &mut App, x: i32, y: i32) {
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseRelease(x, y));
}

// ---------------------------------------------------------------------------
// Shift+click: a plotted route, the unit does not move
// ---------------------------------------------------------------------------

/// The first free land cell `min..=max` cells away from `from` (cardinal lanes
/// first).
fn free_cell_near(app: &App, from: Point, min: i16, max: i16) -> Option<Point> {
    let land = max_core::enums::Surface::LAND.bits();

    for distance in min..=max {
        for (dx, dy) in [
            (distance, 0),
            (-distance, 0),
            (0, distance),
            (0, -distance),
            (distance, distance),
            (-distance, -distance),
        ] {
            let cell = Point::new(from.x + dx, from.y + dy);

            if cell.x < 1 || cell.y < 1 {
                continue;
            }

            if app.state_ref().units_at(cell).is_empty()
                && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
            {
                return Some(cell);
            }
        }
    }

    None
}

/// Shift+click plots the route and the unit stays where it is - the original's
/// `CURSOR_WAY` order (`GameManager_GetUnitActionCursor`, `game_manager.cpp:5989`;
/// the LMB `:6893-6898` sends `ORDER_MOVE` with `ORDER_STATE_MOVE_INIT` instead of
/// `ORDER_STATE_INIT`).
///
/// `UnitsManager_InitUnitPath` (`units_manager.cpp:4787-4801`) requests the path in
/// the `MOVE_INIT` branch and `PathRequest::Finish` (`pathrequest.cpp:193-205`)
/// answers with `RestoreOrders()`: the route stays in `UnitInfo::path` and the unit
/// returns to the order it had - no cell is entered, and the arrows of the plotted
/// route are drawn for the selected unit (`GameManager_RenderScanRangeIndicators`,
/// `:936-951` -> `GroundPath::Draw`, `groundpath.cpp:436-556`, green for this turn,
/// blue for the following ones).
#[test]
fn shift_click_plots_the_route_without_moving_the_unit() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    let start = app.state_ref().unit(id).expect("unit").grid;
    let target = free_cell_near(&app, start, 2, 6).expect("a free land cell on a lane");

    // The cursor over that cell with Shift held is `CURSOR_WAY` (`WAY_PTR`).
    app.set_shift_pressed(true);
    let (cursor, _) = session_cursor(&app, Some(screen_point(&app, target)));
    assert_eq!(
        cursor,
        CursorId::Way,
        "Shift over an accessible cell: CURSOR_WAY"
    );

    let point = screen_point(&app, target);
    lmb(&mut app, point.0, point.1);

    let unit = app.state_ref().unit(id).cloned().expect("unit");
    assert_eq!(unit.orders, UnitOrder::Move, "the plot is a move order");
    assert_eq!(
        unit.state,
        UnitOrderState::MoveInit,
        "`ORDER_STATE_MOVE_INIT` - the planned route of the Shift click"
    );

    app.set_shift_pressed(false);

    // The simulation answers the path request with `RestoreOrders`: the route is
    // kept, the order returns to `AWAIT`, and no cell is entered.
    for _ in 0..30 {
        app.local_update(1.0 / 60.0);
    }

    let unit = app.state_ref().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid, start,
        "Shift+click only plots: the unit must not move"
    );
    assert_eq!(unit.speed, 6, "no movement point is spent");
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "`RestoreOrders` brings the unit back to `AWAIT` (`pathrequest.cpp:193-205`)"
    );
    assert_eq!(
        unit.state,
        UnitOrderState::ExecutingOrder,
        "a stopped order keeps the route"
    );

    let path = unit.path.clone().expect("the plotted route is kept");
    assert!(
        path.remaining_steps() > 0,
        "the plotted route has cells to walk: {path:?}"
    );

    // The plotted route is drawn (`GameManager_RenderScanRangeIndicators`).
    let markers = app.state_ref().path_markers(&unit);
    assert!(
        !markers.is_empty(),
        "the arrows of the plotted route are shown for the selected unit"
    );
    let (_frame, stats) = app.render_frame_with_stats();
    assert!(stats.route_markers >= 1, "the arrows reach the frame");
}

/// The air branch of the same rule: `GameManager_GetWindowCursor`
/// (`game_manager.cpp:4456-4464`) gives `CURSOR_WAY` for an aircraft over a cell
/// without an own unit (a landing pad and ground cover excepted), and `MOVE_INIT`
/// plots the `AirPath` (`Paths_GetAirPath` in `UnitsManager_InitUnitPath`,
/// `units_manager.cpp:4788-4795`) without flying it.
#[test]
fn shift_click_plots_the_route_of_an_aircraft() {
    let Some(mut app) = game_app() else {
        return;
    };

    let grid = free_grid(&app);
    let flags = max_core::access::unit_type_flags(UnitType::AirTransport)
        | max_core::enums::unit_flags::HOVERING;
    let id = app
        .universe_mut()
        .spawn_unit(UnitType::AirTransport, TeamId::RED, grid, flags)
        .expect("aircraft");
    app.viewport_mut().center_on_grid(grid.x, grid.y);
    app.select_unit(Some(id));

    let target = free_cell_near(&app, grid, 2, 6).expect("a free cell");
    app.set_shift_pressed(true);
    let (cursor, _) = session_cursor(&app, Some(screen_point(&app, target)));
    assert_eq!(cursor, CursorId::Way, "Shift over a free cell: CURSOR_WAY");

    let point = screen_point(&app, target);
    lmb(&mut app, point.0, point.1);
    app.set_shift_pressed(false);

    for _ in 0..30 {
        app.local_update(1.0 / 60.0);
    }

    let unit = app.state_ref().unit(id).cloned().expect("unit");
    assert_eq!(unit.grid, grid, "the aircraft stays on its cell");
    assert!(
        matches!(unit.path, Some(UnitPath::Air(_))),
        "the plotted air route is kept: {:?}",
        unit.path
    );
}


/// Without Shift the same click is the ordinary move order (`CURSOR_UNIT_GO` ->
/// `ORDER_STATE_INIT`, `game_manager.cpp:6893-6898`) and the unit starts walking.
#[test]
fn a_plain_click_still_orders_the_move() {
    let Some(mut app) = game_app() else {
        return;
    };

    let id = spawn(&mut app, UnitType::Tank);
    let start = app.state_ref().unit(id).expect("unit").grid;
    let target = free_cell_near(&app, start, 1, 4).expect("a free land cell");

    assert!(!app.shift_pressed());
    let point = screen_point(&app, target);
    lmb(&mut app, point.0, point.1);

    let mut walked = false;
    for _ in 0..120 {
        app.local_update(1.0 / 60.0);

        if app.state_ref().unit(id).map(|unit| unit.grid) != Some(start) {
            walked = true;
            break;
        }
    }

    assert!(walked, "a plain click moves the unit (no route plot)");
}

// ---------------------------------------------------------------------------
// The Attack command accepts an own unit as the target
// ---------------------------------------------------------------------------

/// `targeting_mode` over an own unit - the oracle's attack command does not filter
/// by team:
///
/// * `GameManager_GetWindowCursor` (`game_manager.cpp:4397-4410`) asks
///   `Access_IsValidAttackTarget(selected, team_unit, point)` for the unit under the
///   cursor and returns `CURSOR_ENEMY` - there is no team test;
/// * its LMB (`:6854-6862`) is `GameManager_SetUnitOrder(ORDER_MOVE_TO_ATTACK, ...)`,
///   and `GameManager_SetUnitOrder` (`:4156-4172`) takes the attack-target branch only
///   for a **foreign** unit, so an own target becomes `ORDER_FIRE`/`INIT` at the cell;
/// * the shot resolves the unit standing there by `Access_GetTeamUnit(grid, team,
///   SELECTABLE)` (`UnitInfo::Attack`, `unitinfo.cpp:2711-2743`) - friendly fire.
#[test]
fn the_attack_command_targets_an_own_unit() {
    let Some(mut app) = game_app() else {
        return;
    };

    let attacker = spawn(&mut app, UnitType::Tank);
    let start = app.state_ref().unit(attacker).expect("unit").grid;
    let ally_grid = free_cell_near(&app, start, 1, 4).expect("a free land cell");
    let ally = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            ally_grid,
            max_core::access::unit_type_flags(UnitType::Tank),
        )
        .expect("the own unit is spawned");

    let range = app
        .state_ref()
        .unit(attacker)
        .expect("unit")
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_RANGE);
    assert!(
        app.state_ref().is_within_attack_range(
            app.state_ref().unit(attacker).expect("unit"),
            ally_grid,
            range
        ),
        "the own unit is inside the weapon range: {ally_grid:?}"
    );

    // The Attack item of the command menu (`GameManager_InitPopupButtons`).
    open_menu(&mut app, attacker);
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Attack))
        .expect("the attack item");
    let rect = app.unit_menu().expect("menu").button_rect(index);
    lmb(
        &mut app,
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    );
    assert!(app.hud().targeting_mode, "the attack mode is armed");

    // The cursor over the own unit is the attack cursor, not the "friend" one.
    let (cursor, _) = session_cursor(&app, Some(screen_point(&app, ally_grid)));
    assert_eq!(
        cursor,
        CursorId::Enemy,
        "an own unit in range is a valid attack target (`access.cpp:1968-1993`: type only)"
    );

    // The click is `ORDER_FIRE` at the cell.
    let point = screen_point(&app, ally_grid);
    lmb(&mut app, point.0, point.1);

    let unit = app.state_ref().unit(attacker).cloned().expect("unit");
    assert_eq!(
        unit.orders,
        UnitOrder::Fire,
        "a friendly target gets the area shot of `GameManager_SetUnitOrder`"
    );
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(
        app.state_ref().order_data(attacker).fire_on,
        ally_grid,
        "the shot is aimed at the own unit's cell"
    );
    assert_eq!(ally, app.state_ref().units_at(ally_grid)[0]);
}
