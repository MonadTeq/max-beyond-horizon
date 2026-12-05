//! Combat recruitment, shot reservation and retreat decisions (`task.cpp`).
//! Split from `task` under HR-2.2; behaviour-neutral.

use super::*;

/// `Task_IsRecruitable` (`task.cpp:331`) — the only test by which attacks
/// take units.
pub(crate) fn task_is_recruitable(
    manager: &crate::ai::task_manager::TaskManager,
    world: &GameState,
    unit_id: UnitId,
    team: TeamId,
    task_priority: u16,
) -> bool {
    let Some(unit) = world.unit(unit_id) else {
        return false;
    };

    if unit.team != team
        || unit.hits == 0
        || !matches!(
            unit.orders,
            UnitOrder::Await | UnitOrder::Sentry | UnitOrder::Move | UnitOrder::MoveToUnit
        )
    {
        return false;
    }

    match manager.unit_task(unit_id) {
        None => true,
        Some(task_id) => match manager.task(task_id) {
            Some(task) => {
                task.compare_priority(world, task_priority) > 0
                    && task.kind.is_unit_transferable(world, task, unit)
            }
            None => true,
        },
    }
}

/// `Task_ShouldReserveShot` (`task.cpp:139`).
///
/// The structure is ported: checking team stealth maps, cell danger and
/// the absence of threats with a longer range. The loop over spotted units goes in
/// `AiPlayer::spotted_units` order (detection order).
pub(crate) fn task_should_reserve_shot(world: &GameState, unit: &UnitInfo, site: Point) -> bool {
    use crate::unit_values::{
        ATTRIB_ATTACK_RADIUS, ATTRIB_MOVE_AND_FIRE, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SPEED,
    };

    if unit.shots == 0 || unit.base_values.get_attribute(ATTRIB_MOVE_AND_FIRE) != 0 {
        return false;
    }

    let mut relevant_teams = [false; PLAYER_TEAM_COUNT];
    let mut unit_range = 0;

    for team in 0..PLAYER_TEAM_COUNT {
        let team_id = TeamId(team as u8);
        if world.teams[team].team_type == TeamKind::None {
            relevant_teams[team] = false;
            continue;
        }

        let heat = &world.ai.heat_maps[team];

        if matches!(
            unit.unit_type,
            UnitType::Submarine | UnitType::ArmouredPersonnelCarrier
        ) && access_modified_surface_is_water(world, site)
            && !unit.is_detected_by_team(team_id)
        {
            relevant_teams[team] = heat.get_stealth_sea(i32::from(site.x), i32::from(site.y)) != 0;
        } else if unit.unit_type == UnitType::Infiltrator && !unit.is_detected_by_team(team_id) {
            relevant_teams[team] = heat.get_stealth_land(i32::from(site.x), i32::from(site.y)) != 0;
        } else {
            relevant_teams[team] = heat.get_complete(i32::from(site.x), i32::from(site.y)) != 0;
        }
    }

    let any_other =
        (0..PLAYER_TEAM_COUNT).any(|team| relevant_teams[team] && TeamId(team as u8) != unit.team);

    if !any_other {
        return false;
    }

    if !crate::ai::ai_is_dangerous_location(world, unit, site, CautionLevel::AvoidNextTurnsFire) {
        return false;
    }

    let player = &world.ai.players[unit.team.0 as usize];

    for spotted in &player.spotted_units {
        let Some(spotted_id) = spotted.unit else {
            continue;
        };
        let Some(spotted_unit) = world.unit(spotted_id) else {
            continue;
        };

        let spotted_range = spotted_unit.base_values.get_attribute(ATTRIB_RANGE);

        if spotted_unit.ammo > 0
            && relevant_teams[spotted_unit.team.0 as usize]
            && spotted_range > unit_range
            && crate::access::is_valid_attack_target_ex(
                world,
                spotted_unit.unit_type,
                unit.unit_type,
                unit.flags,
                site,
            )
        {
            let unit_values = spotted_unit.base_values;
            let unit_distance = crate::access::squared_distance(unit.grid, spotted.last_position);
            let mut attack_distance =
                spotted_range + unit_values.get_attribute(ATTRIB_ATTACK_RADIUS);

            if unit_values.get_attribute(ATTRIB_MOVE_AND_FIRE) != 0 {
                attack_distance += unit_values.get_attribute(ATTRIB_SPEED) / 2;
            } else {
                let rounds = unit_values.get_attribute(ATTRIB_ROUNDS);
                attack_distance +=
                    ((rounds - 1) * (unit_values.get_attribute(ATTRIB_SPEED) + 1)) / rounds;
            }

            if unit_distance <= attack_distance * attack_distance {
                if spotted_range <= unit.base_values.get_attribute(ATTRIB_RANGE) {
                    if crate::access::is_valid_attack_target_type(
                        unit.unit_type,
                        spotted_unit.unit_type,
                    ) {
                        unit_range = unit.base_values.get_attribute(ATTRIB_RANGE);
                    } else {
                        return false;
                    }
                } else {
                    return false;
                }
            }
        }
    }

    unit_range != 0
}

/// `Access_GetModifiedSurfaceType(site) == SURFACE_TYPE_WATER`.
pub(crate) fn access_modified_surface_is_water(world: &GameState, site: Point) -> bool {
    crate::access::modified_surface_type(world, site, false) == crate::access::SURFACE_TYPE_WATER
}

