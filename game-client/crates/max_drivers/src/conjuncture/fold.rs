//! The event fold of the conjuncture layer
//! (`docs/ai/defense-conjuncture-strategy.md` §6, §9).
//!
//! The per-type threat posture is a pure integer fold over the `AiVisibleEvent`
//! journal: every relevant event contributes a **threat** delta (how dangerous a
//! type is right now) and/or a **suspicion** delta (the latent "the enemy fields
//! this type" knowledge), the adds saturate, every array is clamped to its cap,
//! and a `Phase` boundary decays both arrays one step toward zero and resets the
//! per-turn `turn_delta` window. The arrival order of the events is the journal
//! order; there is no RNG and no wall clock (§9).
//!
//! [`fold_events`], [`rebuild_conjuncture`] and [`rebuild_from_history`] are the
//! resync/fold equivalence surface: the incremental fold and the from-scratch
//! rebuild run the same function over the same events, and the resync repair
//! recomputes the state from the aggregated `ViewHistory` plus the retained
//! journal tail, the `goal/fold.rs` pattern.
//!
//! **Attacker attribution.** `UnitAttacked` and `UnitDestroyed` name the own
//! victim, not the attacker. The pure fold therefore applies the §6 blind-hit
//! rule: an own attack or loss with no attributable attacker adds
//! [`BLIND_HIT_WEIGHT`] to the Infiltration threat. [`infer_attacker`] implements
//! the nearest visible combat-anchor inference and [`apply_event_attributed`] /
//! [`event_delta_attributed`] accept the resolved attacker type. The blackboard
//! event-fold writer supplies the inference from the current snapshot, so the
//! live posture uses the visible attacker while the reference fold over an event
//! sequence stays a pure function of that sequence.
//!
//! The driver tick folds the journal through the blackboard writer before the
//! strategic pass, so the alarm sees the current posture. The fold consumes no RNG
//! and touches no snapshot or CRC state.

use std::collections::VecDeque;

use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::observer::events::is_mine;
use max_core::observer::{AiVisibleEvent, ViewEnemyUnit, ViewHistory};

use crate::bt::blackboard::chebyshev;
use crate::bt::heuristics;

use super::{classify, ThreatConjuncture, ThreatType};

/// The threat delta of the `EnemySpotted` event (§6).
pub const VISIBLE_WEIGHT: i32 = 2;
/// The threat delta of an `UnitAttacked` event with an inferred attacker (§6).
pub const ATTACKED_WEIGHT: i32 = 2;
/// The threat delta of an `UnitDestroyed` event with an inferred attacker (§6).
pub const DESTROYED_WEIGHT: i32 = 3;
/// The threat delta of the `Sabotage` event — always the Infiltration type (§6).
pub const SABOTAGE_WEIGHT: i32 = 4;
/// The threat delta of the `MinefieldSpotted` event (§6).
pub const MINE_WEIGHT: i32 = 1;
/// The threat delta of an own attack or loss with no visible attacker (§6).
pub const BLIND_HIT_WEIGHT: i32 = 1;
/// The threat delta of the `AttackAggregate` contact event (§6).
pub const CONTACT_WEIGHT: i32 = 1;
/// The suspicion delta of a spotted unit, a mine, or a sabotage (each `+1`).
pub const SUSPICION_GAIN: i32 = 1;
/// The upper bound of every per-type threat weight.
pub const THREAT_CAP: i32 = 32;
/// The upper bound of every per-type suspicion.
pub const SUSPICION_CAP: i32 = 16;
/// The decay step of a `Phase` boundary for every threat weight.
pub const THREAT_DECAY_STEP: i32 = 1;
/// The decay step of a `Phase` boundary for every suspicion weight.
pub const SUSPICION_DECAY_STEP: i32 = 1;

