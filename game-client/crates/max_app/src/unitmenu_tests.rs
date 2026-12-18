use super::*;
use max_core::enums::TeamClan;
use max_core::team::TeamId;

fn test_state() -> max_core::universe::GameUniverse<max_core::universe::LocalDispatcher> {
    let mut state = max_core::universe::GameUniverse::default();
    *state.team_units_mut(TeamId::RED).expect("RED economy") =
        max_core::team::TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(
    state: &mut max_core::universe::GameUniverse<max_core::universe::LocalDispatcher>,
    unit_type: UnitType,
) -> UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);

    state
        .spawn_unit(
            unit_type,
            max_core::team::TeamId::RED,
            Point::new(22, 22),
            flags,
        )
        .expect("юнит")
}

#[test]
fn tank_menu_matches_cpp_order_and_contents() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let unit = state.snapshot().unit(id).expect("танк").clone();
    let items = items_for(StateRef::from(&state), &unit);
    let names: Vec<&str> = items.iter().map(|item| item.id.name()).collect();

    // `InitMilitary`: attack('3') → commons x-fer? (the tank has no cargo) →
    // enter('5') → sentry('8') → Done('9'). Sorting by position.
    assert_eq!(names, vec!["attack", "enter", "sentry", "Done"]);

    // `attack` and `sentry` — positions 3 and 8, `Done` — 9.
    assert_eq!(items[0].id, ItemId::Attack);
    assert!(
        items[0].enabled,
        "attack — тумблер targeting_mode (UnitsManager_Popup_OnClick_TargetingMode)"
    );
    assert_eq!(items[1].id, ItemId::Enter);
    assert!(items[1].enabled);
    assert_eq!(items[2].id, ItemId::Sentry);
    assert!(items[2].enabled, "sentry — приказ P1");
    assert_eq!(items[3].id, ItemId::Done);
}

#[test]
fn scout_menu_is_military_and_scanner_is_commons() {
    let mut state = test_state();

    // `SCOUT` → `UnitsManager_PopupCallbacks[3]` (`InitMilitary`): the manual-run
    // defect was that the Scout fell through to `InitCommons`, so a player could
    // not enter the targeting mode from its popup — the attack item was absent.
    let scout = spawn(&mut state, UnitType::Scout);
    let scout_unit = state.snapshot().unit(scout).expect("scout").clone();
    let items = items_for(StateRef::from(&state), &scout_unit);

    let attack = items
        .iter()
        .find(|item| item.id == ItemId::Attack)
        .expect("Scout must have the attack item (oracle InitMilitary)");
    assert!(attack.enabled, "attack must be a live targeting toggle");

    // `SCANNER` → callbacks `[1]` (`InitCommons`), not military: no attack item.
    let scanner = spawn(&mut state, UnitType::Scanner);
    let scanner_unit = state.snapshot().unit(scanner).expect("scanner").clone();
    let scanner_items = items_for(StateRef::from(&state), &scanner_unit);
    assert!(
        !scanner_items.iter().any(|item| item.id == ItemId::Attack),
        "Scanner is InitCommons in the oracle, not InitMilitary: {:?}",
        scanner_items
            .iter()
            .map(|item| item.id.name())
            .collect::<Vec<_>>()
    );
}

#[test]
fn constructor_menu_has_build_first() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Constructor);
    let unit = state.snapshot().unit(id).expect("строитель").clone();
    let items = items_for(StateRef::from(&state), &unit);

    assert_eq!(items[0].id, ItemId::Build);
    assert!(items[0].enabled, "Build открывает BuildMenu");
    // The builder — `RAW` cargo, so x-fer is in the list and enabled
    // (`TransferMenu_Menu` + `ProcessOrderTransfer` are ported).
    let transfer = items
        .iter()
        .find(|item| item.id == ItemId::Transfer)
        .expect("x-fer у строителя");
    assert!(transfer.enabled, "x-fer открывает TransferMenu");
    assert!(transfer.note.is_empty());
}

#[test]
fn stop_appears_only_with_path() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let mut unit = state.snapshot().unit(id).expect("танк").clone();
    assert!(!items_for(StateRef::from(&state), &unit)
        .iter()
        .any(|item| item.id == ItemId::Stop));

    unit.path = Some(max_core::unit::UnitPath::Ground(
        max_core::unit::GroundPath {
            end_x: 24,
            end_y: 22,
            step_index: 0,
            steps: Vec::new(),
        },
    ));

    assert!(items_for(StateRef::from(&state), &unit)
        .iter()
        .any(|item| item.id == ItemId::Stop && item.enabled));
}

/// `UnitsManager_Popup_InitCommons` (`units_manager.cpp:561-563`): the generic
/// `stop` is shown only for a plotted route **and** an order other than
/// `ORDER_CLEAR`/`ORDER_BUILD`; a clear/build unit has its own stop items.
#[test]
fn stop_is_hidden_for_clear_and_build_orders() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let mut unit = state.snapshot().unit(id).expect("танк").clone();
    unit.path = Some(max_core::unit::UnitPath::Ground(
        max_core::unit::GroundPath {
            end_x: 24,
            end_y: 22,
            step_index: 0,
            steps: Vec::new(),
        },
    ));

    for order in [UnitOrder::Clear, UnitOrder::Build] {
        unit.orders = order;
        assert!(
            !items_for(StateRef::from(&state), &unit)
                .iter()
                .any(|item| item.id == ItemId::Stop),
            "no generic stop for {order:?}"
        );
    }

    unit.orders = UnitOrder::Move;
    assert!(
        items_for(StateRef::from(&state), &unit)
            .iter()
            .any(|item| item.id == ItemId::Stop && item.enabled),
        "a moving unit with a path gets the stop"
    );
}

