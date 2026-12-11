//! Repair shop orders: `ORDER_REPAIR`/`ORDER_RELOAD`/`ORDER_UPGRADE`.
//!
//! Oracle: `UnitsManager_ProcessOrderRepair` (`units_manager.cpp:3124`),
//! `ProcessOrderReload` (`:3130`), `ProcessOrderUpgrade` (`:3228`),
//! `UnitInfo::Repair` (`unitinfo.cpp:4213`), `Reload` (`:4301`), `Upgrade`
//! (`:4339`), `UpgradeInt` (`:3969`), `GetTurnsToRepair` (`:1146`).

use super::*;
use crate::enums::TeamClan;
use crate::geo::Point;
use crate::team::TeamId;
use crate::universe::{GameUniverse, LocalDispatcher, StateRef};

type World = GameUniverse<LocalDispatcher>;

/// A one-team world; the RED economy uses the generic clan.
fn world() -> World {
    let mut world = World::default();
    *world.team_units_mut(TeamId::RED).expect("RED economy") =
        crate::team::TeamUnits::with_clan(TeamClan::Random);
    world
}

fn spawn(world: &mut World, unit_type: UnitType, grid: Point) -> UnitId {
    let flags = crate::access::unit_type_flags(unit_type);

    world
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("unit spawned")
}

/// A snapshot copy of a unit (the read view of the facade).
fn unit(world: &World, id: UnitId) -> UnitInfo {
    StateRef::from(world).unit(id).expect("unit").clone()
}

/// The stored-unit state `UnitInfo::ProcessLoading` leaves behind: the passenger
/// is `ORDER_IDLE`/`STORE` and its parent is the container.
fn store(world: &mut World, shop: UnitId, cargo: UnitId) {
    let unit = world.unit_mut(cargo).expect("stored unit");

    unit.orders = UnitOrder::Idle;
    unit.state = UnitOrderState::Store;
    unit.parent_unit = Some(shop);
}

/// `UnitsManager_SetNewOrder(&shop, ORDER_*, ORDER_STATE_INIT)` + the parent
/// staging of `RepairShopMenu::Repair`/`Reload`/`Upgrade`
/// (`repairshopmenu.cpp:693-733`).
fn stage(world: &mut World, shop: UnitId, target: UnitId, order: UnitOrder) {
    let mut shop_unit = unit(world, shop);

    shop_unit.parent_unit = Some(target);
    shop_unit.orders = order;
    shop_unit.state = UnitOrderState::Init;
    world.write_unit(shop, shop_unit);
}

fn raw(world: &World, complex: crate::team::ComplexId) -> i32 {
    StateRef::from(world)
        .get_cargo_info(TeamId::RED, complex)
        .0
        .raw
}

/// A stationary shop with a complex stock; returns the shop and its complex.
///
/// `Complex::GetCargoInfo` (`complex.cpp:136-147`) sums the **member buildings'**
/// storage, so the stock needs a `MaterialStorage` in the same complex — the
/// aggregate `Complex` field alone is not what the shop's viability reads.
fn shop_with_stock(
    world: &mut World,
    unit_type: UnitType,
    raw_stock: i32,
) -> (UnitId, crate::team::ComplexId) {
    let shop = spawn(world, unit_type, Point::new(10, 10));
    let shop_unit = unit(world, shop);
    let size = if shop_unit.is_quad() { 2 } else { 1 };
    let storage = spawn(
        world,
        UnitType::MaterialStorage,
        Point::new(shop_unit.grid.x + size, shop_unit.grid.y),
    );
    let complex = unit(world, shop)
        .complex
        .expect("a stationary building joins a complex on deployment");

    assert_eq!(
        unit(world, storage).complex,
        Some(complex),
        "the storage building joins the shop complex"
    );

    if raw_stock > 0 {
        world.complex_transfer(TeamId::RED, complex, raw_stock, 0, 0);
    }

    (shop, complex)
}

/// `UnitInfo::Repair` (`unitinfo.cpp:4213`) with a full stock: the damage level is
/// repaired completely and the complex pays `GetTurnsToRepair()` raw materials.
#[test]
fn repair_restores_the_damage_level_and_charges_the_complex() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Hangar, 40);
    let target = spawn(&mut world, UnitType::Fighter, Point::new(14, 12));

    store(&mut world, shop, target);

    let damage = 8;
    let (base_hits, build_cost) = {
        let fighter = unit(&world, target);

        (
            fighter.base_values.get_attribute(ATTRIB_HITS),
            crate::get_normal_rate_build_cost(&fighter),
        )
    };
    world.unit_mut(target).expect("fighter").hits = (base_hits - damage) as u16;
    let expected_cost = (base_hits * 4 + build_cost * damage - 1) / (base_hits * 4);

    stage(&mut world, shop, target, UnitOrder::Repair);
    world.process_order(shop);

    assert_eq!(
        i32::from(unit(&world, target).hits),
        base_hits,
        "the full damage level is repaired"
    );
    assert_eq!(
        raw(&world, complex),
        40 - expected_cost,
        "the complex pays GetTurnsToRepair() raw materials"
    );
    assert_eq!(
        unit(&world, shop).orders,
        UnitOrder::Await,
        "the transient shop order is restored"
    );
}

