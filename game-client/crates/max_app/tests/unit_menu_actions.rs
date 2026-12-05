//! Unit menu items B1, sounds D1 and pause D3 — integration checks.
//!
//! Oracle — `origins/max-cpp-port`: `units_manager.cpp` (`Popup_OnClick_*`),
//! `game_manager.cpp` (`ProcessMouse`, `SetUnitOrder`, `StealUnit`,
//! `DisableUnit`, `PlayUnitStatusVoice`), `repairshopmenu.cpp` (activate),
//! `menu.cpp`/`dialogmenu.cpp` (pause).
//!
//! All checks go through the public `max_app::App`/`max_core` API, i.e.
//! the same path as player input.

#[path = "support/original_data.rs"]
mod original_data;

use max_app::sfx::{self, Sfx};
use max_app::ui::{handle_session_input, InputEvent, Key, Transition};
use max_app::{App, AppConfig, LocalSetup};
use max_core::enums::{PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::events::ApplyOutcome;
use max_core::geo::{PathStep, Point};
use max_core::team::TeamId;
use max_core::unit::{GroundPath, UnitId, UnitPath};
use max_core::universe::StateRef;

fn local_app() -> (App, TeamId) {
    let mut app = App::new(AppConfig::default());
    let setup = LocalSetup::default();

    if app.start_local_game(&setup).is_err() {
        panic!("local match cannot be set up without the map data (origins/max-original/)");
    }

    let team = app.player_team();

    (app, team)
}

/// The same local match in `Simultaneous Moves` — the only mode that registers the
/// `Manual` item (`UnitsManager_Popup_InitCommons`, `units_manager.cpp:544-548`).
fn simultaneous_moves_app() -> (App, TeamId) {
    let mut app = App::new(AppConfig::default());
    let mut setup = LocalSetup::default();
    setup.play_mode = PlayMode::SimultaneousMoves;

    if app.start_local_game(&setup).is_err() {
        panic!("local match cannot be set up without the map data (origins/max-original/)");
    }

    let team = app.player_team();

    (app, team)
}

/// A free cell near the map center.
fn free_point(app: &App, near: Point) -> Point {
    for radius in 0..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let point = Point::new(near.x + dx, near.y + dy);

                if app.state_ref().map().index(point.x, point.y).is_some()
                    && app.state_ref().units_at(point).is_empty()
                {
                    return point;
                }
            }
        }
    }

    near
}

fn spawn(app: &mut App, unit_type: UnitType, team: TeamId, near: Point) -> Option<UnitId> {
    let flags = max_core::access::unit_type_flags(unit_type);
    let point = free_point(app, near);

    app.universe_mut().spawn_unit(unit_type, team, point, flags)
}

/// `attack` — the `targeting_mode` toggle (`UnitsManager_Popup_OnClick_TargetingMode`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn attack_item_toggles_targeting_mode() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let tank = spawn(&mut app, UnitType::Tank, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::Tank, team, center))
    ));

    app.hud_mut().select(Some(tank));
    assert!(app.open_unit_menu(), "меню танка открывается");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Attack))
        .expect("пункт attack");

    assert!(!app.hud().targeting_mode);
    app.activate_unit_menu_item(index);
    assert!(app.hud().targeting_mode, "attack включает targeting_mode");

    app.open_unit_menu();
    app.activate_unit_menu_item(index);
    assert!(!app.hud().targeting_mode, "повторный клик выключает режим");
}

