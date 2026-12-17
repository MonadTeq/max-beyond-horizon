//! The goal → profile tables (`docs/ai/ai-goal-weight-architecture.md` §3).
//!
//! `GoalProfile::for_goal` is a pure data lookup — the `StrategyProfile::for_strategy`
//! analog. The base weights are the owner's starting point; the strategy bias is a
//! signed, capped additive term that the strategic layer adds before its hysteresis.
//! Both are initial driver data to be measured by the training harness: the sign and
//! the scale are not canon (`ai-goal-weight-architecture.md` §3, §10 item 1).
//!
//! The strategy bias respects the oracle's difficulty gates: a posture the difficulty
//! table does not offer (Defensive below Apprentice, ScoutHorde/TankHorde below Average,
//! Espionage below Expert) receives no goal bias, so the goal cannot revive it
//! (`strategies-oracle.md` §2 item 5, `rules.rs`).

use max_core::enums::{Opponent, VictoryType};
use max_core::observer::PlayerView;

use crate::strategy::Strategy;

use super::types::{Goal, GoalProfile, NeedWeights};

/// The base weights of the `Duration` goal: the war economy.
///
/// The values follow the qualitative table of the architecture (§3): a high attack,
/// a high material utilization, a medium-high defense and a low score need.
const DURATION_BASE: NeedWeights = NeedWeights {
    economy: 5,
    attack: 9,
    defense: 7,
    scouting: 4,
    utilization: 8,
    integrity: 5,
    score: 2,
};

/// The base weights of the `Score` goal: grow ecospheres and colonists to the point limit.
///
/// The winning resource is `score`; the economy and the material utilization feed the
/// growth, the attack need is low (`ai-goal-weight-architecture.md` §3).
const SCORE_BASE: NeedWeights = NeedWeights {
    economy: 9,
    attack: 2,
    defense: 6,
    scouting: 4,
    utilization: 8,
    integrity: 5,
    score: 10,
};

/// The strategy bias of the `Duration` goal — the combat postures.
///
/// Index = [`Strategy::index`]. TankHorde, FastAttack, Missiles and Air are the oracle's
/// destructive postures (`strategies-oracle.md` §3.4–§3.6); the growth postures stay
/// neutral.
const DURATION_BIAS: [i32; Strategy::COUNT] = [
    0, // Random — never a played posture
    0, // Defensive
    2, // Missiles
    2, // Air
    0, // Sea
    0, // ScoutHorde
    4, // TankHorde
    3, // FastAttack
    0, // CombinedArms
    0, // Espionage
];

/// The strategy bias of the `Score` goal — the defensive/economic postures.
///
/// The turtle and the balanced posture protect the growth; Espionage disrupts the
/// opponent; ScoutHorde is down-weighted because a scattered scout mass does not grow
/// the population (`ai-goal-weight-architecture.md` §3).
const SCORE_BIAS: [i32; Strategy::COUNT] = [
    0,  // Random — never a played posture
    2,  // Defensive
    0,  // Missiles
    0,  // Air
    0,  // Sea
    -2, // ScoutHorde
    0,  // TankHorde
    0,  // FastAttack
    2,  // CombinedArms
    2,  // Espionage
];

impl Goal {
    /// The goal the current observation declares (`view.phase.victory_type` and
    /// `view.phase.victory_limit`).
    pub fn of_view(view: &PlayerView) -> Self {
        Self {
            victory: view.phase.victory_type,
            limit: view.phase.victory_limit,
        }
    }
}

impl GoalProfile {
    /// The profile of `goal` at the match difficulty `opponent`.
    ///
    /// The base weights depend only on the victory type. The strategy bias is zeroed for
    /// every posture the oracle's difficulty gate does not offer, so the goal bias never
    /// revives a posture the difficulty table excludes.
    pub fn for_goal(goal: Goal, opponent: Opponent) -> Self {
        let (base, bias) = match goal.victory {
            VictoryType::Duration => (DURATION_BASE, DURATION_BIAS),
            VictoryType::Score => (SCORE_BASE, SCORE_BIAS),
        };
        let mut strategy_bias = bias;

        for strategy in Strategy::ALL {
            if !offered_by_difficulty(strategy, opponent) {
                strategy_bias[strategy.index()] = 0;
            }
        }

        Self {
            goal,
            base,
            strategy_bias,
        }
    }
}

/// Whether the oracle's difficulty gate offers `strategy` at `opponent`.
///
/// The gates are the score-table gates of `aiplayer.cpp:3765-3880` (see
/// `docs/ai/strategies-oracle.md` §2 item 5): `Defensive` at Apprentice+, `ScoutHorde`
/// and `TankHorde` at Average+, `Espionage` at Expert+. The other postures are always
/// scored; `Random` is never a played posture.
fn offered_by_difficulty(strategy: Strategy, opponent: Opponent) -> bool {
    let level = u8::from(opponent);

    match strategy {
        Strategy::Random => false,
        Strategy::Defensive => level >= u8::from(Opponent::Apprentice),
        Strategy::ScoutHorde | Strategy::TankHorde => level >= u8::from(Opponent::Average),
        Strategy::Espionage => level >= u8::from(Opponent::Expert),
        Strategy::Missiles
        | Strategy::Air
        | Strategy::Sea
        | Strategy::FastAttack
        | Strategy::CombinedArms => true,
    }
}
