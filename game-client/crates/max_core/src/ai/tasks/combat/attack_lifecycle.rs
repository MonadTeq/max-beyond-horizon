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

        // `TaskAttack::BeginTurn` (`taskattack.cpp:300-304`): a large target
        // census needs the supply and repair support task.
        if state.support_attack_task.is_none() && state.secondary_targets.len() > 5 {
            let support = TaskKind::support_attack();
            let support_id = ctx.append_task(
                header.team,
                Some(header.id),
                TASK_PRIORITY_SUPPORT_ATTACK,
                support,
            );
            state.support_attack_task = Some(support_id);
        }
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

/// `TaskAttack::CopyTargets` (`taskattack.cpp:1230`) — hand this attack's kill
/// tasks to the surviving attack after a merge.
pub(crate) fn attack_copy_targets(
    ctx: &mut TaskCtx<'_>,
    from_header: TaskHeader,
    from_state: &crate::ai::tasks::AttackState,
    to_attack_id: u32,
) {
    if let Some(to) = ctx.tm.task_mut(to_attack_id) {
        if let TaskKind::Attack(to_state) = &mut to.kind {
            to_state
                .primary_targets
                .extend(from_state.primary_targets.iter().copied());
            to_state
                .secondary_targets
                .extend(from_state.secondary_targets.iter().copied());
        }
    }

    for task_id in from_state.secondary_targets.clone() {
        if let Some(task) = ctx.tm.task_mut(task_id) {
            task.parent = Some(to_attack_id);
        }

        let spotted = ctx.tm.task(task_id).and_then(|task| match &task.kind {
            TaskKind::KillUnit(kill) => kill.spotted_unit,
            _ => None,
        });

        if let Some(index) = spotted {
            if let Some(spot) = ctx.world.ai.players[from_header.team.0 as usize]
                .spotted_units
                .get_mut(index as usize)
            {
                spot.task = Some(to_attack_id);
            }
        }
    }
}

/// `TaskAttack::Finish` (`taskattack.cpp:939`) — tear the attack down, release
/// the support task, the spotter and the kill tasks, and remove the attack.
///
/// A merge clears `secondary_targets` before calling this, so the kill tasks
/// handed to the surviving attack are not removed here.
pub(crate) fn attack_finish(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
) {
    if let Some(support_id) = state.support_attack_task.take() {
        if ctx.tm.has_task(support_id) {
            ctx.tm.task_remove_self(ctx.world, support_id);
        }
    }

    state.leader = None;
    state.leader_task = None;

    if let Some(recon) = state.recon_unit.take() {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, recon, false);
    }

    for task_id in state.secondary_targets.clone() {
        attack_remove_kill_task(ctx, header, state, task_id);
    }

    state.primary_targets.clear();
    state.secondary_targets.clear();
    state.kill_unit_task = None;
    state.support_attack_task = None;
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// Writes the attack state back after a helper mutated it.
fn attack_store_state(
    tm: &mut crate::ai::task_manager::TaskManager,
    attack_id: u32,
    state: &crate::ai::tasks::AttackState,
) {
    if let Some(task) = tm.task_mut(attack_id) {
        if let TaskKind::Attack(current) = &mut task.kind {
            **current = state.clone();
        }
    }
}

/// `TaskAttack::GetLeaderDestination` (`taskattack.cpp:1763`) for the port: the
/// leader's attack site, or its cell when no site is known. The path position
/// of the oracle needs `GroundPath::GetPosition`, which the port does not have.
fn attack_leader_destination(ctx: &TaskCtx<'_>, leader: UnitId) -> Point {
    let Some(info) = ctx.unit(leader) else {
        return Point::ZERO;
    };

    if info.orders == UnitOrder::Idle
        || (info.speed > 0 && (info.attack_site.x != 0 || info.attack_site.y != 0))
    {
        info.attack_site
    } else {
        info.grid
    }
}

