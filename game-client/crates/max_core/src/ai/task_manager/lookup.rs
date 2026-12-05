//! Task, reminder and unit-slot lookups of the task manager.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    /// `TaskManager::TaskManager` — an empty manager.
    pub fn new() -> Self {
        Self {
            tasks: Vec::new(),
            unit_requests: Vec::new(),
            normal_reminders: Vec::new(),
            priority_reminders: Vec::new(),
            deferred_reminders: Vec::new(),
            units_awaiting_reaction: Vec::new(),
            unit_tasks: Vec::new(),
            reminder_counter: 0,
            next_task_id: 1,
            executing_reminders: false,
        }
    }
    // -----------------------------------------------------------------------
    // Task list access
    // -----------------------------------------------------------------------

    /// `TaskManager::GetTaskList`.
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }
    /// Number of tasks (`tasks.GetCount()`).
    pub fn task_count(&self) -> usize {
        self.tasks.len()
    }
    /// A task by id.
    pub fn task(&self, id: u32) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }
    /// A task by id (mutable).
    pub fn task_mut(&mut self, id: u32) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }
    /// Whether a task with this id exists.
    pub fn has_task(&self, id: u32) -> bool {
        self.tasks.iter().any(|task| task.id == id)
    }
    /// Writes the changed task-class state (the task's base fields are
    /// authoritative in the manager and are changed via [`TaskCtx`]).
    pub fn write_kind(&mut self, task: Task) {
        if let Some(current) = self.tasks.iter_mut().find(|current| current.id == task.id) {
            current.kind = task.kind;
        }
    }
    /// Unit request tasks (`unit_requests`).
    pub fn unit_requests(&self) -> &[u32] {
        &self.unit_requests
    }
    /// All reminders (for the digest/tests): `(type, queue)`.
    pub fn reminder_types(&self) -> Vec<(u8, u8)> {
        let mut result = Vec::new();
        for reminder in &self.priority_reminders {
            result.push((0u8, reminder.get_type()));
        }
        for reminder in &self.normal_reminders {
            result.push((1u8, reminder.get_type()));
        }
        for reminder in &self.deferred_reminders {
            result.push((2u8, reminder.get_type()));
        }
        result
    }
    /// `TaskManager::GetRemindersCount`.
    pub fn reminders_count(&self) -> usize {
        self.normal_reminders.len() + self.priority_reminders.len() + self.deferred_reminders.len()
    }
    /// Number of reminders by type (`REMINDER_TYPE_COUNT`).
    pub fn reminders_by_type(&self) -> [usize; REMINDER_TYPE_COUNT] {
        let mut counts = [0usize; REMINDER_TYPE_COUNT];
        for reminder in self
            .normal_reminders
            .iter()
            .chain(self.priority_reminders.iter())
            .chain(self.deferred_reminders.iter())
        {
            counts[reminder.get_type() as usize] += 1;
        }
        counts
    }
    // -----------------------------------------------------------------------
    // Unit tasks (`UnitInfo::tasks`)
    // -----------------------------------------------------------------------

    pub(crate) fn unit_slot(&self, unit: UnitId) -> Option<usize> {
        self.unit_tasks.iter().position(|(id, _)| *id == unit)
    }
    /// `UnitInfo::GetTask` — the unit's top task (index 0).
    pub fn unit_task(&self, unit: UnitId) -> Option<u32> {
        self.unit_slot(unit)
            .and_then(|slot| self.unit_tasks[slot].1.first().copied())
    }
    /// All unit tasks in `PushFront` order (newest first).
    pub fn unit_tasks_of(&self, unit: UnitId) -> Vec<u32> {
        self.unit_slot(unit)
            .map(|slot| self.unit_tasks[slot].1.clone())
            .unwrap_or_default()
    }
}