/// `load` — cursor mode 7 (`UnitsManager_Popup_OnClick_Load`), and a click on
/// the passenger gives `ORDER_MOVE_TO_UNIT` into the transport cell
/// (`GameManager_ProcessMouse`, CURSOR_LOAD).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn load_mode_orders_move_to_unit_and_lands_on_arrival() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let carrier =
        spawn(&mut app, UnitType::ArmouredPersonnelCarrier, team, center).expect(concat!(
            "test fixture is missing: ",
            stringify!(spawn(
                &mut app,
                UnitType::ArmouredPersonnelCarrier,
                team,
                center
            ))
        ));
    let infantry = spawn(
        &mut app,
        UnitType::Infantry,
        team,
        Point::new(center.x + 4, center.y),
    )
    .expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(
            &mut app,
            UnitType::Infantry,
            team,
            Point::new(center.x + 4, center.y),
        ))
    ));

    app.hud_mut().select(Some(carrier));
    assert!(app.open_unit_menu());

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Load))
        .expect("пункт load");

    app.activate_unit_menu_item(index);
    assert_eq!(
        app.hud().cursor_mode,
        max_app::unitmenu::CURSOR_LOAD,
        "load включает курсорный режим 7"
    );

    // A click on an own infantryman: **it** gets the order (C++ `GameManager_Unit`).
    let state = app.universe_mut().clone();
    let command = max_app::unitmenu::load_mode_click(StateRef::from(&state), carrier, infantry)
        .expect("load click")
        .expect("приказ");

    match &command {
        max_core::input::Command::Order(packet) => {
            assert_eq!(packet.unit, infantry, "двигается пассажир");
            match &packet.payload {
                max_core::input::OrderPayload::P3(p3) => {
                    assert_eq!(p3.p2.p1.order, UnitOrder::MoveToUnit);
                    assert_eq!(
                        p3.move_to,
                        state.snapshot().unit(carrier).expect("транспорт").grid
                    );
                }
                other => panic!("ожидался P3, получен {other:?}"),
            }
        }
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // The second click, when the passenger is already in the transport cell and ready:
    // `ORDER_LAND`/`INIT` (`game_manager.cpp:6824-6832`). The order is processor 1
    // (`Remote_Init`, `remote.cpp:661-724`), so the packet is 08/P1; the carrier is
    // staged locally (`GameManager_Unit->SetParent`, `:6830`) because the P1 body
    // has no parent field (`Remote_OrderProcessor1_Write`, `:371-377`).
    let carrier_grid = app.state_ref().unit(carrier).expect("транспорт").grid;
    if let Some(unit) = app.universe_mut().unit_mut(infantry) {
        unit.grid = carrier_grid;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.orders = UnitOrder::Await;
    }
    let command = app
        .load_mode_click(carrier, infantry)
        .expect("load same cell")
        .expect("приказ");

    match &command {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P1(p1) => {
                assert_eq!(p1.order, UnitOrder::Land);
                assert_eq!(p1.state, UnitOrderState::Init);
                assert_eq!(p1.prior_order, UnitOrder::Await);
                assert_eq!(p1.prior_state, UnitOrderState::ExecutingOrder);
            }
            other => panic!(
                "ORDER_LAND идёт P1 (Remote_Init), получен {:?}",
                other.level()
            ),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // The carrier does not travel on the wire; C++ sets it on the passenger locally.
    assert_eq!(
        app.state_ref()
            .unit(infantry)
            .expect("пассажир")
            .parent_unit,
        Some(carrier),
        "пассажир садится в транспорт (parent — локальное состояние)"
    );

    // `08/P1` survives the wire round trip and the core applies it: not malformed
    // (the decoder chooses the P1 shape from the order byte, the encoder wrote it).
    assert_wire_and_apply(&mut app, &command);
    let passenger = app.state_ref().unit(infantry).expect("пассажир");
    assert_eq!(passenger.orders, UnitOrder::Land);
    assert_eq!(passenger.state, UnitOrderState::Init);
    assert_eq!(
        passenger.parent_unit,
        Some(carrier),
        "применение P1 не трогает parent"
    );
}

/// `steal`/`disable` — cursor modes 8/9: the `ORDER_AWAIT_STEAL_UNIT`/
/// `AWAIT_DISABLE_UNIT`/INIT with the target as parent and a roll
/// (`GameManager_StealUnit`/`DisableUnit`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn infiltrator_orders_steal_and_disable_with_parent() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let mut state = app.universe_mut().clone();
    let center = Point::new(
        state.snapshot().map().size.width / 2,
        state.snapshot().map().size.height / 2,
    );
    let point = free_point(&app, center);
    let commando = state
        .spawn_unit(
            UnitType::Infiltrator,
            team,
            point,
            max_core::access::unit_type_flags(UnitType::Infiltrator),
        )
        .expect("диверсант");
    let enemy_team = TeamId(1);
    let target_point = Point::new(point.x + 1, point.y);
    let target = state
        .spawn_unit(
            UnitType::Tank,
            enemy_team,
            target_point,
            max_core::access::unit_type_flags(UnitType::Tank),
        )
        .expect("цель");

    // The target must be valid: an electronic unit, not in `IDLE`, visible.
    if let Some(unit) = state.unit_mut(target) {
        unit.set_visible_to_team(team, true);
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
    }
    if let Some(unit) = state.unit_mut(commando) {
        unit.shots = 1;
    }

    for (cursor, order) in [
        (max_app::unitmenu::CURSOR_STEAL, UnitOrder::AwaitStealUnit),
        (
            max_app::unitmenu::CURSOR_DISABLE,
            UnitOrder::AwaitDisableUnit,
        ),
    ] {
        let command = max_app::unitmenu::stealth_mode_click(
            StateRef::from(&state),
            commando,
            target,
            cursor,
            42,
        )
        .expect("stealth click")
        .expect("приказ");

        match &command {
            max_core::input::Command::Order(packet) => {
                assert_eq!(packet.unit, commando);
                match &packet.payload {
                    max_core::input::OrderPayload::P3(p3) => {
                        assert_eq!(p3.p2.p1.order, order);
                        assert_eq!(p3.p2.p1.state, UnitOrderState::Init);
                        assert_eq!(p3.p2.parent_unit, Some(target), "parent = цель");
                        assert_eq!(p3.stealth_dice_roll, 42);
                    }
                    other => panic!("ожидался P3, получен {other:?}"),
                }
            }
            other => panic!("ожидался Order, получен {other:?}"),
        }
    }

    // Without shots — the C++ message (`_(f37a)`/`_(3e56)`).
    let mut empty = state.clone();
    if let Some(unit) = empty.unit_mut(commando) {
        unit.shots = 0;
    }
    let error = max_app::unitmenu::stealth_mode_click(
        StateRef::from(&empty),
        commando,
        target,
        max_app::unitmenu::CURSOR_STEAL,
        42,
    )
    .expect_err("нет действия");
    assert!(error.contains("Infiltrator"));
}

