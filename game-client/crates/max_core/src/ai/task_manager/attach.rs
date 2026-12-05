//! Attaching and detaching tasks to units.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    /// `UnitInfo::AddTask` (`unitinfo.cpp:632`) — `PushFront`.
    pub fn attach_task_to_unit(&mut self, unit: UnitId, task: u32) {
        match self.unit_slot(unit) {
            Some(slot) => {
                if !self.unit_tasks[slot].1.contains(&task) {
                    self.unit_tasks[slot].1.insert(0, task);
                }
            }
            None => self.unit_tasks.push((unit, vec![task])),
        }
    }
    pub(crate) fn remove_unit_task_entry(&mut self, unit: UnitId, task: u32) -> bool {
        if let Some(slot) = self.unit_slot(unit) {
            let before = self.unit_tasks[slot].1.len();
            self.unit_tasks[slot].1.retain(|id| *id != task);
            let changed = self.unit_tasks[slot].1.len() != before;

            if self.unit_tasks[slot].1.is_empty() {
                self.unit_tasks.remove(slot);
            }

            changed
        } else {
            false
        }
    }
    /// `UnitInfo::RemoveTask` (`unitinfo.cpp:3739`) with notification of the new
    /// top task (if the unit is ready to accept orders and `mode`).
    pub(crate) fn detach_task_from_unit(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
        mode: bool,
    ) {
        let previous_top = self.unit_task(unit);

        if !self.remove_unit_task_entry(unit, task_id) {
            return;
        }

        let new_top = self.unit_task(unit);

        if previous_top != new_top
            && new_top.is_some()
            && mode
            && task_is_ready_to_take_orders(world, unit)
        {
            self.remind_move_finished(world, unit, false);
        }
    }
    /// `UnitInfo::RemoveTasks` (`unitinfo.cpp:1325`) — clearing and notifying
    /// each task (`RemoveUnit`).
    pub(crate) fn remove_unit_tasks(&mut self, world: &mut GameState, unit: UnitId) {
        let tasks = self.unit_tasks_of(unit);
        for task_id in tasks {
            if let Some(task) = self.task(task_id) {
                let _ = task;
            }
            self.detach_task_from_unit(world, task_id, unit, false);
            self.task_remove_unit(world, task_id, unit);
        }
    }
    /// `UnitInfo::ClearUnitTasksAndRemindAvailable` (`task_manager.cpp:412`).
    pub(crate) fn clear_unit_tasks_and_remind_available(
        &mut self,
        world: &mut GameState,
        unit: UnitId,
        priority: bool,
    ) {
        self.remove_unit_tasks(world, unit);

        if let Some(mut info) = world.unit(unit).cloned() {
            info.ai_state_bits &= !crate::enums::AI_STATE_MOVE_FINISHED_REMINDER;
            world.write_unit(unit, info);
        }

        let should_remind = world
            .unit(unit)
            .map(|info| {
                info.hits > 0 && world.teams[info.team.0 as usize].team_type == TeamKind::Computer
            })
            .unwrap_or(false);

        if should_remind {
            self.append_reminder(world, Reminder::Available { unit }, priority);
        }
    }
    /// `UnitInfo::ScheduleDelayedTasks` (`unitinfo.cpp:645`).
    ///
    /// `delayed_tasks` (deferred tasks) are not kept in a separate
    /// list in max_core (only the `OrderContext` layer sets them via
    /// [`Self::remind_move_finished`]), so the second half is ported:
    /// the "movement finished" reminder to the unit's top task.
    pub(crate) fn schedule_delayed_tasks(
        &mut self,
        world: &mut GameState,
        unit: UnitId,
        priority: bool,
    ) {
        let enabled = world
            .unit(unit)
            .map(|info| info.tasks_enabled)
            .unwrap_or(false);

        if !enabled {
            return;
        }

        if self.unit_task(unit).is_some() {
            self.remind_move_finished(world, unit, priority);
        }
    }
    /// `Task_RemindMoveFinished` (`task.cpp:99`).
    pub(crate) fn remind_move_finished(
        &mut self,
        world: &mut GameState,
        unit: UnitId,
        priority: bool,
    ) {
        let already = world
            .unit(unit)
            .map(|info| info.ai_state_bits & crate::enums::AI_STATE_MOVE_FINISHED_REMINDER != 0)
            .unwrap_or(true);

        if already {
            return;
        }

        self.append_reminder(world, Reminder::MoveFinished { unit }, priority);
    }
}
