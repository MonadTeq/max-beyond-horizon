//! The conjuncture event fold through the blackboard surface
//! (`docs/ai/defense-conjuncture-strategy.md` §6, §9).
//!
//! The resync repair was moved here from the inline blackboard tests: the lock
//! `check_test_placement.py` treats a `GameUniverse` observation as an
//! integration-level facade, so the blackboard's resync write path is pinned
//! through the public API, not in `src/`.
//!
//! Test placement: `docs/development/test-organization.md` — an integration test
//! through the public API lives in `tests/`, not in `src/`.

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::map::Map;
use max_core::observer::{
    AiVisibleEvent, PlayerView, ViewEnemyComposition, ViewHistory, Visibility,
};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::AiBlackboard;
use max_drivers::DriverRng;

fn enemy_spotted(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(1),
        unit_type,
        team: TeamId::GREEN,
        grid: Point::new(2, 3),
        hits: Some(10),
        order: None,
    }
}

fn world(turn: i32) -> GameUniverse {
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
    universe.set_turn_counter(turn);
    universe.set_active_turn_team(TeamId::RED);

    universe
}

fn view_with_history(universe: &GameUniverse, history: ViewHistory) -> PlayerView {
    let mut view =
        PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the RED slot is playable");

    view.history = history;

    view
}

fn full_view(universe: &GameUniverse) -> PlayerView {
    PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full)
        .expect("the test build carries the dev full-visibility observer")
}

/// A resync generation rebuilds the posture from the history once; a later
/// journal event folds incrementally on top of the repaired state.
#[test]
fn a_resync_rebuilds_the_conjuncture_posture_and_keeps_folding() {
    let universe = world(4);
    let history = ViewHistory {
        window_ticks: 10,
        enemy_composition: vec![ViewEnemyComposition {
            unit_type: UnitType::Awac,
            team: TeamId::GREEN,
            seen: 3,
            last_seen_seq: 5,
        }],
        ..ViewHistory::default()
    };
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    blackboard.observe(view_with_history(&universe, history), true, 0, 1);
    blackboard.fold_conjuncture_events();

    let state = *blackboard.threat_conjuncture();

    assert_eq!(state.suspicion, [0, 3, 0, 0]);
    assert_eq!(state.serial, 0);
    assert_eq!(state.last_decay_turn, 4);

    blackboard.push_event(enemy_spotted(UnitType::Tank));
    blackboard.fold_conjuncture_events();

    let state = *blackboard.threat_conjuncture();

    assert_eq!(state.threat, [0, 0, 2, 0]);
    assert_eq!(state.suspicion, [0, 3, 1, 0]);
    assert_eq!(state.serial, 1);
}

/// An own attack is attributed to the nearest visible combat anchor of the
/// current snapshot; the inferred attacker type, not the victim type, receives
/// the threat.
#[test]
fn the_fold_writer_attributes_an_own_attack_to_the_visible_attacker() {
    let mut universe = world(1);

    universe
        .spawn_unit(UnitType::Bomber, TeamId::GREEN, Point::new(10, 9), 0)
        .expect("the enemy bomber spawns");

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    blackboard.observe(full_view(&universe), false, 0, 1);
    blackboard.push_event(AiVisibleEvent::UnitAttacked {
        seq: 2,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        grid: Point::new(10, 10),
        hits: 5,
        damage: 2,
    });
    blackboard.fold_conjuncture_events();

    let state = *blackboard.threat_conjuncture();

    assert_eq!(
        state.threat,
        [0, 2, 0, 0],
        "the visible bomber is the nearest attacker, so the attack raises the Air threat"
    );
    assert_eq!(state.suspicion, [0, 0, 0, 0]);
}
