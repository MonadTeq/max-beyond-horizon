//! `TaskAttack`: readiness evaluation and enemy assessment.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskAttack::EvaluateAttackReadiness` (`taskattack.cpp:1951`).
pub(crate) fn attack_evaluate_readiness(
    state: &mut crate::ai::tasks::AttackState,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    if state.op_state < attack_state::WAIT {
        state.op_state = attack_state::WAIT;
    }

    let Some(kill_id) = state.kill_unit_task else {
        if state.op_state > attack_state::WAIT {
            state.op_state = attack_state::WAIT;
        }
        return;
    };
    let Some((_, target)) = attack_current_target(ctx, header.team, state) else {
        if state.op_state > attack_state::WAIT {
            state.op_state = attack_state::WAIT;
        }
        return;
    };
    let target_visible = target.is_visible_to_team(header.team);

    if !target_visible && !attack_is_recon_unit_available(ctx.tm, ctx.world, header.team, state) {
        state.op_state = attack_state::WAIT;
        return;
    }

    let target_position = target.grid;
    let mut required_damage = 0;
    let mut projected_damage = 0;

    for task_id in state.secondary_targets.clone() {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(task_id).map(|task| &task.kind) else {
            continue;
        };

        if task_id == kill_id || attack_target_within_range(ctx, header.team, kill, target_position)
        {
            required_damage += i32::from(kill.required_damage);
        }

        projected_damage += kill_unit_total_projected_damage(kill);
    }

    if projected_damage >= required_damage {
        if state.op_state == attack_state::WAIT {
            state.op_state = attack_state::GATHER_FORCES;
            state.attack_zone_reached = false;
        }
    } else if state.op_state > attack_state::WAIT
        && (state.op_state < attack_state::ATTACK
            || !attack_is_any_target_in_range(ctx.tm, ctx.world, header.team, state))
    {
        state.op_state = attack_state::WAIT;
    }

    if state.op_state == attack_state::NORMAL_SEARCH
        && !attack_is_target_group_in_sight(ctx.tm, ctx.world, header.team, state)
    {
        state.op_state = attack_state::ADVANCE;
    }

    if state.op_state >= attack_state::GATHER_FORCES && state.op_state < attack_state::NORMAL_SEARCH
    {
        // C++ learns `attack_zone_reached` from `TaskAttack::MoveUnit`; the
        // reduced attack has no group march, so "the leader is close enough to
        // fire at the target" plays the role of reaching the attack site.
        if let Some(leader) = state.leader.and_then(|leader| ctx.unit(leader)) {
            let range = leader
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE);

            if crate::access::squared_distance(leader.grid, target_position) <= range * range {
                state.attack_zone_reached = true;
            }
        }

        let leader = attack_determine_leader(ctx, header.team, state);
        let leader_ready = leader
            .and_then(|leader| {
                ctx.unit(leader).map(|info| {
                    info.speed > 0
                        && crate::ai::task::task_is_ready_to_take_orders(ctx.world, leader)
                })
            })
            .unwrap_or(false);

        if state.attack_zone_reached
            && leader_ready
            && attack_is_attack_under_control(ctx.tm, ctx.world, header.team, state)
        {
            state.op_state += 1;
            state.attack_zone_reached = false;

            attack_move_units(ctx, header.team, state);
        }

        let mut in_assault_range = false;

        for task_id in &state.secondary_targets {
            let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind)
            else {
                continue;
            };

            for unit_id in &kill.units {
                let Some(unit) = ctx.unit(*unit_id) else {
                    continue;
                };
                let unit_range = crate::combat::get_attack_range(&unit);

                if crate::access::squared_distance(unit.grid, target_position)
                    <= unit_range * unit_range
                {
                    in_assault_range = true;
                    break;
                }
            }

            if in_assault_range {
                break;
            }
        }

        if in_assault_range {
            state.op_state = attack_state::NORMAL_SEARCH;
            state.attack_zone_reached = false;

            attack_move_units(ctx, header.team, state);
        }
    }

    if state.op_state == attack_state::NORMAL_SEARCH || state.op_state == attack_state::BOLD_SEARCH
    {
        let visible = attack_current_target(ctx, header.team, state)
            .map(|(_, target)| target.is_visible_to_team(header.team))
            .unwrap_or(false);

        if visible {
            state.op_state = attack_state::ATTACK;
            state.attack_zone_reached = false;

            attack_move_units(ctx, header.team, state);
        }
    }

    if state.op_state == attack_state::ATTACK
        && !attack_current_target(ctx, header.team, state)
            .map(|(_, target)| target.is_visible_to_team(header.team))
            .unwrap_or(false)
    {
        state.op_state = attack_state::NORMAL_SEARCH;
        state.attack_zone_reached = false;

        attack_move_units(ctx, header.team, state);
    }
}

