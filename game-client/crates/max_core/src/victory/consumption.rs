//! Per-cargo consumption rates of the economy rules.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `Cargo_GetRawConsumptionRate(unit_type, speed_multiplier)` (`cargo.cpp:140`).
pub fn cargo_raw_consumption_rate(unit_type: UnitType, speed_multiplier: i32) -> i32 {
    let multiplier = match speed_multiplier {
        2 => 4,
        4 => 12,
        other => other,
    };

    match unit_type {
        UnitType::TrainingHall => multiplier,
        UnitType::Engineer | UnitType::Constructor => multiplier * 2,
        UnitType::Shipyard
        | UnitType::HeavyVehiclePlant
        | UnitType::AirUnitsPlant
        | UnitType::LightVehiclePlant => multiplier * 3,
        _ => 0,
    }
}

/// `Cargo_GetFuelConsumptionRate` (`cargo.cpp:183`).
pub fn cargo_fuel_consumption_rate(unit_type: UnitType) -> i32 {
    match unit_type {
        UnitType::PowerStation => 6,
        UnitType::PowerGenerator => 2,
        _ => 0,
    }
}

/// `Cargo_GetPowerConsumptionRate` (`cargo.cpp:203`).
pub fn cargo_power_consumption_rate(unit_type: UnitType) -> i32 {
    match unit_type {
        UnitType::Shipyard
        | UnitType::HeavyVehiclePlant
        | UnitType::AirUnitsPlant
        | UnitType::LightVehiclePlant
        | UnitType::TrainingHall
        | UnitType::EcoSphere
        | UnitType::ResearchCentre
        | UnitType::GoldRefinery
        | UnitType::MiningStation => 1,
        UnitType::PowerStation => -6,
        UnitType::PowerGenerator => -1,
        _ => 0,
    }
}

/// `Cargo_GetLifeConsumptionRate` (`cargo.cpp:235`).
pub fn cargo_life_consumption_rate(unit_type: UnitType) -> i32 {
    match unit_type {
        UnitType::Habitat => -3,
        UnitType::TrainingHall | UnitType::EcoSphere | UnitType::ResearchCentre => 1,
        _ => 0,
    }
}

/// `Cargo_GetGoldConsumptionRate` (`cargo.cpp:257`).
pub fn cargo_gold_consumption_rate(unit_type: UnitType) -> i32 {
    match unit_type {
        UnitType::GoldRefinery => 5,
        _ => 0,
    }
}

/// `Cargo_ApplyUnitConsumption` (`cargo.cpp:132`).
pub(crate) fn cargo_apply_unit_consumption(
    unit_type: UnitType,
    build_speed_multiplier: i32,
    cargo: &mut NetProduction,
) {
    cargo.raw -= cargo_raw_consumption_rate(unit_type, build_speed_multiplier);
    cargo.fuel -= cargo_fuel_consumption_rate(unit_type);
    cargo.power -= cargo_power_consumption_rate(unit_type);
    cargo.life -= cargo_life_consumption_rate(unit_type);
    cargo.gold -= cargo_gold_consumption_rate(unit_type);
}