/// The additive threat and suspicion effect of one event, in [`ThreatType::ALL`]
/// order.
///
/// The fields are signed deltas: a negative threat delta is the `EnemyLost` drop.
/// The `EnemyCompositionAggregate` census refresh is not additive (it raises the
/// suspicion to the cumulative `seen` count); [`apply_event`] handles it directly.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThreatDelta {
    /// The per-type threat delta.
    pub threat: [i32; ThreatType::COUNT],
    /// The per-type suspicion delta.
    pub suspicion: [i32; ThreatType::COUNT],
}

impl ThreatDelta {
    /// Adds `amount` to one threat slot with saturating arithmetic.
    fn add_threat(&mut self, threat_type: ThreatType, amount: i32) {
        let slot = &mut self.threat[threat_type.index()];

        *slot = slot.saturating_add(amount);
    }

    /// Adds `amount` to one suspicion slot with saturating arithmetic.
    fn add_suspicion(&mut self, threat_type: ThreatType, amount: i32) {
        let slot = &mut self.suspicion[threat_type.index()];

        *slot = slot.saturating_add(amount);
    }

    /// Whether every threat and suspicion delta is zero.
    pub fn is_zero(&self) -> bool {
        self.threat.iter().all(|delta| *delta == 0)
            && self.suspicion.iter().all(|delta| *delta == 0)
    }
}

/// The integer delta one event contributes to the threat posture (§6), before the
/// cap and the decay.
///
/// This is the pure event-sequence form: an own attack or loss without a visible
/// attacker is the §6 blind hit (the Infiltration threat). Use
/// [`event_delta_attributed`] to attribute it to an inferred attacker.
///
/// `Phase` contributes no delta (it is the decay step of [`apply_event`]), and
/// `EnemyCompositionAggregate` contributes no additive delta (the census refresh
/// is absolute, not additive). Host facts and the other own-side events carry no
/// threat fact.
pub fn event_delta(event: &AiVisibleEvent) -> ThreatDelta {
    event_delta_attributed(event, None)
}

/// The integer delta one event contributes to the threat posture (§6) with the
/// attacker of an own attack or loss resolved.
///
/// `attacker` is the inferred attacker type of a `UnitAttacked`/`UnitDestroyed`
/// event; `None` is the blind hit — the strong stealth signal that raises the
/// Infiltration threat instead. The argument is ignored for the other events.
pub fn event_delta_attributed(event: &AiVisibleEvent, attacker: Option<ThreatType>) -> ThreatDelta {
    let mut delta = ThreatDelta::default();

    match event {
        AiVisibleEvent::EnemySpotted { unit_type, .. } => {
            if let Some(threat_type) = classify(*unit_type) {
                delta.add_threat(threat_type, VISIBLE_WEIGHT);
                delta.add_suspicion(threat_type, SUSPICION_GAIN);
            }

            // A spotted APC is a commando carrier: it classifies as Ground but
            // also raises the latent infiltration suspicion (§3, §6).
            if *unit_type == UnitType::ArmouredPersonnelCarrier {
                delta.add_suspicion(ThreatType::Infiltration, SUSPICION_GAIN);
            }
        }
        AiVisibleEvent::EnemyLost { unit_type, .. } => {
            if let Some(threat_type) = classify(*unit_type) {
                delta.add_threat(threat_type, -VISIBLE_WEIGHT);
            }
        }
        AiVisibleEvent::UnitAttacked { .. } => match attacker {
            Some(threat_type) => delta.add_threat(threat_type, ATTACKED_WEIGHT),
            None => delta.add_threat(ThreatType::Infiltration, BLIND_HIT_WEIGHT),
        },
        AiVisibleEvent::UnitDestroyed { .. } => match attacker {
            Some(threat_type) => delta.add_threat(threat_type, DESTROYED_WEIGHT),
            None => delta.add_threat(ThreatType::Infiltration, BLIND_HIT_WEIGHT),
        },
        AiVisibleEvent::Sabotage { .. } => {
            delta.add_threat(ThreatType::Infiltration, SABOTAGE_WEIGHT);
            delta.add_suspicion(ThreatType::Infiltration, SUSPICION_GAIN);
        }
        AiVisibleEvent::AttackAggregate { unit_type, .. } => {
            if let Some(threat_type) = classify(*unit_type) {
                delta.add_threat(threat_type, CONTACT_WEIGHT);
            }
        }
        AiVisibleEvent::MinefieldSpotted { mine_type, .. } => {
            if let Some(threat_type) = classify(*mine_type) {
                delta.add_threat(threat_type, MINE_WEIGHT);
                delta.add_suspicion(threat_type, SUSPICION_GAIN);
            }
        }
        // `Phase` is the decay step of `apply_event`; the census refresh sets the
        // suspicion in `apply_event`; the remaining events carry no threat fact.
        AiVisibleEvent::Phase { .. }
        | AiVisibleEvent::Production { .. }
        | AiVisibleEvent::Research { .. }
        | AiVisibleEvent::Industry { .. }
        | AiVisibleEvent::Chat { .. }
        | AiVisibleEvent::OrderRejected { .. }
        | AiVisibleEvent::ResourceOpenAggregate { .. }
        | AiVisibleEvent::EnemyCompositionAggregate { .. } => {}
    }

    delta
}