/// `TaskAttack::AssessEnemyUnits` (`taskattack.cpp:2105`) — keep only relevant
/// primary targets, add the defenders that cover them and merge an attack group
/// whose spotted target already belongs to a same-domain, same-priority attack.
pub(crate) fn attack_assess_enemy_units(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
) {
    // Reset the target links first; relevant ones are re-established below.
    for task_id in &state.secondary_targets {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) else {
            continue;
        };

        if let Some(index) = kill.spotted_unit {
            if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
                .spotted_units
                .get_mut(index as usize)
            {
                spot.task = None;
            }
        }
    }

    let mut base_priority = TASK_PRIORITY_ATTACK_DEFAULT;
    let mut remove = Vec::new();

    for task_id in state.primary_targets.clone() {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(task_id).map(|task| &task.kind) else {
            remove.push(task_id);
            continue;
        };

        let Some((target_id, target)) = kill_unit_target(ctx, header.team, kill) else {
            remove.push(task_id);
            continue;
        };

        let is_relevant = if target.flags & unit_flags::BUILDING != 0
            || target.unit_type == UnitType::Constructor
        {
            let is_enemy = ctx.is_enemy_team(target.team);

            if is_enemy
                && base_priority > TASK_PRIORITY_ATTACK_PRIORITY_TARGET
                && attack::is_priority_target(ctx.world, &target, header.team)
            {
                base_priority = TASK_PRIORITY_ATTACK_PRIORITY_TARGET;
            }

            is_enemy
        } else if target.team == TeamId::ALIEN {
            true
        } else if attack::is_within_reach(ctx.world, &target, header.team) {
            base_priority = TASK_PRIORITY_ATTACK_MOBILE;
            true
        } else {
            false
        };

        if is_relevant {
            if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
                .spotted_units
                .get_mut(kill.spotted_unit.unwrap_or(0) as usize)
            {
                spot.task = Some(header.id);
            }
        } else {
            remove.push(task_id);
        }

        let _ = target_id;
    }

    for task_id in remove {
        attack_remove_kill_task(ctx, header, state, task_id);
    }

    // `TaskAttack::AssessEnemyUnits` (`taskattack.cpp:2116`) — the base priority
    // is re-derived from the primary targets every turn.
    ctx.set_priority(header.id, base_priority);

    let mut remove = Vec::new();

    for task_id in state.secondary_targets.clone() {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(task_id).map(|task| &task.kind) else {
            remove.push(task_id);
            continue;
        };

        let Some((target_id, _)) = kill_unit_target(ctx, header.team, kill) else {
            remove.push(task_id);
            continue;
        };

        let linked = kill
            .spotted_unit
            .and_then(|index| {
                ctx.world.ai.players[header.team.0 as usize]
                    .spotted_units
                    .get(index as usize)
            })
            .map(|spot| spot.task == Some(header.id))
            .unwrap_or(false);

        if linked || attack_is_defender_dangerous(ctx, header.team, state, target_id) {
            if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
                .spotted_units
                .get_mut(kill.spotted_unit.unwrap_or(0) as usize)
            {
                spot.task = Some(header.id);
            }
        } else {
            remove.push(task_id);
        }
    }

    for task_id in remove {
        attack_remove_kill_task(ctx, header, state, task_id);
    }

    // Enemy units covering the primary targets join the attack.
    let candidates: Vec<(u32, UnitId)> = {
        let player = &ctx.world.ai.players[header.team.0 as usize];
        player
            .spotted_units
            .iter()
            .enumerate()
            .filter_map(|(index, spotted)| {
                let unit_id = spotted.unit?;
                Some((index as u32, unit_id))
            })
            .collect()
    };

    for (index, target_id) in candidates {
        let Some(target) = ctx.unit(target_id) else {
            continue;
        };

        if target.team == header.team || !ctx.is_enemy_team(target.team) {
            continue;
        }

        let current_task = ctx.world.ai.players[header.team.0 as usize]
            .spotted_units
            .get(index as usize)
            .and_then(|spot| spot.task);

        if current_task == Some(header.id) {
            continue;
        }

        if !attack_is_defender_dangerous(ctx, header.team, state, target_id) {
            continue;
        }

        if let Some(task_id) = current_task {
            let Some(other) = ctx.tm.task(task_id) else {
                continue;
            };

            let TaskKind::Attack(other_state) = &other.kind else {
                continue;
            };

            // `TaskAttack::GetPriority & TASK_PRIORITY_MASK`: the first kill
            // task's base priority (the target flags are the low byte).
            let same_priority =
                (other.base_priority & TASK_PRIORITY_MASK) == (base_priority & TASK_PRIORITY_MASK);

            if other_state.access_flags == state.access_flags && same_priority {
                attack_copy_targets(ctx, header, state, task_id);
                state.secondary_targets.clear();
                attack_finish(ctx, header, state);
                return;
            }

            continue;
        }

        let mut kill = crate::ai::tasks::KillUnitState::default();
        kill.spotted_unit = Some(index);
        kill.target_position = target.grid;
        kill.target_type = Some(target.unit_type);
        kill.seek_target = true;
        kill.recruit_turn = 0;

        let target_ammo = target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_AMMO);

        if target_ammo > 0 && target.team != TeamId::ALIEN {
            kill.required_damage = target.hits;
            kill.hits = target.hits.saturating_mul(2);
        } else {
            kill.required_damage = 1;
            kill.hits = target.hits;
        }

        let task_id = ctx.append_task(
            header.team,
            Some(header.id),
            base_priority,
            TaskKind::KillUnit(Box::new(kill)),
        );

        if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
            .spotted_units
            .get_mut(index as usize)
        {
            spot.task = Some(header.id);
        }

        state.secondary_targets.push(task_id);
    }

    for task_id in state.secondary_targets.clone() {
        ctx.set_priority(task_id, base_priority);
    }
}

/// `TaskAttack::IsDefenderDangerous` (`taskattack.cpp:2072`) — the defender
/// can fire at one of the primary targets.
pub(crate) fn attack_is_defender_dangerous(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
    target_id: UnitId,
) -> bool {
    let Some(target) = ctx.unit(target_id) else {
        return false;
    };

    if target.ammo == 0 {
        return false;
    }

    let range = crate::combat::get_attack_range(&target) - 3;
    let range = range * range;

    for task_id in &state.primary_targets {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) else {
            continue;
        };

        if let Some((_, primary_target)) = kill_unit_target(ctx, team, kill) {
            if crate::access::squared_distance(primary_target.grid, target.grid) <= range {
                return true;
            }
        }
    }

    false
}
