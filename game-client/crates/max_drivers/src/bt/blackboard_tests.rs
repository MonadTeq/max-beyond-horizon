//! Property rows: PR-A-005 (docs/qa/property-registry.md).
//! Unit tests of the driver blackboard (`ai-plugin-design.md` §4.6.8 `W`).
//!
//! Test placement: `docs/development/test-organization.md` — unit-level
//! invariants stay in `src/`, next to the type they pin.

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType};
use max_core::geo::{Point, MAP_TILES};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use super::{AiBlackboard, AiBlackboardState, ThreatMap};
use crate::rng::DriverRng;

/// A land world with `units` own units of `unit_type` for RED and `count` GREEN tanks.
fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(
            SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
            ResourceMap::new(),
        ),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);

    universe
}

fn view_of(universe: &GameUniverse, slot: TeamId) -> PlayerView {
    PlayerView::observe(universe.snapshot(), slot, Visibility::Full)
        .expect("the full observation is available under `dev-unfair-observer`")
}

fn blackboard(universe: &GameUniverse) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(11), 32);
    blackboard.observe(view_of(universe, TeamId::RED), false, 0, 1);

    blackboard
}

/// Phase 2 (`playact-adoption.md` §1.3): the driver state is a typed playact
/// blackboard, every former field is a `Key<T>` slot, and the world accessors read
/// those slots through `board.get`/`board.set`.
#[test]
fn the_driver_state_lives_in_typed_playact_slots() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}

    assert_send_sync_static::<AiBlackboardState>();
    assert_send_sync_static::<playact::CommandBuffer<max_core::input::Command>>();

    let universe = world();
    let mut board = blackboard(&universe);

    assert_eq!(AiBlackboardState::SLOT.name(), "ai.slot");
    assert_eq!(
        board.board.get(&AiBlackboardState::SLOT),
        Some(&TeamId::RED)
    );
    assert!(board.board.get(&AiBlackboardState::VIEW).is_some());
    assert!(board.board.get(&AiBlackboardState::THREAT_MAP).is_some());
    assert!(AiBlackboardState::read_from(&board.board).is_some());

    board.board.set(&AiBlackboardState::LOST_EVENTS, 9);
    assert_eq!(board.lost_events(), 9);

    board.board.set(&AiBlackboardState::RESYNCED, true);
    assert!(board.resynced());
}

/// The per-turn memory of the tree: a repeated tick of the same turn is idempotent, a
/// new turn (the turn counter moved) forgets the intents.
#[test]
fn the_issued_memory_lives_exactly_one_turn() {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("tank");
    let unit = UnitId(tank.0);

    let mut blackboard = blackboard(&universe);

    assert_eq!(blackboard.issued(unit), None);

    blackboard.mark_issued(unit, max_core::enums::UnitOrder::Move, Point::new(21, 20));

    assert!(blackboard.issued(unit).is_some());

    // A new observation of the same turn keeps the memory: a host that re-observes the
    // same snapshot must not receive the same batch twice.
    blackboard.observe(view_of(&universe, TeamId::RED), false, 0, 2);
    assert!(
        blackboard.issued(unit).is_some(),
        "the intents survive another snapshot of the same turn"
    );

    // The next game turn starts with a fresh set of intents.
    universe.set_turn_counter(2);
    blackboard.observe(view_of(&universe, TeamId::RED), false, 0, 3);
    assert_eq!(
        blackboard.issued(unit),
        None,
        "a new turn must forget the previous intents"
    );
}

/// The threat rings of the analyst's §3.3: one adjacent enemy tank is lethal for a
/// tank (`T ≥ hits`), and the damage falls off with the Chebyshev distance.
#[test]
fn the_threat_rings_fall_off_with_the_chebyshev_distance() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("own tank");
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(21, 20), 0)
        .expect("enemy tank");

    let view = view_of(&universe, TeamId::RED);
    let threat = ThreatMap::from_view(&view);

    let own = view
        .own_units
        .iter()
        .find(|unit| unit.unit_type == UnitType::Tank)
        .expect("own tank");

    assert!(threat.damage_at(own.grid) > 0, "the ring reaches the cell");
    assert!(
        threat.is_lethal_for(own),
        "an adjacent tank is a lethal cell: T={}, hits={}",
        threat.damage_at(own.grid),
        own.hits
    );

    let far = Point::new(29, 20);

    assert_eq!(
        threat.damage_at(far),
        0,
        "outside `R(e)` the ring contributes nothing"
    );
    assert!(
        threat.damage_at(Point::new(22, 20)) < threat.damage_at(Point::new(21, 20)),
        "the damage decreases with the ring index"
    );
}