/// Clamps one threat weight to `[0, THREAT_CAP]`.
fn clamp_threat(weight: i32) -> i32 {
    weight.clamp(0, THREAT_CAP)
}

/// Clamps one suspicion weight to `[0, SUSPICION_CAP]`.
fn clamp_suspicion(weight: i32) -> i32 {
    weight.clamp(0, SUSPICION_CAP)
}

/// The clamped copy of the starting state. The serial, the decay anchor and the
/// alarm are preserved; the three weight arrays are clamped into their ranges.
fn fold_start(base: ThreatConjuncture) -> ThreatConjuncture {
    ThreatConjuncture {
        threat: base.threat.map(clamp_threat),
        suspicion: base.suspicion.map(clamp_suspicion),
        turn_delta: base.turn_delta.map(clamp_threat),
        serial: base.serial,
        last_decay_turn: base.last_decay_turn,
        alarm: base.alarm,
    }
}

/// Applies one additive delta to the threat, suspicion and per-turn arrays.
///
/// The threat and suspicion adds saturate and clamp to their caps. The per-turn
/// window accumulates the same nominal threat delta for the alarm's "sharp jump"
/// input, clamped to `[0, THREAT_CAP]` so the fold stays bounded.
fn apply_delta(state: &mut ThreatConjuncture, delta: &ThreatDelta) {
    for threat_type in ThreatType::ALL {
        let index = threat_type.index();

        state.threat[index] = clamp_threat(state.threat[index].saturating_add(delta.threat[index]));
        state.suspicion[index] =
            clamp_suspicion(state.suspicion[index].saturating_add(delta.suspicion[index]));
        state.turn_delta[index] =
            clamp_threat(state.turn_delta[index].saturating_add(delta.threat[index]));
    }
}

/// Applies the `Phase` decay step: every threat and suspicion weight moves one step
/// toward zero, and the per-turn window resets.
fn decay(state: &mut ThreatConjuncture, turn: i32) {
    for threat_type in ThreatType::ALL {
        let index = threat_type.index();

        state.threat[index] = clamp_threat(state.threat[index].saturating_sub(THREAT_DECAY_STEP));
        state.suspicion[index] =
            clamp_suspicion(state.suspicion[index].saturating_sub(SUSPICION_DECAY_STEP));
        state.turn_delta[index] = 0;
    }

    state.last_decay_turn = turn;
}

/// Applies the `EnemyCompositionAggregate` census refresh.
///
/// The census is cumulative and per unit type; a threat type covers several unit
/// types, so the per-type suspicion becomes the largest census count of its
/// class, clamped to `SUSPICION_CAP`. A refresh never lowers the suspicion a
/// previous sighting or census record raised.
fn observe_census(state: &mut ThreatConjuncture, unit_type: UnitType, seen: u16) {
    let Some(threat_type) = classify(unit_type) else {
        return;
    };
    let seen = i32::from(seen);
    let slot = &mut state.suspicion[threat_type.index()];

    *slot = clamp_suspicion((*slot).max(seen));
}

