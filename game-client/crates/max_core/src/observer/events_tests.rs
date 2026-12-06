//! Unit tests of [`crate::observer::events`]: the projection rules of the event
//! stream, the `seq` discipline, the visibility filter (N12) and the aggregation
//! history of the resync.
//!
//! The gate over a whole match ("event ⊆ observation", the Fair Play gate of phase
//! F2) lives in `max_core/tests/observer_events.rs` / `max_drivers/tests/`; here the
//! rules are pinned one by one, because they are private to the projection: what makes
//! a unit "spotted", when a disappearance is a destruction and when a capture, which
//! complex transition is an `Industry` event, and how the window trims the history.

use crate::enums::{GameStateType, PlayMode, UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use crate::observer::events::{
    filter_for_ai, AiEventStream, AiVisibleEvent, AiVisibleEventKind, OrderRejectReason,
    ViewHistory, ViewPhaseKind,
};
use crate::observer::PlayerView;
use crate::team::{TeamId, TeamKind};
use crate::unit::UnitId;
use crate::universe::GameUniverse;

/// A world with RED (the observer) and GREEN (the opponent).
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

fn kinds(events: &[AiVisibleEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event.kind() as u8 {
            0 => "Phase",
            1 => "EnemySpotted",
            2 => "EnemyLost",
            3 => "UnitAttacked",
            4 => "UnitDestroyed",
            5 => "Sabotage",
            6 => "Production",
            7 => "Research",
            8 => "Industry",
            9 => "MinefieldSpotted",
            10 => "Chat",
            11 => "OrderRejected",
            12 => "AttackAggregate",
            13 => "ResourceOpenAggregate",
            14 => "EnemyCompositionAggregate",
            other => panic!("unknown event kind {other}"),
        })
        .collect()
}

/// The first observation is a `Phase`, and it tells the slot whose turn it is.
#[test]
fn the_first_observation_reports_the_phase_and_nothing_else() {
    let universe = world();
    let mut stream = AiEventStream::new(TeamId::RED);

    let events = stream.observe(&view(&universe, TeamId::RED), 7);

    assert_eq!(kinds(&events), vec!["Phase"]);
    assert_eq!(events[0].seq(), 7);

    match &events[0] {
        AiVisibleEvent::Phase {
            phase,
            turn_counter,
            active_turn_team,
            ..
        } => {
            assert_eq!(*phase, ViewPhaseKind::TurnStart);
            assert_eq!(*turn_counter, 1);
            assert_eq!(*active_turn_team, TeamId::RED);
        }
        other => panic!("expected a phase event, got {other:?}"),
    }

    // The same view twice: nothing changed, nothing reported.
    let again = stream.observe(&view(&universe, TeamId::RED), 8);

    assert!(
        again.is_empty(),
        "a static world produces no events: {again:?}"
    );
}

/// A unit that becomes visible produces `EnemySpotted` carrying only what the HUD
/// shows: no hits before the unit is spotted (§4.2).
#[test]
fn an_enemy_that_becomes_visible_is_spotted_with_the_fields_of_the_view() {
    let mut universe = world();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(enemy).expect("enemy unit");
        unit.visible_to_team = [false; 5];
        unit.spotted_by_team = [false; 5];
        unit.orders = UnitOrder::Sentry;
    }

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    // Visible, not spotted: the event carries no hits and no order.
    universe
        .unit_mut(enemy)
        .expect("enemy unit")
        .visible_to_team[TeamId::RED.0 as usize] = true;

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert_eq!(
        kinds(&events),
        vec!["EnemySpotted", "EnemyCompositionAggregate"]
    );

    match &events[0] {
        AiVisibleEvent::EnemySpotted {
            unit,
            unit_type,
            team,
            grid,
            hits,
            order,
            ..
        } => {
            assert_eq!(*unit, enemy);
            assert_eq!(*unit_type, UnitType::Tank);
            assert_eq!(*team, TeamId::GREEN);
            assert_eq!(*grid, Point::new(40, 40));
            assert_eq!(*hits, None, "an unspotted unit shows no hit bar");
            assert_eq!(*order, None, "an unspotted unit shows no order icon");
        }
        other => panic!("expected EnemySpotted, got {other:?}"),
    }

    // Spotted: the transition is reported again, now with the hit bar and the order.
    {
        let unit = universe.unit_mut(enemy).expect("enemy unit");
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
        unit.hits = 9;
    }

    let events = stream.observe(&view(&universe, TeamId::RED), 3);

    assert_eq!(kinds(&events), vec!["EnemySpotted"]);

    match &events[0] {
        AiVisibleEvent::EnemySpotted { hits, order, .. } => {
            assert_eq!(*hits, Some(9));
            assert_eq!(*order, Some(UnitOrder::Sentry));
        }
        other => panic!("expected EnemySpotted, got {other:?}"),
    }

    // Leaving the visibility is `EnemyLost`, never `UnitDestroyed`.
    universe
        .unit_mut(enemy)
        .expect("enemy unit")
        .visible_to_team[TeamId::RED.0 as usize] = false;

    let events = stream.observe(&view(&universe, TeamId::RED), 4);

    assert_eq!(kinds(&events), vec!["EnemyLost"]);
    assert_eq!(events[0].seq(), 4);
}

