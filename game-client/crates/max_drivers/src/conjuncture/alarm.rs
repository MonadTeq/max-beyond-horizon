//! The alarm trigger of the conjuncture layer
//! (`docs/ai/defense-conjuncture-strategy.md` §7).
//!
//! The alarm is a pure predicate over the event-folded threat posture: a sharp
//! jump — several types at once, a steep per-turn delta, or a sustained
//! accumulation — arms a strategic evaluation inside the switch cooldown. The
//! decision is a threshold comparison over integers (no dice, no wall clock) and
//! the signal is rate-limited by its own `ALARM_COOLDOWN_TURNS`; the R3 override
//! and the alarm never share a counter (§7).

use super::settings::ConjunctureSettings;
use super::types::{AlarmLevel, AlarmSignal, AlarmTrigger, ThreatConjuncture, ThreatType};

/// The firing types and their count, in declaration order.
type TriggerTypes = ([Option<ThreatType>; ThreatType::COUNT], usize);

/// The alarm of the current tick, if the conjuncture crossed a threshold (§7),
/// with the default thresholds.
pub fn alarm_signal(state: &ThreatConjuncture, turn: i32) -> Option<AlarmSignal> {
    alarm_signal_with(state, turn, &ConjunctureSettings::default())
}

/// [`alarm_signal`] with the slot's tunable thresholds.
///
/// Precedence: the level-2 `Force` accumulation first, then the level-1
/// `MultiType`, `TurnDelta` and `Accumulated` thresholds. A non-positive
/// threshold disables its trigger; the `Accumulated` level-1 threshold must not
/// exceed the `Force` one to be reachable. The rate limit compares against the
/// last recorded alarm (`state.alarm`) — the field the strategic pass stamps
/// when it consumes the signal.
pub fn alarm_signal_with(
    state: &ThreatConjuncture,
    turn: i32,
    settings: &ConjunctureSettings,
) -> Option<AlarmSignal> {
    if let Some(last) = state.alarm {
        let cooling = settings.alarm_cooldown_turns > 0
            && turn.saturating_sub(last.turn) < settings.alarm_cooldown_turns;

        if cooling {
            return None;
        }
    }

    let total = sum_positive(&state.threat);

    if settings.alarm_force > 0 && total >= settings.alarm_force {
        return Some(signal(
            AlarmLevel::Force,
            AlarmTrigger::Accumulated { total },
            types_at_least(&state.threat, 1),
            turn,
        ));
    }

    if settings.alarm_min_types > 0 && settings.alarm_type_weight > 0 {
        let types = types_at_least(&state.threat, settings.alarm_type_weight);

        if types.1 >= settings.alarm_min_types {
            return Some(signal(
                AlarmLevel::Evaluate,
                AlarmTrigger::MultiType,
                types,
                turn,
            ));
        }
    }

    let delta = sum_positive(&state.turn_delta);

    if settings.alarm_turn_delta > 0 && delta >= settings.alarm_turn_delta {
        return Some(signal(
            AlarmLevel::Evaluate,
            AlarmTrigger::TurnDelta { delta },
            types_at_least(&state.turn_delta, 1),
            turn,
        ));
    }

    if settings.alarm_total > 0 && total >= settings.alarm_total {
        return Some(signal(
            AlarmLevel::Evaluate,
            AlarmTrigger::Accumulated { total },
            types_at_least(&state.threat, 1),
            turn,
        ));
    }

    None
}

/// The alarm signal with its level, trigger and firing types.
fn signal(
    level: AlarmLevel,
    trigger: AlarmTrigger,
    (types, types_len): TriggerTypes,
    turn: i32,
) -> AlarmSignal {
    AlarmSignal {
        level,
        trigger,
        types,
        types_len,
        turn,
    }
}

/// The types whose value reaches `threshold`, in declaration order.
fn types_at_least(values: &[i32; ThreatType::COUNT], threshold: i32) -> TriggerTypes {
    let mut types = [None; ThreatType::COUNT];
    let mut types_len = 0;

    for threat_type in ThreatType::ALL {
        if values[threat_type.index()] >= threshold {
            types[types_len] = Some(threat_type);
            types_len += 1;
        }
    }

    (types, types_len)
}

/// The saturating sum of the positive entries of one weight array.
fn sum_positive(values: &[i32; ThreatType::COUNT]) -> i32 {
    values
        .iter()
        .fold(0i32, |sum, value| sum.saturating_add((*value).max(0)))
}
