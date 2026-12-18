//! The goal layer's value types (`docs/ai/ai-goal-weight-architecture.md` §2).
//!
//! The goal, the goal-selected base-weight profile, the event-mutated weight block,
//! the need/threat task records and the per-tick decision anchor. The goal-to-profile
//! tables live in [`super::profile`]; every weight is an integer, so the layer stays
//! deterministic and outside the snapshot and the CRC (N2, §8).

use max_core::enums::VictoryType;
use max_core::geo::Point;
use max_core::observer::AiVisibleEventKind;

use crate::conjuncture::ThreatType;
use crate::strategy::Strategy;

/// The driver's reading of the match victory type
/// (`max_core::enums::VictoryType`).
///
/// `Duration` (0) — the match ends at `limit` turns; the winner is the last
/// survivor or the higher score at the limit. `Score` (1) — the first team whose
/// team points reach `limit` wins; points are the colonists/ecospheres the team
/// grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    /// The match victory type.
    pub victory: VictoryType,
    /// Turns (`Duration`) or points (`Score`).
    pub limit: i32,
}

impl Goal {
    /// Builds the goal from its parts.
    pub const fn from_parts(victory: VictoryType, limit: i32) -> Self {
        Self { victory, limit }
    }
}

/// The base weights the goal selects — the starting point, not the end state.
///
/// `base` seeds the task arbiter; `strategy_bias` is added to the posture scorer
/// before the strategy selection. Both are data tables filled by
/// [`GoalProfile::for_goal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoalProfile {
    /// The goal the profile was selected for.
    pub goal: Goal,
    /// The base weight of every need.
    pub base: NeedWeights,
    /// Added to the posture scores per strategy (index = `Strategy::index()`).
    pub strategy_bias: [i32; Strategy::COUNT],
}

/// The seven tasks the arbiter ranks. Declaration order is the tie-break order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NeedKind {
    /// Build/produce/mine/power — the economy group.
    Economy,
    /// Engage/kill — the attack group.
    Attack,
    /// Reserve/turrets/home protection — the defense group.
    Defense,
    /// Reconnaissance, fog search, survey — geography-aware.
    Scouting,
    /// Spend stored material (anti-stagnation).
    Utilization,
    /// Repair, connect, accelerate, clear rubble (the integrity audit).
    Integrity,
    /// Grow colonists/ecospheres toward the `Score` limit.
    Score,
}

impl NeedKind {
    /// Number of needs.
    pub const COUNT: usize = 7;

    /// The fixed declaration order (the tie-break order).
    pub const ALL: [NeedKind; Self::COUNT] = [
        NeedKind::Economy,
        NeedKind::Attack,
        NeedKind::Defense,
        NeedKind::Scouting,
        NeedKind::Utilization,
        NeedKind::Integrity,
        NeedKind::Score,
    ];

    /// The index of the need in [`Self::ALL`] (the weight and score slot).
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The need's report/log name (the oracle vocabulary).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Economy => "Economy",
            Self::Attack => "Attack",
            Self::Defense => "Defense",
            Self::Scouting => "Scouting",
            Self::Utilization => "Utilization",
            Self::Integrity => "Integrity",
            Self::Score => "Score",
        }
    }
}

/// The mutable integer weight of every need.
///
/// Signs live in the urgency term; the weights themselves are non-negative
/// coefficients. `i32` throughout — the same no-floats rule as
/// [`crate::bt::blackboard::ValueWeights`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeedWeights {
    /// Weight of the economy need.
    pub economy: i32,
    /// Weight of the attack need.
    pub attack: i32,
    /// Weight of the defense need.
    pub defense: i32,
    /// Weight of the scouting need.
    pub scouting: i32,
    /// Weight of the utilization need.
    pub utilization: i32,
    /// Weight of the integrity need.
    pub integrity: i32,
    /// Weight of the score need.
    pub score: i32,
}

impl NeedWeights {
    /// The weight of `kind`.
    pub const fn weight(&self, kind: NeedKind) -> i32 {
        match kind {
            NeedKind::Economy => self.economy,
            NeedKind::Attack => self.attack,
            NeedKind::Defense => self.defense,
            NeedKind::Scouting => self.scouting,
            NeedKind::Utilization => self.utilization,
            NeedKind::Integrity => self.integrity,
            NeedKind::Score => self.score,
        }
    }