/// A hit on an own unit is `UnitAttacked` with the hits of the view; a lost own unit
/// is `UnitDestroyed`.
#[test]
fn own_losses_are_attacks_and_destructions() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");
    let scout = universe
        .spawn_unit(UnitType::Scout, TeamId::RED, Point::new(12, 10), 0)
        .expect("own scout");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    let before = view(&universe, TeamId::RED)
        .own_unit(tank)
        .expect("own tank")
        .hits;

    universe.unit_mut(tank).expect("own tank").hits = before - 4;

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert_eq!(kinds(&events), vec!["UnitAttacked"]);

    match &events[0] {
        AiVisibleEvent::UnitAttacked {
            unit,
            hits,
            damage,
            grid,
            ..
        } => {
            assert_eq!(*unit, tank);
            assert_eq!(*hits, before - 4);
            assert_eq!(*damage, 4, "the damage is the hit-bar drop");
            assert_eq!(*grid, Point::new(10, 10));
        }
        other => panic!("expected UnitAttacked, got {other:?}"),
    }

    universe.destroy_unit(scout);

    let events = stream.observe(&view(&universe, TeamId::RED), 3);

    assert_eq!(kinds(&events), vec!["UnitDestroyed"]);
    assert_eq!(stream.history().own_units_lost, 1);
}

/// A capture is visible from the victim's side: the own unit disappears **and the same
/// unit appears on the enemy side** — so the projection reports `Sabotage`, not a
/// destruction.
#[test]
fn a_captured_own_unit_is_reported_as_sabotage() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    // The capture: the unit changes team and keeps its id and cell.
    {
        let unit = universe.unit_mut(tank).expect("the captured unit");
        unit.team = TeamId::GREEN;
        unit.visible_to_team = [false; 5];
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team = [false; 5];
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    // The captured unit is *also* a newly visible enemy: the delta reports both facts,
    // and the `Sabotage` one is what tells the slot that it was a capture, not a loss.
    assert_eq!(
        kinds(&events),
        vec!["Sabotage", "EnemySpotted", "EnemyCompositionAggregate"]
    );

    match &events[0] {
        AiVisibleEvent::Sabotage {
            unit,
            captured,
            turns,
            unit_type,
            ..
        } => {
            assert_eq!(*unit, tank);
            assert_eq!(*unit_type, UnitType::Tank);
            assert!(*captured, "the same unit now stands on the enemy side");
            assert_eq!(*turns, 0);
        }
        other => panic!("expected Sabotage, got {other:?}"),
    }

    // A capture is not a loss: the counter stays at zero.
    assert_eq!(stream.history().own_units_lost, 0);
}

/// A disable is visible as `disabled_turns_remaining` going up on an own unit.
#[test]
fn a_disabled_own_unit_is_reported_as_sabotage() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    universe
        .unit_mut(tank)
        .expect("own tank")
        .disabled_turns_remaining = 3;

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert_eq!(kinds(&events), vec!["Sabotage"]);

    match &events[0] {
        AiVisibleEvent::Sabotage {
            captured, turns, ..
        } => {
            assert!(!captured);
            assert_eq!(*turns, 3);
        }
        other => panic!("expected Sabotage, got {other:?}"),
    }
}

