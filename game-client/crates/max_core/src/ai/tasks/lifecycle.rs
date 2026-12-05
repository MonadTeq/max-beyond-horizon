//! Task lifecycle handlers routed to the task classes.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskKind {
    /// `Task::Init()` — `RemindTurnStart(true)` by default.
    pub fn init(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
        // The `TaskCreate*`/`TaskObtainUnits`/`TaskActivate` classes override
        // `Task::Init` and schedule the first reminder themselves.
        if create::init(self, ctx, header) {
            return;
        }

        // The rest inherit `Task::Init` → `RemindTurnStart(true)`.
        let _ = move_tasks::init(self, ctx, header);
        let _ = combat::init(self, ctx, header);
        let _ = build::init(self, ctx, header);
        let _ = misc::init(self, ctx, header);
        let _ = search::init(self, ctx, header);

        ctx.remind_turn_start(header.id, true);
    }
    /// `Task::BeginTurn()` — `EndTurn()` by default.
    pub fn begin_turn(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
        if create::begin_turn(self, ctx, header)
            || move_tasks::begin_turn(self, ctx, header)
            || combat::begin_turn(self, ctx, header)
            || build::begin_turn(self, ctx, header)
            || misc::begin_turn(self, ctx, header)
            || search::begin_turn(self, ctx, header)
        {
            return;
        }

        self.end_turn(ctx, header);
    }
    /// `Task::EndTurn()` — empty by default.
    pub fn end_turn(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
        if create::end_turn(self, ctx, header)
            || move_tasks::end_turn(self, ctx, header)
            || combat::end_turn(self, ctx, header)
            || build::end_turn(self, ctx, header)
            || misc::end_turn(self, ctx, header)
            || search::end_turn(self, ctx, header)
        {
            return;
        }

        let _ = (ctx, header);
    }
    /// `Task::Execute(unit)` — `false` by default.
    pub fn execute(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) -> bool {
        create::execute(self, ctx, header, unit)
            || move_tasks::execute(self, ctx, header, unit)
            || combat::execute(self, ctx, header, unit)
            || build::execute(self, ctx, header, unit)
            || misc::execute(self, ctx, header, unit)
            || search::execute(self, ctx, header, unit)
    }
    /// `Task::AddUnit(unit)` — empty by default.
    ///
    /// Each module handles its variants and silently skips others,
    /// so the calls go sequentially.
    pub fn add_unit(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
        create::add_unit(self, ctx, header, unit);
        move_tasks::add_unit(self, ctx, header, unit);
        combat::add_unit(self, ctx, header, unit);
        build::add_unit(self, ctx, header, unit);
        misc::add_unit(self, ctx, header, unit);
        search::add_unit(self, ctx, header, unit);
    }
    /// `Task::RemoveUnit(unit)` — empty by default.
    pub fn remove_unit(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
        create::remove_unit(self, ctx, header, unit);
        move_tasks::remove_unit(self, ctx, header, unit);
        combat::remove_unit(self, ctx, header, unit);
        build::remove_unit(self, ctx, header, unit);
        misc::remove_unit(self, ctx, header, unit);
        search::remove_unit(self, ctx, header, unit);
    }
    /// `Task::RemoveSelf()` — parent reset and deletion by default.
    pub fn remove_self(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
        if create::remove_self(self, ctx, header)
            || move_tasks::remove_self(self, ctx, header)
            || combat::remove_self(self, ctx, header)
            || build::remove_self(self, ctx, header)
            || misc::remove_self(self, ctx, header)
            || search::remove_self(self, ctx, header)
        {
            return;
        }

        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
    }
    /// `Task::ChildComplete(task)`.
    pub fn child_complete(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader, child: u32) {
        if create::child_complete(self, ctx, header, child)
            || build::child_complete(self, ctx, header, child)
            || move_tasks::child_complete(self, ctx, header, child)
            || combat::child_complete(self, ctx, header, child)
            || misc::child_complete(self, ctx, header, child)
            || search::child_complete(self, ctx, header, child)
        {
            return;
        }

        let _ = (ctx, header, child);
    }
    /// Notification about a child `TaskMove` completion.
    pub fn move_finished(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit: UnitId,
        result: i8,
    ) {
        if create::move_finished(self, ctx, header, unit, result)
            || move_tasks::move_finished(self, ctx, header, unit, result)
            || combat::move_finished(self, ctx, header, unit, result)
            || build::move_finished(self, ctx, header, unit, result)
            || misc::move_finished(self, ctx, header, unit, result)
            || search::move_finished(self, ctx, header, unit, result)
        {
            return;
        }

        let _ = (ctx, header, unit, result);
    }
    /// `Task::CheckReactions()` — `false` by default.
    pub fn check_reactions(&mut self, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
        combat::check_reactions(self, ctx, header)
            || build::check_reactions(self, ctx, header)
            || misc::check_reactions(self, ctx, header)
            || move_tasks::check_reactions(self, ctx, header)
            || create::check_reactions(self, ctx, header)
            || search::check_reactions(self, ctx, header)
    }
    /// `Task::ExchangeOperator(unit)` — `false` by default.
    pub fn exchange_operator(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit: UnitId,
    ) -> bool {
        create::exchange_operator(self, ctx, header, unit)
            || build::exchange_operator(self, ctx, header, unit)
            || move_tasks::exchange_operator(self, ctx, header, unit)
            || combat::exchange_operator(self, ctx, header, unit)
            || misc::exchange_operator(self, ctx, header, unit)
            || search::exchange_operator(self, ctx, header, unit)
    }
    /// `Task::EventUnitDestroyed(unit)`.
    pub fn event_unit_destroyed(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit: UnitId,
    ) {
        if create::event_unit_destroyed(self, ctx, header, unit)
            || build::event_unit_destroyed(self, ctx, header, unit)
            || move_tasks::event_unit_destroyed(self, ctx, header, unit)
            || combat::event_unit_destroyed(self, ctx, header, unit)
            || misc::event_unit_destroyed(self, ctx, header, unit)
            || search::event_unit_destroyed(self, ctx, header, unit)
        {
            return;
        }

        let _ = (ctx, header, unit);
    }
    /// `Task::EventEnemyUnitSpotted(unit)`.
    pub fn event_enemy_unit_spotted(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit: UnitId,
    ) {
        if combat::event_enemy_unit_spotted(self, ctx, header, unit)
            || create::event_enemy_unit_spotted(self, ctx, header, unit)
            || build::event_enemy_unit_spotted(self, ctx, header, unit)
            || move_tasks::event_enemy_unit_spotted(self, ctx, header, unit)
            || misc::event_enemy_unit_spotted(self, ctx, header, unit)
            || search::event_enemy_unit_spotted(self, ctx, header, unit)
        {
            return;
        }

        let _ = (ctx, header, unit);
    }
    /// `Task::EventCargoTransfer(unit)`.
    pub fn event_cargo_transfer(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit: UnitId,
    ) {
        if misc::event_cargo_transfer(self, ctx, header, unit)
            || create::event_cargo_transfer(self, ctx, header, unit)
            || combat::event_cargo_transfer(self, ctx, header, unit)
            || build::event_cargo_transfer(self, ctx, header, unit)
            || move_tasks::event_cargo_transfer(self, ctx, header, unit)
            || search::event_cargo_transfer(self, ctx, header, unit)
        {
            return;
        }

        let _ = (ctx, header, unit);
    }
    /// `Task::EventUnitLoaded(unit1, unit2)`.
    pub fn event_unit_loaded(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit1: UnitId,
        unit2: UnitId,
    ) {
        if move_tasks::event_unit_loaded(self, ctx, header, unit1, unit2)
            || create::event_unit_loaded(self, ctx, header, unit1, unit2)
            || combat::event_unit_loaded(self, ctx, header, unit1, unit2)
            || build::event_unit_loaded(self, ctx, header, unit1, unit2)
            || misc::event_unit_loaded(self, ctx, header, unit1, unit2)
            || search::event_unit_loaded(self, ctx, header, unit1, unit2)
        {
            return;
        }

        let _ = (ctx, header, unit1, unit2);
    }
    /// `Task::EventUnitUnloaded(unit1, unit2)`.
    pub fn event_unit_unloaded(
        &mut self,
        ctx: &mut TaskCtx<'_>,
        header: TaskHeader,
        unit1: UnitId,
        unit2: UnitId,
    ) {
        if move_tasks::event_unit_unloaded(self, ctx, header, unit1, unit2)
            || create::event_unit_unloaded(self, ctx, header, unit1, unit2)
            || combat::event_unit_unloaded(self, ctx, header, unit1, unit2)
            || build::event_unit_unloaded(self, ctx, header, unit1, unit2)
            || misc::event_unit_unloaded(self, ctx, header, unit1, unit2)
            || search::event_unit_unloaded(self, ctx, header, unit1, unit2)
        {
            return;
        }

        let _ = (ctx, header, unit1, unit2);
    }
}
