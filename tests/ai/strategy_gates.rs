//! Category: ai
//!
//! The strategic layer's gates.
//!
//! * `PR-A-013` — Fair Play: the layer is a pure read of `&AiBlackboard`; the module
//!   does not name the simulation and consumes no clock or global RNG
//!   (`docs/ai/strategic-layer-design.md` §5 gate 1);
//! * `PR-A-014` — determinism: the same seed and events produce the same decisions and
//!   the same log (`§6` gate 4);
//! * `PR-A-015` — CRC neutrality: evaluating the layer writes nothing into the
//!   simulation, so `snapshot_bytes`/the digests do not move (`§6` item 1).

use max_core::observer::{AiVisibleEvent, AiVisibleEventKind};
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::{Point, UnitType};

use max_drivers::strategy::{
    apply_directive, evaluate_strategy, score_strategies, select_strategy, starting_strategy, tick,
    Strategy, StrategyDecision, StrategyScores, StrategySettings,
};
use max_drivers::BtBlackboard;

use crate::support::{at_turn, blackboard, islands_universe, land_universe, observe, spawn, view};

/// `PR-A-013`: the layer cannot name the simulation — the signatures take only
/// `&AiBlackboard`, and the module source imports no simulation type, clock or global RNG.
#[test]
fn pr_a_013_the_layer_reads_only_the_blackboard() {
    // The type system half: every pure entry point takes a shared blackboard borrow.
    let _: fn(&BtBlackboard) -> StrategyScores = score_strategies;
    let _: fn(&BtBlackboard) -> Strategy = evaluate_strategy;
    let _: fn(&BtBlackboard, &StrategySettings) -> Strategy = starting_strategy;
    let _: fn(&StrategyScores) -> Strategy = select_strategy;
    let _: fn(&mut BtBlackboard, Strategy) = apply_directive;

    // The source half: the module files, minus their comments, must not name a
    // simulation type, the wall clock or the process-global generator.
    let sources = [
        (
            "mod.rs",
            include_str!("../../game-client/crates/max_drivers/src/strategy/mod.rs"),
        ),
        (
            "types.rs",
            include_str!("../../game-client/crates/max_drivers/src/strategy/types.rs"),
        ),
        (
            "rules.rs",
            include_str!("../../game-client/crates/max_drivers/src/strategy/rules.rs"),
        ),
        (
            "triggers.rs",
            include_str!("../../game-client/crates/max_drivers/src/strategy/triggers.rs"),
        ),
        (
            "geography.rs",
            include_str!("../../game-client/crates/max_drivers/src/strategy/geography.rs"),
        ),
    ];
    let forbidden = [
        "GameState",
        "StateRef",
        "GameUniverse",
        "StateDelta",
        "snapshot_bytes",
        "apply_now",
        "submit_remote",
        "thread_rng",
        "SystemTime",
        "Instant::now",
        "max_core::game",
        "max_core::universe",
        "max_core::ai",
    ];

    for (name, source) in sources {
        for (number, line) in source.lines().enumerate() {
            let trimmed = line.trim_start();

            // Skip the doc/line comments: the prose names the invariant it proves.
            if trimmed.starts_with("//") {
                continue;
            }

            for token in forbidden {
                assert!(
                    !line.contains(token),
                    "{name}:{}: the strategic layer must not use `{token}`: {line}",
                    number + 1
                );
            }
        }
    }
}

/// The decision sequence of one scripted run (the determinism fixture).
fn decision_sequence(seed: u64) -> (Vec<StrategyDecision>, Vec<String>) {
    let mut universe = islands_universe();
    let settings =
        StrategySettings::from_settings("{\"strategic\":{\"enabled\":true,\"allow_roll\":true}}");
    let mut board = blackboard(seed);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));

    let mut decisions = Vec::new();

    if let Some(decision) = tick(&mut board, &settings) {
        decisions.push(decision);
    }

    for turn in [10, 20, 30] {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));
        board.push_event(AiVisibleEvent::EnemySpotted {
            seq: board.seq(),
            unit: UnitId(40 + turn as u16),
            unit_type: UnitType::Tank,
            team: max_core::team::TeamId::GREEN,
            grid: Point::new(40, 40),
            hits: None,
            order: None,
        });

        if let Some(decision) = tick(&mut board, &settings) {
            decisions.push(decision);
        }
    }

    (
        decisions,
        board.strategy_log().iter().cloned().collect::<Vec<_>>(),
    )
}

