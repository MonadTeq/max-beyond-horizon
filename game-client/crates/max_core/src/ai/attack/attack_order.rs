//! Issuing attack orders and attack-site selection (`AiAttack_ProcessAttack`, `FindAttackSupport`, `ChooseSiteForAttacker`).
//! Split from `attack` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Attack order
// ---------------------------------------------------------------------------

/// `TaskWaitToAttack(unit)` (`taskwaittoattack.cpp:29`) — the parent is the
/// unit's current task and the priority follows it.
pub(crate) fn append_wait_to_attack(
    tm: &mut TaskManager,
    world: &mut GameState,
    unit: UnitId,
    team: crate::team::TeamId,
) {
    let parent = tm.unit_task(unit);
    let priority = parent
        .and_then(|task_id| tm.task(task_id))
        .map(|task| task.get_priority(world))
        .unwrap_or(crate::ai::task::TASK_PRIORITY_MOVE);

    tm.append_task(
        world,
        crate::ai::Task::new(0, team, parent, priority, TaskKind::wait_to_attack(unit)),
    );
}

/// `AiAttack_ProcessAttack` (`aiattack.cpp:330`).
///
/// Returns `true` if the order was issued (or `TaskWaitToAttack` was set).
pub(crate) fn process_attack(
    tm: &mut TaskManager,
    world: &mut GameState,
    attacker: UnitId,
    target: UnitId,
) -> bool {
    let Some(attacker_info) = world.unit(attacker).cloned() else {
        return false;
    };

    if !world.is_active_turn(attacker_info.team) {
        return false;
    }

    if attacker_info.delayed_reaction != 0
        || world.ai.reaction_state == AiReactionState::AnimationsActive
    {
        append_wait_to_attack(tm, world, attacker, attacker_info.team);
        return true;
    }

    let Some(target_info) = world.unit(target).cloned() else {
        return false;
    };

    if target_info.team == attacker_info.team {
        return false;
    }

    // Live target gate (owner defect 2026-12-07 b/1). The caller spotted the target
    // earlier — a kill task (`TaskKillUnit`) or a support sweep — while the flight
    // state can change in between: `HOVERING` exists only on the instance and
    // `Take()` sets it (`unitinfo.cpp:3874`). `AiAttack_ProcessAttack`
    // (`aiattack.cpp:330-453`) has no target gate of its own, so the order used to be
    // written for a target the attacker cannot hit and the shot landed on the cell
    // with no damage (`UnitInfo::Attack`, `unitinfo.cpp:2700-2724`) while still
    // spending a round. The oracle drops such a pursuit one pass later
    // (`AiAttack_EvaluateAttack`, `aiattack.cpp:716-718`) — this checks the same
    // `Access_IsValidAttackTarget` before a fresh `MOVE_TO_ATTACK` exists at all.
    if !crate::access::is_valid_attack_target(world, &attacker_info, &target_info) {
        return false;
    }

    let mut attack_range = attacker_info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);

    let is_sabotage = is_valid_sabotage_target(world, &attacker_info, &target_info);
    let is_valid = if is_sabotage {
        attack_range = 1;
        task_is_adjacent(&target_info, attacker_info.grid.x, attacker_info.grid.y)
    } else {
        crate::access::is_within_attack_range(world, &attacker_info, target_info.grid, attack_range)
    };

    let mut data = world.order_data(attacker);

    if is_valid {
        data.move_to = target_info.grid;
    } else {
        let attack_radius = attacker_info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS);

        if attack_radius >= 1
            && world.ai.settings.opponent >= crate::enums::Opponent::Average as u8
            && attacker_info.shots > 0
        {
            // `ZoneWalker` around the target: the nearest cell within own range.
            let mut walker = crate::ai::threat::ZoneWalker::new(target_info.grid, attack_radius);
            let mut found: Option<(i32, Point)> = None;
            let range_squared = attack_range * attack_range;

            loop {
                let site = walker.current_location();

                if crate::access::squared_distance(attacker_info.grid, site) <= range_squared {
                    let distance = crate::access::squared_distance(target_info.grid, site);

                    if found.map(|(best, _)| distance < best).unwrap_or(true) {
                        found = Some((distance, site));
                    }
                }

                if !walker.find_next() {
                    break;
                }
            }

            match found {
                Some((_, site)) => data.move_to = site,
                None => return false,
            }
        } else {
            return false;
        }
    }

    world.set_order_data(attacker, data);

    let can_issue = attacker_info.shots > 0 || attacker_info.unit_type != UnitType::Infiltrator;

    if !can_issue {
        return false;
    }

    if attacker_info.unit_type == UnitType::Infiltrator && attack_range == 1 {
        let order = if target_info.orders == UnitOrder::Disable
            || (target_info.is_mobile()
                && crate::combat::get_stealth_chance_percentage(
                    world,
                    &attacker_info,
                    &target_info,
                    UnitOrder::AwaitStealUnit,
                ) >= i32::from(world.ai.settings.max_percent as u8))
        {
            UnitOrder::AwaitStealUnit
        } else {
            UnitOrder::AwaitDisableUnit
        };

        let order = if order == UnitOrder::AwaitStealUnit
            && !crate::combat::is_valid_stealth_target(
                world,
                &attacker_info,
                &target_info,
                UnitOrder::AwaitStealUnit,
            ) {
            UnitOrder::AwaitDisableUnit
        } else {
            order
        };

        if crate::combat::is_valid_stealth_target(world, &attacker_info, &target_info, order) {
            world.ai.reaction_state = AiReactionState::AnimationsActive;

            let dice = world.rng.generate_i32(101) as u8;

            if let Some(mut info) = world.unit(attacker).cloned() {
                info.parent_unit = Some(target);
                info.stealth_dice_roll = dice;
                world.write_unit(attacker, info);
            }

            world.set_order(attacker, order, UnitOrderState::Init);
            return true;
        }

        return false;
    }

    if attacker_info.shots > 0 {
        world.ai.reaction_state = AiReactionState::AnimationsActive;
    }

    if let Some(mut info) = world.unit(attacker).cloned() {
        info.enemy_unit = Some(target);
        world.write_unit(attacker, info);
    }

    world.set_order(
        attacker,
        UnitOrder::MoveToAttack,
        UnitOrderState::ExecutingOrder,
    );

    true
}