#[test]
fn builder_mid_build_offers_enabled_stop_instead_of_build() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Constructor);
    let mut unit = state.snapshot().unit(id).expect("строитель").clone();

    // C++ `UnitsManager_Popup_InitBuilders`: during `ORDER_BUILD` the item
    // `Build` is replaced with `stop` (`GameManager_SelectBuildSite`).
    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::BuildInProgress;
    unit.build_list = vec![UnitType::TrainingHall];
    unit.build_time = 10;
    state.write_unit(id, unit.clone());

    let items = items_for(StateRef::from(&state), &unit);
    assert!(
        !items.iter().any(|item| item.id == ItemId::Build),
        "во время стройки `Build` заменяется на `stop` (как C++)"
    );
    let stop = items
        .iter()
        .find(|item| item.id == ItemId::StopBuild)
        .expect("stop во время стройки");
    assert!(
        stop.enabled,
        "stop отменяет стройку (GameManager_SelectBuildSite) — не серый"
    );
    assert!(stop.note.is_empty());
    assert_eq!(stop.hotkey, '7');
}

#[test]
fn halted_factory_offers_enabled_start() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::TrainingHall);
    let mut unit = state.snapshot().unit(id).expect("завод").clone();
    unit.orders = UnitOrder::HaltBuilding2;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.build_list = vec![UnitType::Infantry];
    unit.build_time = 2;
    state.write_unit(id, unit.clone());

    let start = items_for(StateRef::from(&state), &unit)
        .into_iter()
        .find(|item| item.id == ItemId::StartBuild)
        .expect("start у остановленного завода");
    assert!(
        start.enabled,
        "start продолжает стройку (UnitInfo::BuildOrder) — не серый"
    );
    assert!(start.note.is_empty());
}

/// Owner item 5a: `UnitsManager_Popup_InitEcoSphere` (`units_manager.cpp:1060-1066`)
/// tests `orders == ORDER_POWER_ON`, unlike PowerGenerators (`POWER_OFF`,
/// `:1071-1080`). The mission eco-sphere is stored in `AWAIT` and shows "start".
#[test]
fn eco_sphere_menu_tests_power_on_not_power_off() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::EcoSphere);
    let mut unit = state.snapshot().unit(id).expect("eco-sphere").clone();

    // `AWAIT` (the mission 1 save): "start" (`PowerOn`), not "stop".
    unit.orders = UnitOrder::Await;
    let items = items_for(StateRef::from(&state), &unit);
    assert!(
        items.iter().any(|item| item.id == ItemId::PowerOn),
        "AWAIT eco-sphere offers start: {:?}",
        items.iter().map(|item| item.id.name()).collect::<Vec<_>>()
    );
    assert!(!items.iter().any(|item| item.id == ItemId::PowerOff));

    // `POWER_ON` — "stop".
    unit.orders = UnitOrder::PowerOn;
    let items = items_for(StateRef::from(&state), &unit);
    assert!(items.iter().any(|item| item.id == ItemId::PowerOff));
    assert!(!items.iter().any(|item| item.id == ItemId::PowerOn));

    // A PowerGenerator keeps the `POWER_OFF` predicate: an `AWAIT` one is "stop".
    let generator = spawn(&mut state, UnitType::PowerGenerator);
    let mut generator_unit = state
        .snapshot()
        .unit(generator)
        .expect("power generator")
        .clone();
    generator_unit.orders = UnitOrder::Await;
    let items = items_for(StateRef::from(&state), &generator_unit);
    assert!(items.iter().any(|item| item.id == ItemId::PowerOff));
}

#[test]
fn transport_lists_load_and_activate() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::ArmouredPersonnelCarrier);
    let unit = state.snapshot().unit(id).expect("транспорт").clone();
    let items = items_for(StateRef::from(&state), &unit);

    let load = items
        .iter()
        .find(|item| item.id == ItemId::Load)
        .expect("load у транспорта");

    assert!(
        load.enabled,
        "load — тумблер курсорного режима 7 (UnitsManager_Popup_OnClick_Load)"
    );
    assert!(load.note.is_empty());

    // `activate` (RepairShopMenu) is registered unconditionally for a repair
    // shop — `UnitsManager_Popup_InitRepairShops` (`units_manager.cpp:1022-1033`)
    // → the slot list of the hold.
    let activate = items
        .iter()
        .find(|item| item.id == ItemId::Activate)
        .expect("activate у транспорта");
    assert!(activate.enabled);
    assert!(activate.note.is_empty());
}

