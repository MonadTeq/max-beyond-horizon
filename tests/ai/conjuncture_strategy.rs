//! Category: ai
//!
//! The conjuncture alarm in the strategic tick (phase 6 of
//! `docs/ai/defense-conjuncture-strategy.md` §7).
//!
//! * the level-2 `Force` alarm writes `Defensive` directly and logs the canonical
//!   `Alarm: forced Defensive (total <n>)` line;
//! * the level-1 `Evaluate` alarm biases `Defensive`, drops the incumbent hysteresis
//!   `X` to 0 and bypasses the switch cooldown through the `overridden` pass;
//! * the alarm keeps its own rate limit and never consumes the R3 counter;
//! * the alarm-armed choice is deterministic for one match seed through the driver's
//!   own RNG (`driver_seed`, `DriverRng`).

use max_core::enums::UnitType;
use max_core::observer::events::DEFAULT_HISTORY_WINDOW_TICKS;
use max_core::observer::AiVisibleEvent;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::Point;

use max_drivers::bt::AiBlackboard;
use max_drivers::strategy::{
    apply_directive, evaluation_request, score_strategies_for_goal, tick, Strategy,
    StrategySettings, StrategyTrigger,
};
use max_drivers::{
    driver_seed, AlarmLevel, AlarmTrigger, DriverRng, BT_DRIVER_ID, DRIVER_API_VERSION,
};

use crate::support::{
    at_turn, auto_settings, blackboard, islands_universe, land_universe, observe, view,
};

/// The match seed of the scripted runs (the driver RNG is seeded from it).
const MATCH_SEED: u32 = 0x5EED_0A11;

/// A spotted enemy event with the journal `seq` and the classified unit type.
fn spotted(seq: u64, unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(90 + seq as u16),
        unit_type,
        team: TeamId::GREEN,
        grid: Point::new(30, 30),
        hits: None,
        order: None,
    }
}

/// A sabotage event — always the Infiltration threat (`defense-conjuncture-strategy.md`
/// §6).
fn sabotage(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::Sabotage {
        seq,
        unit: UnitId(7),
        unit_type: UnitType::Tank,
        captured: false,
        turns: 1,
    }
}

/// The level-2 alarm hard-overrides the score comparison: a sustained siege writes
/// `Defensive` directly, logs the canonical force line and records the signal.
#[test]
fn the_level_two_alarm_forces_defensive() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));

    let start = tick(&mut board, &settings).expect("MatchStart runs");

    assert_eq!(
        start.strategy,
        Strategy::TankHorde,
        "the Duration goal baseline on one large continent"
    );

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    for index in 0..10 {
        board.push_event(spotted(board.seq() + index, UnitType::Tank));
    }
    for index in 0..10 {
        board.push_event(spotted(board.seq() + 10 + index, UnitType::Fighter));
    }

    board.fold_conjuncture_events();

    assert_eq!(
        board.threat_conjuncture().threat,
        [0, 20, 20, 0],
        "ten tanks and ten fighters fold to 20 Ground and 20 Air"
    );

    let request = evaluation_request(&board, &settings).expect("the alarm arms the pass");

    assert_eq!(
        request.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Force
        },
        "the total 40 crosses the Force threshold"
    );
    assert!(request.overridden, "the alarm pass bypasses the cooldown");

    let decision = tick(&mut board, &settings).expect("the alarm pass runs");

    assert_eq!(decision.strategy, Strategy::Defensive);
    assert_eq!(
        decision.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Force
        }
    );
    assert!(decision.overridden);
    assert_eq!(
        board.current_strategy().map(|directive| directive.strategy),
        Some(Strategy::Defensive),
        "the hard override writes the turtle directly"
    );

    let alarm = board
        .threat_conjuncture()
        .alarm
        .expect("the consumed alarm is recorded on the posture");

    assert_eq!(alarm.level, AlarmLevel::Force);
    assert_eq!(alarm.trigger, AlarmTrigger::Accumulated { total: 40 });
    assert_eq!(alarm.turn, 10);

    let log: Vec<String> = board.strategy_log().iter().cloned().collect();

    assert!(
        log.iter()
            .any(|line| line == "Alarm: forced Defensive (total 40)"),
        "the canonical force line is logged: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|line| line == "Strategy override: S1 divergence, forcing re-evaluation"),
        "the alarm never logs the R3 override line: {log:?}"
    );
    assert_eq!(
        board.last_strategy_override_turn(),
        None,
        "the alarm has its own rate limit and never consumes the R3 counter"
    );
}

