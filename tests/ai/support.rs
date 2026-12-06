//! Category: ai
//!
//! Shared fixtures of the AI category: worlds, views and blackboards.
//!
//! The strategic layer reads only `PlayerView(FogOfWar)` and the `AiBlackboard`
//! (`docs/ai/strategic-layer-design.md` §5), so every scenario here builds a real
//! projection from a real `GameUniverse` — the test never hands the layer a simulation
//! type, and the view path is the production one.

use max_core::enums::{GameStateType, PlayMode, Surface, TeamClan, UnitType};
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::events::DEFAULT_HISTORY_WINDOW_TICKS;
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;

use max_drivers::bt::AiBlackboard;
use max_drivers::{DriverRng, StrategySettings};

/// A world that is land everywhere: one large viable continent.
pub fn land_universe() -> GameUniverse {
    universe_with_surface([Surface::LAND; MAP_TILES])
}

/// A world of water with two small islands far apart: two viable, close-proximity,
/// isolated continents (the `Air`/`Sea` geography of the score table).
pub fn islands_universe() -> GameUniverse {
    let mut tiles = [Surface::WATER; MAP_TILES];

    for (origin_x, origin_y) in [(6, 6), (70, 70)] {
        for x in origin_x..(origin_x + 8) {
            for y in origin_y..(origin_y + 8) {
                tiles[(y * MAP_WIDTH + x) as usize] = Surface::LAND;
            }
        }
    }

    universe_with_surface(tiles)
}

/// The world of `tiles`: RED is the driver's slot, GREEN the passive opponent.
pub fn universe_with_surface(tiles: [Surface; MAP_TILES]) -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(SurfaceMap::from_tiles(tiles), ResourceMap::new()),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    for team in [TeamId::RED, TeamId::GREEN] {
        let team_info = universe
            .team_mut(team)
            .unwrap_or_else(|| panic!("{team:?} slot"));

        team_info.team_type = TeamKind::Computer;
        team_info.team_clan = TeamClan::VonGriffin;

        *universe
            .team_units_mut(team)
            .unwrap_or_else(|| panic!("{team:?} economy")) =
            TeamUnits::with_clan(TeamClan::VonGriffin);
    }

    universe
}

/// Moves `universe` to `turn` (`GameStateType::InGame`, RED the active team, so the slot
/// observes its own `TurnStart`).
pub fn at_turn(universe: &mut GameUniverse, turn: i32) {
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(turn);
    universe.set_active_turn_team(TeamId::RED);
}

/// Moves `universe` to `turn` with the slot inside its own turn
/// (`ViewPhaseKind::TurnTick`).
pub fn mid_turn(universe: &mut GameUniverse, turn: i32) {
    universe.set_game_state(GameStateType::TurnActive);
    universe.set_turn_counter(turn);
    universe.set_active_turn_team(TeamId::RED);
}

/// The `FogOfWar` projection the layer receives.
pub fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("RED is a playable slot")
}

/// Spawns a unit and returns its id.
pub fn spawn(universe: &mut GameUniverse, unit_type: UnitType, team: TeamId, cell: Point) -> u16 {
    universe
        .spawn_unit(unit_type, team, cell, 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} for {team:?}"))
        .0
}

/// Makes `unit` visible to RED (and optionally spotted).
pub fn show_to_red(universe: &mut GameUniverse, unit: u16, spotted: bool) {
    let red = TeamId::RED.0 as usize;
    let unit = universe
        .unit_mut(max_core::unit::UnitId(unit))
        .expect("unit");

    unit.visible_to_team[red] = true;
    unit.spotted_by_team[red] = spotted;
}

/// Hides `unit` from RED.
pub fn hide_from_red(universe: &mut GameUniverse, unit: u16) {
    let unit = universe
        .unit_mut(max_core::unit::UnitId(unit))
        .expect("unit");

    unit.visible_to_team = [false; 5];
    unit.spotted_by_team = [false; 5];
}

/// A fresh blackboard of RED with the driver's own generator.
pub fn blackboard(seed: u64) -> AiBlackboard {
    AiBlackboard::new(
        TeamId::RED,
        DriverRng::from_seed(seed),
        DEFAULT_HISTORY_WINDOW_TICKS,
    )
}

/// Adopts `view` as the next observation (`seq` = the next state version).
pub fn observe(blackboard: &mut AiBlackboard, view: &PlayerView) {
    let seq = blackboard.seq() + 1;

    blackboard.observe(view.clone(), false, 0, seq);
}

/// The owner-decided enable settings: `"strategy":"auto"` turns the layer on with the
/// defaults (n = 10, X = 2, cooldown 10, window 10…40).
pub fn auto_settings() -> StrategySettings {
    StrategySettings::from_settings("{\"strategy\":\"auto\"}")
}