/// Applies one event to the threat posture (the fold step).
///
/// A `Phase` event decays every threat and suspicion weight one step toward zero
/// and resets the per-turn `turn_delta` window. An `EnemyCompositionAggregate`
/// raises the suspicion of its class to the cumulative `seen` count. Every other
/// event adds [`event_delta`] with saturating arithmetic and the caps. An own
/// attack or loss is the §6 blind hit when no visible attacker is supplied. The
/// `serial` advances by one folded event, including ignored events.
pub fn apply_event(state: &mut ThreatConjuncture, event: &AiVisibleEvent) {
    apply_event_attributed(state, event, None);
}

/// Applies one event to the threat posture with the attacker of an own attack or
/// loss resolved (§6).
///
/// `attacker` is the inferred visible attacker type; `None` is the blind hit.
pub fn apply_event_attributed(
    state: &mut ThreatConjuncture,
    event: &AiVisibleEvent,
    attacker: Option<ThreatType>,
) {
    match event {
        AiVisibleEvent::Phase { turn_counter, .. } => decay(state, *turn_counter),
        AiVisibleEvent::EnemyCompositionAggregate {
            unit_type, seen, ..
        } => {
            observe_census(state, *unit_type, *seen);
        }
        _ => apply_delta(state, &event_delta_attributed(event, attacker)),
    }

    state.serial = state.serial.saturating_add(1);
}

/// Folds an event sequence from `base`, oldest event first.
///
/// The reference fold: it starts from the clamped `base` and applies every event
/// in order. The same function backs [`rebuild_conjuncture`], so the two cannot
/// drift apart.
pub fn fold_events(base: ThreatConjuncture, events: &[AiVisibleEvent]) -> ThreatConjuncture {
    let mut state = fold_start(base);

    for event in events {
        apply_event(&mut state, event);
    }

    state
}

/// Folds the blackboard's retained journal from `base`, oldest event first.
pub fn fold_journal(
    base: ThreatConjuncture,
    journal: &VecDeque<AiVisibleEvent>,
) -> ThreatConjuncture {
    let mut state = fold_start(base);

    for event in journal {
        apply_event(&mut state, event);
    }

    state
}

/// Recomputes the threat posture from scratch (the resync/fold equivalence
/// reference).
///
/// The equivalence gate pins `rebuild_conjuncture(base, events) == fold_events(base,
/// events)`: a drift is a determinism bug, not a tuning issue (§9 item 4).
pub fn rebuild_conjuncture(
    base: ThreatConjuncture,
    events: &[AiVisibleEvent],
) -> ThreatConjuncture {
    fold_events(base, events)
}

/// The repair events of the aggregated `ViewHistory`, in the canonical
/// `(seq, kind)` order.
///
/// The history carries the attack aggregates and the cumulative enemy composition
/// of the window; both are rebuilt as their `AiVisibleEvent` form, exactly as the
/// goal fold's resync repair does (§9 item 4).
fn history_repair_events(history: &ViewHistory) -> Vec<AiVisibleEvent> {
    let mut repair = Vec::new();

    for record in &history.attacks_on_visible_enemy {
        repair.push(AiVisibleEvent::AttackAggregate {
            seq: record.last_seq,
            enemy: record.enemy,
            unit_type: record.unit_type,
            attacks: record.attacks,
            window_ticks: history.window_ticks,
            first_seq: record.first_seq,
            last_seq: record.last_seq,
        });
    }

    for record in &history.enemy_composition {
        repair.push(AiVisibleEvent::EnemyCompositionAggregate {
            seq: record.last_seen_seq,
            unit_type: record.unit_type,
            team: record.team,
            seen: record.seen,
            last_seen_seq: record.last_seen_seq,
        });
    }

    repair.sort_by_key(|event| (event.seq(), event.kind()));

    repair
}

