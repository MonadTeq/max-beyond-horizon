//! Lifecycle dispatch of the misc task classes, assault monitoring and priorities.
//! Split from `misc` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskCheckAssaults
// ---------------------------------------------------------------------------

pub(crate) fn check_assaults_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::CheckAssaults { active, .. } = kind else {
        return;
    };

    *active = ctx
        .list(UnitListKind::MobileLandSea)
        .into_iter()
        .chain(ctx.list(UnitListKind::MobileAir))
        .any(|id| {
            ctx.unit(id)
                .map(|info| info.team == header.team && info.orders == UnitOrder::MoveToAttack)
                .unwrap_or(false)
        });

    let _ = TASK_PRIORITY_CHECK_ASSAULTS;
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// `Init` for misc classes.
pub fn init(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    // `TaskGetResource::Init` (`taskgetresource.cpp:86`): the requestor owns the
    // fetch task (`requestor->AddTask(this)`), so its top task is the fetch until
    // the material is on hand.
    if let TaskKind::GetMaterials { resource, .. } = kind {
        if let Some(requestor) = resource.requestor {
            ctx.attach(header.id, requestor);
        }
    }

    matches!(
        kind,
        TaskKind::GetMaterials { .. }
            | TaskKind::Repair { .. }
            | TaskKind::Reload { .. }
            | TaskKind::Upgrade { .. }
            | TaskKind::RemoveRubble(_)
            | TaskKind::RemoveMines { .. }
            | TaskKind::PlaceMines { .. }
            | TaskKind::Scavenge { .. }
            | TaskKind::ClearZone { .. }
            | TaskKind::CheckAssaults { .. }
    )
}

