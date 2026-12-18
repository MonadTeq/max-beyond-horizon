//! The per-type defense countermeasure weights of the conjuncture layer
//! (`docs/ai/defense-conjuncture-strategy.md` §5, §8.1, §8.2).
//!
//! Every [`ThreatType`] gets one countermeasure weight:
//!
//! ```text
//! defense_weight(T) = threat(T) + pressure(T)
//!                   + (suspicion(T) > 0 && countermeasure_absent(T)
//!                      ? COUNTER_ABSENT_GAIN
//!                      : 0)
//! ```
//!
//! * `threat(T)` is the slow per-type weight of the event fold (§6); the view
//!   fallback [`per_type_threat`] sums the visible anchors of the type.
//! * `pressure(T)` is the fast per-type ring pressure at the hub (the future
//!   `ThreatMemory` target; the view fallback classifies the visible units).
//! * `countermeasure_absent(T)` is `true` when the slot owns **none** of the
//!   type's [`THREAT_PROFILES`] countermeasure units — no anti-air or fighter
//!   against Air, no turrets or ships against Naval, no turrets or army against
//!   Ground, no own infantry or infiltrators against Infiltration.
//!
//! All arithmetic is integer and saturating, the result is clamped to
//! `[0, DEFENSE_CAP]`, and the tie-break is the declaration order of
//! [`ThreatType`]. The projection is pure and RNG-free; the goal arbiter reads
//! [`defense_weights`] on the tick path for the `Defense` urgency (§8.1), while the
//! event-fold writer stays off the tick path until the phase-6 wiring.

use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::observer::events::is_mine;
use max_core::observer::{PlayerView, ViewEnemyUnit};

use crate::bt::blackboard::{chebyshev, THREAT_WEIGHT_SPOTTED, THREAT_WEIGHT_VISIBLE};
use crate::bt::heuristics;

use super::{classify, ThreatConjuncture, ThreatType, THREAT_PROFILES};

/// The gain of the counter-absence term when the enemy fields a type (suspicion
/// above zero) and the slot owns none of its countermeasure units (§5).
pub const COUNTER_ABSENT_GAIN: i32 = 2;

/// The upper bound of a defense weight (the `WEIGHT_CAP` precedent, §5).
pub const DEFENSE_CAP: i32 = 32;

/// `defense_weight(T)` from its terms.
///
/// The counter-absence term fires only when the type is suspected (`suspicion`
/// above zero) **and** the countermeasure is absent; a visible threat without
/// suspicion gains nothing from the absence. The sum saturates and the result is
/// clamped to `[0, DEFENSE_CAP]`.
pub fn defense_weight_of(
    threat: i32,
    pressure: i32,
    suspicion: i32,
    countermeasure_absent: bool,
) -> i32 {
    let absence = if suspicion > 0 && countermeasure_absent {
        COUNTER_ABSENT_GAIN
    } else {
        0
    };

    threat
        .saturating_add(pressure)
        .saturating_add(absence)
        .clamp(0, DEFENSE_CAP)
}

/// The per-type defense weights from the three per-type inputs, in
/// [`ThreatType::ALL`] order.
///
/// This is the fold-free form: the caller supplies the per-type threat and the
/// per-type suspicion of the current knowledge. [`defense_weights`] reads the
/// threat and suspicion from the conjuncture state instead.
pub fn defense_weights_of(
    threat: &[i32; ThreatType::COUNT],
    pressure: &[i32; ThreatType::COUNT],
    suspicion: &[i32; ThreatType::COUNT],
    countermeasure_absent: &[bool; ThreatType::COUNT],
) -> [i32; ThreatType::COUNT] {
    ThreatType::ALL.map(|threat_type| {
        let index = threat_type.index();

        defense_weight_of(
            threat[index],
            pressure[index],
            suspicion[index],
            countermeasure_absent[index],
        )
    })
}

/// The per-type defense weights from the conjuncture fold, in
/// [`ThreatType::ALL`] order.
///
/// `pressure` is the fast per-tick projection ([`per_type_pressure`]) and
/// `countermeasure_absent` the ownership check ([`countermeasure_absent`]).
pub fn defense_weights(
    state: &ThreatConjuncture,
    pressure: &[i32; ThreatType::COUNT],
    countermeasure_absent: &[bool; ThreatType::COUNT],
) -> [i32; ThreatType::COUNT] {
    defense_weights_of(
        &state.threat,
        pressure,
        &state.suspicion,
        countermeasure_absent,
    )
}

/// The defense weight of one type from the conjuncture fold.
pub fn defense_weight(
    state: &ThreatConjuncture,
    pressure: &[i32; ThreatType::COUNT],
    countermeasure_absent: &[bool; ThreatType::COUNT],
    threat_type: ThreatType,
) -> i32 {
    let index = threat_type.index();

    defense_weight_of(
        state.threat[index],
        pressure[index],
        state.suspicion[index],
        countermeasure_absent[index],
    )
}

