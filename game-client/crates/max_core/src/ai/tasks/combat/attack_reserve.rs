//! `TaskAttackReserve` and the reserve usability hooks.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskAttackReserve
// ---------------------------------------------------------------------------

/// `TaskAttackReserve::IsUnitUsable` (`taskattackreserve.cpp:75`).
pub(crate) fn attack_reserve_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    if info.team != header.team || info.hits == 0 {
        return false;
    }

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    // C++ also accepts factories/builders here and runs their production /
    // building branches in `AddUnit`. In this port those branches live in
    // `TaskManageBuildings` (A.3), so the reserve takes only armed mobile units;
    // otherwise it would pull a factory away from `plan_unit_production`.
    rounds > 0 && i32::from(info.ammo) >= rounds && info.speed > 0
}

/// `TaskAttackReserve::AddUnit` (`taskattackreserve.cpp:98`).
///
/// Armed, mobile units join the pool and are immediately offered to the closest
/// same-team task that can use them (a kill task of an attack, a defense
/// reserve, …). Without such a task the unit stays in the reserve, which is how
/// the AI accumulates an army before an assault.
///
/// The C++ factory/builder production branch (`taskattackreserve.cpp:136-228`)
/// stays in `TaskManageBuildings` (`plan_unit_production`, A.3), so it is not
/// duplicated here.
pub(crate) fn attack_reserve_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::AttackReserve { units, .. } = kind else {
        return;
    };

    let Some(info) = ctx.unit(unit) else {
        return;
    };

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    if rounds > 0 {
        if info.speed == 0 {
            ctx.tm
                .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
            return;
        }

        // Find the closest same-team task that can use the unit before touching
        // the unit's task list: the handler owns a copy of the reserve state, so
        // a re-entrant `TaskAttackReserve::RemoveUnit` through the manager would
        // be overwritten when this handler's state is written back.
        let mut best_task: Option<(u32, i32)> = None;

        for task in ctx.tm.tasks() {
            if task.team != header.team
                || task.id == header.id
                || task.get_type() == crate::ai::task::TASK_TYPE_ATTACK_RESERVE
            {
                continue;
            }

            if !task.kind.is_unit_usable(ctx.world, task.header(), unit) {
                continue;
            }

            let bounds = ctx.tm.task_get_bounds(ctx.world, task.id);
            let dx = i32::from(info.grid.x) - bounds.ulx;
            let dy = i32::from(info.grid.y) - bounds.uly;
            let distance = dx * dx + dy * dy;

            if best_task
                .map(|(_, best_distance)| distance < best_distance)
                .unwrap_or(true)
            {
                best_task = Some((task.id, distance));
            }
        }

        if let Some((best_task, _)) = best_task {
            // `unit.RemoveTasks(); best_task->AddUnit(unit);` — the unit leaves
            // the pool (and the previous task list).
            units.retain(|id| *id != unit);
            ctx.tm.remove_unit_tasks(ctx.world, unit);
            ctx.tm.task_add_unit(ctx.world, best_task, unit);
        } else {
            if !units.contains(&unit) {
                units.push(unit);
            }

            ctx.attach(header.id, unit);
        }
    }
}

/// `TaskAttackReserve::EndTurn` (`taskattackreserve.cpp:234`) — reload, repair
/// and upgrade the pool members, then let them report their movement.
pub(crate) fn attack_reserve_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::AttackReserve { units, .. } = kind else {
        return;
    };

    let opponent = ctx.world.ai.settings.opponent;
    let mut scheduled = Vec::new();

    for unit_id in units.clone() {
        if ctx.tm.unit_task(unit_id) != Some(header.id) {
            continue;
        }

        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        let rounds = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
        let base_ammo = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_AMMO);
        let base_hits = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_HITS);

        if i32::from(info.ammo) < rounds
            || (info.flags & unit_flags::STATIONARY != 0 && i32::from(info.ammo) < base_ammo / 2)
        {
            scheduled.push(TaskKind::reload(unit_id));
        } else if i32::from(info.hits) < base_hits / 2 && opponent >= Opponent::Apprentice as u8 {
            scheduled.push(TaskKind::repair(unit_id));
        } else if info.flags
            & (unit_flags::MOBILE_AIR_UNIT
                | unit_flags::MOBILE_SEA_UNIT
                | unit_flags::MOBILE_LAND_UNIT)
            != 0
            && info.flags & unit_flags::REGENERATING_UNIT == 0
            && opponent >= Opponent::Expert as u8
            && ctx.world.ai.players[header.team.0 as usize].should_upgrade_unit(ctx.world, &info)
        {
            scheduled.push(TaskKind::upgrade(unit_id));
        }
    }

    for task_kind in scheduled {
        ctx.append_task(header.team, None, TASK_PRIORITY_REPAIR, task_kind);
    }

    for unit_id in units.clone() {
        let moves = ctx
            .unit(unit_id)
            .map(|info| info.speed > 0)
            .unwrap_or(false);
        let ready =
            ctx.ready_to_take_orders(unit_id) && ctx.tm.unit_task(unit_id) == Some(header.id);

        if moves && ready {
            ctx.remind_move_finished(unit_id, false);
        }
    }
}