/// The same-cell `load` click gives the passenger `ORDER_LAND`/`INIT`
/// (`game_manager.cpp:6824-6832`). The processor follows the new order
/// (`Remote_Init`, `remote.cpp:661-724`) — `ORDER_LAND` is P1
/// (`Remote_OrderProcessor1_Write`, `:371-377`), so the packet is 08/P1.
/// A P2 body under an `ORDER_LAND` byte is rejected by
/// `events::apply_packet_08` (`:311`) and misread by `read_order_payload`, which
/// selects the shape from the order byte.
#[test]
fn load_same_cell_builds_p1_land_order() {
    let mut state = test_state();
    let carrier = spawn(&mut state, UnitType::ArmouredPersonnelCarrier);
    let passenger = spawn(&mut state, UnitType::Infantry);

    let carrier_grid = state.snapshot().unit(carrier).expect("транспорт").grid;
    if let Some(unit) = state.unit_mut(passenger) {
        unit.grid = carrier_grid;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.orders = UnitOrder::Await;
        unit.disabled_reaction_fire = true;
    }

    let command = load_mode_click(StateRef::from(&state), carrier, passenger)
        .expect("клик load")
        .expect("приказ");

    match &command {
        max_core::input::Command::Order(packet) => {
            assert_eq!(packet.unit, passenger, "приказ получает пассажир");

            match &packet.payload {
                max_core::input::OrderPayload::P1(p1) => {
                    assert_eq!(p1.order, UnitOrder::Land);
                    assert_eq!(p1.state, UnitOrderState::Init);
                    assert_eq!(p1.prior_order, UnitOrder::Await);
                    assert_eq!(p1.prior_state, UnitOrderState::ExecutingOrder);
                    assert!(p1.disabled_reaction_fire, "Manual-флаг пассажира едет в P1");
                }
                other => panic!("ожидался P1 (Remote_Init для ORDER_LAND), получен {other:?}"),
            }
        }
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // The core accepts the packet: `Applied`, not `Malformed`.
    assert_eq!(
        state.apply_now(command),
        max_core::events::ApplyOutcome::Applied,
        "ORDER_LAND через P1 принимается ядром"
    );

    let unit = state.snapshot().unit(passenger).expect("пассажир");
    assert_eq!(unit.orders, UnitOrder::Land);
    assert_eq!(unit.state, UnitOrderState::Init);
}

#[test]
fn infiltrator_has_stealth_and_targeting_items_enabled() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Infiltrator);
    let unit = state.snapshot().unit(id).expect("диверсант").clone();
    let items = items_for(StateRef::from(&state), &unit);

    for id in [ItemId::Disable, ItemId::Steal, ItemId::Attack] {
        let item = items
            .iter()
            .find(|item| item.id == id)
            .unwrap_or_else(|| panic!("{id:?} у диверсанта"));

        assert!(item.enabled, "{id:?} должен быть включён");
        assert!(item.note.is_empty(), "{id:?}: {}", item.note);
    }
}

#[test]
fn stationary_building_offers_enabled_remove_and_upgrade_all() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::PowerStation);

    // The upgrade has something to improve: the team's current values are above the base.
    if let Some(team_units) = state.team_units_mut(TeamId::RED) {
        let values = team_units.current_unit_values_mut(UnitType::PowerStation as u16);
        let hits = values.get_attribute(ATTRIB_HITS);
        values.set_attribute(ATTRIB_HITS, hits + 10);
    }

    let unit = state.snapshot().unit(id).expect("здание").clone();
    let items = items_for(StateRef::from(&state), &unit);

    let remove = items
        .iter()
        .find(|item| item.id == ItemId::RemoveStationary)
        .expect("remove у здания");
    assert!(
        remove.enabled,
        "remove открывает UnitsManager_SelfDestructMenu"
    );

    let upgrade_all = items
        .iter()
        .find(|item| item.id == ItemId::UpgradeAll)
        .expect("Upg. All у здания");
    assert!(upgrade_all.enabled, "Upg. All портирован");
}

#[test]
fn bulldozer_has_enabled_remove_rubble() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Bulldozer);
    let unit = state.snapshot().unit(id).expect("бульдозер").clone();
    let items = items_for(StateRef::from(&state), &unit);

    let remove = items
        .iter()
        .find(|item| item.id == ItemId::RemoveRubble)
        .expect("remove у бульдозера");
    assert!(remove.enabled, "бульдозер → Access_GetRemovableRubble");
    assert!(remove.note.is_empty());
}

#[test]
fn sentry_pressed_when_order_is_sentry() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let mut unit = state.snapshot().unit(id).expect("танк").clone();

    assert!(
        !items_for(StateRef::from(&state), &unit)
            .iter()
            .find(|item| item.id == ItemId::Sentry)
            .expect("sentry")
            .pressed
    );

    unit.orders = UnitOrder::Sentry;

    assert!(
        items_for(StateRef::from(&state), &unit)
            .iter()
            .find(|item| item.id == ItemId::Sentry)
            .expect("sentry")
            .pressed
    );
}

/// The `sentry` item follows the **`SENTRY_UNIT` flag of `SC_UNITS`**, not the
/// combat role — `UnitsManager_Popup_InitCommons` (`units_manager.cpp:570-581`):
///
/// ```c
/// if (unit->flags & SENTRY_UNIT) {
///     if (unit->GetUnitType() != COMMANDO) { /* ORDER_SENTRY / ORDER_AWAIT */ }
///     UnitsManager_RegisterButton(..., _(2b7d) /* Done */, '9', ...);
/// }
/// ```
///
/// `PATCHES.RES:SC_UNITS` (the oracle data read by `Units::LoadResource`) gives
/// `SENTRY_UNIT` to **every mobile unit** — the non-combat `SURVEYOR`, `SPLYTRCK`,
/// `GOLDTRCK`, `ENGINEER`, `BULLDOZR`, `REPAIR`, `FUELTRCK`, the constructors and the
/// transports included — and also to the fixed turrets (`GUNTURRT`, `ANTIAIR`,
/// `ARTYTRRT`, `ANTIMSSL`) and the mines (`LANDMINE`, `SEAMINE`). Structures without
/// the flag (`MININGST`, `RADAR`, `DEPOT`, …) get neither `sentry` nor `Done`.
///
/// So a playtest report "a non-combat unit shows sentry" is **oracle behavior**; the
/// port must keep the flag test exactly as it is. This test pins that rule so a
/// "combat only" change cannot sneak in silently.
#[test]
fn sentry_item_follows_the_sentry_unit_flag() {
    fn items_of(
        state: &mut max_core::universe::GameUniverse<max_core::universe::LocalDispatcher>,
        unit_type: UnitType,
    ) -> Vec<UnitMenuItem> {
        let id = spawn(state, unit_type);
        let unit = state.snapshot().unit(id).expect("юнит").clone();
        items_for(StateRef::from(&*state), &unit)
    }

    let mut state = test_state();

    // A structure without `SENTRY_UNIT`: no `sentry`, no `Done`.
    let mine = items_of(&mut state, UnitType::MiningStation);
    assert!(!mine.iter().any(|item| item.id == ItemId::Sentry));
    assert!(!mine.iter().any(|item| item.id == ItemId::Done));

    // A fixed turret carries `SENTRY_UNIT` in `SC_UNITS`.
    let turret = items_of(&mut state, UnitType::GunTurret);
    assert!(
        turret.iter().any(|item| item.id == ItemId::Sentry),
        "GUNTURRT is a SENTRY_UNIT in SC_UNITS"
    );

    // Non-combat mobile units carry `SENTRY_UNIT` in `SC_UNITS` as well.
    for unit_type in [
        UnitType::Surveyor,
        UnitType::SupplyTruck,
        UnitType::Constructor,
        UnitType::Engineer,
        UnitType::Bulldozer,
        UnitType::RepairUnit,
        UnitType::FuelTruck,
    ] {
        let items = items_of(&mut state, unit_type);
        assert!(
            items.iter().any(|item| item.id == ItemId::Sentry),
            "{unit_type:?}: SENTRY_UNIT in SC_UNITS (units_manager.cpp:570)"
        );
        assert!(items.iter().any(|item| item.id == ItemId::Done));
    }

    // The item is the `ORDER_AWAIT`/`ORDER_SENTRY` toggle: other orders drop it.
    let id = spawn(&mut state, UnitType::Tank);
    let mut tank = state.snapshot().unit(id).expect("танк").clone();
    for order in [UnitOrder::Move, UnitOrder::Fire, UnitOrder::Build] {
        tank.orders = order;
        assert!(
            !items_for(StateRef::from(&state), &tank)
                .iter()
                .any(|item| item.id == ItemId::Sentry),
            "{order:?}: sentry is only offered on AWAIT/SENTRY"
        );
    }
    tank.orders = UnitOrder::Await;
    assert!(items_for(StateRef::from(&state), &tank)
        .iter()
        .any(|item| item.id == ItemId::Sentry));
}

