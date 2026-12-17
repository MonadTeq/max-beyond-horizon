//! The difficulty → strategy gate of the strategic layer (`CG-4`).
//!
//! The oracle gates the score table by the match difficulty (`opponent_class`,
//! `aiplayer.cpp:3765-3880`): below `Average` there is no TankHorde at all, `Expert+`
//! scores Espionage, `Master/God` double ScoutHorde, and the single viable continent
//! forces TankHorde to `1/6/12/24`. These tests build the public `PlayerView` of a real
//! `GameUniverse` and pin the resulting table and the `MatchStart` strategy.
//!
//! Source: `docs/analysis/bt-tree-difficulty-strategy-oracle.md` §1.

use max_core::enums::{GameStateType, Opponent, PlayMode, Surface, VictoryType};
use max_core::geo::MAP_TILES;
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::bt::AiBlackboard;
use max_drivers::strategy::{
    score_strategies_for_goal, score_strategies_with, score_strategies_with_profile,
    starting_strategy, starting_strategy_for_surface, Strategy, StrategySettings,
};
use max_drivers::{DriverRng, Goal, GoalProfile};

/// One landmass (the whole map) — the oracle's `continent_score == 1` force.
fn one_continent_world() -> GameUniverse {
    universe_with(SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]))
}

/// Four separate landmasses split by three water columns — the multi-continent gate
/// for Espionage and the Master/God ScoutHorde multipliers.
fn four_continent_world() -> GameUniverse {
    let mut tiles = [Surface::LAND; MAP_TILES];
    let width = max_core::MAP_WIDTH as usize;

    for y in 0..max_core::MAP_HEIGHT as usize {
        for x in [28, 56, 84] {
            tiles[y * width + x] = Surface::WATER;
        }
    }

    universe_with(SurfaceMap::from_tiles(tiles))
}

fn universe_with(surfaces: SurfaceMap) -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(surfaces, ResourceMap::new()),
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

    universe
}

/// The blackboard of RED over the public view of `universe`.
fn blackboard(universe: &GameUniverse) -> AiBlackboard {
    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("the public view of RED");
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(0x5EED), 16);

    blackboard.observe(view, false, 0, 1);

    blackboard
}

fn settings(opponent: Opponent) -> StrategySettings {
    StrategySettings {
        opponent,
        ..StrategySettings::default()
    }
}

/// The single viable continent forces TankHorde at `1/6/12/24` for
/// Average/Expert/Master/God — and never below Average (`aiplayer.cpp:3765-3804`).
#[test]
fn the_single_continent_force_follows_the_difficulty() {
    let universe = one_continent_world();
    let board = blackboard(&universe);

    let cases = [
        (Opponent::Clueless, 0),
        (Opponent::Apprentice, 0),
        (Opponent::Average, 1),
        (Opponent::Expert, 6),
        (Opponent::Master, 12),
        (Opponent::God, 24),
    ];

    for (opponent, expected) in cases {
        let scores = score_strategies_with(&board, &settings(opponent));

        assert_eq!(
            scores.score(Strategy::TankHorde),
            expected,
            "TankHorde force at {opponent:?}"
        );
    }
}

/// G3: the pre-match starting posture computed from the planet surface (used to force
/// the driver slot's `RollTeamMissionSupplies` loadout) is identical to the driver's
/// own `MatchStart` decision on the public view of the same map.
#[test]
fn the_surface_start_matches_the_view_start() {
    for universe in [one_continent_world(), four_continent_world()] {
        let board = blackboard(&universe);

        for opponent in [
            Opponent::Clueless,
            Opponent::Apprentice,
            Opponent::Average,
            Opponent::Expert,
            Opponent::Master,
            Opponent::God,
        ] {
            let settings = settings(opponent);
            let from_view = starting_strategy(&board, &settings);
            let from_surface =
                starting_strategy_for_surface(&universe.snapshot().map().surface, &settings);

            assert_eq!(
                from_surface, from_view,
                "the surface and view starts must agree at {opponent:?}"
            );
        }
    }
}

