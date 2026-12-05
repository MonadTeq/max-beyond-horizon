//! Cargo classification and infrastructure predicates of win/loss rules.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `ResourceManager_GetUnit(type).GetCargoType()`.
///
/// The table — from `assets/PATCHES.RES` → `SC_UNITS` (the JSON description of `units.cpp`),
/// grouped by cargo type. In C++ the field is read from the resource when loading
/// unit data; here — const data (DESIGN §1.4 item 4).
pub fn cargo_type_of(unit_type: UnitType) -> CargoType {
    match unit_type {
        UnitType::Barracks
        | UnitType::Depot
        | UnitType::ArmouredPersonnelCarrier
        | UnitType::SeaTransport
        | UnitType::AirTransport => CargoType::Land,
        UnitType::MaterialStorage
        | UnitType::MiningStation
        | UnitType::Constructor
        | UnitType::MineLayer
        | UnitType::SupplyTruck
        | UnitType::Engineer
        | UnitType::Bulldozer
        | UnitType::RepairUnit
        | UnitType::SeaMineLayer
        | UnitType::CargoShip => CargoType::Raw,
        UnitType::FuelStorage | UnitType::FuelTruck => CargoType::Fuel,
        UnitType::GoldVault | UnitType::GoldTruck => CargoType::Gold,
        UnitType::Hangar | UnitType::LandingPad => CargoType::Air,
        UnitType::Dock => CargoType::Sea,
        _ => CargoType::None,
    }
}

/// `GetRelevantUnits(unit_type)` (`scripter.cpp:140`): the unit list in which
/// the predicates search for units of this type.
///
/// Check order — as in C++ (`STATIONARY` first, then `MOBILE_AIR`, otherwise
/// `MOBILE_LAND_SEA`). Therefore `GROUND_COVER` types without `STATIONARY` (e.g.
/// `TORPEDO`) land in `MobileLandSea`, not in `GroundCover`.
pub fn relevant_list(unit_type: UnitType) -> UnitListKind {
    let flags = crate::access::unit_type_flags(unit_type);

    if !unit_type.is_mobile() {
        if flags & unit_flags::GROUND_COVER != 0 {
            UnitListKind::GroundCover
        } else {
            UnitListKind::Stationary
        }
    } else if unit_type.is_air() {
        UnitListKind::MobileAir
    } else {
        UnitListKind::MobileLandSea
    }
}

// ---------------------------------------------------------------------------
// Primitive predicates (scripter.cpp → Lua API)
// ---------------------------------------------------------------------------

/// `HasMaterials()` (`scripter.cpp:159`): the sum of `storage` of the team's units with
/// the given cargo type over the `Stationary` and `MobileLandSea` lists.
pub(crate) fn has_materials(state: &GameState, team: TeamId, cargo: CargoType) -> i32 {
    let mut cargo_sum = 0i32;

    for kind in [UnitListKind::Stationary, UnitListKind::MobileLandSea] {
        for &id in state.unit_list(kind) {
            let Some(unit) = state.unit(id) else { continue };
            if unit.team == team && cargo_type_of(unit.unit_type) == cargo {
                cargo_sum += i32::from(unit.storage);
            }
        }
    }

    cargo_sum
}

/// `CountReadyUnits()` (`scripter.cpp:204`): units of the type that are **ready** (state
/// is not `ORDER_STATE_BUILDING_READY`).
pub(crate) fn count_ready_units(state: &GameState, team: TeamId, unit_type: UnitType) -> i32 {
    let mut ready_units = 0i32;

    for &id in state.unit_list(relevant_list(unit_type)) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == unit_type
            && unit.state != UnitOrderState::BuildingReady
        {
            ready_units += 1;
        }
    }

    ready_units
}

/// `HasAttackPower()` (`scripter.cpp:244`): there is a unit of the class with `ammo > 0`,
/// not `SUBMARNE` and not `COMMANDO`.
pub(crate) fn has_attack_power(state: &GameState, team: TeamId, class: UnitClass) -> bool {
    let kind = match class {
        UnitClass::MobileLandSea => UnitListKind::MobileLandSea,
        UnitClass::MobileAir => UnitListKind::MobileAir,
        UnitClass::Stationary => UnitListKind::Stationary,
    };

    for &id in state.unit_list(kind) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.ammo > 0
            && unit.unit_type != UnitType::Submarine
            && unit.unit_type != UnitType::Infiltrator
        {
            return true;
        }
    }

    false
}