/// `AiAttack_FindAttackSupport` (`aiattack.cpp:473`).
pub(crate) fn find_attack_support(
    tm: &mut TaskManager,
    world: &mut GameState,
    target: UnitId,
    kind: UnitListKind,
    team: crate::team::TeamId,
    caution_level: CautionLevel,
) -> bool {
    let Some(target_info) = world.unit(target).cloned() else {
        return false;
    };

    if !target_info.is_visible_to_team(team) || !world.is_active_turn(team) {
        return false;
    }

    let mut result = false;
    let ids: Vec<UnitId> = world.unit_list(kind).to_vec();

    for id in ids {
        let Some(unit) = world.unit(id).cloned() else {
            continue;
        };

        if unit.team != team || unit.shots == 0 || !task_is_ready_to_take_orders(world, id) {
            continue;
        }

        if !can_attack(world, &unit, &target_info) {
            continue;
        }

        if target_info.unit_type == UnitType::LandMine || target_info.unit_type == UnitType::SeaMine
        {
            let attack_radius = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS);
            let turns = unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_TURNS);

            if !(attack_radius > 0 || turns < 6) {
                continue;
            }
        }

        let move_and_fire = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);
        let opponent = world.ai.settings.opponent;

        let acceptable = (move_and_fire != 0 && opponent >= crate::enums::Opponent::Average as u8)
            || crate::ai::strategy::get_damage_potential(
                world,
                team,
                &unit,
                unit.grid,
                caution_level,
            ) < i32::from(unit.hits);

        if acceptable {
            process_attack(tm, world, id, target);
            result = true;
        }
    }

    result
}