/// The slot's settings text tunes the alarm thresholds on the tick path: raising
/// `alarm_force` above the total keeps the same posture at the level-1 `MultiType`.
#[test]
fn the_slot_settings_tune_the_alarm_thresholds_on_the_tick_path() {
    let mut universe = land_universe();
    let settings = StrategySettings::from_settings("{\"strategy\":\"auto\",\"alarm_force\":100}");
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart runs");

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    for index in 0..20 {
        let unit_type = if index < 10 {
            UnitType::Tank
        } else {
            UnitType::Fighter
        };

        board.push_event(spotted(board.seq() + index, unit_type));
    }

    board.fold_conjuncture_events();

    let request = evaluation_request(&board, &settings).expect("the alarm arms the pass");

    assert_eq!(
        request.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Evaluate
        },
        "the tuned Force threshold keeps the total 40 at the level-1 MultiType"
    );
    assert_eq!(
        evaluation_request(&board, &auto_settings()).map(|request| request.trigger),
        Some(StrategyTrigger::Alarm {
            level: AlarmLevel::Force
        }),
        "the default settings still force on the same posture"
    );
}

/// The level-1 alarm biases `Defensive` and bypasses the cooldown: an attack posture
/// switches to the turtle while its age is inside `min_stable_turns`.
#[test]
fn the_level_one_alarm_biases_defensive_and_bypasses_the_cooldown() {
    let mut universe = islands_universe();
    let settings = auto_settings();
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));

    let start = tick(&mut board, &settings).expect("MatchStart runs");

    assert_eq!(start.strategy, Strategy::Sea, "the two-island baseline");

    apply_directive(&mut board, Strategy::CombinedArms);
    assert_eq!(
        board.current_strategy().map(|directive| directive.strategy),
        Some(Strategy::CombinedArms)
    );

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    assert_eq!(
        board.strategy_age_ticks(),
        9,
        "the incumbent holds inside the 10-turn cooldown"
    );

    for index in 0..6 {
        board.push_event(sabotage(board.seq() + index));
    }

    board.fold_conjuncture_events();

    let request = evaluation_request(&board, &settings).expect("the alarm arms the pass");

    assert_eq!(
        request.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Evaluate
        }
    );
    assert!(request.overridden);

    // The alarm's Defensive bias is in the pending score table: the sabotage event
    // pressure puts Defensive and Sea at 8, and the declaration order makes Defensive
    // the challenger. The bias is what lifts the turtle to that tie.
    let biased = score_strategies_for_goal(&board, &settings);

    assert_eq!(biased.score(Strategy::Defensive), 8);
    assert_eq!(biased.score(Strategy::Sea), 8);

    let decision = tick(&mut board, &settings).expect("the alarm pass runs");

    assert_eq!(
        decision.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Evaluate
        }
    );
    assert!(decision.overridden);
    assert_eq!(
        decision.strategy,
        Strategy::Defensive,
        "the attack -> defense switch happens through the alarm"
    );
    assert_eq!(
        decision.scores, biased,
        "the tick selects from the alarm-biased table"
    );
    assert_eq!(decision.turn, 10);

    let alarm = board
        .threat_conjuncture()
        .alarm
        .expect("the alarm is recorded");

    assert_eq!(alarm.level, AlarmLevel::Evaluate);
    assert_eq!(alarm.trigger, AlarmTrigger::TurnDelta { delta: 24 });
    assert_eq!(alarm.turn, 10);

    let log: Vec<String> = board.strategy_log().iter().cloned().collect();

    assert!(
        !log.iter()
            .any(|line| line == "Strategy override: S1 divergence, forcing re-evaluation"),
        "the alarm never logs the R3 override line: {log:?}"
    );
    assert_eq!(board.last_strategy_override_turn(), None);
    assert!(
        log.iter()
            .any(|line| line.starts_with("Strategy changed: CombinedArms -> Defensive")),
        "the switch is logged as a regular switch line: {log:?}"
    );
}

