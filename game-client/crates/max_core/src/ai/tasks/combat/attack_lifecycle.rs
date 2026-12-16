//! `TaskAttack`: task life cycle, recon requests and unit usability.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskAttack::RemoveTask` (`taskattack.cpp:2099`) — drop a kill task and
/// release its units.
pub(crate) fn attack_remove_kill_task(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
    task_id: u32,
) {
    let units = if let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(task_id).map(|task| &task.kind)
    {
        if let Some(index) = kill.spotted_unit {
            if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
                .spotted_units
                .get_mut(index as usize)
            {
                if spot.task == Some(header.id) {
                    spot.task = None;
                }
            }
        }

        kill.units.clone()
    } else {
        Vec::new()
    };

    state.primary_targets.retain(|id| *id != task_id);
    state.secondary_targets.retain(|id| *id != task_id);

    if state.kill_unit_task == Some(task_id) {
        state.kill_unit_task = None;
    }

    // Remove the task before releasing its units: otherwise the unit cleanup
    // re-enters `TaskKillUnit::RemoveUnit` and, with an empty list, notifies this
    // attack about a child that is being removed anyway.
    ctx.tm.remove_task(ctx.world, task_id);

    for unit_id in units {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, unit_id, false);
    }
}

pub(crate) fn attack_begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Attack(state) = kind else {
        return;
    };

    // The oracle creates the first kill task in the `TaskAttack` constructor;
    // the port defers it to the first `BeginTurn`. Populate the primary targets
    // before the land/sea switch so `EvaluateLandAttack` sees them.
    if state.kill_unit_task.is_none() && state.secondary_targets.is_empty() {
        let target_team = state.target_team.unwrap_or(header.team);

        let initial_target = state
            .initial_target
            .filter(|index| {
                spotted_target(ctx, header.team, *index)
                    .and_then(|(unit_id, _, _)| ctx.unit(unit_id))
                    .map(|unit| unit.team == target_team && unit.hits > 0)
                    .unwrap_or(false)
            })
            .or_else(|| attack_choose_initial_target(ctx, header.team, target_team));

        state.initial_target = None;

        if let Some(index) = initial_target {
            attack_create_kill_task(ctx, header, state, index);
        }
    } else if state.kill_unit_task.is_none() {
        attack_choose_first_target(ctx, state);
    } else if let Some(task_id) = state.kill_unit_task {
        if !ctx.tm.has_task(task_id) {
            state.kill_unit_task = None;
            attack_choose_first_target(ctx, state);
        }
    }

    // `TaskAttack::BeginTurn` (`taskattack.cpp:281-289`): on the first turn and
    // with a 1/21 chance each later turn, decide land vs sea and narrow
    // `access_flags`; air is always kept. The RNG roll is short-circuited on
    // `ATTACK_STATE_INIT`, exactly like the oracle.
    if state.op_state == attack_state::INIT || ctx.world.rng.generate_i32(21) == 0 {
        let land_attack = attack_evaluate_land_attack(ctx, header, state);
        state.access_flags = if land_attack {
            unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_LAND_UNIT
        } else {
            unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_SEA_UNIT
        };
    }

    attack_assess_enemy_units(ctx, header, state);

    if state.primary_targets.is_empty() {
        state.secondary_targets.clear();
        ctx.remove_self(header.id);
        return;
    }

    attack_choose_first_target(ctx, state);
    let (safe_air, safe_ground) = attack_safe_distances(ctx.tm, ctx.world, header.team, state);
    state.safe_distance_air = safe_air;
    state.safe_distance_ground = safe_ground;
    attack_update_recon_unit(ctx, header, state);

    state.leader = attack_determine_leader(ctx, header.team, state);
    state.attack_zone_reached = false;
    state.defenders_fire = 0;

    if !state.secondary_targets.is_empty() {
        attack_evaluate_readiness(state, ctx, header);
    }
}

