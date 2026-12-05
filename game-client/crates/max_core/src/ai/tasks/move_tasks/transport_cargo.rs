//! Transport loading, unloading and lifecycle.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskTransport::LoadUnit` (`tasktransport.cpp:758`).
///
/// The passenger walks onto the transporter's cell: C++ builds a one-step
/// `GroundPath` and issues `ORDER_MOVE_TO_UNIT`/`ORDER_STATE_IN_PROGRESS`, the
/// order machine stores it in the hold (`ProcessOrderMove`/`ProcessLoading`).
pub(crate) fn transport_load(
    ctx: &mut TaskCtx<'_>,
    transporter: UnitId,
    passenger: UnitId,
) -> bool {
    let Some(transporter_info) = ctx.unit(transporter) else {
        return false;
    };
    let Some(passenger_info) = ctx.unit(passenger) else {
        return false;
    };

    if passenger_info.speed == 0 {
        return false;
    }

    // Already boarding or carried by another transporter.
    if passenger_info.orders == UnitOrder::MoveToUnit
        || (passenger_info.parent_unit.is_some() && passenger_info.parent_unit != Some(transporter))
    {
        return false;
    }

    // `LoadUnit`: a sea transport/APC takes a passenger standing no farther
    // than `Access_GetApproximateDistance <= 3`.
    if access::approximate_distance(
        i32::from(transporter_info.grid.x) - i32::from(passenger_info.grid.x),
        i32::from(transporter_info.grid.y) - i32::from(passenger_info.grid.y),
    ) > 3
    {
        return false;
    }

    let dx = transporter_info.grid.x.wrapping_sub(passenger_info.grid.x);
    let dy = transporter_info.grid.y.wrapping_sub(passenger_info.grid.y);

    let mut info = passenger_info;
    info.target_grid = transporter_info.grid;
    info.path = Some(UnitPath::Ground(GroundPath {
        end_x: transporter_info.grid.x,
        end_y: transporter_info.grid.y,
        step_index: 0,
        steps: vec![PathStep::new(dx as i8, dy as i8)],
    }));
    info.orders = UnitOrder::MoveToUnit;
    info.state = UnitOrderState::InProgress;
    ctx.write_unit(passenger, info);

    let mut data = ctx.order_data(passenger);
    data.move_to = transporter_info.grid;
    ctx.set_order_data(passenger, data);

    true
}

/// `TaskTransport::UnloadUnit` + `TaskTransport_FinishTransport`
/// (`tasktransport.cpp:718`): hand the passenger over with
/// `ORDER_ACTIVATE`/`ORDER_STATE_EXECUTING_ORDER`; `UnitsManager_ActivateUnit`
/// places it on the cell and releases the hold.
pub(crate) fn transport_unload(
    ctx: &mut TaskCtx<'_>,
    transporter: UnitId,
    passenger: UnitId,
    site: Point,
) -> bool {
    let Some(passenger_info) = ctx.unit(passenger) else {
        return false;
    };
    let Some(mut transporter_info) = ctx.unit(transporter) else {
        return false;
    };

    if passenger_info.orders != UnitOrder::Idle {
        return false;
    }

    transporter_info.parent_unit = Some(passenger);
    transporter_info.target_grid = site;
    ctx.write_unit(transporter, transporter_info);

    let mut data = ctx.order_data(transporter);
    data.move_to = site;
    ctx.set_order_data(transporter, data);

    ctx.set_new_order(
        transporter,
        UnitOrder::Activate,
        UnitOrderState::ExecutingOrder,
    );

    true
}

/// `TaskTransport::Init` (`tasktransport.cpp:433`).
pub(crate) fn transport_init(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::Transport {
        transporter_unit_type,
        unit_transporter,
        task_obtain_units,
        task_move,
        ..
    } = kind
    else {
        return false;
    };

    if let Some(transporter) = *unit_transporter {
        ctx.attach(header.id, transporter);
        ctx.remind_move_finished(transporter, true);
        true
    } else {
        let point = client_plan(ctx, *task_move)
            .map(|plan| plan.pickup)
            .unwrap_or(Point::ZERO);

        let mut obtain_kind = TaskKind::obtain_units(point);
        crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, *transporter_unit_type);

        let priority = ctx.priority_of(header.id);
        let id = ctx.append_task(header.team, Some(header.id), priority, obtain_kind);
        *task_obtain_units = Some(id);

        true
    }
}

/// `TaskTransport::AddUnit` (`tasktransport.cpp:421`).
pub(crate) fn transport_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::Transport {
        transporter_unit_type,
        unit_transporter,
        ..
    } = kind
    else {
        return;
    };

    if unit_transporter.is_some() {
        return;
    }

    let Some(info) = ctx.unit(unit) else {
        return;
    };

    if info.unit_type != *transporter_unit_type {
        return;
    }

    *unit_transporter = Some(unit);
    ctx.attach(header.id, unit);
    ctx.remind_move_finished(unit, true);
}

/// `TaskTransport::EndTurn`/`Execute` (`tasktransport.cpp:485-586`).
pub(crate) fn transport_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    transport_cleanup_clients(kind, ctx);

    let TaskKind::Transport {
        unit_transporter, ..
    } = kind
    else {
        return false;
    };

    let Some(transporter) = *unit_transporter else {
        // Waiting for `TaskObtainUnits`.
        return true;
    };

    if ctx.tm.unit_task(transporter) != Some(header.id) || !ctx.ready_to_take_orders(transporter) {
        return true;
    }

    if task_retreat_from_danger(
        ctx.tm,
        ctx.world,
        header.id,
        transporter,
        CautionLevel::AvoidAllDamage,
    ) {
        return true;
    }

    transport_execute(kind, ctx, header)
}

