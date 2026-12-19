//! `TaskCreateBuilding` on-site work: begin, materials, finish, abort and builder handover.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskCreateBuilding::BeginBuilding`.
pub(crate) fn create_building_begin(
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
        manager,
        tasks,
        ..
    } = kind
    else {
        return;
    };

    if !tasks.is_empty() {
        return;
    }

    *op_state = create_building_state::BUILDING;

    let turns_left = task_estimate_turns_till_mission_end(ctx.world);
    let needed_turns = turns_to_build(ctx.world, header.team, *unit_type);

    if turns_left < needed_turns {
        create_building_abort(kind, ctx, header);
        return;
    }

    if !ctx.accessible(
        *unit_type,
        header.team,
        *site,
        crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
    ) {
        create_building_abort(kind, ctx, header);
        return;
    }

    let parent_needed = header
        .parent
        .map(|parent| {
            ctx.tm
                .task(parent)
                .map(|task| task.is_needed(ctx.tm))
                .unwrap_or(false)
        })
        .unwrap_or(true);

    if !parent_needed {
        create_building_abort(kind, ctx, header);
        return;
    }

    if ctx.tm.unit_task(unit) != Some(header.id) {
        *op_state = create_building_state::MOVING_TO_SITE;
        return;
    }

    let dangerous = ctx
        .unit(unit)
        .map(|info| {
            crate::ai::ai_is_dangerous_location(
                ctx.world,
                &info,
                *site,
                CautionLevel::AvoidNextTurnsFire,
            )
        })
        .unwrap_or(false);

    if dangerous {
        task_retreat_from_danger(
            ctx.tm,
            ctx.world,
            header.id,
            unit,
            CautionLevel::AvoidNextTurnsFire,
        );
        *op_state = create_building_state::MOVING_TO_SITE;
        return;
    }

    if !check_materials(ctx.world, header.team, *unit_type, unit) {
        create_building_request_materials(kind, ctx, header, unit);
        return;
    }

    // The site was searched some turns ago. The builder's own cell, its site
    // utilities and nothing else may stand there now; another plan that started
    // in between is a blocker, so the site is searched again instead of laying
    // this building on top of it (the "radar over the light plant" defect).
    let mut allowed = vec![unit];
    allowed.extend(crate::production::construction_utilities_at(
        ctx.world,
        header.team,
        *unit_type,
        *site,
        unit,
    ));

    if !crate::production::site_is_free_except(ctx.world, header.team, *unit_type, *site, &allowed)
    {
        // A connector is ordered for one exact cell (`MakeConnectors`). The oracle's
        // `FindBuildSite` aborts it on an invalid cell (`taskcreatebuilding.cpp:971-975`),
        // but an occupied cell is transient (a unit in the way, another plan that has
        // just started): keep the plan and retry next turn instead of dropping the
        // connection and leaving the detached building in its own complex (S1 of
        // ai-disconnected-base-oracle.md §3.3).
        if matches!(*unit_type, UnitType::Connector | UnitType::Bridge) {
            *op_state = create_building_state::MOVING_TO_SITE;
            return;
        }

        let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));
        let active = active_build_footprints(ctx.tm, header.team, Some(header.id));

        match crate::ai::tasks::build::find_site_for_task(
            ctx,
            header.team,
            *unit_type,
            *site,
            &planned,
            &active,
            &allowed,
            *manager,
            header.id,
        ) {
            Some(new_site) => {
                if let TaskKind::CreateBuilding { site, op_state, .. } = kind {
                    *site = new_site;
                    *op_state = create_building_state::MOVING_TO_SITE;
                }
            }
            None => create_building_abort(kind, ctx, header),
        }

        return;
    }

    if !ctx.world.is_active_turn(header.team) {
        return;
    }

    // The oracle's 2× trigger plus the owner's profit-or-stock ladder
    // (`docs/analysis/construction-acceleration.md` §3.2): the builder takes the
    // raw the chosen rate needs and builds accelerated while the complex is
    // flush or its material profit is high.
    let build_rate = create_building_build_rate(ctx.world, header.team, unit, *unit_type);

    ctx.build_order(unit, *unit_type, *site, build_rate);

    let _ = (manager, builder);
}