#[test]
fn layout_follows_cpp_geometry_and_stays_in_map() {
    let area = PixelRect::new(180, 18, 448, 448);
    let rect = UnitMenu::layout((400, 200), 4, area, 64);

    assert_eq!(rect.width, BUTTON_WIDTH + 6);
    assert_eq!(rect.height, BUTTON_HEIGHT * 4 + 5 * 3);
    assert_eq!(rect.ulx, 400);
    assert_eq!(rect.uly, 200 - rect.height / 2);

    // Right edge: shift left by width + one cell (`Gfx_ZoomLevel`).
    let rect = UnitMenu::layout((area.lrx() - 2, 100), 4, area, 64);
    assert_eq!(rect.ulx, area.lrx() - 2 - (BUTTON_WIDTH + 6) - 64);

    // The bottom edge is pinned to the map window.
    let rect = UnitMenu::layout((300, area.lry() - 2), 6, area, 64);
    assert_eq!(rect.lry(), area.lry());
}

#[test]
fn buttons_are_stacked_with_three_pixel_gap() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let unit = state.snapshot().unit(id).expect("танк").clone();
    let menu = UnitMenu::new(
        StateRef::from(&state),
        &unit,
        (400, 200),
        PixelRect::new(180, 18, 448, 448),
        64,
    )
    .expect("меню танка");

    assert_eq!(menu.button_rect(0).ulx, menu.rect.ulx + 3);
    assert_eq!(menu.button_rect(0).uly, menu.rect.uly + 3);

    for index in 1..menu.items.len() {
        assert_eq!(
            menu.button_rect(index).uly,
            menu.button_rect(index - 1).uly + BUTTON_HEIGHT + MARGIN
        );
    }
}

#[test]
fn hotkey_uses_position_then_first_letter() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let unit = state.snapshot().unit(id).expect("танк").clone();
    let menu = UnitMenu::new(
        StateRef::from(&state),
        &unit,
        (400, 200),
        PixelRect::new(180, 18, 448, 448),
        64,
    )
    .expect("меню");

    // '8' — the `sentry` position.
    assert_eq!(menu.key(Key::Char('8')), Some(MenuKey::Item(2)));
    // 'D' — the first letter of `Done`.
    assert_eq!(menu.key(Key::Char('d')), Some(MenuKey::Item(3)));
    assert_eq!(menu.key(Key::Escape), Some(MenuKey::Close));
    assert_eq!(menu.key(Key::Enter), None, "Enter в C++ попапе не работает");
    assert_eq!(
        menu.key(Key::Down),
        None,
        "стрелки в C++ попапе не работают"
    );
}

#[test]
fn disabled_item_is_not_activated_by_click_or_key() {
    // Menu with a disabled item: in C++ a button without a handler does not react
    // (we only have `activate` of the repair shop left).
    let menu = UnitMenu {
        unit: UnitId(1),
        items: vec![
            UnitMenuItem::new(ItemId::Activate, "activate", '1', false)
                .disabled("RepairShopMenu не портирован"),
            UnitMenuItem::new(ItemId::Done, "Done", '9', false),
        ],
        rect: UnitMenu::layout((400, 200), 2, PixelRect::new(180, 18, 448, 448), 64),
        hover: None,
    };

    let rect = menu.button_rect(0);
    let centre = (rect.ulx + 1, rect.uly + 1);

    assert_eq!(
        menu_event(&menu, crate::ui::InputEvent::MouseClick(centre.0, centre.1)),
        MenuEvent::None,
        "отключённый пункт не срабатывает"
    );
    assert_eq!(
        menu_event(&menu, crate::ui::InputEvent::Key(Key::Char('1'))),
        MenuEvent::None
    );
    // An enabled item triggers.
    let done = menu.button_rect(1);
    assert_eq!(
        menu_event(
            &menu,
            crate::ui::InputEvent::MouseClick(done.ulx + 1, done.uly + 1)
        ),
        MenuEvent::Item(1)
    );
    // A click outside the menu — close.
    assert_eq!(
        menu_event(&menu, crate::ui::InputEvent::MouseClick(1, 1)),
        MenuEvent::Close
    );
}

