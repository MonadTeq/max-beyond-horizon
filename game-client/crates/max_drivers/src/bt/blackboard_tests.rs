//! Property rows: PR-A-005 (docs/qa/property-registry.md).
//! Unit tests of the driver blackboard (`ai-plugin-design.md` §4.6.8 `W`).
//!
//! Test placement: `docs/development/test-organization.md` — unit-level
//! invariants stay in `src/`, next to the type they pin.

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType};
use max_core::geo::{Point, MAP_TILES};
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use super::{AiBlackboard, AiBlackboardState, ThreatMap, ValueWeights};
use crate::bt::heuristics;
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

/// Rubble and decorations are non-units even when the full projection sees them: they
/// are neither visible enemies, nor a census record, nor a threat.
#[test]
fn the_enemy_census_and_threats_ignore_rubble_and_decorations() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::SmallRubble, TeamId::GREEN, Point::new(23, 20), 0)
        .expect("enemy rubble");
    universe
        .spawn_unit(UnitType::LargeTape, TeamId::GREEN, Point::new(23, 21), 0)
        .expect("enemy tape");
    universe
        .spawn_unit(UnitType::LargeSlab, TeamId::GREEN, Point::new(23, 22), 0)
        .expect("enemy slab");

    let board = blackboard(&universe);

    assert!(
        board.visible_enemies().is_empty(),
        "rubble, tape and slab are not enemy units"
    );
    assert!(
        board.enemy_census().is_empty(),
        "the enemy census counts no non-unit objects"
    );
    assert!(
        board.threat_map().enemies().is_empty(),
        "a non-unit object projects no threat"
    );
    assert!(
        board.seen_enemies().is_empty(),
        "non-unit objects never enter the fog memory"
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

/// `playact-adoption.md` §5 / `ai-memory-architecture.md` §3: the value function is
/// evaluated from integer features, cached lazily per observation, invalidated by a new
/// observation or a weight change, and the target action value equals the legacy `P(t)`.
#[test]
fn the_value_field_caches_the_cell_value_under_the_active_weights() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("own tank");
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(23, 20), 0)
        .expect("enemy tank");

    let view = view_of(&universe, TeamId::RED);
    let threat = ThreatMap::from_view(&view);
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(11), 32);
    blackboard.observe(view, false, 0, 1);

    let cell = Point::new(20, 20);
    let features = blackboard.cell_features(cell).expect("a view is observed");

    assert_eq!(features.threat, threat.damage_at(cell));
    assert_eq!(
        features.proximity,
        i32::from(super::chebyshev(
            cell,
            heuristics::hub(blackboard.view().unwrap())
        ))
    );
    assert_eq!(
        features.connectivity,
        heuristics::connectivity(blackboard.view().unwrap(), cell)
    );

    let value = blackboard.value_at(cell);

    assert_eq!(value, ValueWeights::DEFAULT.value(&features));
    assert_eq!(blackboard.value_field().cached_value(cell), Some(value));
    assert_eq!(
        blackboard.value_at(cell),
        value,
        "the second read is a cache hit"
    );

    // A weight change drops V(c) but keeps the raw features; the next V(c) uses the
    // new block.
    let heavier = ValueWeights {
        threat: -5,
        ..ValueWeights::DEFAULT
    };

    blackboard.set_value_weights(heavier);
    assert_eq!(blackboard.value_field().cached_value(cell), None);
    assert_eq!(blackboard.value_at(cell), heavier.value(&features));
    assert_eq!(blackboard.value_weights(), heavier);

    // A new observation invalidates the whole field.
    blackboard.observe(view_of(&universe, TeamId::RED), false, 0, 2);
    assert_eq!(blackboard.value_field().cached_value(cell), None);

    // The target action value is the legacy P(t) under the default weights.
    let attacker = blackboard.own_units()[0].clone();
    let enemy = blackboard.visible_enemies()[0].clone();
    let hits = enemy
        .hits
        .map(i32::from)
        .unwrap_or_else(|| heuristics::hits(enemy.unit_type));
    let projected = 7;

    assert_eq!(
        blackboard.action_value_with_damage(&attacker, &enemy, projected),
        heuristics::target_score(&attacker, enemy.unit_type, enemy.grid, hits, projected),
        "the default target weights reproduce the legacy P(t)"
    );
    assert_eq!(
        blackboard.action_value(&attacker, &enemy),
        heuristics::target_score(
            &attacker,
            enemy.unit_type,
            enemy.grid,
            hits,
            heuristics::damage(attacker.unit_type)
        ),
        "the single-attacker action value uses the attacker's burst"
    );
}

/// `playact-adoption.md` §5: the value-ranked site selection is deterministic across
/// runs and does not depend on the cache being warm (a two-run pin of the utility scan).
#[test]
fn the_value_ranked_site_selection_is_deterministic() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("own tank");
    universe.map_mut().resources.set(
        21,
        21,
        ResourceMapEntry::new(
            50,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let view = view_of(&universe, TeamId::RED);
    let mut first = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(5), 32);
    first.observe(view.clone(), false, 0, 1);

    let cold = first
        .best_mine_site_for(|_| true, None)
        .expect("a visible deposit has a mine site");

    let warm = first
        .best_mine_site_for(|_| true, None)
        .expect("the warm cache still finds a mine site");

    assert_eq!(warm, cold, "the cached field must not change the winner");

    let mut second = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(5), 32);
    second.observe(view, false, 0, 1);

    assert_eq!(
        second.best_mine_site_for(|_| true, None),
        Some(cold),
        "a second run of the same observation selects the same site"
    );
}
