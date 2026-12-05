//! `TaskKillUnit`: target acquisition, unit recruitment and damage bookkeeping.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskKillUnit
// ---------------------------------------------------------------------------

pub(crate) fn kill_unit_begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::KillUnit(state) = kind else {
        return;
    };

    let state = state.as_mut();

    if state.spotted_unit.is_none() || kill_unit_target(ctx, header.team, state).is_none() {
        ctx.tm.task_remove_self(ctx.world, header.id);
        return;
    }

    state.managed_unit = None;

    // C++ `BeginTurn`: a target added within reach keeps to the units on site;
    // the others weigh the target anew every turn.
    kill_unit_update_demand(ctx, header, state);

    let target = kill_unit_target(ctx, header.team, state).map(|(_, info)| info);

    if let Some(target) = target {
        kill_unit_find_valid_types(ctx.world, header.team, state, &target);
    } else {
        state.weight_table.clear();
    }

    state.seek_target = true;

    kill_unit_get_new_units(ctx, header, state);
    kill_unit_move_units(ctx, header, state);
}

/// `TaskKillUnit::MoveUnits` (`taskkillunit.cpp:832`) — members that can still
/// move report back to the task.
pub(crate) fn kill_unit_move_units(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &crate::ai::tasks::KillUnitState,
) {
    for unit in state.units.clone() {
        let moves = ctx.unit(unit).map(|info| info.speed > 0).unwrap_or(false);

        // `UnitInfo::IsReadyForOrders(this)` (`unitinfo.cpp:3770`).
        let ready = ctx.ready_to_take_orders(unit) && ctx.tm.unit_task(unit) == Some(header.id);

        if moves && ready {
            ctx.remind_move_finished(unit, false);
        }
    }
}

/// `TaskKillUnit::GetNewUnits` (`taskkillunit.cpp:162`) — the closest suitable
/// units join first; when the group still cannot destroy the target, unit types
/// are rolled from the target's weight table and requested through
/// `TaskObtainUnits`.
pub(crate) fn kill_unit_get_new_units(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::KillUnitState,
) {
    // Units whose type no longer fits the target's table leave the task.
    for unit_id in state.units.clone() {
        if let Some(info) = ctx.unit(unit_id) {
            if state.weight_table.get_weight(info.unit_type) == 0 {
                ctx.clear_unit_tasks(unit_id, false);
            }
        }
    }

    if i32::from(state.hits) <= kill_unit_total_projected_damage(state) {
        return;
    }

    if ctx.world.turn_counter < state.recruit_turn {
        return;
    }

    if !is_attack_share_left(ctx, header.team, header) {
        return;
    }

    // `FindClosestCombatUnit` over the mobile lists in C++ order: land/sea
    // first, then air; a strictly closer air unit wins.
    loop {
        if i32::from(state.hits) <= kill_unit_total_projected_damage(state) {
            break;
        }

        if !is_attack_share_left(ctx, header.team, header) {
            break;
        }

        let mut best: Option<(i32, UnitId)> = None;

        for list_kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            for unit_id in ctx.list(list_kind) {
                if state.units.contains(&unit_id) {
                    continue;
                }

                if !is_unit_suitable(ctx, header.team, state, unit_id) {
                    continue;
                }

                if !crate::ai::task::task_is_recruitable(
                    ctx.tm,
                    ctx.world,
                    unit_id,
                    header.team,
                    ctx.priority_of(header.id),
                ) {
                    continue;
                }

                let Some(info) = ctx.unit(unit_id) else {
                    continue;
                };

                let distance = crate::access::squared_distance(info.grid, state.target_position);

                if best
                    .map(|(best_distance, _)| distance < best_distance)
                    .unwrap_or(true)
                {
                    best = Some((distance, unit_id));
                }
            }
        }

        let Some((_, unit_id)) = best else {
            break;
        };

        // `unit->RemoveTasks()` — the unit leaves its previous task silently.
        ctx.tm.remove_unit_tasks(ctx.world, unit_id);

        state.units.push(unit_id);
        kill_unit_record_damage(ctx, header.team, state, unit_id);
        ctx.attach(header.id, unit_id);
        ctx.remind_move_finished(unit_id, true);
    }

    if i32::from(state.hits) <= kill_unit_total_projected_damage(state) {
        return;
    }

    if !is_attack_share_left(ctx, header.team, header) {
        return;
    }

    if state.unit_requests != 0 {
        return;
    }

    let Some((_, target)) = kill_unit_target(ctx, header.team, state) else {
        return;
    };

    let Some((_, target_position, _)) = state
        .spotted_unit
        .and_then(|index| spotted_target(ctx, header.team, index))
    else {
        return;
    };

    let mut table = state.weight_table.clone();
    let turns_till_mission_end = crate::ai::task::task_estimate_turns_till_mission_end(ctx.world);
    let current_values = &ctx.world.team_units[header.team.0 as usize];

    for entry in table.entries_mut() {
        let Some(unit_type) = entry.unit_type else {
            continue;
        };

        if current_values
            .current_unit_values(unit_type as u16)
            .get_attribute(crate::unit_values::ATTRIB_TURNS)
            > turns_till_mission_end
            || crate::access::unit_type_flags(unit_type) & unit_flags::REGENERATING_UNIT != 0
        {
            entry.weight = 0;
        }
    }

    let mut remaining_hits = i32::from(state.hits) - kill_unit_total_projected_damage(state);
    let mut requested = 0;

    // The C++ loop ends when the rolled type cannot reduce the remaining
    // damage; the explicit counter is a safety belt against a table whose
    // entries all deal zero damage.
    while remaining_hits > 0 && requested < 32 {
        let Some(unit_type) = table.roll_unit_type(&mut ctx.world.rng) else {
            break;
        };

        let pseudo = UnitInfo::new(unit_type, header.team, UnitId::NO_ID);
        let damage = get_projected_damage(ctx.world, &pseudo, &target);

        if damage <= 0 {
            break;
        }

        remaining_hits -= damage;
        requested += 1;

        state.unit_requests = state.unit_requests.saturating_add(1);

        let mut obtain_kind = TaskKind::obtain_units(target_position);
        crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, unit_type);
        ctx.append_task(
            header.team,
            Some(header.id),
            ctx.priority_of(header.id),
            obtain_kind,
        );
    }
}

