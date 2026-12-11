//! QoL double click on the map: the repeated click on an already selected unit
//! opens the type's screen directly — `BuildMenu` for a builder/factory,
//! `RepairShopMenu` for a container/transport, `AllocMenu` for a mine.
//!
//! The oracle mapping is the command-menu item of hotkey `1`:
//! `UnitsManager_Popup_OnClick_Build` (`units_manager.cpp:816-831`),
//! `UnitsManager_Popup_OnClick_Activate` (`:997-1009`) and
//! `UnitsManager_Popup_OnClick_PowerOnAllocate` (`:1035-1046`); the click trigger
//! is `GameManager_ClickUnit` (`game_manager.cpp:6265-6290`).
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

/// Selects the unit with the first click, then repeats the click — the QoL
/// double click (no timer: `GameManager_ClickUnit`, `unit1 == unit2`).
fn double_click(app: &mut App, id: UnitId) {
    app.close_unit_menu();
    app.hud_mut().select(None);

    let grid = app.state_ref().unit(id).expect("unit").grid;
    let point = screen_point(app, grid);

    let _ = click(app, point);
    assert_eq!(app.hud().selected, Some(id), "the first click selects");
    assert!(app.unit_menu().is_none(), "the first click opens no menu");

    let _ = click(app, point);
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
