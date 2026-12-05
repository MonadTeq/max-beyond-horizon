//! Free task helpers and the retreat state.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

/// Task registration (a free function for `task.rs`).
pub(crate) fn append_task(
    manager: &mut TaskManager,
    world: &mut GameState,
    team: TeamId,
    parent: Option<u32>,
    priority: u16,
    kind: TaskKind,
) -> u32 {
    manager.append_task(world, Task::new(0, team, parent, priority, kind))
}

/// `RemindTurnStart` handler (a wrapper for `reminders.rs`).
pub(crate) fn task_begin_turn(manager: &mut TaskManager, world: &mut GameState, task_id: u32) {
    manager.task_begin_turn(world, task_id);
}

/// `RemindTurnEnd` handler (a wrapper for `reminders.rs`).
pub(crate) fn task_end_turn(manager: &mut TaskManager, world: &mut GameState, task_id: u32) {
    manager.task_end_turn(world, task_id);
}

/// `RemindMoveFinished` handler (a wrapper for `reminders.rs`).
pub(crate) fn task_execute(
    manager: &mut TaskManager,
    world: &mut GameState,
    task_id: u32,
    unit: UnitId,
) {
    manager.task_execute(world, task_id, unit);
}

/// `TaskRetreat` state (`taskretreat.hpp:28` fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetreatState {
    /// `unit_to_retreat`.
    pub unit_to_retreat: Option<UnitId>,
    /// `search_radius`.
    pub search_radius: i16,
    /// `position`.
    pub position: Point,
    /// `direction`.
    pub direction: i16,
    /// `steps_in_direction`.
    pub steps_in_direction: i16,
    /// `caution_level`.
    pub caution_level: CautionLevel,
    /// `found_valid_position`.
    pub found_valid_position: i8,
    /// Found retreat site.
    pub destination: Point,
}