/// Rebuilds the threat posture after a resync from the aggregated `ViewHistory`
/// and the retained journal tail (§9 item 4).
///
/// The lost window is repaired by the history aggregates (the attack records and
/// the cumulative enemy composition), then the own-loss and own-disable counters
/// are applied once per counted fact as the blind hit and the sabotage action
/// (the counters carry no per-event payload), and the retained journal tail is
/// folded afterwards. The repair is historical, so the per-turn `turn_delta`
/// window restarts at zero; the retained tail may fill it again. `serial` becomes
/// the journal serial anchor and `last_decay_turn` is stamped with the resync
/// turn, both determinism anchors.
///
/// `base` is the zero state of a full repair; it should not carry an accumulated
/// posture the history would count twice.
pub fn rebuild_from_history(
    base: ThreatConjuncture,
    history: &ViewHistory,
    retained_tail: &[AiVisibleEvent],
    journal_serial: u64,
    last_decay_turn: i32,
) -> ThreatConjuncture {
    let mut state = fold_start(base);

    state.turn_delta = [0; ThreatType::COUNT];

    for event in &history_repair_events(history) {
        apply_event(&mut state, event);
    }

    let lost = i32::try_from(history.own_units_lost)
        .unwrap_or(i32::MAX)
        .max(0);
    let mut loss_delta = ThreatDelta::default();

    loss_delta.add_threat(
        ThreatType::Infiltration,
        BLIND_HIT_WEIGHT.saturating_mul(lost),
    );
    apply_delta(&mut state, &loss_delta);

    let disabled = i32::try_from(history.own_units_disabled)
        .unwrap_or(i32::MAX)
        .max(0);
    let mut sabotage_delta = ThreatDelta::default();

    sabotage_delta.add_threat(
        ThreatType::Infiltration,
        SABOTAGE_WEIGHT.saturating_mul(disabled),
    );
    sabotage_delta.add_suspicion(
        ThreatType::Infiltration,
        SUSPICION_GAIN.saturating_mul(disabled),
    );
    apply_delta(&mut state, &sabotage_delta);

    // The repair is historical, not part of the current turn window.
    state.turn_delta = [0; ThreatType::COUNT];

    for event in retained_tail {
        apply_event(&mut state, event);
    }

    state.serial = journal_serial;
    state.last_decay_turn = last_decay_turn;

    state
}

/// Infers the attacker type of an own-unit attack or loss from the nearest
/// visible combat anchor (§6).
///
/// An anchor is eligible when its type classifies as a threat, it can legally
/// attack `victim_type` (`heuristics::can_attack_target`), and the victim cell is
/// inside its weapon reach. The nearest eligible anchor wins by the Chebyshev
/// distance, then the cell coordinates — the `ThreatMap::nearest_enemy` discipline.
/// `None` is the blind hit: the stealth suspect that raises the Infiltration
/// threat.
pub fn infer_attacker(
    victim_cell: Point,
    victim_type: UnitType,
    visible_units: &[ViewEnemyUnit],
) -> Option<ThreatType> {
    visible_units
        .iter()
        .filter(|unit| !is_mine(unit.unit_type))
        .filter_map(|unit| {
            let threat_type = classify(unit.unit_type)?;
            let reach = i32::from(heuristics::reach(unit.unit_type));

            if reach <= 0 || !heuristics::can_attack_target(unit.unit_type, victim_type) {
                return None;
            }

            let distance = i32::from(chebyshev(unit.grid, victim_cell));

            if distance > reach {
                return None;
            }

            Some((distance, unit.grid.x, unit.grid.y, threat_type))
        })
        .min_by_key(|(distance, x, y, _)| (*distance, *x, *y))
        .map(|(_, _, _, threat_type)| threat_type)
}