/// `TaskAttack::EndTurn` (`taskattack.cpp:451`) — readiness first, then the
/// turn-end reminders that let idle group members report back to the attack.
pub(crate) fn attack_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Attack(state) = kind else {
        return;
    };

    attack_evaluate_readiness(state, ctx, header);

    if let Some(recon_unit) = state.recon_unit {
        if ctx
            .unit(recon_unit)
            .map(|info| info.speed > 0)
            .unwrap_or(false)
        {
            ctx.remind_move_finished(recon_unit, true);
        }
    }

    // Support-attack and secondary-target units (`taskattack.cpp:458-473`).
    let mut units: Vec<UnitId> = Vec::new();

    if let Some(task_id) = state.support_attack_task {
        if let Some(task) = ctx.tm.task(task_id) {
            if let TaskKind::SupportAttack {
                units: support_units,
                ..
            } = &task.kind
            {
                units.extend(support_units.iter().copied());
            }
        }
    }

    for task_id in state.secondary_targets.clone() {
        if let Some(task) = ctx.tm.task(task_id) {
            if let TaskKind::KillUnit(kill) = &task.kind {
                units.extend(kill.units.iter().copied());
            }
        }
    }

    for unit in units {
        let moves = ctx.unit(unit).map(|info| info.speed > 0).unwrap_or(false);

        // `UnitInfo::IsReadyForOrders(this)` (`unitinfo.cpp:3770`).
        let ready = ctx.ready_to_take_orders(unit) && ctx.tm.unit_task(unit) == Some(header.id);

        if moves && ready {
            ctx.remind_move_finished(unit, true);
        }
    }
}

/// `TaskAttack::AddUnit` (`taskattack.cpp:243`) — the attack itself takes only
/// a spotter; combat units are handled by the kill tasks or the reserve.
pub(crate) fn attack_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::Attack(state) = kind else {
        return;
    };

    let Some(info) = ctx.unit(unit) else {
        return;
    };

    // Refresh the cached safe distances for `IsReconUnitUsable`.
    let (safe_air, safe_ground) = attack_safe_distances(ctx.tm, ctx.world, header.team, state);
    state.safe_distance_air = safe_air;
    state.safe_distance_ground = safe_ground;

    if state.recon_unit.is_none()
        && attack_is_recon_unit_usable(ctx.world, header.team, state, &info)
    {
        state.recon_unit = Some(unit);
        ctx.attach(header.id, unit);
        ctx.remind_move_finished(unit, true);
    } else {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
    }
}

/// `TaskAttack::UpdateReconUnit` (`taskattack.cpp:1157`) — keep or replace the
/// spotter so that it outranges the defenders around the target.
pub(crate) fn attack_update_recon_unit(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
) {
    if state.kill_unit_task.is_none() {
        return;
    }

    let (safe_air, safe_ground) = attack_safe_distances(ctx.tm, ctx.world, header.team, state);

    if let Some(recon_id) = state.recon_unit {
        if let Some(recon) = ctx.unit(recon_id) {
            let scan = recon
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN);

            if recon.unit_type == UnitType::Awac {
                if scan >= safe_air {
                    return;
                }
            } else if scan >= safe_ground {
                return;
            }
        }
    }

    if state.access_flags & unit_flags::MOBILE_SEA_UNIT != 0 {
        if !attack_find_recon_unit(ctx, header, state, UnitType::Escort, safe_ground)
            && !attack_find_recon_unit(ctx, header, state, UnitType::Awac, safe_air)
        {
            attack_request_recon_unit(ctx, header, state, UnitType::Escort, safe_ground);
            attack_request_recon_unit(ctx, header, state, UnitType::Awac, safe_air);
        }
    } else if state.access_flags & unit_flags::MOBILE_LAND_UNIT != 0 {
        if !attack_find_recon_unit(ctx, header, state, UnitType::Scout, safe_ground)
            && !attack_find_recon_unit(ctx, header, state, UnitType::Scanner, safe_ground)
            && !attack_find_recon_unit(ctx, header, state, UnitType::Awac, safe_air)
            && !attack_request_recon_unit(ctx, header, state, UnitType::Scout, safe_ground)
        {
            attack_request_recon_unit(ctx, header, state, UnitType::Scanner, safe_ground);
            attack_request_recon_unit(ctx, header, state, UnitType::Awac, safe_air);
        }
    } else if !attack_find_recon_unit(ctx, header, state, UnitType::Awac, safe_air) {
        attack_request_recon_unit(ctx, header, state, UnitType::Awac, 0);
    }
}