#[test]
fn sentry_click_produces_p1_order() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let command = p1_order(
        StateRef::from(&state),
        id,
        UnitOrder::Sentry,
        UnitOrderState::ExecutingOrder,
    )
    .expect("приказ");

    match command {
        max_core::input::Command::Order(packet) => {
            assert_eq!(packet.unit, id);
            match packet.payload {
                max_core::input::OrderPayload::P1(p1) => {
                    assert_eq!(p1.order, UnitOrder::Sentry);
                    assert_eq!(p1.state, UnitOrderState::ExecutingOrder);
                }
                other => panic!("ожидался P1, получен {other:?}"),
            }
        }
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // Application: the order reaches the unit (`events::apply_command`).
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);
    let command = p1_order(
        StateRef::from(&state),
        id,
        UnitOrder::Sentry,
        UnitOrderState::ExecutingOrder,
    )
    .expect("приказ");
    state.apply_now(command.clone());
    assert_eq!(
        state.snapshot().unit(id).expect("танк").orders,
        UnitOrder::Sentry
    );
    assert_eq!(
        state.snapshot().unit(id).expect("танк").state,
        UnitOrderState::ExecutingOrder
    );
}

/// The `Manual`/`sentry` handlers reset `disabled_reaction_fire`; the field rides
/// packet 08, whose processor is selected by the new order (`Remote_Init`,
/// `remote.cpp:661-724`). The payload level must match that order, otherwise
/// `events::apply_packet_08` rejects the packet as malformed (`:311`).
#[test]
fn reaction_fire_order_matches_the_processor_of_the_new_order() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::Tank);

    // `ORDER_SENTRY` — P1 (`Remote_OrderProcessor1_Write`, `remote.cpp:371`).
    let sentry = order_with_reaction_fire(
        StateRef::from(&state),
        id,
        UnitOrder::Sentry,
        UnitOrderState::ExecutingOrder,
        false,
    )
    .expect("приказ");

    match &sentry {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P1(p1) => {
                assert_eq!(p1.order, UnitOrder::Sentry);
                assert_eq!(p1.state, UnitOrderState::ExecutingOrder);
                assert!(
                    !p1.disabled_reaction_fire,
                    "sentry-клик сбрасывает Manual-флаг"
                );
            }
            other => panic!("ожидался P1, получен {other:?}"),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }

    // `ORDER_AWAIT` — P3 (`Remote_OrderProcessor3_Write`, `remote.cpp:443`): the
    // serialized level follows the order byte (`read_order_payload`), so a P1 here
    // would leave the machine truncated/malformed.
    let await_order = order_with_reaction_fire(
        StateRef::from(&state),
        id,
        UnitOrder::Await,
        UnitOrderState::ExecutingOrder,
        true,
    )
    .expect("приказ");

    match &await_order {
        max_core::input::Command::Order(packet) => {
            assert!(
                matches!(&packet.payload, max_core::input::OrderPayload::P3(_)),
                "ORDER_AWAIT идёт P3 (Remote_Init), получен {:?}",
                packet.payload.level()
            );
            assert_eq!(
                packet.payload.p1().map(|p1| p1.disabled_reaction_fire),
                Some(true),
                "флаг едет в общих полях процессора"
            );
        }
        other => panic!("ожидался Order, получен {other:?}"),
    }

    assert_eq!(
        state.apply_now(await_order),
        max_core::events::ApplyOutcome::Applied,
        "Manual снимает sentry (SENTRY → AWAIT) приказом, а не malformed-пакетом"
    );
    assert_eq!(
        state.snapshot().unit(id).expect("танк").orders,
        UnitOrder::Await
    );
    assert!(
        state
            .snapshot()
            .unit(id)
            .expect("танк")
            .disabled_reaction_fire
    );
}

#[test]
fn repair_mode_click_needs_cargo_and_sets_parent() {
    let mut state = test_state();
    let repair = spawn(&mut state, UnitType::RepairUnit);
    let tank = spawn(&mut state, UnitType::Tank);

    state.unit_mut(repair).expect("repair").storage = 0;

    let error = cursor_mode_click(StateRef::from(&state), repair, tank, CURSOR_REPAIR)
        .expect_err("нет груза");
    assert!(error.contains("storage"), "сообщение об отсутствии груза");

    state.unit_mut(repair).expect("repair").storage = 3;

    let command = cursor_mode_click(StateRef::from(&state), repair, tank, CURSOR_REPAIR)
        .expect("приказ")
        .expect("не пусто");

    state.apply_now(command.clone());
    let unit = state.snapshot().unit(repair).expect("repair");
    assert_eq!(unit.orders, UnitOrder::Repair);
    assert_eq!(unit.parent_unit, Some(tank));
}

#[test]
fn enter_mode_click_orders_move_to_unit() {
    let mut state = test_state();
    let tank = spawn(&mut state, UnitType::Tank);
    let transport = spawn(&mut state, UnitType::ArmouredPersonnelCarrier);

    state.unit_mut(transport).expect("транспорт").grid = Point::new(25, 22);
    state.unit_mut(tank).expect("танк").grid = Point::new(22, 22);

    let command = enter_mode_click(StateRef::from(&state), tank, transport).expect("приказ");

    match &command {
        max_core::input::Command::Order(packet) => {
            assert_eq!(packet.unit, tank);
        }
        other => panic!("ожидался Order, получен {other:?}"),
    }

    state.apply_now(command.clone());
    let unit = state.snapshot().unit(tank).expect("танк");
    assert_eq!(unit.orders, UnitOrder::MoveToUnit);
    assert_eq!(
        state.snapshot().order_data(tank).move_to,
        Point::new(25, 22),
        "цель — клетка транспорта"
    );
}

