//! Lifecycle dispatch of the search task classes and their priorities.
//! Split from `search` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// `Init` for search classes.
pub fn init(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Explore {
            obtain_requests, ..
        } => {
            // `TaskExplore::TaskExplore` — the request flags are computed in the
            // constructor; `init` is the first handler that owns the game state.
            explore_init_obtain_requests(ctx.world, obtain_requests);
            true
        }
        TaskKind::Survey { .. } | TaskKind::FindMines { .. } => true,
        TaskKind::AutoSurvey {
            unit: Some(unit), ..
        } => {
            // `TaskAutoSurvey::Init` (`taskautosurvey.cpp:66`): `unit->AddTask(this)` —
            // the surveyor owns the task, which is what
            // `UnitsManager_PerformAutoSurvey` re-enters through the
            // "movement finished" reminder.
            ctx.attach(header.id, *unit);
            true
        }
        TaskKind::AutoSurvey { unit: None, .. } => true,
        _ => false,
    }
}

/// `BeginTurn` for search classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::FindMines { .. } => {
            find_mines_request_sweepers(kind, ctx, header);
            abstract_search_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Survey { .. } | TaskKind::Explore { .. } => {
            // `TaskAbstractSearch::BeginTurn` — `EndTurn()`.
            abstract_search_end_turn(kind, ctx, header);
            true
        }
        // `TaskAutoSurvey` does not override `Task::BeginTurn`/`EndTurn`
        // (both are empty): the spiral runs only from `Execute`.
        _ => false,
    }
}

/// `EndTurn` for search classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Survey { .. } | TaskKind::Explore { .. } | TaskKind::FindMines { .. } => {
            abstract_search_end_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `Execute(unit)` for search classes.
pub fn execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::Survey { search }
        | TaskKind::Explore { search, .. }
        | TaskKind::FindMines { search } => {
            if !search.units.contains(&unit) {
                return false;
            }

            search_execute(kind, ctx, header, unit)
        }
        TaskKind::AutoSurvey { .. } => auto_survey_execute(kind, ctx, header, unit),
        _ => false,
    }
}

/// `AddUnit(unit)` for search classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::Survey { .. } | TaskKind::Explore { .. } | TaskKind::FindMines { .. } => {
            search_add_unit(kind, ctx, header, unit);
        }
        TaskKind::AutoSurvey { unit: slot, .. } => {
            if slot.is_none() {
                *slot = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        _ => {}
    }
}

/// `RemoveUnit(unit)` for search classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::Survey { .. } | TaskKind::FindMines { .. } => {
            let empty = {
                let Some(units) = search_units_mut(kind) else {
                    return;
                };
                units.retain(|id| *id != unit);
                units.is_empty()
            };

            if empty {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::Explore { search, .. } => {
            // C++ `TaskAbstractSearch::RemoveUnit` only drops the unit; the task
            // stays alive to request the remaining reconnaissance types.
            search.units.retain(|id| *id != unit);
        }
        TaskKind::AutoSurvey { unit: slot, .. } => {
            if *slot == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        _ => {}
    }
}

/// `RemoveSelf()` for search classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Survey { search }
        | TaskKind::Explore { search, .. }
        | TaskKind::FindMines { search } => {
            search.units.clear();
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::AutoSurvey { unit, .. } => {
            // `TaskAutoSurvey::RemoveSelf` (`taskautosurvey.cpp:240-249`):
            // `if (unit) unit->RemoveTasks();` — the Auto mode ends together with the
            // task, otherwise `UnitsManager_PerformAutoSurvey` would restart it.
            if let Some(unit) = *unit {
                ctx.tm.remove_unit_tasks(ctx.world, unit);
            }

            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` for search classes.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    if search_class(kind).is_none() {
        return matches!(kind, TaskKind::AutoSurvey { .. });
    }

    let _ = header;

    // `TaskAbstractSearch::ChildComplete` (`taskabstractsearch.cpp:65`): an
    // obtain request finished, open the next one.
    if ctx.tm.task(child).map(|task| task.get_type()) == Some(TASK_TYPE_OBTAIN_UNITS) {
        let requestors = match kind {
            TaskKind::Survey { search } => Some(&mut search.requestors),
            TaskKind::Explore { search, .. } => Some(&mut search.requestors),
            TaskKind::FindMines { search } => Some(&mut search.requestors),
            _ => None,
        };

        if let Some(requestors) = requestors {
            *requestors -= 1;

            if *requestors < 0 {
                *requestors = 0;
            }
        }
    }

    true
}

/// Notification about a child `TaskMove` completion.
pub fn move_finished(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
    _result: i8,
) -> bool {
    // `TaskExplore` passes no callback; `TaskSurvey` re-runs `FindDestination` on
    // a blocked move, which the next `Execute` covers as well.
    false
}

/// `CheckReactions` — not overridden.
pub fn check_reactions(_kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    false
}

/// `ExchangeOperator` — not overridden.
pub fn exchange_operator(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitDestroyed(unit)` — remove the unit from the search.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::Survey { .. } | TaskKind::FindMines { .. } => {
            let empty = {
                let Some(units) = search_units_mut(kind) else {
                    return false;
                };
                units.retain(|id| *id != unit);
                units.is_empty()
            };

            if empty {
                ctx.remove_self(header.id);
            }

            true
        }
        TaskKind::Explore { search, .. } => {
            search.units.retain(|id| *id != unit);
            true
        }
        TaskKind::AutoSurvey { unit: slot, .. } => {
            if *slot == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        _ => false,
    }
}

/// `EventEnemyUnitSpotted` — not overridden.
pub fn event_enemy_unit_spotted(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventCargoTransfer` — not overridden.
pub fn event_cargo_transfer(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitLoaded` — not overridden.
pub fn event_unit_loaded(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    false
}

/// `EventUnitUnloaded` — not overridden.
pub fn event_unit_unloaded(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    false
}

/// Search task priorities (matching `task.hpp`).
pub const SEARCH_PRIORITIES: [u16; 3] = [
    TASK_PRIORITY_FIND_MINES,
    TASK_PRIORITY_AUTO_SURVEY,
    TASK_PRIORITY_EXPLORE,
];
