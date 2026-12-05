//! `TaskAttack`: target selection, attack ranges and recon visibility.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskAttack
// ---------------------------------------------------------------------------

/// `TaskAttack::ChooseFirstTarget` (`taskattack.cpp:1202`) — the first
/// secondary target; when the group is already at its attack zone and the
/// leader is at full speed, the current target is rotated to the back so that
/// the group keeps moving down the target list.
pub(crate) fn attack_choose_first_target(
    ctx: &TaskCtx<'_>,
    state: &mut crate::ai::tasks::AttackState,
) {
    if state.secondary_targets.is_empty() {
        state.kill_unit_task = None;
        return;
    }

    state.kill_unit_task = state.secondary_targets.first().copied();

    if !state.attack_zone_reached {
        return;
    }

    let full_speed = state
        .leader
        .and_then(|leader| ctx.unit(leader))
        .map(|unit| {
            unit.speed
                == unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED)
                    .max(0) as u16
        })
        .unwrap_or(false);

    if !full_speed {
        return;
    }

    let previous = state.kill_unit_task;
    let first = state.secondary_targets.remove(0);
    state.secondary_targets.push(first);
    state.kill_unit_task = state.secondary_targets.first().copied();

    if state.kill_unit_task != previous {
        state.attack_zone_reached = false;
    }
}

/// `TaskAttack` constructor: the first spotted enemy of the target team.
pub(crate) fn attack_choose_initial_target(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    target_team: TeamId,
) -> Option<u32> {
    let player = &ctx.world.ai.players[team.0 as usize];

    for (index, spotted) in player.spotted_units.iter().enumerate() {
        let Some(unit_id) = spotted.unit else {
            continue;
        };
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if info.team == target_team && info.hits > 0 {
            return Some(index as u32);
        }
    }

    None
}

/// Creates the `TaskKillUnit` for a spotted target (`TaskAttack` constructor
/// and `AssessEnemyUnits`). The constructor values of `required_damage`/`hits`
/// are set immediately so that the first `EvaluateAttackReadiness` already sees
/// a correct census.
pub(crate) fn attack_create_kill_task(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    state: &mut crate::ai::tasks::AttackState,
    spotted_index: u32,
) -> Option<u32> {
    let (target_id, position, unit_type) = spotted_target(ctx, header.team, spotted_index)?;
    let target = ctx.unit(target_id)?;

    let mut kill = crate::ai::tasks::KillUnitState::default();
    kill.spotted_unit = Some(spotted_index);
    kill.target_position = position;
    kill.target_type = Some(unit_type);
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

    let priority = ctx.priority_of(header.id);
    let task_id = ctx.append_task(
        header.team,
        Some(header.id),
        priority,
        TaskKind::KillUnit(Box::new(kill)),
    );

    if let Some(spot) = ctx.world.ai.players[header.team.0 as usize]
        .spotted_units
        .get_mut(spotted_index as usize)
    {
        spot.task = Some(header.id);
    }

    state.kill_unit_task = Some(task_id);
    state.primary_targets.push(task_id);
    state.secondary_targets.push(task_id);

    Some(task_id)
}

/// The current target of the attack (`kill_unit_task`).
pub(crate) fn attack_current_target(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> Option<(UnitId, UnitInfo)> {
    let kill_id = state.kill_unit_task?;
    let task = ctx.tm.task(kill_id)?;
    let TaskKind::KillUnit(kill) = &task.kind else {
        return None;
    };

    kill_unit_target(ctx, team, kill)
}

/// `TaskAttack::IsWithinAttackRange` (`taskattack.cpp:1085`).
pub(crate) fn attack_is_within_attack_range(unit: &UnitInfo, position: Point) -> bool {
    if unit.ammo == 0 {
        return false;
    }

    let distance = crate::combat::get_attack_range(unit) - 3;
    let distance = distance * distance;

    crate::access::squared_distance(unit.grid, position) <= distance
}

/// `TaskAttack::IsWithinAttackRange` for a kill task's target.
pub(crate) fn attack_target_within_range(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    kill: &crate::ai::tasks::KillUnitState,
    position: Point,
) -> bool {
    kill_unit_target(ctx, team, kill)
        .map(|(_, target)| attack_is_within_attack_range(&target, position))
        .unwrap_or(false)
}

/// `TaskAttack::GetSafeDistances` (`taskattack.cpp:1102`) — the scan distances
/// at which the group's spotters see the defenders covering the current target.
pub(crate) fn attack_safe_distances(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> (i32, i32) {
    let mut safe_distance_air = 0;
    let mut safe_distance_ground = 0;

    let Some(kill_id) = state.kill_unit_task else {
        return (0, 0);
    };

    let Some(kill) = tm.task(kill_id).and_then(|task| match &task.kind {
        TaskKind::KillUnit(kill) => Some(kill.as_ref()),
        _ => None,
    }) else {
        return (0, 0);
    };

    let unit_position = kill.target_position;

    for task_id in &state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(other) = &task.kind else {
            continue;
        };

        let Some((target_id, _, _)) = other
            .spotted_unit
            .and_then(|index| spotted_target_for_ai(world, team, index))
        else {
            continue;
        };

        let Some(target) = world.unit(target_id) else {
            continue;
        };

        if target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK)
            <= 0
        {
            continue;
        }

        if *task_id != kill_id && !attack_is_within_attack_range(target, unit_position) {
            continue;
        }

        let range = target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);

        if crate::access::is_valid_attack_target_type(target.unit_type, UnitType::Awac) {
            safe_distance_air = safe_distance_air.max(range + 1);
        } else {
            safe_distance_ground = safe_distance_ground.max(range + 1);
        }
    }

    let team_values = &world.team_units[team.0 as usize];
    let awac_scan = team_values
        .current_unit_values(UnitType::Awac as u16)
        .get_attribute(crate::unit_values::ATTRIB_SCAN);

    safe_distance_air -= awac_scan;

    let ground_scan = if state.access_flags & unit_flags::MOBILE_LAND_UNIT != 0 {
        team_values
            .current_unit_values(UnitType::Scanner as u16)
            .get_attribute(crate::unit_values::ATTRIB_SCAN)
    } else {
        team_values
            .current_unit_values(UnitType::Escort as u16)
            .get_attribute(crate::unit_values::ATTRIB_SCAN)
    };

    safe_distance_ground -= ground_scan;

    if safe_distance_air > 0 && safe_distance_ground > 0 {
        let safe_distance = safe_distance_air.min(safe_distance_ground);
        safe_distance_air -= safe_distance;
        safe_distance_ground -= safe_distance;
    }

    (safe_distance_air, safe_distance_ground)
}

