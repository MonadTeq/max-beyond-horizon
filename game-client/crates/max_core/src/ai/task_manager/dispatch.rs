//! Task handler dispatch by kind.
//! Split from `task_manager` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskManager {
    // -----------------------------------------------------------------------
    // Delegation to task classes (`ai/tasks/*`)
    // -----------------------------------------------------------------------

    pub(crate) fn with_task_kind<R>(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        f: impl FnOnce(&mut TaskKind, &mut TaskCtx<'_>, crate::ai::task::TaskHeader) -> R,
    ) -> Option<R> {
        let task = self.task(task_id).cloned()?;
        let header = task.header();

        let mut task = task;
        let result = {
            let mut ctx = TaskCtx { tm: self, world };
            f(&mut task.kind, &mut ctx, header)
        };

        self.write_kind(task);

        Some(result)
    }
    pub(crate) fn task_init(&mut self, world: &mut GameState, task_id: u32) {
        self.with_task_kind(world, task_id, |kind, ctx, header| kind.init(ctx, header));
    }
    /// `Task::BeginTurn`.
    pub(crate) fn task_begin_turn(&mut self, world: &mut GameState, task_id: u32) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.begin_turn(ctx, header)
        });
    }
    /// `Task::EndTurn`.
    pub(crate) fn task_end_turn(&mut self, world: &mut GameState, task_id: u32) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.end_turn(ctx, header)
        });
    }
    /// `Task::Execute(unit)` — returns `true` if the task did something.
    pub(crate) fn task_execute(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
    ) -> bool {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.execute(ctx, header, unit)
        })
        .unwrap_or(false)
    }
    /// `Task::AddUnit`.
    pub(crate) fn task_add_unit(&mut self, world: &mut GameState, task_id: u32, unit: UnitId) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.add_unit(ctx, header, unit)
        });
    }
    /// `Task::RemoveUnit`.
    pub(crate) fn task_remove_unit(&mut self, world: &mut GameState, task_id: u32, unit: UnitId) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.remove_unit(ctx, header, unit)
        });
    }
    /// `Task::RemoveSelf`.
    pub(crate) fn task_remove_self(&mut self, world: &mut GameState, task_id: u32) {
        let _ = self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.remove_self(ctx, header)
        });
        self.remove_task(world, task_id);
    }
    /// `Task::ChildComplete`.
    pub(crate) fn task_child_complete(&mut self, world: &mut GameState, task_id: u32, child: u32) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.child_complete(ctx, header, child)
        });
    }
    /// Notifying the parent about `TaskMove` completion.
    pub(crate) fn task_move_finished(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
        result: i8,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.move_finished(ctx, header, unit, result)
        });
    }
    /// `Task::CheckReactions`.
    pub(crate) fn task_check_reactions(&mut self, world: &mut GameState, task_id: u32) -> bool {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.check_reactions(ctx, header)
        })
        .unwrap_or(false)
    }
    /// `Task::ExchangeOperator`.
    pub(crate) fn task_exchange_operator(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
    ) -> bool {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.exchange_operator(ctx, header, unit)
        })
        .unwrap_or(false)
    }
    /// `Task::EventUnitDestroyed`.
    pub(crate) fn task_event_unit_destroyed(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.event_unit_destroyed(ctx, header, unit)
        });
    }
    /// `Task::EventEnemyUnitSpotted`.
    pub(crate) fn task_event_enemy_unit_spotted(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.event_enemy_unit_spotted(ctx, header, unit)
        });
    }
    /// `Task::EventCargoTransfer`.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn task_event_cargo_transfer(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit: UnitId,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.event_cargo_transfer(ctx, header, unit)
        });
    }
    /// `Task::EventUnitLoaded`.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn task_event_unit_loaded(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit1: UnitId,
        unit2: UnitId,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.event_unit_loaded(ctx, header, unit1, unit2)
        });
    }
    /// `Task::EventUnitUnloaded`.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn task_event_unit_unloaded(
        &mut self,
        world: &mut GameState,
        task_id: u32,
        unit1: UnitId,
        unit2: UnitId,
    ) {
        self.with_task_kind(world, task_id, |kind, ctx, header| {
            kind.event_unit_unloaded(ctx, header, unit1, unit2)
        });
    }
}
