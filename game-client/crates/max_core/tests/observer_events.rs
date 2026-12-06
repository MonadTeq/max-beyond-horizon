//! Property rows: PR-A-002, PR-A-003 (docs/qa/property-registry.md).
//! Gate **Fair Play** (`ai-plugin-design.md` §7, phase F2): the event stream is a
//! subset of the observation.
//!
//! The gate is the invariant **N12** — "every event is derivable from
//! `PlayerView(FogOfWar)` in the same `seq`" — checked two ways:
//!
//! 1. over a whole match: every event the projection produced passes
//!    [`max_core::observer::filter_for_ai`], i.e. the filter drops nothing;
//! 2. on a hidden unit: an event that claims something the fog hides is dropped, so the
//!    check has teeth (a "everything is derivable" filter would pass the first part and
//!    fail this one).
//!
//! The test drives a real `GameUniverse` (no stubs): the same machinery the application
//! runs, with two teams, movement, spotting and the surveyor's resources.

use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use max_core::observer::events::{filter_for_ai, AiEventStream, AiVisibleEvent};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

/// Ticks of the scenario.
const TICKS: usize = 40;

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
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

fn view(universe: &GameUniverse, team: TeamId) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), team).expect("the slot is playable")
}

fn kinds(events: &[AiVisibleEvent]) -> Vec<&'static str> {
    use max_core::observer::AiVisibleEventKind::*;

    events
        .iter()
        .map(|event| match event.kind() {
            Phase => "Phase",
            EnemySpotted => "EnemySpotted",
            EnemyLost => "EnemyLost",
            UnitAttacked => "UnitAttacked",
            UnitDestroyed => "UnitDestroyed",
            Sabotage => "Sabotage",
            Production => "Production",
            Research => "Research",
            Industry => "Industry",
            MinefieldSpotted => "MinefieldSpotted",
            Chat => "Chat",
            OrderRejected => "OrderRejected",
            AttackAggregate => "AttackAggregate",
            ResourceOpenAggregate => "ResourceOpenAggregate",
            EnemyCompositionAggregate => "EnemyCompositionAggregate",
        })
        .collect()
}

