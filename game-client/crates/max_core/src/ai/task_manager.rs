//! AI task manager — C++ `class TaskManager` (`task_manager.cpp`).
//!
//! # What is ported
//!
//! * reminder queues `priority` / `normal` / `deferred` and their
//!   deterministic processing `ExecuteReminders`: `deferred` move to
//!   `normal`, then 2 priority : 1 normal until the queues are empty
//!   (`task_manager.cpp:277`). The time budget (`TickTimer_HaveTimeToThink`) is not
//!   ported — DESIGN §5.1, risk 4: the queue is processed fully;
//! * task lifecycle (`AppendTask`, `RemoveTask`, `Clear`,
//!   `MarkTasksForProcessing`), unit assignment (`FindTaskForUnit`,
//!   `ClearUnitTasksAndRemindAvailable`, `ScheduleDelayedTasks`), production
//!   requests (`CreateBuilding`, `CreateUnit`, `IsUnitNeeded`),
//!   reactions (`CheckComputerReactions`, `CheckUnitReaction`,
//!   `CollectPotentialAttackTargets`, `EnqueueUnitForReactionCheck`);
//! * unit task lists (`UnitInfo::tasks` in C++ — `PushFront`, so
//!   index 0 is the "top" task, `UnitInfo::GetTask`).
//!
//! # Determinism
//!
//! All lists are `Vec`s in insertion order (C++ `SmartList`); task and
//! reminder traversal is strictly in that order; there are no maps with unordered
//! iteration. RNG is called only inside tasks and `AiPlayer` (see `rng.rs`).

use crate::classification::UnitTypeClassify;
use crate::enums::{unit_flags, Opponent, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::team::{TeamId, TeamKind};
use crate::tracy_zone;
use crate::unit::{UnitId, UnitListKind};

use super::reminders::{Reminder, REMINDER_TYPE_COUNT};
use super::task::{
    task_estimate_turns_till_mission_end, task_get_name, task_is_ready_to_take_orders,
    TASK_PRIORITY_OFFSET_CENSUS_SLACK, TASK_TYPE_CREATE_BUILDING, TASK_TYPE_CREATE_UNIT,
    TASK_TYPE_OBTAIN_UNITS, TASK_TYPE_TRANSPORT,
};
use super::tasks::{TaskCtx, TaskKind};
use super::Task;
mod attach;
mod creation;
mod digest;
mod dispatch;
mod lookup;
mod reactions;
mod reminders;
mod turn;

/// Task and reminder manager of an AI team (one per game).
#[derive(Debug, Clone, Default)]
pub struct TaskManager {
    /// `SmartList<Task> tasks` — registration order.
    tasks: Vec<Task>,
    /// `SmartList<TaskObtainUnits> unit_requests` — task ids (`PushBack`).
    unit_requests: Vec<u32>,
    /// `SmartList<Reminder> normal_reminders`.
    normal_reminders: Vec<Reminder>,
    /// `SmartList<Reminder> priority_reminders`.
    priority_reminders: Vec<Reminder>,
    /// `SmartList<Reminder> deferred_reminders`.
    deferred_reminders: Vec<Reminder>,
    /// `SmartList<UnitInfo> units_awaiting_reaction`.
    units_awaiting_reaction: Vec<UnitId>,
    /// Unit tasks (`UnitInfo::tasks`): `(unit, [topmost, …])`.
    unit_tasks: Vec<(UnitId, Vec<u32>)>,
    /// `reminder_counter` — the 2:1 counter.
    reminder_counter: u32,
    /// `Task::task_id` — the next task id.
    next_task_id: u32,
    /// Whether the queue is being processed (`ExecuteReminders`). Needed so that a task
    /// scheduling itself for turn start/end **from inside** the handler does not
    /// create a live-lock: such reminders go to `deferred` and
    /// run on the next call (in C++ they were limited by the time budget,
    /// DESIGN §5.1 risk 4).
    executing_reminders: bool,
}

/// Safety limit of reminders per one `ExecuteReminders`.
///
/// In C++ the number of reminders per frame is limited by `TickTimer_HaveTimeToThink`;
/// in the deterministic model the queue is processed fully, so
/// the limit is needed only against pathological self-reproduction of tasks.
/// It must not be reached: exceeding it is a task logic error.
pub const MAX_REMINDERS_PER_CALL: usize = 100_000;

/// Deterministic per-call drain budget — the port of the oracle's frame budget
/// (`TickTimer_HaveTimeToThink`, `task_manager.cpp:290-322`).
///
/// The oracle drains reminders until the frame's thinking time is over and leaves
/// the rest queued; a wall clock is not allowed in the simulation (HR-3.4), so the
/// port processes at most this many reminders per `ExecuteReminders` call and keeps
/// the rest for the next tick. The value is far above the steady-state queue of a
/// normal AI turn (a handful of move-finished/turn reminders), so only a burst —
/// the defect's "the whole queue in one foreign-turn tick" — is throttled.
pub const REMINDER_TICK_BUDGET: usize = 64;

impl TaskManager {}

#[cfg(test)]
#[path = "task_manager_tests.rs"]
mod tests;
