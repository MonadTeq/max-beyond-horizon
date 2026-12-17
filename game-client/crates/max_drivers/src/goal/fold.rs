//! The event fold of the goal layer
//! (`docs/ai/ai-goal-weight-architecture.md` §4).
//!
//! The fold is pure integer arithmetic: one event applies its need deltas
//! (saturating, clamped to `[0, WEIGHT_CAP]`), and a `Phase` boundary ages the
//! accumulated bias by moving every weight one step toward its base. The arrival
//! order of the events is the journal order; there is no RNG and no wall clock.
//!
//! Age is counted in turn boundaries: each `Phase` event decays the bias one step,
//! so an event's delta weakens by one unit per turn boundary until the weight is
//! back at `base` (§4, "Decay"). Because the fold never stores per-event deltas, the
//! decay is the documented one-step-toward-base move of every weight, which is the
//! aggregate form of `event_delta * decay(age)`.
//!
//! The resync repair (`rebuild_from_history`) recomputes the state from the
//! aggregated `ViewHistory` plus the retained journal tail, exactly as the census and
//! strategy layers repair a lost window. `rebuild_weights` recomputes the same fold
//! from scratch, so `rebuild_weights == fold_events` is the determinism gate.

use std::collections::VecDeque;

use max_core::enums::UnitType;
use max_core::observer::{AiVisibleEvent, ViewHistory};
use max_core::UnitTypeClassify;

use super::types::{NeedKind, NeedWeights, WeightState};

/// The upper bound of every need weight (`ai-goal-weight-architecture.md` §4).
pub const WEIGHT_CAP: i32 = 32;

/// The decay step applied to every weight at a `Phase` boundary (§4): the current
/// weight moves one unit toward the base.
pub const WEIGHT_DECAY_STEP: i32 = 1;

/// Adds `amount` to one need slot of `delta` with saturating arithmetic.
fn adjust(delta: &mut NeedWeights, kind: NeedKind, amount: i32) {
    delta.set(kind, delta.weight(kind).saturating_add(amount));
}

/// Whether `unit_type` is a structure whose damage or loss is an integrity finding
/// (a building, or the connector that keeps a station attached).
fn is_integrity_structure(unit_type: UnitType) -> bool {
    unit_type.is_building() || unit_type == UnitType::Connector
}

/// The delta of an own unit loss, independent of the unit type (the resync loss
/// counters carry no per-unit payload).
fn unit_destroyed_delta() -> NeedWeights {
    let mut delta = NeedWeights::default();

    adjust(&mut delta, NeedKind::Attack, 2);
    adjust(&mut delta, NeedKind::Defense, 1);

    delta
}

/// The delta of a sabotage on an own unit (the resync disable counter carries no
/// per-unit payload).
fn sabotage_delta() -> NeedWeights {
    let mut delta = NeedWeights::default();

    adjust(&mut delta, NeedKind::Integrity, 2);
    adjust(&mut delta, NeedKind::Defense, 1);

    delta
}

