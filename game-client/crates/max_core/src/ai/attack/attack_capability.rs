//! Attack capability checks and target selection (`AiAttack_CanAttack`, `SelectTargetToAttack`).
//! Split from `attack` under HR-2.2; behaviour-neutral.

use super::*;

/// `AiAttack_IsValidSabotageTarget` (`aiattack.cpp:314`).
pub(crate) fn is_valid_sabotage_target(
    world: &GameState,
    unit: &UnitInfo,
    target: &UnitInfo,
) -> bool {
    unit.unit_type == UnitType::Infiltrator
        && target.flags & crate::enums::unit_flags::ELECTRONIC_UNIT != 0
        && target.flags & crate::enums::unit_flags::HOVERING == 0
        && (target.orders != UnitOrder::Disable || target.is_mobile())
        && crate::access::is_valid_attack_target(world, unit, target)
}

/// `AiAttack_CanAttack` (`aiattack.cpp:455`).
pub(crate) fn can_attack(world: &GameState, attacker: &UnitInfo, target: &UnitInfo) -> bool {
    if attacker.unit_type == UnitType::Infiltrator {
        if is_valid_sabotage_target(world, attacker, target)
            && task_is_adjacent(target, attacker.grid.x, attacker.grid.y)
            && crate::combat::get_stealth_chance_percentage(
                world,
                attacker,
                target,
                UnitOrder::AwaitDisableUnit,
            ) > 85
        {
            return true;
        }

        if !attacker.is_visible_to_team(target.team) {
            return false;
        }
    }

    let range = attacker
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);

    crate::access::is_valid_attack_target(world, attacker, target)
        && crate::access::is_within_attack_range(world, attacker, target.grid, range)
}

/// `AiAttack_GetAttackPotential` (`aiattack.cpp:683`).
pub(crate) fn get_attack_potential(
    world: &GameState,
    attacker: &UnitInfo,
    target: &UnitInfo,
) -> i32 {
    if is_valid_sabotage_target(world, attacker, target) {
        let chance = crate::combat::get_stealth_chance_percentage(
            world,
            attacker,
            target,
            UnitOrder::AwaitDisableUnit,
        );

        (chance * i32::from(target.hits)) / 100
    } else {
        crate::combat::get_attack_damage(attacker, target, 0)
    }
}

/// `AiAttack_SetAttackTargetCooldown` (`aiattack.cpp:697`).
pub(crate) fn set_attack_target_cooldown(world: &mut GameState, unit: UnitId) {
    if let Some(mut info) = world.unit(unit).cloned() {
        info.ai_state_bits |= crate::enums::AI_STATE_TARGET_COOLDOWN_MASK;
        world.write_unit(unit, info);
    }
}

// ---------------------------------------------------------------------------
// Target selection
// ---------------------------------------------------------------------------

/// `AiAttack_SelectTargetToAttack` (`aiattack.cpp:554`).
///
/// Returns the `SpottedUnit` index in `AiPlayer::spotted_units` — the
/// iteration order and the selection rule (`score`, then `damage_potential`, then `hits`)
/// are preserved as in C++.
pub(crate) fn select_target_to_attack(
    world: &GameState,
    unit: UnitId,
    range: i32,
    scan: i32,
    caution_level: CautionLevel,
    mode: bool,
) -> Option<u32> {
    let attacker = world.unit(unit)?.clone();
    let team = attacker.team;
    let player = &world.ai.players[team.0 as usize];

    let mut selected: Option<u32> = None;
    let mut minimum_score: u32 = 0;
    let mut minimum_damage: i32 = 32000;

    let damage_map = if caution_level != CautionLevel::None {
        crate::ai::strategy::get_damage_potential_map(world, team, &attacker, caution_level)
    } else {
        None
    };

    let range_squared = range * range;
    let scan_squared = scan * scan;

    for (index, spotted) in player.spotted_units.iter().enumerate() {
        let Some(target_id) = spotted.unit else {
            continue;
        };
        let Some(target) = world.unit(target_id) else {
            continue;
        };

        if target.hits == 0 || target.team == team || !target.is_visible_to_team(team) {
            continue;
        }

        if !crate::access::is_valid_attack_target(world, &attacker, target) {
            continue;
        }

        // The target must be within detection/fire range.
        let mut target_position = spotted.last_position;
        if !target.is_visible_to_team(team)
            && world.ai_heat_map_complete(
                team,
                i32::from(target_position.x),
                i32::from(target_position.y),
            ) > 0
        {
            target_position = target.grid;
        }

        let distance = crate::access::squared_distance(attacker.grid, target_position);

        if distance > range_squared && distance > scan_squared {
            continue;
        }

        if target.unit_type == UnitType::LandMine || target.unit_type == UnitType::SeaMine {
            let attack_radius = attacker
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS);
            let turns = attacker
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_TURNS);

            if !(attack_radius > 0 || turns < 6) {
                continue;
            }
        }

        let mut score = 0u32;

        if mode {
            let mut bits = target.ai_state_bits;
            let cooldown = bits & crate::enums::AI_STATE_TARGET_COOLDOWN_MASK;

            if cooldown != 0 {
                bits &= !crate::enums::AI_STATE_TARGET_COOLDOWN_MASK;

                if cooldown > 2 {
                    bits |= cooldown - 2;
                }

                if let Some(mut target_copy) = world.unit(target_id).cloned() {
                    target_copy.ai_state_bits = bits;
                    // Record the change through `GameState` (needs `&mut`),
                    // so the actual write is performed by the caller layer:
                    // here only the cooldown "weight" is accounted for.
                    let _ = target_copy;
                }

                score = cooldown << 7;
            }
        }

        score |= get_target_flags(world, Some(&attacker), target, team);

        let mut damage_potential = 0;

        if let Some(map) = &damage_map {
            damage_potential =
                map.damage_at(i32::from(target_position.x), i32::from(target_position.y));

            if damage_potential < i32::from(attacker.hits) {
                damage_potential = 0;
            }
        }

        let better = match selected {
            None => true,
            Some(selected_index) => {
                let same_or_better_score = score <= minimum_score;

                if !same_or_better_score {
                    false
                } else if score != minimum_score {
                    true
                } else if damage_potential > minimum_damage {
                    false
                } else if damage_potential != minimum_damage {
                    true
                } else {
                    player
                        .spotted_units
                        .get(selected_index as usize)
                        .and_then(|spotted| spotted.unit)
                        .and_then(|previous| world.unit(previous))
                        .map(|previous| previous.hits >= target.hits)
                        .unwrap_or(true)
                }
            }
        };

        if better {
            selected = Some(index as u32);
            minimum_score = score;
            minimum_damage = damage_potential;
        }
    }

    selected
}
