//! `TaskAbstractSearch` lifecycle and its `TaskSurvey`/`TaskExplore`/`TaskFindMines` subclass hooks.
//! Split from `search` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// `TaskAbstractSearch` lifecycle
// ---------------------------------------------------------------------------

/// `TaskAbstractSearch::EndTurn` (`taskabstractsearch.cpp:79`).
///
/// Reminds ready units about the finished move, hands damaged units to
/// `TaskRepair` (apprentice opponents and above) and asks for a unit when the list
/// is empty. `BeginTurn` is `EndTurn()` in C++.
pub(crate) fn abstract_search_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let units = match search_units(kind) {
        Some(units) => units.clone(),
        None => return,
    };

    let opponent = ctx.world.ai.settings.opponent;

    for unit in units {
        let Some(info) = ctx.unit(unit) else { continue };

        if info.speed == 0 || !is_ready_for_task(ctx, header, unit) {
            continue;
        }

        let base_hits = info.base_values.get_attribute(ATTRIB_HITS);

        if i32::from(info.hits) <= base_hits / 2 && opponent >= Opponent::Apprentice as u8 {
            ctx.tm.remove_unit_tasks(ctx.world, unit);

            // `TaskAbstractSearch::RemoveUnit` removes the unit from the list; the
            // re-entrant handler wrote a stale copy back, so repeat it locally.
            if let Some(units) = search_units_mut(kind) {
                units.retain(|id| *id != unit);
            }

            let repair_kind = TaskKind::repair(unit);
            ctx.append_task(info.team, None, TASK_PRIORITY_REPAIR, repair_kind);
            continue;
        }

        ctx.remind_move_finished(unit, true);

        if !is_ready_for_task(ctx, header, unit) {
            break;
        }
    }

    let empty = search_units(kind)
        .map(|units| units.is_empty())
        .unwrap_or(false);
    let requestors = match kind {
        TaskKind::Survey { search } => Some(&mut search.requestors),
        TaskKind::Explore { search, .. } => Some(&mut search.requestors),
        TaskKind::FindMines { search } => Some(&mut search.requestors),
        _ => None,
    };

    if empty {
        if let Some(requestors) = requestors {
            if *requestors == 0 {
                *requestors = 1;
                obtain_unit(kind, ctx, header);
            }
        }
    }
}

/// `TaskAbstractSearch::ObtainUnit` — the subclass request: `TaskObtainUnits`
/// with the types the subclass wants.
pub(crate) fn obtain_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let Some(point) = search_point(kind) else {
        return;
    };

    let mut obtain_kind = TaskKind::obtain_units(point);

    match kind {
        // `TaskSurvey::ObtainUnit` (`tasksurvey.cpp:136`) — a SURVEYOR.
        TaskKind::Survey { .. } => {
            crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, UnitType::Surveyor);
        }
        // `TaskFindMines::ObtainUnit` (`taskfindmines.cpp:94`) — a SURVEYOR.
        TaskKind::FindMines { .. } => {
            crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, UnitType::Surveyor);
        }
        // `TaskExplore::ObtainUnit` (`taskexplore.cpp:124`) — the requested
        // unit types in the C++ order: SCOUT, AWAC, FASTBOAT, SUBMARNE, COMMANDO.
        TaskKind::Explore {
            obtain_requests, ..
        } => {
            for unit_type in [
                UnitType::Scout,
                UnitType::Awac,
                UnitType::Escort,
                UnitType::Submarine,
                UnitType::Infiltrator,
            ] {
                if obtain_requests.contains(&unit_type) {
                    crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, unit_type);
                }
            }
        }
        _ => {}
    }

    let priority = ctx.priority_of(header.id);
    ctx.append_task(header.team, Some(header.id), priority, obtain_kind);
}

/// `TaskExplore::TaskExplore` (`taskexplore.cpp:36`) — the reconnaissance type
/// requests.
///
/// `SCOUT` is always requested; `AWAC`, `SUBMARNE` and `COMMANDO` only when the
/// type is buildable (and the opponent is `AVERAGE`/`EXPERT`). `FASTBOAT` is read
/// by `TaskExplore::ObtainUnit` but never initialized in the C++ constructor
/// (`taskexplore.cpp:40-45`); the port sets it when the type is buildable so the
/// sea strategy's naval reconnaissance units are actually requested (documented
/// deviation, phase A.6).
pub(crate) fn explore_init_obtain_requests(
    world: &crate::game::GameState,
    obtain_requests: &mut Vec<UnitType>,
) {
    obtain_requests.clear();

    let buildable = |unit_type: UnitType| crate::ai::build_orders::is_buildable(unit_type);
    let opponent = world.ai.settings.opponent;

    obtain_requests.push(UnitType::Scout);

    if buildable(UnitType::Awac) {
        obtain_requests.push(UnitType::Awac);
    }

    if buildable(UnitType::Escort) {
        obtain_requests.push(UnitType::Escort);
    }

    if buildable(UnitType::Submarine) && opponent >= Opponent::Average as u8 {
        obtain_requests.push(UnitType::Submarine);
    }

    if buildable(UnitType::Infiltrator) && opponent >= Opponent::Expert as u8 {
        obtain_requests.push(UnitType::Infiltrator);
    }
}