/// **The gate**: over a whole match, every event of the stream is derivable from the
/// view it was derived from — the filter never drops anything.
#[test]
fn every_event_of_a_whole_match_is_derivable_from_the_view() {
    let mut universe = world();

    // RED's units.
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    universe
        .spawn_unit(UnitType::Scout, TeamId::RED, Point::new(24, 20), 0)
        .expect("red scout");

    // GREEN's units — far away and hidden until RED scans them (the scenario moves them
    // into range: a poke of `visible_to_team` alone would not survive the tick's scan).
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(60, 60), 0)
        .expect("green tank");
    let mine = universe
        .spawn_unit(UnitType::LandMine, TeamId::GREEN, Point::new(70, 70), 0)
        .expect("green mine");

    for unit in [enemy, mine] {
        universe.unit_mut(unit).expect("the unit").visible_to_team = [false; 5];
    }

    // One resource cell RED has already surveyed.
    universe.map_mut().resources.set(
        30,
        30,
        ResourceMapEntry::new(
            6,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    universe.unit_mut(tank).expect("red tank").orders = UnitOrder::Sentry;

    let mut stream = AiEventStream::new(TeamId::RED);
    let mut total_events = 0;
    let mut dropped_total = 0;
    let mut seq = 0u64;
    let mut saw_spotting = false;
    let mut saw_attack = false;
    let mut saw_minefield = false;

    for tick in 0..TICKS {
        universe.tick();
        seq += 1;

        // The scenario of this tick, applied **every** iteration (the scan pass recomputes
        // visibility on each tick, so a one-shot poke would be gone by the next
        // observation): the mine appears at tick 3, the enemy at 5, is spotted at 8, takes
        // a hit at 11, a resource cell opens at 14 and an own unit dies at 17.
        if tick >= 3 {
            let unit = universe.unit_mut(mine).expect("green mine");
            unit.grid = Point::new(25, 21);
            unit.visible_to_team[TeamId::RED.0 as usize] = true;
        }
        if tick >= 5 {
            let unit = universe.unit_mut(enemy).expect("green tank");
            unit.grid = Point::new(21, 21);
            unit.visible_to_team[TeamId::RED.0 as usize] = true;
            unit.hits = if tick >= 11 { 11 } else { 17 };
        }
        if tick >= 8 {
            universe
                .unit_mut(enemy)
                .expect("green tank")
                .spotted_by_team[TeamId::RED.0 as usize] = true;
        }
        if tick == 14 {
            universe.map_mut().resources.set(
                31,
                30,
                ResourceMapEntry::new(
                    3,
                    Some(ResourceKind::Fuel),
                    team_visibility_bit(TeamId::RED.0),
                ),
            );
        }
        if tick == 17 {
            universe.destroy_unit(tank);
        }

        let current = view(&universe, TeamId::RED);
        let events = stream.observe(&current, seq);
        let report = filter_for_ai(&current, events.clone());

        total_events += events.len();
        dropped_total += report.dropped_count();

        assert_eq!(
            report.dropped_count(),
            0,
            "gate N12: the projection produced events the view cannot justify: {:?} (tick {tick})",
            report.dropped
        );

        let names = kinds(&events);

        if names.contains(&"EnemySpotted") {
            saw_spotting = true;
        }
        if names.contains(&"AttackAggregate") {
            saw_attack = true;
        }
        if names.contains(&"MinefieldSpotted") {
            saw_minefield = true;
        }
    }

    assert!(total_events > 0, "the scenario must produce events");
    assert!(saw_spotting, "the scenario must exercise EnemySpotted");
    assert!(
        saw_attack,
        "the scenario must exercise attacks on a visible enemy"
    );
    assert!(saw_minefield, "the scenario must exercise MinefieldSpotted");
    assert_eq!(dropped_total, 0, "gate N12 over the whole match");
}

/// The other half of the gate: an event that the fog hides is **dropped**.
#[test]
fn an_event_beyond_the_fog_is_dropped() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    let hidden = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(80, 80), 0)
        .expect("green tank");

    universe
        .unit_mut(hidden)
        .expect("green tank")
        .visible_to_team = [false; 5];

    let current = view(&universe, TeamId::RED);

    let leak = AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: hidden,
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: Point::new(80, 80),
        hits: Some(9),
        order: Some(UnitOrder::Sentry),
    };
    let report = filter_for_ai(&current, [leak]);

    assert_eq!(report.kept_count(), 0);
    assert_eq!(report.dropped_count(), 1);
    assert!(
        report.dropped[0].reason.contains("not visible"),
        "the reason must name the fog: {}",
        report.dropped[0].reason
    );
}

/// The stream is per-slot: each slot sees the other team's unit and only its own list.
#[test]
fn the_stream_is_per_slot() {
    let mut universe = world();

    let red = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    let green = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(60, 60), 0)
        .expect("green tank");

    {
        let unit = universe.unit_mut(red).expect("red tank");
        unit.visible_to_team = [false; 5];
        unit.visible_to_team[TeamId::GREEN.0 as usize] = true;
    }
    {
        let unit = universe.unit_mut(green).expect("green tank");
        unit.visible_to_team = [false; 5];
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
    }

    let mut red_stream = AiEventStream::new(TeamId::RED);
    let mut green_stream = AiEventStream::new(TeamId::GREEN);

    let red_view = view(&universe, TeamId::RED);
    let green_view = view(&universe, TeamId::GREEN);

    let red_events = red_stream.observe(&red_view, 1);
    let green_events = green_stream.observe(&green_view, 1);

    assert_eq!(kinds(&red_events), vec!["Phase"]);
    assert_eq!(kinds(&green_events), vec!["Phase"]);

    assert_eq!(red_view.visible_units.len(), 1);
    assert_eq!(red_view.visible_units[0].id, green.0);
    assert_eq!(green_view.visible_units[0].id, red.0);

    assert_eq!(red_stream.slot(), TeamId::RED);
    assert_eq!(green_stream.slot(), TeamId::GREEN);
}
