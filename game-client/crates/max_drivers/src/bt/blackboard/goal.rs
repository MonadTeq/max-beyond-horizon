//! The goal layer's state on the blackboard
//! (`docs/ai/ai-goal-weight-architecture.md` §7.3).
//!
//! Split from `blackboard.rs` under HR-2.2; behaviour-neutral. The event-mutated
//! weight block and the current/last task decision live here as typed playact slots;
//! only the later phases' writers mutate them. This phase provides the slots and the
//! read accessors described by the architecture doc.

use crate::goal::{NeedKind, TaskDecision, WeightState};

use super::{AiBlackboard, AiBlackboardState};

/// The goal layer's task state on the blackboard (the `StrategyState` analog).
///
/// Owned driver data, outside the snapshot (N2): the task the trees serve and the
/// last decision the arbiter recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GoalState {
    /// `current_task` — `None` before the first arbitration or with the layer off.
    pub(crate) current_task: Option<TaskDecision>,
    /// The task decision of the previous arbitration (the diagnostics record).
    pub(crate) last_task: Option<TaskDecision>,
}

impl AiBlackboard {
    /// The event-mutated weight block (§7.3).
    pub fn weight_state(&self) -> &WeightState {
        self.state(&AiBlackboardState::WEIGHT_STATE)
    }

    /// The current weight of one need (`WeightState.current[kind]`).
    pub fn need_weight(&self, kind: NeedKind) -> i32 {
        self.weight_state().current.weight(kind)
    }

    /// The task the trees serve (`blackboard.current_task`, §7.3); `None` before
    /// the first arbitration or with the layer off.
    pub fn current_task(&self) -> Option<&TaskDecision> {
        self.state(&AiBlackboardState::GOAL).current_task.as_ref()
    }

    /// The record of the last task decision, if any.
    pub fn last_task(&self) -> Option<&TaskDecision> {
        self.state(&AiBlackboardState::GOAL).last_task.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use max_core::team::TeamId;

    use crate::goal::{NeedKind, NeedScores, TaskDecision, TaskReason, WeightState};
    use crate::rng::DriverRng;

    use super::super::{AiBlackboard, AiBlackboardState};

    fn board() -> AiBlackboard {
        AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32)
    }

    /// A fresh blackboard carries the zeroed weight block and no task yet.
    #[test]
    fn a_fresh_blackboard_has_the_default_goal_slots() {
        let blackboard = board();

        assert_eq!(blackboard.weight_state(), &WeightState::default());

        for kind in NeedKind::ALL {
            assert_eq!(blackboard.need_weight(kind), 0);
        }

        assert!(blackboard.current_task().is_none());
        assert!(blackboard.last_task().is_none());
    }

    /// The accessors read the slots the typed schema generates.
    #[test]
    fn the_task_accessors_read_the_goal_slot() {
        let mut blackboard = board();
        let decision = TaskDecision {
            scores: NeedScores::default(),
            task: NeedKind::Economy,
            reason: TaskReason::Goal,
            turn: 3,
            seq: 9,
            journal_seq: 4,
        };

        blackboard.state_mut(&AiBlackboardState::GOAL).current_task = Some(decision);

        assert_eq!(blackboard.current_task(), Some(&decision));
        assert!(blackboard.last_task().is_none());
    }

    /// The new slots keep the blackboard's diagnostic traits.
    #[test]
    fn the_goal_slots_keep_clone_debug_and_partial_eq() {
        let blackboard = board();
        let clone = blackboard.clone();
        let debug = format!("{blackboard:?}");

        assert_eq!(blackboard, clone);
        assert!(debug.contains("weight_state"));
        assert!(debug.contains("goal"));
    }
}
