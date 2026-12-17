//! Unit tests of the goal → profile tables (phase 2).
//!
//! They pin the qualitative table of `docs/ai/ai-goal-weight-architecture.md` §3: the
//! `Duration` goal selects the war weights and the combat postures, the `Score` goal the
//! growth weights and the defensive/economic postures; the difficulty gates zero the
//! bias of postures the oracle does not offer.

use max_core::enums::{Opponent, VictoryType};

use super::{Goal, GoalProfile, NeedWeights};
use crate::strategy::{Strategy, PRESSURE_CAP};

/// The `Duration` goal: a high attack, a high utilization, a low score need, and the
/// combat postures biased up.
#[test]
fn duration_selects_the_war_weights_and_the_combat_biases() {
    let goal = Goal::from_parts(VictoryType::Duration, 50);
    let profile = GoalProfile::for_goal(goal, Opponent::Average);

    assert_eq!(profile.goal, goal);
    assert_eq!(
        profile.base,
        NeedWeights {
            economy: 5,
            attack: 9,
            defense: 7,
            scouting: 4,
            utilization: 8,
            integrity: 5,
            score: 2,
        }
    );
    assert_eq!(profile.base.attack, 9, "attack is the top Duration need");

    for strategy in [
        Strategy::Missiles,
        Strategy::Air,
        Strategy::TankHorde,
        Strategy::FastAttack,
    ] {
        assert!(
            profile.strategy_bias[strategy.index()] > 0,
            "the combat posture {strategy} is biased up"
        );
    }

    assert_eq!(profile.strategy_bias[Strategy::TankHorde.index()], 4);
    assert_eq!(profile.strategy_bias[Strategy::FastAttack.index()], 3);
    assert_eq!(profile.strategy_bias[Strategy::Missiles.index()], 2);
    assert_eq!(profile.strategy_bias[Strategy::Air.index()], 2);

    for strategy in [
        Strategy::Random,
        Strategy::Defensive,
        Strategy::Sea,
        Strategy::ScoutHorde,
        Strategy::CombinedArms,
        Strategy::Espionage,
    ] {
        assert_eq!(
            profile.strategy_bias[strategy.index()],
            0,
            "the non-combat posture {strategy} stays neutral for Duration"
        );
    }

    assert!(profile
        .strategy_bias
        .iter()
        .all(|bias| bias.abs() <= PRESSURE_CAP));
}

/// The `Score` goal: `score` is the top need, the economy high and the attack low; the
/// defensive/economic postures are biased up and ScoutHorde down.
#[test]
fn score_selects_the_growth_weights_and_the_defensive_biases() {
    let goal = Goal::from_parts(VictoryType::Score, 400);
    let profile = GoalProfile::for_goal(goal, Opponent::Average);

    assert_eq!(profile.goal, goal);
    assert_eq!(
        profile.base,
        NeedWeights {
            economy: 9,
            attack: 2,
            defense: 6,
            scouting: 4,
            utilization: 8,
            integrity: 5,
            score: 10,
        }
    );
    assert_eq!(profile.base.score, 10, "score is the top Score need");

    assert_eq!(profile.strategy_bias[Strategy::Defensive.index()], 2);
    assert_eq!(profile.strategy_bias[Strategy::CombinedArms.index()], 2);
    assert_eq!(profile.strategy_bias[Strategy::ScoutHorde.index()], -2);

    for strategy in [
        Strategy::Random,
        Strategy::Missiles,
        Strategy::Air,
        Strategy::Sea,
        Strategy::TankHorde,
        Strategy::FastAttack,
    ] {
        assert_eq!(
            profile.strategy_bias[strategy.index()],
            0,
            "the combat posture {strategy} stays neutral for Score"
        );
    }

    assert_eq!(
        profile.strategy_bias[Strategy::Espionage.index()],
        0,
        "Espionage is gated below Expert"
    );
    assert!(profile
        .strategy_bias
        .iter()
        .all(|bias| bias.abs() <= PRESSURE_CAP));
}

