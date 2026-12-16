//! `AiAttack_EvaluateAssault` (`aiattack.cpp:852`) — the assault gate.
//!
//! Split from `attack` under HR-2.2; the gate compares the return fire at the
//! chosen firing site with the damage the unit can deal, retreats when the
//! exchange is not profitable and hands an unprofitable group assault to
//! `TaskFrontalAttack`. The oracle `TransporterMap` is not part of the port
//! (`attack_order.rs`), so site reachability keeps using `Access_IsAccessible`.

use super::*;
use crate::ai::task::{TASK_PRIORITY_FRONTAL_ATTACK, TASK_PRIORITY_MOVE};

/// `AiAttack_EvaluateAssault` (`aiattack.cpp:852`).
///
/// `task` is the owning task (`TaskAttackReserve`), used as the parent for the
/// approach `TaskMove` and for the retreat order, exactly as the C++ `Task*`.
pub(crate) fn evaluate_assault(
    tm: &mut TaskManager,
    world: &mut GameState,
    unit: UnitId,
    task: Option<u32>,
) -> bool {
    let Some(mut info) = world.unit(unit).cloned() else {
        return false;
    };

    if info.shots == 0 || info.speed == 0 || info.hits == 0 {
        return false;
    }

    if !crate::ai::task::task_is_ready_to_take_orders(world, unit) {
        return false;
    }

    let team = info.team;
    let mut caution_level = CautionLevel::AvoidReactionFire;
    let unit_range = if info.unit_type == UnitType::Infiltrator {
        1
    } else {
        info.base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE)
    };
    let mut unit_speed = i32::from(info.speed);
    let move_and_fire = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);
    let scan = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SCAN);

    if move_and_fire == 0 || world.ai.settings.opponent < crate::enums::Opponent::Average as u8 {
        caution_level = CautionLevel::AvoidNextTurnsFire;
    }

    let Some(spotted_index) = select_target_to_attack(
        world,
        unit,
        unit_range + unit_speed,
        scan + unit_speed,
        caution_level,
        true,
    ) else {
        return false;
    };

    let Some((target_id, target_position, _)) =
        crate::ai::tasks::combat::spotted_target_for_ai(world, team, spotted_index)
    else {
        return false;
    };

    let Some(target) = world.unit(target_id).cloned() else {
        return false;
    };

    let distance = crate::access::squared_distance(info.grid, target.grid);
    let mut range = unit_range;

    if !target.is_visible_to_team(team) {
        range = range.min(scan);
    }

    if distance <= range * range
        || (info.unit_type == UnitType::Infiltrator && can_attack(world, &info, &target))
    {
        return evaluate_attack(tm, world, unit, true);
    }

    if (target.orders != UnitOrder::Disable
        || world.ai.settings.opponent < crate::enums::Opponent::Expert as u8)
        && (find_attack_support(
            tm,
            world,
            target_id,
            UnitListKind::MobileAir,
            team,
            CautionLevel::AvoidNextTurnsFire,
        ) || find_attack_support(
            tm,
            world,
            target_id,
            UnitListKind::MobileLandSea,
            team,
            CautionLevel::AvoidNextTurnsFire,
        ))
    {
        return true;
    }

    if move_and_fire == 0 {
        let target_range = crate::combat::get_attack_range(&target) + unit_speed;
        let target_range = target_range * target_range;

        if target_range <= distance
            && info.shots > 0
            && crate::access::is_valid_attack_target_type(target.unit_type, info.unit_type)
            && !decide_desperation_attack(world, unit, target_id)
        {
            let rounds = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
            let base_speed = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SPEED);

            if rounds <= 0 {
                return false;
            }

            unit_speed -= base_speed / rounds;

            if unit_speed < 1 {
                return false;
            }
        }
    }

    let unit_shots = i32::from(info.shots);

    if move_and_fire == 0 {
        info.shots = 0;
    }

    let site_result = if is_valid_sabotage_target(world, &info, &target) {
        choose_site_to_sabotage(world, &info, &target, caution_level)
    } else {
        choose_site_for_attacker(
            world,
            &info,
            target_position,
            caution_level,
            unit_range,
            true,
        )
    };

    info.shots = unit_shots as u8;

    let Some((site, mut projected_damage)) = site_result else {
        set_attack_target_cooldown(world, target_id);
        return false;
    };

    let site_distance = (crate::access::approximate_distance(
        i32::from(info.grid.x) - i32::from(site.x),
        i32::from(info.grid.y) - i32::from(site.y),
    ) + 1)
        / 2;

    if site_distance > i32::from(info.speed) / 2
        && (caution_level as u8) < CautionLevel::AvoidNextTurnsFire as u8
    {
        caution_level = CautionLevel::AvoidNextTurnsFire;
        projected_damage = crate::ai::strategy::get_damage_potential(
            world,
            team,
            &info,
            site,
            CautionLevel::AvoidNextTurnsFire,
        );
    }

    let mut attack_potential = get_attack_potential(world, &info, &target);
    let damage_potential = if projected_damage < i32::from(info.hits)
        || caution_level == CautionLevel::AvoidReactionFire
    {
        projected_damage
    } else {
        crate::ai::strategy::get_damage_potential(
            world,
            team,
            &info,
            site,
            CautionLevel::AvoidReactionFire,
        )
    };

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    let base_speed = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SPEED);
    let mut unit_shots = 0i32;

    if damage_potential < i32::from(info.hits) {
        if move_and_fire != 0 {
            unit_shots = i32::from(info.shots);
        } else if base_speed > 0 {
            unit_shots = ((i32::from(info.speed) - site_distance) * rounds) / base_speed;
        }

        if unit_shots > i32::from(info.shots) {
            unit_shots = i32::from(info.shots);
        }
    }

    if projected_damage < i32::from(info.hits)
        && (caution_level as u8) > CautionLevel::AvoidReactionFire as u8
    {
        unit_shots += rounds.min(i32::from(info.ammo) - unit_shots);
    }

    attack_potential *= unit_shots;

    if projected_damage > attack_potential || projected_damage >= i32::from(info.hits) {
        if world.ai.settings.opponent < crate::enums::Opponent::Apprentice as u8 {
            set_attack_target_cooldown(world, target_id);

            return crate::ai::task::task_retreat_if_necessary(
                tm,
                world,
                task,
                unit,
                crate::ai::units::ai_determine_caution_level(world, unit),
            );
        }

        let target_turns = target
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_TURNS);
        let unit_turns = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_TURNS);

        if (target_turns < unit_turns || attack_potential < i32::from(target.hits))
            && !decide_desperation_attack(world, unit, target_id)
            && !is_attack_profitable(
                world,
                &info,
                &target,
                projected_damage,
                caution_level,
                false,
            )
        {
            let mut profitable = false;

            if caution_level == CautionLevel::AvoidReactionFire {
                caution_level = CautionLevel::AvoidNextTurnsFire;
                projected_damage = crate::ai::strategy::get_damage_potential(
                    world,
                    team,
                    &info,
                    site,
                    CautionLevel::AvoidNextTurnsFire,
                );

                if is_attack_profitable(
                    world,
                    &info,
                    &target,
                    projected_damage,
                    CautionLevel::AvoidNextTurnsFire,
                    false,
                ) {
                    profitable = true;
                }
            }

            if !profitable {
                set_attack_target_cooldown(world, target_id);

                return crate::ai::task::task_retreat_if_necessary(
                    tm,
                    world,
                    task,
                    unit,
                    crate::ai::units::ai_determine_caution_level(world, unit),
                );
            }
        }

        if projected_damage >= i32::from(info.hits) {
            if find_attack_support(
                tm,
                world,
                target_id,
                UnitListKind::MobileAir,
                team,
                CautionLevel::None,
            ) || find_attack_support(
                tm,
                world,
                target_id,
                UnitListKind::MobileLandSea,
                team,
                CautionLevel::None,
            ) {
                return true;
            }

            if attack_potential < i32::from(target.hits) {
                let kind = TaskKind::frontal_attack(spotted_index, target_position, caution_level);
                tm.append_task(
                    world,
                    crate::ai::task::Task::new(0, team, None, TASK_PRIORITY_FRONTAL_ATTACK, kind),
                );

                return true;
            }

            caution_level = CautionLevel::None;
        }
    }

    if let Some(task_id) = task {
        if tm.unit_task(unit) != Some(task_id) {
            tm.attach_task_to_unit(unit, task_id);
        }
    }

    let priority = task
        .and_then(|task_id| tm.task(task_id))
        .map(|task| task.base_priority)
        .unwrap_or(crate::ai::task::TASK_PRIORITY_ATTACK_MOBILE);
    let move_kind = TaskKind::move_to(unit, site, 0, caution_level);
    tm.append_task(
        world,
        crate::ai::task::Task::new(0, team, task, priority, move_kind),
    );

    let _ = TASK_PRIORITY_MOVE;
    true
}
