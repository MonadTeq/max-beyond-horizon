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

/// Team materials (sum over complexes). `None` — no complexes.
pub(crate) fn team_materials(world: &crate::game::GameState, team: TeamId) -> Option<i32> {
    let complexes = world.team_units[team.0 as usize].complexes();

    if complexes.is_empty() {
        return None;
    }

    Some(complexes.iter().map(|complex| i32::from(complex.raw)).sum())
}

/// `TaskCreateBuilding::CheckMaterials` (`taskcreatebuilding.cpp:1033`) — whether
/// the builder carries enough raw material to start the construction.
///
/// Oracle order:
/// 1. a reserve branch — the team holds raw back for the ready units of the type
///    (`Cargo_GetRawConsumptionRate(unit_type, 1) > 0`,
///    `Task_GetReadyUnitsCount > 0`, `TaskManager_NeedToReserveRawMaterials`);
/// 2. otherwise the **builder's own cargo** must cover the whole construction at
///    the normal rate: `BuildMenu_GetTurnsToBuild(unit_type) *
///    Cargo_GetRawConsumptionRate(builder_type, 1)` (plus the water-platform
///    surcharge, which the port's builders do not need).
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

    let demand = turns_to_build(world, team, unit_type)
        * cargo_raw_consumption_rate(builder_info.unit_type, 1);

    i32::from(builder_info.storage) >= demand
}

/// `TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp`) — a factory pays for a
/// unit from its **complex** (`builder->GetComplex()->GetCargoInfo`), threshold
/// 10 raw units.
///
/// This is a different rule from [`check_materials`] (a mobile builder pays from
/// its own cargo): both were the same simplified function in the previous port,
/// which is why the complex stock leaked into the construction path.
pub(crate) fn check_unit_materials(
    world: &crate::game::GameState,
    team: TeamId,
    _unit_type: UnitType,
) -> bool {
    const REQUIRED_RAW_MATERIALS: i32 = 10;

    match team_materials(world, team) {
        None => true,
        Some(materials) => materials >= REQUIRED_RAW_MATERIALS,
    }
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
