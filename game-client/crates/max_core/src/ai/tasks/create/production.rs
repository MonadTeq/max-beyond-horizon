//! Production data and material checks for unit and building creation.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Production data (replacing `Builder_*`/`BuildMenu_*`)
// ---------------------------------------------------------------------------

/// `Builder_GetBuilderType(team, unit_type)` — the unit type that builds
/// (`builder.cpp`).
///
/// P2: first the exact `max_builder_capability_list` table from
/// `default.game_rules.lua` ([`crate::production::builder_type`]) — it defines
/// both `LIGHTPLT` for `SCOUT`/`REPAIR` and `TRAINHAL` for `INFANTRY`/`COMMANDO`,
/// and `SHIPYARD`/`AIRPLT` for the fleet/air force. A fallback by unit class — for
/// types outside the table (aliens, missiles, rubble).
pub fn builder_type_for(unit_type: UnitType) -> UnitType {
    if let Some(builder) = crate::production::builder_type(unit_type) {
        return builder;
    }

    if !unit_type.is_mobile() {
        UnitType::Constructor
    } else if unit_type.is_air() {
        UnitType::AirUnitsPlant
    } else if unit_type.is_sea() || unit_type.is_amphibious() {
        UnitType::Shipyard
    } else if matches!(unit_type, UnitType::Infantry | UnitType::Infiltrator) {
        UnitType::TrainingHall
    } else if unit_type.is_ground() || unit_type.is_amphibious() {
        UnitType::HeavyVehiclePlant
    } else {
        UnitType::Constructor
    }
}

/// `BuildMenu_GetTurnsToBuild(unit_type, team)` — turns to build.
///
/// P2: a single formula with `BuildMenu` (`max_core::production::turns_to_build`,
/// including the computer difficulty multiplier).
pub(crate) fn turns_to_build(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
) -> i32 {
    crate::production::turns_to_build(world, team, unit_type)
}

/// Raw material stock of the **builder's own complex** — the C++
/// `builder->GetComplex()->GetCargoInfo(materials, capacity)` of
/// `TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp:219`).
///
/// `None` — the builder has no complex (a factory that is not deployed yet).
/// A factory pays for a unit from its complex, never from the team's total:
/// a second, unconnected complex of the same team cannot fund this factory.
pub(crate) fn builder_complex_raw_materials(
    world: &crate::game::GameState,
    team: TeamId,
    builder: UnitId,
) -> Option<i32> {
    let complex = world.unit(builder)?.complex?;

    Some(crate::production::complex_raw_materials(
        world, team, complex,
    ))
}

/// The complex a builder draws raw material from.
///
/// A factory is a complex member and carries `unit.complex`. A mobile builder
/// is **not** a complex member (C++ `UnitInfo::UnitInfo` gives a complex only to
/// a complex-member type), so the pool it will fetch from is the complex of the
/// nearest own raw-material building — the same source
/// `TaskGetMaterials::FindBuilding` (`taskgetmaterials.cpp:211`) picks.
fn builder_material_complex(
    world: &crate::game::GameState,
    team: TeamId,
    builder: UnitId,
) -> Option<crate::team::ComplexId> {
    let info = world.unit(builder)?;

    if let Some(complex) = info.complex {
        return Some(complex);
    }

    let mut best: Option<(i32, crate::team::ComplexId)> = None;

    for id in world.unit_list(UnitListKind::Stationary) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if unit.team != team
            || unit.hits == 0
            || unit.storage <= 0
            || cargo_type_of(unit.unit_type) != Some(CargoType::Raw)
        {
            continue;
        }

        let Some(complex) = unit.complex else {
            continue;
        };

        let distance = crate::access::squared_distance(info.grid, unit.grid);

        if best
            .map(|(best_distance, _)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((distance, complex));
        }
    }

    best.map(|(_, complex)| complex)
}

