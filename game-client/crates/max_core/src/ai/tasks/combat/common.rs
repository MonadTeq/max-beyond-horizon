//! Shared damage, target and attack-share helpers.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Common helpers
// ---------------------------------------------------------------------------

/// The `TaskKillUnit` target by `SpottedUnit` index (`AiPlayer::spotted_units`).
pub(crate) fn spotted_target(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    index: u32,
) -> Option<(UnitId, Point, UnitType)> {
    let player = &ctx.world.ai.players[team.0 as usize];
    let spotted = player.spotted_units.get(index as usize)?;
    let unit_id = spotted.unit?;
    let info = ctx.unit(unit_id)?;

    Some((unit_id, spotted.last_position, info.unit_type))
}

/// The `SpottedUnit` target without `TaskCtx` (for the `aiattack.cpp` layer).
pub(crate) fn spotted_target_for_ai(
    world: &crate::game::GameState,
    team: TeamId,
    index: u32,
) -> Option<(UnitId, Point, UnitType)> {
    let player = &world.ai.players[team.0 as usize];
    let spotted = player.spotted_units.get(index as usize)?;
    let unit_id = spotted.unit?;
    let info = world.unit(unit_id)?;

    Some((unit_id, spotted.last_position, info.unit_type))
}

/// `TaskKillUnit::GetProjectedDamage` (static) — the group's total damage.
pub(crate) fn kill_unit_total_projected_damage(state: &crate::ai::tasks::KillUnitState) -> i32 {
    state.unit_damages.iter().map(|entry| entry.damage).sum()
}

/// The live target of a kill task (`TaskKillUnit::GetUnitSpotted`).
pub(crate) fn kill_unit_target(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::KillUnitState,
) -> Option<(UnitId, UnitInfo)> {
    let (unit_id, _, _) = spotted_target(ctx, team, state.spotted_unit?)?;
    let info = ctx.unit(unit_id)?;

    Some((unit_id, info))
}

/// `TaskKillUnit::GetProjectedDamage(attacker, target)` (static) — expected damage.
///
/// `AiAttack_GetAttackPotential` already accounts for sabotage, so the result is
/// multiplied by the attacker's rounds; a target that cannot answer (immobile and
/// outranged, or a type the attacker cannot be hit by) additionally yields
/// `hits - 1`, as in C++.
pub(crate) fn get_projected_damage(
    world: &crate::game::GameState,
    attacker: &UnitInfo,
    target: &UnitInfo,
) -> i32 {
    let rounds = attacker
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    let mut damage_potential = attack::get_attack_potential(world, attacker, target) * rounds;

    if target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ATTACK)
        > 0
    {
        let target_speed = target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_SPEED);
        let attacker_range = attacker
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);
        let target_range = target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);

        if (target_speed == 0 && attacker_range > target_range)
            || !crate::access::is_valid_attack_target_type(target.unit_type, attacker.unit_type)
        {
            damage_potential += i32::from(target.hits) - 1;
        }
    }

    damage_potential
}

/// `TaskKillUnit::IsUnitSuitable` — the unit can join the kill task.
pub(crate) fn is_unit_suitable(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::KillUnitState,
    unit: UnitId,
) -> bool {
    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    if info.team != team || info.hits == 0 || state.spotted_unit.is_none() {
        return false;
    }

    if ctx.world.turn_counter < state.recruit_turn {
        return false;
    }

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    if rounds <= 0 || i32::from(info.ammo) < rounds {
        return false;
    }

    if state.managed_unit == Some(unit) {
        return false;
    }

    if state.weight_table.get_weight(info.unit_type) == 0 {
        return false;
    }

    i32::from(state.hits) > kill_unit_total_projected_damage(state)
}

/// `TaskAttack::GetUnitValue` (`taskattack.cpp:2205`) — the build cost of the
/// units assigned to the attack's kill tasks.
pub(crate) fn attack_unit_value(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    attack_state: &crate::ai::tasks::AttackState,
) -> i32 {
    let mut result = 0;

    for task_id in &attack_state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };

        if let TaskKind::KillUnit(kill) = &task.kind {
            for unit_id in &kill.units {
                if let Some(unit) = world.unit(*unit_id) {
                    result += crate::ai::strategy::normal_rate_build_cost(
                        world,
                        unit.team,
                        unit.unit_type,
                    );
                }
            }
        }
    }

    result
}

/// `TaskKillUnit::IsAttackShareLeft` — the attack draws units up to its share
/// of the team's military value.
pub(crate) fn is_attack_share_left(ctx: &TaskCtx<'_>, team: TeamId, header: TaskHeader) -> bool {
    let Some(parent_id) = header.parent else {
        return true;
    };

    let Some(TaskKind::Attack(attack_state)) = ctx.tm.task(parent_id).map(|task| &task.kind) else {
        return true;
    };

    let share = ctx.world.ai.players[team.0 as usize].attack_value_share;

    attack_unit_value(ctx.tm, ctx.world, attack_state) < share
}

