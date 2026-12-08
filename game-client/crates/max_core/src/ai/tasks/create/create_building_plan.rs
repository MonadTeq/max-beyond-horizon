//! `TaskCreateBuilding` planning: builder request, material checks, site search and the execute step.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Site selection
// ---------------------------------------------------------------------------

/// The building site is valid: the whole footprint (2×2 or 1×1) is accessible and
/// free of units.
pub(crate) fn is_valid_building_site(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
) -> bool {
    let size = if unit_type.is_quad() { 2 } else { 1 };

    for dy in 0..size {
        for dx in 0..size {
            let grid = Point::new(site.x + dx, site.y + dy);

            if world.map.index(grid.x, grid.y).is_none() {
                return false;
            }

            if crate::access::is_accessible(
                world,
                unit_type,
                team,
                grid,
                crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
            ) == 0
            {
                return false;
            }
        }
    }

    true
}

/// Raw material in a cell (`ResourceMapEntry`): the amount.
pub(crate) fn resource_amount(world: &crate::game::GameState, site: Point) -> i32 {
    if world.map.index(site.x, site.y).is_none() {
        return 0;
    }

    let entry = world.map.resource_at(site.x, site.y);

    i32::from(entry.amount())
}

/// `TaskCreateBuilding::FindBuildSite` — search for a free site nearby.
///
/// C++ builds a construction map before the search: `ClearBuildingAreas` marks
/// every stationary building of the team (`taskmanagebuildings.cpp:308-317`,
/// anything else in the cell hash too) and `ClearPlannedBuildings` marks the
/// footprint of every other `TaskCreateBuilding` that has committed to a site
/// (`:352-374`). The port checks the cell hash for the candidate footprint and
/// excludes the sites of the base's other plans — without the occupancy check a
/// plan could be placed on a cell that was already taken, which is how the AI
/// once put its radar on top of the light vehicle plant.
///
/// `task_id` — the task that searches (its own site is not a blocker); `allowed`
/// — the units that do not block the footprint (the builder and the construction
/// utilities of that site). The ore preference of a mining station is a port
/// addition (the C++ volume search uses the resource survey instead); it is kept
/// unchanged here.
pub(crate) fn find_build_site_for_task(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    origin: Point,
    planned: &[(Point, i16)],
    allowed: &[UnitId],
) -> Option<Point> {
    let site_is_free = |site: Point| {
        crate::production::site_is_free_except(world, unit_type, site, allowed)
            && !planned.iter().any(|(planned_site, planned_size)| {
                crate::production::footprints_overlap(
                    site,
                    crate::production::footprint(unit_type),
                    *planned_site,
                    *planned_size,
                )
            })
    };

    if is_valid_building_site(world, team, unit_type, origin)
        && origin.x >= 0
        && origin.y >= 0
        && site_is_free(origin)
    {
        return Some(origin);
    }

    const RADIUS: i16 = 8;
    let mut best: Option<(i32, Point)> = None;

    let mut y = origin.y - RADIUS;
    while y <= origin.y + RADIUS {
        let mut x = origin.x - RADIUS;
        while x <= origin.x + RADIUS {
            let site = Point::new(x, y);

            if x >= 0
                && y >= 0
                && is_valid_building_site(world, team, unit_type, site)
                && site_is_free(site)
            {
                let score = if unit_type == UnitType::MiningStation {
                    let mut ore = 0;
                    for dy in -1..=2 {
                        for dx in -1..=2 {
                            ore += resource_amount(world, Point::new(x + dx, y + dy));
                        }
                    }
                    ore
                } else {
                    0
                };

                let dx = i32::from(x) - i32::from(origin.x);
                let dy = i32::from(y) - i32::from(origin.y);
                let distance = dx * dx + dy * dy;

                match best {
                    None => best = Some((score * 1000 - distance, site)),
                    Some((best_score, _)) => {
                        if score * 1000 - distance > best_score {
                            best = Some((score * 1000 - distance, site));
                        }
                    }
                }
            }

            x += 1;
        }
        y += 1;
    }

    best.map(|(_, site)| site)
}

/// `TaskManageBuildings::ClearPlannedBuildings` (`taskmanagebuildings.cpp:352`):
/// the footprints of the other `TaskCreateBuilding` tasks of the team.
///
/// Read from the **task manager**, not from `world.ai.task_manager`: inside a task
/// handler the manager is temporarily taken out of the world (the
/// `with_task_manager` idiom).
///
/// A site that is merely planned is included as well (C++ limits the mark to
/// `HasCommittedToSite`): the builder census already counts it, so the cells are
/// taken; excluding them is what keeps two plans of one turn apart.
pub(crate) fn planned_build_footprints(
    manager: &TaskManager,
    team: TeamId,
    exclude: Option<u32>,
) -> Vec<(Point, i16)> {
    let mut planned = Vec::new();

    for task in manager.tasks() {
        if task.team != team || Some(task.id) == exclude {
            continue;
        }

        if let TaskKind::CreateBuilding {
            unit_type, site, ..
        } = &task.kind
        {
            planned.push((*site, crate::production::footprint(*unit_type)));
        }
    }

    planned
}

