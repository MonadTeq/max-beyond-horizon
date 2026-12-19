//! Move task search and execution.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskMove
// ---------------------------------------------------------------------------
/// Whether the unit reached the point within `minimum_distance` (squared distance).
pub(crate) fn is_at_destination(
    ctx: &TaskCtx<'_>,
    unit: UnitId,
    destination: Point,
    minimum_distance: u16,
) -> bool {
    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    let dx = i32::from(info.grid.x) - i32::from(destination.x);
    let dy = i32::from(info.grid.y) - i32::from(destination.y);

    dx * dx + dy * dy <= i32::from(minimum_distance)
}

/// `TaskMove::Finished(result)` — notify the parent and remove the task.
pub(crate) fn move_finished_self(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    result: i8,
) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    let unit = state.unit;

    if let Some(unit_id) = unit {
        ctx.detach(header.id, unit_id, false);
    }

    if let (Some(parent), Some(unit_id)) = (header.parent, unit) {
        if ctx.tm.has_task(parent) {
            ctx.tm
                .task_move_finished(ctx.world, parent, unit_id, result);
        }
    }

    state.unit = None;
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// `TaskMove::Search(mode)` — path or "already in range".
pub(crate) fn move_search(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    _mode: bool,
) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    let Some(unit_id) = state.unit else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(info) = ctx.unit(unit_id) else {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_CANCELLED);
        return;
    };

    let dx = i32::from(state.destination.x) - i32::from(info.grid.x);
    let dy = i32::from(state.destination.y) - i32::from(info.grid.y);

    if dx * dx + dy * dy <= i32::from(state.minimum_distance) {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_ALREADY_IN_RANGE);
        return;
    }

    // `passenger->move_to_grid = destination_waypoint; move_order_issued = true;
    //  passenger->path = path; UnitsManager_SetNewOrder(ORDER_MOVE, …)`.
    state.passenger_waypoint = state.destination;
    state.move_order_issued = true;

    if let Some(mut info) = ctx.unit(unit_id) {
        info.ai_state_bits &= !crate::enums::AI_STATE_NO_RETREAT;
        ctx.write_unit(unit_id, info);
    }

    let mut data = ctx.order_data(unit_id);
    data.move_to = state.destination;
    ctx.set_order_data(unit_id, data);

    if let Some(mut info) = ctx.unit(unit_id) {
        info.target_grid = state.destination;
        ctx.write_unit(unit_id, info);
    }

    ctx.set_new_order(unit_id, UnitOrder::Move, UnitOrderState::Init);
    state.started = true;
}

/// `TaskMove::RetryMove` — repeat the order to the same point.
pub(crate) fn retry_move(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    let Some(unit_id) = state.unit else { return };
    if ctx.unit(unit_id).is_none() {
        return;
    }

    let mut data = ctx.order_data(unit_id);
    data.move_to = state.destination;
    ctx.set_order_data(unit_id, data);

    ctx.set_new_order(unit_id, UnitOrder::Move, UnitOrderState::Init);
}

