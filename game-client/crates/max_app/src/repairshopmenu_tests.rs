use super::*;
use max_core::enums::TeamClan;
use max_core::team::TeamId;
use max_core::universe::{GameUniverse, LocalDispatcher, StateRef};

type World = GameUniverse<LocalDispatcher>;

fn test_state() -> World {
    let mut state = World::default();
    *state.team_units_mut(TeamId::RED).expect("RED economy") =
        max_core::team::TeamUnits::with_clan(TeamClan::Random);
    state
}

fn spawn(state: &mut World, unit_type: UnitType, grid: max_core::geo::Point) -> UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);

    state
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("unit spawned")
}

/// A snapshot copy of a unit (the read view of the facade).
fn unit(state: &World, id: UnitId) -> max_core::unit::UnitInfo {
    StateRef::from(state).unit(id).expect("unit").clone()
}

/// `UnitInfo::ProcessLoading` hold state: `ORDER_IDLE`/`STORE`, parent = carrier.
fn store(state: &mut World, carrier: UnitId, cargo: UnitId) {
    let unit = state.unit_mut(cargo).expect("stored unit");

    unit.orders = UnitOrder::Idle;
    unit.state = max_core::enums::UnitOrderState::Store;
    unit.parent_unit = Some(carrier);
}

/// Puts raw materials into the shop complex: the aggregate `Complex` field alone
/// is not the stock — `Complex::GetCargoInfo` sums the member buildings, so a
/// `MaterialStorage` joins the complex first.
fn stock_complex(state: &mut World, shop: UnitId, raw: i32) -> max_core::team::ComplexId {
    let shop_unit = unit(state, shop);
    let size = if shop_unit.is_quad() { 2 } else { 1 };
    let storage = spawn(
        state,
        UnitType::MaterialStorage,
        max_core::geo::Point::new(shop_unit.grid.x + size, shop_unit.grid.y),
    );
    let complex = shop_unit.complex.expect("stationary shop joins a complex");

    assert_eq!(unit(state, storage).complex, Some(complex));

    if raw > 0 {
        state.complex_transfer(TeamId::RED, complex, raw, 0, 0);
    }

    complex
}

/// A hangar with one stored fighter, a complex stock, a damaged and unarmed
/// fighter and a pending team upgrade: every shop button is viable.
fn ready_hangar() -> (World, UnitId, UnitId) {
    let mut state = test_state();
    let hangar = spawn(
        &mut state,
        UnitType::Hangar,
        max_core::geo::Point::new(10, 10),
    );
    stock_complex(&mut state, hangar, 40);
    let fighter = spawn(
        &mut state,
        UnitType::Fighter,
        max_core::geo::Point::new(14, 12),
    );

    store(&mut state, hangar, fighter);

    {
        let unit = state.unit_mut(fighter).expect("fighter");

        unit.ammo = 0;
        unit.hits = 4;
    }
    state
        .team_units_mut(TeamId::RED)
        .expect("RED economy")
        .current_unit_values_mut(UnitType::Fighter as u16)
        .hits += 10;

    (state, hangar, fighter)
}

fn carrier_with_units(
    unit_type: UnitType,
    cargo_type: UnitType,
    count: usize,
) -> (World, UnitId, Vec<UnitId>) {
    let mut state = test_state();
    let carrier = spawn(&mut state, unit_type, max_core::geo::Point::new(22, 22));
    let mut cargo = Vec::new();

    for index in 0..count {
        let id = spawn(
            &mut state,
            cargo_type,
            max_core::geo::Point::new(30 + index as i16, 30),
        );
        store(&mut state, carrier, id);
        cargo.push(id);
    }

    (state, carrier, cargo)
}