/// The integer delta one event contributes to the need weights (§4), before
/// clamping and decay.
///
/// `Phase` contributes no delta: it is the decay step handled by [`apply_event`].
/// `Chat` and `OrderRejected` are host facts and contribute nothing.
pub fn event_delta(event: &AiVisibleEvent) -> NeedWeights {
    let mut delta = NeedWeights::default();

    match event {
        AiVisibleEvent::Phase { .. }
        | AiVisibleEvent::Chat { .. }
        | AiVisibleEvent::OrderRejected { .. } => {}
        AiVisibleEvent::EnemySpotted { .. } => {
            adjust(&mut delta, NeedKind::Attack, 2);
            adjust(&mut delta, NeedKind::Defense, 2);
            adjust(&mut delta, NeedKind::Scouting, -1);
        }
        AiVisibleEvent::EnemyLost { .. } => {
            adjust(&mut delta, NeedKind::Scouting, 2);
            adjust(&mut delta, NeedKind::Attack, -1);
        }
        AiVisibleEvent::UnitAttacked { unit_type, .. } => {
            adjust(&mut delta, NeedKind::Defense, 2);
            adjust(&mut delta, NeedKind::Attack, 1);

            // The owner's "building damaged" fact reaches the fold through the
            // own-unit attack event (`UnitAttacked` carries the type). The
            // per-turn audit of §6.3 stays the authoritative integrity probe.
            if is_integrity_structure(*unit_type) {
                adjust(&mut delta, NeedKind::Integrity, 1);
            }
        }
        AiVisibleEvent::UnitDestroyed { unit_type, .. } => {
            delta = unit_destroyed_delta();

            // A destroyed building or connector is an integrity finding (the
            // "station detached" class: the lost connector must be replaced).
            if is_integrity_structure(*unit_type) {
                adjust(&mut delta, NeedKind::Integrity, 2);
            }
        }
        AiVisibleEvent::AttackAggregate { .. } => {
            adjust(&mut delta, NeedKind::Attack, 2);
            adjust(&mut delta, NeedKind::Defense, 1);
        }
        AiVisibleEvent::Production { unit_type, .. } => {
            if *unit_type == UnitType::EcoSphere {
                adjust(&mut delta, NeedKind::Score, 2);
                adjust(&mut delta, NeedKind::Economy, -1);
            } else if unit_type.is_combat() {
                adjust(&mut delta, NeedKind::Attack, 1);
                adjust(&mut delta, NeedKind::Economy, -1);
            }
        }
        AiVisibleEvent::Research { .. } => {
            adjust(&mut delta, NeedKind::Economy, 1);
        }
        AiVisibleEvent::Sabotage { .. } => {
            delta = sabotage_delta();
        }
        AiVisibleEvent::Industry { .. } => {
            adjust(&mut delta, NeedKind::Integrity, 2);
            adjust(&mut delta, NeedKind::Economy, 1);
        }
        AiVisibleEvent::MinefieldSpotted { .. } => {
            adjust(&mut delta, NeedKind::Defense, 2);
            adjust(&mut delta, NeedKind::Scouting, 1);
        }
        AiVisibleEvent::ResourceOpenAggregate { .. } => {
            adjust(&mut delta, NeedKind::Economy, 2);
        }
        AiVisibleEvent::EnemyCompositionAggregate { .. } => {
            adjust(&mut delta, NeedKind::Attack, 1);
            adjust(&mut delta, NeedKind::Defense, 1);
        }
    }

    delta
}

/// Clamps one weight to the `[0, WEIGHT_CAP]` range.
fn clamp_weight(weight: i32) -> i32 {
    weight.clamp(0, WEIGHT_CAP)
}

/// The clamped copy of a weight block.
fn clamped(weights: NeedWeights) -> NeedWeights {
    let mut clamped = NeedWeights::default();

    for kind in NeedKind::ALL {
        clamped.set(kind, clamp_weight(weights.weight(kind)));
    }

    clamped
}

/// The fold starting state: `current` is the clamped `base`, no event folded yet.
fn fold_start(base: NeedWeights) -> WeightState {
    WeightState {
        base,
        current: clamped(base),
        serial: 0,
        last_audit_turn: 0,
    }
}

/// Applies one event's delta to `current` with saturating arithmetic.
fn apply_delta(state: &mut WeightState, delta: NeedWeights) {
    for kind in NeedKind::ALL {
        let weight = state
            .current
            .weight(kind)
            .saturating_add(delta.weight(kind));

        state.current.set(kind, clamp_weight(weight));
    }
}

/// The `Phase` decay step: every weight moves one unit toward the clamped base and
/// never crosses it. Weights already at the base stay there.
fn decay_toward_base(state: &mut WeightState) {
    for kind in NeedKind::ALL {
        let base = clamp_weight(state.base.weight(kind));
        let current = state.current.weight(kind);
        let next = if current > base {
            current.saturating_sub(WEIGHT_DECAY_STEP).max(base)
        } else if current < base {
            current.saturating_add(WEIGHT_DECAY_STEP).min(base)
        } else {
            current
        };

        state.current.set(kind, clamp_weight(next));
    }
}

