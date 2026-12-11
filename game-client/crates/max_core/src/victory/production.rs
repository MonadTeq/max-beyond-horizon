//! Net production, build rate and build cost of a team.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitInfo::GetMaxAllowedBuildRate()` (`unitinfo.cpp:3208`).
///
/// For mobile ground units — `build_rate`; for buildings C++ takes
/// `min(build_rate, BuildMenu_GetMaxPossibleBuildRate(...))`. The latter depends
/// on `BuildMenu` data (available materials/time) and is not
/// ported in max_core — `build_rate` is used (see "Intentional divergences").
pub(crate) fn max_allowed_build_rate(unit: &UnitInfo) -> i32 {
    i32::from(unit.build_rate)
}

/// `Cargo_GetNetProduction` (`cargo.cpp:70`).
pub(crate) fn cargo_get_net_production(
    state: &GameState,
    unit: &UnitInfo,
    current_order: bool,
) -> NetProduction {
    let mut cargo = NetProduction::default();

    let mut orders = unit.orders;
    if unit.state == UnitOrderState::Init && !current_order {
        orders = unit.prior_orders;
    }

    match unit.unit_type {
        UnitType::Shipyard
        | UnitType::LightVehiclePlant
        | UnitType::HeavyVehiclePlant
        | UnitType::TrainingHall
        | UnitType::AirUnitsPlant => {
            if orders == UnitOrder::Build
                && unit.state != UnitOrderState::UnitReady
                && !unit.build_paused
            {
                cargo_apply_unit_consumption(
                    unit.unit_type,
                    max_allowed_build_rate(unit),
                    &mut cargo,
                );
            }
        }
        UnitType::GoldRefinery
        | UnitType::PowerStation
        | UnitType::PowerGenerator
        | UnitType::Habitat
        | UnitType::ResearchCentre
        | UnitType::EcoSphere => {
            if orders == UnitOrder::PowerOn {
                cargo_apply_unit_consumption(unit.unit_type, 1, &mut cargo);
            }
        }
        UnitType::MiningStation => {
            if orders == UnitOrder::PowerOn || orders == UnitOrder::NewAllocate {
                let mut difficulty_factor = 4;

                if state
                    .teams
                    .get(unit.team.0 as usize)
                    .is_some_and(|info| info.team_type == TeamKind::Computer)
                {
                    let opponent = state.ai.settings.opponent;
                    if opponent == Opponent::Master as u8 {
                        difficulty_factor = 5;
                    } else if opponent == Opponent::God as u8 {
                        difficulty_factor = 6;
                    }
                }

                cargo.gold += (i32::from(unit.gold_mining) * difficulty_factor) / 4;
                cargo.raw += (i32::from(unit.raw_mining) * difficulty_factor) / 4;
                cargo.fuel += (i32::from(unit.fuel_mining) * difficulty_factor) / 4;
                cargo.free_capacity += 16 - i32::from(unit.total_mining);

                cargo_apply_unit_consumption(unit.unit_type, 1, &mut cargo);
            }
        }
        _ => {}
    }

    cargo
}

/// `Cargo_GetNetProduction` for recomputing the complex stock
/// (`Access_UpdateResourcesTotal`) with one port caveat.
///
/// C++ charges the turn of a factory under construction **here** — inside
/// `Cargo_GetNetProduction` (`cargo.cpp:88-95`), and `Access_UpdateResourcesTotal`
/// (`access.cpp:912`) puts this charge into `Complex::material`. The port, per
/// the QA requirement, does not allow negative `storage`/`complex.raw`,
/// so the actual charging with a pause is done by
/// [`crate::production::ProductionManager`] in the
/// `GameManager_ProgressBuildState` phase (like `StartBuilding`/`ValidateIndustry`).
/// So that the rate is not charged twice, **only
/// `raw`** of the factory under construction is returned from the complex cache; `power`/`life`/`fuel`/`gold` remain
/// C++-exact and are checked by [`crate::power::optimize_complex`] (see the
/// `production` header). A pause (`build_paused`) excludes the consumption entirely.
pub(crate) fn cargo_get_net_production_for_total(
    state: &GameState,
    unit: &UnitInfo,
    current_order: bool,
) -> NetProduction {
    let mut cargo = cargo_get_net_production(state, unit, current_order);

    let mut orders = unit.orders;
    if unit.state == UnitOrderState::Init && !current_order {
        orders = unit.prior_orders;
    }

    if matches!(
        unit.unit_type,
        UnitType::Shipyard
            | UnitType::LightVehiclePlant
            | UnitType::HeavyVehiclePlant
            | UnitType::TrainingHall
            | UnitType::AirUnitsPlant
    ) && orders == UnitOrder::Build
        && unit.state != UnitOrderState::UnitReady
        && !unit.build_paused
    {
        cargo.raw += cargo_raw_consumption_rate(unit.unit_type, max_allowed_build_rate(unit));
    }

    cargo
}

// ---------------------------------------------------------------------------
// Unit/base worth — unitinfo.cpp:3719, winloss.cpp
// ---------------------------------------------------------------------------

/// `UnitInfo::GetNormalRateBuildCost()` (`unitinfo.cpp:3719`): the construction
/// cost at 1× rate in raw material units.
pub fn get_normal_rate_build_cost(unit: &UnitInfo) -> i32 {
    let turns = unit.base_values.get_attribute(ATTRIB_TURNS);

    if !unit.is_mobile() {
        cargo_raw_consumption_rate(UnitType::Constructor, 1) * turns
    } else if unit.unit_type == UnitType::Infiltrator || unit.unit_type == UnitType::Infantry {
        cargo_raw_consumption_rate(UnitType::TrainingHall, 1) * turns
    } else {
        cargo_raw_consumption_rate(UnitType::HeavyVehiclePlant, 1) * turns
    }
}

/// `UnitInfo::GetUpgradeCost()` (`unitinfo.cpp:3735`): a quarter of
/// [`get_normal_rate_build_cost`], the raw material price of one mark upgrade
/// paid from the shop's complex (`UnitInfo::Upgrade`, `unitinfo.cpp:4349`).
pub fn get_upgrade_cost(unit: &UnitInfo) -> i32 {
    get_normal_rate_build_cost(unit) / 4
}
