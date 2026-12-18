//! Unit tests of the conjuncture alarm trigger
//! (`docs/ai/defense-conjuncture-strategy.md` §7).
//!
//! They pin the pure threshold predicate: the MultiType, TurnDelta, Accumulated
//! and Force conditions, their precedence, the firing type list and the alarm's
//! own cooldown. No RNG and no blackboard: the state is a value.

use super::*;

/// A posture with the given threat array and a zero per-turn window.
fn posture(threat: [i32; ThreatType::COUNT]) -> ThreatConjuncture {
    ThreatConjuncture {
        threat,
        ..ThreatConjuncture::default()
    }
}

/// A quiet posture — and a zero threshold — never arms an alarm.
#[test]
fn a_quiet_posture_never_arms_an_alarm() {
    assert_eq!(alarm_signal(&ThreatConjuncture::default(), 10), None);

    let mut settings = ConjunctureSettings {
        alarm_min_types: 0,
        alarm_type_weight: 0,
        alarm_turn_delta: 0,
        alarm_total: 0,
        alarm_force: 0,
        alarm_cooldown_turns: 0,
        defense_bias: 0,
    };
    let loud = ThreatConjuncture {
        threat: [32; ThreatType::COUNT],
        turn_delta: [32; ThreatType::COUNT],
        ..ThreatConjuncture::default()
    };

    assert_eq!(
        alarm_signal_with(&loud, 10, &settings),
        None,
        "a zero threshold disables its trigger"
    );

    settings.alarm_total = 24;

    assert_eq!(
        alarm_signal_with(&loud, 10, &settings),
        Some(AlarmSignal {
            level: AlarmLevel::Evaluate,
            trigger: AlarmTrigger::Accumulated { total: 128 },
            types: [
                Some(ThreatType::Naval),
                Some(ThreatType::Air),
                Some(ThreatType::Ground),
                Some(ThreatType::Infiltration),
            ],
            types_len: 4,
            turn: 10,
        }),
        "a single enabled threshold still fires"
    );
}

/// MultiType fires on at least two types at the per-type weight; one type never
/// does, and the firing list is in declaration order.
#[test]
fn the_multi_type_alarm_needs_the_minimum_number_of_types() {
    let signal = alarm_signal(&posture([8, 8, 0, 0]), 12).expect("two types at the weight");

    assert_eq!(signal.level, AlarmLevel::Evaluate);
    assert_eq!(signal.trigger, AlarmTrigger::MultiType);
    assert_eq!(
        signal.types,
        [Some(ThreatType::Naval), Some(ThreatType::Air), None, None]
    );
    assert_eq!(signal.types_len, 2);
    assert_eq!(signal.turn, 12);

    assert_eq!(
        alarm_signal(&posture([8, 7, 0, 0]), 12),
        None,
        "the second type is below the weight"
    );
    assert_eq!(
        alarm_signal(&posture([0, 9, 0, 9]), 12)
            .expect("two non-adjacent types fire")
            .types,
        [
            Some(ThreatType::Air),
            Some(ThreatType::Infiltration),
            None,
            None
        ],
        "the firing types are packed in declaration order"
    );
}

/// The accumulated per-turn delta fires the Evaluate alarm and records the total.
#[test]
fn the_turn_delta_alarm_records_the_accumulated_delta() {
    let state = ThreatConjuncture {
        turn_delta: [3, 4, 5, 0],
        ..ThreatConjuncture::default()
    };
    let signal = alarm_signal(&state, 12).expect("the delta crosses the threshold");

    assert_eq!(signal.level, AlarmLevel::Evaluate);
    assert_eq!(signal.trigger, AlarmTrigger::TurnDelta { delta: 12 });
    assert_eq!(signal.types_len, 3, "every positive delta is a contributor");
    assert_eq!(
        signal.types,
        [
            Some(ThreatType::Naval),
            Some(ThreatType::Air),
            Some(ThreatType::Ground),
            None,
        ]
    );

    let quiet = ThreatConjuncture {
        turn_delta: [3, 4, 4, 0],
        ..ThreatConjuncture::default()
    };

    assert_eq!(
        alarm_signal(&quiet, 12),
        None,
        "11 is below the delta threshold"
    );

    let single = ThreatConjuncture {
        turn_delta: [12, 0, 0, 0],
        ..ThreatConjuncture::default()
    };

    assert_eq!(
        alarm_signal(&single, 12).map(|signal| signal.trigger),
        Some(AlarmTrigger::TurnDelta { delta: 12 }),
        "one type's delta reaches the threshold on its own"
    );
}

