//! QoL double click on the map: a **real** double click on an own unit (two left
//! presses at the same place no more than 500 ms apart) opens the type's screen
//! directly — `BuildMenu` for a builder/factory, `RepairShopMenu` for a
//! container/transport, `AllocMenu` for a mine.
//!
//! The oracle mapping is the command-menu item of hotkey `1`:
//! `UnitsManager_Popup_OnClick_Build` (`units_manager.cpp:816-831`),
//! `UnitsManager_Popup_OnClick_Activate` (`:997-1009`) and
//! `UnitsManager_Popup_OnClick_PowerOnAllocate` (`:1035-1046`); the trigger is
//! `GameManager_ClickUnit` (`game_manager.cpp:6265-6290`) reached by the second
//! press of the pair.
//!
//! The window layer reports the pair as an [`InputEvent::MouseDoubleClick`] marker
//! right before the second press (`SDL_MouseButtonEvent::clicks >= 2` with
//! `SDL_HINT_MOUSE_DOUBLE_CLICK_TIME` = 500 ms, or the 500 ms fallback detector);
//! the tests reproduce that stream with [`double_click_press`]. A plain repeated
//! click — a second press after the window — keeps the oracle's command menu.
//!
//! The shared helpers and the `original_data` guard live in the parent
//! `unit_menu` integration test.

use super::*;

/// The screen the double click must open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Build,
    Repair,
    Allocate,
}

/// The second press of a real double click: the window layer's marker, then the
/// press/release pair (the marker always arrives **before** the press it belongs
/// to).
fn double_click_press(app: &mut App, point: (i32, i32)) -> Transition {
    let _ = handle_session_input(app, InputEvent::MouseDoubleClick(point.0, point.1));

    click(app, point)
}

/// Selects the unit with the first click, then makes a real double click on it —
/// two presses at the same place inside the 500 ms window.
fn double_click(app: &mut App, id: UnitId) {
    app.close_unit_menu();
    app.hud_mut().select(None);

    let grid = app.state_ref().unit(id).expect("unit").grid;
    let point = screen_point(app, grid);

    let _ = click(app, point);
    assert_eq!(app.hud().selected, Some(id), "the first click selects");
    assert!(app.unit_menu().is_none(), "the first click opens no menu");

    let _ = double_click_press(app, point);
}

fn assert_screen(app: &App, id: UnitId, screen: Screen) {
    assert!(app.unit_menu().is_none(), "the command menu is skipped");

    match screen {
        Screen::Build => {
            let menu = app.build_menu().expect("BuildMenu is open");
            assert_eq!(menu.unit, id, "the BuildMenu belongs to the clicked unit");
        }
        Screen::Repair => {
            let menu = app.repair_shop().expect("RepairShopMenu is open");
            assert_eq!(menu.shop, id, "the shop is the clicked container");
        }
        Screen::Allocate => {
            let menu = app.alloc_menu().expect("AllocMenu is open");
            assert_eq!(menu.unit, id, "the dialog belongs to the clicked mine");
        }
    }
}

/// RED mine of the started match (the only one at the start).
fn mining_station(app: &App) -> UnitId {
    app.state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            app.state_ref().unit(*id).is_some_and(|unit| {
                unit.team == TeamId::RED && unit.unit_type == UnitType::MiningStation
            })
        })
        .expect("the RED mine exists at the start")
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_opens_build_menu_for_builders_and_factories() {
    if original_data::original_data_missing() {
        return;
    }

    for unit_type in [
        UnitType::Engineer,
        UnitType::Constructor,
        UnitType::LightVehiclePlant,
        UnitType::HeavyVehiclePlant,
        UnitType::AirUnitsPlant,
        UnitType::Shipyard,
        UnitType::TrainingHall,
    ] {
        let mut app =
            game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
        let id = spawn(&mut app, unit_type);

        double_click(&mut app, id);
        assert_screen(&app, id, Screen::Build);
        assert!(
            !app.build_menu().expect("BuildMenu").unit_types.is_empty(),
            "{unit_type:?}: the list is built"
        );
    }
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_opens_repair_shop_for_containers_and_transports() {
    if original_data::original_data_missing() {
        return;
    }

    for unit_type in [
        UnitType::Hangar,
        UnitType::Dock,
        UnitType::Depot,
        UnitType::Barracks,
        UnitType::AirTransport,
        UnitType::SeaTransport,
        UnitType::ArmouredPersonnelCarrier,
    ] {
        let mut app =
            game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
        let id = spawn(&mut app, unit_type);

        double_click(&mut app, id);
        assert_screen(&app, id, Screen::Repair);
    }
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_opens_allocate_for_a_mining_station() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let id = mining_station(&app);

    double_click(&mut app, id);
    assert_screen(&app, id, Screen::Allocate);
}

/// A tank has no `Build`/`activate`/`allocate` item, so the oracle's command
/// menu stays.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_keeps_the_command_menu_for_a_tank() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let tank = spawn(&mut app, UnitType::Tank);
    double_click(&mut app, tank);
    assert_eq!(
        app.unit_menu().map(|menu| menu.unit),
        Some(tank),
        "the tank opens the command menu"
    );
    assert!(app.build_menu().is_none());
}

