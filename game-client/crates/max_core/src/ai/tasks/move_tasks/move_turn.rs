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
        TaskKind::Rendezvous { unit1, unit2, .. } => {
            // `TaskRendezvous::Init` (`taskrendezvous.cpp:208`): both mobile
            // units own the task; a stationary building (speed 0) does not.
            for id in [*unit1, *unit2].into_iter().flatten() {
                let mobile = ctx
                    .unit(id)
                    .map(|info| {
                        info.base_values
                            .get_attribute(crate::unit_values::ATTRIB_SPEED)
                            > 0
                    })
                    .unwrap_or(false);

                if mobile {
                    ctx.attach(header.id, id);
                }
            }

            true
        }
        TaskKind::AssistMove { .. } => {
            assist_move_begin_turn(kind, ctx, header);
            true
        }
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

/// Number of the team's units of a type in the given list that are alive.
fn team_unit_count(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    list: UnitListKind,
    unit_type: UnitType,
) -> i32 {
    ctx.list(list)
        .into_iter()
        .filter(|id| {
            ctx.unit(*id)
                .map(|unit| unit.team == team && unit.unit_type == unit_type && unit.hits > 0)
                .unwrap_or(false)
        })
        .count() as i32
}

/// Pending `TaskCreateUnit` orders of the team for a type
/// (`TaskManager.GetTaskList` scan of `TaskAssistMove::BeginTurn`).
fn pending_create_units(ctx: &TaskCtx<'_>, team: TeamId, unit_type: UnitType) -> i32 {
    ctx.tm
        .tasks()
        .iter()
        .filter(|task| {
            task.team == team
                && matches!(
                    &task.kind,
                    TaskKind::CreateUnit { unit_type: created, .. } if *created == unit_type
                )
        })
        .count() as i32
}

/// `TaskAssistMove::BeginTurn` (`taskassistmove.cpp:93`): keeps a small pool of
/// fast transports ready — an `AIRTRANS` while
/// `count < (land_units + 10) / 20`, an `APC` while
/// `count < (infantry + commandos + 8) / 10`.
///
/// `SEATRANS` is not proactively pooled (it is produced only when a
/// `TaskTransport` needs one).
fn assist_move_begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let team = header.team;
    let centre = Point::new(crate::geo::MAP_WIDTH / 2, crate::geo::MAP_HEIGHT / 2);
    let priority = ctx.priority_of(header.id);

    // `AIRTRANS`: a full transporter already in the pool suppresses the order.
    if crate::ai::build_orders::is_buildable(UnitType::AirTransport) {
        let mut found = false;

        if let TaskKind::AssistMove { transporters } = kind {
            found = transporters.iter().any(|id| {
                ctx.unit(*id)
                    .map(|unit| unit.unit_type == UnitType::AirTransport && unit.storage == 0)
                    .unwrap_or(false)
            });
        }

        if !found {
            let clients = ctx
                .list(UnitListKind::MobileLandSea)
                .into_iter()
                .filter(|id| {
                    ctx.unit(*id)
                        .map(|unit| {
                            unit.team == team
                                && crate::access::unit_type_flags(unit.unit_type)
                                    & crate::enums::unit_flags::MOBILE_LAND_UNIT
                                    != 0
                        })
                        .unwrap_or(false)
                })
                .count() as i32;

            let transports =
                team_unit_count(ctx, team, UnitListKind::MobileAir, UnitType::AirTransport)
                    + pending_create_units(ctx, team, UnitType::AirTransport);

            if transports < (clients + 10) / 20 {
                ctx.append_task(
                    team,
                    Some(header.id),
                    priority,
                    TaskKind::create_unit(UnitType::AirTransport, centre),
                );
            }
        }
    }

    // The amphibious APC for infantry and commandos.
    if crate::ai::build_orders::is_buildable(UnitType::ArmouredPersonnelCarrier) {
        let mut found = false;

        if let TaskKind::AssistMove { transporters } = kind {
            found = transporters.iter().any(|id| {
                ctx.unit(*id)
                    .map(|unit| {
                        unit.unit_type == UnitType::ArmouredPersonnelCarrier && unit.storage == 0
                    })
                    .unwrap_or(false)
            });
        }

        if !found {
            let mut clients = 0;
            let mut transports = 0;

            for id in ctx.list(UnitListKind::MobileLandSea) {
                let Some(unit) = ctx.unit(id) else {
                    continue;
                };

                if unit.team != team {
                    continue;
                }

                match unit.unit_type {
                    UnitType::Infantry | UnitType::Infiltrator => clients += 1,
                    UnitType::ArmouredPersonnelCarrier => transports += 1,
                    _ => {}
                }
            }

            transports += pending_create_units(ctx, team, UnitType::ArmouredPersonnelCarrier);

            if transports < (clients + 8) / 10 {
                ctx.append_task(
                    team,
                    Some(header.id),
                    priority,
                    TaskKind::create_unit(UnitType::ArmouredPersonnelCarrier, centre),
                );
            }
        }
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

/// `TaskRendezvous` — bring two units together
/// (`taskrendezvous.cpp`). `unit1` is the mover (the requestor), `unit2` is the
/// target (the building/truck that supplies the material).
pub(crate) fn rendezvous_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Rendezvous { unit1, unit2, .. } = kind else {
        return;
    };

    let (Some(mover), Some(target)) = (*unit1, *unit2) else {
        rendezvous_finish(ctx, header, *unit1, *unit2);
        return;
    };

    let (Some(mover_info), Some(target_info)) = (ctx.unit(mover), ctx.unit(target)) else {
        rendezvous_finish(ctx, header, Some(mover), Some(target));
        return;
    };

    // `Task_IsAdjacent(&*unit2, unit1->grid_x, unit1->grid_y)` — footprint-aware:
    // a 2×2 building is adjacent from all of its border cells.
    if crate::ai::task::task_is_adjacent(&target_info, mover_info.grid.x, mover_info.grid.y) {
        rendezvous_finish(ctx, header, Some(mover), Some(target));
        return;
    }

    if mover_info.orders != UnitOrder::Await {
        return;
    }

    let Some(site) = rendezvous_site(ctx, &mover_info, &target_info) else {
        return;
    };

    let priority = ctx.priority_of(header.id);
    let kind_move = TaskKind::move_to(mover, site, 0, CautionLevel::AvoidAllDamage);
    ctx.append_task(header.team, Some(header.id), priority, kind_move);
}

