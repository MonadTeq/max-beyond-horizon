//! Category: ai
//!
//! Map-aware strategy selection (`docs/ai/map-aware-strategy.md` §3).
//!
//! The tests pin the §3.2 signal → strategy rules over the real projection path:
//!
//! * water-dominated map → `Sea` wins and is not gated (rules 1–2, `PR-A-007`);
//! * waterless map with isolated land → `Sea` is gated to zero (rule 1);
//! * many small continents → `Air` gains the refinement (rule 4);
//! * one huge continent → `TankHorde`/`FastAttack`/`CombinedArms` gain (rules 5, 8);
//! * the same seed + the same surface → the same choice (`PR-A-014`);
//! * the map signals are a function of `ViewMap.surface`, never of `GameState`
//!   (`PR-A-013`).

use max_core::enums::Surface;
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
use max_core::team::TeamId;
use max_core::universe::GameUniverse;
use max_core::UnitType;

use max_drivers::bt::AiBlackboard;
use max_drivers::strategy::{
    evaluate_strategy, score_strategies, tick, Geography, Strategy, StrategyScores,
    StrategySettings,
};

use crate::support::{
    at_turn, blackboard, islands_universe, land_universe, observe, spawn, universe_with_surface,
    view,
};

/// One 8×8 land island at each origin, the rest of the map `Surface::NONE`.
///
/// The same isolated land as [`islands_universe`] but with a zero water share: the map
/// separates the masses without a single `WATER`/`COAST` bit, which is exactly the rule 1
/// case (the oracle's `2 × isolated` would still fire here).
fn dry_land_universe(origins: &[(i16, i16)]) -> GameUniverse {
    let mut tiles = [Surface::NONE; MAP_TILES];

    for &(origin_x, origin_y) in origins {
        for x in origin_x..(origin_x + 8) {
            for y in origin_y..(origin_y + 8) {
                tiles[(y * MAP_WIDTH + x) as usize] = Surface::LAND;
            }
        }
    }

    universe_with_surface(tiles)
}

/// The observed map signals, the scores and the deciding blackboard at `turn`.
fn observe_at(
    universe: &mut GameUniverse,
    turn: i32,
    seed: u64,
) -> (Geography, StrategyScores, AiBlackboard) {
    let mut board = blackboard(seed);

    at_turn(universe, turn);
    observe(&mut board, &view(universe));

    let geography = Geography::from_view(Some(&view(universe)));
    let scores = score_strategies(&board);

    (geography, scores, board)
}

/// Rules 1–2: a water-dominated map keeps `Sea` alive and the water bonus makes it win.
#[test]
fn a_water_dominated_map_selects_sea() {
    let mut universe = islands_universe();
    let (geography, scores, board) = observe_at(&mut universe, 5, 7);

    assert_eq!(
        geography.water_per_mille(),
        989,
        "the islands map is 98.9% water"
    );
    assert_eq!(geography.viable_count(), 2);
    assert_eq!(geography.average_continent_size(), 64);
    assert_eq!(geography.max_continent_size(), 64);

    assert_eq!(
        scores.score(Strategy::Sea),
        8,
        "2 × isolated (4) + the rule 2 water bonus (4)"
    );
    assert_eq!(scores.score(Strategy::Air), 5, "2 × close (4) + rule 4 (1)");
    assert!(
        scores.score(Strategy::Sea) > scores.score(Strategy::Air),
        "a wet map lifts Sea above the air posture"
    );
    assert_eq!(evaluate_strategy(&board), Strategy::Sea);
}

/// Rule 1: without water `Sea` is gated to zero even when the land is isolated.
#[test]
fn a_waterless_map_gates_sea_to_zero() {
    let mut universe = dry_land_universe(&[(6, 6), (70, 70)]);
    let (geography, scores, board) = observe_at(&mut universe, 5, 11);

    assert_eq!(
        geography.water_per_mille(),
        0,
        "no WATER/COAST bit anywhere"
    );
    assert_eq!(
        geography.isolated_count(),
        2,
        "the oracle's 2 × isolated would still fire"
    );

    assert_eq!(
        scores.score(Strategy::Sea),
        0,
        "rule 1 blocks Sea on a waterless map"
    );
    assert!(
        scores.score(Strategy::Air) > 0,
        "the air posture keeps its rule 4 refinement"
    );
    assert_eq!(evaluate_strategy(&board), Strategy::Air);
}