/// `TaskAttack::GetDefendersFire` (`taskattack.cpp:2217`) — the fire of the
/// armed enemies covering the current target, counted once per target and turn.
pub(crate) fn attack_get_defenders_fire(
    ctx: &mut TaskCtx<'_>,
    team: TeamId,
    kill_task_id: u32,
    kill_state: &crate::ai::tasks::KillUnitState,
) -> i32 {
    let Some((target_id, target)) = kill_unit_target(ctx, team, kill_state) else {
        return 0;
    };

    let Some(parent_id) = ctx.tm.task(kill_task_id).and_then(|task| task.parent) else {
        return 0;
    };

    let turn = ctx.world.turn_counter;

    let needs_update = {
        let Some(TaskKind::Attack(attack_state)) = ctx.tm.task(parent_id).map(|task| &task.kind)
        else {
            return 0;
        };

        attack_state.fire_target != Some(target_id) || attack_state.fire_turn != turn
    };

    if needs_update {
        let position = kill_state.target_position;
        let mut defenders_fire = 0;

        let player = &ctx.world.ai.players[team.0 as usize];
        for spotted in &player.spotted_units {
            let Some(unit_id) = spotted.unit else {
                continue;
            };
            if unit_id == target_id {
                continue;
            }
            let Some(unit) = ctx.world.unit(unit_id) else {
                continue;
            };

            if unit.hits == 0 || unit.ammo == 0 || !player.is_enemy_team(ctx.world, unit.team) {
                continue;
            }

            let range = crate::combat::get_attack_range(unit);
            if range > 0 && crate::access::squared_distance(unit.grid, position) <= range * range {
                defenders_fire += unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_ATTACK)
                    * unit
                        .base_values
                        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
            }
        }

        let _ = target;

        if let Some(TaskKind::Attack(attack_state)) =
            ctx.tm.task_mut(parent_id).map(|task| &mut task.kind)
        {
            attack_state.fire_target = Some(target_id);
            attack_state.fire_turn = turn;
            attack_state.defenders_fire = defenders_fire;
        }
    }

    match ctx.tm.task(parent_id).map(|task| &task.kind) {
        Some(TaskKind::Attack(attack_state)) => attack_state.defenders_fire,
        _ => 0,
    }
}

/// `TaskKillUnit::UpdateDemand` (`taskkillunit.cpp:511`) — recompute the required
/// damage and the group's target damage (`hits`).
///
/// Unlike the earlier reduced version this does **not** recompute the unit
/// contributions: `unit_damages` keeps the damage each unit was counted with when
/// it joined (`TaskKillUnit::AddUnit`), exactly like C++.
pub(crate) fn kill_unit_update_demand(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::KillUnitState,
) {
    let Some((target_id, target)) = kill_unit_target(ctx, header.team, state) else {
        state.required_damage = 1;
        state.hits = 0;
        return;
    };

    let target_ammo = target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_AMMO);

    let (required_damage, wanted) = if target_ammo > 0 && target.team != TeamId::ALIEN {
        (target.hits, 2 * i32::from(target.hits))
    } else {
        (1, i32::from(target.hits))
    };

    // The defenders fire once per attack; only the attack's current target
    // recruits for it.
    let is_current_target = match ctx.tm.task(header.id).and_then(|task| task.parent) {
        Some(parent_id) => match ctx.tm.task(parent_id).map(|task| &task.kind) {
            Some(TaskKind::Attack(attack_state)) => attack_state.kill_unit_task == Some(header.id),
            _ => false,
        },
        None => false,
    };

    let wants = if is_current_target {
        wanted + attack_get_defenders_fire(ctx, header.team, header.id, state)
    } else {
        wanted
    };

    state.required_damage = required_damage;
    state.hits = ((wants * 5) / 4).clamp(0, i32::from(i16::MAX)) as u16;
    state.target_position = target.grid;
    state.target_type = Some(target.unit_type);

    let _ = target_id;
}

/// `TaskKillUnit::FindVaildTypes` — unit types able to finish the target
/// (`taskkillunit.cpp:91`): `AiPlayer::GetExtendedWeightTable(target, 0x01)`.
///
/// The C++ request loop that turns the positive-weight entries into
/// `TaskObtainUnits` is ported in [`kill_unit_get_new_units`].
pub(crate) fn kill_unit_find_valid_types(
    world: &crate::game::GameState,
    team: TeamId,
    state: &mut crate::ai::tasks::KillUnitState,
    target: &crate::unit::UnitInfo,
) {
    state.weight_table =
        world.ai.players[team.0 as usize].get_extended_weight_table(world, target, 0x01);
}

/// `TaskKillUnit::AddUnit` damage bookkeeping: the unit's damage is fixed at
/// the moment it joins and is removed with it.
pub(crate) fn kill_unit_record_damage(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &mut crate::ai::tasks::KillUnitState,
    unit: UnitId,
) {
    let Some((_, target)) = kill_unit_target(ctx, team, state) else {
        return;
    };
    let Some(attacker) = ctx.unit(unit) else {
        return;
    };

    let damage = get_projected_damage(ctx.world, &attacker, &target);

    state.unit_damages.retain(|entry| entry.unit != unit);
    state.unit_damages.push(UnitDamage { unit, damage });
}
