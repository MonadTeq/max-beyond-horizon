//! AI construction acceleration for the reference tree
//! (`docs/analysis/construction-acceleration.md` §3).
//!
//! The owner's policy: a builder (mobile constructor/engineer or factory) starts
//! the construction at 2×/4× when its complex material profit per turn is high
//! or its raw stock is large, and the mobile builder fetches the raw the chosen
//! rate consumes. A critical threat from the defense conjuncture raises the
//! corresponding countermeasure to at least 2× without a material surplus. The
//! core ladder and thresholds live in
//! [`max_core::production::construction_acceleration_rate`]; this module reads
//! the same basis from the driver's observation (the view, never the
//! simulation's AI state).

use super::*;

use crate::conjuncture::{ThreatType, ALARM_TYPE_WEIGHT};
use max_core::ai::tasks::create::{cargo_type_of as ai_cargo_type_of, CargoType as AiCargoType};
use max_core::enums::Opponent;
use max_core::production::{
    construction_acceleration_rate, max_possible_build_rate, with_critical_threat,
};
use max_core::victory::{
    cargo_raw_consumption_rate, cargo_type_of as victory_cargo_type_of, CargoType,
};
use max_core::{base_unit_values, ATTRIB_STORAGE};

/// `ATTRIB_STORAGE` of the builder type — the cargo cap the fetch respects.
fn builder_capacity(unit_type: UnitType) -> i32 {
    base_unit_values(unit_type)
        .get_attribute(ATTRIB_STORAGE)
        .max(0)
}

/// `AiPlayer::settings.opponent >= Average` — weak opponents never accelerate.
fn opponent_allows_acceleration(blackboard: &AiBlackboard) -> bool {
    blackboard.opponent() >= u8::from(Opponent::Average)
}

/// The challenge factor of a mining station's raw yield
/// (`Cargo_GetNetProduction`, `victory/production.rs`): Average 4, Master 5,
/// God 6.
fn mining_difficulty_factor(blackboard: &AiBlackboard) -> i32 {
    let opponent = blackboard.opponent();

    if opponent == u8::from(Opponent::Master) {
        5
    } else if opponent == u8::from(Opponent::God) {
        6
    } else {
        4
    }
}

/// `TaskManager_NeedToReserveRawMaterials` (the built-in AI's reserve guard)
/// from the observed units: raw cargo of the team minus the raw consumption of
/// its stationary buildings; an own raw-cargo building at full storage releases
/// the reserve immediately.
fn need_to_reserve_raw_materials(blackboard: &AiBlackboard) -> bool {
    let Some(view) = blackboard.view() else {
        return true;
    };

    let mut raw = -10;

    for unit in &view.own_units {
        let cargo = ai_cargo_type_of(unit.unit_type);

        if unit.flags & unit_flags::STATIONARY != 0 {
            raw -= cargo_raw_consumption_rate(unit.unit_type, 1);

            if cargo == Some(AiCargoType::Raw) {
                raw += i32::from(unit.storage);

                let storage_max = base_unit_values(unit.unit_type).get_attribute(ATTRIB_STORAGE);
                if i32::from(unit.storage) == storage_max {
                    return false;
                }
            }
        } else if unit.flags & (unit_flags::MOBILE_LAND_UNIT | unit_flags::MOBILE_SEA_UNIT) != 0
            && cargo == Some(AiCargoType::Raw)
        {
            raw += i32::from(unit.storage);

            if unit.unit_type == UnitType::Engineer {
                raw -= 15;
            }

            if unit.unit_type == UnitType::Constructor {
                raw -= 30;
            }
        }
    }

    raw < 0
}

/// The complex a builder draws raw material from: a factory is a complex member
/// and carries `complex`; a mobile builder is not, so its pool is the complex of
/// the nearest own raw-material building (the same source the fetch picks).
fn builder_complex<'a>(
    blackboard: &'a AiBlackboard,
    builder: &ViewUnit,
) -> Option<&'a max_core::team::Complex> {
    if builder.complex.is_some() {
        return blackboard.complex_of(builder);
    }

    let view = blackboard.view()?;
    let mut best: Option<(i32, i16)> = None;

    for unit in &view.own_units {
        if unit.id == builder.id
            || unit.flags & unit_flags::STATIONARY == 0
            || unit.hits == 0
            || unit.storage <= 0
            || ai_cargo_type_of(unit.unit_type) != Some(AiCargoType::Raw)
        {
            continue;
        }

        let Some(complex) = unit.complex else {
            continue;
        };

        let dx = i32::from(unit.grid.x) - i32::from(builder.grid.x);
        let dy = i32::from(unit.grid.y) - i32::from(builder.grid.y);
        let distance = dx * dx + dy * dy;

        if best
            .map(|(best_distance, _)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((distance, complex));
        }
    }

    let (_, id) = best?;

    view.economy
        .complexes
        .iter()
        .find(|complex| complex.id == id)
}

