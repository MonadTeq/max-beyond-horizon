//! The **goal layer** of the driver AI (`docs/ai/ai-goal-weight-architecture.md`).
//!
//! The outermost layer of the driver: the match goal (victory type plus limit)
//! selects a base-weight profile, events mutate the weights, and the task arbiter
//! ranks the seven needs as weighted tasks. The goal layer sits above the strategic
//! layer and the memories; it never enters the simulation snapshot or the CRC (N2).
//!
//! Phase 1 ships the **structures only**: [`Goal`], [`GoalProfile`], [`NeedKind`],
//! [`NeedWeights`], [`WeightState`], [`NeedTask`]/[`ThreatTask`], [`NeedScores`] and
//! [`TaskDecision`]. Phase 2 adds the goal-to-profile tables ([`GoalProfile::for_goal`])
//! and the goal read from the observation ([`Goal::of_view`]). Phase 3 adds the pure
//! event fold ([`apply_event`], [`fold_events`], [`rebuild_weights`], the resync
//! repair [`rebuild_from_history`]). Phase 4 adds the pure task arbiter
//! ([`score_tasks`], [`select_task`], [`decide_task`], the optional [`roll_task`]) and
//! the three base-strategy urgencies: material utilization, geography-aware scouting
//! and the every-turn integrity audit. Phase 5 wires the fold and the arbiter into the
//! driver tick: the blackboard folds the journal events into `WeightState.current` and
//! writes `current_task`, which the trees read as a read-only indicator. Phase 6 wires
//! the strategy bias into the tick path: the strategic layer scores, starts and
//! challenges through the goal-aware entry points (`score_strategies_for_goal`,
//! `starting_strategy_for_goal`, `evaluate_strategy_for_goal`), so the goal profile's
//! additive, capped bias reaches the posture selection while the hysteresis, cooldown
//! and the goal-less contracts stay unchanged.
//!
//! All weights are integers and the state is owned driver data (the blackboard never
//! serializes), so the layer adds no wall-clock or RNG dependency of its own.

mod arbiter;
mod fold;
mod profile;
mod types;

pub use arbiter::{
    audit_integrity, collect_need_tasks, collect_threat_tasks, decide_task, land_frontier_count,
    material_audit, material_pressure, need_scores, need_urgencies, roll_task, score_tasks,
    scouting_urgency, select_kind, select_task, AuditPhase, IntegrityFindings, MaterialAudit,
    INTEGRITY_AUDIT_CADENCE, INTEGRITY_AUDIT_PHASES, MATERIAL_RESERVE_PERCENT,
};
pub use fold::{
    apply_event, event_delta, fold_events, fold_journal, rebuild_from_history, rebuild_weights,
    WEIGHT_CAP, WEIGHT_DECAY_STEP,
};
pub use types::{
    Goal, GoalProfile, NeedKind, NeedScores, NeedTask, NeedWeights, TaskDecision, TaskReason,
    ThreatKind, ThreatTask, WeightState,
};

#[cfg(test)]
#[path = "goal_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "profile_tests.rs"]
mod profile_tests;

#[cfg(test)]
#[path = "fold_tests.rs"]
mod fold_tests;

#[cfg(test)]
#[path = "arbiter_tests.rs"]
mod arbiter_tests;

#[cfg(test)]
#[path = "conjuncture_tests.rs"]
mod conjuncture_tests;