/// The per-type anchor weight of the visible enemies (`threat(T)`), classified
/// by [`classify`] and accumulated with saturation.
///
/// This is the view fallback of the future `ThreatMemory` anchor aggregate
/// (§8.2). An anchor weighs `base · max(attack · shots, 1)` like the driver
/// [`ThreatMap`](crate::bt::ThreatMap): `THREAT_WEIGHT_SPOTTED` for a spotted
/// enemy and `THREAT_WEIGHT_VISIBLE` for a merely visible one. Non-threats and
/// mines are not view anchors (the event fold reaches a mine through
/// `MinefieldSpotted`), matching `ThreatMap::from_view`.
pub fn per_type_threat_from_units(units: &[ViewEnemyUnit]) -> [i32; ThreatType::COUNT] {
    let mut weights = [0i32; ThreatType::COUNT];

    for unit in units.iter().filter(|unit| !is_mine(unit.unit_type)) {
        let Some(threat_type) = classify(unit.unit_type) else {
            continue;
        };
        let slot = &mut weights[threat_type.index()];

        *slot = (*slot).saturating_add(anchor_weight(unit));
    }

    weights
}

/// The per-type anchor weight of the view's visible enemies (`threat(T)`).
pub fn per_type_threat(view: &PlayerView) -> [i32; ThreatType::COUNT] {
    per_type_threat_from_units(&view.visible_units)
}

/// The per-type ring pressure at `hub` (`pressure(T)`), the fast term.
///
/// Every visible enemy of a threat type contributes its share
/// `weight · (reach − distance) / reach` of the ring at the hub, the same
/// integer division as `ThreatMap::damage_at`; outside the ring it contributes
/// nothing. This is the view fallback of the future `ThreatMemory` anchor
/// projection (§8.2).
pub fn per_type_pressure_from_units(
    units: &[ViewEnemyUnit],
    hub: Point,
) -> [i32; ThreatType::COUNT] {
    let mut pressure = [0i32; ThreatType::COUNT];

    for unit in units.iter().filter(|unit| !is_mine(unit.unit_type)) {
        let Some(threat_type) = classify(unit.unit_type) else {
            continue;
        };
        let slot = &mut pressure[threat_type.index()];

        *slot = (*slot).saturating_add(ring_pressure(unit, hub));
    }

    pressure
}

/// The per-type ring pressure of the view's visible enemies at `hub`.
pub fn per_type_pressure(view: &PlayerView, hub: Point) -> [i32; ThreatType::COUNT] {
    per_type_pressure_from_units(&view.visible_units, hub)
}

/// The own anchor weight of one visible enemy (the `ThreatMap` entry weight).
fn anchor_weight(unit: &ViewEnemyUnit) -> i32 {
    let base = if unit.spotted {
        THREAT_WEIGHT_SPOTTED
    } else {
        THREAT_WEIGHT_VISIBLE
    };
    let damage = u32::try_from(heuristics::damage(unit.unit_type).max(1)).unwrap_or(1);

    i32::try_from(u32::from(base).saturating_mul(damage)).unwrap_or(i32::MAX)
}

/// The ring pressure one visible enemy exerts at `hub`.
fn ring_pressure(unit: &ViewEnemyUnit, hub: Point) -> i32 {
    let reach = i32::from(heuristics::reach(unit.unit_type));

    if reach <= 0 {
        return 0;
    }

    let distance = i32::from(chebyshev(unit.grid, hub));

    if distance > reach {
        return 0;
    }

    anchor_weight(unit).saturating_mul(reach - distance) / reach
}

/// Which threat types have **no** own countermeasure unit: `true` where the
/// slot owns none of the type's [`THREAT_PROFILES`] countermeasure types.
pub fn countermeasure_absent_of(
    own_types: impl IntoIterator<Item = UnitType>,
) -> [bool; ThreatType::COUNT] {
    let mut present = [false; ThreatType::COUNT];

    for unit_type in own_types {
        for threat_type in ThreatType::ALL {
            if THREAT_PROFILES[threat_type.index()]
                .countermeasure
                .contains(&unit_type)
            {
                present[threat_type.index()] = true;
            }
        }
    }

    present.map(|present| !present)
}

/// Which threat types have no own countermeasure unit in the view.
pub fn countermeasure_absent(view: &PlayerView) -> [bool; ThreatType::COUNT] {
    countermeasure_absent_of(view.own_units.iter().map(|unit| unit.unit_type))
}

/// The per-type defense weights from the current view fallback: the per-type
/// anchors and ring pressure of the visible enemies, the suspicion of the
/// conjuncture fold and the ownership check of the own units.
///
/// The view fallback is Fair Play and stays pure (§8.2, N12); the
/// `ThreatMemory` target replaces the two view projections without changing the
/// formula.
pub fn defense_weights_from_view(
    view: &PlayerView,
    state: &ThreatConjuncture,
    hub: Point,
) -> [i32; ThreatType::COUNT] {
    let threat = per_type_threat(view);
    let pressure = per_type_pressure(view, hub);
    let absent = countermeasure_absent(view);

    defense_weights_of(&threat, &pressure, &state.suspicion, &absent)
}

/// The dominant defense type: the highest weight, ties kept in declaration
/// order ([`ThreatType::ALL`]).
///
/// With every weight zero the first type (Naval) is the deterministic answer.
pub fn dominant(weights: &[i32; ThreatType::COUNT]) -> ThreatType {
    let mut best = ThreatType::Naval;

    for threat_type in ThreatType::ALL.into_iter().skip(1) {
        if weights[threat_type.index()] > weights[best.index()] {
            best = threat_type;
        }
    }

    best
}
