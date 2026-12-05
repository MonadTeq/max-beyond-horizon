//! Leaving the cargo (load/unload) screen returns the camera to the transport
//! (owner decision 2026-12-01).
//!
//! Oracle: the C++ port does **not** move the camera when `TransferMenu` closes.
//! `TransferMenu::Run` (`origins/max-cpp-port/src/transfermenu.cpp:289-303`) only ends the
//! modal loop, and `~TransferMenu` calls `GameManager_EnableMainMenu(SelectedUnit)`
//! → `GameManager_MenuUnitSelect` (`game_manager.cpp:5242-5277`, `:7141`), which
//! re-enables the buttons and resets `cursor`/`enter_mode`; neither touches
//! `GameManager_MapViewCenter`. C++ centres the map view only on explicit requests —
//! `GameManager_SelectNextUnit` for a unit outside the map window (`:1556-1558`),
//! `UnitInfo::FollowUnit` (`unitinfo.cpp:3600-3602`), the minimap/report screens. The
//! centring is a port addition by the owner's specification (the same hook the build
//! menu got in `ba20fb9e`), and it is presentation only: the camera is not part of
//! the match state, so the snapshot and the CRC do not change.
//!
//! The window keeps one unit id for both transfer directions
//! ([`max_app::transfermenu::TransferMenu::unit`], the C++ `source_unit`,
//! `transfermenu.cpp:148-166`): a negative bar value loads the transport from the
//! target, a positive one unloads it, and both closing paths focus the same unit. The
//! tests below cover every closing path of the public API — `Done` in both
//! directions, `Cancel`, `Esc`, the right click and `App::cancel_transfer`/
//! `App::confirm_transfer` without an open screen.

use max_app::transfermenu::{TransferMenu, CANCEL_RECT, DONE_RECT};
use max_app::{handle_session_input, App, AppConfig, InputEvent, Key};
use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::unit_values::ATTRIB_STORAGE;
use max_render::buffer::PixelRect;
use max_render::layout::MAIN_MAP;

/// World-pixel centre of a cell — the same value [`max_render::viewport::Viewport::center_on_grid`]
/// stores (`grid * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2`).
fn cell_center(grid: Point) -> (i32, i32) {
    (i32::from(grid.x) * 64 + 32, i32::from(grid.y) * 64 + 32)
}

fn app_with_team() -> App {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    app.universe_mut().set_player_team(TeamId::RED);
    app
}

/// Spawns a unit with a known cargo stock and capacity (`ATTRIB_STORAGE`), detached
/// from any complex so the screen shows exactly these numbers (the base values of a
/// data-free `App` are zero otherwise).
fn spawn(app: &mut App, unit_type: UnitType, grid: Point, storage: i16, capacity: i32) -> UnitId {
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, 0)
        .expect("the unit is spawned");

    let unit = app.universe_mut().unit_mut(id).expect("the spawned unit");
    unit.storage = storage;
    unit.complex = None;
    unit.base_values.set_attribute(ATTRIB_STORAGE, capacity);

    id
}

/// The camera is parked away from the transport before the screen opens, so a
/// regression that leaves it in place fails the assertion instead of passing by luck.
fn park_camera(app: &mut App) {
    app.viewport_mut().center_on_grid(40, 40);
    assert_ne!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the parked camera must differ from the transport's cell"
    );
}

/// Centre of a window control in the 640×480 frame — the point the player clicks.
fn button_point(rect: PixelRect) -> (i32, i32) {
    let window = TransferMenu::layout(MAIN_MAP);

    (
        window.ulx + rect.ulx + rect.width / 2,
        window.uly + rect.uly + rect.height / 2,
    )
}

/// A press arms the GNW button, the release over it runs the action
/// (`button.c:670-760`), like the other modal screens.
fn click(app: &mut App, point: (i32, i32)) {
    let _ = handle_session_input(app, InputEvent::MouseClick(point.0, point.1));
    let _ = handle_session_input(app, InputEvent::MouseRelease(point.0, point.1));
}

fn key(app: &mut App, key: Key) {
    let _ = handle_session_input(app, InputEvent::Key(key));
}