/// Bulldozer: `Access_GetRemovableRubble` + `ORDER_CLEAR` with `build_time` 4/1
/// (`UnitsManager_Popup_OnClick_StopRemove`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn bulldozer_remove_orders_clear_with_parent_and_build_time() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let _bulldozer = spawn(&mut app, UnitType::Bulldozer, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::Bulldozer, team, center))
    ));
    // Small rubble — in the bulldozer cell (C++ takes it from `Hash_MapHash`).
    let bulldozer = app
        .hud()
        .selected
        .or_else(|| {
            app.state_ref().unit_ids_in_order().into_iter().find(|id| {
                app.state_ref()
                    .unit(*id)
                    .is_some_and(|unit| unit.unit_type == UnitType::Bulldozer)
            })
        })
        .expect("бульдозер");
    let grid = app.state_ref().unit(bulldozer).expect("бульдозер").grid;
    let rubble = app
        .universe_mut()
        .spawn_unit(
            UnitType::SmallRubble,
            team,
            grid,
            max_core::access::unit_type_flags(UnitType::SmallRubble),
        )
        .expect("обломки");

    assert_eq!(
        max_app::unitmenu::removable_rubble(app.state_ref(), team, grid),
        Some(rubble)
    );

    app.hud_mut().select(Some(bulldozer));
    assert!(app.open_unit_menu());
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::RemoveRubble))
        .expect("пункт remove");
    app.activate_unit_menu_item(index);

    assert_eq!(
        app.state_ref()
            .unit(bulldozer)
            .expect("бульдозер")
            .build_time,
        1
    );
    assert_eq!(
        app.state_ref()
            .unit(bulldozer)
            .expect("бульдозер")
            .parent_unit,
        Some(rubble)
    );

    // `Popup_OnClick_StopRemove` — `ORDER_CLEAR`/`INIT` with a parent goes into
    // the order queue (the UI path: applied by `flush_orders`/the network).
    // `ORDER_CLEAR` is processor 4 (`Remote_Init`, `remote.cpp:686-692`), so the
    // packet must carry the P4 tail: the parent and `build_time` ride
    // `Remote_OrderProcessor4_Write` (`:484-500`). A P3 body under that order
    // byte is rejected by the core as malformed (`events::apply_packet_08`, `:311`)
    // and cannot be decoded from the wire (`read_order_payload`).
    let has_clear = app.hud().pending.iter().any(|command| {
        matches!(command, max_core::input::Command::Order(packet)
            if matches!(&packet.payload, max_core::input::OrderPayload::P4(p4)
                if p4.p3.p2.p1.order == UnitOrder::Clear
                    && p4.p3.p2.p1.state == UnitOrderState::Init
                    && p4.p3.p2.parent_unit == Some(rubble)
                    && p4.build_time == 1))
    });
    assert!(has_clear, "ORDER_CLEAR в очереди приказов (08/P4)");
}

/// `ORDER_BUILD`/`ORDER_CLEAR` are processor-4 orders (`Remote_Init`,
/// `remote.cpp:686-692`), so the menu handlers must queue packet 08 with the P4
/// tail (`Remote_OrderProcessor4_Write`, `:484-500`). A P1/P3 body under those
/// order bytes is rejected by the core as malformed (`events::apply_packet_08`,
/// `:311`) and the wire decoder reads a body the encoder never wrote
/// (`read_order_payload` derives the shape from the order byte).
///
/// Covers all four menu paths that build these orders: `start`
/// (`UnitInfo::BuildOrder`), `stop` (`GameManager_SelectBuildSite`), `remove`
/// (the bulldozer `stop`) and the rubble `clear` order.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn build_and_clear_menu_items_queue_the_p4_processor() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );

    // --- start: a halted factory resumes `ORDER_BUILD`/`ORDER_STATE_INIT` -----
    let factory = spawn(&mut app, UnitType::LightVehiclePlant, team, center).expect("завод");
    stage_build(
        &mut app,
        factory,
        UnitOrder::HaltBuilding,
        UnitOrderState::ExecutingOrder,
    );

    let start = activate_item(&mut app, factory, max_app::unitmenu::ItemId::StartBuild);
    let p4 = p4_of(&start);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::Init);
    assert_eq!(
        p4.build_list,
        vec![UnitType::Tank],
        "start продолжает очередь"
    );
    assert_wire_and_apply(&mut app, &start);

    // --- stop: `ORDER_BUILD`/`BUILD_CANCEL` keeps the queue for `start` -------
    stage_build(
        &mut app,
        factory,
        UnitOrder::Build,
        UnitOrderState::BuildInProgress,
    );

    let factory_grid = app.state_ref().unit(factory).expect("завод").grid;
    // A stale destination (the cell a builder was heading to) must be replaced by
    // the own cell — `GameManager_SelectBuildSite` writes
    // `unit->move_to_grid_* = unit->grid_*` unconditionally before the order
    // (`game_manager.cpp:3549-3552`).
    let stale = Point::new(factory_grid.x + 4, factory_grid.y + 3);
    let mut data = app.state_ref().order_data(factory);
    data.move_to = stale;
    app.universe_mut().set_order_data(factory, data);

    let stop = activate_item(&mut app, factory, max_app::unitmenu::ItemId::StopBuild);
    let p4 = p4_of(&stop);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::BuildCancel);
    assert_eq!(
        p4.build_list,
        vec![UnitType::Tank],
        "stop сохраняет очередь"
    );
    // `GameManager_SelectBuildSite` (`game_manager.cpp:3548-3552`): `move_to` is
    // staged to the unit's own cell **before** the order, so the P4 tail
    // (`Remote_OrderProcessor3_Write`, `remote.cpp:446-447`) carries it.
    assert_eq!(
        p4.p3.move_to, factory_grid,
        "stop стейджит move_to = своя клетка (GameManager_SelectBuildSite)"
    );
    assert_ne!(p4.p3.move_to, stale, "устаревшая цель не уходит в пакет");
    assert_wire_and_apply(&mut app, &stop);
    assert_eq!(
        app.state_ref().order_data(factory).move_to,
        factory_grid,
        "после приёма P4 move_to/target_grid — своя клетка"
    );
    assert_eq!(
        app.state_ref().unit(factory).expect("завод").target_grid,
        factory_grid
    );

    // --- remove: the bulldozer `stop` cancels `ORDER_CLEAR` -------------------
    let bulldozer = spawn(&mut app, UnitType::Bulldozer, team, center).expect("бульдозер");
    if let Some(unit) = app.universe_mut().unit_mut(bulldozer) {
        unit.orders = UnitOrder::Clear;
        unit.state = UnitOrderState::BuildClearing;
    }

    let bulldozer_grid = app.state_ref().unit(bulldozer).expect("бульдозер").grid;
    let mut data = app.state_ref().order_data(bulldozer);
    data.move_to = stale;
    app.universe_mut().set_order_data(bulldozer, data);

    let remove = activate_item(&mut app, bulldozer, max_app::unitmenu::ItemId::StopRemove);
    let p4 = p4_of(&remove);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::BuildCancel);
    // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1088`) goes
    // through the same `GameManager_SelectBuildSite` staging.
    assert_eq!(
        p4.p3.move_to, bulldozer_grid,
        "stop бульдозера стейджит move_to = своя клетка"
    );
    assert_wire_and_apply(&mut app, &remove);

    // --- clear: `ORDER_CLEAR`/`INIT` with the rubble parent and `build_time` --
    let grid = app.state_ref().unit(bulldozer).expect("бульдозер").grid;
    let rubble = app
        .universe_mut()
        .spawn_unit(
            UnitType::SmallRubble,
            team,
            grid,
            max_core::access::unit_type_flags(UnitType::SmallRubble),
        )
        .expect("обломки");
    if let Some(unit) = app.universe_mut().unit_mut(bulldozer) {
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.parent_unit = None;
        unit.build_time = 0;
    }

    let clear = activate_item(&mut app, bulldozer, max_app::unitmenu::ItemId::RemoveRubble);
    let p4 = p4_of(&clear);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Clear);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::Init);
    assert_eq!(p4.p3.p2.parent_unit, Some(rubble));
    assert_eq!(p4.build_time, 1, "build_time обломков едет P4-хвостом");
    assert_wire_and_apply(&mut app, &clear);
}