/// `RepairShopMenu::RepairShopMenu` (`repairshopmenu.cpp:384-424`): the six
/// generic slots in a 3×2 grid and the four `HANGAR` slots in a 2×2 grid.
#[test]
fn slot_rects_match_the_oracle_layout() {
    let (state, carrier, _) =
        carrier_with_units(UnitType::ArmouredPersonnelCarrier, UnitType::Infantry, 1);
    let menu = RepairShopMenu::new(StateRef::from(&state), carrier).expect("menu");
    assert_eq!(menu.slots_per_screen, SLOTS_PER_SCREEN);
    assert!(!menu.is_hangar);
    assert!(!menu.is_shop, "a transport has no shop buttons");

    // `slot_window_ulx = (index % 3) * 155 + 17`, `uly = (index / 3) * 235 + 9`.
    assert_eq!(menu.slot_image_rect(0), PixelRect::new(17, 9, 128, 128));
    assert_eq!(menu.slot_image_rect(1), PixelRect::new(172, 9, 128, 128));
    assert_eq!(menu.slot_image_rect(2), PixelRect::new(327, 9, 128, 128));
    assert_eq!(menu.slot_image_rect(3), PixelRect::new(17, 244, 128, 128));
    assert_eq!(menu.slot_image_rect(5), PixelRect::new(327, 244, 128, 128));
    // `unit_stats_bounds = (ulx + 3, uly + 140)-(ulx + 125, uly + 170)`.
    assert_eq!(menu.slot_stats_rect(0), PixelRect::new(20, 149, 122, 30));
    // `button_activate` at `stats.ulx - 12`, `stats.uly + 42`.
    assert_eq!(menu.activate_rect(0), PixelRect::new(8, 191, 70, 21));
    // `Reload` at `stats.uly + 67`, `Repair`/`Upgrade` at `stats.ulx + 63`.
    assert_eq!(menu.reload_rect(0), PixelRect::new(8, 216, 70, 21));
    assert_eq!(menu.repair_rect(0), PixelRect::new(83, 191, 70, 21));
    assert_eq!(menu.upgrade_rect(0), PixelRect::new(83, 216, 70, 21));

    // `HANGAR`: `ulx = (index & 1) * 226 + 18`, `uly = (index / 2) * 235 + 9`,
    // picture 200×128, stats at `ulx + 38`.
    let (state, hangar, _) = carrier_with_units(UnitType::Hangar, UnitType::Fighter, 1);
    let menu = RepairShopMenu::new(StateRef::from(&state), hangar).expect("hangar menu");
    assert_eq!(menu.slots_per_screen, HANGAR_SLOTS_PER_SCREEN);
    assert!(menu.is_shop, "a hangar owns the shop buttons");
    assert_eq!(menu.slot_image_rect(0), PixelRect::new(18, 9, 200, 128));
    assert_eq!(menu.slot_image_rect(1), PixelRect::new(244, 9, 200, 128));
    assert_eq!(menu.slot_image_rect(2), PixelRect::new(18, 244, 200, 128));
    assert_eq!(menu.slot_stats_rect(0), PixelRect::new(56, 149, 122, 30));
    assert_eq!(menu.activate_rect(0), PixelRect::new(44, 191, 70, 21));
    assert_eq!(menu.reload_rect(0), PixelRect::new(44, 216, 70, 21));
    assert_eq!(menu.repair_rect(0), PixelRect::new(119, 191, 70, 21));
    assert_eq!(menu.upgrade_rect(0), PixelRect::new(119, 216, 70, 21));
}

/// `RepairShopMenu_OnClick_UpArrow`/`DownArrow` (`:918-942`) page by
/// `unit_slots_per_screen`; `UpdateButtons` (`:1008-1025`) disables the arrows
/// at the ends.
#[test]
fn arrows_page_by_slots_per_screen() {
    let (state, carrier, cargo) =
        carrier_with_units(UnitType::ArmouredPersonnelCarrier, UnitType::Infantry, 7);
    let mut menu = RepairShopMenu::new(StateRef::from(&state), carrier).expect("menu");

    // `Access_IsHeldByUnit` walks the mobile list from `Begin()`; the list is
    // `PushFront`-ed (`UnitInfo::AddToDrawList`), so slot 0 is the unit loaded
    // **last** and the oldest stored unit is at the end of the list.
    let order: Vec<UnitId> = cargo.iter().rev().copied().collect();

    assert!(!menu.can_page_up(), "first page — up is off");
    assert!(menu.can_page_down());
    assert_eq!(menu.visible_unit(0), Some(order[0]));

    menu.page_down();
    assert_eq!(menu.slot_index, SLOTS_PER_SCREEN);
    assert!(menu.can_page_up());
    assert!(
        !menu.can_page_down(),
        "7 units — the second page is the last"
    );
    assert_eq!(menu.visible_unit(0), Some(order[6]));
    assert_eq!(menu.visible_unit(1), None);

    // A click on the down arrow on the last page changes nothing (`:937`).
    let before = menu.slot_index;
    assert_eq!(
        menu.click(
            StateRef::from(&state),
            PAGE_DOWN_RECT.ulx + 1,
            PAGE_DOWN_RECT.uly + 1
        ),
        RepairShopAction::None
    );
    assert_eq!(menu.slot_index, before);

    menu.page_up();
    assert_eq!(menu.slot_index, 0);
    menu.page_up();
    assert_eq!(menu.slot_index, 0, "up is clipped at zero (`:925`)");
}