/// A transport (supply truck, `CARGO_TYPE_RAW`) and the storage it is loaded from.
fn transport_and_storage(
    app: &mut App,
    truck_storage: i16,
    storage_stock: i16,
) -> (UnitId, UnitId) {
    let truck = spawn(
        app,
        UnitType::SupplyTruck,
        Point::new(10, 10),
        truck_storage,
        40,
    );
    let storage = spawn(
        app,
        UnitType::MaterialStorage,
        Point::new(20, 20),
        storage_stock,
        100,
    );

    (truck, storage)
}

/// `Done` with a negative amount loads the transport from the target; the camera
/// returns to the transport, not to the storage the player pointed at.
#[test]
fn done_on_a_load_returns_the_camera_to_the_transport() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 0, 12);

    park_camera(&mut app);
    assert!(
        app.open_transfer_menu(truck, storage),
        "the truck opens the cargo screen"
    );
    assert_eq!(
        app.transfer_menu().expect("menu").unit,
        truck,
        "the transport is the source"
    );

    // Opening the screen does not move the camera (no oracle path does).
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(40, 40)),
        "opening the screen does not move the camera"
    );

    // A negative value moves the cargo from the storage into the transport (a load).
    assert!(app.transfer_set_amount(-4));
    assert_eq!(app.transfer_menu().expect("menu").amount, -4);

    click(&mut app, button_point(DONE_RECT));
    assert!(app.transfer_menu().is_none(), "Done closes the screen");
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the transport after a load"
    );
}

/// `Done` with a positive amount unloads the transport into the target; the camera
/// still returns to the transport.
#[test]
fn done_on_an_unload_returns_the_camera_to_the_transport() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 10, 0);

    park_camera(&mut app);
    assert!(
        app.open_transfer_menu(truck, storage),
        "the truck opens the cargo screen"
    );

    // The default value fills the target (`give_max`): the transport is unloaded.
    assert!(
        app.transfer_menu().expect("menu").amount > 0,
        "the default amount unloads the transport"
    );

    key(&mut app, Key::Enter);
    assert!(
        app.transfer_menu().is_none(),
        "Enter/Done closes the screen"
    );
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the transport after an unload"
    );
}

/// `Cancel` (the button) closes the screen without an order and returns the camera.
#[test]
fn the_cancel_button_returns_the_camera_to_the_transport() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 10, 0);

    park_camera(&mut app);
    assert!(app.open_transfer_menu(truck, storage));

    click(&mut app, button_point(CANCEL_RECT));
    assert!(app.transfer_menu().is_none(), "Cancel closes the screen");
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the transport after Cancel"
    );
}

/// `Esc` (`TransferMenu::ProcessKey`) closes the screen without an order.
#[test]
fn esc_returns_the_camera_to_the_transport() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 10, 0);

    park_camera(&mut app);
    assert!(app.open_transfer_menu(truck, storage));

    key(&mut app, Key::Escape);
    assert!(app.transfer_menu().is_none(), "Esc closes the screen");
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the transport after Esc"
    );
}

/// The right click closes the screen like `Esc` (a port addition, the same as the
/// `BuildMenu` right click) and returns the camera to the transport.
#[test]
fn a_right_click_returns_the_camera_to_the_transport() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 10, 0);

    park_camera(&mut app);
    assert!(app.open_transfer_menu(truck, storage));

    let window = TransferMenu::layout(MAIN_MAP);
    let _ = handle_session_input(
        &mut app,
        InputEvent::RightClick(
            window.ulx + window.width / 2,
            window.uly + window.height / 2,
        ),
    );

    assert!(
        app.transfer_menu().is_none(),
        "the right click closes the screen"
    );
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the transport after a right click"
    );
}

/// A closing call without an open screen must not move the camera.
#[test]
fn a_close_without_an_open_screen_keeps_the_camera() {
    let mut app = app_with_team();
    let (truck, storage) = transport_and_storage(&mut app, 10, 0);
    assert_ne!(truck, storage);

    park_camera(&mut app);

    assert!(app.cancel_transfer().is_none(), "no screen to cancel");
    assert!(app.confirm_transfer().is_none(), "no screen to confirm");

    // The input path with no screen must not move the camera either.
    let window = TransferMenu::layout(MAIN_MAP);
    let _ = handle_session_input(
        &mut app,
        InputEvent::RightClick(
            window.ulx + window.width / 2,
            window.uly + window.height / 2,
        ),
    );

    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(40, 40)),
        "no screen — no camera move"
    );
}