/// The qualitative table: the two goals pull the base weights and the combat/growth
/// postures in opposite directions.
#[test]
fn the_two_goals_pull_in_opposite_directions() {
    let duration = GoalProfile::for_goal(
        Goal::from_parts(VictoryType::Duration, 50),
        Opponent::Average,
    );
    let score = GoalProfile::for_goal(Goal::from_parts(VictoryType::Score, 400), Opponent::Average);

    assert!(duration.base.attack > score.base.attack);
    assert!(duration.base.defense > score.base.defense);
    assert!(score.base.economy > duration.base.economy);
    assert!(score.base.score > duration.base.score);
    assert_eq!(duration.base.utilization, score.base.utilization);
    assert_eq!(duration.base.scouting, score.base.scouting);
    assert_eq!(duration.base.integrity, score.base.integrity);

    assert!(duration.strategy_bias[Strategy::TankHorde.index()] > 0);
    assert_eq!(score.strategy_bias[Strategy::TankHorde.index()], 0);
    assert!(score.strategy_bias[Strategy::Defensive.index()] > 0);
    assert_eq!(duration.strategy_bias[Strategy::Defensive.index()], 0);
    assert!(score.strategy_bias[Strategy::ScoutHorde.index()] < 0);
    assert_eq!(duration.strategy_bias[Strategy::ScoutHorde.index()], 0);
}

/// The oracle's difficulty gates zero the bias of a posture the table does not offer:
/// Defensive at Apprentice+, ScoutHorde/TankHorde at Average+, Espionage at Expert+.
#[test]
fn the_difficulty_gate_zeroes_unoffered_biases() {
    let duration =
        |opponent| GoalProfile::for_goal(Goal::from_parts(VictoryType::Duration, 50), opponent);
    let score =
        |opponent| GoalProfile::for_goal(Goal::from_parts(VictoryType::Score, 400), opponent);

    assert_eq!(
        duration(Opponent::Clueless).strategy_bias[Strategy::TankHorde.index()],
        0
    );
    assert_eq!(
        duration(Opponent::Apprentice).strategy_bias[Strategy::TankHorde.index()],
        0
    );
    assert_eq!(
        duration(Opponent::Average).strategy_bias[Strategy::TankHorde.index()],
        4
    );
    assert_eq!(
        duration(Opponent::God).strategy_bias[Strategy::TankHorde.index()],
        4
    );

    assert_eq!(
        score(Opponent::Clueless).strategy_bias[Strategy::Defensive.index()],
        0
    );
    assert_eq!(
        score(Opponent::Apprentice).strategy_bias[Strategy::Defensive.index()],
        2
    );
    assert_eq!(
        score(Opponent::Apprentice).strategy_bias[Strategy::ScoutHorde.index()],
        0
    );
    assert_eq!(
        score(Opponent::Average).strategy_bias[Strategy::ScoutHorde.index()],
        -2
    );
    assert_eq!(
        score(Opponent::Average).strategy_bias[Strategy::Espionage.index()],
        0
    );
    assert_eq!(
        score(Opponent::Expert).strategy_bias[Strategy::Espionage.index()],
        2
    );

    // The always-scored postures keep their bias at every difficulty.
    for opponent in [
        Opponent::Clueless,
        Opponent::Apprentice,
        Opponent::Average,
        Opponent::Expert,
        Opponent::Master,
        Opponent::God,
    ] {
        assert_eq!(
            duration(opponent).strategy_bias[Strategy::Missiles.index()],
            2
        );
        assert_eq!(duration(opponent).strategy_bias[Strategy::Air.index()], 2);
        assert_eq!(
            duration(opponent).strategy_bias[Strategy::FastAttack.index()],
            3
        );
        assert_eq!(
            score(opponent).strategy_bias[Strategy::CombinedArms.index()],
            2
        );
    }
}

/// The table lookup is deterministic: the same goal and difficulty give the same profile.
#[test]
fn the_profile_lookup_is_deterministic() {
    let goal = Goal::from_parts(VictoryType::Duration, 50);

    assert_eq!(
        GoalProfile::for_goal(goal, Opponent::Master),
        GoalProfile::for_goal(goal, Opponent::Master)
    );
    assert_eq!(goal.limit, 50);
}