/// Raw stock held by the stationary members of a complex.
fn complex_raw_stock(blackboard: &AiBlackboard, complex: i16) -> i32 {
    let Some(view) = blackboard.view() else {
        return 0;
    };

    view.own_units
        .iter()
        .filter(|unit| {
            unit.flags & unit_flags::STATIONARY != 0
                && unit.complex == Some(complex)
                && victory_cargo_type_of(unit.unit_type) == CargoType::Raw
        })
        .map(|unit| i32::from(unit.storage).max(0))
        .sum()
}

/// Net raw production per turn of a complex — the same sum as the built-in AI's
/// `complex_raw_profit`: powered mines add `raw_mining × difficulty / 4`; the
/// factories under construction do not subtract raw in the total variant
/// (`victory/production.rs`, the port charges their raw in the production phase).
fn complex_raw_profit(blackboard: &AiBlackboard, complex: i16) -> i32 {
    let Some(view) = blackboard.view() else {
        return 0;
    };

    let factor = mining_difficulty_factor(blackboard);
    let mut profit = 0;

    for unit in &view.own_units {
        if unit.flags & unit_flags::STATIONARY == 0
            || unit.complex != Some(complex)
            || unit.unit_type != UnitType::MiningStation
            || !matches!(unit.orders, UnitOrder::PowerOn | UnitOrder::NewAllocate)
        {
            continue;
        }

        profit += (i32::from(unit.raw_mining) * factor) / 4;
    }

    profit
}

/// `(stock, profit)` of the builder's material pool: the raw stock of its
/// complex plus its own cargo (raw taken from the pool stays part of the basis),
/// and the complex net raw profit per turn.
fn material_basis(blackboard: &AiBlackboard, builder: &ViewUnit) -> (i32, i32) {
    let own_storage = i32::from(builder.storage).max(0);

    let Some(complex) = builder_complex(blackboard, builder) else {
        return (own_storage, 0);
    };

    (
        complex_raw_stock(blackboard, complex.id) + own_storage,
        complex_raw_profit(blackboard, complex.id),
    )
}

/// The threat types whose countermeasure construction is accelerated when the
/// conjuncture marks the type as a critical threat (`docs/analysis/construction-acceleration.md`
/// §5, owner policy): `GunTurret` answers Ground and Naval, `AntiAir` answers
/// Air, and `TrainingHall`/`Infantry`/`Infiltrator` answer Infiltration.
fn countermeasure_threats(unit_type: UnitType) -> &'static [ThreatType] {
    match unit_type {
        UnitType::GunTurret => &[ThreatType::Ground, ThreatType::Naval],
        UnitType::AntiAir => &[ThreatType::Air],
        UnitType::TrainingHall | UnitType::Infantry | UnitType::Infiltrator => {
            &[ThreatType::Infiltration]
        }
        _ => &[],
    }
}

/// Whether a recorded alarm of this turn names `threat_type`.
///
/// The posture keeps the last consumed alarm for the log and the rate limit;
/// only the alarm of the current turn is an active signal, so a stale record
/// does not accelerate construction forever.
fn alarm_names_current_threat(blackboard: &AiBlackboard, threat_type: ThreatType) -> bool {
    let state = blackboard.threat_conjuncture();
    let Some(alarm) = state.alarm else {
        return false;
    };
    let turn = blackboard
        .view()
        .map_or(alarm.turn, |view| view.phase.turn_counter);

    alarm.turn == turn && alarm.types.contains(&Some(threat_type))
}

/// The defense-weight floor of a dominant critical threat: the conjuncture's
/// per-type alarm weight. A low dominant weight (a merely spotted enemy) stays
/// routine; the alarm fires at the same weight for a multi-type jump.
const CRITICAL_DEFENSE_WEIGHT: i32 = ALARM_TYPE_WEIGHT;

/// Whether the conjuncture marks `threat_type` as a **critical** threat: the
/// current alarm names the type, or the type is the dominant defense weight at
/// or above [`CRITICAL_DEFENSE_WEIGHT`].
///
/// The weight floor matters: a merely spotted enemy gives a low dominant weight
/// and must not turn every construction of a turret into an emergency; the
/// conjuncture's alarm fires at the per-type weight, so the two conditions agree
/// on what "critical" means.
fn threat_is_critical(blackboard: &AiBlackboard, threat_type: ThreatType) -> bool {
    let weights = blackboard.defense_weights();
    let dominant = blackboard.dominant_threat();

    (dominant == Some(threat_type) && weights[threat_type.index()] >= CRITICAL_DEFENSE_WEIGHT)
        || alarm_names_current_threat(blackboard, threat_type)
}

/// Whether the construction of `unit_type` is a critical-threat countermeasure
/// (`GunTurret`/`AntiAir`/`TrainingHall`/`Infantry`/`Infiltrator`) for an active
/// threat type. A critical threat is an independent acceleration source: it needs
/// no material surplus.
fn critical_countermeasure(blackboard: &AiBlackboard, unit_type: UnitType) -> bool {
    countermeasure_threats(unit_type)
        .iter()
        .any(|threat_type| threat_is_critical(blackboard, *threat_type))
}

