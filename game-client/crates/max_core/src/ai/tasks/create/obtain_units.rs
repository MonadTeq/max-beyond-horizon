//! `TaskObtainUnits`: unit search, candidate filter and end-of-turn ordering.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskObtainUnits
// ---------------------------------------------------------------------------

/// `TaskObtainUnits::CountInstancesOfUnitType`.
pub(crate) fn count_instances(units: &[UnitType], unit_type: UnitType) -> u32 {
    units
        .iter()
        .filter(|candidate| **candidate == unit_type)
        .count() as u32
}

/// `TaskObtainUnits::IsValidCandidate`.
pub(crate) fn is_valid_candidate(
    manager: &TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    unit_id: UnitId,
    mode: bool,
    request_priority: u16,
) -> bool {
    let Some(unit) = world.unit(unit_id) else {
        return false;
    };

    if unit.team != team || unit.hits == 0 {
        return false;
    }

    let accepts = unit.orders == UnitOrder::Await
        || unit.orders == UnitOrder::Sentry
        || (matches!(
            unit.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        ) && unit.state == UnitOrderState::ExecutingOrder);

    if !accepts {
        return false;
    }

    match manager.unit_task(unit_id) {
        None => true,
        Some(task_id) => {
            let Some(task) = manager.task(task_id) else {
                return true;
            };

            if mode || !task.kind.is_unit_transferable(world, task, unit) {
                false
            } else {
                // `task->ComparePriority(GetPriority()) > 0` — the request priority
                // matches the priority of the task's parent.
                task.compare_priority(world, request_priority) > 0
            }
        }
    }
}

/// `TaskObtainUnits::FindUnit` — the nearest suitable unit of the type.
pub(crate) fn find_unit(
    manager: &TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    point: Point,
    mode: bool,
    request_priority: u16,
) -> Option<UnitId> {
    let kind = crate::ai::task::task_unit_list_kind(unit_type);

    let mut selected: Option<UnitId> = None;
    let mut best_speed = 0;
    let mut is_unit_available = false;

    for id in world.unit_list(kind) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };
        if unit.unit_type != unit_type {
            continue;
        }

        if unit.orders == UnitOrder::Build && unit.environment().is_some() {
            let speed = i32::from(unit.build_time)
                * unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED)
                + crate::access::approximate_distance(
                    i32::from(point.x) - i32::from(unit.grid.x),
                    i32::from(point.y) - i32::from(unit.grid.y),
                );

            if selected.is_none() || best_speed > speed {
                is_unit_available = false;
                selected = Some(*id);
                best_speed = speed;
            }
        } else if is_valid_candidate(manager, world, team, *id, mode, request_priority) {
            let speed = crate::access::approximate_distance(
                i32::from(point.x) - i32::from(unit.grid.x),
                i32::from(point.y) - i32::from(unit.grid.y),
            );

            if selected.is_none() || best_speed > speed {
                is_unit_available = true;
                selected = Some(*id);
                best_speed = speed;
            }
        }
    }

    if is_unit_available {
        selected
    } else {
        None
    }
}