/// `UnitInfo::Reload` (`unitinfo.cpp:4301`): the parent is refilled to
/// `ATTRIB_AMMO` and the complex pays one raw material.
#[test]
fn reload_refills_the_ammo_and_spends_one_raw_material() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Hangar, 5);
    let target = spawn(&mut world, UnitType::Fighter, Point::new(14, 12));

    store(&mut world, shop, target);
    world.unit_mut(target).expect("fighter").ammo = 0;

    let ammo_limit = unit(&world, target).base_values.get_attribute(ATTRIB_AMMO) as u8;
    assert!(ammo_limit > 0, "the fighter carries ammo");

    stage(&mut world, shop, target, UnitOrder::Reload);
    world.process_order(shop);

    assert_eq!(
        unit(&world, target).ammo,
        ammo_limit,
        "the parent is reloaded to its ATTRIB_AMMO"
    );
    assert_eq!(raw(&world, complex), 4, "one raw material is spent");
    assert_eq!(unit(&world, shop).orders, UnitOrder::Await);
}

/// When the stock buys only a part of the damage level, `UnitInfo::Repair`
/// repairs proportionally and charges exactly what the stock could pay.
#[test]
fn repair_spends_only_the_available_materials() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Hangar, 1);
    let target = spawn(&mut world, UnitType::Fighter, Point::new(14, 12));

    store(&mut world, shop, target);

    let (hits_before, base_hits, build_cost) = {
        let fighter = unit(&world, target);
        let base_hits = fighter.base_values.get_attribute(ATTRIB_HITS);

        (
            (base_hits / 2) as u16,
            base_hits,
            crate::get_normal_rate_build_cost(&fighter),
        )
    };
    world.unit_mut(target).expect("fighter").hits = hits_before;

    let materials = 1;
    let hits_damage_level = (base_hits * 4 * materials) / build_cost;
    let expected_cost = (base_hits * 4 + build_cost * hits_damage_level - 1) / (base_hits * 4);

    stage(&mut world, shop, target, UnitOrder::Repair);
    world.process_order(shop);

    assert_eq!(
        i32::from(unit(&world, target).hits),
        i32::from(hits_before) + hits_damage_level,
        "the repaired amount is proportional to the available stock"
    );
    assert_eq!(
        raw(&world, complex),
        materials - expected_cost,
        "the repair charges only what it spent"
    );
}

/// `UnitInfo::Upgrade` (`unitinfo.cpp:4339`) on a unit that is behind the team
/// row: the unit adopts the team values, the complex pays `GetUpgradeCost()` and
/// the shop clears its parent. The row is the team's one, so its mark is kept
/// (`UpgradeInt` uses the team values instance when they are equal).
#[test]
fn upgrade_adopts_the_team_values_and_charges_the_complex() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Depot, 40);
    let target = spawn(&mut world, UnitType::Tank, Point::new(14, 12));

    store(&mut world, shop, target);

    let (hits_before, base_hits_before, cost) = {
        let tank = unit(&world, target);

        (
            tank.hits,
            tank.base_values.get_attribute(ATTRIB_HITS),
            crate::get_upgrade_cost(&tank),
        )
    };

    // A purchased team upgrade: the team row improves before the unit does.
    let team_version = {
        let team = world.team_units_mut(TeamId::RED).expect("RED economy");
        let values = team.current_unit_values_mut(UnitType::Tank as u16);

        values.hits += 20;
        values.update_version();
        values.mark_as_not_in_use();
        values.version
    };

    stage(&mut world, shop, target, UnitOrder::Upgrade);
    world.process_order(shop);

    let upgraded = unit(&world, target);
    assert_eq!(
        upgraded.base_values.get_attribute(ATTRIB_HITS),
        base_hits_before + 20,
        "the unit takes the better team value"
    );
    assert_eq!(
        upgraded.base_values.version, team_version,
        "an adopted team row keeps the team mark"
    );
    assert_eq!(
        i32::from(upgraded.hits),
        i32::from(hits_before) + 20,
        "current hits shift by the max-hits change (UpgradeInt)"
    );
    assert_eq!(raw(&world, complex), 40 - cost, "the complex pays the cost");
    assert_eq!(
        unit(&world, shop).parent_unit,
        None,
        "Upgrade clears the shop parent"
    );
    assert_eq!(
        unit(&world, shop).orders,
        UnitOrder::Await,
        "the transient shop order is restored"
    );
}