/// `TaskCreateBuilding::BeginBuilding` rate decision with the owner's ladder:
/// the profit/stock ladder raises the rate to 2×/4×, the critical-threat
/// countermeasure is built at least at 2× even without a surplus, and the rate
/// is clamped by what a full cargo can sustain. The oracle's unconditional 2×
/// triggers (a mining station, a near-full own cargo) are removed.
pub(crate) fn mobile_builder_rate(
    blackboard: &AiBlackboard,
    builder: &ViewUnit,
    unit_type: UnitType,
) -> u16 {
    if !opponent_allows_acceleration(blackboard) {
        return 1;
    }

    let capacity = builder_capacity(builder.unit_type);
    let turns = heuristics::turns(unit_type);
    let reserve = need_to_reserve_raw_materials(blackboard);
    let (stock, profit) = material_basis(blackboard, builder);
    let ladder = if reserve {
        1
    } else {
        construction_acceleration_rate(profit, stock)
    };
    let chosen = with_critical_threat(ladder, critical_countermeasure(blackboard, unit_type));
    let max_rate = max_possible_build_rate(builder.unit_type, turns, capacity);

    chosen.min(max_rate.max(1) as u16).max(1)
}

/// `TaskCreateUnit::WaitForMaterials` rate decision with the owner's ladder: the
/// factory's complex stock and net raw profit pick 1×/2×/4×; an active critical
/// threat lifts a countermeasure unit (`Infantry`/`Infiltrator`) to at least 2×.
/// The oracle's unconditional `> 100` raw trigger is removed.
pub(crate) fn factory_rate(
    blackboard: &AiBlackboard,
    factory: &ViewUnit,
    unit_type: UnitType,
) -> u16 {
    if !opponent_allows_acceleration(blackboard) {
        return 1;
    }

    let Some(complex) = blackboard.complex_of(factory) else {
        return 1;
    };

    let stock = complex_raw_stock(blackboard, complex.id);
    let profit = complex_raw_profit(blackboard, complex.id);
    let reserve = need_to_reserve_raw_materials(blackboard);
    let ladder = if reserve {
        1
    } else {
        construction_acceleration_rate(profit, stock)
    };
    let turns = heuristics::turns(unit_type);
    let max_rate = max_possible_build_rate(factory.unit_type, turns, i32::from(i16::MAX));
    let mut chosen = with_critical_threat(ladder, critical_countermeasure(blackboard, unit_type))
        .min(max_rate.max(1) as u16)
        .max(1);

    // A factory pays from its complex every turn: do not start a rate the
    // complex cannot pay for even with this turn's net production.
    while chosen > 1 {
        let cost = cargo_raw_consumption_rate(factory.unit_type, i32::from(chosen));

        if cost > 0 && stock + profit < cost {
            chosen = if chosen == 4 { 2 } else { 1 };
        } else {
            break;
        }
    }

    chosen
}

/// Total raw consumption of a construction at `rate`, starting from a full
/// cargo — the same cascade as the built-in AI's `construction_demand`
/// (`turns_and_consumption`): the per-turn storage cap can trim the tail, and the
/// fetch never exceeds the cargo capacity.
pub(crate) fn construction_demand(builder: &ViewUnit, unit_type: UnitType, rate: u16) -> i32 {
    let capacity = builder_capacity(builder.unit_type);
    let mut turns = heuristics::turns(unit_type);
    let mut storage = capacity;
    let mut demand = 0;
    let mut rate = i32::from(rate.max(1));

    while turns > 0 {
        let limit = max_possible_build_rate(builder.unit_type, turns, storage).max(1);
        rate = rate.min(limit);

        let cost = cargo_raw_consumption_rate(builder.unit_type, rate);
        demand += cost;
        storage -= cost;
        turns -= rate;
    }

    demand.min(capacity)
}

/// Raw consumption of the **remaining** work of an active construction at its
/// current `build_rate`, from a full cargo. The per-turn cap can lower the rate
/// as the cargo is spent, so the remaining demand is smaller than
/// `build_time × rate(cost)` and always fits the cargo.
pub(crate) fn remaining_demand(builder: &ViewUnit) -> i32 {
    let capacity = builder_capacity(builder.unit_type);
    let mut turns = i32::from(builder.build_time);
    let mut storage = capacity;
    let mut demand = 0;
    let mut rate = i32::from(builder.build_rate.max(1));

    while turns > 0 {
        let limit = max_possible_build_rate(builder.unit_type, turns, storage).max(1);
        rate = rate.min(limit);

        let cost = cargo_raw_consumption_rate(builder.unit_type, rate);
        demand += cost;
        storage -= cost;
        turns -= rate;
    }

    demand.min(capacity)
}
