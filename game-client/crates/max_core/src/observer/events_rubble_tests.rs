//! Rust tests: an effect (rubble) is a non-unit in the event stream and the census.
//!
//! Split from `events_tests.rs` to stay under the file-size lock (HR-2.2).

use crate::enums::{GameStateType, PlayMode, UnitType};
use crate::geo::Point;
use crate::observer::events::AiEventStream;
use crate::observer::events::AiVisibleEvent;
use crate::observer::PlayerView;
use crate::team::{TeamId, TeamKind};
use crate::universe::GameUniverse;

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        crate::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);

    universe
}

fn view(universe: &GameUniverse, team: TeamId) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), team).expect("the slot is playable")
}

/// Rubble is a non-unit: it is never an enemy unit event and never enters the visible
/// enemy census. Own rubble appearing is not a production spawn either.
#[test]
fn rubble_is_not_a_unit_event_and_not_in_the_census() {
    let mut universe = world();
    let mut stream = AiEventStream::new(TeamId::RED);

    // The baseline: no enemy is visible yet.
    let _ = stream.observe(&view(&universe, TeamId::RED), 1);

    let enemy_rubble = universe
        .spawn_unit(UnitType::SmallRubble, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy rubble");
    universe
        .unit_mut(enemy_rubble)
        .expect("enemy rubble")
        .visible_to_team[TeamId::RED.0 as usize] = true;

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert!(
        events.iter().all(|event| !matches!(
            event,
            AiVisibleEvent::EnemySpotted { .. } | AiVisibleEvent::EnemyCompositionAggregate { .. }
        )),
        "rubble must not be reported as an enemy unit: {events:?}"
    );
    assert!(
        stream
            .history()
            .enemy_composition_of(TeamId::GREEN, UnitType::SmallRubble)
            .is_none(),
        "rubble is not a fielded enemy unit type"
    );
    assert_eq!(
        stream.history().enemy_seen_of(TeamId::GREEN),
        0,
        "the enemy census counts no rubble"
    );

    let own_rubble = universe
        .spawn_unit(UnitType::SmallRubble, TeamId::RED, Point::new(10, 10), 0)
        .expect("own rubble");

    let events = stream.observe(&view(&universe, TeamId::RED), 3);

    assert!(
        events
            .iter()
            .all(|event| !matches!(event, AiVisibleEvent::Production { .. })),
        "own rubble must not be reported as a produced unit: {events:?}"
    );
    assert!(
        stream
            .observe(&view(&universe, TeamId::RED), 4)
            .iter()
            .all(|event| !matches!(event, AiVisibleEvent::Production { .. })),
        "the rubble stays a non-unit across observations"
    );
    assert!(universe.snapshot().unit(own_rubble).is_some());
}
