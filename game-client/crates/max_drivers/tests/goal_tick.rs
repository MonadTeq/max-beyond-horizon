//! The goal-layer tick path (phase 5 of `docs/ai/ai-goal-weight-architecture.md` §7).
//!
//! The driver tick folds the `AiVisibleEvent` journal into `WeightState.current` and
//! writes `current_task` before the tree tick. The tree reads the decision as a
//! read-only indicator, so the command stream stays the phase-4 one; these tests pin
//! the fold, the resync repair, the audit boundary and the two-run determinism of the
//! tick path through the public engine (`BtDriver::tick` over `AiBlackboard`).
//!
//! Test placement: `docs/development/test-organization.md` — an integration test
//! through the public API lives in `tests/`, not in `src/`.

use max_core::enums::{GameStateType, Opponent, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::map::Map;
use max_core::observer::events::{AiVisibleEvent, ViewAttackHistory, ViewHistory};
use max_core::observer::{PlayerView, ViewPhaseKind};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::{AiBlackboard, BtDriver};
use max_drivers::event::DriverEngine;
use max_drivers::{
    decide_task, fold_events, rebuild_from_history, AuditPhase, DriverRng, Goal, GoalProfile,
};

/// A small land world with RED as the active player slot.
fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

/// The fog-of-war observation of the RED slot.
fn view_of(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot is playable")
}

/// The base weights the driver selects for the observation's goal at `Average`.
fn base_of(view: &PlayerView) -> max_drivers::NeedWeights {
    GoalProfile::for_goal(Goal::of_view(view), Opponent::Average).base
}

/// A fresh blackboard on the observation.
fn board_of(view: &PlayerView) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    blackboard.observe(view.clone(), false, 0, 1);

    blackboard
}

fn spotted(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(99),
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: Point::new(30, 20),
        hits: Some(100),
        order: None,
    }
}

fn attacked(seq: u64, unit: UnitId) -> AiVisibleEvent {
    AiVisibleEvent::UnitAttacked {
        seq,
        unit,
        unit_type: UnitType::Tank,
        grid: Point::new(20, 20),
        hits: 99,
        damage: 1,
    }
}

fn phase(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::Phase {
        seq,
        phase: ViewPhaseKind::TurnStart,
        turn_counter: 1,
        active_turn_team: TeamId::RED,
    }
}

/// The tick folds the journal events into the goal base and writes the arbiter's
/// decision into `current_task`; the state matches the pure reference fold.
#[test]
fn the_tick_folds_the_journal_and_writes_the_current_task() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();

    let events = vec![spotted(10), attacked(11, tank), phase(12)];

    for event in &events {
        blackboard.push_event(event.clone());
    }

    let _ = driver.tick(&mut blackboard);

    let expected = fold_events(base_of(&view), &events);
    let state = blackboard.weight_state();

    assert_eq!(
        state.base, expected.base,
        "the goal selects the base weights"
    );
    assert_eq!(
        state.current, expected.current,
        "the tick fold must equal the reference fold over the same journal"
    );
    assert_eq!(
        state.serial, expected.serial,
        "the fold serial is the anchor"
    );
    assert_eq!(state.last_audit_turn, 1, "the audit stamps the tick's turn");

    assert_eq!(
        blackboard.current_task().copied(),
        Some(decide_task(&blackboard, AuditPhase::Begin)),
        "the tree's task is the Begin audit decision of the TurnStart tick"
    );
    assert!(
        blackboard.last_task().is_none(),
        "the first tick has no previous decision"
    );
}

/// Several ticks fold their journal chunks incrementally; the result equals one
/// reference fold over the concatenated events (the `fold == rebuild` gate).
#[test]
fn the_incremental_tick_fold_matches_the_reference_fold() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();
    let chunks = [
        vec![spotted(10), attacked(11, tank)],
        vec![phase(12)],
        vec![spotted(13), phase(14), attacked(15, tank)],
    ];
    let mut all = Vec::new();

    for (index, chunk) in chunks.iter().enumerate() {
        blackboard.observe(view.clone(), false, 0, index as u64 + 2);

        for event in chunk {
            blackboard.push_event(event.clone());
            all.push(event.clone());
        }

        let _ = driver.tick(&mut blackboard);
    }

    let expected = fold_events(base_of(&view), &all);
    let state = blackboard.weight_state();

    assert_eq!(state.base, expected.base);
    assert_eq!(state.current, expected.current);
    assert_eq!(state.serial, expected.serial);
    assert_eq!(blackboard.journal_serial(), expected.serial);
}

