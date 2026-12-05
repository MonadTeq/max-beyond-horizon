//! Attack evaluation and the desperation decision (`AiAttack_EvaluateAttack`).
//! Split from `attack` under HR-2.2; behaviour-neutral.

use super::*;

/// `AiAttack_DecideDesperationAttack` (`aiattack.cpp:68`).
pub(crate) fn decide_desperation_attack(
    world: &mut GameState,
    attacker: UnitId,
    target: UnitId,
) -> bool {
    let Some(target_info) = world.unit(target).cloned() else {
        return false;
    };

    if target_info.ammo == 0 {
        return false;
    }

    if task_is_unit_doomed_to_destruction(world, attacker, CautionLevel::AvoidNextTurnsFire) {
        return true;
    }

    let Some(attacker_info) = world.unit(attacker).cloned() else {
        return false;
    };

    let attacker_turns = attacker_info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);

    let mut found = false;
    for id in world.unit_list(UnitListKind::Stationary) {
        let Some(other) = world.unit(*id) else {
            continue;
        };

        if other.team == attacker_info.team
            && other.is_visible_to_team(target_info.team)
            && other
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_TURNS)
                > attacker_turns
            && crate::access::is_valid_attack_target(world, &target_info, other)
        {
            let range = target_info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE)
                + target_info
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED);

            if crate::access::is_within_attack_range(world, &target_info, other.grid, range) {
                found = true;
                break;
            }
        }
    }

    found
}

// ---------------------------------------------------------------------------
// Attack evaluation and execution
// ---------------------------------------------------------------------------

/// `AiAttack_EvaluateAttack` (`aiattack.cpp:701`).
///
/// `mode` — "attack after movement" (C++ `mode = true`); it affects the
/// preparation and reserve branch.
pub(crate) fn evaluate_attack(
    tm: &mut TaskManager,
    world: &mut GameState,
    unit: UnitId,
    mode: bool,
) -> bool {
    if world.play_mode == crate::enums::PlayMode::Unknown {
        return false;
    }

    let Some(info) = world.unit(unit).cloned() else {
        return false;
    };

    if info.ammo == 0 || !world.is_active_turn(info.team) {
        return false;
    }

    let move_and_fire = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);

    if !(info.shots > 0 || move_and_fire == 0) {
        return false;
    }

    if info.delayed_reaction != 0 || world.ai.reaction_state == AiReactionState::AnimationsActive {
        append_wait_to_attack(tm, world, unit, info.team);

        return world.ai.reaction_state == AiReactionState::AnimationsActive;
    }

    // `if (order == MOVE_TO_ATTACK && !Access_GetAttackTarget(unit, move_to))`.
    if info.orders == UnitOrder::MoveToAttack {
        let data = world.order_data(unit);
        if crate::access::get_attack_target(world, &info, data.move_to, false).is_none() {
            world.set_order(unit, UnitOrder::Await, UnitOrderState::ExecutingOrder);
        }
    }

    if !task_is_ready_to_take_orders(world, unit) {
        return false;
    }

    let attack_radius = if info.shots > 0 {
        info.base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS)
            / 2
    } else {
        0
    };

    // RNG order 1:1 with C++: `Randomizer_Generate(2)`.
    let consider_cooldown = world.rng.generate_i32(2) != 0;

    let range = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE)
        + attack_radius;
    let scan = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SCAN);

    let spotted = select_target_to_attack(
        world,
        unit,
        range,
        scan,
        CautionLevel::None,
        consider_cooldown,
    );

    let Some(spotted_index) = spotted else {
        return false;
    };

    let Some((target_id, _, _)) =
        crate::ai::tasks::combat::spotted_target_for_ai(world, info.team, spotted_index)
    else {
        return false;
    };

    let Some(target) = world.unit(target_id).cloned() else {
        return false;
    };

    if info.unit_type == UnitType::Infiltrator
        && is_valid_sabotage_target(world, &info, &target)
        && !task_is_adjacent(&target, info.grid.x, info.grid.y)
    {
        return false;
    }

    if target.pin_count > 0 {
        let kind = TaskKind::wait_to_attack(unit);
        tm.append_task(
            world,
            crate::ai::Task::new(
                0,
                info.team,
                None,
                crate::ai::task::TASK_PRIORITY_ATTACK_DEFAULT,
                kind,
            ),
        );
        return true;
    }

    let mut mode = mode;

    if world.ai.settings.opponent < crate::enums::Opponent::Apprentice as u8 {
        mode = false;
    }

    let target_turns = target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);
    let unit_turns = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);
    let shots_damage = i32::from(info.shots) * crate::combat::get_attack_damage(&info, &target, 0);

    if mode
        && info.speed > 0
        && (move_and_fire == 0
            || world.ai.settings.opponent < crate::enums::Opponent::Average as u8)
        && (target_turns < unit_turns || shots_damage < i32::from(target.hits))
    {
        let damage_potential = crate::ai::strategy::get_damage_potential(
            world,
            info.team,
            &info,
            info.grid,
            CautionLevel::AvoidNextTurnsFire,
        );

        if damage_potential >= i32::from(info.hits) {
            let support_air = find_attack_support(
                tm,
                world,
                target_id,
                UnitListKind::MobileAir,
                info.team,
                CautionLevel::AvoidNextTurnsFire,
            );

            let support = support_air
                || find_attack_support(
                    tm,
                    world,
                    target_id,
                    UnitListKind::MobileLandSea,
                    info.team,
                    CautionLevel::AvoidNextTurnsFire,
                );

            if support {
                return true;
            }

            let profitable = is_attack_profitable(
                world,
                &info,
                &target,
                damage_potential,
                CautionLevel::AvoidNextTurnsFire,
                false,
            );

            if !profitable
                && !decide_desperation_attack(world, unit, target_id)
                && task_retreat_if_necessary(
                    tm,
                    world,
                    None,
                    unit,
                    CautionLevel::AvoidNextTurnsFire,
                )
            {
                if consider_cooldown {
                    set_attack_target_cooldown(world, target_id);
                }

                return false;
            }
        }
    }

    process_attack(tm, world, unit, target_id);

    true
}

/// Helper access to the `TaskCtx` version of `evaluate_attack`.
pub fn evaluate_attack_ctx(ctx: &mut TaskCtx<'_>, unit: UnitId, mode: bool) -> bool {
    evaluate_attack(ctx.tm, ctx.world, unit, mode)
}

/// Priority for `TaskWaitToAttack` created from `evaluate_attack`.
pub const EMERGENCY_PRIORITY: u16 = TASK_PRIORITY_EMERGENCY;