// ---------------------------------------------------------------------------
// TaskCreateBuilding
// ---------------------------------------------------------------------------

pub(crate) fn create_building_request_builder(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        ..
    } = kind
    else {
        return;
    };

    let builder_type = builder_type_for(*unit_type);
    *op_state = create_building_state::GETTING_BUILDER;

    let priority = ctx.priority_of(header.id);
    let mut obtain = TaskKind::obtain_units(*site);
    obtain_units_add_type(&mut obtain, builder_type);
    ctx.append_task(header.team, Some(header.id), priority, obtain);
}

pub(crate) fn create_building_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    // Snapshot of fields: subsequent calls take `kind` whole, so field
    // borrows must not outlive the read.
    let (unit_type, state_now, builder, manager, site, tasks_empty) = match kind {
        TaskKind::CreateBuilding {
            unit_type,
            op_state,
            builder,
            tasks,
            manager,
            site,
            ..
        } => (
            *unit_type,
            *op_state,
            *builder,
            *manager,
            *site,
            tasks.is_empty(),
        ),
        _ => return,
    };

    if let Some(builder_id) = builder {
        match state_now {
            create_building_state::EVALUATING_SITE | create_building_state::SITE_BLOCKED => {
                if state_now == create_building_state::SITE_BLOCKED && !header.needs_processing {
                    return;
                }

                // `TaskCreateBuilding::FindBuildSite` aborts a connector whose
                // site is no longer valid (`taskcreatebuilding.cpp:971-975`); the
                // connector is ordered for one exact cell by the connection
                // assistant, so it is never relocated.
                if unit_type == UnitType::Connector {
                    create_building_abort(kind, ctx, header);
                    return;
                }

                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));

                match find_build_site_for_task(
                    ctx.world,
                    header.team,
                    unit_type,
                    site,
                    &planned,
                    &[builder_id],
                ) {
                    Some(new_site) => {
                        if let TaskKind::CreateBuilding { site, op_state, .. } = kind {
                            *site = new_site;
                            *op_state = create_building_state::MOVING_TO_SITE;
                        }
                    }
                    None => {
                        if let Some(manager_id) = manager {
                            // `manager->ChangeSite` — ask the manager for another site.
                            ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
                            ctx.remove_self(header.id);
                        } else if let TaskKind::CreateBuilding { op_state, .. } = kind {
                            *op_state = create_building_state::SITE_BLOCKED;
                            ctx.set_processing_needed(header.id, false);
                        }

                        return;
                    }
                }

                create_building_execute(kind, ctx, header, builder_id);
            }
            create_building_state::MOVING_TO_SITE => {
                let await_order = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| {
                        unit.orders == UnitOrder::Await
                            && ctx.tm.unit_task(builder_id) == Some(header.id)
                    })
                    .unwrap_or(false);

                if await_order {
                    create_building_execute(kind, ctx, header, builder_id);
                }
            }
            create_building_state::BUILDING => {
                let unit = ctx.unit(builder_id);
                let is_top = ctx.tm.unit_task(builder_id) == Some(header.id);

                if is_top {
                    match unit {
                        Some(unit) if unit.orders == UnitOrder::Await => {
                            if let TaskKind::CreateBuilding { op_state, .. } = kind {
                                *op_state = create_building_state::MOVING_TO_SITE;
                            }
                        }
                        Some(unit) if unit.state == UnitOrderState::UnitReady => {
                            create_building_activate(kind, ctx, header);
                        }
                        Some(unit)
                            if unit.orders == UnitOrder::Build
                                && unit.state == UnitOrderState::BuildInProgress
                                && crate::ai::ai_is_dangerous_location(
                                    ctx.world,
                                    &unit,
                                    site,
                                    CautionLevel::AvoidNextTurnsFire,
                                ) =>
                        {
                            // `AbandonSite`.
                            if ctx.world.is_active_turn(header.team) {
                                ctx.halt_building(builder_id);
                                if let TaskKind::CreateBuilding { op_state, .. } = kind {
                                    *op_state = create_building_state::MOVING_TO_SITE;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            create_building_state::FINISHED | create_building_state::MOVING_OFF_SITE => {
                let await_order = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| {
                        unit.orders == UnitOrder::Await
                            && ctx.tm.unit_task(builder_id) == Some(header.id)
                    })
                    .unwrap_or(false);

                if await_order {
                    create_building_finish(kind, ctx, header);
                }
            }
            _ => {
                create_building_execute(kind, ctx, header, builder_id);
            }
        }

        return;
    }

    let should_request = unit_type != UnitType::GoldRefinery
        && state_now != create_building_state::GETTING_BUILDER
        && state_now < create_building_state::BUILDING
        && tasks_empty;

    if should_request {
        create_building_request_builder(kind, ctx, header);
    }
}

pub(crate) fn create_building_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        builder,
        building,
        manager,
        tasks,
        ..
    } = kind
    else {
        return;
    };

    let Some(unit_info) = ctx.unit(unit) else {
        return;
    };

    // The construction is complete: the unit stands on the site.
    if unit_info.unit_type == *unit_type
        && unit_info.grid == *site
        && unit_info.orders != UnitOrder::Idle
    {
        *op_state = create_building_state::FINISHED;
        *building = Some(unit);

        ctx.tm.remove_unit_tasks(ctx.world, unit);

        if let Some(manager_id) = *manager {
            ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
            ctx.tm.task_add_unit(ctx.world, manager_id, unit);
        }

        let is_platform = matches!(*unit_type, UnitType::WaterPlatform | UnitType::Bridge);

        if !is_platform {
            ctx.clear_unit_tasks(unit, false);
        }

        if let Some(parent) = header.parent {
            if Some(parent) != *manager {
                ctx.tm.task_child_complete(ctx.world, parent, header.id);
            }
        }

        *manager = None;
        *building = None;
        tasks.clear();

        create_building_finish(kind, ctx, header);

        return;
    }

    if unit_info.unit_type == builder_type_for(*unit_type)
        && builder.is_none()
        && *op_state < create_building_state::BUILDING
    {
        *op_state = create_building_state::GETTING_MATERIALS;
        *builder = Some(unit);
        ctx.attach(header.id, unit);
        ctx.remind_move_finished(unit, false);
    }
}