/// Rule 4: many small continents make `Air` the strongest posture.
#[test]
fn many_small_continents_favour_air() {
    let mut universe = dry_land_universe(&[(6, 6), (40, 40), (70, 6), (6, 70)]);
    let (geography, scores, board) = observe_at(&mut universe, 5, 13);

    assert_eq!(geography.viable_count(), 4);
    assert_eq!(geography.average_continent_size(), 64);
    assert_eq!(geography.max_continent_size(), 64);

    assert_eq!(scores.score(Strategy::Air), 9, "2 × close (8) + rule 4 (1)");
    assert_eq!(scores.score(Strategy::Sea), 0, "still no water");
    assert_eq!(evaluate_strategy(&board), Strategy::Air);
}

/// Rules 5 and 8: one huge continent favours the land postures.
#[test]
fn one_huge_continent_favours_the_land_postures() {
    let mut universe = land_universe();
    let (geography, scores, board) = observe_at(&mut universe, 5, 17);

    assert_eq!(geography.viable_count(), 1);
    assert_eq!(
        geography.max_continent_size(),
        u32::try_from(MAP_TILES).expect("the map fits u32")
    );

    assert_eq!(
        scores.score(Strategy::TankHorde),
        5,
        "rule 5 sets 4, rule 8 adds 1"
    );
    assert_eq!(
        scores.score(Strategy::FastAttack),
        2,
        "count − close (1) + rule 8 (1)"
    );
    assert_eq!(
        scores.score(Strategy::CombinedArms),
        3,
        "2 × (count − close) (2) + rule 8 (1)"
    );
    assert!(
        scores.score(Strategy::TankHorde) > scores.score(Strategy::CombinedArms),
        "the huge single land mass lifts the armor horde"
    );
    assert_eq!(evaluate_strategy(&board), Strategy::TankHorde);
}

/// `PR-A-007`: where the single-large-continent rule does not fire, the raw CG-4
/// own-composition proxy still feeds `TankHorde`.
#[test]
fn the_own_armor_proxy_survives_where_the_single_large_rule_does_not() {
    let mut universe = islands_universe();

    spawn(&mut universe, UnitType::Tank, TeamId::RED, Point::new(8, 8));
    spawn(&mut universe, UnitType::Tank, TeamId::RED, Point::new(9, 8));

    let mut board = blackboard(19);

    at_turn(&mut universe, 5);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(
        scores.score(Strategy::TankHorde),
        2,
        "two islands are not one large continent: the own-armor proxy is the score"
    );
}

/// `PR-A-014`: the same seed and the same map give the same choice sequence.
#[test]
fn the_same_seed_and_map_give_the_same_choice() {
    let first = choice_sequence(0x5EED_0A11);
    let second = choice_sequence(0x5EED_0A11);

    assert_eq!(first, second, "the map-aware choice must replay exactly");
    assert_eq!(first.len(), 4, "MatchStart + the three cadence passes");
    assert!(
        first.iter().all(|choice| *choice != Strategy::Random),
        "a scored/rolled choice is never the unresolved Random"
    );
}

/// `PR-A-013`: the map signals are a function of the surface, not of the game state.
#[test]
fn the_map_signals_come_from_the_surface_not_the_game_state() {
    let mut plain = islands_universe();
    let mut busy = islands_universe();

    spawn(&mut busy, UnitType::Tank, TeamId::RED, Point::new(8, 8));
    spawn(
        &mut busy,
        UnitType::Constructor,
        TeamId::GREEN,
        Point::new(72, 72),
    );
    at_turn(&mut plain, 1);
    at_turn(&mut busy, 7);

    let a = Geography::from_view(Some(&view(&plain)));
    let b = Geography::from_view(Some(&view(&busy)));

    assert_eq!(
        a, b,
        "two different GameStates on one surface must project one geography"
    );
    assert_eq!(a.water_per_mille(), 989);
}

/// The chosen strategies of the scripted two-island run: `MatchStart` + the cadence.
fn choice_sequence(seed: u64) -> Vec<Strategy> {
    let mut universe = islands_universe();
    let settings =
        StrategySettings::from_settings("{\"strategic\":{\"enabled\":true,\"allow_roll\":true}}");
    let mut board = blackboard(seed);
    let mut choices = Vec::new();

    for turn in [1, 10, 20, 30] {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));

        if let Some(decision) = tick(&mut board, &settings) {
            choices.push(decision.strategy);
        }
    }

    choices
}