/// `TaskExplore::IsUnitUsable` (`taskexplore.cpp:50`).
///
/// Only a type the task currently requests is usable; a `SCOUT` or a `FASTBOAT`
/// is taken up to three times, every other type only once.
pub(crate) fn explore_is_unit_usable(
    world: &crate::game::GameState,
    _header: TaskHeader,
    kind: &TaskKind,
    unit: UnitId,
) -> bool {
    let TaskKind::Explore {
        search,
        obtain_requests,
    } = kind
    else {
        return false;
    };

    let Some(info) = world.unit(unit) else {
        return false;
    };

    if !obtain_requests.contains(&info.unit_type) {
        return false;
    }

    let count = search
        .units
        .iter()
        .filter(|id| {
            world
                .unit(**id)
                .map(|other| other.unit_type == info.unit_type)
                .unwrap_or(false)
        })
        .count();

    if matches!(info.unit_type, UnitType::Scout | UnitType::Escort) {
        count < 3
    } else {
        count == 0
    }
}

/// `TaskAbstractSearch::AddUnit` (`taskabstractsearch.cpp:55`).
pub(crate) fn search_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let Some(units) = search_units_mut(kind) else {
        return;
    };

    if !units.contains(&unit) {
        units.push(unit);
        ctx.attach(header.id, unit);
        ctx.remind_move_finished(unit, false);
    }
}

/// `TaskExplore::OnUnitReleased` (`taskexplore.cpp:102`) — the search is over for
/// this unit type: stop requesting it and free the unit.
pub(crate) fn release_search_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, unit: UnitId) {
    let Some(info) = ctx.unit(unit) else {
        return;
    };

    if let TaskKind::Explore {
        obtain_requests,
        search,
    } = kind
    {
        obtain_requests.retain(|unit_type| *unit_type != info.unit_type);
        search.units.retain(|id| *id != unit);
    }

    // `TaskManager.ClearUnitTasksAndRemindAvailable(&unit)`.
    ctx.clear_unit_tasks(unit, false);
}

/// The per-unit destination search (`Execute`).
pub(crate) fn search_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(class) = search_class(kind) else {
        return false;
    };

    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    if info.speed == 0 || !is_ready_for_task(ctx, header, unit) {
        return false;
    }

    // `TaskAbstractSearch::FindDestination`: retreat first, then one destination
    // per turn (`IsProcessingNeeded`), see `TaskManager::BeginTurn`.
    if task_retreat_from_danger(
        ctx.tm,
        ctx.world,
        header.id,
        unit,
        CautionLevel::AvoidAllDamage,
    ) {
        return true;
    }

    let processing = ctx
        .tm
        .task(header.id)
        .map(|task| task.needs_processing)
        .unwrap_or(false);

    if !processing {
        return true;
    }

    ctx.set_processing_needed(header.id, false);

    let radius = search_radius(class, &info);
    let task_point = search_point(kind).unwrap_or(info.grid);

    match find_search_destination(ctx, header.team, class, task_point, &info, radius) {
        Some(site) => {
            let priority = ctx.priority_of(header.id);
            let move_kind = TaskKind::move_to(unit, site, 0, CautionLevel::AvoidAllDamage);
            ctx.append_task(header.team, Some(header.id), priority, move_kind);
            true
        }
        None => {
            release_search_unit(kind, ctx, unit);
            true
        }
    }
}

// ---------------------------------------------------------------------------
// `TaskFindMines`
// ---------------------------------------------------------------------------

/// `TaskFindMines::BeginTurn` (`taskfindmines.cpp:40`) — request enough sweepers
/// for the spotted mines that are not covered by threats.
pub(crate) fn find_mines_request_sweepers(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::FindMines { search } = kind else {
        return;
    };

    let Some(first) = search.units.first().copied() else {
        return;
    };

    if search.requestors != 0 {
        return;
    }

    let Some(info) = ctx.unit(first) else {
        return;
    };

    let map = damage_map(ctx.world, header.team, &info);
    let player = &ctx.world.ai.players[header.team.0 as usize];

    let mut valuable_sites: u32 = 0;

    for index in 0..crate::geo::MAP_TILES {
        let site = Point::new(
            (index % MAP_WIDTH as usize) as i16,
            (index / MAP_WIDTH as usize) as i16,
        );

        if player.mine_map.get(index).copied().unwrap_or(0) > 0 && is_safe(map.as_ref(), site) {
            valuable_sites += 1;
        }
    }

    // `valuable_sites = std::sqrt(valuable_sites) * 0.25` — integer square root
    // keeps the comparison deterministic.
    let valuable = crate::pathfinding::isqrt(valuable_sites) / 4;

    if (search.units.len() as u32) < valuable {
        search.requestors += 1;
        obtain_unit(kind, ctx, header);
    }
}