/// `TaskAttack::FindReconUnit` (`taskattack.cpp:1009`).
pub(crate) fn attack_find_recon_unit(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
    unit_type: UnitType,
    safe_distance: i32,
) -> bool {
    let team = header.team;
    let current_values = &ctx.world.team_units[team.0 as usize];

    if current_values
        .current_unit_values(unit_type as u16)
        .get_attribute(crate::unit_values::ATTRIB_SCAN)
        < safe_distance
    {
        return false;
    }

    let list_kind = if crate::access::unit_type_flags(unit_type) & unit_flags::MOBILE_AIR_UNIT != 0
    {
        UnitListKind::MobileAir
    } else {
        UnitListKind::MobileLandSea
    };

    let mut new_recon: Option<UnitId> = None;

    for unit_id in ctx.list(list_kind) {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if info.team != team
            || info.unit_type != unit_type
            || info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN)
                < safe_distance
            || crate::ai::task::task_is_repair_due(&info, true)
        {
            continue;
        }

        if !crate::ai::task::task_is_recruitable(
            ctx.tm,
            ctx.world,
            unit_id,
            team,
            ctx.priority_of(header.id),
        ) {
            continue;
        }

        let has_task = ctx.tm.unit_task(unit_id).is_some();
        let prefer = match new_recon {
            None => true,
            Some(candidate) => ctx.tm.unit_task(candidate).is_some() && !has_task,
        };

        if prefer {
            new_recon = Some(unit_id);
        }
    }

    let Some(new_recon) = new_recon else {
        return false;
    };

    if let Some(old_recon) = state.recon_unit {
        if old_recon != new_recon {
            ctx.tm
                .clear_unit_tasks_and_remind_available(ctx.world, old_recon, false);
        }
    }

    ctx.tm.remove_unit_tasks(ctx.world, new_recon);
    ctx.attach(header.id, new_recon);
    state.recon_unit = Some(new_recon);

    true
}

/// `TaskAttack::RequestReconUnit` (`taskattack.cpp:971`).
pub(crate) fn attack_request_recon_unit(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
    unit_type: UnitType,
    safe_distance: i32,
) -> bool {
    let team = header.team;
    let current_values = &ctx.world.team_units[team.0 as usize];

    if current_values
        .current_unit_values(unit_type as u16)
        .get_attribute(crate::unit_values::ATTRIB_SCAN)
        < safe_distance
    {
        return false;
    }

    if let Some(recon_id) = state.recon_unit {
        if let Some(recon) = ctx.unit(recon_id) {
            if recon.unit_type == unit_type {
                return true;
            }
        }

        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, recon_id, false);
        state.recon_unit = None;
    }

    if state.managed_unit_types.contains(&unit_type) {
        return true;
    }

    let position = attack_current_target(ctx, team, state)
        .map(|(_, target)| target.grid)
        .unwrap_or(state.site);

    let mut obtain_kind = TaskKind::obtain_units(position);
    crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, unit_type);

    state.managed_unit_types.push(unit_type);

    ctx.append_task(
        team,
        Some(header.id),
        ctx.priority_of(header.id),
        obtain_kind,
    );

    true
}

/// `TaskAttack::IsUnitUsable` — only a spotter (`taskattack.cpp:75`).
pub(crate) fn attack_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    state: &crate::ai::tasks::AttackState,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    if info.team != header.team || info.hits == 0 {
        return false;
    }

    state.recon_unit.is_none() && attack_is_recon_unit_usable(world, header.team, state, info)
}

/// `TaskAttack`/`TaskKillUnit`/`TaskFrontalAttack`/`TaskRetreat` —
/// `IsUnitTransferable` (`task.cpp:571`) considering the parent.
pub(crate) fn is_unit_transferable(
    world: &crate::game::GameState,
    task: &crate::ai::Task,
    unit: &UnitInfo,
) -> bool {
    match task.parent {
        Some(parent) => match world.ai.task_manager.task(parent) {
            Some(parent_task) => parent_task
                .kind
                .is_unit_transferable(world, parent_task, unit),
            None => true,
        },
        None => {
            let _ = unit;
            true
        }
    }
}

/// `TaskKillUnit::IsUnitUsable` (`taskkillunit.cpp:502`).
pub(crate) fn kill_unit_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    state: &crate::ai::tasks::KillUnitState,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    if info.team != header.team || info.hits == 0 || state.spotted_unit.is_none() {
        return false;
    }

    if world.turn_counter < state.recruit_turn {
        return false;
    }

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    if rounds <= 0 || i32::from(info.ammo) < rounds || state.managed_unit == Some(unit) {
        return false;
    }

    state.weight_table.get_weight(info.unit_type) != 0
        && i32::from(state.hits) > kill_unit_total_projected_damage(state)
}