/// A resource cell the surveyor reveals becomes a `ResourceOpenAggregate` and enters
/// the history — the "resources opened" part of the resync.
#[test]
fn an_opened_resource_is_an_aggregate_and_stays_in_the_history() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    universe.map_mut().resources.set(
        5,
        5,
        ResourceMapEntry::new(
            4,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert_eq!(kinds(&events), vec!["ResourceOpenAggregate"]);

    match &events[0] {
        AiVisibleEvent::ResourceOpenAggregate {
            grid,
            kind,
            amount,
            opened_seq,
            ..
        } => {
            assert_eq!(*grid, Point::new(5, 5));
            assert_eq!(*kind, ResourceKind::Raw);
            assert_eq!(*amount, 4);
            assert_eq!(*opened_seq, 2);
        }
        other => panic!("expected ResourceOpenAggregate, got {other:?}"),
    }

    assert_eq!(stream.history().resources_opened.len(), 1);
    assert_eq!(stream.history().resources_opened[0].opened_seq, 2);

    // The knowledge is cumulative: the next observation does not re-report it.
    let again = stream.observe(&view(&universe, TeamId::RED), 3);

    assert!(
        again.is_empty(),
        "an opened cell is reported once: {again:?}"
    );
}

/// Attacks **on** a visible enemy are counted in the window; the aggregate is part of
/// the history and is trimmed with the window.
#[test]
fn attacks_on_a_visible_enemy_are_aggregated_inside_the_window() {
    let mut universe = world();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(enemy).expect("enemy tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
        unit.hits = 20;
    }

    let mut stream = AiEventStream::with_window(TeamId::RED, 4);
    stream.observe(&view(&universe, TeamId::RED), 1);

    universe.unit_mut(enemy).expect("enemy tank").hits = 15;
    let first = stream.observe(&view(&universe, TeamId::RED), 2);

    assert_eq!(kinds(&first), vec!["AttackAggregate"]);

    universe.unit_mut(enemy).expect("enemy tank").hits = 9;
    let second = stream.observe(&view(&universe, TeamId::RED), 3);

    match &second[0] {
        AiVisibleEvent::AttackAggregate {
            enemy: attacked,
            attacks,
            window_ticks,
            first_seq,
            last_seq,
            ..
        } => {
            assert_eq!(*attacked, enemy);
            assert_eq!(*attacks, 2);
            assert_eq!(*window_ticks, 4);
            assert_eq!(*first_seq, 2);
            assert_eq!(*last_seq, 3);
        }
        other => panic!("expected AttackAggregate, got {other:?}"),
    }

    let history = stream.history();

    assert_eq!(history.attacks_on_visible_enemy.len(), 1);
    assert_eq!(history.attacks_on_visible_enemy[0].attacks, 2);

    // The window (4 ticks) runs out: the next attack starts a new count.
    universe.unit_mut(enemy).expect("enemy tank").hits = 5;
    let late = stream.observe(&view(&universe, TeamId::RED), 10);

    match &late[0] {
        AiVisibleEvent::AttackAggregate { attacks, .. } => assert_eq!(*attacks, 1),
        other => panic!("expected AttackAggregate, got {other:?}"),
    }
}

/// The filter keeps every event of the projection (the facts come from the same view)
/// and drops an event that claims something the view does not show.
#[test]
fn the_filter_keeps_the_projection_and_drops_a_leak() {
    let mut universe = world();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    {
        let unit = universe.unit_mut(enemy).expect("enemy tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
        unit.hits = 12;
    }

    let current = view(&universe, TeamId::RED);
    let events = stream.observe(&current, 2);
    let report = filter_for_ai(&current, events.clone());

    assert_eq!(report.dropped_count(), 0, "{:?}", report.dropped);
    assert_eq!(report.kept_count(), events.len());

    // A leak: a hidden enemy reported as spotted.
    let hidden = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(70, 70), 0)
        .expect("hidden tank");

    universe
        .unit_mut(hidden)
        .expect("hidden tank")
        .visible_to_team = [false; 5];
    universe
        .unit_mut(hidden)
        .expect("hidden tank")
        .spotted_by_team[TeamId::RED.0 as usize] = true;

    let leak = AiVisibleEvent::EnemySpotted {
        seq: 3,
        unit: hidden,
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: Point::new(70, 70),
        hits: Some(1),
        order: Some(UnitOrder::Idle),
    };
    let current = view(&universe, TeamId::RED);
    let report = filter_for_ai(&current, [leak]);

    assert_eq!(report.kept_count(), 0);
    assert_eq!(report.dropped_count(), 1);
    assert!(report.dropped[0].reason.contains("not visible"));
}

/// A host fact (chat, rejection) needs no view support: it is not a world fact.
#[test]
fn host_facts_pass_the_filter() {
    let universe = world();
    let current = view(&universe, TeamId::RED);

    let report = filter_for_ai(
        &current,
        [
            AiVisibleEvent::Chat {
                seq: 1,
                team: TeamId::GREEN,
                text: "hello".to_string(),
            },
            AiVisibleEvent::OrderRejected {
                seq: 1,
                kind: crate::input::PacketKind::OrderUnit,
                unit: Some(UnitId(99)),
                reason: OrderRejectReason::UnknownUnit,
            },
        ],
    );

    assert_eq!(report.kept_count(), 2);
    assert_eq!(report.dropped_count(), 0);
}

/// The resync observation is the view **plus** the aggregated history (§4.6.4 item 3).
#[test]
fn the_resync_observation_carries_the_history() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");

    let mut stream = AiEventStream::with_window(TeamId::RED, 16);
    stream.observe(&view(&universe, TeamId::RED), 1);

    // The surveyor reveals the cell between two observations.
    universe.map_mut().resources.set(
        5,
        5,
        ResourceMapEntry::new(
            4,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );
    stream.observe(&view(&universe, TeamId::RED), 2);

    let resync = stream
        .snapshot(universe.snapshot(), TeamId::RED)
        .expect("view");

    assert_eq!(resync.history.window_ticks, 16);
    assert_eq!(resync.history.last_seq, 2);
    assert_eq!(resync.history.resources_opened.len(), 1);
    assert_eq!(resync.history.resources_opened[0].grid, Point::new(5, 5));

    // The plain view carries an empty history (the serde default).
    let plain = view(&universe, TeamId::RED);

    assert_eq!(plain.history, ViewHistory::default());

    // The window of a resync is at least the watchdog window (§4.6.4 item 3).
    let watchdog_window =
        ViewHistory::window_for_watchdog(crate::observer::events::DEFAULT_WATCHDOG_MILLIS);

    assert!(
        watchdog_window
            >= crate::observer::events::ticks_for_millis(
                crate::observer::events::DEFAULT_WATCHDOG_MILLIS
            ),
        "the history window must cover the watchdog"
    );
}

/// The phase table: the slot sees `TurnStart` only while it is the active team.
#[test]
fn the_phase_table_follows_the_turn_machine() {
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::InGame, TeamId::RED, TeamId::RED),
        ViewPhaseKind::TurnStart
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::InGame, TeamId::GREEN, TeamId::RED),
        ViewPhaseKind::TurnEnd
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::TurnActive, TeamId::RED, TeamId::RED),
        ViewPhaseKind::TurnTick
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::DeployingUnits, TeamId::RED, TeamId::RED),
        ViewPhaseKind::Deploy
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::SiteSelect, TeamId::RED, TeamId::RED),
        ViewPhaseKind::SiteSelect
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::GameSetup, TeamId::RED, TeamId::RED),
        ViewPhaseKind::MatchStart
    );
    assert_eq!(
        ViewPhaseKind::of_state(GameStateType::EndTurn, TeamId::RED, TeamId::RED),
        ViewPhaseKind::TurnEnd
    );
}

