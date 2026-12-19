//! Manager state accessors, unit census and construction orders.
//! Split from `build` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Manager state accessors
// ---------------------------------------------------------------------------

/// The buildings assigned to the manager (C++ `units`).
pub(crate) fn manager_units(kind: &TaskKind) -> Vec<UnitId> {
    match kind {
        TaskKind::ManageBuildings { units, .. } => units.clone(),
        _ => Vec::new(),
    }
}

/// The child construction tasks of the manager (C++ `tasks`).
pub(crate) fn manager_tasks(kind: &TaskKind) -> Vec<u32> {
    match kind {
        TaskKind::ManageBuildings { tasks, .. } => tasks.clone(),
        _ => Vec::new(),
    }
}

/// The manager's base site (`building_site`).
pub(crate) fn manager_site(kind: &TaskKind) -> Option<Point> {
    match kind {
        TaskKind::ManageBuildings { building_site, .. } => Some(*building_site),
        _ => None,
    }
}

/// Writes the manager state back into the task (for the assistant tasks).
pub(crate) fn write_manager_kind(ctx: &mut TaskCtx<'_>, manager: u32, kind: TaskKind) {
    if let Some(task) = ctx.tm.task_mut(manager) {
        task.kind = kind;
    }
}

/// Reads the manager state out of the task (for the assistant tasks).
pub(crate) fn read_manager_kind(ctx: &TaskCtx<'_>, manager: u32) -> Option<(TaskKind, TaskHeader)> {
    ctx.tm
        .task(manager)
        .map(|task| (task.kind.clone(), task.header()))
}

// ---------------------------------------------------------------------------
// TaskManageBuildings — census and construction orders
// ---------------------------------------------------------------------------

/// `TaskManageBuildings::GetUnitCount(unit_type, task_priority)`
/// (`taskmanagebuildings.cpp:926`).
///
/// Buildings assigned to the manager plus planned tasks of the type that are
/// actively building or whose priority is at most `task_priority`.
pub(crate) fn get_unit_count(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    unit_type: UnitType,
    task_priority: u16,
) -> i32 {
    let mut unit_count = 0;

    for unit_id in manager_units(kind) {
        if ctx
            .unit(unit_id)
            .map(|unit| unit.unit_type == unit_type)
            .unwrap_or(false)
        {
            unit_count += 1;
        }
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if task.kind.create_unit_type() == Some(unit_type)
            && (task.kind.is_actively_building()
                || task.compare_priority(ctx.world, task_priority) <= 0)
        {
            unit_count += 1;
        }
    }

    unit_count
}

/// `TaskManageBuildings::CreateBuilding(unit_type, task, task_priority)`
/// (`taskmanagebuildings.cpp:2360`).
///
/// Checks, in C++ order: buildability, remaining mission time, the builder
/// census (`builder_count * 2 + 1 > planned units`) and the site. The port adds
/// one planned task per type — the stand-in for `ClearPlannedBuildings`, which
/// otherwise keeps `find_build_site` from selecting the same site twice.
pub(crate) fn manage_create_building(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit_type: UnitType,
    priority: u16,
) -> Option<u32> {
    let site_base = manager_site(kind)?;
    let team = header.team;
    let cargo_demand = match kind {
        TaskKind::ManageBuildings { cargo_demand, .. } => *cargo_demand,
        _ => Cargo::init(),
    };

    if !is_buildable(unit_type) {
        return None;
    }

    let turns = ctx.world.team_units[team.0 as usize]
        .current_unit_values(unit_type as u16)
        .get_attribute(ATTRIB_TURNS);

    if task_estimate_turns_till_mission_end(ctx.world) < turns {
        return None;
    }

    // Builder census: the planned units this builder may produce.
    let mut unit_counters = vec![0i32; UNIT_END as usize];

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if task.compare_priority(
            ctx.world,
            priority.saturating_add(TASK_PRIORITY_OFFSET_CENSUS_SLACK),
        ) <= 0
        {
            if let Some(planned) = task.kind.create_unit_type() {
                unit_counters[planned as usize] += 1;
            }
        }
    }

    let builder_type = crate::production::builder_type(unit_type)?;

    let mut builder_count = 0i64;
    for unit_id in ctx.list(UnitListKind::MobileLandSea) {
        if ctx
            .unit(unit_id)
            .map(|unit| unit.team == team && unit.unit_type == builder_type)
            .unwrap_or(false)
        {
            builder_count += 1;
        }
    }

    let unit_count: i64 = crate::production::buildable_units(builder_type)
        .iter()
        .map(|candidate| i64::from(unit_counters[*candidate as usize]))
        .sum();

    if builder_count * 2 < unit_count {
        return None;
    }

    // One planned task per type (the C++ census is priority based; the port keeps
    // one plan per type as the `ClearPlannedBuildings` stand-in).
    for task_id in manager_tasks(kind) {
        if let Some(task) = ctx.tm.task(task_id) {
            if let TaskKind::CreateBuilding {
                unit_type: planned, ..
            } = &task.kind
            {
                if *planned == unit_type {
                    return None;
                }
            }
        }
    }

    // `TaskManageBuildings::CreateBuilding` (`taskmanagebuildings.cpp:2397`):
    // a radar uses `FindSiteForRadar`, the four stationary weapons use
    // `FindDefenseSite`, every other type the generic site search.
    let site = if unit_type == UnitType::Radar {
        super::find_site_for_radar(kind, ctx, team, None, site_base)?
    } else if super::is_defense_structure(unit_type) {
        super::find_defense_site(kind, ctx, team, unit_type, None, priority, 5)?
    } else {
        // The site skips the footprints of the base's other plans
        // (`TaskManageBuildings::ClearPlannedBuildings`, `taskmanagebuildings.cpp:352`)
        // — two plans of one turn must not share cells.
        let planned = crate::ai::tasks::create::planned_build_footprints(ctx.tm, team, None);
        let active = crate::ai::tasks::create::active_build_footprints(ctx.tm, team, None);
        crate::ai::tasks::create::find_build_site_for_task(
            ctx.world,
            team,
            unit_type,
            site_base,
            &planned,
            &active,
            &[],
            cargo_demand,
        )?
    };

    let child = TaskKind::create_building(unit_type, site, Some(header.id));
    let task_id = ctx.append_task(team, Some(header.id), priority, child);

    if let TaskKind::ManageBuildings { tasks, .. } = kind {
        tasks.push(task_id);
    }

    Some(task_id)
}

/// `TaskManageBuildings::CreateBuildings` (`taskmanagebuildings.cpp:997`).
pub(crate) fn create_buildings(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    building_demand: i32,
    unit_type: UnitType,
    priority: u16,
) -> bool {
    if !is_buildable(unit_type) {
        return false;
    }

    let demand = building_demand - get_unit_count(kind, ctx, unit_type, priority);

    for _ in 0..demand.max(0) {
        if manage_create_building(kind, ctx, header, unit_type, priority).is_some() {
            return true;
        }
    }

    false
}