/// Puts the unit into a building order with a retained queue (what `stop` leaves
/// behind and `start` resumes).
fn stage_build(app: &mut App, unit: UnitId, order: UnitOrder, state: UnitOrderState) {
    if let Some(unit) = app.universe_mut().unit_mut(unit) {
        unit.orders = order;
        unit.state = state;
        unit.build_list = vec![UnitType::Tank];
        unit.build_time = 4;
        unit.build_rate = 1;
    }
}

/// Opens the unit command menu, activates `item` and returns the packet 08 it
/// put into `hud.pending`.
fn activate_item(
    app: &mut App,
    unit: UnitId,
    item: max_app::unitmenu::ItemId,
) -> max_core::input::Command {
    app.hud_mut().select(Some(unit));
    assert!(app.open_unit_menu(), "меню юнита не открылось");
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(item))
        .unwrap_or_else(|| panic!("пункт {item:?} в меню"));

    assert!(
        app.activate_unit_menu_item(index).is_some(),
        "пункт {item:?} активирован"
    );

    app.take_outgoing_orders()
        .into_iter()
        .rev()
        .find(|command| matches!(command, max_core::input::Command::Order(_)))
        .unwrap_or_else(|| panic!("пункт {item:?} не дал приказа 08"))
}

/// The P4 payload of an order command (panics for any other level).
fn p4_of(command: &max_core::input::Command) -> &max_core::input::PayloadP4 {
    match command {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P4(p4) => p4,
            other => panic!("ожидался P4, получен {other:?}"),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }
}

/// Encodes the command to the wire, decodes it back and applies it through the
/// network entry (`GameUniverse::apply_now`): the payload level must match the
/// order byte on both sides (`read_order_payload`, `events::apply_packet_08`).
fn assert_wire_and_apply(app: &mut App, command: &max_core::input::Command) {
    let mut writer = max_net::Writer::new();
    max_net::wire::encode_command(command, &mut writer).expect("08 кодируется");
    let bytes = writer.finish();
    let mut reader = max_net::Reader::new(&bytes);
    let decoded = max_net::wire::decode_command(0x08, &mut reader)
        .expect("декодер 08 читает тело по байту приказа");
    reader.finish().expect("тело 08 прочитано до конца");
    assert_eq!(&decoded, command, "08 переживает round trip");
    assert_eq!(
        app.universe_mut().apply_now(decoded),
        ApplyOutcome::Applied,
        "ядро принимает приказ меню (не malformed)"
    );
}

/// `Upg. All` — `ORDER_UPGRADE`/`EXECUTING_ORDER` and debiting materials
/// (`UnitsManager_Popup_OnClick_UpgradeAll`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn upgrade_all_spends_complex_materials_and_sends_orders() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let station = spawn(&mut app, UnitType::PowerStation, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::PowerStation, team, center))
    ));

    // The upgrade is available: the current values are above the base.
    if let Some(team_units) = app
        .universe_mut()
        .team_units_table_mut()
        .get_mut(team.0 as usize)
    {
        let values = team_units.current_unit_values_mut(UnitType::PowerStation as u16);
        let hits = values.get_attribute(max_core::unit_values::ATTRIB_HITS);
        values.set_attribute(max_core::unit_values::ATTRIB_HITS, hits + 10);
    }
    // The complex has materials (C++ `GetCargoInfo`).
    if let Some(complex) = app.state_ref().unit(station).and_then(|unit| unit.complex) {
        if let Some(complex) = app.universe_mut().complex_mut(team, complex.0 as u16) {
            complex.raw = 120;
        }
    }

    let report = max_app::unitmenu::upgrade_all_orders(app.state_ref(), station).expect("отчёт");
    assert_eq!(report.count, 1, "{}", report.message);
    assert_eq!(report.commands.len(), 1);
    assert!(report.material_cost > 0);

    match &report.commands[0] {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P2(p2) => {
                assert_eq!(p2.p1.order, UnitOrder::Upgrade);
                assert_eq!(p2.p1.state, UnitOrderState::ExecutingOrder);
                assert_eq!(p2.parent_unit, Some(station), "SetParent(self)");
            }
            other => panic!("ожидался P2, получен {other:?}"),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }
}