pub(crate) fn create_building_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        builder,
        manager,
        tasks,
        ..
    } = kind
    else {
        return false;
    };

    if *builder != Some(unit) || !ctx.ready_to_take_orders(unit) {
        return false;
    }

    if task_retreat_from_danger(
        ctx.tm,
        ctx.world,
        header.id,
        unit,
        CautionLevel::AvoidAllDamage,
    ) {
        return true;
    }

    match *op_state {
        create_building_state::MOVING_TO_SITE => {
            if !check_materials(ctx.world, header.team, *unit_type, unit) {
                create_building_request_materials(kind, ctx, header, unit);
                return true;
            }

            let unit_grid = ctx
                .world
                .unit(unit)
                .map(|unit| unit.grid)
                .unwrap_or(Point::ZERO);

            if unit_grid == *site {
                create_building_begin(kind, ctx, header, unit);
            } else {
                let is_connector = *unit_type == UnitType::Connector;
                let minimum_distance = if !tasks.is_empty() && !is_connector {
                    8u16
                } else {
                    0
                };

                *op_state = create_building_state::MOVING_TO_SITE;

                let dx = i32::from(unit_grid.x) - i32::from(site.x);
                let dy = i32::from(unit_grid.y) - i32::from(site.y);

                if dx * dx + dy * dy > i32::from(minimum_distance) {
                    let priority = ctx.priority_of(header.id);
                    let kind_move = TaskKind::move_to(
                        unit,
                        *site,
                        minimum_distance,
                        CautionLevel::AvoidAllDamage,
                    );
                    ctx.append_task(header.team, Some(header.id), priority, kind_move);
                }
            }

            true
        }
        create_building_state::GETTING_MATERIALS => {
            if !check_materials(ctx.world, header.team, *unit_type, unit) {
                create_building_request_materials(kind, ctx, header, unit);
                return true;
            }

            if manager.is_some() && *unit_type != UnitType::Connector {
                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));

                if let Some(new_site) = find_build_site_for_task(
                    ctx.world,
                    header.team,
                    *unit_type,
                    *site,
                    &planned,
                    &[unit],
                ) {
                    *site = new_site;
                }
            }

            *op_state = create_building_state::MOVING_TO_SITE;
            create_building_execute(kind, ctx, header, unit);

            true
        }
        create_building_state::MOVING_OFF_SITE | create_building_state::FINISHED => {
            let await_order = ctx
                .world
                .unit(unit)
                .map(|unit| unit.orders == UnitOrder::Await)
                .unwrap_or(true);

            if await_order {
                create_building_finish(kind, ctx, header);
            }

            true
        }
        _ => true,
    }
}
