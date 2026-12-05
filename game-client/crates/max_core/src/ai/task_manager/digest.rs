//! Task queries and the canonical digest of the task manager.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    /// `Task::IsUnitUsable`.
    pub(crate) fn task_is_unit_usable(
        &self,
        world: &GameState,
        task_id: u32,
        unit: UnitId,
    ) -> bool {
        match self.task(task_id) {
            Some(task) => {
                let header = task.header();
                task.kind.is_unit_usable(world, header, unit)
            }
            None => false,
        }
    }
    /// `Task::GetBounds`.
    pub(crate) fn task_get_bounds(&self, world: &GameState, task_id: u32) -> crate::unit::Rect {
        match self.task(task_id) {
            Some(task) => task.kind.get_bounds(world, task.header()),
            None => crate::unit::Rect::default(),
        }
    }
    /// AI state digest for determinism tests (DESIGN §6, groundwork for `crc.rs`).
    pub fn digest_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.tasks.len() as u32).to_le_bytes());
        for task in &self.tasks {
            out.extend_from_slice(&task.id.to_le_bytes());
            out.push(task.get_type());
            out.push(task.team.0);
            out.extend_from_slice(&task.base_priority.to_le_bytes());
            out.extend_from_slice(&task.parent.unwrap_or(u32::MAX).to_le_bytes());
            out.push(u8::from(task.needs_processing));
            out.push(u8::from(task.scheduled_for_turn_start));
            out.push(u8::from(task.scheduled_for_turn_end));
        }

        for queue in [
            &self.priority_reminders,
            &self.normal_reminders,
            &self.deferred_reminders,
        ] {
            out.extend_from_slice(&(queue.len() as u32).to_le_bytes());
            for reminder in queue {
                out.push(reminder.get_type());
                match reminder {
                    Reminder::TurnStart { task } | Reminder::TurnEnd { task } => {
                        out.extend_from_slice(&task.to_le_bytes());
                    }
                    Reminder::Available { unit }
                    | Reminder::MoveFinished { unit }
                    | Reminder::Attack { unit }
                    | Reminder::Retreat { unit } => {
                        out.extend_from_slice(&unit.0.to_le_bytes());
                    }
                }
            }
        }

        out.extend_from_slice(&(self.unit_tasks.len() as u32).to_le_bytes());
        for (unit, tasks) in &self.unit_tasks {
            out.extend_from_slice(&unit.0.to_le_bytes());
            out.extend_from_slice(&(tasks.len() as u32).to_le_bytes());
            for task in tasks {
                out.extend_from_slice(&task.to_le_bytes());
            }
        }

        out.push(self.reminder_counter as u8);
        out.extend_from_slice(&self.next_task_id.to_le_bytes());
    }
}