/// `remove` — the `SelfDestructMenu` dialog: `Arm`, `SLFDOPN` frames, `OK` →
/// `ORDER_EXPLODE`/`EXPLODE`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn self_destruct_dialog_arms_and_orders_explode() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let station = spawn(&mut app, UnitType::PowerStation, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::PowerStation, team, center))
    ));

    app.hud_mut().select(Some(station));
    assert!(app.open_unit_menu());
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::RemoveStationary))
        .expect("пункт remove");
    app.activate_unit_menu_item(index);

    assert!(app.self_destruct().is_some(), "диалог открылся");

    // `Arm` → animation; without advancing the clock `OK` does not confirm.
    app.self_destruct_input(InputEvent::Key(Key::Enter));
    assert_eq!(
        app.self_destruct().map(|menu| menu.stage),
        Some(max_app::selfdestruct::Stage::Armed)
    );
    let ok = app.self_destruct().expect("диалог").ok_rect();
    let action = app.self_destruct_input(InputEvent::MouseClick(ok.ulx + 2, ok.uly + 2));
    assert_eq!(
        action,
        Some(max_app::selfdestruct::SelfDestructAction::None)
    );

    // `advance` plays 6 frames of 48 ms.
    app.advance_self_destruct(0.5);
    assert!(app.self_destruct().is_some_and(|menu| menu.is_armed()));

    let ok = app.self_destruct().expect("диалог").ok_rect();
    let action = app.self_destruct_input(InputEvent::MouseClick(ok.ulx + 2, ok.uly + 2));
    assert_eq!(
        action,
        Some(max_app::selfdestruct::SelfDestructAction::Explode)
    );
    assert!(app.self_destruct().is_none());

    // The `ORDER_EXPLODE` order got into the queue.
    let has_explode = app.hud().pending.iter().any(|command| {
        matches!(command, max_core::input::Command::Order(packet)
            if matches!(&packet.payload, max_core::input::OrderPayload::P1(p1)
                if p1.order == UnitOrder::Explode && p1.state == UnitOrderState::Explode))
    });
    assert!(has_explode, "ORDER_EXPLODE в очереди приказов");
}

/// `Alt+P` — `PauseMenu_Menu`: the "Game Paused" dialog and the tick pause.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn alt_p_opens_pause_dialog_and_resumes() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, _team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    assert!(matches!(
        handle_session_input(&mut app, InputEvent::Key(Key::Alt('P'))),
        Transition::None
    ));
    assert!(app.pause_dialog().is_some(), "Alt+P открывает диалог");
    assert!(
        app.local().map(|local| local.paused).unwrap_or(false),
        "тики локальной партии стоят"
    );

    // A click on `OK` closes it and returns the game.
    let ok = app.pause_dialog().expect("диалог").ok_rect();
    handle_session_input(&mut app, InputEvent::MouseClick(ok.ulx + 2, ok.uly + 2));
    handle_session_input(&mut app, InputEvent::MouseRelease(ok.ulx + 2, ok.uly + 2));
    assert!(app.pause_dialog().is_none());
    assert!(!app.local().map(|local| local.paused).unwrap_or(true));
}

/// D1: a click on the map/panel/popup gives C++ sounds; `disable_fx` and
/// `disable_voice` are taken into account.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn ui_events_queue_cpp_sounds() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let _ = spawn(&mut app, UnitType::Tank, team, center);

    app.take_sounds();
    // A click on the map — `KCARG0` (`game_manager.cpp:6711`).
    let _ = lmb(&mut app, 300, 200);
    assert_eq!(app.take_sounds(), vec![Sfx::Click]);

    // A panel button — `MBUTT0`. `ZOOM_PLUS` would not do: the chrome zoom pair is
    // not a `GNW` button and its `GameManager_ProcessInput` case plays no sound and
    // acts on the release (`game_manager.cpp:6645-6679`).
    let survey = max_render::layout::SURVEY_BUTTON;
    let _ = handle_session_input(
        &mut app,
        InputEvent::MouseClick(survey.ulx + 2, survey.uly + 2),
    );
    assert!(
        app.take_sounds().is_empty(),
        "GNW: the press only arms the picture"
    );
    let _ = handle_session_input(
        &mut app,
        InputEvent::MouseRelease(survey.ulx + 2, survey.uly + 2),
    );
    assert_eq!(app.take_sounds(), vec![Sfx::Button]);

    let zoom = max_render::layout::ZOOM_PLUS;
    let _ = handle_session_input(&mut app, InputEvent::MouseClick(zoom.ulx + 2, zoom.uly + 2));
    assert!(app.take_sounds().is_empty(), "зум не играет MBUTT0");
    let _ = handle_session_input(
        &mut app,
        InputEvent::MouseRelease(zoom.ulx + 2, zoom.uly + 2),
    );
    assert!(app.take_sounds().is_empty(), "и на отпускании тоже");

    // Pause: `Alt+P` (MBUTT0) and `Esc` (NCANC0).
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Alt('p')));
    assert_eq!(app.take_sounds(), vec![Sfx::Button]);
    let _ = handle_session_input(&mut app, InputEvent::Key(Key::Escape));
    assert_eq!(app.take_sounds(), vec![Sfx::Cancel]);

    // Voices are disabled by `disable_voice`, effects — by `disable_fx`.
    let mut prefs = app.preferences().clone();
    prefs.disable_voice = true;
    app.set_preferences(prefs);
    assert!(!app.preferences().voice_enabled());
    assert!(app.preferences().sound_enabled());

    let mut prefs = app.preferences().clone();
    prefs.disable_fx = true;
    app.set_preferences(prefs);
    assert!(!app.sound_enabled());
}

