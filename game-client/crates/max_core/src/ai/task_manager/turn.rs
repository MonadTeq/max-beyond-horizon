//! Turn begin/end and task processing flags.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    // -----------------------------------------------------------------------
    // Turn lifecycle
    // -----------------------------------------------------------------------

    /// `TaskManager::BeginTurn` (`task_manager.cpp:337`).
    pub(crate) fn begin_turn(&mut self, _world: &mut GameState, team: TeamId) {
        tracy_zone!("TaskManager::begin_turn");

        for task in &mut self.tasks {
            if task.team == team && task.get_type() != TASK_TYPE_TRANSPORT {
                task.needs_processing = true;
            }
        }

        let mut schedule = Vec::new();
        for task in &self.tasks {
            if task.team == team && task.get_type() != TASK_TYPE_TRANSPORT {
                schedule.push(task.id);
            }
        }
        for task_id in schedule {
            self.remind_turn_start(task_id, false);
        }

        let mut schedule = Vec::new();
        for task in &self.tasks {
            if task.team == team && task.get_type() == TASK_TYPE_TRANSPORT {
                schedule.push(task.id);
            }
        }
        for task_id in schedule {
            self.remind_turn_start(task_id, false);
        }
    }
    /// `TaskManager::EndTurn` (`task_manager.cpp:377`).
    pub(crate) fn end_turn(&mut self, _world: &mut GameState, team: TeamId) {
        tracy_zone!("TaskManager::end_turn");

        let mut schedule = Vec::new();
        for task in &self.tasks {
            if task.team == team && task.is_end_turn_needed_with(self) {
                schedule.push(task.id);
            }
        }

        for task_id in schedule {
            self.remind_turn_end(task_id, false);
        }
    }
    /// `TaskManager::MarkTasksForProcessing` (`task_manager.cpp:387`).
    pub fn mark_tasks_for_processing(&mut self, team: TeamId) {
        for task in &mut self.tasks {
            if task.team == team {
                task.needs_processing = true;
            }
        }
    }
    /// `Task::RemindTurnStart` (`task.cpp:418`).
    pub fn remind_turn_start(&mut self, task_id: u32, priority: bool) {
        let Some(task) = self.task_mut(task_id) else {
            return;
        };

        if task.scheduled_for_turn_start {
            return;
        }

        task.scheduled_for_turn_start = true;
        let reminder = Reminder::TurnStart { task: task_id };

        // From inside the handler — to the next `ExecuteReminders` call.
        if self.executing_reminders {
            self.deferred_reminders.push(reminder);
        } else if priority {
            self.priority_reminders.push(reminder);
        } else {
            self.normal_reminders.push(reminder);
        }
    }
    /// `Task::RemindTurnEnd` (`task.cpp:412`).
    pub fn remind_turn_end(&mut self, task_id: u32, priority: bool) {
        let Some(task) = self.task_mut(task_id) else {
            return;
        };

        if task.scheduled_for_turn_end {
            return;
        }

        task.scheduled_for_turn_end = true;
        let reminder = Reminder::TurnEnd { task: task_id };

        if self.executing_reminders {
            self.deferred_reminders.push(reminder);
        } else if priority {
            self.priority_reminders.push(reminder);
        } else {
            self.normal_reminders.push(reminder);
        }
    }
    /// `TaskManager::Clear` (`task_manager.cpp:397`).
    pub(crate) fn clear(&mut self, world: &mut GameState) {
        let ids: Vec<u32> = self.tasks.iter().map(|task| task.id).collect();

        for id in ids {
            self.task_remove_self(world, id);
        }

        self.tasks.clear();
        self.unit_requests.clear();
        self.normal_reminders.clear();
        self.priority_reminders.clear();
        self.deferred_reminders.clear();
        self.units_awaiting_reaction.clear();
        self.unit_tasks.clear();
        self.reminder_counter = 0;
    }
    // -----------------------------------------------------------------------
    // Reactions
    // -----------------------------------------------------------------------

    /// `TaskManager::AreTasksThinking` (`task_manager.cpp:131`).
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn are_tasks_thinking(&self, world: &GameState, team: TeamId) -> bool {
        self.tasks
            .iter()
            .any(|task| task.team == team && task.is_thinking(world))
    }
    /// Whether the team has unfinished work — **diagnostics** (QA/logs), not
    /// the end-of-turn decision.
    ///
    /// `AiPlayer::CheckEndTurn` uses not this but the `tasks_pending` flag
    /// (`Ai_SetTasksPendingFlag`/`Ai_ClearTasksPendingFlags`): the static
    /// "there are unfinished tasks" check held the AI turn forever if a unit
    /// ran out of speed and the task waited for the next turn.
    #[allow(dead_code)] // Diagnostics hook: documents the divergence from AiPlayer::CheckEndTurn.
    pub(crate) fn has_pending_work(&self, world: &GameState, team: TeamId) -> bool {
        if !self.normal_reminders.is_empty()
            || !self.priority_reminders.is_empty()
            || !self.deferred_reminders.is_empty()
        {
            return true;
        }

        self.tasks.iter().any(|task| {
            if task.team != team {
                return false;
            }

            match &task.kind {
                crate::ai::tasks::TaskKind::Attack(_)
                | crate::ai::tasks::TaskKind::KillUnit(_)
                | crate::ai::tasks::TaskKind::FrontalAttack { .. } => true,
                crate::ai::tasks::TaskKind::CreateBuilding { .. }
                | crate::ai::tasks::TaskKind::CreateUnit { .. }
                | crate::ai::tasks::TaskKind::ObtainUnits { .. } => task.kind.is_needed_kind(world),
                _ => false,
            }
        })
    }
}
