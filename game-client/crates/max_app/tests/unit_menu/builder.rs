//! Builder-side command menu: the `Build` item opens `BuildMenu`, and `stop`
//! cancels the construction and restores `Build` (the C++ order-processor
//! chain `CancelBuilding` → tape positioning → `RestoreOrders`).
//!
//! The shared helpers and the `original_data` guard live in the parent
//! `unit_menu` integration test.

use super::*;

/// A RED unit in a cell with a free 2×2 around it (for a building order:
/// the site is bound to the builder, `UnitsManager_IssueBuildOrder`).
fn spawn_with_free_2x2(app: &mut App, unit_type: UnitType) -> UnitId {
    let land = max_core::enums::Surface::LAND.bits();
    let free = |app: &App, cell: Point| {
        app.state_ref().units_at(cell).is_empty()
            && app.state_ref().map().surface_at(cell.x, cell.y).bits() & land != 0
    };
    let mut spot = Point::new(30, 30);

    'search: for radius in 1..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);
                let clear =
                    (0..2).all(|y| (0..2).all(|x| free(app, Point::new(grid.x + x, grid.y + y))));

                if clear {
                    spot = grid;
                    break 'search;
                }
            }
        }
    }

    let flags = max_core::access::unit_type_flags(unit_type);
    let id = app
        .universe_mut()
        .spawn_unit(unit_type, TeamId::RED, spot, flags)
        .expect("юнит появился");
    // A real landing gives the builder raw material (`DEFAULT_MISSION_LOADOUT`, 40):
    // at 1× the site selection opens only when the whole cost is on hand
    // (`buildmenu.cpp:903-906`).
    app.universe_mut()
        .unit_mut(id)
        .expect("юнит появился")
        .storage = 40;

    app.viewport_mut().center_on_grid(spot.x, spot.y);
    id
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn build_item_opens_build_menu() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let builder = spawn(&mut app, UnitType::Constructor);
    // The double click now opens `BuildMenu` directly, so the popup is opened
    // through its API here.
    app.hud_mut().select(Some(builder));
    assert!(app.open_unit_menu(), "меню строителя открывается");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .expect("Build в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));

    assert!(app.unit_menu().is_none(), "меню закрылось");
    assert!(app.build_menu().is_some(), "Build открыл BuildMenu");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn builder_stop_cancels_the_build_and_build_returns() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect(concat!("test fixture is missing: ", stringify!(game_app())));

    let builder = spawn_with_free_2x2(&mut app, UnitType::Constructor);

    // Building order: command menu → Build → `BuildMenu` → Done (like a player).
    app.hud_mut().select(Some(builder));
    assert!(app.open_unit_menu(), "меню строителя открывается");
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .expect("Build в меню");
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));
    assert!(app.build_menu().is_some(), "BuildMenu открылся");

    let ordered = app.build_menu_select(0)
        && app
            .commit_build_menu(max_app::SessionChannel::Local)
            .is_some();
    assert!(ordered, "заказ постройки применён");
    // A building for a mobile builder (`MobileBuildMenu::Build`): `Done` freezes
    // the builder with `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` and opens the site
    // selection; the site cell goes with the confirmation (`GameManager_PathBuild`).
    assert!(
        app.build_site().is_some(),
        "после Done открыт режим выбора места"
    );
    assert!(
        app.confirm_build_site(max_app::SessionChannel::Local)
            .is_some(),
        "клетка строителя подтверждена"
    );
    app.flush_orders();
    assert_eq!(
        app.state_ref().unit(builder).expect("строитель").orders,
        UnitOrder::Build,
        "строитель в приказе Build"
    );

    // During construction the menu has only `stop` (like C++).
    open_menu(&mut app, builder);
    assert!(
        app.unit_menu()
            .and_then(|menu| menu.index_of(ItemId::Build))
            .is_none(),
        "во время стройки пункт Build заменён на stop"
    );
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::StopBuild))
        .expect("stop во время стройки");
    assert!(
        app.unit_menu().expect("меню").items[index].enabled,
        "stop включён — иначе строитель навсегда остаётся без действий"
    );
    // The repeated click that opened the menu drew the builder status message.
    let hint = app.hud().hint.clone().unwrap_or_default();
    assert!(
        hint.contains("Currently building:"),
        "перед stop показана подсказка о стройке: {hint:?}"
    );
    let rect = app.unit_menu().expect("меню").button_rect(index);
    let _ = click(&mut app, (rect.ulx + 1, rect.uly + 1));
    app.flush_orders();
    // `GameManager_SelectBuildSite` clears the message box before it starts the
    // cancel, so the hint does not survive the click.
    assert!(
        app.hud().hint.is_none(),
        "stop: подсказка о стройке снята вместе с площадкой, осталось {:?}",
        app.hud().hint
    );
    // `CancelBuilding` is executed by the order processor on the next tick
    // (`UnitsManager_ProcessOrderBuild` → `ORDER_STATE_BUILD_CANCEL`). The CONSTRCT
    // branch (`unitinfo.cpp:4280-4286`) starts the tape drive-back first.
    app.tick();
    {
        let unit = app.state_ref().unit(builder).expect("строитель");
        assert_eq!(
            (unit.orders, unit.state),
            (
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningDeinit
            ),
            "CancelBuilding → ORDER_AWAIT_TAPE_POSITIONING/DEINIT"
        );
    }

    // DEINIT → LEAVE (4 × 8 px) → RestoreOrders.
    for _ in 0..10 {
        if app.state_ref().unit(builder).expect("строитель").orders == UnitOrder::Await {
            break;
        }
        app.tick();
    }

    let unit = app.state_ref().unit(builder).expect("строитель");
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "CancelBuilding вернул строителя в Await после съезда"
    );
    assert!(unit.build_list.is_empty(), "очередь постройки очищена");
    assert_eq!(unit.build_time, 0, "срок постройки сброшен");
    assert!(
        app.hud().hint.is_none(),
        "после съезда (DEINIT/LEAVE) подсказки о стройке нет"
    );

    // The builder can build again: `Build` returned to the menu and is enabled.
    // The popup is opened through its API — a double click would open
    // `BuildMenu` directly (`App::open_double_click_menu`).
    app.hud_mut().select(Some(builder));
    assert!(app.open_unit_menu(), "меню строителя открывается");
    let build = app
        .unit_menu()
        .and_then(|menu| menu.index_of(ItemId::Build))
        .map(|index| app.unit_menu().expect("меню").items[index].clone())
        .expect("Build снова в меню");
    assert!(build.enabled, "Build снова включён");
}
