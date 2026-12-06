//! The priority, normal and deferred reminder queues.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    // -----------------------------------------------------------------------
    // Task registration
    // -----------------------------------------------------------------------

    /// `TaskManager::AppendTask` (`task_manager.cpp:254`).
    pub(crate) fn append_task(&mut self, world: &mut GameState, mut task: Task) -> u32 {
        let id = self.next_task_id;
        self.next_task_id = self.next_task_id.wrapping_add(1);

        task.id = id;

        if task.parent.is_some() && !self.has_task(task.parent.unwrap()) {
            task.parent = None;
        }

        if task.get_type() == TASK_TYPE_OBTAIN_UNITS {
            self.unit_requests.push(id);
        }

        self.tasks.push(task);

        self.task_init(world, id);

        id
    }
    /// `TaskManager::RemoveTask` (`task_manager.cpp:603`).
    pub(crate) fn remove_task(&mut self, world: &mut GameState, task_id: u32) {
        let is_request = self
            .task(task_id)
            .map(|task| task.get_type() == TASK_TYPE_OBTAIN_UNITS)
            .unwrap_or(false);

        if is_request {
            self.unit_requests.retain(|id| *id != task_id);
        }

        if let Some(task) = self.task(task_id) {
            let _ = task_get_name(task.get_type());
        }

        // Remove the task from all units (`UnitInfo::RemoveTask` without a reminder).
        let units: Vec<UnitId> = self
            .unit_tasks
            .iter()
            .filter(|(_, tasks)| tasks.contains(&task_id))
            .map(|(unit, _)| *unit)
            .collect();

        for unit in units {
            self.detach_task_from_unit(world, task_id, unit, false);
        }

        self.tasks.retain(|task| task.id != task_id);

        // Child tasks lose their parent (C++: `m_parent` is a refcounted pointer).
        for task in &mut self.tasks {
            if task.parent == Some(task_id) {
                task.parent = None;
            }
        }

        // Reminders of the removed task are no longer executed.
        self.normal_reminders
            .retain(|reminder| !matches!(reminder, Reminder::TurnStart { task } | Reminder::TurnEnd { task } if *task == task_id));
        self.priority_reminders
            .retain(|reminder| !matches!(reminder, Reminder::TurnStart { task } | Reminder::TurnEnd { task } if *task == task_id));
        self.deferred_reminders
            .retain(|reminder| !matches!(reminder, Reminder::TurnStart { task } | Reminder::TurnEnd { task } if *task == task_id));
    }
    // -----------------------------------------------------------------------
    // Reminders
    // -----------------------------------------------------------------------

    /// `TaskManager::AppendReminder` (`task_manager.cpp:266`).
    pub(crate) fn append_reminder(
        &mut self,
        world: &mut GameState,
        reminder: Reminder,
        priority: bool,
    ) {
        reminder.on_append(self, world);

        if priority {
            self.priority_reminders.push(reminder);
        } else {
            self.normal_reminders.push(reminder);
        }
    }
    /// `TaskManager::AppendDeferredReminder` (`task_manager.cpp:275`).
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn append_deferred_reminder(&mut self, world: &mut GameState, reminder: Reminder) {
        reminder.on_append(self, world);
        self.deferred_reminders.push(reminder);
    }
    /// `TaskManager::ExecuteReminders` (`task_manager.cpp:277`).
    ///
    /// The order is deterministic: first `deferred` → `normal`, then selection from
    /// `priority`/`normal` by the "2 priority, then 1 normal" scheme
    /// (`reminder_counter >= 2 || priority_reminders.GetCount() == 0`).
    /// Takes the next reminder by the C++ scheme: 2 priority, then 1 normal
    /// (`reminder_counter >= 2 || priority_reminders.GetCount() == 0`).
    pub(crate) fn pop_next_reminder(&mut self) -> Option<Reminder> {
        if self.normal_reminders.is_empty() && self.priority_reminders.is_empty() {
            return None;
        }

        if self.normal_reminders.is_empty() {
            self.reminder_counter = 0;
        }

        if self.reminder_counter >= 2 || self.priority_reminders.is_empty() {
            self.reminder_counter = 0;

            if self.normal_reminders.is_empty() {
                None
            } else {
                Some(self.normal_reminders.remove(0))
            }
        } else {
            self.reminder_counter += 1;
            Some(self.priority_reminders.remove(0))
        }
    }
    /// `TaskManager::ExecuteReminders` (`task_manager.cpp:277`).
    ///
    /// The oracle drains the queue while `TickTimer_HaveTimeToThink()` holds
    /// (`task_manager.cpp:290-322`) and breaks out of the loop when the frame
    /// budget is gone; the leftover reminders stay queued and run on the next
    /// call. A wall-clock budget is not allowed in the simulation (HR-3.4), so
    /// the port's deterministic equivalent is [`REMINDER_TICK_BUDGET`] reminders
    /// per call: a burst created at `Ai_BeginTurn` no longer executes inside a
    /// single (possibly foreign-turn) tick, and the rest is drained over the
    /// following ticks exactly as the oracle's break leaves it.
    pub(crate) fn execute_reminders(&mut self, world: &mut GameState) -> bool {
        tracy_zone!("TaskManager::execute_reminders");

        for reminder in std::mem::take(&mut self.deferred_reminders) {
            self.normal_reminders.push(reminder);
        }

        if self.normal_reminders.is_empty() && self.priority_reminders.is_empty() {
            return false;
        }

        self.executing_reminders = true;
        let mut processed = 0usize;

        while let Some(reminder) = self.pop_next_reminder() {
            reminder.execute(self, world);
            processed += 1;

            debug_assert!(
                processed <= MAX_REMINDERS_PER_CALL,
                "reminder live-lock: {processed} reminders in one ExecuteReminders"
            );

            if processed >= REMINDER_TICK_BUDGET {
                break;
            }
        }

        self.executing_reminders = false;

        true
    }
}