/// A unit with an attribute better than the team row keeps it: the merged row is
/// unique to the unit and gets the next mark (`SetVersion(base + 1)`).
#[test]
fn upgrade_keeps_a_better_unit_value_in_a_unique_row() {
    let mut world = world();
    let (shop, _complex) = shop_with_stock(&mut world, UnitType::Depot, 40);
    let target = spawn(&mut world, UnitType::Tank, Point::new(14, 12));

    store(&mut world, shop, target);

    let (version_before, armor_before) = {
        let mut tank = unit(&world, target);
        let team_armor = StateRef::from(&world).team_units()[TeamId::RED.0 as usize]
            .current_unit_values(UnitType::Tank as u16)
            .armor;
        tank.base_values.armor = team_armor + 5;
        let version = tank.base_values.version;
        world.write_unit(target, tank);

        (version, team_armor + 5)
    };
    {
        let team = world.team_units_mut(TeamId::RED).expect("RED economy");
        let values = team.current_unit_values_mut(UnitType::Tank as u16);

        values.hits += 20;
        values.update_version();
        values.mark_as_not_in_use();
    }

    stage(&mut world, shop, target, UnitOrder::Upgrade);
    world.process_order(shop);

    let upgraded = unit(&world, target);
    assert_eq!(
        upgraded.base_values.armor, armor_before,
        "the better own value is kept"
    );
    assert_eq!(
        upgraded.base_values.version,
        version_before + 1,
        "a unique unit value row gets the next mark"
    );
}

/// Without enough raw materials in the complex the unit keeps its values and the
/// order still ends (the parent is cleared, the shop order is restored).
#[test]
fn upgrade_without_materials_changes_nothing() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Depot, 0);
    let target = spawn(&mut world, UnitType::Tank, Point::new(14, 12));

    store(&mut world, shop, target);

    let version_before = unit(&world, target).base_values.version;
    {
        let team = world.team_units_mut(TeamId::RED).expect("RED economy");
        team.current_unit_values_mut(UnitType::Tank as u16).hits += 20;
    }

    stage(&mut world, shop, target, UnitOrder::Upgrade);
    world.process_order(shop);

    assert_eq!(
        unit(&world, target).base_values.version,
        version_before,
        "no team value is merged without materials"
    );
    assert_eq!(raw(&world, complex), 0);
    assert_eq!(unit(&world, shop).parent_unit, None);
    assert_eq!(unit(&world, shop).orders, UnitOrder::Await);
}

/// The unit is already at the team values: `Upgrade` is a no-op that costs nothing.
#[test]
fn upgrade_of_a_current_unit_costs_nothing() {
    let mut world = world();
    let (shop, complex) = shop_with_stock(&mut world, UnitType::Depot, 40);
    let target = spawn(&mut world, UnitType::Tank, Point::new(14, 12));

    store(&mut world, shop, target);

    let version_before = unit(&world, target).base_values.version;

    stage(&mut world, shop, target, UnitOrder::Upgrade);
    world.process_order(shop);

    assert_eq!(unit(&world, target).base_values.version, version_before);
    assert_eq!(raw(&world, complex), 40, "nothing is charged");
    assert_eq!(unit(&world, shop).parent_unit, None);
}

/// A mobile transport has no complex: it repairs from its own `storage`
/// (`UnitInfo::ProcessRepair`, `unitinfo.cpp:5275-5279`).
#[test]
fn a_transport_repairs_from_its_own_storage() {
    let mut world = world();
    let shop = spawn(&mut world, UnitType::SeaTransport, Point::new(10, 10));
    let target = spawn(&mut world, UnitType::Tank, Point::new(12, 10));

    store(&mut world, shop, target);

    let base_hits = unit(&world, target).base_values.get_attribute(ATTRIB_HITS);
    world.unit_mut(target).expect("tank").hits = (base_hits - 2) as u16;
    world.unit_mut(shop).expect("transport").storage = 20;

    stage(&mut world, shop, target, UnitOrder::Repair);
    world.process_order(shop);

    assert_eq!(
        i32::from(unit(&world, target).hits),
        base_hits,
        "the damage level is repaired"
    );
    let storage = i32::from(unit(&world, shop).storage);
    assert!(
        (1..20).contains(&storage),
        "the transport pays from its own storage: {storage}"
    );
}