/// The `MatchStart` strategy is the difficulty-gated analysis: on one continent the
/// forced TankHorde wins from Expert on, while Average still selects the stronger
/// CombinedArms score.
#[test]
fn the_starting_strategy_is_a_function_of_the_difficulty() {
    let universe = one_continent_world();
    let board = blackboard(&universe);

    assert_eq!(
        starting_strategy(&board, &settings(Opponent::Clueless)),
        Strategy::CombinedArms
    );
    assert_eq!(
        starting_strategy(&board, &settings(Opponent::Apprentice)),
        Strategy::CombinedArms
    );
    assert_eq!(
        starting_strategy(&board, &settings(Opponent::Average)),
        Strategy::CombinedArms,
        "the forced score 1 does not beat CombinedArms 3"
    );
    assert_eq!(
        starting_strategy(&board, &settings(Opponent::Expert)),
        Strategy::TankHorde
    );
    assert_eq!(
        starting_strategy(&board, &settings(Opponent::Master)),
        Strategy::TankHorde
    );
    assert_eq!(
        starting_strategy(&board, &settings(Opponent::God)),
        Strategy::TankHorde
    );
}

/// The goal is read from the observation: the victory type plus the limit
/// (`ai-goal-weight-architecture.md` §2.1).
#[test]
fn the_goal_reads_the_victory_type_and_the_limit() {
    let mut universe = one_continent_world();

    for (victory, limit) in [(VictoryType::Duration, 50), (VictoryType::Score, 400)] {
        universe.set_victory_type(victory);
        universe.set_victory_limit(limit);

        let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
            .expect("the public view of RED");

        assert_eq!(Goal::of_view(&view), Goal::from_parts(victory, limit));
    }
}

/// The lazy goal profile is exactly the explicit one, and the goal-less table keeps its
/// value: the phase-2 hook is additive and opt-in (`ai-goal-weight-architecture.md` §3).
#[test]
fn the_lazy_goal_profile_matches_the_explicit_profile() {
    let universe = one_continent_world();
    let board = blackboard(&universe);
    let settings = settings(Opponent::Expert);
    let view = board.view().expect("the blackboard has a view");
    let profile = GoalProfile::for_goal(Goal::of_view(view), settings.opponent);
    let lazy = score_strategies_for_goal(&board, &settings);
    let explicit = score_strategies_with_profile(&board, &settings, &profile);
    let base = score_strategies_with(&board, &settings);
    let bias = profile.strategy_bias[Strategy::TankHorde.index()];

    assert_eq!(lazy, explicit, "lazy and explicit selection agree");
    assert_eq!(
        lazy.score(Strategy::TankHorde),
        base.score(Strategy::TankHorde) + u16::try_from(bias).expect("the bias is small"),
        "the goal bias is added to the goal-less table"
    );
}

/// `Defensive` appears at Apprentice+, `Espionage` at Expert+, `ScoutHorde` doubles on
/// Master and again on God (`aiplayer.cpp:3847-3874`).
#[test]
fn the_difficulty_gates_match_the_oracle_table() {
    let universe = four_continent_world();
    let board = blackboard(&universe);

    let clueless = score_strategies_with(&board, &settings(Opponent::Clueless));
    assert_eq!(clueless.score(Strategy::Defensive), 0);
    assert_eq!(clueless.score(Strategy::ScoutHorde), 0);
    assert_eq!(clueless.score(Strategy::Espionage), 0);

    let apprentice = score_strategies_with(&board, &settings(Opponent::Apprentice));
    assert!(apprentice.score(Strategy::Defensive) > 0);
    assert_eq!(apprentice.score(Strategy::Espionage), 0);

    let average = score_strategies_with(&board, &settings(Opponent::Average));
    assert!(average.score(Strategy::ScoutHorde) > 0);
    assert_eq!(average.score(Strategy::Espionage), 0);

    let expert = score_strategies_with(&board, &settings(Opponent::Expert));
    assert!(expert.score(Strategy::Espionage) > 0);

    let master = score_strategies_with(&board, &settings(Opponent::Master));
    let god = score_strategies_with(&board, &settings(Opponent::God));

    assert_eq!(
        master.score(Strategy::ScoutHorde),
        average.score(Strategy::ScoutHorde) * 2,
        "Master doubles ScoutHorde"
    );
    assert_eq!(
        god.score(Strategy::ScoutHorde),
        master.score(Strategy::ScoutHorde) * 2,
        "God doubles it again"
    );
}
