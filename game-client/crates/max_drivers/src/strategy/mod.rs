//! The **strategic layer** of the driver AI (`docs/ai/strategic-layer-design.md`,
//! variant A, owner decision 2026-12-06).
//!
//! The layer restores, on the driver side, the oracle's middle stage — *score the
//! strategies against the world, pick one, hand the parameters to the executors*
//! (`AiPlayer::SelectStrategy`, `aiplayer.cpp:3719-4089`) — without touching the built-in
//! AI (N1) and without leaving the observation (N5/N12):
//!
//! ```text
//!   score_strategies(&AiBlackboard) -> StrategyScores        (pure)
//!   select_strategy / roll_strategy                          (pure / driver RNG)
//!   apply_directive(&mut AiBlackboard, Strategy)             (the only mutation)
//!   blackboard.current_strategy -> training_tree_for(profile) (the trees' read path)
//! ```
//!
//! # The contract (D3)
//!
//! * [`score_strategies`], [`select_strategy`], [`evaluate_strategy`] and
//!   [`starting_strategy`] take `&AiBlackboard` and are **pure**: no mutation, no I/O,
//!   no RNG. The blackboard's generator is reachable only through `rng_mut()`
//!   (`bt/blackboard.rs`), so a shared borrow cannot consume it — purity is a compile
//!   property, not a convention.
//! * [`roll_strategy`] is the oracle's weighted roll (`aiplayer.cpp:3943-3953`) and is
//!   deliberately outside the pure functions: it consumes the driver's own generator,
//!   seeded from `match_seed` (`§4.6.6`).
//! * [`apply_directive`] is the layer's **only** mutation of the blackboard. It writes
//!   `current_strategy` and `last_evaluation` in one place and emits the canonical HUD
//!   log lines.
//!
//! # Fair Play and determinism
//!
//! The layer reads only owned DTOs (`PlayerView(FogOfWar)`, the `AiVisibleEvent` journal,
//! the blackboard's own census and memory) — it cannot name a `GameState`
//! (`strategic-layer-design.md` §5). It emits no `Command`: it changes *which* strategy
//! data the trees use, and the trees' commands are the already-deterministic input. A
//! match with the layer replays from its recorded commands; the driver state, the
//! directive included, is outside the snapshot (N2, §6).
//!
//! # Extension point (D8, C0 — later)
//!
//! [`StrategyEngine`] is the future scripting boundary: strategy rules, thresholds and
//! the trigger table can move behind it, while the blackboard, the journal, the tree
//! engine, the command assembly and the RNG stay Rust (the host). No runtime, no FFI and
//! no dependency is introduced now.

mod cooldown;
mod geography;
mod rules;
mod triggers;
mod types;
mod units;

pub use cooldown::SwitchCooldown;
pub use geography::{ContinentShape, Geography, DEFAULT_PROXIMITY_RANGE, VIABLE_SITE_SIDE};
pub use rules::{
    apply_directive, evaluate_strategy, evaluate_strategy_for_goal, evaluate_strategy_with,
    roll_strategy, score_geography, score_geography_with_profile, score_strategies,
    score_strategies_for_goal, score_strategies_with, score_strategies_with_profile,
    select_strategy, starting_strategy, starting_strategy_for_geography,
    starting_strategy_for_goal, starting_strategy_for_surface, AIR_MANY_CONTINENTS,
    AIR_MEAN_SMALL_CELLS, CENSUS_FRESH_TURNS, HUGE_LAND_CELLS, PRESSURE_CAP, SEA_WATER_BONUS_CAP,
    SEA_WATER_BONUS_DIVISOR, WATER_MIN_PER_MILLE,
};
pub use triggers::{
    choose, current_directive, due, evaluation_request, latest_significant, override_line,
    s1_divergence, switch_line, tick, tick_with_gate, EvaluationRequest, OVERRIDE_LINE,
};
pub use types::{
    is_significant, Directive, Strategy, StrategyDecision, StrategyScores, StrategySettings,
    StrategyTrigger, DEFAULT_CADENCE, DEFAULT_MIN_STABLE_TURNS, DEFAULT_SCORE_MARGIN,
    DEFAULT_WINDOW_MAX, DEFAULT_WINDOW_MIN, SIGNIFICANT_EVENTS,
};

use crate::bt::AiBlackboard;

/// The future scripting boundary (variant B, `strategic-layer-design.md` §8).
///
/// Defined now, implemented in Rust only: [`ScoringEngine`] is the single shipped
/// implementation. A Lua host would implement the same trait and must pass the same Fair
/// Play and two-run determinism gates before it is accepted (§2 A → B, §5, §6).
pub trait StrategyEngine: Send {
    /// The owner's contract: blackboard → strategy. Pure on the caller's side (the
    /// blackboard is shared-borrowed).
    fn get_strategy(&self, blackboard: &AiBlackboard) -> Strategy;
}

/// The shipped Rust evaluator: [`evaluate_strategy`] behind the trait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScoringEngine;

impl StrategyEngine for ScoringEngine {
    fn get_strategy(&self, blackboard: &AiBlackboard) -> Strategy {
        evaluate_strategy(blackboard)
    }
}

#[cfg(test)]
#[path = "strategy_tests.rs"]
mod tests;