/// The sustained accumulation is an Evaluate alarm at the level-1 total and a
/// Force alarm at the level-2 total; the Force threshold has precedence.
#[test]
fn the_accumulated_alarm_escalates_to_force() {
    let evaluate = alarm_signal(&posture([20, 4, 0, 0]), 12).expect("total 24 fires");

    assert_eq!(evaluate.level, AlarmLevel::Evaluate);
    assert_eq!(evaluate.trigger, AlarmTrigger::Accumulated { total: 24 });
    assert_eq!(evaluate.types_len, 2);

    assert_eq!(
        alarm_signal(&posture([20, 3, 0, 0]), 12),
        None,
        "total 23 is below the level-1 total"
    );

    let force = alarm_signal(&posture([10, 10, 10, 10]), 12).expect("total 40 forces");

    assert_eq!(force.level, AlarmLevel::Force);
    assert_eq!(force.trigger, AlarmTrigger::Accumulated { total: 40 });
    assert_eq!(force.types_len, 4);
    assert_eq!(
        alarm_signal(&posture([20, 19, 0, 0]), 12).map(|signal| signal.level),
        Some(AlarmLevel::Evaluate),
        "39 is below the Force total (the two types still fire MultiType)"
    );

    let mut settings = ConjunctureSettings::default();

    settings.alarm_force = 39;
    assert_eq!(
        alarm_signal_with(&posture([20, 19, 0, 0]), 12, &settings).map(|signal| signal.level),
        Some(AlarmLevel::Force),
        "the Force threshold is tunable"
    );
}

/// One alarm per cooldown window: the recorded alarm suppresses the next
/// `alarm_cooldown_turns - 1` turns and allows the signal on the boundary.
#[test]
fn the_alarm_is_rate_limited_by_its_own_cooldown() {
    let last = AlarmSignal {
        level: AlarmLevel::Evaluate,
        trigger: AlarmTrigger::Accumulated { total: 24 },
        types: [Some(ThreatType::Naval), Some(ThreatType::Air), None, None],
        types_len: 2,
        turn: 10,
    };
    let state = ThreatConjuncture {
        threat: [20, 4, 0, 0],
        alarm: Some(last),
        ..ThreatConjuncture::default()
    };

    for turn in 10..15 {
        assert_eq!(
            alarm_signal(&state, turn),
            None,
            "turn {turn} is inside the 5-turn cooldown"
        );
    }

    assert!(
        alarm_signal(&state, 15).is_some(),
        "the boundary of the cooldown allows the next alarm"
    );

    let mut settings = ConjunctureSettings::default();

    settings.alarm_cooldown_turns = 0;
    assert!(
        alarm_signal_with(&state, 10, &settings).is_some(),
        "a zero cooldown never rate-limits"
    );
}

/// The slot settings change the thresholds; the default entry point is the
/// default settings.
#[test]
fn the_settings_override_the_thresholds() {
    let state = posture([5, 0, 0, 0]);
    let mut settings = ConjunctureSettings::default();

    assert_eq!(alarm_signal(&state, 12), None);

    settings.alarm_type_weight = 5;
    settings.alarm_min_types = 1;
    assert_eq!(
        alarm_signal_with(&state, 12, &settings).map(|signal| signal.trigger),
        Some(AlarmTrigger::MultiType),
        "one type at the tuned weight fires MultiType"
    );

    settings.alarm_type_weight = 8;
    assert_eq!(alarm_signal_with(&state, 12, &settings), None);

    settings.alarm_turn_delta = 1;
    let delta = ThreatConjuncture {
        turn_delta: [1, 0, 0, 0],
        ..ThreatConjuncture::default()
    };

    assert_eq!(
        alarm_signal_with(&delta, 12, &settings).map(|signal| signal.trigger),
        Some(AlarmTrigger::TurnDelta { delta: 1 }),
        "the tuned delta threshold fires"
    );
}

/// The predicate is pure: the same state and turn give the same signal, and the
/// default entry point equals the explicit default settings.
#[test]
fn the_alarm_predicate_is_deterministic() {
    let state = posture([8, 8, 8, 0]);

    assert_eq!(alarm_signal(&state, 12), alarm_signal(&state, 12));
    assert_eq!(
        alarm_signal(&state, 12),
        alarm_signal_with(&state, 12, &ConjunctureSettings::default()),
        "the default entry point is the default settings"
    );
    assert_eq!(
        alarm_signal(&state, 12).map(|signal| signal.trigger),
        Some(AlarmTrigger::MultiType),
        "MultiType takes precedence over the accumulated total"
    );
}
