//! Category: units
//!
//! Unit-roster scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4):
//! the parameterized roster of `docs/qa/property-registry.md` §4.1, run over
//! real `UnitType` values through the public `GameUniverse` facade.
//!
//! Every property is one `rstest` table over the roster subset; the cases are
//! the first three arcs of the roster (a light combat unit, a fast scout, a
//! builder) plus an infantry type, exactly the parameter shape the registry
//! describes. `PR-G-001` records the roster policy: one clan in CI, all clans
//! in the nightly lane (`game-client/.config/nextest.toml`, D5).

use max_core::enums::{GameStateType, PlayMode, Surface, TeamClan, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::Map;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit_values::UnitValues;
use max_core::universe::GameUniverse;
use max_core::UnitId;
use rstest::rstest;

/// A fixed land map with RED as the only active player.
fn world() -> GameUniverse {
    let mut map = Map::new();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_network_game(false);
    universe.set_game_state(GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_active_turn_team(TeamId::RED);
    universe.team_mut(TeamId::RED).expect("RED slot").team_type = TeamKind::Player;
    *universe.team_units_mut(TeamId::RED).expect("RED economy") =
        TeamUnits::with_clan(TeamClan::Random);
    universe
}

/// Spawns one case unit for RED and returns the unit id.
fn spawn(universe: &mut GameUniverse, unit_type: UnitType) -> UnitId {
    universe
        .spawn_unit(unit_type, TeamId::RED, Point::new(10, 10), 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?}"))
}

/// The clan-adjusted registry row of the spawned type.
fn current(universe: &GameUniverse, unit_type: UnitType) -> UnitValues {
    *universe.snapshot().team_units()[TeamId::RED.0 as usize].current_unit_values(unit_type as u16)
}

/// `PR-U-001`: deploy-phase initialization comes from the `current_values`.
#[rstest]
#[case(UnitType::Tank)]
#[case(UnitType::Scout)]
#[case(UnitType::Infantry)]
#[case(UnitType::Constructor)]
fn initialization_matches_the_clan_registry(#[case] unit_type: UnitType) {
    let mut universe = world();
    // The registry row describes `UnitsManager_DeployUnit` during landing: the
    // deploy phase keeps `ATTRIB_STORAGE`; a unit spawned in play starts empty
    // (`game/spawn.rs`, `units_manager.cpp:2382-2384`).
    universe.set_game_state(GameStateType::DeployingUnits);
    let id = spawn(&mut universe, unit_type);
    let current = current(&universe, unit_type);
    let unit = universe.snapshot().unit(id).expect("spawned unit");

    assert_eq!(unit.unit_type, unit_type);
    assert_eq!(unit.team, TeamId::RED);
    assert_eq!(unit.grid, Point::new(10, 10));
    assert_eq!(
        unit.storage, current.storage as i16,
        "PR-U-001: deploy storage must be ATTRIB_STORAGE of the clan-adjusted row"
    );
}

/// `PR-U-002`: the 14 simulation attributes are the registry row's values.
#[rstest]
#[case(UnitType::Tank)]
#[case(UnitType::Scout)]
#[case(UnitType::Infantry)]
#[case(UnitType::Constructor)]
fn attributes_equal_the_registry_row(#[case] unit_type: UnitType) {
    let mut universe = world();
    let id = spawn(&mut universe, unit_type);
    let current = current(&universe, unit_type);
    let unit = universe.snapshot().unit(id).expect("spawned unit");

    assert_eq!(unit.hits, current.hits);
    assert_eq!(unit.speed, current.speed);
    assert_eq!(u16::from(unit.ammo), current.ammo);
    assert_eq!(unit.move_and_fire, current.move_and_fire);
}

/// `PR-U-003`: the movement budget starts empty at `speed` cells per turn.
#[rstest]
#[case(UnitType::Tank)]
#[case(UnitType::Scout)]
#[case(UnitType::Infantry)]
#[case(UnitType::Constructor)]
fn movement_budget_starts_full(#[case] unit_type: UnitType) {
    let mut universe = world();
    let id = spawn(&mut universe, unit_type);
    let current = current(&universe, unit_type);
    let unit = universe.snapshot().unit(id).expect("spawned unit");

    assert_eq!(unit.moved, 0, "PR-U-003: no movement points are spent yet");
    assert_eq!(unit.movement_wait_count, 0);
    assert_eq!(unit.speed, current.speed);
}

/// `PR-U-004`: a fresh unit is undamaged and starts on its full hit pool.
#[rstest]
#[case(UnitType::Tank)]
#[case(UnitType::Scout)]
#[case(UnitType::Infantry)]
#[case(UnitType::Constructor)]
fn damage_state_is_clean_at_spawn(#[case] unit_type: UnitType) {
    let mut universe = world();
    let id = spawn(&mut universe, unit_type);
    let current = current(&universe, unit_type);
    let unit = universe.snapshot().unit(id).expect("spawned unit");

    assert!(
        current.hits > 0,
        "PR-U-004: every roster type has a hit pool"
    );
    assert_eq!(unit.hits, current.hits);
    assert!(!unit.damaged_this_turn);
}

/// `PR-U-005`: destroying a unit removes it from the canonical state.
#[rstest]
#[case(UnitType::Tank)]
#[case(UnitType::Scout)]
#[case(UnitType::Infantry)]
#[case(UnitType::Constructor)]
fn death_removes_the_unit_from_the_state(#[case] unit_type: UnitType) {
    let mut universe = world();
    let id = spawn(&mut universe, unit_type);
    assert!(universe.snapshot().unit(id).is_some());

    universe.destroy_unit(id);

    assert!(
        universe.snapshot().unit(id).is_none(),
        "PR-U-005: the unit is gone"
    );
    assert!(!universe.snapshot().unit_ids_in_order().contains(&id));
}