/// `TaskAttackReserve::Execute` (`taskattackreserve.cpp:267`).
pub(crate) fn attack_reserve_execute(
    _kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    if info.speed == 0 || !ctx.ready_to_take_orders(unit) {
        return false;
    }

    if attack::evaluate_attack(ctx.tm, ctx.world, unit, true) {
        true
    } else {
        attack_reserve_chase_attacker(ctx, header, unit)
    }
}

/// `AiAttack_GetAttackTask` (`aiattack.cpp:1088`) — the attack task behind a
/// unit, walking up through its movement/kill tasks.
pub(crate) fn attack_task_of(ctx: &TaskCtx<'_>, unit: UnitId) -> Option<u32> {
    let mut task_id = ctx.tm.unit_task(unit)?;

    loop {
        let task = ctx.tm.task(task_id)?;

        match task.get_type() {
            crate::ai::task::TASK_TYPE_ATTACK => return Some(task_id),
            crate::ai::task::TASK_TYPE_MOVE
            | crate::ai::task::TASK_TYPE_FIND_PATH
            | crate::ai::task::TASK_TYPE_KILL_UNIT => {
                task_id = task.parent?;
            }
            _ => return None,
        }
    }
}

/// `AiAttack_FollowAttacker` (`aiattack.cpp:1113`) — the reserve follows the
/// closest attacking unit; without an attack it goes home.
pub(crate) fn attack_reserve_chase_attacker(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(unit_info) = ctx.unit(unit) else {
        return false;
    };

    let mut leader: Option<UnitId> = None;
    let mut minimum_distance = i32::MAX;
    let mut leader_in_execution = false;

    for list_kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
        for other_id in ctx.list(list_kind) {
            let Some(other) = ctx.unit(other_id) else {
                continue;
            };

            if other.team != header.team {
                continue;
            }

            let Some(attack_id) = attack_task_of(ctx, other_id) else {
                continue;
            };

            let Some(task) = ctx.tm.task(attack_id) else {
                continue;
            };

            if task.compare_priority(ctx.world, TASK_PRIORITY_FOLLOW_ATTACK) > 0 {
                continue;
            }

            let in_execution = matches!(
                &task.kind,
                TaskKind::Attack(state) if state.op_state >= attack_state::ADVANCE
            );

            let distance = crate::access::squared_distance(unit_info.grid, other.grid);

            let replace = leader.is_none()
                || (!leader_in_execution && in_execution)
                || (leader_in_execution == in_execution && distance < minimum_distance);

            if replace {
                leader = Some(other_id);
                minimum_distance = distance;
                leader_in_execution = in_execution;
            }
        }
    }

    if let Some(leader_id) = leader {
        let target_position = attack_task_of(ctx, leader_id)
            .and_then(|attack_id| ctx.tm.task(attack_id))
            .and_then(|task| match &task.kind {
                TaskKind::Attack(state) => state.kill_unit_task,
                _ => None,
            })
            .and_then(|kill_id| ctx.tm.task(kill_id))
            .and_then(|task| match &task.kind {
                TaskKind::KillUnit(kill) => Some(kill.target_position),
                _ => None,
            })
            .or_else(|| ctx.unit(leader_id).map(|info| info.grid))
            .unwrap_or(unit_info.grid);

        let range = unit_info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);

        let destination = attack::choose_site_for_attacker(
            ctx.world,
            &unit_info,
            target_position,
            CautionLevel::AvoidNextTurnsFire,
            range,
            true,
        )
        .map(|(site, _)| site)
        .unwrap_or(target_position);

        if destination != unit_info.grid {
            let move_kind =
                TaskKind::move_to(unit, destination, 0, CautionLevel::AvoidNextTurnsFire);
            ctx.append_task(
                header.team,
                Some(header.id),
                TASK_PRIORITY_FOLLOW_ATTACK,
                move_kind,
            );
        }

        return true;
    }

    // `TaskMoveHome(unit, this)` — no attacker to follow.
    let move_home = TaskKind::MoveHome {
        unit: Some(unit),
        site: Point::ZERO,
    };
    ctx.append_task(
        header.team,
        Some(header.id),
        TASK_PRIORITY_FOLLOW_ATTACK,
        move_home,
    );

    true
}

/// `TaskDefenseReserve::IsUnitUsable`.
pub(crate) fn defense_reserve_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team
        && info.hits > 0
        && info.ammo > 0
        && (info.is_ground() || info.is_amphibious())
}

/// `TaskSupportAttack::IsUnitUsable` (`unit_flags` — the support class).
pub(crate) fn support_attack_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    kind: &TaskKind,
    unit: UnitId,
) -> bool {
    let TaskKind::SupportAttack { unit_flags, .. } = kind else {
        return false;
    };

    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team && info.hits > 0 && info.flags & *unit_flags != 0
}