/// `TaskCreateBuilding::CheckMaterials`'s fetch request
/// (`taskcreatebuilding.cpp:1070-1078`): the builder is short of raw material, so
/// `TaskGetMaterials(this, *builder, resource_demand)` is appended and the builder
/// walks to the base's storage to fill its cargo.
///
/// The oracle appends a task on every failed check; the port keeps one per
/// construction (the task removes itself once the cargo is on hand), which avoids
/// a pile of duplicate fetch tasks for the same builder.
pub(crate) fn create_building_request_materials(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    builder: UnitId,
) {
    let TaskKind::CreateBuilding { unit_type, .. } = kind else {
        return;
    };

    let unit_type = *unit_type;

    let already_requested = ctx.tm.tasks().iter().any(|task| {
        task.parent == Some(header.id) && matches!(task.kind, TaskKind::GetMaterials { .. })
    });

    if already_requested {
        return;
    }

    let Some(builder_info) = ctx.unit(builder) else {
        return;
    };

    // The fetch follows the rate the construction will start at
    // (`docs/analysis/construction-acceleration.md` §3.3). `TaskGetMaterials`
    // compares the requestor's cargo with `materials_needed` and transfers
    // `materials_needed - storage` (`misc/supply.rs`), so it takes the **whole**
    // demand of the chosen rate, as in the oracle
    // (`TaskGetMaterials(this, *builder, resource_demand)`).
    let rate = create_building_build_rate(ctx.world, header.team, builder, unit_type);
    let demand = construction_demand(ctx.world, &builder_info, unit_type, rate);

    if i32::from(builder_info.storage) >= demand {
        return;
    }

    let priority = ctx.priority_of(header.id);
    let resource = GetResourceState {
        requestor: Some(builder),
        ..GetResourceState::default()
    };
    let child = TaskKind::GetMaterials {
        resource,
        materials_needed: demand.min(i32::from(u16::MAX)) as u16,
    };

    ctx.append_task(header.team, Some(header.id), priority, child);
}

/// `TaskCreateBuilding::Finish` (`taskcreatebuilding.cpp:317-360`).
///
/// Besides the cleanup the oracle hands the completed building over to the base
/// manager — `AddUnit(*building)` (`:326-334`), which reaches
/// `TaskManageBuildings::AddUnit` (`:2168`) and appends the unit to its `units`
/// list. That list is the **only** way the base learns about a building after
/// the first turn (`AiPlayer::AddBuilding` runs inside `need_init`,
/// `aiplayer.cpp:2343-2348`), and `PlanNextBuildJob` returns immediately while it
/// is empty (`taskmanagebuildings.cpp:1011`). Without the handover an AI base
/// finished its first mining station and then planned nothing at all: every
/// strategy (light plant, heavy plant, air plant, shipyard, training hall,
/// habitat, greenhouse, research) is reached through that list.
pub(crate) fn create_building_finish(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        tasks,
        builder,
        building,
        manager,
        ..
    } = kind
    else {
        return;
    };

    *op_state = create_building_state::FINISHED;

    // `Finish`: `if (building && building->GetOrder() != ORDER_IDLE &&
    // building->GetOrder() != ORDER_AWAIT_SCALING) AddUnit(*building);` — the
    // tracked building, or the one standing on the site when the task never got
    // the handover (the builder leaves before the grow animation ends).
    //
    // Deviation: the port registers the building even when it is still
    // `ORDER_AWAIT_SCALING` or already `ORDER_IDLE`. The C++ guard relies on a
    // later `TaskActivate` handover (`taskactivate.cpp:263`), and the port's
    // activate path only hands over a building that is no longer idle/scaling —
    // so keeping the guard would lose such a building from the manager for good,
    // and with it the whole strategy branch of `PlanNextBuildJob`.
    let completed = (*building).or_else(|| {
        ctx.world.units_at(*site).iter().copied().find(|id| {
            ctx.world
                .unit(*id)
                .map(|unit| unit.team == header.team && unit.unit_type == *unit_type)
                .unwrap_or(false)
        })
    });

    if let (Some(manager_id), Some(building_id)) = (*manager, completed) {
        ctx.tm.task_add_unit(ctx.world, manager_id, building_id);
    }

    if let Some(builder_id) = *builder {
        // `TaskCreateBuilding::Finish` (`taskcreatebuilding.cpp:335-350`): remove
        // **this** task from the builder (`builder->RemoveTask(this)`) and only when
        // the builder has no task left clear its queue and remind it available. The
        // previous `clear_unit_tasks` dropped *every* task of the builder, so a
        // builder that the next plan had already obtained (`TaskObtainUnits`) lost
        // that plan's task, and the plan waited for a builder forever.
        ctx.detach(header.id, builder_id, false);

        if ctx.tm.unit_task(builder_id).is_none() {
            ctx.clear_unit_tasks(builder_id, false);
        }
    }

    for task in tasks.iter() {
        ctx.tm.task_remove_self(ctx.world, *task);
    }
    tasks.clear();

    *builder = None;
    *building = None;
    *manager = None;

    if let Some(parent) = header.parent {
        ctx.tm.task_child_complete(ctx.world, parent, header.id);
    }

    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// `TaskCreateBuilding::Abort`.