/// The `seq` of every event is the `seq` of the observation it came from.
#[test]
fn every_event_carries_the_observation_seq() {
    let mut universe = world();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("enemy tank");
    universe
        .unit_mut(enemy)
        .expect("enemy tank")
        .visible_to_team = [false; 5];

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 100);

    universe
        .unit_mut(enemy)
        .expect("enemy tank")
        .visible_to_team[TeamId::RED.0 as usize] = true;
    universe.set_turn_counter(2);

    let events = stream.observe(&view(&universe, TeamId::RED), 140);

    assert!(!events.is_empty());
    assert!(
        events.iter().all(|event| event.seq() == 140),
        "every event of one observation carries its seq: {events:?}"
    );
    assert_eq!(stream.seq(), 140);
}

/// The projection keeps the unit order of the view and the own movement state.
#[test]
fn the_stream_does_not_look_at_the_units_own_order_state() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");

    let mut stream = AiEventStream::new(TeamId::RED);
    stream.observe(&view(&universe, TeamId::RED), 1);

    universe.set_order(tank, UnitOrder::Move, UnitOrderState::InProgress);

    let events = stream.observe(&view(&universe, TeamId::RED), 2);

    assert!(
        events.is_empty(),
        "an order change is not an event; the snapshot carries it: {events:?}"
    );
}