/// The material basis of the acceleration ladder:
/// `(stock, profit)` — the raw stock of the builder's complex plus the builder's
/// own cargo (raw the builder has already taken from the pool stays part of the
/// basis), and the complex's net raw production per turn.
pub(crate) fn acceleration_raw_basis(
    world: &crate::game::GameState,
    team: TeamId,
    builder: UnitId,
) -> (i32, i32) {
    let Some(info) = world.unit(builder) else {
        return (0, 0);
    };

    let own_storage = i32::from(info.storage);

    let Some(complex) = builder_material_complex(world, team, builder) else {
        return (own_storage, 0);
    };

    (
        crate::production::complex_raw_materials(world, team, complex) + own_storage,
        crate::production::complex_raw_profit(world, team, complex),
    )
}

/// Raw material the builder must carry for the construction at `rate` (§3.3):
/// the total consumption the rate sustains from a **full** cargo.
///
/// The current cargo may be empty while the fetch is still running, so the
/// ladder's affordability is evaluated against the builder's `ATTRIB_STORAGE`
/// cap; the per-turn `max_possible_build_rate` still trims the tail, and the
/// fetch demand never exceeds what the cargo can hold.
pub(crate) fn construction_demand(
    world: &crate::game::GameState,
    builder: &crate::unit::UnitInfo,
    unit_type: UnitType,
    rate: u16,
) -> i32 {
    let capacity = builder
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_STORAGE);
    let mut full = builder.clone();

    if full.is_ground() || full.is_amphibious() {
        full.storage = capacity.clamp(0, i32::from(i16::MAX)) as i16;
    }

    crate::production::turns_and_consumption(world, &full, unit_type, i32::from(rate.max(1))).1
}

/// `TaskCreateBuilding::BeginBuilding` rate decision with the owner's ladder
/// (§3.2): the oracle's 2× triggers (a mining station, or a cargo within 2 of
/// the cap with no raw reserve) are kept, and the profit/stock ladder can raise
/// the rate to 2×/4×.
///
/// Guards: the opponent must be at least Average (as in the oracle) and the new
/// ladder requires that the team does not need to hold raw back
/// (`need_to_reserve_raw_materials`). The oracle's own triggers keep their
/// original reserve rule (the mining station never checked it).
pub(crate) fn create_building_build_rate(
    world: &crate::game::GameState,
    team: TeamId,
    builder: UnitId,
    unit_type: UnitType,
) -> u16 {
    let Some(info) = world.unit(builder) else {
        return 1;
    };

    if world.ai.settings.opponent < crate::enums::Opponent::Average as u8 {
        return 1;
    }

    let turns = turns_to_build(world, team, unit_type);
    let capacity = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_STORAGE);
    let reserve = need_to_reserve_raw_materials(world, team);
    let (stock, profit) = acceleration_raw_basis(world, team, builder);
    let ladder = if reserve {
        1
    } else {
        crate::production::construction_acceleration_rate(profit, stock)
    };
    let own_near_full = i32::from(info.storage) >= capacity - 2;
    let oracle_trigger = unit_type == UnitType::MiningStation || (own_near_full && !reserve);
    let chosen = ladder.max(if oracle_trigger { 2 } else { 1 });
    let max_rate = crate::production::max_possible_build_rate(info.unit_type, turns, capacity);

    chosen.min(max_rate.max(1) as u16).max(1)
}