/// `AiAttack_ChooseSiteForAttacker` (`aiattack.cpp:176`) — the cell to attack from.
pub(crate) fn choose_site_for_attacker(
    world: &GameState,
    unit: &UnitInfo,
    target: Point,
    caution_level: CautionLevel,
    range: i32,
    _mode: bool,
) -> Option<(Point, i32)> {
    let damage_map =
        crate::ai::strategy::get_damage_potential_map(world, unit.team, unit, caution_level);

    let mut best: Option<(i32, i32, Point)> = None;
    let mut minimum_damage = i16::MAX as i32;
    let distance_limit = range * range;

    // The own cell — if the target is already in range.
    let own_distance = crate::access::squared_distance(unit.grid, target);
    if own_distance <= distance_limit {
        let damage = damage_map
            .as_ref()
            .map(|map| map.damage_at(i32::from(unit.grid.x), i32::from(unit.grid.y)))
            .unwrap_or(0);

        minimum_damage = damage;
        best = Some((damage, own_distance, unit.grid));
    }

    let mut walker = crate::ai::threat::ZoneWalker::new(target, range);

    loop {
        let site = walker.current_location();

        let damage = damage_map
            .as_ref()
            .map(|map| map.damage_at(i32::from(site.x), i32::from(site.y)))
            .unwrap_or(0);

        let distance = crate::access::squared_distance(unit.grid, site);

        if damage <= minimum_damage || distance > distance_limit {
            let better = if damage > minimum_damage {
                distance <= distance_limit
            } else {
                match best {
                    None => true,
                    Some((best_damage, best_distance, _)) => {
                        damage < best_damage || (damage == best_damage && distance < best_distance)
                    }
                }
            };

            if better
                && crate::access::is_accessible(
                    world,
                    unit.unit_type,
                    unit.team,
                    site,
                    crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) != 0
            {
                minimum_damage = damage;
                best = Some((damage, distance, site));
            }
        }

        if !walker.find_next() {
            break;
        }
    }

    best.map(|(damage, _, site)| (site, damage))
}

/// `AiAttack_ChooseSiteToSabotage` (`aiattack.cpp:105`) — a cell near the target.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn choose_site_to_sabotage(
    world: &GameState,
    unit: &UnitInfo,
    target: &UnitInfo,
    caution_level: CautionLevel,
) -> Option<(Point, i32)> {
    let damage_map =
        crate::ai::strategy::get_damage_potential_map(world, unit.team, unit, caution_level);

    if task_is_adjacent(target, unit.grid.x, unit.grid.y) {
        let damage = damage_map
            .as_ref()
            .map(|map| map.damage_at(i32::from(unit.grid.x), i32::from(unit.grid.y)))
            .unwrap_or(0);

        return Some((unit.grid, damage));
    }

    // A 2×2 target is bypassed at a larger radius (`Footprint`: layout, not
    // semantics — a 1×1 turret goes through branch 2).
    let standing = target.is_quad();
    let range = if standing { 3 } else { 2 };

    let mut best: Option<(i32, i32, Point)> = None;
    let mut projected_damage = i16::MAX as i32;
    let mut minimum_distance = i16::MAX as i32;

    let start = Point::new(target.grid.x - 1, target.grid.y - 1 + range as i16);

    for direction in 0..4 {
        let offset = crate::ai::threat::CARDINAL_DIRECTIONS[direction];
        let mut position = start;

        for _ in 0..range {
            position += offset;

            if !crate::ai::threat::in_bounds(position) {
                continue;
            }

            let damage = damage_map
                .as_ref()
                .map(|map| map.damage_at(i32::from(position.x), i32::from(position.y)))
                .unwrap_or(0);

            if damage > projected_damage {
                continue;
            }

            let distance = crate::access::approximate_distance(
                i32::from(position.x) - i32::from(unit.grid.x),
                i32::from(position.y) - i32::from(unit.grid.y),
            );

            if (damage < projected_damage || distance < minimum_distance)
                && crate::access::is_accessible(
                    world,
                    unit.unit_type,
                    unit.team,
                    position,
                    crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) != 0
            {
                projected_damage = damage;
                minimum_distance = distance;
                best = Some((damage, distance, position));
            }
        }
    }

    best.map(|(damage, _, site)| (site, damage))
}