/// `BeginTurn` for misc classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::GetMaterials { .. } => {
            get_resource_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Repair { .. } | TaskKind::Reload { .. } | TaskKind::Upgrade { .. } => {
            repair_end_turn(kind, ctx, header);
            true
        }
        TaskKind::RemoveRubble(_) | TaskKind::RemoveMines { .. } => {
            remove_rubble_end_turn(kind, ctx, header);
            true
        }
        TaskKind::PlaceMines { .. } => {
            place_mines_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Scavenge { .. } => {
            scavenge_end_turn(kind, ctx, header);
            true
        }
        TaskKind::ClearZone { .. } => {
            clear_zone_end_turn(kind, ctx, header);
            true
        }
        TaskKind::CheckAssaults { .. } => {
            check_assaults_begin_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `EndTurn` for misc classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::GetMaterials { .. } => {
            get_resource_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Repair { .. } | TaskKind::Reload { .. } | TaskKind::Upgrade { .. } => {
            repair_end_turn(kind, ctx, header);
            true
        }
        TaskKind::RemoveRubble(_) | TaskKind::RemoveMines { .. } => {
            remove_rubble_end_turn(kind, ctx, header);
            true
        }
        TaskKind::PlaceMines { .. } => {
            place_mines_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Scavenge { .. } => {
            scavenge_end_turn(kind, ctx, header);
            true
        }
        TaskKind::ClearZone { .. } => {
            clear_zone_end_turn(kind, ctx, header);
            true
        }
        TaskKind::CheckAssaults { .. } => {
            check_assaults_begin_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `Execute(unit)` for misc classes.
pub fn execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::GetMaterials { .. } => {
            get_resource_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Repair { .. } | TaskKind::Reload { .. } | TaskKind::Upgrade { .. } => {
            let _ = unit;
            repair_end_turn(kind, ctx, header);
            true
        }
        TaskKind::RemoveRubble(_) | TaskKind::RemoveMines { .. } => {
            let _ = unit;
            remove_rubble_end_turn(kind, ctx, header);
            true
        }
        TaskKind::ClearZone { .. } => {
            let _ = unit;
            clear_zone_end_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `AddUnit(unit)` for misc classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::GetMaterials { resource, .. } => {
            if resource.supplier.is_none() {
                resource.supplier = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::Repair { repair }
        | TaskKind::Reload { repair }
        | TaskKind::Upgrade { repair } => {
            if repair.operator_unit.is_none() {
                repair.operator_unit = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::RemoveRubble(state) => {
            if state.unit.is_none() {
                state.unit = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::RemoveMines { rubble } => {
            if rubble.unit.is_none() {
                rubble.unit = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::PlaceMines { units, .. } | TaskKind::Scavenge { units, .. } => {
            if !units.contains(&unit) {
                units.push(unit);
                ctx.attach(header.id, unit);
            }
        }
        _ => {}
    }
}

/// `RemoveUnit(unit)` for misc classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::GetMaterials { resource, .. } => {
            if resource.supplier == Some(unit) {
                resource.supplier = None;
            }
        }
        TaskKind::Repair { repair }
        | TaskKind::Reload { repair }
        | TaskKind::Upgrade { repair } => {
            if repair.target_unit == Some(unit) {
                ctx.remove_self(header.id);
            } else if repair.operator_unit == Some(unit) {
                repair.operator_unit = None;
            }
        }
        TaskKind::RemoveRubble(state) => {
            if state.unit == Some(unit) {
                state.unit = None;
            }
            if state.target == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::RemoveMines { rubble } => {
            if rubble.unit == Some(unit) {
                rubble.unit = None;
            }
            if rubble.target == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::PlaceMines { units, .. } | TaskKind::Scavenge { units, .. } => {
            units.retain(|id| *id != unit);
        }
        TaskKind::ClearZone { moving_unit, .. } => {
            if *moving_unit == Some(unit) {
                *moving_unit = None;
            }
        }
        _ => {}
    }
}

/// `RemoveSelf()` for misc classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::GetMaterials { .. }
        | TaskKind::Repair { .. }
        | TaskKind::Reload { .. }
        | TaskKind::Upgrade { .. }
        | TaskKind::RemoveRubble(_)
        | TaskKind::RemoveMines { .. }
        | TaskKind::PlaceMines { .. }
        | TaskKind::Scavenge { .. }
        | TaskKind::ClearZone { .. }
        | TaskKind::CheckAssaults { .. } => {
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` for misc classes.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    match kind {
        // `TaskGetResource::RendezvousResultCallback` (`taskgetresource.cpp:55`):
        // the rendezvous ran `EndTurn` again, so the adjacent source transfers
        // in the same turn instead of waiting for the next one.
        TaskKind::GetMaterials { .. } => {
            let _ = child;
            get_resource_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Repair { .. }
        | TaskKind::Reload { .. }
        | TaskKind::Upgrade { .. }
        | TaskKind::RemoveRubble(_)
        | TaskKind::RemoveMines { .. }
        | TaskKind::PlaceMines { .. }
        | TaskKind::Scavenge { .. }
        | TaskKind::ClearZone { .. }
        | TaskKind::CheckAssaults { .. } => {
            let _ = (ctx, header, child);
            true
        }
        _ => false,
    }
}

/// Notification about a child `TaskMove` completion.
pub fn move_finished(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    unit: UnitId,
    result: i8,
) -> bool {
    match kind {
        TaskKind::GetMaterials { .. }
        | TaskKind::Repair { .. }
        | TaskKind::Reload { .. }
        | TaskKind::Upgrade { .. }
        | TaskKind::RemoveRubble(_)
        | TaskKind::RemoveMines { .. }
        | TaskKind::PlaceMines { .. }
        | TaskKind::Scavenge { .. } => {
            let _ = (unit, result);
            true
        }
        TaskKind::ClearZone { .. } => {
            let _ = (unit, result);
            true
        }
        _ => false,
    }
}

/// `CheckReactions` — not overridden.
pub fn check_reactions(_kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    false
}

/// `ExchangeOperator` — `TaskRepair` (swapping the shop).
pub fn exchange_operator(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let repair = match kind {
        TaskKind::Repair { repair }
        | TaskKind::Reload { repair }
        | TaskKind::Upgrade { repair } => repair,
        _ => return false,
    };

    let Some(current) = repair.operator_unit else {
        return false;
    };

    let Some(candidate) = ctx.unit(unit) else {
        return false;
    };

    let Some(current_info) = ctx.unit(current) else {
        repair.operator_unit = Some(unit);
        return true;
    };

    if candidate.unit_type != current_info.unit_type {
        return false;
    }

    let target_grid = repair
        .target_unit
        .and_then(|target| ctx.unit(target))
        .map(|info| info.grid)
        .unwrap_or(Point::ZERO);

    if distance_squared(candidate.grid, target_grid)
        >= distance_squared(current_info.grid, target_grid)
    {
        return false;
    }

    ctx.clear_unit_tasks(current, false);
    repair.operator_unit = Some(unit);
    ctx.attach(header.id, unit);

    true
}

/// `EventUnitDestroyed(unit)` for misc classes.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::GetMaterials { resource, .. } => {
            if resource.requestor == Some(unit) || resource.supplier == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::Repair { repair }
        | TaskKind::Reload { repair }
        | TaskKind::Upgrade { repair } => {
            if repair.target_unit == Some(unit) || repair.operator_unit == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::RemoveRubble(state) => {
            if state.target == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::RemoveMines { rubble } => {
            if rubble.target == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::Scavenge { units, .. } | TaskKind::PlaceMines { units, .. } => {
            units.retain(|id| *id != unit);
            true
        }
        TaskKind::ClearZone { moving_unit, .. } => {
            if *moving_unit == Some(unit) {
                *moving_unit = None;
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

/// `EventCargoTransfer(unit)` — `TaskGetMaterials::EventCargoTransfer`.
pub fn event_cargo_transfer(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    matches!(kind, TaskKind::GetMaterials { resource: _, .. })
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

/// Priorities used by the module (exported for tests).
pub const MISC_PRIORITIES: [u16; 8] = [
    TASK_PRIORITY_EMERGENCY,
    TASK_PRIORITY_REMOVE_RUBBLE,
    TASK_PRIORITY_REMOVE_RUBBLE_LOW,
    TASK_PRIORITY_REPAIR,
    TASK_PRIORITY_AUTO_SURVEY,
    TASK_PRIORITY_GET_RESOURCE,
    TASK_PRIORITY_SCAVENGE,
    TASK_PRIORITY_CHECK_ASSAULTS,
];