/// The unit status voice — `GameManager_PlayUnitStatusVoice`, including `V_M093`
/// for a powered-on Research Center.
#[test]
fn unit_status_voice_matches_cpp_chain() {
    let mut unit = max_core::unit::UnitInfo::new(UnitType::ResearchCentre, TeamId::RED, UnitId(1));
    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.speed = 1;
    unit.ammo = 1;

    let (start, status) = sfx::unit_status_voice(&unit);
    assert_eq!(start, "V_START");
    assert_eq!(status, Some("V_M093"));
}

/// `Auto` of the surveyor menu — `UnitsManager_Popup_OnClick_Auto`
/// (`units_manager.cpp:590-606`): it flips `auto_survey`, creates
/// `TaskAutoSurvey` at once and returns a `SENTRY` surveyor to `AWAIT`
/// (`PerformAutoSurvey` only inspects `ORDER_AWAIT`/`ORDER_MOVE`, so a parked
/// sentry would never survey — defect 2 of the manual 1.2 run).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn auto_item_enables_auto_survey_and_leaves_sentry() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let surveyor = spawn(&mut app, UnitType::Surveyor, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::Surveyor, team, center))
    ));

    // The C++ stance: a surveyor parked in `ORDER_SENTRY`.
    app.universe_mut()
        .set_order(surveyor, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);
    assert_eq!(
        app.state_ref().unit(surveyor).expect("surveyor").orders,
        UnitOrder::Sentry
    );

    app.hud_mut().select(Some(surveyor));
    assert!(app.open_unit_menu(), "меню разведчика открывается");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Auto))
        .expect("пункт auto");

    app.activate_unit_menu_item(index);

    let unit = app.state_ref().unit(surveyor).expect("surveyor");
    assert!(unit.auto_survey, "Auto включил `auto_survey`");
    assert!(
        app.state_ref()
            .ai()
            .task_manager
            .unit_task(surveyor)
            .is_some(),
        "`Ai_EnableAutoSurvey` создаёт `TaskAutoSurvey` сразу"
    );
    // The `ORDER_AWAIT` byte selects processor 3 (`Remote_Init`,
    // `remote.cpp:661-724`), so the packet must carry the P3 tail
    // (`Remote_OrderProcessor3_Write`, `:443-460`). The old handler reused the P1
    // builder: the core rejected the level mismatch as malformed
    // (`events::apply_packet_08`, `:311`), and on the wire the P3 decoder
    // (`read_order_payload`) had no tail to read.
    let queued = app
        .hud()
        .pending
        .iter()
        .find(|command| matches!(command, max_core::input::Command::Order(_)))
        .cloned()
        .expect("приказ Auto в очереди");

    match &queued {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P3(p3) => {
                assert_eq!(p3.p2.p1.order, UnitOrder::Await);
                assert_eq!(p3.p2.p1.state, UnitOrderState::ExecutingOrder);
                assert!(
                    !p3.p2.p1.disabled_reaction_fire,
                    "Auto не трогает Manual-флаг"
                );
            }
            other => panic!("Auto шлёт ORDER_AWAIT — ожидался P3, получен {other:?}"),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // The wire shape is derived from the order byte, so the packet survives an
    // encode/decode round trip only when the payload level matches the order.
    let mut writer = max_net::Writer::new();
    max_net::wire::encode_command(&queued, &mut writer).expect("08 кодируется");
    let bytes = writer.finish();
    let mut reader = max_net::Reader::new(&bytes);
    let decoded = max_net::wire::decode_command(0x08, &mut reader)
        .expect("декодер 08 читает тело по байту приказа");
    reader.finish().expect("тело 08 прочитано до конца");
    assert_eq!(decoded, queued, "08/P3 переживает round trip");

    // The network entry (`GameUniverse::apply_now`, the path of a received packet)
    // applies the order: `Applied`, not `Malformed`.
    let _ = app.take_outgoing_orders();
    assert_eq!(
        app.universe_mut().apply_now(decoded),
        ApplyOutcome::Applied,
        "ядро принимает SENTRY → AWAIT от Auto (не malformed)"
    );
    assert_eq!(
        app.state_ref().unit(surveyor).expect("surveyor").orders,
        UnitOrder::Await,
        "Auto снимает sentry приказом"
    );

    // Switching Auto off removes the task again (`unit->RemoveTasks()`).
    app.open_unit_menu();
    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Auto))
        .expect("пункт auto");
    app.activate_unit_menu_item(index);

    assert!(
        !app.state_ref()
            .unit(surveyor)
            .expect("surveyor")
            .auto_survey,
        "повторный пункт выключает Auto"
    );
    assert!(
        app.state_ref()
            .ai()
            .task_manager
            .unit_task(surveyor)
            .is_none(),
        "`unit->RemoveTasks()` снимает задачу"
    );
}