/// `Task_IsUnitDoomedToDestruction` (`task.cpp:264`).
///
/// Simplification: the `ZoneWalker` walk uses `Access_IsAccessible`, as C++;
/// without a damage map (`GetDamagePotentialMap` == `None`) the result is
/// `false` (the C++ branch).
pub(crate) fn task_is_unit_doomed_to_destruction(
    world: &mut GameState,
    unit_id: UnitId,
    caution_level: CautionLevel,
) -> bool {
    let Some(unit) = world.unit(unit_id).cloned() else {
        return false;
    };

    if unit.ai_state_bits & crate::enums::AI_STATE_NO_RETREAT != 0 {
        return true;
    }

    let mut unit_hits = i32::from(unit.hits);
    if caution_level == CautionLevel::AvoidAllDamage {
        unit_hits = 1;
    }

    let position = unit.grid;

    if crate::ai::strategy::get_damage_potential(world, unit.team, &unit, position, caution_level)
        < unit_hits
    {
        return false;
    }

    if unit.speed == 0 {
        return true;
    }

    let Some(map) =
        crate::ai::strategy::get_damage_potential_map(world, unit.team, &unit, caution_level)
    else {
        return false;
    };

    let mut walker = crate::ai::threat::ZoneWalker::new(position, i32::from(unit.speed));

    loop {
        let grid = walker.current_location();
        if map.damage_at(i32::from(grid.x), i32::from(grid.y)) < unit_hits
            && crate::access::is_accessible(
                world,
                unit.unit_type,
                unit.team,
                grid,
                crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) != 0
        {
            return false;
        }

        if !walker.find_next() {
            break;
        }
    }

    if let Some(mut unit) = world.unit(unit_id).cloned() {
        unit.ai_state_bits |= crate::enums::AI_STATE_NO_RETREAT;
        world.write_unit(unit_id, unit);
    }

    true
}

/// `Task_RetreatIfNecessary` (`task.cpp:468`).
pub(crate) fn task_retreat_if_necessary(
    manager: &mut crate::ai::task_manager::TaskManager,
    world: &mut GameState,
    task: Option<u32>,
    unit_id: UnitId,
    caution_level: CautionLevel,
) -> bool {
    let Some(unit) = world.unit(unit_id).cloned() else {
        return false;
    };

    if caution_level == CautionLevel::None
        || unit.ai_state_bits & crate::enums::AI_STATE_NO_RETREAT != 0
    {
        return false;
    }

    if unit.speed == 0 {
        return false;
    }

    let mut caution = caution_level;

    if unit.ammo == 0
        && unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_AMMO)
            > 0
    {
        caution = CautionLevel::AvoidAllDamage;
    }

    let opponent = world.ai.settings.opponent;

    if unit.shots == 0
        && unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE)
            != 0
        && opponent >= Opponent::Average as u8
    {
        caution = CautionLevel::AvoidAllDamage;
    }

    let position = unit.grid;
    let mut unit_hits = i32::from(unit.hits);

    if caution == CautionLevel::AvoidAllDamage {
        unit_hits = 1;
    }

    let damage =
        crate::ai::strategy::get_damage_potential(world, unit.team, &unit, position, caution);

    if damage >= unit_hits {
        let rounds = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
        let move_and_fire = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);

        if rounds > 0
            && (unit.shots > 0 || move_and_fire == 0 || opponent < Opponent::Average as u8)
            && task_is_unit_doomed_to_destruction(world, unit_id, caution)
        {
            if let Some(mut unit) = world.unit(unit_id).cloned() {
                unit.ai_state_bits |= crate::enums::AI_STATE_NO_RETREAT;
                world.write_unit(unit_id, unit);
            }

            return false;
        }

        let retreat = crate::ai::tasks::TaskKind::retreat(unit_id, task, caution);
        crate::ai::tasks::append_task(
            manager,
            world,
            team_of(world, unit_id),
            None,
            TASK_PRIORITY_EMERGENCY,
            retreat,
        );

        return true;
    }

    false
}

/// The unit's team.
pub(crate) fn team_of(world: &GameState, unit_id: UnitId) -> TeamId {
    world
        .unit(unit_id)
        .map(|unit| unit.team)
        .unwrap_or(TeamId::RED)
}

/// `Task_RetreatFromDanger` (`task.cpp:520`).
pub(crate) fn task_retreat_from_danger(
    manager: &mut crate::ai::task_manager::TaskManager,
    world: &mut GameState,
    task_id: u32,
    unit_id: UnitId,
    caution_level: CautionLevel,
) -> bool {
    let needs_processing = manager
        .task(task_id)
        .map(|task| task.needs_processing)
        .unwrap_or(false);

    if needs_processing
        && task_retreat_if_necessary(manager, world, Some(task_id), unit_id, caution_level)
    {
        if let Some(task) = manager.task_mut(task_id) {
            task.needs_processing = false;
        }

        true
    } else {
        false
    }
}

/// `Task_RemoveMovementTasks` (`task.cpp:125`).
pub(crate) fn task_remove_movement_tasks(
    manager: &mut crate::ai::task_manager::TaskManager,
    world: &mut GameState,
    unit_id: UnitId,
) {
    let Some(unit) = world.unit(unit_id).cloned() else {
        return;
    };

    if unit.orders == UnitOrder::Idle && unit.hits > 0 {
        return;
    }

    let mut remove = Vec::new();
    for task_id in manager.unit_tasks_of(unit_id) {
        if let Some(task) = manager.task(task_id) {
            let task_type = task.get_type();
            if task_type == TASK_TYPE_MOVE || task_type == TASK_TYPE_FIND_PATH {
                remove.push(task_id);
            }
        }
    }

    for task_id in remove {
        manager.detach_task_from_unit(world, task_id, unit_id, false);
    }
}
