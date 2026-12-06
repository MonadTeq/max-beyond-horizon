//! Category: core
//!
//! Cross-crate `GameUniverse` scenarios (Ar1, `docs/qa/test-infrastructure-design.md`
//! §3.4): the tick machine, save/load and the CRC/snapshot gates that no single
//! crate owns.
//!
//! Property `PR-C-001` (`docs/qa/property-registry.md` §7): a scenario built
//! through the fixture registry is bit-identical to the same scenario built
//! directly — compared by `snapshot_bytes`, the canonical state digest. The
//! scenario shape follows `game-client/crates/max_core/tests/phase1_deploy.rs`
//! (a fixed map, fixed teams, no RNG input before the ticks under test).

use max_core::enums::{GameStateType, PlayMode, Surface, TeamClan, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::Map;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;

/// A named scenario: the registry keeps the setup callable by name.
struct Scenario {
    /// Registry key, unique across [`SCENARIOS`].
    name: &'static str,
    /// The deterministic setup applied on top of [`base_world`].
    setup: fn(&mut GameUniverse),
}

/// The fixture registry of the `core` category (one entry at implementation;
/// the A-series scenarios register here as they move in, §3.5).
const SCENARIOS: [Scenario; 1] = [Scenario {
    name: "two_tanks",
    setup: two_tanks,
}];

/// The shared deterministic world: a land map, two human teams, turn-based.
fn base_world() -> GameUniverse {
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
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_network_game(false);
    universe.set_game_state(GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_active_turn_team(TeamId::RED);

    for team in [TeamId::RED, TeamId::GREEN] {
        universe
            .team_mut(team)
            .unwrap_or_else(|| panic!("{team:?} slot"))
            .team_type = TeamKind::Player;
        *universe
            .team_units_mut(team)
            .unwrap_or_else(|| panic!("{team:?} economy")) = TeamUnits::with_clan(TeamClan::Random);
    }

    universe.ai_mut().all_visible = true;
    universe
}

/// The `two_tanks` registry setup: one tank per side, off the map corners.
fn two_tanks(universe: &mut GameUniverse) {
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(20, 20), 0)
        .expect("green tank");
}

/// Builds a registered scenario by name.
fn from_registry(name: &str) -> GameUniverse {
    let scenario = SCENARIOS
        .iter()
        .find(|scenario| scenario.name == name)
        .unwrap_or_else(|| panic!("unknown scenario `{name}`"));
    let mut universe = base_world();
    (scenario.setup)(&mut universe);
    universe
}

/// The same `two_tanks` scenario written out directly, without the registry.
fn direct_two_tanks() -> GameUniverse {
    let mut universe = base_world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(20, 20), 0)
        .expect("green tank");
    universe
}

/// Drives a scenario for `ticks` ticks and returns the canonical bytes.
fn ticked(mut universe: GameUniverse, ticks: usize) -> Vec<u8> {
    for _ in 0..ticks {
        universe.tick();
    }
    universe.snapshot().snapshot_bytes()
}

/// `PR-C-001`: registry-built and directly-built scenarios are bit-identical.
#[test]
fn registry_scenario_equals_the_direct_scenario_on_snapshot_bytes() {
    const TICKS: usize = 3;

    let registry = from_registry("two_tanks");
    let direct = direct_two_tanks();

    assert_eq!(
        registry.snapshot().unit_ids_in_order(),
        direct.snapshot().unit_ids_in_order(),
        "the registry must spawn the same units as the direct setup"
    );
    assert_eq!(
        ticked(registry, TICKS),
        ticked(direct, TICKS),
        "PR-C-001: snapshot_bytes must not depend on how the scenario was built"
    );
}