#[test]
fn factory_with_ready_unit_has_no_menu() {
    let mut state = test_state();
    let id = spawn(&mut state, UnitType::LightVehiclePlant);
    let mut unit = state.snapshot().unit(id).expect("завод").clone();
    unit.state = UnitOrderState::UnitReady;

    assert!(items_for(StateRef::from(&state), &unit).is_empty());
    assert!(UnitMenu::new(
        StateRef::from(&state),
        &unit,
        (400, 200),
        PixelRect::new(180, 18, 448, 448),
        64
    )
    .is_none());
}

/// The packet-08 payload level follows the *new* order (`Remote_Init`,
/// `remote.cpp:661-724`): `ORDER_BUILD` and `ORDER_CLEAR` map to processor 4
/// (`:686-692`), whose tail carries the unit's build fields
/// (`Remote_OrderProcessor4_Write`, `:484-500`). A P1 body under those order
/// bytes is rejected by the core as malformed (`events::apply_packet_08`, `:311`)
/// and the wire decoder reads fields the encoder never wrote
/// (`read_order_payload`), so the menu builders must emit P4.
#[test]
fn build_and_clear_orders_ride_the_p4_processor() {
    let mut state = test_state();
    let builder = spawn(&mut state, UnitType::Constructor);
    let queue = vec![UnitType::TrainingHall];

    // `stop` — `GameManager_SelectBuildSite` (`game_manager.cpp:3548-3552`):
    // `ORDER_BUILD`/`ORDER_STATE_BUILD_CANCEL` with the retained queue.
    if let Some(unit) = state.unit_mut(builder) {
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_list = queue.clone();
        unit.build_time = 3;
        unit.build_rate = 2;
        unit.repeat_build = true;
    }

    let stop = order_for_unit(
        StateRef::from(&state),
        builder,
        UnitOrder::Build,
        UnitOrderState::BuildCancel,
    )
    .expect("stop-приказ");
    let p4 = p4_payload(&stop);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::BuildCancel);
    assert_eq!(p4.p3.p2.p1.prior_order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.prior_state, UnitOrderState::BuildInProgress);
    assert_eq!(p4.build_list, queue, "stop сохраняет очередь постройки");
    assert_eq!(p4.build_time, 3, "build_time едет P4-хвостом");
    assert_eq!(p4.build_rate, 2);
    assert!(p4.repeat_build);

    let decoded = round_trip(&stop);
    assert_eq!(decoded, stop, "08/P4 переживает encode/decode");
    assert_eq!(
        state.apply_now(decoded),
        max_core::events::ApplyOutcome::Applied,
        "ядро принимает ORDER_BUILD/BUILD_CANCEL (не malformed)"
    );
    let unit = state.snapshot().unit(builder).expect("строитель");
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, UnitOrderState::BuildCancel);
    assert_eq!(unit.build_list, queue, "очередь не потеряна и на приёме");

    // `start` — `UnitInfo::BuildOrder` (`unitinfo.cpp:1380-1389`):
    // `ORDER_BUILD`/`ORDER_STATE_INIT` resumes the same construction.
    let start = order_for_unit(
        StateRef::from(&state),
        builder,
        UnitOrder::Build,
        UnitOrderState::Init,
    )
    .expect("start-приказ");
    let p4 = p4_payload(&start);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::Init);
    assert_eq!(p4.p3.p2.p1.prior_order, UnitOrder::Build);
    assert_eq!(p4.p3.p2.p1.prior_state, UnitOrderState::BuildCancel);
    assert_eq!(p4.build_list, queue, "start продолжает сохранённую очередь");
    assert_eq!(p4.build_time, 3);

    // A mobile builder would place a site on `ORDER_BUILD`/`INIT`
    // (`events::apply_packet_08`), so the receive side is checked on a copy.
    let mut received = state.clone();
    let decoded = round_trip(&start);
    assert_eq!(decoded, start, "08/P4 переживает encode/decode");
    assert_eq!(
        received.apply_now(decoded),
        max_core::events::ApplyOutcome::Applied,
        "ядро принимает ORDER_BUILD/INIT (не malformed)"
    );
    let unit = received.snapshot().unit(builder).expect("строитель");
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(unit.build_list, queue);

    // `remove` — `UnitsManager_Popup_OnClick_StopRemove`
    // (`units_manager.cpp:1092-1109`) stages the rubble parent and `build_time`
    // before `ORDER_CLEAR`/`INIT`.
    let bulldozer = spawn(&mut state, UnitType::Bulldozer);
    let rubble = spawn(&mut state, UnitType::SmallRubble);

    if let Some(unit) = state.unit_mut(bulldozer) {
        unit.parent_unit = Some(rubble);
        unit.build_time = 1;
    }

    let clear = clear_order(StateRef::from(&state), bulldozer).expect("clear-приказ");
    let p4 = p4_payload(&clear);
    assert_eq!(p4.p3.p2.p1.order, UnitOrder::Clear);
    assert_eq!(p4.p3.p2.p1.state, UnitOrderState::Init);
    assert_eq!(p4.p3.p2.parent_unit, Some(rubble), "parent — обломки");
    assert_eq!(p4.build_time, 1, "build_time едет P4-хвостом");
    // The P4 tail is the unit's own field set (`Remote_OrderProcessor4_Write`),
    // not a value invented by the handler: `clear` does not touch `move_to`.
    assert_eq!(
        p4.p3.move_to,
        state.snapshot().order_data(bulldozer).move_to,
        "move_to — поле юнита"
    );

    let decoded = round_trip(&clear);
    assert_eq!(decoded, clear, "08/P4 переживает encode/decode");
    assert_eq!(
        state.apply_now(decoded),
        max_core::events::ApplyOutcome::Applied,
        "ядро принимает ORDER_CLEAR (не malformed)"
    );
    let unit = state.snapshot().unit(bulldozer).expect("бульдозер");
    assert_eq!(unit.orders, UnitOrder::Clear);
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(unit.build_time, 1);
    assert_eq!(unit.parent_unit, Some(rubble));
}