pub(crate) fn create_building_abort(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::CreateBuilding {
        op_state,
        tasks,
        builder,
        manager,
        ..
    } = kind
    else {
        return;
    };

    *op_state = create_building_state::FINISHED;

    if let Some(manager_id) = *manager {
        ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
    }

    if let Some(parent) = header.parent {
        if Some(parent) != *manager {
            ctx.tm.task_child_complete(ctx.world, parent, header.id);
        }
    }

    ctx.set_parent(header.id, None);
    *manager = None;

    for task in tasks.iter() {
        ctx.tm.task_remove_self(ctx.world, *task);
    }
    tasks.clear();

    if let Some(builder_id) = *builder {
        ctx.clear_unit_tasks(builder_id, false);
    }
    *builder = None;

    let _ = op_state;
    ctx.remove_self(header.id);
}

/// `TaskCreateBuilding::Activate` (`taskcreatebuilding.cpp:912`) —
/// **builder exit from the site** via `TaskActivate` (`taskactivate.cpp:104`).
///
/// C++: `Activate` takes the site from `builder->GetParent()` into `building`
/// (`building->AddTask(this)`), sets `op_state = CREATE_BUILDING_STATE_MOVING_OFF_SITE`
/// and attaches `TaskActivate(builder, this, building)`; `TaskActivate::Activate`
/// itself searches the first passable cell around the building
/// (`Access_IsAccessible`) and issues `ORDER_ACTIVATE`/`ORDER_STATE_IN_TRANSITION`
/// to the builder (for the player the same is done by a click,
/// `game_manager.cpp:6879`). The task completes later — in `EndTurn`/`Execute`
/// when `builder->GetOrder() == ORDER_AWAIT` (`taskcreatebuilding.cpp:847-854`),
/// i.e. after the building unfolds (`UnitsManager_BuildingReady` waits for the
/// builder to leave); `Finish` hands the completed building over through
/// `AddUnit` when it is no longer idle (`taskcreatebuilding.cpp:317-344`).
pub(crate) fn create_building_activate(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let (unit_type, site, builder, tracked_building, manager) = match kind {
        TaskKind::CreateBuilding {
            unit_type,
            site,
            builder,
            building,
            manager,
            ..
        } => (*unit_type, *site, *builder, *building, *manager),
        _ => return,
    };

    let Some(builder_id) = builder else {
        return;
    };

    // The builder is still on the site (`ORDER_BUILD`/`UNIT_READY`, the building
    // `ORDER_IDLE`/`BUILDING_READY`) — issue the exit order once; after that
    // wait until it leaves the 2×2 footprint (`TaskActivate_IsComplete`).
    if crate::production::builder_awaiting_exit(ctx.world, builder_id).is_some() {
        // `building = builder->GetParent()` (`taskcreatebuilding.cpp:914`) and
        // `building->AddTask(this)` (`:916-918`): the site is tracked from here
        // on so that the finished building can be handed over.
        let building_id =
            tracked_building.or_else(|| ctx.unit(builder_id).and_then(|unit| unit.parent_unit));

        if let TaskKind::CreateBuilding {
            op_state, building, ..
        } = kind
        {
            *op_state = create_building_state::MOVING_OFF_SITE;
            *building = building_id;
        }

        if let Some(building_id) = building_id {
            if ctx.tm.unit_task(building_id) != Some(header.id) {
                ctx.attach(header.id, building_id);
            }
        }

        if crate::unit_order::issue_builder_exit(ctx.world, builder_id) {
            return;
        }

        // C++ asks to clear the zone (`TaskActivate`: `AiPlayer_Teams[...].ClearZone`)
        // and retries next turn — the port has no zones (P5/P7).
        ctx.remind_turn_end(header.id, true);

        return;
    }

    // `TaskCreateBuilding::Finish` (`taskcreatebuilding.cpp:317`): the building
    // is taken from the site, a dead one aborts the task, and a building that
    // is no longer idle is handed over through `AddUnit`.
    let building_id = tracked_building.or_else(|| {
        ctx.world.units_at(site).iter().copied().find(|id| {
            ctx.world
                .unit(*id)
                .map(|unit| unit.unit_type == unit_type && unit.team == header.team)
                .unwrap_or(false)
        })
    });

    if let Some(building_id) = building_id {
        if let TaskKind::CreateBuilding { building, .. } = kind {
            *building = Some(building_id);
        }

        let is_alive = ctx
            .world
            .unit(building_id)
            .map(|unit| unit.hits > 0)
            .unwrap_or(false);

        if !is_alive {
            create_building_abort(kind, ctx, header);

            return;
        }

        let is_handover = ctx
            .world
            .unit(building_id)
            .map(|unit| {
                unit.unit_type == unit_type
                    && unit.grid == site
                    && unit.orders != UnitOrder::Idle
                    && unit.orders != UnitOrder::AwaitScaling
            })
            .unwrap_or(false);

        if is_handover {
            create_building_add_unit(kind, ctx, header, building_id);

            return;
        }
    }

    if let Some(manager_id) = manager {
        ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
    }

    if let Some(parent) = header.parent {
        ctx.tm.task_child_complete(ctx.world, parent, header.id);
    }

    ctx.clear_unit_tasks(builder_id, false);
    ctx.remove_self(header.id);
}