/// `TaskMove::Execute(unit)` — completing the next leg.
pub(crate) fn move_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::Move(state) = kind else {
        return false;
    };

    if state.unit != Some(unit) {
        return false;
    }

    let Some(info) = ctx.unit(unit) else {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_CANCELLED);
        return true;
    };

    // ---- transport phase (`TaskMove::AttemptTransport`) -------------------
    //
    // A land passenger that cannot reach the destination on the ground boards a
    // `TaskTransport` first: it walks to the boarding cell (`transport_waypoint`),
    // waits in the transporter's hold and continues from the drop-off cell
    // (`passenger_destination`) once released. The delivery is detected even while
    // the unit is in the hold and therefore not ready for orders, so this runs
    // before the readiness check.
    if state.transport_needed {
        let loaded = passenger_in_hold(ctx, unit, state);

        if loaded {
            state.transport_loaded = true;
            return false;
        }

        if state.transport_loaded {
            // Carried and released, or already standing on the far shore: the
            // rest of the move is an ordinary ground move.
            state.transport_loaded = false;
            state.transport_needed = false;
            state.transporter_unit_type = None;
            state.transport_task = None;
            state.destination = state.final_destination;
        } else {
            // Waiting at the boarding cell: the transporter picks the unit up.
            if !transport_client_registered(ctx, header.id, state.transport_task) {
                state.transport_task = transport_request(
                    ctx,
                    header,
                    unit,
                    state.transporter_unit_type,
                    state.transport_waypoint,
                );
            }

            if ctx.ready_to_take_orders(unit)
                && !is_at_destination(ctx, unit, state.destination, state.minimum_distance)
            {
                retry_move(kind, ctx);
            }

            // No self-reminder: the transporter reminds the passenger when it is
            // loaded/released and `AiPlayer::BeginTurn` polls every unit with a
            // task, so re-queueing here would spin inside `ExecuteReminders`.
            return true;
        }
    } else if state.transporter_unit_type.is_none()
        && is_land_passenger(&info)
        && ctx.ready_to_take_orders(unit)
    {
        // `TaskMove::AttemptTransport` on a failed full path: split the trip at
        // the water and request the cheapest delivery (transport or bridges).
        if let Some(route) = transport_route(ctx.world, ctx.tm, &info, state.destination) {
            if route.delivery == super::delivery::DeliveryMode::Bridge {
                // Drive + bridge: order the bridge cells and wait for the
                // engineer. The task re-plans every turn; once the bridge
                // connects the shores the ordinary ground path succeeds and the
                // unit continues to its real destination.
                super::delivery::request_bridges(ctx, header, &route.bridge_sites);
                return true;
            }

            if let Some(factory) = route.factory {
                // The chosen mode needs a factory the team does not own yet:
                // plan it through the construction manager (the oracle's
                // `TaskObtainUnits` → `TaskCreateUnit` → `TaskCreateBuilding`
                // chain, `taskobtainunits.cpp:295`).
                crate::ai::tasks::build::request_delivery_factory(
                    ctx,
                    header.team,
                    factory,
                    crate::ai::task::TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                );
            }

            state.final_destination = state.destination;
            state.transport_waypoint = route.pickup;
            state.passenger_destination = route.dropoff;
            state.transporter_unit_type = Some(route.transporter);
            state.transport_needed = true;
            state.transport_loaded = false;
            state.destination = route.pickup;
            state.transport_task =
                transport_request(ctx, header, unit, Some(route.transporter), route.pickup);

            if !is_at_destination(ctx, unit, state.destination, state.minimum_distance) {
                retry_move(kind, ctx);
            }

            return true;
        }
    }

    if !ctx.ready_to_take_orders(unit) {
        return false;
    }

    // Attack along the way (C++ `AiAttack_EvaluateAttack`).
    let is_computer =
        ctx.world.teams[info.team.0 as usize].team_type == crate::team::TeamKind::Computer;

    if is_computer
        && info.ammo > 0
        && crate::ai::attack::evaluate_attack(
            ctx.tm,
            ctx.world,
            unit,
            state.caution_level != CautionLevel::None,
        )
    {
        return true;
    }

    if is_at_destination(ctx, unit, state.destination, state.minimum_distance) {
        move_finished_self(kind, ctx, header, TASKMOVE_RESULT_SUCCESS);
        return true;
    }

    // Shot reserve (C++ `Task_ShouldReserveShot`) — wait, do not move.
    if state.caution_level != CautionLevel::None {
        let grid = ctx.unit(unit).map(|info| info.grid).unwrap_or(Point::ZERO);
        if let Some(info) = ctx.unit(unit) {
            if task_should_reserve_shot(ctx.world, &info, grid) {
                let rounds = info
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
                let unit_speed = info
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED);

                if rounds > 0 && i32::from(info.speed) <= (unit_speed + rounds - 1) / rounds {
                    return false;
                }
            }
        }
    }

    // `RetryMove` + `RemindMoveFinished` (wait for the unit's next turn).
    retry_move(kind, ctx);
    ctx.remind_move_finished(unit, true);
    let _ = TASK_PRIORITY_MOVE;

    true
}

/// `TaskMove::RemoveUnit` — cancel.
pub(crate) fn move_remove_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::Move(state) = kind else {
        return;
    };

    if state.unit != Some(unit) {
        return;
    }

    move_finished_self(kind, ctx, header, TASKMOVE_RESULT_CANCELLED);
}

// ---------------------------------------------------------------------------
// TaskMoveHome
// ---------------------------------------------------------------------------

/// Target building for retreating home (`TaskMoveHome::EndTurn`): the nearest
/// team building with `storage` or `ORDER_AWAIT`.
pub(crate) fn home_site(
    ctx: &TaskCtx<'_>,
    team: crate::team::TeamId,
    from: Point,
) -> Option<Point> {
    let mut best: Option<(i32, Point)> = None;

    for id in ctx.list(UnitListKind::Stationary) {
        let Some(unit) = ctx.unit(id) else { continue };
        if unit.team != team || unit.orders == UnitOrder::Idle {
            continue;
        }

        let dx = i32::from(unit.grid.x) - i32::from(from.x);
        let dy = i32::from(unit.grid.y) - i32::from(from.y);
        let distance = dx * dx + dy * dy;

        if best
            .map(|(best_distance, _)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((distance, unit.grid));
        }
    }

    best.map(|(_, grid)| grid)
}