/// The `P4` payload of an order command (panics for any other level).
fn p4_payload(command: &max_core::input::Command) -> &max_core::input::PayloadP4 {
    match command {
        max_core::input::Command::Order(packet) => match &packet.payload {
            max_core::input::OrderPayload::P4(p4) => p4,
            other => panic!("ожидался P4, получен {other:?}"),
        },
        other => panic!("ожидался Order, получен {other:?}"),
    }
}

/// Encodes the command to the wire and decodes it back (`08`), asserting the
/// receiver consumed the whole body — the shape is derived from the order byte
/// (`read_order_payload`).
fn round_trip(command: &max_core::input::Command) -> max_core::input::Command {
    let mut writer = max_net::Writer::new();
    max_net::wire::encode_command(command, &mut writer).expect("08 кодируется");
    let bytes = writer.finish();
    let mut reader = max_net::Reader::new(&bytes);
    let decoded = max_net::wire::decode_command(0x08, &mut reader)
        .expect("декодер 08 читает тело по байту приказа");
    reader.finish().expect("тело 08 прочитано до конца");
    decoded
}

// ---------------------------------------------------------------------------
// Global command hotkeys — `GameManager_ProcessPopupMenuInput`
// ---------------------------------------------------------------------------

#[test]
fn command_key_matches_position_and_caption_initial() {
    let mut state = test_state();
    let tank = spawn(&mut state, UnitType::Tank);
    let unit = state.snapshot().unit(tank).expect("танк").clone();
    let items = items_for(StateRef::from(&state), &unit);

    let index = |key| item_index_by_key(&items, key);

    // Positions, exactly as the oracle help lists them (`_ceb6`): 3 attack,
    // 5 enter, 8 sentry, 9 done.
    assert_eq!(items[index('3').expect("3")].id, ItemId::Attack);
    assert_eq!(items[index('5').expect("5")].id, ItemId::Enter);
    assert_eq!(items[index('8').expect("8")].id, ItemId::Sentry);
    assert_eq!(items[index('9').expect("9")].id, ItemId::Done);

    // The label initials: A attack, E enter, S sentry, D Done.
    assert_eq!(items[index('a').expect("a")].id, ItemId::Attack);
    assert_eq!(items[index('E').expect("E")].id, ItemId::Enter);
    assert_eq!(items[index('s').expect("s")].id, ItemId::Sentry);
    assert_eq!(items[index('d').expect("d")].id, ItemId::Done);

    assert_eq!(index('z'), None, "no item starts with Z");
}

#[test]
fn command_key_scan_is_per_item_like_cpp() {
    // `GameManager_ProcessPopupMenuInput` checks, for each button in display order,
    // its position **or** the caption initial. With a route the tank menu has
    // `stop` (position 7, caption `s`) before `sentry` (position 8, caption `s`), so
    // `S` reaches `stop` — the oracle quirk, not the port's.
    let mut state = test_state();
    let tank = spawn(&mut state, UnitType::Tank);
    if let Some(unit) = state.unit_mut(tank) {
        unit.path = Some(max_core::unit::UnitPath::Builder(
            max_core::unit::BuilderPath::default(),
        ));
    }
    let unit = state.snapshot().unit(tank).expect("танк").clone();
    let items = items_for(StateRef::from(&state), &unit);

    assert!(
        items.iter().any(|item| item.id == ItemId::Stop),
        "stop item needs a plotted route"
    );
    assert_eq!(
        items[item_index_by_key(&items, 's').expect("S")].id,
        ItemId::Stop,
        "earlier caption initial wins over the later position (C++ per-button scan)"
    );
    assert_eq!(
        items[item_index_by_key(&items, '8').expect("8")].id,
        ItemId::Sentry,
        "the position still reaches sentry"
    );

    // Mine layer: `place` (P, position 1) and `remove` (R, position 0 → last).
    let layer = spawn(&mut state, UnitType::MineLayer);
    let layer_unit = state.snapshot().unit(layer).expect("minelayer").clone();
    let layer_items = items_for(StateRef::from(&state), &layer_unit);
    assert_eq!(
        layer_items[item_index_by_key(&layer_items, 'p').expect("P")].id,
        ItemId::PlaceMine
    );
    assert_eq!(
        layer_items[item_index_by_key(&layer_items, 'r').expect("R")].id,
        ItemId::RemoveMine
    );
}

#[test]
fn command_keys_follow_the_cpp_order_state_gate() {
    let mut state = test_state();
    let tank = spawn(&mut state, UnitType::Tank);
    let mut unit = state.snapshot().unit(tank).expect("танк").clone();

    unit.orders = UnitOrder::Await;
    unit.state = UnitOrderState::ExecutingOrder;
    assert!(accepts_command_keys(&unit), "Await accepts keys");

    unit.orders = UnitOrder::Sentry;
    assert!(accepts_command_keys(&unit), "Sentry accepts keys");

    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    assert!(!accepts_command_keys(&unit), "Move/INIT refuses keys");
    unit.state = UnitOrderState::ExecutingOrder;
    assert!(accepts_command_keys(&unit), "Move/EXECUTING accepts keys");

    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::Init;
    assert!(!accepts_command_keys(&unit), "Build/INIT refuses keys");
    unit.state = UnitOrderState::BuildInProgress;
    assert!(
        accepts_command_keys(&unit),
        "Build/BUILD_IN_PROGRESS accepts keys"
    );

    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::Init;
    assert!(!accepts_command_keys(&unit), "PowerOn/INIT refuses keys");
    unit.state = UnitOrderState::ExecutingOrder;
    assert!(
        accepts_command_keys(&unit),
        "PowerOn/EXECUTING accepts keys"
    );

    unit.orders = UnitOrder::Clear;
    unit.state = UnitOrderState::BuildClearing;
    assert!(
        !accepts_command_keys(&unit),
        "Clear/BUILD_CLEARING refuses keys"
    );
    unit.state = UnitOrderState::InProgress;
    assert!(
        accepts_command_keys(&unit),
        "Clear/IN_PROGRESS accepts keys"
    );

    unit.orders = UnitOrder::Disable;
    assert!(!accepts_command_keys(&unit), "ORDER_DISABLE refuses keys");

    // `MOBILE_LAND_UNIT` in `ORDER_STATE_UNIT_READY` (`game_manager.cpp:2618-2619`).
    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::UnitReady;
    assert!(
        !accepts_command_keys(&unit),
        "a ready ground unit refuses keys"
    );
}