/// Deterministic stand-in for `TaskAttack::FindNewSiteForUnit`: the accessible
/// cell around the leader's destination with the lowest
/// `50 * distance(site, destination) + distance(site, unit)` score.
fn attack_group_site(ctx: &TaskCtx<'_>, unit: &UnitInfo, destination: Point) -> Option<Point> {
    let mut best: Option<(i32, Point)> = None;

    for dy in -8..=8 {
        for dx in -8..=8 {
            let site = Point::new(destination.x + dx, destination.y + dy);
            if !crate::ai::threat::in_bounds(site) {
                continue;
            }
            if !ctx.accessible(
                unit.unit_type,
                unit.team,
                site,
                crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) {
                continue;
            }

            let distance = 50 * crate::access::approximate_distance_points(site, destination)
                + crate::access::approximate_distance_points(site, unit.grid);

            if best.map(|(best, _)| distance < best).unwrap_or(true) {
                best = Some((distance, site));
            }
        }
    }

    best.map(|(_, site)| site)
}

/// `TaskAttack::MoveCombatUnit` (`taskattack.cpp:615`) — the support task's
/// units follow the attack group. The site search replaces the oracle's
/// `TransporterMap` flood with the port's `Access_IsAccessible` (the accepted
/// march deviation); the leader/recon planner is not reached for support units.
pub(crate) fn attack_move_combat_unit(
    ctx: &mut TaskCtx<'_>,
    attack_id: u32,
    task_id: u32,
    unit: UnitId,
) -> bool {
    let Some(mut state) = ctx.tm.task(attack_id).and_then(|task| match &task.kind {
        TaskKind::Attack(state) => Some((**state).clone()),
        _ => None,
    }) else {
        return false;
    };

    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    let caution = if state.op_state > attack_state::GATHER_FORCES {
        CautionLevel::AvoidNextTurnsFire
    } else {
        CautionLevel::AvoidAllDamage
    };

    if crate::ai::task::task_retreat_from_danger(ctx.tm, ctx.world, task_id, unit, caution) {
        return true;
    }

    if state.op_state >= attack_state::ATTACK && info.ammo > 0 {
        let Some(target_position) = state.kill_unit_task.and_then(|kill_id| {
            ctx.tm.task(kill_id).and_then(|task| match &task.kind {
                TaskKind::KillUnit(kill) => Some(kill.target_position),
                _ => None,
            })
        }) else {
            return false;
        };

        let base_range = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);
        let mut unit_range = base_range + i32::from(info.speed);

        if crate::access::squared_distance(info.grid, target_position) <= unit_range * unit_range {
            unit_range = base_range;
        }

        if let Some((site, projected_damage)) = attack::choose_site_for_attacker(
            ctx.world,
            &info,
            target_position,
            CautionLevel::AvoidNextTurnsFire,
            unit_range,
            true,
        ) {
            if let Some(mut current) = ctx.unit(unit) {
                current.attack_site = site;
                ctx.write_unit(unit, current);
            }

            if info.grid == site {
                return false;
            }

            if projected_damage < i32::from(info.hits) {
                let priority = ctx.priority_of(task_id);
                let move_kind = TaskKind::move_to(unit, site, 0, CautionLevel::AvoidNextTurnsFire);
                ctx.append_task(info.team, Some(task_id), priority, move_kind);
                return true;
            }
        }
    }

    let leader = attack_determine_leader(ctx, info.team, &mut state);
    attack_store_state(ctx.tm, attack_id, &state);

    let Some(leader) = leader else {
        return false;
    };

    if leader == unit {
        // `PlanMoveForReconUnit` is not reached for support units: the attack's
        // leader is a combat unit or the spotter.
        return false;
    }

    if !ctx.ready_to_take_orders(leader) {
        return false;
    }

    let Some(mut unit_info) = ctx.unit(unit) else {
        return false;
    };

    if unit_info.grid == unit_info.attack_site {
        return false;
    }

    let destination = attack_leader_destination(ctx, leader);
    let Some(site) = attack_group_site(ctx, &unit_info, destination) else {
        return false;
    };

    unit_info.attack_site = site;
    ctx.write_unit(unit, unit_info);

    if site == info.grid {
        return false;
    }

    let priority = ctx.priority_of(task_id);
    let mut move_kind = TaskKind::move_to(unit, site, 0, caution);
    if let TaskKind::Move(move_state) = &mut move_kind {
        move_state.finish_on_arrival = true;
    }
    ctx.append_task(info.team, Some(task_id), priority, move_kind);

    true
}