/// `TaskCreateUnit::WaitForMaterials` rate decision with the owner's ladder
/// (§3.2): the factory's complex stock and net raw profit pick 1×/2×/4×.
///
/// The oracle's `materials.raw > 100 → 2×` trigger is the 2× stock step; the
/// ladder adds the 4× step and the profit branch. The new steps require the
/// opponent to be at least Average and no raw reserve; the oracle's 2× trigger
/// keeps its original guards.
pub(crate) fn create_unit_build_rate(
    world: &crate::game::GameState,
    team: TeamId,
    builder: UnitId,
    unit_type: UnitType,
) -> u16 {
    let Some(info) = world.unit(builder) else {
        return 1;
    };

    if world.ai.settings.opponent < crate::enums::Opponent::Average as u8 {
        return 1;
    }

    let Some(complex) = info.complex else {
        return 1;
    };

    let stock = crate::production::complex_raw_materials(world, team, complex);
    let profit = crate::production::complex_raw_profit(world, team, complex);
    let reserve = need_to_reserve_raw_materials(world, team);
    let ladder = if reserve {
        1
    } else {
        crate::production::construction_acceleration_rate(profit, stock)
    };
    let oracle_trigger = stock > crate::production::ACCELERATION_STOCK_2X;
    let turns = turns_to_build(world, team, unit_type);
    let max_rate =
        crate::production::max_possible_build_rate(info.unit_type, turns, i32::from(i16::MAX));
    let mut chosen = ladder
        .max(if oracle_trigger { 2 } else { 1 })
        .min(max_rate.max(1) as u16)
        .max(1);

    // A factory pays from the complex every turn: do not start a rate the
    // complex cannot pay for even with this turn's net production.
    while chosen > 1 {
        let cost = cargo_raw_consumption_rate(info.unit_type, i32::from(chosen));

        if cost > 0 && stock + profit < cost {
            chosen = if chosen == 4 { 2 } else { 1 };
        } else {
            break;
        }
    }

    chosen
}

/// `TaskCreateBuilding::CheckMaterials` (`taskcreatebuilding.cpp:1033`) — whether
/// the builder carries enough raw material to start the construction.
///
/// Oracle order:
/// 1. a reserve branch — the team holds raw back for the ready units of the type
///    (`Cargo_GetRawConsumptionRate(unit_type, 1) > 0`,
///    `Task_GetReadyUnitsCount > 0`, `TaskManager_NeedToReserveRawMaterials`);
/// 2. otherwise the **builder's own cargo** must cover the whole construction at
///    the **chosen** acceleration rate (the oracle computes it at 1×;
///    `docs/analysis/construction-acceleration.md` §3.3): the total consumption
///    the rate sustains from a full cargo, so an accelerated builder fetches
///    the accelerated amount instead of being trimmed back to 1× by the per-turn
///    storage cap (plus the water-platform surcharge, which the port's builders
///    do not need).
///
/// The previous port compared the sum of the team's **complex** stocks against a
/// fixed 10. A base whose builder still carried material therefore stalled
/// forever in `CREATE_BUILDING_STATE_GETTING_MATERIALS` as soon as its complexes
/// were empty (no dump, an unpowered mine): the builder stayed attached to the
/// stalled task, no other construction could get a builder, and every strategy
/// plan of the base silently died behind it (manual defect "the AI builds
/// nothing", root cause of the stalled `PlanNextBuildJob`).
///
/// The power/worker reserve branches of the oracle (`IsMorePowerNeeded`,
/// `IsMoreLifeNeeded`) are enforced by the power and habitat assistants in the
/// port (a shortage pauses the factory), so they are not repeated here.
pub(crate) fn check_materials(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    builder: UnitId,
) -> bool {
    let Some(builder_info) = world.unit(builder).cloned() else {
        return false;
    };

    if cargo_raw_consumption_rate(unit_type, 1) > 0
        && crate::ai::task::task_get_ready_units_count(world, team, unit_type) > 0
        && need_to_reserve_raw_materials(world, team)
    {
        return false;
    }

    // The fetch is computed at the rate the owner's acceleration ladder chooses
    // (§3.3): a builder that is accelerated to 2×/4× must request the raw the
    // accelerated construction consumes, otherwise the per-turn storage cap
    // would silently drop it back to 1×.
    let rate = create_building_build_rate(world, team, builder, unit_type);
    let demand = construction_demand(world, &builder_info, unit_type, rate);

    i32::from(builder_info.storage) >= demand
}

