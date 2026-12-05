//! Transport client plans, drop-off and cleanup.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

/// Whether the move task is still a client of its `TaskTransport`.
pub(crate) fn transport_client_registered(
    ctx: &TaskCtx<'_>,
    client: u32,
    transport_task: Option<u32>,
) -> bool {
    match transport_task.and_then(|id| ctx.tm.task(id)) {
        Some(task) => {
            matches!(&task.kind, TaskKind::Transport { move_tasks, .. } if move_tasks.contains(&client))
        }
        None => false,
    }
}

/// `ORDER_IDLE` with a transporter parent — the passenger is in the hold.
pub(crate) fn passenger_in_hold(
    ctx: &TaskCtx<'_>,
    passenger: UnitId,
    state: &crate::ai::tasks::MoveState,
) -> bool {
    let Some(info) = ctx.unit(passenger) else {
        return false;
    };

    if info.orders != UnitOrder::Idle {
        return false;
    }

    let Some(parent) = info.parent_unit else {
        return false;
    };

    if let Some(task) = state.transport_task.and_then(|id| ctx.tm.task(id)) {
        if let TaskKind::Transport {
            unit_transporter, ..
        } = &task.kind
        {
            return *unit_transporter == Some(parent);
        }
    }

    ctx.unit(parent)
        .map(|unit| is_transporter_type(unit.unit_type))
        .unwrap_or(false)
}

/// The current client of a transport task.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ClientPlan {
    pub(crate) passenger: UnitId,
    pub(crate) pickup: Point,
    pub(crate) dropoff: Point,
}

/// Reads the transport data of a client `TaskMove`.
pub(crate) fn client_plan(ctx: &TaskCtx<'_>, client: Option<u32>) -> Option<ClientPlan> {
    let task = ctx.tm.task(client?)?;

    let TaskKind::Move(state) = &task.kind else {
        return None;
    };

    if !state.transport_needed {
        return None;
    }

    Some(ClientPlan {
        passenger: state.unit?,
        pickup: state.transport_waypoint,
        dropoff: state.passenger_destination,
    })
}

/// Clears the transport phase of a delivered client and lets its `TaskMove`
/// continue to the real destination.
pub(crate) fn clear_client_transport(ctx: &mut TaskCtx<'_>, client: u32) {
    let Some(passenger) = client_plan(ctx, Some(client)).map(|plan| plan.passenger) else {
        return;
    };

    if let Some(task) = ctx.tm.task_mut(client) {
        if let TaskKind::Move(state) = &mut task.kind {
            state.transport_needed = false;
            state.transport_loaded = false;
            state.transporter_unit_type = None;
            state.transport_task = None;
            state.destination = state.final_destination;
        }
    }

    ctx.remind_move_finished(passenger, true);
}

/// Drops stale clients and closes the clients delivered on the far shore
/// (C++ `TaskTransport::ChildComplete`/`EventUnitUnloaded` without the events).
pub(crate) fn transport_cleanup_clients(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>) {
    let TaskKind::Transport {
        move_tasks,
        task_move,
        unload_site,
        ..
    } = kind
    else {
        return;
    };

    let mut keep = Vec::new();

    for client in move_tasks.iter().copied() {
        let Some(plan) = client_plan(ctx, Some(client)) else {
            // The client finished or no longer needs a transporter.
            continue;
        };

        let Some(info) = ctx.unit(plan.passenger) else {
            continue;
        };

        if info.hits == 0 {
            continue;
        }

        let in_hold = info.orders == UnitOrder::Idle && info.parent_unit.is_some();

        // Released by `UnitsManager_ActivateUnit` on the cell the unload order set.
        if !in_hold && *unload_site == Some(info.grid) {
            *unload_site = None;
            clear_client_transport(ctx, client);
            continue;
        }

        keep.push(client);
    }

    *move_tasks = keep;

    if task_move
        .map(|id| !move_tasks.contains(&id))
        .unwrap_or(false)
    {
        *task_move = None;
    }

    if task_move.is_none() {
        *task_move = move_tasks.first().copied();
    }
}

/// The nearest client (`TaskTransport::ChooseNewTask`).
pub(crate) fn transport_choose_client(
    ctx: &TaskCtx<'_>,
    transporter: UnitId,
    clients: &[u32],
) -> Option<u32> {
    let position = ctx.unit(transporter)?.grid;
    let mut best: Option<(u32, i32)> = None;

    for client in clients {
        let Some(plan) = client_plan(ctx, Some(*client)) else {
            continue;
        };

        let target = ctx
            .unit(plan.passenger)
            .map(|unit| unit.grid)
            .unwrap_or(plan.pickup);
        let distance = access::squared_distance(position, target);

        if best
            .map(|(_, best_distance)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((*client, distance));
        }
    }

    best.map(|(client, _)| client)
}

/// A cell the transporter can stand on near `near` — the sea-side stop for a
/// boarding/drop-off cell (C++ uses a `TransporterMap` for this; the port takes
/// the nearest water/coast cell reachable by the transporter).
pub(crate) fn transporter_stop_site(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    transporter_type: UnitType,
    near: Point,
) -> Option<Point> {
    for radius in 0..=3i16 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if radius > 0 && dx.abs() != radius && dy.abs() != radius {
                    continue;
                }

                let site = Point::new(near.x.wrapping_add(dx), near.y.wrapping_add(dy));

                if !is_inside_map(site) || !can_stand(ctx.world, transporter_type, site) {
                    continue;
                }

                if access::is_accessible(
                    ctx.world,
                    transporter_type,
                    team,
                    site,
                    access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) == 0
                {
                    continue;
                }

                return Some(site);
            }
        }
    }

    None
}

/// A free cell for the passenger around the planned drop-off
/// (`TaskTransport_FinishTransport`: "unit in the way" handling reduced to the
/// nearest free cell instead of `AiPlayer::ClearZone`).
pub(crate) fn find_dropoff(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    passenger_type: UnitType,
    site: Point,
) -> Option<Point> {
    for radius in 0..=2i16 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if radius > 0 && dx.abs() != radius && dy.abs() != radius {
                    continue;
                }

                let candidate = Point::new(site.x.wrapping_add(dx), site.y.wrapping_add(dy));

                if !is_inside_map(candidate) {
                    continue;
                }

                // `is_accessible` blames occupied cells as well, so a free and
                // enterable cell is the `TaskTransport_FinishTransport` condition.
                if access::is_accessible(
                    ctx.world,
                    passenger_type,
                    team,
                    candidate,
                    access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) == 0
                {
                    continue;
                }

                return Some(candidate);
            }
        }
    }

    None
}
