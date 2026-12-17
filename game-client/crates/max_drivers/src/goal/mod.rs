//! The **goal layer** of the driver AI (`docs/ai/ai-goal-weight-architecture.md`).
//!
//! The outermost layer of the driver: the match goal (victory type plus limit)
//! selects a base-weight profile, events mutate the weights, and the task arbiter
//! ranks the seven needs as weighted tasks. The goal layer sits above the strategic
//! layer and the memories; it never enters the simulation snapshot or the CRC (N2).
//!
//! Phase 1 ships the **structures only**: [`Goal`], [`GoalProfile`], [`NeedKind`],
//! [`NeedWeights`], [`WeightState`], [`NeedTask`]/[`ThreatTask`], [`NeedScores`] and
//! [`TaskDecision`]. The goal-to-profile tables, the event fold and the arbiter land
//! in later phases; no driver behavior changes yet.
//!
//! All weights are integers and the state is owned driver data (the blackboard never
//! serializes), so the layer adds no wall-clock or RNG dependency of its own.

mod types;

pub use types::{
    Goal, GoalProfile, NeedKind, NeedScores, NeedTask, NeedWeights, TaskDecision, TaskReason,
    ThreatKind, ThreatTask, WeightState,
};

#[cfg(test)]
#[path = "goal_tests.rs"]
mod tests;