/// `TaskObtainUnits::EndTurn` — find ready units and order the missing ones.
///
/// Difference from C++ (`taskobtainunits.cpp:225`): the search for a ready unit
/// is repeated on every `EndTurn` until the request is satisfied. In C++ the search
/// is performed once at `Init`, because `TaskManageBuildings` appears
/// only when buildings exist and does not compete with reconnaissance for the single
/// builder; in max_core the construction manager is created even for a "bare" base,
/// so the single `CONSTRCT` would otherwise stay in `TaskSurvey` and the build request
/// would never be fulfilled. The rest of the structure (`RequestUnits`,
/// `IsValidCandidate`, `FindUnit`, iteration order) — as in C++.
pub(crate) fn obtain_units_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::ObtainUnits {
        units, point, init, ..
    } = kind
    else {
        return;
    };

    let parent_needed = header
        .parent
        .map(|parent| {
            ctx.tm
                .task(parent)
                .map(|task| task.is_needed(ctx.tm))
                .unwrap_or(false)
        })
        .unwrap_or(false);

    if header.parent.is_none() || !parent_needed {
        units.clear();
    }

    {
        let mut index = units.len() as isize - 1;
        while index >= 0 {
            let unit_type = units[index as usize];

            // `TaskObtainUnits::GetPriority` — the parent's priority.
            let request_priority = header
                .parent
                .and_then(|parent| ctx.tm.task(parent).map(|task| task.get_priority(ctx.world)))
                .unwrap_or(TASK_PRIORITY_MOVE);

            if let Some(unit_id) = find_unit(
                ctx.tm,
                ctx.world,
                header.team,
                unit_type,
                *point,
                false,
                request_priority,
            ) {
                units.remove(index as usize);

                if ctx.tm.unit_task(unit_id).is_some() {
                    ctx.tm.remove_unit_tasks(ctx.world, unit_id);

                    if ctx.world.unit(unit_id).map(|unit| unit.orders) != Some(UnitOrder::Await) {
                        ctx.set_new_order(unit_id, UnitOrder::Await, UnitOrderState::ClearPath);
                    }
                }

                if let Some(parent) = header.parent {
                    ctx.tm.task_add_unit(ctx.world, parent, unit_id);
                }
            }

            index -= 1;
        }
    }

    if *init {
        let mut requested = Vec::new();
        for unit_type in units.iter() {
            let stationary = !unit_type.is_mobile();

            if stationary {
                ctx.tm
                    .create_building(ctx.world, *unit_type, header.team, *point, header.id);
            } else if matches!(*unit_type, UnitType::Constructor | UnitType::Engineer) {
                ctx.tm
                    .create_unit(ctx.world, *unit_type, header.team, *point, header.id);
            } else if !requested.contains(unit_type) {
                requested.push(*unit_type);

                let count = count_instances(units, *unit_type);
                request_units(ctx, header, *point, *unit_type, count);
            }
        }

        *init = false;
    }

    // Repeat the unit search at the next end of turn (see the note to the
    // function): in C++ this is done by `TaskObtainUnits::EndTurn` on the schedule
    // `TaskManager::EndTurn`; here — by itself, because the manager receives
    // `EndTurn` only on the AI end-of-turn event.
    if !units.is_empty() {
        ctx.remind_turn_end(header.id, true);
    }

    if units.is_empty() {
        if let Some(parent) = header.parent {
            ctx.tm.task_child_complete(ctx.world, parent, header.id);
        }

        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
    }
}

/// `TaskObtainUnits::RequestUnits` — ordering `TaskCreateUnit` (simplified).
pub(crate) fn request_units(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    site: Point,
    unit_type: UnitType,
    requested_amount: u32,
) {
    let turns_limit = task_estimate_turns_till_mission_end(ctx.world);
    let turns = turns_to_build(ctx.world, header.team, unit_type);

    if turns_limit < turns {
        return;
    }

    // A builder does not build itself (see `TaskManager::create_unit`).
    if builder_type_for(unit_type) == unit_type {
        return;
    }

    for _ in 0..requested_amount {
        let priority = ctx.priority_of(header.id);
        let kind = TaskKind::create_unit(unit_type, site);
        let _ = TASK_PRIORITY_OFFSET_CENSUS_SLACK;

        ctx.append_task(header.team, Some(header.id), priority, kind);
    }
}

/// `TaskObtainUnits::AddUnit(unit_type)` — add a requirement.
pub(crate) fn obtain_units_add_type(kind: &mut TaskKind, unit_type: UnitType) {
    if let TaskKind::ObtainUnits { units, .. } = kind {
        units.push(unit_type);
    }
}

/// `IsUnitUsable` for `TaskObtainUnits`.
pub(crate) fn obtain_units_is_unit_usable(
    world: &crate::game::GameState,
    _header: TaskHeader,
    kind: &TaskKind,
    unit: UnitId,
) -> bool {
    let TaskKind::ObtainUnits { units, .. } = kind else {
        return false;
    };

    let Some(info) = world.unit(unit) else {
        return false;
    };

    units.contains(&info.unit_type)
}

/// `TaskObtainUnits` for tests/the manager.
pub fn obtain_units(kind: &TaskKind) -> Option<(&[UnitType], Point)> {
    match kind {
        TaskKind::ObtainUnits { units, point, .. } => Some((units, *point)),
        _ => None,
    }
}