/// The QoL double-click target — the oracle popup item of hotkey `1` by unit
/// type (`UnitsManager_Popup_Init*`, `units_manager.cpp:816-1058`).
#[test]
fn direct_double_click_screen_follows_the_oracle_first_item() {
    let screen = |unit_type: UnitType| {
        let mut state = test_state();
        let id = spawn(&mut state, unit_type);
        let unit = state.snapshot().unit(id).expect("unit").clone();

        direct_screen(&unit)
    };

    for unit_type in [
        UnitType::Engineer,
        UnitType::Constructor,
        UnitType::Shipyard,
        UnitType::LightVehiclePlant,
        UnitType::HeavyVehiclePlant,
        UnitType::AirUnitsPlant,
        UnitType::TrainingHall,
    ] {
        assert_eq!(
            screen(unit_type),
            Some(DirectScreen::Build),
            "{unit_type:?}: the first item is Build"
        );
    }

    for unit_type in [
        UnitType::Barracks,
        UnitType::Depot,
        UnitType::Hangar,
        UnitType::Dock,
        UnitType::ArmouredPersonnelCarrier,
        UnitType::SeaTransport,
        UnitType::AirTransport,
    ] {
        assert_eq!(
            screen(unit_type),
            Some(DirectScreen::RepairShop),
            "{unit_type:?}: the first item is Activate"
        );
    }

    assert_eq!(
        screen(UnitType::MiningStation),
        Some(DirectScreen::Allocate),
        "MININGST: the first item is allocate"
    );

    for unit_type in [
        UnitType::Tank,
        UnitType::Scout,
        UnitType::Surveyor,
        UnitType::RepairUnit,
        UnitType::GoldRefinery,
        UnitType::ResearchCentre,
        UnitType::EcoSphere,
        UnitType::SupplyTruck,
        UnitType::PowerGenerator,
        UnitType::Infiltrator,
    ] {
        assert_eq!(
            screen(unit_type),
            None,
            "{unit_type:?}: no direct screen, the command menu stays"
        );
    }
}

/// The state gates of [`direct_screen`]: the direct screen opens only when the
/// oracle would register the menu-opening item.
#[test]
fn direct_double_click_screen_respects_the_oracle_item_gates() {
    let mut state = test_state();
    let factory = spawn(&mut state, UnitType::LightVehiclePlant);
    let mut unit = state.snapshot().unit(factory).expect("factory").clone();

    unit.state = UnitOrderState::UnitReady;
    assert_eq!(
        direct_screen(&unit),
        None,
        "a ready factory launches the unit"
    );

    let mut state = test_state();
    let builder = spawn(&mut state, UnitType::Constructor);
    let mut unit = state.snapshot().unit(builder).expect("builder").clone();

    unit.orders = UnitOrder::Build;
    unit.state = UnitOrderState::BuildInProgress;
    assert_eq!(
        direct_screen(&unit),
        None,
        "a building builder offers stop, not Build"
    );
    unit.state = UnitOrderState::BuildCancel;
    assert_eq!(
        direct_screen(&unit),
        Some(DirectScreen::Build),
        "a cancelled build offers Build again"
    );

    // The builder has finished and is leaving the completed site: the exit order
    // runs as `Activate`/`InTransition` or `AwaitTapePositioning` — the popup
    // registers Build again, but the second click must not reopen BuildMenu.
    unit.orders = UnitOrder::Activate;
    unit.state = UnitOrderState::InTransition;
    assert_eq!(
        direct_screen(&unit),
        None,
        "the builder leaving its completed site must not reopen Build"
    );
    unit.orders = UnitOrder::AwaitTapePositioning;
    unit.state = UnitOrderState::TapePositioningDeinit;
    assert_eq!(
        direct_screen(&unit),
        None,
        "the constructor driving off the site must not reopen Build"
    );

    unit.orders = UnitOrder::Disable;
    unit.state = UnitOrderState::ExecutingOrder;
    assert_eq!(
        direct_screen(&unit),
        None,
        "ORDER_DISABLE does not open the command menu"
    );

    for unit_type in [
        UnitType::Hangar,
        UnitType::Dock,
        UnitType::Depot,
        UnitType::Barracks,
        UnitType::AirTransport,
        UnitType::SeaTransport,
        UnitType::ArmouredPersonnelCarrier,
    ] {
        let mut state = test_state();
        let id = spawn(&mut state, unit_type);
        let mut unit = state.snapshot().unit(id).expect("shop").clone();

        unit.orders = UnitOrder::PowerOff;
        assert_eq!(
            direct_screen(&unit),
            None,
            "{unit_type:?}: a powered-off shop offers start, not Activate"
        );
    }

    let mut state = test_state();
    let mine = spawn(&mut state, UnitType::MiningStation);
    let mut unit = state.snapshot().unit(mine).expect("mine").clone();

    unit.orders = UnitOrder::PowerOff;
    assert_eq!(
        direct_screen(&unit),
        None,
        "a powered-off mine offers start, not allocate"
    );
}