/// CG-2: the census counts **units**, not sightings, and never counts a minefield.
#[test]
fn the_enemy_census_counts_units_once_and_ignores_mines() {
    let mut universe = world();
    let first = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("first enemy tank");
    let second = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(42, 40), 0)
        .expect("second enemy tank");
    let mine = universe
        .spawn_unit(UnitType::LandMine, TeamId::GREEN, Point::new(44, 40), 0)
        .expect("enemy minefield");

    for unit in [first, second, mine] {
        universe.unit_mut(unit).expect("enemy unit").visible_to_team[TeamId::RED.0 as usize] = true;
    }

    let mut stream = AiEventStream::new(TeamId::RED);

    // The first observation seeds the baseline without an aggregate event.
    let events = stream.observe(&view(&universe, TeamId::RED), 1);

    assert!(
        events
            .iter()
            .all(|event| event.kind() != AiVisibleEventKind::EnemyCompositionAggregate),
        "the first observation is the baseline: {events:?}"
    );
    let record = stream
        .history()
        .enemy_composition_of(TeamId::GREEN, UnitType::Tank)
        .expect("the tanks are in the census");
    assert_eq!(record.seen, 2);
    assert_eq!(record.last_seen_seq, 1);
    assert!(
        stream
            .history()
            .enemy_composition_of(TeamId::GREEN, UnitType::LandMine)
            .is_none(),
        "a minefield is not a fielded unit type"
    );

    // The tanks leave the fog: the census keeps them, only the freshness is untouched.
    for unit in [first, second] {
        universe.unit_mut(unit).expect("enemy unit").visible_to_team = [false; 5];
    }
    let events = stream.observe(&view(&universe, TeamId::RED), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind() != AiVisibleEventKind::EnemyCompositionAggregate),
        "leaving the fog does not grow the census: {events:?}"
    );

    // A third tank appears: the census grows once, and the aggregate carries the total.
    let third = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(46, 40), 0)
        .expect("third enemy tank");
    universe
        .unit_mut(third)
        .expect("enemy unit")
        .visible_to_team[TeamId::RED.0 as usize] = true;

    let events = stream.observe(&view(&universe, TeamId::RED), 3);
    let aggregate = events
        .iter()
        .find_map(|event| match event {
            AiVisibleEvent::EnemyCompositionAggregate {
                unit_type,
                team,
                seen,
                last_seen_seq,
                ..
            } => Some((*unit_type, *team, *seen, *last_seen_seq)),
            _ => None,
        })
        .expect("a new unit of a known type grows the census");

    assert_eq!(aggregate, (UnitType::Tank, TeamId::GREEN, 3, 3));
    assert_eq!(
        stream
            .history()
            .enemy_composition_of(TeamId::GREEN, UnitType::Tank)
            .expect("census record")
            .seen,
        3
    );

    // A resync view carries the census: the resync is the whole point of the aggregate.
    let resynced = stream.with_history(view(&universe, TeamId::RED));
    assert_eq!(
        resynced
            .history
            .enemy_composition_of(TeamId::GREEN, UnitType::Tank)
            .expect("census record")
            .seen,
        3
    );
    assert_eq!(resynced.history.enemy_seen_of(TeamId::GREEN), 3);
}

/// CG-2: the aggregate is derivable from the view (N12) and a foreign census is dropped.
#[test]
fn a_census_aggregate_without_a_visible_unit_is_dropped() {
    let universe = world();
    let view = view(&universe, TeamId::RED);
    let event = AiVisibleEvent::EnemyCompositionAggregate {
        seq: 1,
        unit_type: UnitType::Fighter,
        team: TeamId::GREEN,
        seen: 3,
        last_seen_seq: 1,
    };

    assert!(
        event.derivable_from(&view).is_err(),
        "an air fleet the view does not show must not pass the filter"
    );

    let report = crate::observer::filter_for_ai(&view, [event]);

    assert_eq!(report.kept_count(), 0);
    assert_eq!(report.dropped_count(), 1);
}
