//! Task dispatch: init, turn, unit and child processing.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// `Init` for combat classes.
pub fn init(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Attack(state) => {
            // `TaskAttack::Init` (`taskattack.cpp:271`).
            state.access_flags = unit_flags::MOBILE_AIR_UNIT
                | unit_flags::MOBILE_SEA_UNIT
                | unit_flags::MOBILE_LAND_UNIT;
            let _ = (ctx, header);
            true
        }
        TaskKind::KillUnit(_) => true,
        TaskKind::FrontalAttack { .. } => frontal_attack_init(kind, ctx, header),
        TaskKind::WaitToAttack { .. } => wait_to_attack_init(kind, ctx, header),
        TaskKind::Retreat { .. } => {
            retreat_run(kind, ctx, header);
            true
        }
        TaskKind::SupportAttack { .. } => true,
        TaskKind::AttackReserve { .. }
        | TaskKind::DefenseReserve { .. }
        | TaskKind::Escort { .. } => true,
        _ => false,
    }
}

/// `BeginTurn` for combat classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Attack(_) => {
            attack_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::KillUnit(_) => {
            kill_unit_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::FrontalAttack { .. } => {
            frontal_attack_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::WaitToAttack { .. } => {
            wait_to_attack_run(kind, ctx, header);
            true
        }
        TaskKind::Retreat { .. } => {
            retreat_run(kind, ctx, header);
            true
        }
        TaskKind::SupportAttack { .. } => {
            support_attack_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::AttackReserve { .. } => {
            // `TaskAttackReserve` has no `BeginTurn`: `Task::BeginTurn` calls
            // `EndTurn` (`task.cpp:631`), which reloads/repairs the pool.
            attack_reserve_end_turn(kind, ctx, header);
            true
        }
        TaskKind::DefenseReserve { .. } => {
            defense_reserve_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::Escort { .. } => {
            escort_end_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `EndTurn` for combat classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Attack(_) => {
            attack_end_turn(kind, ctx, header);
            true
        }
        TaskKind::KillUnit(_) => {
            kill_unit_end_turn(kind, ctx, header);
            true
        }
        // `Task::BeginTurn()` calls `EndTurn()` (`task.cpp:631`), so classes
        // without their own `BeginTurn` override (WaitToAttack, Retreat,
        // Escort) use their turn-end helper here. `TaskFrontalAttack` has its
        // own `EndTurn` (`IssueOrders` or `Finish`).
        TaskKind::FrontalAttack { .. } => {
            frontal_attack_end_turn(kind, ctx, header);
            true
        }
        TaskKind::WaitToAttack { .. } => {
            wait_to_attack_run(kind, ctx, header);
            true
        }
        TaskKind::Retreat { .. } => {
            retreat_run(kind, ctx, header);
            true
        }
        TaskKind::SupportAttack { .. } => {
            support_attack_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::AttackReserve { .. } => {
            attack_reserve_end_turn(kind, ctx, header);
            true
        }
        TaskKind::DefenseReserve { .. } => {
            // `TaskDefenseReserve::EndTurn` (`taskdefensereserve.cpp:301`): the
            // maintenance pass and the threat-sized `PlanDefenses` calls.
            defense_reserve_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Escort { .. } => {
            escort_end_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `TaskSupportAttack::BeginTurn` — gather support units.
pub(crate) fn support_attack_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::SupportAttack {
        units, unit_flags, ..
    } = kind
    else {
        return;
    };

    units.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));

    for unit_id in ctx.list(UnitListKind::MobileLandSea) {
        if units.contains(&unit_id) {
            continue;
        }

        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };
        if info.team != header.team || info.hits == 0 || info.flags & *unit_flags == 0 {
            continue;
        }

        if crate::ai::task::task_is_recruitable(
            ctx.tm,
            ctx.world,
            unit_id,
            header.team,
            ctx.priority_of(header.id),
        ) {
            units.push(unit_id);
            ctx.attach(header.id, unit_id);
        }
    }

    if units.is_empty() {
        ctx.remove_self(header.id);
    }
}

/// `TaskDefenseReserve::BeginTurn` — the defense reserve at the site.
///
/// The oracle's `BeginTurn` only schedules the turn-end pass
/// (`taskdefensereserve.cpp:295-299`); the recruitment and the walk home are the
/// port's `AddUnit`-offering stand-in (the task manager offers a unit to the closest
/// task in `TaskAttackReserve::AddUnit`, which the port's `begin_turn` replaces).
pub(crate) fn defense_reserve_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    // `TaskDefenseReserve::BeginTurn` (`taskdefensereserve.cpp:295-299`): the oracle
    // appends a `RemindTurnEnd` reminder so `EndTurn` — the maintenance pass and the
    // `PlanDefenses` sizing — runs every turn even though the task has no `BeginTurn`
    // work of its own.
    ctx.remind_turn_end(header.id, false);

    let site = {
        let TaskKind::DefenseReserve { managers, site } = kind else {
            return;
        };

        for manager in managers.iter_mut() {
            let mut kept = Vec::with_capacity(manager.units.len());

            for unit_id in manager.units.drain(..) {
                match ctx.unit(unit_id) {
                    Some(info) if info.hits > 0 => kept.push(unit_id),
                    Some(info) => manager.asset_value -= crate::get_normal_rate_build_cost(&info),
                    None => {}
                }
            }

            manager.units = kept;
        }

        *site
    };

    if defense_reserve_units(kind).is_empty() {
        // Recruiting: the first suitable team unit.
        let mut recruited = None;

        for unit_id in ctx.list(UnitListKind::MobileLandSea) {
            if defense_reserve_is_unit_usable(ctx.world, header, kind, unit_id)
                && crate::ai::task::task_is_recruitable(
                    ctx.tm,
                    ctx.world,
                    unit_id,
                    header.team,
                    ctx.priority_of(header.id),
                )
            {
                recruited = Some(unit_id);
                break;
            }
        }

        if let Some(unit_id) = recruited {
            defense_reserve_add_unit(kind, ctx, header, unit_id);
        }
    }

    for unit_id in defense_reserve_units(kind) {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };
        if info.orders != UnitOrder::Await && info.orders != UnitOrder::Sentry {
            continue;
        }

        let dx = i32::from(info.grid.x) - i32::from(site.x);
        let dy = i32::from(info.grid.y) - i32::from(site.y);

        if dx * dx + dy * dy > 9 {
            let priority = ctx.priority_of(header.id).max(TASK_PRIORITY_FOLLOW_DEFENSE);
            let move_kind = TaskKind::move_to(unit_id, site, 9, CautionLevel::AvoidNextTurnsFire);
            ctx.append_task(info.team, Some(header.id), priority, move_kind);
        }
    }
}

/// `Execute(unit)` for combat classes.
pub fn execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::KillUnit(_) => kill_unit_execute(kind, ctx, header, unit),
        TaskKind::Attack(_) => {
            let Some(kill_task) = (match kind {
                TaskKind::Attack(state) => state.kill_unit_task,
                _ => None,
            }) else {
                return false;
            };

            ctx.tm.task_execute(ctx.world, kill_task, unit)
        }
        TaskKind::WaitToAttack { .. } => false,
        TaskKind::FrontalAttack { .. } => frontal_attack_execute(kind, ctx, header, unit),
        TaskKind::AttackReserve { .. } => attack_reserve_execute(kind, ctx, header, unit),
        TaskKind::DefenseReserve { .. } => {
            defense_reserve_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::Escort { .. } => {
            escort_end_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `AddUnit(unit)` for combat classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::Attack(_) => attack_add_unit(kind, ctx, header, unit),
        TaskKind::KillUnit(_) => kill_unit_add_unit(kind, ctx, header, unit),
        TaskKind::FrontalAttack { units1, .. } => {
            if !units1.contains(&unit) {
                units1.push(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::SupportAttack { units, .. } => {
            if !units.contains(&unit) {
                units.push(unit);
                ctx.attach(header.id, unit);
            }
        }
        TaskKind::AttackReserve { .. } => attack_reserve_add_unit(kind, ctx, header, unit),
        TaskKind::DefenseReserve { .. } => defense_reserve_add_unit(kind, ctx, header, unit),
        TaskKind::Escort { escort, .. } => {
            if escort.is_none() {
                *escort = Some(unit);
                ctx.attach(header.id, unit);
            }
        }
        _ => {}
    }
}

/// `RemoveUnit(unit)` for combat classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::KillUnit(_) => kill_unit_remove_unit(kind, ctx, header, unit),
        TaskKind::Attack(_) => {}
        TaskKind::FrontalAttack { units1, units2, .. } => {
            units1.retain(|id| *id != unit);
            units2.retain(|id| *id != unit);

            if units1.is_empty() && units2.is_empty() {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::SupportAttack { units, .. } => {
            units.retain(|id| *id != unit);

            if units.is_empty() {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::DefenseReserve { .. } => {
            // `TaskDefenseReserve::RemoveUnit` (`taskdefensereserve.cpp:448`) — the
            // pool outlives its members: the task keeps planning new defenses.
            defense_reserve_remove_unit(kind, ctx, header, unit);
        }
        TaskKind::AttackReserve {
            units, total_worth, ..
        } => {
            // `TaskAttackReserve::RemoveUnit` — the reserve stays alive.
            if let Some(info) = ctx.unit(unit) {
                *total_worth -= crate::ai::strategy::normal_rate_build_cost(
                    ctx.world,
                    header.team,
                    info.unit_type,
                );
            }

            units.retain(|id| *id != unit);
        }
        TaskKind::Escort { escort, target, .. } => {
            if *escort == Some(unit) || *target == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::WaitToAttack { attacker } => {
            if *attacker == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        TaskKind::Retreat {
            unit_to_retreat, ..
        } => {
            if *unit_to_retreat == Some(unit) {
                ctx.remove_self(header.id);
            }
        }
        _ => {}
    }
}

/// `RemoveSelf()` for combat classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::Attack(state) => {
            for task_id in state.secondary_targets.clone() {
                attack_remove_kill_task(ctx, header, state, task_id);
            }

            if let Some(recon) = state.recon_unit {
                ctx.tm
                    .clear_unit_tasks_and_remind_available(ctx.world, recon, false);
                state.recon_unit = None;
            }

            state.primary_targets.clear();
            state.secondary_targets.clear();
            state.kill_unit_task = None;

            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::KillUnit(state) => {
            let parent = header.parent;
            let units = state.units.clone();

            // `TaskKillUnit::RemoveSelf`: release the members, then notify the
            // parent. Removing the task first prevents the unit cleanup from
            // re-entering this task's `RemoveUnit`.
            ctx.tm.remove_task(ctx.world, header.id);

            for unit in units {
                ctx.tm
                    .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
            }

            if let Some(parent) = parent {
                if ctx.tm.has_task(parent) {
                    ctx.tm.task_child_complete(ctx.world, parent, header.id);
                }
            }

            true
        }
        TaskKind::AttackReserve { units, .. } => {
            for unit in units.clone() {
                ctx.tm
                    .clear_unit_tasks_and_remind_available(ctx.world, unit, true);
            }

            units.clear();
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::DefenseReserve { managers, .. } => {
            // `TaskDefenseReserve::RemoveSelf` (`taskdefensereserve.cpp:438`):
            // `ClearUnitsList` releases every pool member.
            let units: Vec<UnitId> = managers
                .iter()
                .flat_map(|manager| manager.units.iter().copied())
                .collect();

            for unit in units {
                ctx.tm
                    .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
            }

            for manager in managers.iter_mut() {
                manager.units.clear();
                manager.asset_value = 0;
            }

            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::FrontalAttack { .. }
        | TaskKind::WaitToAttack { .. }
        | TaskKind::SupportAttack { .. }
        | TaskKind::Escort { .. }
        | TaskKind::Retreat { .. } => {
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` for combat classes.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    match kind {
        TaskKind::Attack(state) => {
            state.primary_targets.retain(|task| *task != child);
            state.secondary_targets.retain(|task| *task != child);

            if state.kill_unit_task == Some(child) {
                state.kill_unit_task = None;
            }

            if state.secondary_targets.is_empty() {
                ctx.remove_self(header.id);
            } else if state.kill_unit_task.is_none() {
                // `TaskAttack::ChildComplete` (`taskattack.cpp:308`): pick the
                // next target of the group.
                attack_choose_first_target(ctx, state);
            }

            true
        }
        TaskKind::KillUnit(_) => {
            kill_unit_child_complete(kind, ctx, header, child);
            true
        }
        TaskKind::FrontalAttack { .. }
        | TaskKind::SupportAttack { .. }
        | TaskKind::AttackReserve { .. }
        | TaskKind::DefenseReserve { .. }
        | TaskKind::Escort { .. } => {
            let _ = (ctx, header, child);
            true
        }
        _ => false,
    }
}