/// `HasProductionInfrastructure()` (`scripter.cpp:296`): a factory + fuel ≥ 8 and
/// materials ≥ 24, otherwise a mine; it covers the power demand (`power_demand`
/// 1 or 2).
pub(crate) fn has_production_infrastructure(state: &GameState, team: TeamId) -> bool {
    let has_plant = state.unit_list(UnitListKind::Stationary).iter().any(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.team == team
                && matches!(
                    unit.unit_type,
                    UnitType::Shipyard
                        | UnitType::LightVehiclePlant
                        | UnitType::HeavyVehiclePlant
                        | UnitType::AirUnitsPlant
                        | UnitType::TrainingHall
                )
        })
    });

    if !has_plant {
        return false;
    }

    let sum_cargo_fuel = has_materials(state, team, CargoType::Fuel);
    let sum_cargo_materials = has_materials(state, team, CargoType::Raw);
    let mut power_demand = 1i32;

    if sum_cargo_fuel < 8 || sum_cargo_materials < 24 {
        let has_mining_station = state.unit_list(UnitListKind::Stationary).iter().any(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::MiningStation)
        });

        if has_mining_station {
            power_demand = 2;
        } else {
            return false;
        }
    }

    let mut sum_cargo_generated_power = 0i32;
    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team {
            let rate = cargo_power_consumption_rate(unit.unit_type);
            if rate < 0 {
                sum_cargo_generated_power -= rate;
            }
        }
    }

    sum_cargo_generated_power >= power_demand
}

/// `HasConstructionInfrastructure()` (`scripter.cpp:372`): constructor +
/// engineer + enough materials (38, 8 with a mine, −8 with own
/// generation).
pub(crate) fn has_construction_infrastructure(state: &GameState, team: TeamId) -> bool {
    let has_constructor = state
        .unit_list(UnitListKind::MobileLandSea)
        .iter()
        .any(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::Constructor)
        });

    if !has_constructor {
        return false;
    }

    let has_engineer = state
        .unit_list(UnitListKind::MobileLandSea)
        .iter()
        .any(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::Engineer)
        });

    if !has_engineer {
        return false;
    }

    let mut resources_needed = 38i32;

    if state.unit_list(UnitListKind::Stationary).iter().any(|id| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::MiningStation)
    }) {
        resources_needed = 8;
    }

    if state.unit_list(UnitListKind::Stationary).iter().any(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.team == team && cargo_power_consumption_rate(unit.unit_type) < 0
        })
    }) {
        resources_needed -= 8;
    }

    resources_needed == 0 || resources_needed <= has_materials(state, team, CargoType::Raw)
}

/// `CountTotalMining()` (`scripter.cpp:454`): the total **maximums** of mining
/// of enabled mines (`ORDER_POWER_ON`) — `(raw, fuel, gold)`.
pub(crate) fn count_total_mining(state: &GameState, team: TeamId) -> (i32, i32, i32) {
    let mut raw = 0i32;
    let mut fuel = 0i32;
    let mut gold = 0i32;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == UnitType::MiningStation
            && unit.orders == UnitOrder::PowerOn
        {
            raw += i32::from(unit.raw_mining_max);
            fuel += i32::from(unit.fuel_mining_max);
            gold += i32::from(unit.gold_mining_max);
        }
    }

    (raw, fuel, gold)
}

/// `GetTotalUnitsBeingConstructed()` (`scripter.cpp:498`).
///
/// A curious C++ detail: if the **constructed** type is stationary, the list of
/// mobile ground/naval units is iterated, and vice versa (the list contains
/// "producers").
pub(crate) fn get_total_units_being_constructed(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
) -> i32 {
    let kind = if !unit_type.is_mobile() {
        UnitListKind::MobileLandSea
    } else {
        UnitListKind::Stationary
    };

    let mut result = 0i32;

    for &id in state.unit_list(kind) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.orders == UnitOrder::Build
            && unit.build_time != 0
            && unit.build_list.first() == Some(&unit_type)
        {
            result += 1;
        }
    }

    result
}

/// `GetTotalPowerConsumption()` (`scripter.cpp:547`) — the number of stationary units
/// of the type in state `POWER_ON`/`BUILD`.
pub(crate) fn get_total_power_consumption(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == unit_type
            && (unit.orders == UnitOrder::PowerOn || unit.orders == UnitOrder::Build)
        {
            result += 1;
        }
    }

    result
}

/// `GetTotalMining()` (`scripter.cpp:588`) — the actual mining of enabled mines.
pub(crate) fn get_total_mining(state: &GameState, team: TeamId, cargo: CargoType) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == UnitType::MiningStation
            && unit.orders == UnitOrder::PowerOn
        {
            result += match cargo {
                CargoType::Raw => i32::from(unit.raw_mining),
                CargoType::Fuel => i32::from(unit.fuel_mining),
                CargoType::Gold => i32::from(unit.gold_mining),
                _ => 0,
            };
        }
    }

    result
}

/// `GetTotalConsumption()` (`scripter.cpp:638`) — the total consumption
/// (negative components of `Cargo_GetNetProduction`).
pub(crate) fn get_total_consumption(state: &GameState, team: TeamId, cargo: CargoType) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team != team {
            continue;
        }

        let net = cargo_get_net_production(state, unit, false);
        match cargo {
            CargoType::Raw if net.raw < 0 => result -= net.raw,
            CargoType::Fuel if net.fuel < 0 => result -= net.fuel,
            CargoType::Gold if net.gold < 0 => result -= net.gold,
            _ => {}
        }
    }

    result
}
