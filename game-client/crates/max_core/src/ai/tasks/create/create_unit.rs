//! `TaskCreateUnit`: per-turn production flow, material wait and unit handover.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskCreateUnit
// ---------------------------------------------------------------------------

pub(crate) fn create_unit_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::CreateUnit {
        unit_type,
        site,
        op_state,
        builder,
    } = kind
    else {
        return;
    };

    if *op_state == create_unit_state::INITIALIZING {
        let builder_type = builder_type_for(*unit_type);

        // Recursion guard: a builder that "builds itself"
        // (`CONSTRCT`/`MASTER_BUILDER`) is not produced by a factory — the task
        // is removed (in C++ such a request is cut off by `Builder_GetBuilderType`).
        if builder_type == *unit_type {
            *op_state = create_unit_state::FINISHED;
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            return;
        }

        let priority = ctx.priority_of(header.id);

        let mut obtain = TaskKind::obtain_units(*site);
        obtain_units_add_type(&mut obtain, builder_type);
        ctx.append_task(header.team, Some(header.id), priority, obtain);

        *op_state = create_unit_state::OBTAINING_BUILDER;
    }

    if *op_state == create_unit_state::WAITING_FOR_MATERIALS {
        if let Some(builder_id) = *builder {
            create_unit_wait_for_materials(ctx, header, *unit_type, builder_id, op_state);
        }
    }

    if *op_state == create_unit_state::BUILDING {
        if let Some(builder_id) = *builder {
            let ready = ctx
                .world
                .unit(builder_id)
                .map(|unit| unit.state == UnitOrderState::UnitReady)
                .unwrap_or(false);

            if ready {
                *op_state = create_unit_state::ACTIVATING;
            }
        }
    }

    // `TaskCreateUnit::BeginTurn` (`taskcreateunit.cpp:147-155`): a factory in
    // `ORDER_STATE_UNIT_READY` gets `TaskActivate` for the ready unit, and it
    // exits the factory (`UnitsManager_ActivateUnit`). The port issues the same order
    // directly ([`crate::unit_order::issue_factory_exit`]). As soon as the factory
    // releases the unit (no longer `ORDER_BUILD`+`UNIT_READY`), the task completes —
    // then the unit is led by normal tasks (`AiPlayer::AddMilitaryUnit`,
    // `FindTaskForUnit`), as in C++ `TaskCreateUnit::AddUnit`.
    if *op_state == create_unit_state::ACTIVATING {
        if let Some(builder_id) = *builder {
            let waiting = ctx
                .world
                .unit(builder_id)
                .map(|unit| {
                    unit.orders == UnitOrder::Build && unit.state == UnitOrderState::UnitReady
                })
                .unwrap_or(false);

            if waiting {
                // `TaskActivate` waits until a cell next to the factory becomes free.
                if !crate::unit_order::issue_factory_exit(ctx.world, builder_id) {
                    return;
                }
            } else {
                ctx.clear_unit_tasks(builder_id, false);
                ctx.set_parent(header.id, None);
                ctx.remove_self(header.id);
                return;
            }
        }
    }

    if *op_state != create_unit_state::FINISHED {
        let _ = create_unit_is_still_needed(kind, ctx, header);
    }
}

/// `TaskCreateUnit::WaitForMaterials`.
pub(crate) fn create_unit_wait_for_materials(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit_type: UnitType,
    builder: UnitId,
    op_state: &mut u8,
) {
    if !ctx.world.is_active_turn(header.team) {
        return;
    }

    if !check_unit_materials(ctx.world, header.team, unit_type, builder) {
        return;
    }

    // Enough materials: build.
    if matches!(unit_type, UnitType::Engineer | UnitType::Constructor)
        && crate::ai::task::task_get_ready_units_count(ctx.world, header.team, unit_type) > 0
        && need_to_reserve_raw_materials(ctx.world, header.team)
    {
        return;
    }

    *op_state = create_unit_state::BUILDING;

    // `TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp:322-323`): the
    // rate decision reads the **builder's complex** stock (`materials.raw`),
    // not the team's.
    let build_rate = if builder_complex_raw_materials(ctx.world, header.team, builder).unwrap_or(0)
        > 100
        && ctx.world.ai.settings.opponent >= crate::enums::Opponent::Average as u8
    {
        2
    } else {
        1
    };

    // `builder->move_to_grid = 0; BuildOrder();`
    if let Some(mut unit) = ctx.unit(builder) {
        unit.target_grid = Point::ZERO;
        let turns = turns_to_build(ctx.world, header.team, unit_type);
        unit.build_time = turns as u8;
        unit.build_rate = build_rate;
        unit.build_list.clear();
        unit.build_list.push(unit_type);
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        ctx.write_unit(builder, unit);
    }

    let mut data = ctx.order_data(builder);
    data.move_to = Point::ZERO;
    ctx.set_order_data(builder, data);
    ctx.set_new_order(builder, UnitOrder::Build, UnitOrderState::Init);
}