/// Applies one event to the weight state (the fold step).
///
/// A non-`Phase` event adds [`event_delta`] to `current` with saturating adds and
/// the `[0, WEIGHT_CAP]` clamp. A `Phase` event decays every weight one step toward
/// its base. `serial` advances by one folded event.
pub fn apply_event(state: &mut WeightState, event: &AiVisibleEvent) {
    if matches!(event, AiVisibleEvent::Phase { .. }) {
        decay_toward_base(state);
    } else {
        apply_delta(state, event_delta(event));
    }

    state.serial = state.serial.saturating_add(1);
}

/// Folds an event sequence from `base`, oldest event first.
///
/// This is the reference fold: it starts from the clamped base and applies every
/// event in order. The same function backs [`rebuild_weights`], so the two cannot
/// drift apart.
pub fn fold_events(base: NeedWeights, events: &[AiVisibleEvent]) -> WeightState {
    let mut state = fold_start(base);

    for event in events {
        apply_event(&mut state, event);
    }

    state
}

/// Folds the blackboard's retained journal from `base`, oldest event first.
pub fn fold_journal(base: NeedWeights, journal: &VecDeque<AiVisibleEvent>) -> WeightState {
    let mut state = fold_start(base);

    for event in journal {
        apply_event(&mut state, event);
    }

    state
}

/// Recomputes the weight state from scratch (the resync/fold equivalence reference).
///
/// The equivalence gate pins `rebuild_weights(base, events) == fold_events(base,
/// events)`: a drift is a determinism bug, not a tuning issue (§8 item 4).
pub fn rebuild_weights(base: NeedWeights, events: &[AiVisibleEvent]) -> WeightState {
    fold_events(base, events)
}

/// Scales a non-negative repair delta by a running history counter with saturating
/// arithmetic.
fn scaled_delta(delta: NeedWeights, count: u32) -> NeedWeights {
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    let mut scaled = NeedWeights::default();

    for kind in NeedKind::ALL {
        scaled.set(kind, delta.weight(kind).saturating_mul(count));
    }

    scaled
}

/// Rebuilds the weight state after a resync: the journal was cleared, so the lost
/// window is repaired by the aggregated `ViewHistory` and the retained journal tail.
///
/// The repair events are the three aggregates of the history (attack, resource,
/// enemy composition), folded in a deterministic `(seq, kind)` order with the
/// journal tail afterwards. The cumulative loss/disable counters carry no event
/// payload, so their deltas are applied once per counted fact at the resync turn.
/// `serial` becomes the journal serial anchor and `last_audit_turn` the resync turn;
/// both are written into the returned state as the determinism anchors.
pub fn rebuild_from_history(
    base: NeedWeights,
    history: &ViewHistory,
    retained_tail: &[AiVisibleEvent],
    journal_serial: u64,
    last_audit_turn: i32,
) -> WeightState {
    let mut state = fold_start(base);
    let mut repair = Vec::new();

    let mut attacks: Vec<_> = history.attacks_on_visible_enemy.iter().collect();
    attacks.sort_by_key(|record| record.enemy.0);
    for record in attacks {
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

    let mut resources: Vec<_> = history.resources_opened.iter().collect();
    resources.sort_by_key(|record| (record.grid.x, record.grid.y));
    for record in resources {
        repair.push(AiVisibleEvent::ResourceOpenAggregate {
            seq: record.opened_seq,
            grid: record.grid,
            kind: record.kind,
            amount: record.amount,
            opened_seq: record.opened_seq,
        });
    }

    let mut composition: Vec<_> = history.enemy_composition.iter().collect();
    composition.sort_by_key(|record| (record.team.0, record.unit_type as u8));
    for record in composition {
        repair.push(AiVisibleEvent::EnemyCompositionAggregate {
            seq: record.last_seen_seq,
            unit_type: record.unit_type,
            team: record.team,
            seen: record.seen,
            last_seen_seq: record.last_seen_seq,
        });
    }

    repair.sort_by_key(|event| (event.seq(), event.kind()));

    for event in &repair {
        apply_event(&mut state, event);
    }

    apply_delta(
        &mut state,
        scaled_delta(unit_destroyed_delta(), history.own_units_lost),
    );
    apply_delta(
        &mut state,
        scaled_delta(sabotage_delta(), history.own_units_disabled),
    );

    for event in retained_tail {
        apply_event(&mut state, event);
    }

    state.serial = journal_serial;
    state.last_audit_turn = last_audit_turn;

    state
}