/// `TaskRendezvous::Finish` (`taskrendezvous.cpp`): detach both units, run the
/// parent callback, then drop this task.
fn rendezvous_finish(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    mover: Option<UnitId>,
    target: Option<UnitId>,
) {
    for unit in [mover, target].into_iter().flatten() {
        ctx.detach(header.id, unit, false);
    }

    if let Some(parent) = header.parent {
        if ctx.tm.has_task(parent) {
            ctx.tm.task_child_complete(ctx.world, parent, header.id);
        }
    }

    ctx.remove_self(header.id);
}

/// `TaskRendezvous_SearchLocation` (`taskrendezvous.cpp:27`): the accessible
/// cell next to the target's footprint, closest to the mover. The oracle scans a
/// small ring around the target (range 3 for a building, 2 for a unit,
/// `taskrendezvous.cpp:35`); here the border ring of the footprint is scanned,
/// which is exactly the adjacent set the finish check tests.
fn rendezvous_site(ctx: &TaskCtx<'_>, mover: &UnitInfo, target: &UnitInfo) -> Option<Point> {
    let size = if target.is_quad() { 2 } else { 1 };
    let mut best: Option<(i32, Point)> = None;

    for y in (target.grid.y - 1)..=(target.grid.y + size) {
        for x in (target.grid.x - 1)..=(target.grid.x + size) {
            // Inside the target's own footprint.
            if x >= target.grid.x
                && x < target.grid.x + size
                && y >= target.grid.y
                && y < target.grid.y + size
            {
                continue;
            }

            let site = Point::new(x, y);

            if site.x < 0
                || site.y < 0
                || site.x >= crate::geo::MAP_WIDTH
                || site.y >= crate::geo::MAP_HEIGHT
            {
                continue;
            }

            let reachable = crate::pathfinding::find_ground_path(
                ctx.world,
                mover,
                site,
                access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                0,
            )
            .is_some()
                || crate::pathfinding::find_ground_path(
                    ctx.world,
                    mover,
                    site,
                    access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
                    0,
                )
                .is_some();

            if !reachable {
                continue;
            }

            let distance = crate::access::squared_distance(mover.grid, site);

            if best.map(|(best, _)| distance < best).unwrap_or(true) {
                best = Some((distance, site));
            }
        }
    }

    best.map(|(_, site)| site)
}
