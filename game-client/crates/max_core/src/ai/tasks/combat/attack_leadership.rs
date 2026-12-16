//! `TaskAttack`: attack control, leader selection and group movement.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskAttack::IsAttackUnderControl` (`taskattack.cpp:1595`) — whether the
/// damage the group can deal at the target covers the damage needed against it
/// and its covering defenders.
pub(crate) fn attack_is_attack_under_control(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> bool {
    let Some(kill_id) = state.kill_unit_task else {
        return false;
    };
    let Some(kill_task) = tm.task(kill_id) else {
        return false;
    };
    let TaskKind::KillUnit(kill) = &kill_task.kind else {
        return false;
    };
    let Some((_, target)) = kill_unit_target_from_world(world, team, kill) else {
        return false;
    };

    let target_position = kill.target_position;
    let mut required_damage = 0;
    let mut projected_damage = 0;

    for task_id in &state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(other) = &task.kind else {
            continue;
        };

        if *task_id == kill_id {
            required_damage += i32::from(other.required_damage);
        } else if let Some((_, other_target)) = kill_unit_target_from_world(world, team, other) {
            if attack_is_within_attack_range(&other_target, target_position) {
                required_damage += i32::from(other.required_damage);
            }
        }

        projected_damage += kill_unit_total_projected_damage(other);
    }

    if projected_damage < required_damage {
        return false;
    }

    if target.is_visible_to_team(team) {
        return true;
    }

    // Not visible: a spotter at its attack site suffices, otherwise the group's
    // best scan must cover the most valuable member's target value.
    if let Some(recon_id) = state.recon_unit {
        if let Some(recon) = world.unit(recon_id) {
            if recon.orders == UnitOrder::Await
                || recon.orders == UnitOrder::Sentry
                || recon.target_grid == recon.grid
            {
                return true;
            }
        }
    }

    let mut max_unit_worth = 0;
    let mut max_unit_scan = 0;

    for task_id in &state.secondary_targets {
        let Some(task) = world.ai.task_manager.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(other) = &task.kind else {
            continue;
        };

        for unit_id in &other.units {
            let Some(unit) = world.unit(*unit_id) else {
                continue;
            };
            max_unit_worth = max_unit_worth.max(attack::get_target_value(unit));
            max_unit_scan = max_unit_scan.max(
                unit.base_values
                    .get_attribute(crate::unit_values::ATTRIB_SCAN),
            );
        }
    }

    max_unit_worth <= max_unit_scan
}

/// `TaskAttack::IsViableLeader` (`taskattack.cpp:1729`).
pub(crate) fn attack_is_viable_leader(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
    unit: &UnitInfo,
) -> bool {
    if unit.hits == 0 {
        return false;
    }

    let Some((_, target)) = attack_current_target(ctx, team, state) else {
        return true;
    };

    if target.is_visible_to_team(team) {
        if matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Submarine) {
            let scan = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN);
            crate::access::squared_distance(unit.grid, target.grid) <= scan * scan
        } else {
            true
        }
    } else if state.recon_unit.is_some() && state.recon_unit != Some(unit.id) {
        false
    } else {
        attack::get_target_value(unit)
            <= unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN)
    }
}

/// `TaskAttack::DetermineLeader` (`taskattack.cpp:740`) — the viable unit
/// closest to the current target; the recon unit is the initial candidate.
pub(crate) fn attack_determine_leader(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &mut crate::ai::tasks::AttackState,
) -> Option<UnitId> {
    if let Some(leader) = state.leader {
        if let Some(info) = ctx.unit(leader) {
            if attack_is_viable_leader(ctx, team, state, &info) {
                return Some(leader);
            }
        }
    }

    state.attack_zone_reached = false;

    let position = attack_current_target(ctx, team, state)
        .map(|(_, target)| target.grid)
        .unwrap_or(Point::ZERO);

    let mut leader: Option<UnitId> = None;
    let mut minimum_distance = i32::MAX;

    if let Some(recon) = state.recon_unit {
        if let Some(info) = ctx.unit(recon) {
            leader = Some(recon);
            minimum_distance = crate::access::squared_distance(info.grid, position);
        }
    }

    for task_id in &state.secondary_targets {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) else {
            continue;
        };

        for unit_id in &kill.units {
            let Some(info) = ctx.unit(*unit_id) else {
                continue;
            };
            if !attack_is_viable_leader(ctx, team, state, &info) {
                continue;
            }

            let distance = crate::access::squared_distance(info.grid, position);
            if state.recon_unit.is_none() || distance < minimum_distance {
                leader = Some(*unit_id);
                minimum_distance = distance;
            }
        }
    }

    if leader.is_none() {
        for task_id in &state.secondary_targets {
            let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind)
            else {
                continue;
            };

            for unit_id in &kill.units {
                let Some(info) = ctx.unit(*unit_id) else {
                    continue;
                };
                let distance = crate::access::squared_distance(info.grid, position);

                if leader.is_none() || distance < minimum_distance {
                    leader = Some(*unit_id);
                    minimum_distance = distance;
                }
            }
        }
    }

    state.leader = leader;
    state.leader_task = None;

    leader
}

/// `TaskAttack::MoveUnits` (`taskattack.cpp:1874`) — the leader and the kill
/// task members report that they can move again.
pub(crate) fn attack_move_units(
    ctx: &mut TaskCtx<'_>,
    team: TeamId,
    state: &mut crate::ai::tasks::AttackState,
) {
    if let Some(leader) = attack_determine_leader(ctx, team, state) {
        ctx.remind_move_finished(leader, true);
    }

    for task_id in state.secondary_targets.clone() {
        if let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(task_id).map(|task| &task.kind) {
            for unit_id in kill.units.clone() {
                let moves = ctx
                    .unit(unit_id)
                    .map(|info| info.speed > 0)
                    .unwrap_or(false);
                let ready =
                    ctx.ready_to_take_orders(unit_id) && ctx.tm.unit_task(unit_id) == Some(task_id);

                if moves && ready {
                    ctx.remind_move_finished(unit_id, false);
                }
            }
        }
    }

    if let Some(support_id) = state.support_attack_task {
        ctx.tm
            .with_task_kind(ctx.world, support_id, |kind, ctx, header| {
                support_attack_add_reminders(kind, ctx, header);
            });
    }
}