/// `TaskCreateUnit::IsUnitStillNeeded`.
pub(crate) fn create_unit_is_still_needed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::CreateUnit {
        unit_type,
        op_state,
        builder,
        ..
    } = kind
    else {
        return false;
    };

    if *op_state > create_unit_state::BUILDING {
        return true;
    }

    if !ctx.world.is_active_turn(header.team) {
        return true;
    }

    let turns_limit = task_estimate_turns_till_mission_end(ctx.world);
    let turns = turns_to_build(ctx.world, header.team, *unit_type);
    let parent_needed = header
        .parent
        .map(|parent| {
            ctx.tm
                .task(parent)
                .map(|task| task.is_needed(ctx.tm))
                .unwrap_or(false)
        })
        .unwrap_or(false);

    if turns_limit > turns && parent_needed {
        return true;
    }

    if let Some(builder_id) = *builder {
        if *op_state == create_unit_state::BUILDING {
            let state_ok = ctx
                .world
                .unit(builder_id)
                .map(|unit| unit.state == UnitOrderState::ExecutingOrder)
                .unwrap_or(false);

            if !state_ok {
                return true;
            }
        }
    }

    if *op_state == create_unit_state::BUILDING {
        if let Some(builder_id) = *builder {
            ctx.halt_building(builder_id);
        }
    }

    *op_state = create_unit_state::FINISHED;

    if let Some(builder_id) = *builder {
        ctx.clear_unit_tasks(builder_id, false);
    }

    *builder = None;
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);

    false
}

pub(crate) fn create_unit_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::CreateUnit {
        unit_type,
        op_state,
        builder,
        ..
    } = kind
    else {
        return;
    };

    let Some(unit_info) = ctx.unit(unit) else {
        return;
    };

    if *op_state == create_unit_state::OBTAINING_BUILDER && !unit_info.is_mobile() {
        *op_state = create_unit_state::WAITING_FOR_MATERIALS;
        *builder = Some(unit);

        if create_unit_is_still_needed(kind, ctx, header) {
            ctx.attach(header.id, unit);
            if let TaskKind::CreateUnit {
                op_state,
                builder: Some(builder_id),
                unit_type,
                ..
            } = kind
            {
                let builder_id = *builder_id;
                let unit_type = *unit_type;
                create_unit_wait_for_materials(ctx, header, unit_type, builder_id, op_state);
            }
        }

        return;
    }

    if *op_state == create_unit_state::FINISHED && !unit_info.is_mobile() {
        ctx.clear_unit_tasks(unit, false);
        return;
    }

    if *op_state != create_unit_state::FINISHED && unit_info.unit_type == *unit_type {
        *op_state = create_unit_state::FINISHED;

        ctx.clear_unit_tasks(unit, false);

        if let Some(builder_id) = *builder {
            ctx.clear_unit_tasks(builder_id, false);
        }

        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
    }
}

pub(crate) fn create_unit_remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, unit: UnitId) {
    let _ = ctx;
    let TaskKind::CreateUnit {
        op_state, builder, ..
    } = kind
    else {
        return;
    };

    if *builder == Some(unit) {
        if *op_state <= create_unit_state::BUILDING {
            *op_state = create_unit_state::INITIALIZING;
        }

        *builder = None;
    }
}