/// `TaskKillUnit::EndTurn` (`taskkillunit.cpp:672`) — `MoveUnits()`
/// (`taskkillunit.cpp:832`): members that can still move report back to the
/// task. Unlike `BeginTurn` this neither recruits nor re-evaluates the target.
pub(crate) fn kill_unit_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::KillUnit(state) = kind else {
        return;
    };

    // `TaskKillUnit::EndTurn` only acts while the target exists.
    if state.spotted_unit.is_none() {
        return;
    }

    kill_unit_move_units(ctx, header, state);
}

pub(crate) fn kill_unit_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::KillUnit(state) = kind else {
        return false;
    };

    if !state.units.contains(&unit) || !ctx.ready_to_take_orders(unit) {
        return false;
    }

    let Some((target_id, _, _)) = state
        .spotted_unit
        .and_then(|index| spotted_target(ctx, header.team, index))
    else {
        return false;
    };

    let Some(attacker) = ctx.unit(unit) else {
        return false;
    };

    // `AiAttack_ProcessAttack` — the attack order (including `ORDER_MOVE_TO_ATTACK`).
    let issued = attack::process_attack(ctx.tm, ctx.world, unit, target_id);

    if issued {
        return true;
    }

    // Not in range: approach the target through a firing site
    // (`TaskAttack::MoveCombatUnit` → `AiAttack_ChooseSiteForAttacker`), not by
    // stepping onto the target cell itself.
    let target_position = state.target_position;
    let range = attacker
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);

    let site = attack::choose_site_for_attacker(
        ctx.world,
        &attacker,
        target_position,
        CautionLevel::AvoidNextTurnsFire,
        range,
        true,
    )
    .map(|(site, _)| site)
    .unwrap_or(target_position);

    if site != attacker.grid {
        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(unit, site, 0, CautionLevel::AvoidNextTurnsFire);
        ctx.append_task(attacker.team, Some(header.id), priority, move_kind);
    }

    true
}

/// `TaskKillUnit::AddUnit` (`taskkillunit.cpp:607`) — the unit's damage is
/// recorded once, at the moment it joins.
pub(crate) fn kill_unit_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::KillUnit(state) = kind else {
        return;
    };

    if state.units.contains(&unit) {
        return;
    }

    if state.spotted_unit.is_none() {
        ctx.clear_unit_tasks(unit, false);
        return;
    }

    state.units.push(unit);
    kill_unit_record_damage(ctx, header.team, state, unit);
    ctx.attach(header.id, unit);
    ctx.remind_move_finished(unit, true);
}

pub(crate) fn kill_unit_remove_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::KillUnit(state) = kind else {
        return;
    };

    state.units.retain(|id| *id != unit);

    // The unit takes back exactly the damage it was counted with when it joined.
    state.unit_damages.retain(|damage| damage.unit != unit);

    if state.units.is_empty() {
        ctx.tm.task_remove_self(ctx.world, header.id);
    }
}

pub(crate) fn kill_unit_event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::KillUnit(state) = kind else {
        return false;
    };

    state.units.retain(|id| *id != unit);
    state.unit_damages.retain(|damage| damage.unit != unit);

    let is_target = state
        .spotted_unit
        .and_then(|index| spotted_target(ctx, header.team, index))
        .map(|(target, _, _)| target == unit)
        .unwrap_or(false);

    if is_target || state.units.is_empty() {
        ctx.tm.task_remove_self(ctx.world, header.id);
    }

    true
}

pub(crate) fn kill_unit_event_enemy_spotted(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::KillUnit(state) = kind else {
        return false;
    };

    if state.spotted_unit.is_some() {
        return true;
    }

    let Some(info) = ctx.unit(unit) else {
        return true;
    };

    let player = &ctx.world.ai.players[header.team.0 as usize];

    if let Some(index) = player
        .spotted_units
        .iter()
        .position(|spotted| spotted.unit == Some(unit))
    {
        state.spotted_unit = Some(index as u32);
        state.target_type = Some(info.unit_type);
        state.target_position = info.grid;
        state.seek_target = true;
        kill_unit_update_demand(ctx, header, state);
    }

    true
}

/// `TaskKillUnit::ChildComplete` (`taskkillunit.cpp:661`) — an obtain request
/// finished: the counter drops and the demand is re-evaluated on the next turn.
pub(crate) fn kill_unit_child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) {
    let TaskKind::KillUnit(state) = kind else {
        return;
    };

    let is_obtain_request = ctx
        .tm
        .task(child)
        .map(|task| task.get_type() == TASK_TYPE_OBTAIN_UNITS)
        .unwrap_or(false);

    if is_obtain_request {
        state.unit_requests = state.unit_requests.saturating_sub(1);
    }

    let _ = (header, child);
}
