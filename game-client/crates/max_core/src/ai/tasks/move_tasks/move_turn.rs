//! Move task turn entry and path search.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// `Init` for move classes.
pub fn init(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Move(state) => {
            let Some(unit_id) = state.unit else {
                ctx.remove_self(header.id);
                return true;
            };

            if ctx.unit(unit_id).is_none() {
                ctx.remove_self(header.id);
                return true;
            }

            // `Task_RemoveMovementTasks(passenger); passenger->AddTask(this);`
            task_remove_movement_tasks(ctx.tm, ctx.world, unit_id);
            ctx.attach(header.id, unit_id);

            let is_idle = ctx
                .world
                .unit(unit_id)
                .map(|unit| unit.orders == UnitOrder::Idle)
                .unwrap_or(true);

            if is_idle {
            } else {
                move_search(kind, ctx, header, true);
            }

            true
        }
        TaskKind::MoveHome { unit, .. } => {
            if let Some(unit_id) = *unit {
                ctx.attach(header.id, unit_id);
            }
            true
        }
        TaskKind::FindPath { .. } => {
            // In the synchronous model the path is requested by the order machine; the task
            // completes immediately and notifies the parent.
            find_path_run(kind, ctx, header);
            true
        }
        TaskKind::Rendezvous { .. } => true,
        TaskKind::AssistMove { .. } => true,
        TaskKind::Transport { .. } => transport_init(kind, ctx, header),
        TaskKind::Dump { .. } => true,
        TaskKind::SearchDestination { .. } => true,
        _ => false,
    }
}

/// `TaskFindPath`: in the synchronous model the path request is performed by `unit_order`.
pub(crate) fn find_path_run(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::FindPath {
        unit,
        destination,
        parent_move,
        finished,
    } = kind
    else {
        return;
    };

    if *finished {
        return;
    }

    if let Some(unit_id) = *unit {
        if ctx.unit(unit_id).is_some()
            && ctx
                .world
                .is_active_turn(crate::ai::task::team_of(ctx.world, unit_id))
        {
            let mut data = ctx.order_data(unit_id);
            data.move_to = *destination;
            ctx.set_order_data(unit_id, data);
            ctx.set_new_order(unit_id, UnitOrder::Move, UnitOrderState::Init);
        }
    }

    *finished = true;

    if let Some(parent) = *parent_move {
        if ctx.tm.has_task(parent) {
            if let Some(unit_id) = *unit {
                ctx.tm
                    .task_move_finished(ctx.world, parent, unit_id, TASKMOVE_RESULT_SUCCESS);
            }
        }
    }

    ctx.remove_self(header.id);
}

/// `BeginTurn` for move classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Move(_) => {
            move_begin_turn(kind, ctx, header);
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
        TaskKind::FindPath { .. } => {
            find_path_run(kind, ctx, header);
            true
        }
        TaskKind::Transport { .. } => {
            transport_end_turn(kind, ctx, header);
            true
        }
        TaskKind::AssistMove { .. } | TaskKind::Dump { .. } => true,
        _ => false,
    }
}

/// `TaskMove::BeginTurn`.
pub(crate) fn move_begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    let Some(unit_id) = state.unit else { return };

    if ctx.tm.unit_task(unit_id) != Some(header.id) {
        return;
    }

    if !ctx.ready_to_take_orders(unit_id) {
        return;
    }

    let speed = ctx.unit(unit_id).map(|unit| unit.speed).unwrap_or(0);

    if speed > 0 {
        ctx.remind_move_finished(unit_id, true);
    } else if state.finish_on_arrival {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_SUCCESS);
    }
}

/// `TaskMove::EndTurn`.
pub(crate) fn move_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    let Some(unit_id) = state.unit else { return };

    if ctx.tm.unit_task(unit_id) != Some(header.id) {
        return;
    }

    if !ctx.ready_to_take_orders(unit_id) {
        return;
    }

    let speed = ctx.unit(unit_id).map(|unit| unit.speed).unwrap_or(0);

    if state.finish_on_arrival && speed == 0 {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_SUCCESS);
    } else if speed > 0 {
        move_execute(kind, ctx, header, unit_id);
    }
}

/// `TaskMoveHome::EndTurn` — go to the nearest own building.
pub(crate) fn move_home_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::MoveHome { unit, site } = kind else {
        return;
    };

    let Some(unit_id) = *unit else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(info) = ctx.unit(unit_id) else {
        ctx.remove_self(header.id);
        return;
    };

    if info.orders != UnitOrder::Await && info.orders != UnitOrder::Sentry {
        return;
    }

    if let Some(home) = home_site(ctx, info.team, info.grid) {
        *site = home;

        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(unit_id, home, 0, CautionLevel::AvoidAllDamage);
        ctx.append_task(info.team, Some(header.id), priority, move_kind);
    }

    ctx.remove_self(header.id);
}

/// `TaskSearchDestination` — finding a place for the unit (structurally).
pub(crate) fn search_destination_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::SearchDestination {
        unit,
        search_radius,
        destination,
        ..
    } = kind
    else {
        return;
    };

    let Some(unit_id) = *unit else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(info) = ctx.unit(unit_id) else {
        ctx.remove_self(header.id);
        return;
    };

    if info.orders != UnitOrder::Await {
        return;
    }

    // The search spiral (C++ `SearchNextCircle`) is reduced to a square of the radius.
    let radius = i32::from(*search_radius);
    let mut found = None;

    let mut dy = -radius;
    while dy <= radius {
        let mut dx = -radius;
        while dx <= radius {
            let site = Point::new(info.grid.x + dx as i16, info.grid.y + dy as i16);

            if site.x >= 0
                && site.y >= 0
                && ctx.accessible(
                    info.unit_type,
                    info.team,
                    site,
                    crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                )
            {
                found = Some(site);
                break;
            }

            dx += 1;
        }
        if found.is_some() {
            break;
        }
        dy += 1;
    }

    if let Some(site) = found {
        *destination = site;
        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(unit_id, site, 0, CautionLevel::AvoidAllDamage);
        ctx.append_task(info.team, Some(header.id), priority, move_kind);
    }

    ctx.remove_self(header.id);
}

/// `TaskRendezvous` — bring two units together (structurally).
pub(crate) fn rendezvous_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Rendezvous { unit1, unit2, .. } = kind else {
        return;
    };

    let (Some(first), Some(second)) = (*unit1, *unit2) else {
        ctx.remove_self(header.id);
        return;
    };

    let (Some(a), Some(b)) = (ctx.unit(first), ctx.unit(second)) else {
        ctx.remove_self(header.id);
        return;
    };

    let distance = crate::access::squared_distance(a.grid, b.grid);

    if distance <= 2 {
        if let Some(parent) = header.parent {
            ctx.tm.task_child_complete(ctx.world, parent, header.id);
        }
        ctx.remove_self(header.id);
        return;
    }

    let priority = ctx.priority_of(header.id);
    let kind_move = TaskKind::move_to(second, a.grid, 0, CautionLevel::AvoidNextTurnsFire);
    ctx.append_task(header.team, Some(header.id), priority, kind_move);
}