/// A resync repairs the fold from the aggregated `ViewHistory` and the retained tail,
/// even after an earlier tick folded events that the resync lost.
#[test]
fn a_resync_rebuilds_the_tick_weights_from_the_history() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();

    blackboard.push_event(spotted(10));
    let _ = driver.tick(&mut blackboard);

    let history = ViewHistory {
        window_ticks: 10,
        attacks_on_visible_enemy: vec![ViewAttackHistory {
            enemy: UnitId(5),
            unit_type: UnitType::Tank,
            attacks: 3,
            first_seq: 20,
            last_seq: 22,
        }],
        resources_opened: Vec::new(),
        own_units_lost: 1,
        own_units_disabled: 0,
        enemy_composition: Vec::new(),
        last_seq: 22,
    };
    let mut resync_view = view.clone();

    resync_view.history = history.clone();
    blackboard.observe(resync_view.clone(), true, 4, 2);

    let tail = phase(30);

    blackboard.push_event(tail.clone());
    let _ = driver.tick(&mut blackboard);

    let expected = rebuild_from_history(
        base_of(&resync_view),
        &history,
        &[tail],
        blackboard.journal_serial(),
        1,
    );
    let state = blackboard.weight_state();

    assert_eq!(state.base, expected.base);
    assert_eq!(
        state.current, expected.current,
        "the resync repair must equal the history + tail rebuild"
    );
    assert_eq!(state.serial, expected.serial);
    assert_eq!(state.last_audit_turn, 1);
}

/// The integrity audit runs at the turn boundary the observation carries: the
/// `TurnStart` tick uses `Begin`, the `TurnEnd` tick uses `End`.
#[test]
fn the_tick_selects_the_audit_phase_from_the_turn_boundary() {
    let mut start_universe = world();
    start_universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let start_view = view_of(&start_universe);
    let mut start_board = board_of(&start_view);
    let mut driver = BtDriver::training();

    let _ = driver.tick(&mut start_board);

    assert_eq!(start_board.phase(), ViewPhaseKind::TurnStart);
    assert_eq!(
        start_board.current_task().copied(),
        Some(decide_task(&start_board, AuditPhase::Begin)),
        "the turn start runs the Begin audit"
    );

    let mut end_universe = world();
    end_universe.set_active_turn_team(TeamId::GREEN);
    end_universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let end_view = view_of(&end_universe);
    let mut end_board = board_of(&end_view);
    let mut end_driver = BtDriver::training();

    let _ = end_driver.tick(&mut end_board);

    assert_eq!(end_board.phase(), ViewPhaseKind::TurnEnd);
    assert_eq!(
        end_board.current_task().copied(),
        Some(decide_task(&end_board, AuditPhase::End)),
        "the turn end runs the End audit"
    );
}

/// One seed, one view sequence and one event sequence produce byte-identical
/// commands, signals and goal decisions on two runs (the two-run pin of the tick path).
#[test]
fn the_goal_tick_is_deterministic_for_one_seed() {
    let first = run_ticks();
    let second = run_ticks();

    assert!(!first.is_empty(), "the run must produce ticks");
    assert_eq!(
        first, second,
        "gate: the goal tick path must be byte-identical on two runs"
    );
}

/// Two ticks of the training driver with journal chunks; the log covers the command
/// stream, the signal, the operation count, the selected task and the weight block.
fn run_ticks() -> Vec<String> {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();
    let chunks = [
        vec![spotted(10), attacked(11, tank)],
        vec![phase(12), spotted(13)],
    ];
    let mut log = Vec::new();

    for (index, chunk) in chunks.iter().enumerate() {
        blackboard.observe(view.clone(), false, 0, index as u64 + 2);

        for event in chunk {
            blackboard.push_event(event.clone());
        }

        let output = driver.tick(&mut blackboard);

        log.push(format!(
            "{:?}|{:?}|{}|{:?}|{:?}",
            output.orders,
            output.signal,
            output.operations,
            blackboard.current_task(),
            blackboard.weight_state()
        ));
    }

    log
}