/// `TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp:212-340`) — a factory
/// pays for a unit from **its own complex**: `builder->GetComplex()->
/// GetCargoInfo(materials, capacity)`, threshold `materials.raw >= 10`.
///
/// This is a different rule from [`check_materials`] (a mobile builder pays from
/// its own cargo): both were the same simplified function in the previous port,
/// which is why the complex stock leaked into the construction path.
///
/// The check **must** use the builder's complex, not the team total. The
/// previous version summed every complex of the team, so a factory standing in
/// its own 1-member complex with no raw (`material = 0`) still started
/// `ORDER_BUILD` whenever the base complex had 10 or more raw. The production
/// manager then paused the order forever — the complex could never pay — while
/// `build_time` and `build_list` stayed frozen (`QA-4AI-01`).
pub(crate) fn check_unit_materials(
    world: &crate::game::GameState,
    team: TeamId,
    _unit_type: UnitType,
    builder: UnitId,
) -> bool {
    const REQUIRED_RAW_MATERIALS: i32 = 10;

    builder_complex_raw_materials(world, team, builder)
        .map(|materials| materials >= REQUIRED_RAW_MATERIALS)
        .unwrap_or(false)
}

/// `UnitsManager_NeedToReserveRawMaterials` for the team.
///
/// A port of `TaskManager_NeedToReserveRawMaterials` (`ai.cpp:434`): raw material
/// carried by units minus the consumption of the team's buildings. The rate is
/// `Cargo_GetRawConsumptionRate(type, 1)`; the previous port used an ad-hoc
/// consumer table (a mine "consuming" 2), which made the AI hold raw back for a
/// base that never consumed it and fed the stalled-material deadlock above.
pub(crate) fn need_to_reserve_raw_materials(world: &crate::game::GameState, team: TeamId) -> bool {
    let mut raw_materials: i32 = -10;

    for id in world.unit_list(crate::unit::UnitListKind::MobileLandSea) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        let cargo = cargo_type_of(unit.unit_type);
        if cargo == Some(CargoType::Raw) {
            raw_materials += i32::from(unit.storage);

            if unit.unit_type == UnitType::Engineer {
                raw_materials -= 15;
            }

            if unit.unit_type == UnitType::Constructor {
                raw_materials -= 30;
            }
        }
    }

    for id in world.unit_list(crate::unit::UnitListKind::Stationary) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        raw_materials -= cargo_raw_consumption_rate(unit.unit_type, 1);

        if cargo_type_of(unit.unit_type) == Some(CargoType::Raw) {
            raw_materials += i32::from(unit.storage);

            let storage_max = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_STORAGE);
            if i32::from(unit.storage) == storage_max {
                return false;
            }
        }
    }

    raw_materials < 0
}

/// Unit cargo type — `Unit::CargoType` (`unit.hpp`), a minimal set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoType {
    /// Raw material (`CARGO_TYPE_RAW`).
    Raw,
    /// Fuel.
    Fuel,
    /// Gold.
    Gold,
}

/// `ResourceManager_GetUnit(type).GetCargoType()`.
pub fn cargo_type_of(unit_type: UnitType) -> Option<CargoType> {
    match unit_type {
        UnitType::Constructor
        | UnitType::Engineer
        | UnitType::Bulldozer
        | UnitType::Harvester
        | UnitType::SupplyTruck
        | UnitType::GoldTruck
        | UnitType::FuelTruck => Some(CargoType::Raw),
        UnitType::Depot
        | UnitType::MaterialStorage
        | UnitType::MiningStation
        | UnitType::EcoSphere
        | UnitType::Barracks => Some(CargoType::Raw),
        _ => None,
    }
}

/// `Cargo_GetRawConsumptionRate(unit_type, 1)` — raw consumption of a building.
///
/// The consumption table is P3 data (`resourcetable`); here — the same values
/// as consumer buildings by class.
pub fn raw_consumption_rate(unit_type: UnitType) -> i32 {
    match unit_type {
        UnitType::MiningStation | UnitType::EcoSphere | UnitType::Habitat => 2,
        UnitType::PowerStation | UnitType::PowerGenerator => 1,
        UnitType::ResearchCentre | UnitType::GoldRefinery => 1,
        UnitType::Barracks | UnitType::Depot | UnitType::Hangar | UnitType::Dock => 1,
        UnitType::LightVehiclePlant
        | UnitType::HeavyVehiclePlant
        | UnitType::Shipyard
        | UnitType::AirUnitsPlant
        | UnitType::TrainingHall => 2,
        _ => 0,
    }
}

#[cfg(test)]
#[path = "production_tests.rs"]
mod tests;