/// `Manual` on a sentry unit — `UnitsManager_Popup_OnClick_Manual`
/// (`units_manager.cpp:532-541`): the click toggles `disabled_reaction_fire`
/// (`:534`), and a unit on `ORDER_SENTRY` leaves the stance for
/// `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER` (`:536-538`). The order change is
/// what makes the flag live: `UnitsManager_ShouldAttack` fires on sentry before it
/// ever reads `disabled_reaction_fire` (`:4653-4654`), so keeping the order made the
/// toggle inert (discrepancy 1 of `analysis/sentry-manual.md` §D).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn manual_item_leaves_sentry_for_await_and_toggles_the_flag() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = simultaneous_moves_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let tank = spawn(&mut app, UnitType::Tank, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::Tank, team, center))
    ));

    // The C++ stance: an armed unit parked in `ORDER_SENTRY`.
    app.universe_mut()
        .set_order(tank, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);

    let click = |app: &mut App| {
        app.hud_mut().select(Some(tank));
        assert!(app.open_unit_menu(), "меню танка открывается");
        let index = app
            .unit_menu()
            .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Manual))
            .expect("пункт Manual (SimMoves, units_manager.cpp:544-548)");
        assert!(app.unit_menu().expect("menu").items[index].enabled);
        app.activate_unit_menu_item(index);
        app.flush_orders();
    };

    click(&mut app);

    {
        let unit = app.state_ref().unit(tank).expect("tank");
        assert!(
            unit.disabled_reaction_fire,
            "Manual переключил `disabled_reaction_fire`"
        );
        assert_eq!(
            unit.orders,
            UnitOrder::Await,
            "Manual снимает sentry: SENTRY → AWAIT (units_manager.cpp:536-538)"
        );
        assert_eq!(
            unit.state,
            UnitOrderState::ExecutingOrder,
            "переход идёт в ORDER_STATE_EXECUTING_ORDER"
        );
    }

    // The second click only toggles the flag back: `Manual` calls `SetNewOrder` for
    // the sentry branch alone, a unit already on `AWAIT` keeps its order.
    click(&mut app);

    let unit = app.state_ref().unit(tank).expect("tank");
    assert!(
        !unit.disabled_reaction_fire,
        "повторный Manual включает ответный огонь"
    );
    assert_eq!(unit.orders, UnitOrder::Await, "приказ AWAIT не меняется");
}

/// The `Auto` route of a unit as the oracle leaves it before the reset: a booked
/// ground path.
fn booked_route() -> UnitPath {
    UnitPath::Ground(GroundPath {
        end_x: 30,
        end_y: 26,
        step_index: 0,
        steps: vec![PathStep::new(1, 0), PathStep::new(0, 1)],
    })
}

/// Puts the Manual flag, Auto mode and a route onto the unit — the state the sentry
/// click has to wipe.
fn arm_manual_auto_and_route(app: &mut App, unit_id: UnitId) {
    let unit = app.universe_mut().unit_mut(unit_id).expect("tank");
    unit.disabled_reaction_fire = true;
    unit.auto_survey = true;
    unit.path = Some(booked_route());
}

/// Sentry click — `UnitsManager_Popup_OnClick_Sentry` (`units_manager.cpp:385-406`):
/// the click first drops the route (`:389`), the Manual flag (`:390`) and Auto mode
/// (`:391`), then flips `SENTRY` ↔ `AWAIT` (`:397-405`). The route clear travels as
/// the packet 38 the oracle sends (`Remote_SendNetPacket_38`, `:394`), the flag as
/// the common part of the order packet 08 — the previous port changed only the
/// order (discrepancy 2 of `analysis/sentry-manual.md` §D).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn sentry_item_clears_the_manual_flag_auto_survey_and_the_route() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = simultaneous_moves_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let tank = spawn(&mut app, UnitType::Tank, team, center).expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(&mut app, UnitType::Tank, team, center))
    ));

    let click = |app: &mut App| {
        app.hud_mut().select(Some(tank));
        assert!(app.open_unit_menu(), "меню танка открывается");
        let index = app
            .unit_menu()
            .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Sentry))
            .expect("пункт sentry");
        app.activate_unit_menu_item(index);
    };

    // Await → Sentry: every reset plus the SENTRY order (08/P1).
    arm_manual_auto_and_route(&mut app, tank);
    click(&mut app);

    {
        let pending = &app.hud().pending;
        assert!(
            pending.iter().any(|command| matches!(
                command,
                max_core::input::Command::Move(packet) if packet.path.is_none()
            )),
            "`unit->path = nullptr` уходит пакетом 38 (Remote_SendNetPacket_38)"
        );
        assert!(
            pending.iter().any(|command| matches!(
                command,
                max_core::input::Command::Order(packet)
                    if matches!(&packet.payload, max_core::input::OrderPayload::P1(p1)
                        if p1.order == UnitOrder::Sentry && !p1.disabled_reaction_fire)
            )),
            "порядок SENTRY + сброшенный manual-флаг идут одним пакетом 08/P1"
        );
    }

    app.flush_orders();

    {
        let unit = app.state_ref().unit(tank).expect("tank");
        assert_eq!(unit.orders, UnitOrder::Sentry, "клик включает sentry");
        assert!(
            !unit.disabled_reaction_fire,
            "sentry-клик сбрасывает manual-флаг (units_manager.cpp:390)"
        );
        assert!(
            !unit.auto_survey,
            "sentry-клик сбрасывает auto_survey (units_manager.cpp:391)"
        );
        assert!(
            unit.path.is_none(),
            "sentry-клик очищает путь (units_manager.cpp:389)"
        );
    }

    // Sentry → Await: the same resets; the order packet is 08/P3 there.
    arm_manual_auto_and_route(&mut app, tank);
    click(&mut app);
    app.flush_orders();

    let unit = app.state_ref().unit(tank).expect("tank");
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "повторный sentry-клик возвращает AWAIT"
    );
    assert!(!unit.disabled_reaction_fire, "manual-флаг сброшен и здесь");
    assert!(!unit.auto_survey, "auto_survey сброшен и здесь");
    assert!(unit.path.is_none(), "путь очищен и здесь");
}