/// The alarm is rate-limited by its own cooldown, not by the cadence: a pass inside
/// the cooldown cannot be an alarm pass, and the boundary re-arms the signal.
#[test]
fn the_alarm_is_rate_limited_by_its_own_cooldown() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart runs");

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    for index in 0..20 {
        let unit_type = if index < 10 {
            UnitType::Tank
        } else {
            UnitType::Fighter
        };

        board.push_event(spotted(board.seq() + index, unit_type));
    }

    board.fold_conjuncture_events();
    tick(&mut board, &settings).expect("the Force alarm runs");

    assert_eq!(
        board.current_strategy().map(|directive| directive.strategy),
        Some(Strategy::Defensive)
    );
    assert_eq!(
        board.threat_conjuncture().alarm.map(|alarm| alarm.turn),
        Some(10)
    );

    // One turn later the cooldown suppresses the alarm; a significant event still
    // arms the regular event pass, so the pass is not an alarm pass.
    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));
    board.push_event(spotted(board.seq(), UnitType::Tank));

    let decision = tick(&mut board, &settings).expect("the event pass runs");

    assert_ne!(
        decision.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Force
        },
        "the alarm is suppressed inside its own cooldown"
    );
    assert!(
        !matches!(decision.trigger, StrategyTrigger::Alarm { .. }),
        "no alarm pass inside the 5-turn cooldown: {:?}",
        decision.trigger
    );
    assert_eq!(
        board.threat_conjuncture().alarm.map(|alarm| alarm.turn),
        Some(10),
        "the suppressed signal does not overwrite the recorded alarm"
    );

    // The boundary of the cooldown re-arms the still-escalated posture.
    at_turn(&mut universe, 15);
    observe(&mut board, &view(&universe));

    let request = evaluation_request(&board, &settings).expect("the boundary re-arms");

    assert_eq!(
        request.trigger,
        StrategyTrigger::Alarm {
            level: AlarmLevel::Force
        }
    );

    tick(&mut board, &settings).expect("the second alarm pass runs");
    assert_eq!(
        board.threat_conjuncture().alarm.map(|alarm| alarm.turn),
        Some(15)
    );
}

/// The same match seed and the same event sequence produce the same alarm-armed
/// decisions and log through the driver's own generator, including a regular rolled
/// pass while the alarm cools down.
#[test]
fn the_alarm_biased_choice_is_deterministic_for_one_driver_seed() {
    let first = alarm_run(MATCH_SEED);
    let second = alarm_run(MATCH_SEED);

    assert!(
        first.iter().any(|entry| entry.contains("Alarm")),
        "the run must exercise the alarm: {first:?}"
    );
    assert_eq!(
        first, second,
        "gate: the alarm-armed strategic choice must replay exactly"
    );
}

/// The decisions of one alarm-armed scripted run: strategy, turn, trigger, scores and
/// the final posture record.
fn alarm_run(match_seed: u32) -> Vec<String> {
    let mut universe = islands_universe();
    let settings =
        StrategySettings::from_settings("{\"strategic\":{\"enabled\":true,\"allow_roll\":true}}");
    let seed = driver_seed(match_seed, BT_DRIVER_ID, TeamId::RED, DRIVER_API_VERSION);
    let mut board = AiBlackboard::new(
        TeamId::RED,
        DriverRng::from_seed(seed),
        DEFAULT_HISTORY_WINDOW_TICKS,
    );
    let mut log = Vec::new();

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart runs");
    apply_directive(&mut board, Strategy::CombinedArms);

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    for index in 0..6 {
        board.push_event(sabotage(board.seq() + index));
    }

    board.fold_conjuncture_events();

    if let Some(decision) = tick(&mut board, &settings) {
        log.push(format!(
            "{:?}|{}|{:?}|{:?}",
            decision.strategy, decision.turn, decision.trigger, decision.scores
        ));
    }

    // Turn 11: the alarm cools down, a significant event arms the regular pass, and
    // `allow_roll` consumes the driver RNG (the replay contract).
    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));
    board.push_event(spotted(board.seq(), UnitType::Tank));

    if let Some(decision) = tick(&mut board, &settings) {
        log.push(format!(
            "{:?}|{}|{:?}|{:?}",
            decision.strategy, decision.turn, decision.trigger, decision.scores
        ));
    }

    // Turn 15: the alarm's cooldown boundary re-arms the still-escalated posture.
    at_turn(&mut universe, 15);
    observe(&mut board, &view(&universe));

    if let Some(decision) = tick(&mut board, &settings) {
        log.push(format!(
            "{:?}|{}|{:?}|{:?}",
            decision.strategy, decision.turn, decision.trigger, decision.scores
        ));
    }

    log.push(format!("{:?}", board.threat_conjuncture().alarm));

    log
}