/// `RepairShopSlot_OnClick_Activate` (`:737-745`): the button of a slot releases
/// **that** stored unit, not the first one.
#[test]
fn activate_button_targets_the_slot_unit() {
    let (state, carrier, cargo) =
        carrier_with_units(UnitType::ArmouredPersonnelCarrier, UnitType::Infantry, 3);
    let mut menu = RepairShopMenu::new(StateRef::from(&state), carrier).expect("menu");
    let order: Vec<UnitId> = cargo.iter().rev().copied().collect();

    for slot in 0..3 {
        let rect = menu.activate_rect(slot);
        assert_eq!(
            menu.click(StateRef::from(&state), rect.ulx + 1, rect.uly + 1),
            RepairShopAction::Activate(order[slot]),
            "slot {slot}"
        );
    }

    // The `1..6` hotkeys are the headless extension of the same action.
    assert_eq!(
        menu.key(StateRef::from(&state), Key::Char('2')),
        RepairShopAction::Activate(order[1])
    );
    assert_eq!(
        menu.key(StateRef::from(&state), Key::Escape),
        RepairShopAction::Done
    );
    assert_eq!(
        menu.key(StateRef::from(&state), Key::Char('?')),
        RepairShopAction::Help
    );
    assert_eq!(
        menu.click(StateRef::from(&state), DONE_RECT.ulx + 1, DONE_RECT.uly + 1),
        RepairShopAction::Done
    );
    assert_eq!(
        menu.click(StateRef::from(&state), HELP_RECT.ulx + 1, HELP_RECT.uly + 1),
        RepairShopAction::Help
    );

    // A click on the picture/stats area is no action (the oracle has only the
    // button handler).
    assert_eq!(
        menu.click(StateRef::from(&state), 50, 50),
        RepairShopAction::None
    );
}

/// `RepairShopSlot_OnClick_Reload`/`Repair`/`Upgrade` (`:747-790`) and the
/// `… All` handlers (`:854-906`): each button reports its own action for the
/// stored unit of the slot, and the `All` variants report the list-wide ones.
#[test]
fn shop_buttons_dispatch_reload_repair_and_upgrade() {
    let (state, hangar, fighter) = ready_hangar();
    let mut menu = RepairShopMenu::new(StateRef::from(&state), hangar).expect("hangar menu");

    assert!(menu.is_reload_viable(StateRef::from(&state), fighter));
    assert!(menu.is_repair_viable(StateRef::from(&state), fighter));
    assert!(menu.is_upgrade_viable(StateRef::from(&state), fighter));

    for (rect, action) in [
        (menu.reload_rect(0), RepairShopAction::Reload(fighter)),
        (menu.repair_rect(0), RepairShopAction::Repair(fighter)),
        (menu.upgrade_rect(0), RepairShopAction::Upgrade(fighter)),
    ] {
        assert_eq!(
            menu.click(StateRef::from(&state), rect.ulx + 1, rect.uly + 1),
            action
        );
    }

    for (rect, action) in [
        (RELOAD_ALL_RECT, RepairShopAction::ReloadAll),
        (REPAIR_ALL_RECT, RepairShopAction::RepairAll),
        (UPGRADE_ALL_RECT, RepairShopAction::UpgradeAll),
    ] {
        assert_eq!(
            menu.click(StateRef::from(&state), rect.ulx + 1, rect.uly + 1),
            action
        );
    }
}

/// `RepairShopSlot::UpdateButtons` (`:331-361`): a button whose predicate is
/// false is disabled and a click does nothing.
#[test]
fn disabled_shop_buttons_report_no_action() {
    let mut state = test_state();
    let hangar = spawn(
        &mut state,
        UnitType::Hangar,
        max_core::geo::Point::new(10, 10),
    );
    stock_complex(&mut state, hangar, 40);
    let fighter = spawn(
        &mut state,
        UnitType::Fighter,
        max_core::geo::Point::new(14, 12),
    );

    store(&mut state, hangar, fighter);

    // Full ammo and full hits, no team value difference: nothing to do. The unit
    // is not an aircraft with zero speed, so `Activate` stays viable.
    let hits = unit(&state, fighter).base_values.get_attribute(ATTRIB_HITS);
    let ammo = unit(&state, fighter).base_values.get_attribute(ATTRIB_AMMO);
    {
        let unit = state.unit_mut(fighter).expect("fighter");
        unit.hits = hits as u16;
        unit.ammo = ammo as u8;
    }
    let mut menu = RepairShopMenu::new(StateRef::from(&state), hangar).expect("hangar menu");

    assert!(!menu.is_reload_viable(StateRef::from(&state), fighter));
    assert!(!menu.is_repair_viable(StateRef::from(&state), fighter));
    assert!(!menu.is_upgrade_viable(StateRef::from(&state), fighter));

    for rect in [
        menu.reload_rect(0),
        menu.repair_rect(0),
        menu.upgrade_rect(0),
        RELOAD_ALL_RECT,
        REPAIR_ALL_RECT,
        UPGRADE_ALL_RECT,
    ] {
        assert_eq!(
            menu.click(StateRef::from(&state), rect.ulx + 1, rect.uly + 1),
            RepairShopAction::None
        );
    }

    // A transport (`is_shop == false`) has no shop buttons at all.
    let mut state = test_state();
    let transport = spawn(
        &mut state,
        UnitType::SeaTransport,
        max_core::geo::Point::new(10, 10),
    );
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        max_core::geo::Point::new(12, 10),
    );

    store(&mut state, transport, tank);
    state.unit_mut(tank).expect("tank").hits = 1;

    let mut menu = RepairShopMenu::new(StateRef::from(&state), transport).expect("transport menu");
    assert!(!menu.is_shop);

    for rect in [
        menu.reload_rect(0),
        menu.repair_rect(0),
        menu.upgrade_rect(0),
    ] {
        assert_eq!(
            menu.click(StateRef::from(&state), rect.ulx + 1, rect.uly + 1),
            RepairShopAction::None
        );
    }
}

