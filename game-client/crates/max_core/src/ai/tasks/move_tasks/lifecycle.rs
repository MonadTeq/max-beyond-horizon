//! Move task lifecycle and event handlers.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

/// `EndTurn` for move classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Move(_) => {
            move_end_turn(kind, ctx, header);
            true
        }
        TaskKind::MoveHome { .. } => {
            move_home_end_turn(kind, ctx, header);
            true
        }
        TaskKind::SearchDestination { .. } => {
            search_destination_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Rendezvous { .. } => {
            rendezvous_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Transport { .. } => {
            transport_end_turn(kind, ctx, header);
            true
        }
        TaskKind::FindPath { .. } => {
            find_path_run(kind, ctx, header);
            true
        }
        TaskKind::AssistMove { .. } | TaskKind::Dump { .. } => true,
        _ => false,
    }
}

/// `Execute(unit)` for move classes.
pub fn execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::Move(_) => move_execute(kind, ctx, header, unit),
        TaskKind::MoveHome { .. } => {
            move_home_end_turn(kind, ctx, header);
            true
        }
        // `TaskTransport::Execute(unit)` — only for the transporter itself.
        TaskKind::Transport {
            unit_transporter, ..
        } => {
            if *unit_transporter != Some(unit) {
                return false;
            }

            transport_execute(kind, ctx, header)
        }
        _ => false,
    }
}

/// `AddUnit(unit)` for move classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::Move(state) => {
            if state.unit.is_none() {
                state.unit = Some(unit);
            }

            if state.unit == Some(unit) && ctx.tm.unit_task(unit) == Some(header.id) {
                ctx.remind_move_finished(unit, true);
            }
        }
        TaskKind::MoveHome { unit: slot, .. } => {
            if slot.is_none() {
                *slot = Some(unit);
            }
        }
        TaskKind::Rendezvous { unit2, .. } => {
            if unit2.is_none() {
                *unit2 = Some(unit);
            }
        }
        TaskKind::Transport { .. } => {
            transport_add_unit(kind, ctx, header, unit);
        }
        _ => {}
    }
}

/// `RemoveUnit(unit)` for move classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::Move(_) => move_remove_unit(kind, ctx, header, unit),
        TaskKind::MoveHome { unit: slot, .. } => {
            if *slot == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::Rendezvous { unit1, unit2, .. } => {
            if *unit1 == Some(unit) || *unit2 == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::Transport { .. } => {
            transport_remove_unit(kind, ctx, header, unit);
        }
        _ => {}
    }
}

/// `RemoveSelf()` for move classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Move(state) => {
            if let Some(unit_id) = state.unit {
                ctx.detach(header.id, unit_id, true);
            }
            state.unit = None;
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::MoveHome { .. }
        | TaskKind::FindPath { .. }
        | TaskKind::Rendezvous { .. }
        | TaskKind::AssistMove { .. }
        | TaskKind::Dump { .. }
        | TaskKind::SearchDestination { .. } => {
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::Transport { .. } => {
            transport_remove_self(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` for move classes.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    match kind {
        TaskKind::Transport {
            move_tasks,
            task_move,
            transporter_move,
            task_obtain_units,
            unload_site,
            ..
        } => {
            // `TaskTransport::ChildComplete`: a finished `TaskObtainUnits` clears
            // the pending request, a finished client leaves the dispatch list.
            if ctx
                .tm
                .task(child)
                .map(|task| task.get_type())
                .is_some_and(|task_type| task_type == crate::ai::task::TASK_TYPE_OBTAIN_UNITS)
            {
                *task_obtain_units = None;
            }

            move_tasks.retain(|task| *task != child);

            if *task_move == Some(child) {
                *task_move = None;
                *unload_site = None;
            }

            if *transporter_move == Some(child) {
                *transporter_move = None;
            }

            let _ = header;
            true
        }
        TaskKind::AssistMove { .. } | TaskKind::Rendezvous { .. } | TaskKind::Dump { .. } => {
            let _ = (ctx, header, child);
            true
        }
        _ => false,
    }
}

/// Notification about a child `TaskMove` completion.
pub fn move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
    result: i8,
) -> bool {
    match kind {
        TaskKind::MoveHome { .. } => {
            let _ = (unit, result);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::SearchDestination { .. } => {
            let _ = (unit, result);
            ctx.remove_self(header.id);
            true
        }
        // `TaskRendezvous` run again after its child move: `PrimaryMoveFinishedCallback`
        // (`taskrendezvous.cpp:143`) re-enters `Execute`, which finishes the task
        // once the units are adjacent.
        TaskKind::Rendezvous { .. } => {
            let _ = (unit, result);
            rendezvous_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Dump { .. } => {
            let _ = (unit, result);
            true
        }
        TaskKind::Transport { .. } => transport_move_finished(kind, ctx, header, unit, result),
        _ => false,
    }
}

/// `CheckReactions` — not overridden.
pub fn check_reactions(_kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    false
}

/// `ExchangeOperator` — not overridden.
pub fn exchange_operator(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitDestroyed` for move classes.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::Move(state) => {
            if state.unit == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::MoveHome { unit: slot, .. } => {
            if *slot == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::Rendezvous { unit1, unit2, .. } => {
            if *unit1 == Some(unit) || *unit2 == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::Transport {
            unit_transporter, ..
        } => {
            if *unit_transporter == Some(unit) {
                transport_remove_unit(kind, ctx, header, unit);
            }
            true
        }
        _ => false,
    }
}

/// `EventEnemyUnitSpotted` — not overridden.
pub fn event_enemy_unit_spotted(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventCargoTransfer` — not overridden.
pub fn event_cargo_transfer(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitLoaded` — `TaskAssistMove`/`TaskTransport` (structurally).
pub fn event_unit_loaded(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    matches!(
        kind,
        TaskKind::AssistMove { .. } | TaskKind::Transport { .. }
    )
}

/// `EventUnitUnloaded` — `TaskAssistMove`/`TaskTransport` (structurally).
pub fn event_unit_unloaded(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    matches!(
        kind,
        TaskKind::AssistMove { .. } | TaskKind::Transport { .. }
    )
}
