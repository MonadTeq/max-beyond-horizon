//! Category: ai
//!
//! The goal-weighted strategic choice in the tick path (phase 6 of
//! `docs/ai/ai-goal-weight-architecture.md` §7.1).
//!
//! * the driver tick scores, starts and challenges through the goal-aware entry points,
//!   so `GoalProfile.strategy_bias` reaches the posture selection additively and only
//!   where the difficulty gate offers the posture;
//! * the choice with the bias is deterministic for one match seed through the driver's
//!   own RNG (`driver_seed`, `DriverRng`).

use max_core::enums::{Opponent, VictoryType};
use max_core::observer::events::DEFAULT_HISTORY_WINDOW_TICKS;
use max_core::team::TeamId;

use max_drivers::bt::AiBlackboard;
use max_drivers::strategy::{
    score_strategies, score_strategies_for_goal, starting_strategy, tick, Strategy,
    StrategySettings,
};
use max_drivers::{driver_seed, DriverRng, Goal, GoalProfile, BT_DRIVER_ID, DRIVER_API_VERSION};

use crate::support::{at_turn, auto_settings, blackboard, land_universe, observe, view};

/// The match seed of the scripted runs (the driver RNG is seeded from it).
const MATCH_SEED: u32 = 0x5EED_0A11;

/// The tick scores with the goal profile, and the `MatchStart` baseline follows the
/// goal bias: on one large continent at Average a `Duration` goal lifts `TankHorde`
/// (1 + 4) above the goal-less `CombinedArms` start (3).
#[test]
fn the_tick_path_adds_the_goal_bias_to_the_strategy_scores() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));

    let start = tick(&mut board, &settings).expect("MatchStart runs");

    assert_eq!(
        Goal::of_view(board.view().expect("the observation")),
        Goal::from_parts(VictoryType::Duration, 50),
        "the fixture plays the default Duration goal"
    );
    assert_eq!(
        start.strategy,
        Strategy::TankHorde,
        "the goal bias selects the boosted combat posture at MatchStart"
    );
    assert_eq!(
        starting_strategy(&board, &settings),
        Strategy::CombinedArms,
        "the goal-less baseline contract is unchanged"
    );

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    let decision = tick(&mut board, &settings).expect("the cadence pass runs");
    let goal_less = score_strategies(&board);
    let goal_aware = score_strategies_for_goal(&board, &settings);
    let profile = GoalProfile::for_goal(
        Goal::of_view(board.view().expect("the observation")),
        settings.opponent,
    );

    assert_eq!(
        decision.scores, goal_aware,
        "the tick selects from the goal-aware table"
    );
    assert_ne!(
        decision.scores, goal_less,
        "the goal bias reaches the tick score table"
    );
    assert_eq!(
        profile.strategy_bias[Strategy::TankHorde.index()],
        4,
        "the Duration bias of TankHorde at Average"
    );
    assert_eq!(
        decision.scores.score(Strategy::TankHorde),
        goal_less.score(Strategy::TankHorde).saturating_add(
            u16::try_from(profile.strategy_bias[Strategy::TankHorde.index()]).expect("small bias")
        ),
        "the bias is an additive term"
    );
}

/// The goal bias respects the difficulty gates: at `Clueless` the goal cannot revive
/// TankHorde or Defensive (`ai-goal-weight-architecture.md` §3, `profile.rs`).
#[test]
fn the_goal_bias_does_not_revive_a_difficulty_gated_posture() {
    let mut universe = land_universe();
    let settings = StrategySettings {
        opponent: Opponent::Clueless,
        ..auto_settings()
    };
    let mut board = blackboard(u64::from(MATCH_SEED));

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));

    let profile = GoalProfile::for_goal(
        Goal::of_view(board.view().expect("the observation")),
        settings.opponent,
    );

    assert_eq!(profile.strategy_bias[Strategy::TankHorde.index()], 0);
    assert_eq!(profile.strategy_bias[Strategy::Defensive.index()], 0);

    let start = tick(&mut board, &settings).expect("MatchStart runs");

    assert_eq!(
        start.strategy,
        Strategy::FastAttack,
        "the boosted combat posture that the difficulty still offers"
    );

    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    let decision = tick(&mut board, &settings).expect("the cadence pass runs");

    assert_ne!(
        decision.strategy,
        Strategy::TankHorde,
        "the goal cannot revive a gated posture"
    );
}

/// The same match seed and the same map sequence produce the same goal-biased choices
/// through the driver's own generator, including the weighted roll.
#[test]
fn the_goal_biased_choice_is_deterministic_for_one_driver_seed() {
    let first = biased_run(MATCH_SEED);
    let second = biased_run(MATCH_SEED);

    assert_eq!(
        first.len(),
        4,
        "MatchStart + the three cadence passes must run"
    );
    assert_eq!(
        first, second,
        "gate: the goal-biased strategic choice must replay exactly"
    );
}

/// The decisions of the goal-biased scripted run: strategy, turn, trigger and scores.
fn biased_run(match_seed: u32) -> Vec<String> {
    let mut universe = land_universe();
    let settings =
        StrategySettings::from_settings("{\"strategic\":{\"enabled\":true,\"allow_roll\":true}}");
    let seed = driver_seed(match_seed, BT_DRIVER_ID, TeamId::RED, DRIVER_API_VERSION);
    let mut board = AiBlackboard::new(
        TeamId::RED,
        DriverRng::from_seed(seed),
        DEFAULT_HISTORY_WINDOW_TICKS,
    );
    let mut log = Vec::new();

    for turn in [1, 10, 20, 30] {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));

        if let Some(decision) = tick(&mut board, &settings) {
            log.push(format!(
                "{:?}|{}|{:?}|{:?}",
                decision.strategy, decision.turn, decision.trigger, decision.scores
            ));
        }
    }

    log
}