/// `TaskAttack::IsReconUnitUsable` (`taskattack.cpp:1060`).
pub(crate) fn attack_is_recon_unit_usable(
    _world: &crate::game::GameState,
    _team: TeamId,
    state: &crate::ai::tasks::AttackState,
    unit: &UnitInfo,
) -> bool {
    if !matches!(
        unit.unit_type,
        UnitType::Awac | UnitType::Scout | UnitType::Scanner | UnitType::Escort
    ) || crate::ai::task::task_is_repair_due(unit, true)
    {
        return false;
    }

    let safe_distance_air = state.safe_distance_air;
    let safe_distance_ground = state.safe_distance_ground;
    let scan = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SCAN);

    if unit.unit_type == UnitType::Awac {
        scan >= safe_distance_air
    } else {
        scan >= safe_distance_ground
    }
}

/// `TaskAttack::IsReconUnitAvailable` (`taskattack.cpp:1915`).
pub(crate) fn attack_is_recon_unit_available(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> bool {
    if state.recon_unit.is_some() {
        return true;
    }

    let (safe_distance_air, safe_distance_ground) = attack_safe_distances(tm, world, team, state);

    for task_id in &state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(kill) = &task.kind else {
            continue;
        };

        for unit_id in &kill.units {
            let Some(unit) = world.unit(*unit_id) else {
                continue;
            };
            let scan = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN);

            if unit.flags & unit_flags::MOBILE_AIR_UNIT != 0 {
                if scan >= safe_distance_air {
                    return true;
                }
            } else if scan >= safe_distance_ground {
                return true;
            }
        }
    }

    false
}

/// `TaskAttack::IsAnyTargetInRange` (`taskattack.cpp:1897`).
pub(crate) fn attack_is_any_target_in_range(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> bool {
    for task_id in &state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(kill) = &task.kind else {
            continue;
        };

        for unit_id in &kill.units {
            let Some(unit) = world.unit(*unit_id) else {
                continue;
            };

            let unit_range = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE);
            let unit_range = unit_range * unit_range;

            for other_id in &state.secondary_targets {
                let Some(other) = tm.task(*other_id) else {
                    continue;
                };
                let TaskKind::KillUnit(other_kill) = &other.kind else {
                    continue;
                };

                if let Some((_, target)) = kill_unit_target_from_world(world, team, other_kill) {
                    if crate::access::squared_distance(unit.grid, target.grid) <= unit_range {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// `kill_unit_target` for the read-only `aiattack.cpp` layer.
pub(crate) fn kill_unit_target_from_world(
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::KillUnitState,
) -> Option<(UnitId, UnitInfo)> {
    let (unit_id, _, _) = spotted_target_for_ai(world, team, state.spotted_unit?)?;
    Some((unit_id, world.unit(unit_id)?.clone()))
}

/// `TaskAttack::IsTargetGroupInSight` (`taskattack.cpp:1242`).
pub(crate) fn attack_is_target_group_in_sight(
    tm: &crate::ai::task_manager::TaskManager,
    world: &crate::game::GameState,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> bool {
    let Some(first_task_id) = state.secondary_targets.first().copied() else {
        return false;
    };
    let Some(first_task) = tm.task(first_task_id) else {
        return false;
    };
    let TaskKind::KillUnit(first_kill) = &first_task.kind else {
        return false;
    };
    let Some((_, first_target)) = kill_unit_target_from_world(world, team, first_kill) else {
        return false;
    };
    let target_team = first_target.team;

    for task_id in &state.secondary_targets {
        let Some(task) = tm.task(*task_id) else {
            continue;
        };
        let TaskKind::KillUnit(kill) = &task.kind else {
            continue;
        };

        for unit_id in &kill.units {
            let Some(unit) = world.unit(*unit_id) else {
                continue;
            };
            if unit.is_visible_to_team(target_team) {
                return true;
            }
        }
    }

    false
}