/// `TaskTransport::Execute(unit)` (`tasktransport.cpp:496`).
pub(crate) fn transport_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::Transport {
        unit_transporter,
        task_move,
        move_tasks,
        transporter_move,
        task_obtain_units,
        unload_site,
        ..
    } = kind
    else {
        return false;
    };

    let Some(transporter_id) = *unit_transporter else {
        return false;
    };

    let Some(transporter) = ctx.unit(transporter_id) else {
        *unit_transporter = None;
        return true;
    };

    if task_move.is_none() {
        *task_move = transport_choose_client(ctx, transporter_id, move_tasks);
        *unload_site = None;
    }

    let Some(client_id) = *task_move else {
        // `ChooseNewTask`: nothing left to transport — free the transporter and
        // remove the task (C++ `TaskManager::ClearUnitTasksAndRemindAvailable`,
        // the obtain request, `TaskManager::RemoveTask(*this)`).
        ctx.clear_unit_tasks(transporter_id, true);

        if let Some(obtain) = *task_obtain_units {
            ctx.remove_self(obtain);
            *task_obtain_units = None;
        }

        *unit_transporter = None;
        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
        return true;
    };

    let Some(plan) = client_plan(ctx, Some(client_id)) else {
        *task_move = None;
        return true;
    };

    let Some(passenger) = ctx.unit(plan.passenger) else {
        *task_move = None;
        return true;
    };

    let reach = if transporter.unit_type == UnitType::AirTransport {
        0
    } else {
        3
    };

    let in_hold =
        passenger.orders == UnitOrder::Idle && passenger.parent_unit == Some(transporter_id);

    if in_hold {
        // `Execute`: `Access_GetSquaredDistance(transporter, destination) <= distance`.
        if access::squared_distance(transporter.grid, plan.dropoff) <= reach {
            if let Some(site) = find_dropoff(ctx, header.team, passenger.unit_type, plan.dropoff) {
                // The hold is released by `ORDER_ACTIVATE` on the next tick; the
                // client is closed by `transport_cleanup_clients` once it stands
                // on the far shore (the `EventUnitUnloaded` notification does not
                // exist in this port).
                if transport_unload(ctx, transporter_id, plan.passenger, site) {
                    *unload_site = Some(site);
                }
            }

            *transporter_move = None;
        } else if transporter_move.is_none() {
            if let Some(site) =
                transporter_stop_site(ctx, header.team, transporter.unit_type, plan.dropoff)
            {
                let priority = ctx.priority_of(header.id);
                let move_kind =
                    TaskKind::move_to(transporter_id, site, 0, CautionLevel::AvoidAllDamage);
                *transporter_move =
                    Some(ctx.append_task(header.team, Some(header.id), priority, move_kind));
            }
        }

        return true;
    }

    if passenger.hits == 0 {
        *task_move = None;
        return true;
    }

    // `TaskTransport::LoadUnit`: the sea transport stops within
    // `Access_GetApproximateDistance <= 3` of the passenger.
    if access::approximate_distance_points(transporter.grid, plan.pickup) <= reach {
        transport_load(ctx, transporter_id, plan.passenger);
    } else if transporter_move.is_none() {
        if let Some(site) =
            transporter_stop_site(ctx, header.team, transporter.unit_type, plan.pickup)
        {
            let priority = ctx.priority_of(header.id);
            let move_kind =
                TaskKind::move_to(transporter_id, site, 0, CautionLevel::AvoidAllDamage);
            *transporter_move =
                Some(ctx.append_task(header.team, Some(header.id), priority, move_kind));
        }
    }

    true
}

/// `TaskTransport::RemoveUnit` — the transporter is gone; the clients re-request
/// a transporter on their next `TaskMove::Execute`.
pub(crate) fn transport_remove_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::Transport {
        unit_transporter,
        move_tasks,
        task_move,
        ..
    } = kind
    else {
        return;
    };

    if *unit_transporter != Some(unit) {
        return;
    }

    move_tasks.clear();
    *task_move = None;
    *unit_transporter = None;
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// `TaskTransport::RemoveSelf` (`tasktransport.cpp:588`).
pub(crate) fn transport_remove_self(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::Transport {
        unit_transporter,
        task_obtain_units,
        ..
    } = kind
    else {
        return;
    };

    if let Some(transporter) = *unit_transporter {
        ctx.clear_unit_tasks(transporter, true);
    }

    if let Some(obtain) = *task_obtain_units {
        ctx.remove_self(obtain);
    }

    *unit_transporter = None;
    *task_obtain_units = None;
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// `TaskTransport::ChildComplete`/`MoveFinishedCallback` for the transporter's
/// own `TaskMove`.
pub(crate) fn transport_move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    unit: UnitId,
    _result: i8,
) -> bool {
    let TaskKind::Transport {
        unit_transporter,
        transporter_move,
        ..
    } = kind
    else {
        return false;
    };

    if *unit_transporter == Some(unit) {
        *transporter_move = None;
        ctx.remind_move_finished(unit, true);
        return true;
    }

    false
}