/// `RepairShopMenu` is only reachable for the repair-shop types
/// (`UnitsManager_Popup_InitRepairShops`); the four stationary shops own the shop
/// buttons, the three transports do not (`repairshopmenu.cpp:394`, `:423`).
#[test]
fn only_repair_shop_types_open_the_screen() {
    let (state, transport, _) = carrier_with_units(UnitType::SeaTransport, UnitType::Tank, 1);
    assert!(RepairShopMenu::new(StateRef::from(&state), transport).is_some());

    for (unit_type, is_shop) in [
        (UnitType::Barracks, true),
        (UnitType::Depot, true),
        (UnitType::Hangar, true),
        (UnitType::Dock, true),
        (UnitType::AirTransport, false),
        (UnitType::ArmouredPersonnelCarrier, false),
        (UnitType::SeaTransport, false),
    ] {
        assert!(is_repair_shop(unit_type), "{unit_type:?}");
        assert!(has_slot_screen(unit_type));

        let mut state = test_state();
        let shop = spawn(&mut state, unit_type, max_core::geo::Point::new(10, 10));
        let menu = RepairShopMenu::new(StateRef::from(&state), shop).expect("shop menu");

        assert_eq!(menu.is_shop, is_shop, "{unit_type:?}");
    }

    let mut state = test_state();
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        max_core::geo::Point::new(22, 22),
    );
    assert!(RepairShopMenu::new(StateRef::from(&state), tank).is_none());
    assert!(RepairShopMenu::new(StateRef::from(&state), UnitId(9999)).is_none());
}

/// `repairshopmenu.cpp:527-538`: a `HANGAR` lists the **mobile air** units, every
/// other container the **mobile land/sea** ones.
#[test]
fn the_slot_list_follows_the_container_kind() {
    let mut state = test_state();
    let hangar = spawn(
        &mut state,
        UnitType::Hangar,
        max_core::geo::Point::new(10, 10),
    );
    let fighter = spawn(
        &mut state,
        UnitType::Fighter,
        max_core::geo::Point::new(20, 20),
    );
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        max_core::geo::Point::new(22, 20),
    );

    store(&mut state, hangar, fighter);
    store(&mut state, hangar, tank);

    let menu = RepairShopMenu::new(StateRef::from(&state), hangar).expect("hangar menu");
    assert_eq!(menu.units, vec![fighter], "a hangar lists no land unit");

    let mut state = test_state();
    let depot = spawn(
        &mut state,
        UnitType::Depot,
        max_core::geo::Point::new(10, 10),
    );
    let fighter = spawn(
        &mut state,
        UnitType::Fighter,
        max_core::geo::Point::new(20, 20),
    );
    let tank = spawn(
        &mut state,
        UnitType::Tank,
        max_core::geo::Point::new(22, 20),
    );

    store(&mut state, depot, fighter);
    store(&mut state, depot, tank);

    let menu = RepairShopMenu::new(StateRef::from(&state), depot).expect("depot menu");
    assert_eq!(menu.units, vec![tank], "a depot lists no air unit");
}

/// `raw_material_in_complex` is the stock at open (`repairshopmenu.cpp:512`) and
/// the source of the material bar fill.
#[test]
fn the_menu_snapshots_the_complex_stock() {
    let (state, hangar, _) = ready_hangar();
    let menu = RepairShopMenu::new(StateRef::from(&state), hangar).expect("hangar menu");

    assert_eq!(menu.raw_in_complex, 40);
    assert_eq!(menu.complex_raw(StateRef::from(&state)), 40);
}
