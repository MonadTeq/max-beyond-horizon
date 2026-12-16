//! Task dispatch: movement results, reactions and events.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

/// Notification about a child `TaskMove` completion.
pub fn move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
    result: i8,
) -> bool {
    match kind {
        TaskKind::KillUnit(_) => {
            kill_unit_execute(kind, ctx, header, unit);
            let _ = result;
            true
        }
        TaskKind::Attack(_) => {
            let kill_task = match kind {
                TaskKind::Attack(state) => state.kill_unit_task,
                _ => None,
            };

            if let Some(kill_task) = kill_task {
                ctx.tm
                    .task_move_finished(ctx.world, kill_task, unit, result);
            }

            true
        }
        TaskKind::FrontalAttack { .. } => {
            frontal_attack_move_finished(kind, ctx, header, unit, result);
            true
        }
        TaskKind::Retreat { .. } => {
            if result == crate::ai::task::TASKMOVE_RESULT_BLOCKED
                || result == crate::ai::task::TASKMOVE_RESULT_CANCELLED
            {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::AttackReserve { .. } => {
            if (result != crate::ai::task::TASKMOVE_RESULT_SUCCESS
                || !attack::evaluate_assault(ctx.tm, ctx.world, unit, Some(header.id)))
                && ctx.ready_to_take_orders(unit)
            {
                attack_reserve_chase_attacker(ctx, header, unit);
            }

            true
        }
        TaskKind::SupportAttack { .. } => {
            support_attack_move_finished(kind, ctx, header, unit, result);
            true
        }
        TaskKind::DefenseReserve { .. } | TaskKind::Escort { .. } => {
            let _ = (ctx, header, unit, result);
            true
        }
        _ => false,
    }
}

/// `CheckReactions` — `TaskWaitToAttack`/`TaskKillUnit`.
pub fn check_reactions(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::WaitToAttack { .. } => {
            wait_to_attack_run(kind, ctx, header);
            false
        }
        TaskKind::KillUnit(_) => false,
        _ => false,
    }
}

/// `ExchangeOperator` — `TaskEscort` (swapping the escort).
pub fn exchange_operator(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::Escort {
        escort, unit_type, ..
    } = kind
    else {
        return false;
    };

    let Some(current) = *escort else {
        return false;
    };

    let Some(candidate) = ctx.unit(unit) else {
        return false;
    };

    if candidate.unit_type != *unit_type || candidate.team != header.team {
        return false;
    }

    let current_distance = ctx
        .unit(current)
        .map(|info| i32::from(info.hits))
        .unwrap_or(0);

    if i32::from(candidate.hits) <= current_distance {
        return false;
    }

    ctx.clear_unit_tasks(current, false);
    *escort = Some(unit);
    ctx.attach(header.id, unit);

    true
}

/// `EventUnitDestroyed(unit)` for combat classes.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::KillUnit(_) => kill_unit_event_unit_destroyed(kind, ctx, header, unit),
        TaskKind::Attack(_) => false,
        TaskKind::FrontalAttack { units1, units2, .. } => {
            units1.retain(|id| *id != unit);
            units2.retain(|id| *id != unit);

            if units1.is_empty() && units2.is_empty() {
                ctx.remove_self(header.id);
            }

            true
        }
        TaskKind::SupportAttack { units, .. } => {
            // The support task outlives its members: it requests their
            // replacements on the next turn (`tasksupportattack.cpp` has no
            // `EventUnitDestroyed` override).
            units.retain(|id| *id != unit);
            let _ = (ctx, header);
            true
        }
        TaskKind::DefenseReserve { .. } => {
            // `Task::EventUnitDestroyed` has no `TaskDefenseReserve` override: the
            // task survives its members (`taskdefensereserve.cpp`), the manager only
            // drops the dead unit from its pool.
            defense_reserve_remove_unit(kind, ctx, header, unit);
            true
        }
        TaskKind::AttackReserve { units, .. } => {
            // The reserve pool outlives its members.
            units.retain(|id| *id != unit);
            true
        }
        TaskKind::Escort { escort, target, .. } => {
            if *escort == Some(unit) || *target == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        TaskKind::WaitToAttack { attacker } => {
            if *attacker == Some(unit) {
                ctx.remove_self(header.id);
            }
            true
        }
        _ => false,
    }
}

/// `EventEnemyUnitSpotted(unit)` for combat classes.
pub fn event_enemy_unit_spotted(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::KillUnit(_) => kill_unit_event_enemy_spotted(kind, ctx, header, unit),
        TaskKind::Attack(_) => false,
        _ => false,
    }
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

/// `EventUnitLoaded` — `TaskEscort`/`TaskSupportAttack` (structurally).
pub fn event_unit_loaded(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    matches!(
        kind,
        TaskKind::Escort { .. } | TaskKind::SupportAttack { .. }
    )
}

/// `EventUnitUnloaded` — structurally.
pub fn event_unit_unloaded(
    kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    matches!(
        kind,
        TaskKind::Escort { .. } | TaskKind::SupportAttack { .. }
    )
}

/// `TaskAttack::GetCautionLevel` (`taskattack.cpp:77`) — depends on the unit's
/// role in the group and on the attack phase.
pub(crate) fn attack_caution_level(
    world: &crate::game::GameState,
    state: &crate::ai::tasks::AttackState,
    unit: &UnitInfo,
) -> CautionLevel {
    let move_and_fire = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);

    if move_and_fire != 0 && world.ai.settings.opponent >= Opponent::Average as u8 {
        if unit.shots > 0 {
            CautionLevel::AvoidReactionFire
        } else {
            CautionLevel::AvoidAllDamage
        }
    } else if unit.ammo > 0 || state.op_state >= attack_state::BOLD_SEARCH {
        CautionLevel::AvoidNextTurnsFire
    } else {
        CautionLevel::AvoidAllDamage
    }
}