/// `PR-A-014`: the same seed and the same event sequence give the same decisions — the
/// weighted roll included (`allow_roll` draws from the driver RNG only).
#[test]
fn pr_a_014_the_same_seed_and_events_give_the_same_decisions() {
    let first = decision_sequence(0x5EED_0A11);
    let second = decision_sequence(0x5EED_0A11);

    assert_eq!(first, second, "the decision records must replay exactly");
    assert!(first.0.len() >= 3, "the sequence covers several windows");

    for decision in &first.0 {
        assert!(
            matches!(
                decision.trigger,
                max_drivers::strategy::StrategyTrigger::MatchStart
                    | max_drivers::strategy::StrategyTrigger::Event { .. }
            ),
            "the scripted sequence is MatchStart + event passes: {:?}",
            decision.trigger
        );
    }

    // A different seed may roll differently; the layer still decides (never Random).
    let other = decision_sequence(0x5EED_0A12);

    assert!(
        other
            .0
            .iter()
            .all(|decision| decision.strategy != Strategy::Random),
        "a rolled strategy is never the unresolved Random"
    );
}

/// `PR-A-015`: evaluating the layer changes no simulation byte — the driver writes only
/// its own blackboard (N2), so the snapshot and all three digests stay put.
#[test]
fn pr_a_015_the_layer_is_crc_neutral() {
    let mut universe = land_universe();

    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(21, 21),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(40, 40),
    );

    at_turn(&mut universe, 1);

    let before = (
        universe.snapshot().snapshot_bytes(),
        universe.snapshot().state_checksum(),
        universe.snapshot().replay_digest_crc(),
        universe.snapshot().state_digest(),
    );

    let settings =
        StrategySettings::from_settings("{\"strategic\":{\"enabled\":true,\"allow_roll\":true}}");
    let mut board = blackboard(41);

    observe(&mut board, &view(&universe));
    tick(&mut board, &settings);

    for turn in [10, 20, 30, 40] {
        // The clock moves on a **clone**: the live state must stay byte-identical while
        // the layer runs, and the test still exercises four evaluation windows.
        let mut clock = universe.clone();

        at_turn(&mut clock, turn);
        observe(&mut board, &view(&clock));
        board.push_event(AiVisibleEvent::EnemySpotted {
            seq: board.seq(),
            unit: UnitId(70),
            unit_type: UnitType::Tank,
            team: TeamId::GREEN,
            grid: Point::new(40, 40),
            hits: None,
            order: None,
        });

        tick(&mut board, &settings);
    }

    let after = (
        universe.snapshot().snapshot_bytes(),
        universe.snapshot().state_checksum(),
        universe.snapshot().replay_digest_crc(),
        universe.snapshot().state_digest(),
    );

    assert_eq!(before.0, after.0, "snapshot_bytes must not move");
    assert_eq!(before.1, after.1, "state_checksum must not move");
    assert_eq!(before.2, after.2, "replay_digest_crc must not move");
    assert_eq!(before.3, after.3, "state_digest must not move");

    // The layer did decide (the check is not vacuous).
    assert!(board.last_evaluation().is_some());
    assert!(
        board.last_evaluation().is_some_and(
            |decision| decision.trigger != max_drivers::strategy::StrategyTrigger::MatchStart
        ),
        "the run reached a re-evaluation"
    );
    assert_eq!(
        board.last_evaluation().map(|decision| decision.trigger),
        Some(max_drivers::strategy::StrategyTrigger::Event {
            kind: AiVisibleEventKind::EnemySpotted
        })
    );
}