    /// Writes the weight of `kind`.
    pub const fn set(&mut self, kind: NeedKind, weight: i32) {
        match kind {
            NeedKind::Economy => self.economy = weight,
            NeedKind::Attack => self.attack = weight,
            NeedKind::Defense => self.defense = weight,
            NeedKind::Scouting => self.scouting = weight,
            NeedKind::Utilization => self.utilization = weight,
            NeedKind::Integrity => self.integrity = weight,
            NeedKind::Score => self.score = weight,
        }
    }
}

/// The event-mutated weights on the blackboard.
///
/// `current` is a fold over `(base, event sequence, turn)`; `base` is the
/// immutable anchor a resync recomputes from. The fold itself lands in a later
/// phase; this phase only owns the state block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeightState {
    /// The goal-selected base weights (the resync recompute anchor).
    pub base: NeedWeights,
    /// The current (mutated) weights the arbiter reads.
    pub current: NeedWeights,
    /// Events folded into `current` (the determinism anchor).
    pub serial: u64,
    /// The turn of the last integrity/material audit (observability only).
    pub last_audit_turn: i32,
}

/// Why a task is being considered — the explainability anchor (log/HUD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskReason {
    /// The goal's base weight alone (no event raised it).
    Goal,
    /// An event raised or re-weighted the task.
    Event {
        /// The event kind that raised the task.
        kind: AiVisibleEventKind,
    },
    /// The periodic integrity/material audit raised it.
    Audit,
    /// A threat anchor (a spotted enemy / a mine) raised attack or defense.
    Threat {
        /// The cell of the threat anchor.
        cell: Point,
        /// The defense threat type of the anchor; for `Defense` the dominant
        /// per-type weight of the conjuncture (`defense-conjuncture-strategy.md`
        /// §8.1).
        threat_type: ThreatType,
    },
}

/// A need — the slow intents the goal and the events weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedTask {
    /// The need the task serves.
    pub kind: NeedKind,
    /// The event-mutated weight (`NeedWeights` slot).
    pub weight: i32,
    /// The per-turn urgency from the value-function features.
    pub score: i32,
    /// Why the task is being considered.
    pub reason: TaskReason,
}

/// A threat — a spotted/mine/attacked signal.
///
/// It is a task of kind `Attack` or `Defense` whose `score` is the threat
/// pressure and whose `weight` is the threat's own ring weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreatTask {
    /// The threat signal.
    pub kind: ThreatKind,
    /// The threat's own ring weight.
    pub weight: i32,
    /// The threat pressure.
    pub score: i32,
    /// The cell of the threat anchor.
    pub cell: Point,
}

/// The threat signal vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreatKind {
    /// An enemy unit became visible.
    EnemySpotted,
    /// An enemy unit left the visibility.
    EnemyLost,
    /// An own unit was attacked.
    UnitAttacked,
    /// An own unit was destroyed.
    UnitDestroyed,
    /// A minefield was spotted.
    MinefieldSpotted,
    /// An attack aggregate was raised.
    AttackAggregate,
}

/// The ranked task candidates of one tick (the arbiter's input).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeedScores {
    /// `scores[i]` = `weight(kind) + urgency(kind)` for the i-th `NeedKind`.
    pub scores: [i32; NeedKind::COUNT],
}

impl NeedScores {
    /// The score of `kind` (`weight + urgency`).
    pub const fn score(&self, kind: NeedKind) -> i32 {
        self.scores[kind.index()]
    }

    /// Writes the score of `kind`.
    pub const fn set(&mut self, kind: NeedKind, score: i32) {
        self.scores[kind.index()] = score;
    }
}

/// What the arbiter chose — the determinism anchor and the HUD/report record,
/// the `StrategyDecision` analog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDecision {
    /// The scores the choice was made from.
    pub scores: NeedScores,
    /// The chosen need.
    pub task: NeedKind,
    /// Why the task was chosen.
    pub reason: TaskReason,
    /// The view's turn counter at the arbitration.
    pub turn: i32,
    /// The blackboard's state version at the arbitration.
    pub seq: u64,
    /// The journal serial consumed by the arbitration.
    pub journal_seq: u64,
}
