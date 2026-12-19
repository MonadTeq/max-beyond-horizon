//! `TaskCreateBuilding` planning: builder request, material checks and the execute step.
//! The site search lives in [`super::create_building_site`].
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

#[cfg(test)]
pub(crate) use super::create_building_site::{find_build_site_for_task, resource_amount};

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

/// The footprints of the team's `TaskCreateBuilding` plans that are **actively
/// building** (`Task::IsActivelyBuilding`) — the `tasks` loop of
/// `TaskManageBuildings::MarkBuildingAreas` (`taskmanagebuildings.cpp:247-258`).
///
/// A plan that has not started its construction yet is not marked on the oracle's
/// connection/construction maps; only the committed plan's cross is blocked.
pub(crate) fn active_build_footprints(
    manager: &TaskManager,
    team: TeamId,
    exclude: Option<u32>,
) -> Vec<(Point, i16, UnitType)> {
    let mut planned = Vec::new();

    for task in manager.tasks() {
        if task.team != team || Some(task.id) == exclude || !task.kind.is_actively_building() {
            continue;
        }

        if let TaskKind::CreateBuilding {
            unit_type, site, ..
        } = &task.kind
        {
            planned.push((*site, crate::production::footprint(*unit_type), *unit_type));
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
                // assistant, so it is never relocated. A bridge is ordered for an
                // exact crossing cell as well (`TaskManageBuildings::BuildBridge`,
                // `taskmanagebuildings.cpp:111`): relocating it would leave the
                // water gap unbridged.
                if matches!(unit_type, UnitType::Connector | UnitType::Bridge) {
                    create_building_abort(kind, ctx, header);
                    return;
                }

                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));
                let active = active_build_footprints(ctx.tm, header.team, Some(header.id));

                match crate::ai::tasks::build::find_site_for_task(
                    ctx,
                    header.team,
                    unit_type,
                    site,
                    &planned,
                    &active,
                    &[builder_id],
                    manager,
                    header.id,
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
                                )
                            // `AbandonSite`.
                            && ctx.world.is_active_turn(header.team) =>
                        {
                            ctx.halt_building(builder_id);
                            if let TaskKind::CreateBuilding { op_state, .. } = kind {
                                *op_state = create_building_state::MOVING_TO_SITE;
                            }
                        }
                        _ => {}
                    }
                }
            }
            create_building_state::FINISHED | create_building_state::MOVING_OFF_SITE => {
                // `TaskCreateBuilding::Execute` for these two states
                // (`taskcreatebuilding.cpp:843-849`) finishes on the builder's ORDER
                // alone: `builder->GetOrder() == ORDER_AWAIT → Finish()`. The port
                // must also finish when the builder has already been handed to the
                // next plan (`TaskObtainUnits`): the builder then drives that plan
                // (Move) and this plan would wait for an `AWAIT` that the next plan
                // immediately overwrites — the finished building then never reached
                // `TaskManageBuildings::units` and the next plan stalled.
                let builder_idle = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| unit.orders == UnitOrder::Await)
                    .unwrap_or(false);
                let builder_transferred = ctx.tm.unit_task(builder_id) != Some(header.id);

                if builder_idle || builder_transferred {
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

            if manager.is_some() && !matches!(*unit_type, UnitType::Connector | UnitType::Bridge) {
                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));
                let active = active_build_footprints(ctx.tm, header.team, Some(header.id));

                if let Some(new_site) = crate::ai::tasks::build::find_site_for_task(
                    ctx,
                    header.team,
                    *unit_type,
                    *site,
                    &planned,
                    &active,
                    &[unit],
                    *manager,
                    header.id,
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

#[cfg(test)]
#[path = "create_building_plan_tests.rs"]
mod tests;
