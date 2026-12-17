//! The goal layer's state on the blackboard
//! (`docs/ai/ai-goal-weight-architecture.md` §7.3).
//!
//! Split from `blackboard.rs` under HR-2.2; behaviour-neutral. The event-mutated
//! weight block and the current/last task decision live here as typed playact slots.
//! This phase adds the writers of the tick path: the goal base anchor, the journal
//! fold (including the resync repair) and the arbiter's `current_task` decision.

use max_core::observer::AiVisibleEvent;

use crate::goal::{NeedKind, NeedWeights, TaskDecision, WeightState};

use super::{AiBlackboard, AiBlackboardState};

/// The goal layer's task state on the blackboard (the `StrategyState` analog).
///
/// Owned driver data, outside the snapshot (N2): the task the trees serve and the
/// last decision the arbiter recorded. The resync generation is the anchor of the
/// weight repair: a resync rebuilds the fold from the aggregated history exactly
/// once, like the census/strategy repair.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GoalState {
    /// `current_task` — `None` before the first arbitration or with the layer off.
    pub(crate) current_task: Option<TaskDecision>,
    /// The task decision of the previous arbitration (the diagnostics record).
    pub(crate) last_task: Option<TaskDecision>,
    /// The resync generation whose history repair is already folded into the weights.
    pub(crate) resync_generation: u64,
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

    /// Writes the goal-selected base weights and resets the fold to that base
    /// (`ai-goal-weight-architecture.md` §2.3, §3).
    ///
    /// A goal switch is a fresh start: `current` returns to the clamped base and the
    /// fold serial restarts, so the retained journal window is folded onto the new
    /// base deterministically (§10 item: "a fresh `set_goal` resets `current = base`").
    pub(crate) fn set_goal_base(&mut self, base: NeedWeights) {
        let state = crate::goal::fold_events(base, &[]);

        self.board.set(&AiBlackboardState::WEIGHT_STATE, state);
    }

    /// Folds one journal event into `WeightState.current` (§4).
    pub(crate) fn apply_weight_event(&mut self, event: &AiVisibleEvent) {
        let mut state = self.weight_state().clone();

        crate::goal::apply_event(&mut state, event);
        self.board.set(&AiBlackboardState::WEIGHT_STATE, state);
    }

    /// Folds the journal events observed since the last folded serial into the weight
    /// state (§4).
    ///
    /// A resync generation not yet repaired rebuilds the state from the aggregated
    /// history and the retained journal tail; otherwise the events after the serial
    /// anchor are folded in journal order. The serial is re-stamped to the journal
    /// serial, so the anchor names the last consumed event even after a dropped window.
    pub(crate) fn fold_goal_events(&mut self) {
        let generation = self.resync_generation();
        let repaired = self.state(&AiBlackboardState::GOAL).resync_generation;

        if generation != repaired {
            self.rebuild_goal_weights();
            self.state_mut(&AiBlackboardState::GOAL).resync_generation = generation;

            return;
        }

        let serial = self.weight_state().serial;
        let events = self.events_since(serial);

        for event in &events {
            self.apply_weight_event(event);
        }

        let journal_serial = self.journal_serial();
        let mut state = self.weight_state().clone();

        state.serial = journal_serial;
        self.board.set(&AiBlackboardState::WEIGHT_STATE, state);
    }

    /// Rebuilds the weight state after a resync from the aggregated history and the
    /// retained journal tail (§4, "Resync repair").
    fn rebuild_goal_weights(&mut self) {
        let base = self.weight_state().base;
        let last_audit_turn = self.weight_state().last_audit_turn;
        let turn = self
            .view()
            .map_or(last_audit_turn, |view| view.phase.turn_counter);
        let tail: Vec<AiVisibleEvent> = self.journal().iter().cloned().collect();
        let state = crate::goal::rebuild_from_history(
            base,
            self.history(),
            &tail,
            self.journal_serial(),
            turn,
        );

        self.board.set(&AiBlackboardState::WEIGHT_STATE, state);
    }

    /// Writes the arbiter's decision: `last_task` keeps the previous decision and
    /// `current_task` becomes the task the trees read (§5, §7.2). The audit turn is
    /// stamped on the weight block for observability (§6.3).
    pub(crate) fn apply_task(&mut self, decision: TaskDecision) {
        let turn = decision.turn;
        let goal = self.state_mut(&AiBlackboardState::GOAL);

        goal.last_task = goal.current_task;
        goal.current_task = Some(decision);
        self.state_mut(&AiBlackboardState::WEIGHT_STATE)
            .last_audit_turn = turn;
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