/// `activate` on an air transport releases the stored passenger chosen in the
/// `RepairShopMenu` slot list.
///
/// Oracle `UnitsManager_Popup_InitRepairShops` (`units_manager.cpp:910-921`) →
/// `UnitsManager_Popup_OnClick_Activate` → `RepairShopMenu_Menu` (the slot list)
/// → `RepairShopSlot_OnClick_Activate` → `RepairShopMenu::Activate`
/// (`repairshopmenu.cpp:661-678`): for an `AIRTRANS` the carrier gets
/// `ORDER_UNLOAD/INIT` with the chosen passenger as its parent.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn air_transport_activate_unloads_the_cargo() {
    if original_data::original_data_missing() {
        return;
    }
    let (mut app, team) = local_app();

    assert!(
        app.local_active(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!app.local_active())
        )
    );

    let center = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );

    // The carrier must stand on a land cell: `RepairShopMenu::Activate` checks
    // `Access_IsAccessible(cargo type, ...)` and a ground unit cannot be dropped
    // on water.
    let carrier_point = free_point(&app, center);
    app.universe_mut().map_mut().surface.set(
        carrier_point.x,
        carrier_point.y,
        max_core::Surface::LAND,
    );

    let transport = app
        .universe_mut()
        .spawn_unit(
            UnitType::AirTransport,
            team,
            carrier_point,
            max_core::access::unit_type_flags(UnitType::AirTransport),
        )
        .expect("air transport");
    let tank = spawn(
        &mut app,
        UnitType::Tank,
        team,
        Point::new(center.x + 4, center.y),
    )
    .expect(concat!(
        "test fixture is missing: ",
        stringify!(spawn(
            &mut app,
            UnitType::Tank,
            team,
            Point::new(center.x + 4, center.y)
        ))
    ));

    // The hold state left by `ProcessLoading`: one bay used, the passenger in
    // `ORDER_IDLE` with the transport as its parent. A loaded air transport is
    // in flight (`HOVERING`), so its own cell does not block the released unit
    // in `Access_IsAccessible`.
    {
        let carrier = app.universe_mut().unit_mut(transport).expect("transport");
        carrier.storage = 1;
        carrier.flags |= max_core::enums::unit_flags::HOVERING;
    }
    {
        let cargo = app.universe_mut().unit_mut(tank).expect("tank");
        cargo.orders = UnitOrder::Idle;
        cargo.state = UnitOrderState::Store;
        cargo.parent_unit = Some(transport);
    }

    app.hud_mut().select(Some(transport));
    assert!(app.open_unit_menu(), "the transport popup opens");

    let index = app
        .unit_menu()
        .and_then(|menu| menu.index_of(max_app::unitmenu::ItemId::Activate))
        .expect("activate item");
    assert!(
        app.unit_menu().expect("menu").items[index].enabled,
        "activate must be live for an air transport with cargo"
    );

    // `UnitsManager_Popup_OnClick_Activate` opens the slot list of the hold.
    let line = app.activate_unit_menu_item(index).expect("activate runs");
    assert!(line.contains("RepairShopMenu"), "log: {line}");

    let menu = app.repair_shop().expect("RepairShopMenu is open");
    assert_eq!(menu.shop, transport, "the list belongs to the carrier");
    assert_eq!(menu.units, vec![tank], "one stored unit in the hold");

    // `RepairShopSlot_OnClick_Activate` → `RepairShopMenu::Activate` (the AIRTRANS
    // branch): `ORDER_UNLOAD`/`INIT` for the carrier with the chosen passenger.
    let line = app.repair_shop_activate(tank);
    assert!(line.contains("ORDER_UNLOAD"), "log: {line}");
    assert!(
        app.repair_shop().is_none(),
        "`Activate` deinitializes the screen (`repairshopmenu.cpp:662`)"
    );

    let pending = &app.hud().pending;
    assert_eq!(pending.len(), 1, "one order queued");
    match &pending[0] {
        max_core::input::Command::Order(packet) => {
            assert_eq!(packet.unit, transport, "the order goes to the carrier");
            match &packet.payload {
                max_core::input::OrderPayload::P2(p2) => {
                    assert_eq!(p2.p1.order, UnitOrder::Unload);
                    assert_eq!(p2.p1.state, UnitOrderState::Init);
                    assert_eq!(p2.parent_unit, Some(tank), "the released passenger");
                }
                other => panic!("expected 08/P2, got {other:?}"),
            }
        }
        other => panic!("expected Order, got {other:?}"),
    }
}

/// A complete left click — `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`
/// and `:6705-6964`): the press only arms the rectangle selection, the release in the
/// same cell runs the map action (select / attack / move / activate).
fn lmb(app: &mut App, x: i32, y: i32) {
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseRelease(x, y));
}
