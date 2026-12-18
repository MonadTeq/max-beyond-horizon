//! The conjuncture tick path (phase 6 of `docs/ai/defense-conjuncture-strategy.md` §7, §10).
//!
//! The driver tick folds the `AiVisibleEvent` journal into `ThreatConjuncture` before
//! the strategic pass, so the alarm reads the current per-type posture. These tests pin
//! the fold writer, the incremental `fold == rebuild` equivalence and the resync repair
//! through the public engine (`BtDriver::tick` over `AiBlackboard`).
//!
//! Test placement: `docs/development/test-organization.md` — an integration test
//! through the public API lives in `tests/`, not in `src/`.

use max_core::enums::{GameStateType, PlayMode, UnitType};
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
    fold_conjuncture_events, rebuild_conjuncture_from_history, DriverRng, ThreatConjuncture,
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

/// A fresh blackboard on the observation.
fn board_of(view: &PlayerView) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    blackboard.observe(view.clone(), false, 0, 1);

    blackboard
}

fn spotted(seq: u64, unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(99),
        unit_type,
        team: TeamId::GREEN,
        grid: Point::new(30, 20),
        hits: Some(100),
        order: None,
    }
}

fn sabotage(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::Sabotage {
        seq,
        unit: UnitId(5),
        unit_type: UnitType::Tank,
        captured: false,
        turns: 1,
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

/// The tick folds the journal events into the per-type threat posture; the state
/// matches the pure reference fold over the same events.
#[test]
fn the_tick_folds_the_journal_into_the_threat_posture() {
    let universe = world();
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();
    let events = vec![
        spotted(10, UnitType::Tank),
        spotted(11, UnitType::Fighter),
        sabotage(12),
    ];

    assert_eq!(
        blackboard.threat_conjuncture(),
        &ThreatConjuncture::default(),
        "the fold writer has not run before the tick"
    );

    for event in &events {
        blackboard.push_event(event.clone());
    }

    let _ = driver.tick(&mut blackboard);

    let expected = fold_conjuncture_events(ThreatConjuncture::default(), &events);
    let state = blackboard.threat_conjuncture();

    assert_eq!(
        state.threat, expected.threat,
        "the tick fold must equal the reference fold over the same journal"
    );
    assert_eq!(state.suspicion, expected.suspicion);
    assert_eq!(state.turn_delta, expected.turn_delta);
    assert_eq!(state.serial, expected.serial);
    assert_eq!(
        state.threat,
        [0, 2, 2, 4],
        "the Ground, Air and Infiltration threats are folded"
    );
}

/// Several ticks fold their journal chunks incrementally; the result equals one
/// reference fold over the concatenated events.
#[test]
fn the_incremental_tick_fold_matches_the_reference_fold() {
    let universe = world();
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();
    let chunks = [
        vec![spotted(10, UnitType::Tank), sabotage(11)],
        vec![phase(12)],
        vec![spotted(13, UnitType::Awac), phase(14)],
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

    let expected = fold_conjuncture_events(ThreatConjuncture::default(), &all);
    let state = blackboard.threat_conjuncture();

    assert_eq!(state.threat, expected.threat);
    assert_eq!(state.suspicion, expected.suspicion);
    assert_eq!(state.serial, expected.serial);
    assert_eq!(blackboard.journal_serial(), expected.serial);
}

/// A resync repairs the posture from the aggregated `ViewHistory` and the retained
/// tail, even after an earlier tick folded events that the resync lost.
#[test]
fn a_resync_rebuilds_the_tick_posture_from_the_history() {
    let universe = world();
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();

    blackboard.push_event(spotted(10, UnitType::Tank));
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
    blackboard.observe(resync_view, true, 4, 2);

    let tail = phase(30);

    blackboard.push_event(tail.clone());
    let _ = driver.tick(&mut blackboard);

    let expected = rebuild_conjuncture_from_history(
        ThreatConjuncture::default(),
        &history,
        &[tail],
        blackboard.journal_serial(),
        1,
    );
    let state = blackboard.threat_conjuncture();

    assert_eq!(state.threat, expected.threat);
    assert_eq!(state.suspicion, expected.suspicion);
    assert_eq!(state.serial, expected.serial);
    assert_eq!(state.last_decay_turn, expected.last_decay_turn);
}

/// One seed, one view sequence and one event sequence produce the same commands,
/// signals, task and threat posture on two runs (the two-run pin of the tick path).
#[test]
fn the_conjuncture_tick_is_deterministic_for_one_seed() {
    let first = run_ticks();
    let second = run_ticks();

    assert!(!first.is_empty(), "the run must produce ticks");
    assert_eq!(
        first, second,
        "gate: the conjuncture tick path must be identical on two runs"
    );
}

/// Two ticks of the training driver with journal chunks; the log covers the command
/// stream, the signal, the operation count, the task, the weight block and the
/// conjuncture posture.
fn run_ticks() -> Vec<String> {
    let universe = world();
    let view = view_of(&universe);
    let mut blackboard = board_of(&view);
    let mut driver = BtDriver::training();
    let chunks = [
        vec![spotted(10, UnitType::Tank), sabotage(11)],
        vec![phase(12), spotted(13, UnitType::Fighter)],
    ];
    let mut log = Vec::new();

    for (index, chunk) in chunks.iter().enumerate() {
        blackboard.observe(view.clone(), false, 0, index as u64 + 2);

        for event in chunk {
            blackboard.push_event(event.clone());
        }

        let output = driver.tick(&mut blackboard);

        log.push(format!(
            "{:?}|{:?}|{}|{:?}|{:?}|{:?}",
            output.orders,
            output.signal,
            output.operations,
            blackboard.current_task(),
            blackboard.weight_state(),
            blackboard.threat_conjuncture()
        ));
    }

    log
}
