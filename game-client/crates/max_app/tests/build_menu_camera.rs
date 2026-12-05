//! Leaving the construction screen returns the camera to the builder or the
//! production building (owner decision 2026-12-01).
//!
//! Oracle: the C++ port does **not** move the camera when `BuildMenu` closes.
//! `AbstractBuildMenu::Run` (`origins/max-cpp-port/src/buildmenu.cpp:796-819`) ends the
//! modal loop and calls `GameManager_EnableMainMenu(unit)`, which re-enables the
//! buttons and selects the unit (`game_manager.cpp:5242-5277`, `:7141`); neither
//! touches `GameManager_MapViewCenter`. C++ centres the map view only on explicit
//! requests — `GameManager_SelectNextUnit` for a unit outside the map window
//! (`:1556-1558`), `UnitInfo::FollowUnit` (`unitinfo.cpp:3600-3602`), the
//! minimap/report screens. The centring is a port addition by the owner's
//! specification, and it is presentation only: the camera is not part of the match
//! state, so the snapshot and the CRC do not change.
//!
//! Both screen modes keep the same unit id in [`max_app::BuildMenu::unit`]
//! (`BuildMenu_Menu` picks `FactoryBuildMenu` for `STATIONARY` and
//! `MobileBuildMenu` otherwise, `buildmenu.cpp:669-686`), so the tests below cover
//! a mobile builder and each production building class (vehicle plants = garages,
//! air plant = hangar, training hall = barracks) through the same hook, on every
//! closing path of the public API: Esc in the modal screen, `App::close_build_menu`,
//! a factory queue order (`Done`) and a mobile builder's site selection (`Done`).

use max_app::{handle_session_input, App, AppConfig, InputEvent, Key, SessionChannel, Transition};
use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::unit::UnitId;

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

fn spawn(app: &mut App, unit_type: UnitType, grid: Point) -> UnitId {
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, 0)
        .expect("the unit is spawned");
    app.hud_mut().select(Some(id));
    id
}

/// The camera is parked away from the unit before the screen opens, so a regression
/// that leaves it in place fails the assertion instead of passing by luck.
fn park_camera(app: &mut App) {
    app.viewport_mut().center_on_grid(40, 40);
    assert_ne!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the parked camera must differ from the target cell"
    );
}

/// `Esc` in the modal screen (`AbstractBuildMenu::Run` → `Cancel`).
#[test]
fn esc_returns_the_camera_to_the_mobile_builder() {
    let mut app = app_with_team();
    let builder = spawn(&mut app, UnitType::Constructor, Point::new(10, 10));
    assert_eq!(builder, app.hud().selected.expect("selected"));

    park_camera(&mut app);
    assert!(
        app.open_build_menu(),
        "the constructor has something to build"
    );

    // Opening the screen does not move the camera (no oracle path does).
    assert_eq!(app.viewport().center(), cell_center(Point::new(40, 40)));

    assert_eq!(
        handle_session_input(&mut app, InputEvent::Key(Key::Escape)),
        Transition::None
    );
    assert!(app.build_menu().is_none(), "Esc closes the screen");
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the builder after the screen closes"
    );
}

/// `Cancel`/right click path ([`App::close_build_menu`]) — the same focus.
#[test]
fn the_explicit_close_returns_the_camera_to_the_builder() {
    let mut app = app_with_team();
    spawn(&mut app, UnitType::Constructor, Point::new(10, 10));

    park_camera(&mut app);
    assert!(app.open_build_menu());
    app.close_build_menu();

    assert!(app.build_menu().is_none());
    assert_eq!(app.viewport().center(), cell_center(Point::new(10, 10)));
}

/// A closing call without an open screen must not move the camera.
#[test]
fn a_close_without_an_open_screen_keeps_the_camera() {
    let mut app = app_with_team();
    spawn(&mut app, UnitType::Constructor, Point::new(10, 10));

    park_camera(&mut app);
    app.close_build_menu();

    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(40, 40)),
        "no screen — no camera move"
    );
}

/// Every production building class: garage (vehicle plants), hangar (air plant) and
/// barracks (training hall). The factory screen must return the camera to the
/// building and not to some other unit.
#[test]
fn esc_returns_the_camera_to_the_production_building() {
    for (unit_type, grid) in [
        (UnitType::LightVehiclePlant, Point::new(12, 12)),
        (UnitType::HeavyVehiclePlant, Point::new(20, 20)),
        (UnitType::AirUnitsPlant, Point::new(30, 30)),
        (UnitType::TrainingHall, Point::new(40, 40)),
    ] {
        let mut app = app_with_team();
        spawn(&mut app, unit_type, grid);
        assert!(
            app.open_build_menu(),
            "{unit_type:?} opens its factory screen"
        );
        assert!(
            app.build_menu().expect("menu").factory,
            "{unit_type:?} is the stationary (factory) mode"
        );

        app.viewport_mut().center_on_grid(2, 2);
        handle_session_input(&mut app, InputEvent::Key(Key::Escape));

        assert!(
            app.build_menu().is_none(),
            "{unit_type:?}: Esc closes the screen"
        );
        assert_eq!(
            app.viewport().center(),
            cell_center(grid),
            "{unit_type:?}: the camera centres on the production building"
        );
    }
}

/// `Done` on a factory queue — the order closes the screen through the commit path
/// (`AbstractBuildMenu::Build` → `event_click_cancel`), not through `Esc`.
#[test]
fn a_factory_order_returns_the_camera_to_the_factory() {
    let mut app = app_with_team();
    spawn(&mut app, UnitType::TrainingHall, Point::new(30, 30));

    assert!(app.open_build_menu());
    assert!(app.build_menu_add(), "the selected type goes to the queue");

    app.viewport_mut().center_on_grid(2, 2);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("the order is reported");

    assert!(
        app.build_menu().is_none(),
        "the order closes the screen ({line})"
    );
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(30, 30)),
        "the camera centres on the factory that took the order"
    );
}

/// `Done` on a mobile builder for a 1×1 build: the order goes straight away (no
/// site selection), and the camera returns to the builder.
#[test]
fn a_mobile_build_order_returns_the_camera_to_the_builder() {
    let mut app = app_with_team();
    spawn(&mut app, UnitType::Engineer, Point::new(10, 10));

    assert!(app.open_build_menu());
    assert!(app.build_menu_select(0), "the first 1×1 type is selected");

    app.viewport_mut().center_on_grid(2, 2);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("the order is reported");

    assert!(
        app.build_menu().is_none(),
        "a 1×1 order closes the screen immediately ({line})"
    );
    assert!(
        app.build_site().is_none(),
        "no site selection for a 1×1 build"
    );
    assert_eq!(
        app.viewport().center(),
        cell_center(Point::new(10, 10)),
        "the camera centres on the mobile builder"
    );
}