/// A powered-off mine: `UnitsManager_Popup_InitMiningStation`
/// (`units_manager.cpp:1048-1058`) registers `start`, not `allocate`, so the
/// double click keeps the command menu.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_keeps_the_command_menu_for_a_powered_off_mine() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let mine = mining_station(&app);
    app.universe_mut().unit_mut(mine).expect("mine").orders = UnitOrder::PowerOff;

    double_click(&mut app, mine);
    assert_eq!(
        app.unit_menu().map(|menu| menu.unit),
        Some(mine),
        "the powered-off mine opens the command menu"
    );
    assert!(
        app.unit_menu()
            .and_then(|menu| menu.index_of(ItemId::Allocate))
            .is_none(),
        "no allocate item while the mine is off"
    );
    assert!(app.alloc_menu().is_none());
}

/// A builder in `ORDER_BUILD` registers `stop`, not `Build`
/// (`UnitsManager_Popup_InitBuilders`, `units_manager.cpp:716-726`): the double
/// click must keep the command menu so the construction can be cancelled.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_keeps_the_command_menu_for_a_building_builder() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let builder = spawn(&mut app, UnitType::Constructor);
    {
        let unit = app.universe_mut().unit_mut(builder).expect("builder");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
    }

    double_click(&mut app, builder);
    assert_eq!(
        app.unit_menu().map(|menu| menu.unit),
        Some(builder),
        "the building builder opens the command menu"
    );
    assert!(
        app.unit_menu()
            .and_then(|menu| menu.index_of(ItemId::StopBuild))
            .is_some(),
        "the stop item is available"
    );
    assert!(app.build_menu().is_none());
}

/// The owner's timing rule: a second press **after** the 500 ms window is a new
/// click, not a double click. It must keep the oracle's command menu and never
/// open the type's screen directly — the reported defect was that a click a second
/// later still opened the QoL screen.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_slow_repeat_click_keeps_the_command_menu() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let builder = spawn(&mut app, UnitType::Constructor);
    let grid = app.state_ref().unit(builder).expect("builder").grid;
    let point = screen_point(&app, grid);

    // Two separate clicks: the window layer sends no double-click marker for a
    // press past the 500 ms window (only a fresh pair gets one).
    let _ = click(&mut app, point);
    assert_eq!(app.hud().selected, Some(builder), "the first click selects");
    let _ = click(&mut app, point);

    assert!(
        app.build_menu().is_none(),
        "a second press after the window must not open BuildMenu"
    );
    assert_eq!(
        app.unit_menu().map(|menu| menu.unit),
        Some(builder),
        "the oracle's command menu stays the slow-repeat path"
    );
}

/// A double click on an **already selected** unit: the first press opens the
/// command menu (C++ `GameManager_ClickUnit`), the second press of the pair
/// replaces it with the direct screen (`App::open_double_click_menu`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_double_click_on_an_already_selected_unit_opens_the_direct_screen() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let builder = spawn(&mut app, UnitType::Constructor);
    let grid = app.state_ref().unit(builder).expect("builder").grid;
    let point = screen_point(&app, grid);

    let _ = click(&mut app, point);
    assert_eq!(app.hud().selected, Some(builder), "the first click selects");

    // The first press of the pair — a plain click on the selected unit opens the
    // oracle's command menu.
    let _ = click(&mut app, point);
    assert!(
        app.unit_menu().is_some(),
        "the first press of the pair opens the command menu"
    );

    // The second press is the real double click: the marker arrives before it, so
    // the command menu is replaced by `BuildMenu` instead of cycling the stack.
    let _ = double_click_press(&mut app, point);

    assert!(app.unit_menu().is_none(), "the command menu is replaced");
    assert_eq!(
        app.build_menu().map(|menu| menu.unit),
        Some(builder),
        "the double click opens BuildMenu"
    );
}

/// A builder that has completed a construction and is still releasing the site
/// must not reopen the build selection. The exit runs as `Activate`/`InTransition`
/// (Constructor/Engineer) and then as `Move` after `ActivateEngineer`; the finished
/// building still points at the builder until it unfolds.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn double_click_on_a_builder_leaving_its_site_keeps_the_build_menu_closed() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));
    let builder = spawn(&mut app, UnitType::Engineer);
    let building = spawn(&mut app, UnitType::PowerGenerator);

    for (orders, state, parent) in [
        (
            UnitOrder::Activate,
            UnitOrderState::InTransition,
            Some(building),
        ),
        (UnitOrder::Move, UnitOrderState::Init, None),
    ] {
        {
            let unit = app.universe_mut().unit_mut(builder).expect("builder");
            unit.orders = orders;
            unit.state = state;
            unit.parent_unit = parent;
            unit.build_list.clear();
            unit.build_time = 0;
        }
        {
            let unit = app.universe_mut().unit_mut(building).expect("building");
            unit.orders = UnitOrder::Idle;
            unit.state = UnitOrderState::BuildingReady;
            unit.parent_unit = Some(builder);
        }

        double_click(&mut app, builder);

        assert!(
            app.build_menu().is_none(),
            "{orders:?}/{state:?}: the finished builder must not open BuildMenu"
        );
        assert!(
            app.unit_menu().is_none(),
            "{orders:?}/{state:?}: the finished builder offers no command menu"
        );
    }
}
