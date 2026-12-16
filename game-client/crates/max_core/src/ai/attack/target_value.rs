//! Target value, reach, worth and profitability (`AiAttack_GetTargetValue` family).
//! Split from `attack` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Target cost and reachability
// ---------------------------------------------------------------------------

/// `AiAttack_GetTargetValue` (`aiattack.cpp:46`).
pub fn get_target_value(unit: &UnitInfo) -> i32 {
    let attack_range = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);
    let turns_to_build = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);

    if turns_to_build > 4 {
        if attack_range >= 10
            || unit.unit_type == UnitType::Infiltrator
            || unit.unit_type == UnitType::Submarine
            || unit
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_TURNS)
                < 8
        {
            attack_range
        } else {
            10
        }
    } else {
        unit.base_values
            .get_attribute(crate::unit_values::ATTRIB_SCAN)
    }
}

/// `AiAttack_GetReach` (`aiattack.cpp:264`).
pub fn get_reach(unit: &UnitInfo) -> i32 {
    let mut result = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);

    if unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE)
        != 0
    {
        result += unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_SPEED);
    }

    let scan = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SCAN);
    if scan > result {
        result = scan;
    }

    result
}

/// `AiAttack_IsWithinReach` (`aiattack.cpp:279`) — whether there is an own building nearby.
pub(crate) fn is_within_reach(
    world: &GameState,
    unit: &UnitInfo,
    team: crate::team::TeamId,
) -> bool {
    if unit.team == crate::team::TeamId::ALIEN {
        return false;
    }

    let mut distance = get_reach(unit);
    distance *= distance;

    if distance == 0 {
        return false;
    }

    world.unit_list(UnitListKind::Stationary).iter().any(|id| {
        world
            .unit(*id)
            .map(|other| {
                other.team == team
                    && crate::access::squared_distance(unit.grid, other.grid) <= distance
            })
            .unwrap_or(false)
    })
}

// ---------------------------------------------------------------------------
// Profitability estimates
// ---------------------------------------------------------------------------

/// `AiAttack_EstimateAttackValue` (`aiattack.cpp:506`).
pub fn estimate_attack_value(unit: &UnitInfo, predicted_damage: i32) -> i32 {
    let hits = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_HITS);
    let turns = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);

    if hits == 0 {
        return 0;
    }

    ((hits + predicted_damage - i32::from(unit.hits)) * turns) / hits
}

/// `AiAttack_IsAttackProfitable` (`aiattack.cpp:514`) with explicit damage to the target.
pub(crate) fn is_attack_profitable_with(
    world: &GameState,
    friendly_unit: &UnitInfo,
    enemy_unit: &UnitInfo,
    damage_to_friendly: i32,
    caution_level: CautionLevel,
    damage_to_enemy: i32,
    is_desperation_attack: bool,
) -> bool {
    let projected_damage = crate::ai::strategy::calculate_projected_damage(
        world,
        friendly_unit,
        enemy_unit,
        caution_level,
    );

    let damage_to_friendly = estimate_attack_value(friendly_unit, damage_to_friendly);
    let mut damage_to_enemy = damage_to_enemy;

    if damage_to_friendly > 0 {
        let turns = friendly_unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_TURNS);
        if turns != 0 {
            damage_to_enemy -= (projected_damage * damage_to_friendly) / turns;
        }
    }

    if damage_to_enemy > 0 {
        damage_to_enemy = estimate_attack_value(enemy_unit, damage_to_enemy);
    } else {
        damage_to_enemy = 0;
    }

    if is_desperation_attack && damage_to_enemy > 0 {
        true
    } else {
        damage_to_friendly < damage_to_enemy
    }
}

/// `AiAttack_IsAttackProfitable` (`aiattack.cpp:546`) — damage to the target is computed
/// `GetPredictedAttack`.
pub(crate) fn is_attack_profitable(
    world: &GameState,
    friendly_unit: &UnitInfo,
    enemy_unit: &UnitInfo,
    damage_to_friendly: i32,
    caution_level: CautionLevel,
    is_desperation_attack: bool,
) -> bool {
    let projected_damage = world.ai.players[friendly_unit.team.0 as usize].get_predicted_attack(
        world,
        enemy_unit,
        caution_level,
    );

    is_attack_profitable_with(
        world,
        friendly_unit,
        enemy_unit,
        damage_to_friendly,
        caution_level,
        projected_damage,
        is_desperation_attack,
    )
}

// ---------------------------------------------------------------------------
// Target value
// ---------------------------------------------------------------------------

/// `AiAttack_GetTargetWorth` (`aiattack.cpp:1292`).
pub(crate) fn get_target_worth(world: &GameState, attacker: &UnitInfo, target: &UnitInfo) -> u32 {
    if !crate::access::is_valid_attack_target(world, attacker, target) || target.hits == 0 {
        return 0;
    }

    let rounds = attacker
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    let damage = crate::combat::get_attack_damage(attacker, target, 0);
    let turns = target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_TURNS);

    let value = (rounds * damage * turns * 7) / (i32::from(target.hits) * 12);

    if value >= 1 {
        value.min(7) as u32
    } else {
        1
    }
}

/// `AiAttack_IsPriorityTarget` (`aiattack.cpp:1323`).
pub(crate) fn is_priority_target(
    world: &GameState,
    target: &UnitInfo,
    team: crate::team::TeamId,
) -> bool {
    (target.unit_type == UnitType::EcoSphere || target.unit_type == UnitType::MiningStation)
        && world.teams[target.team.0 as usize].team_points
            > world.teams[team.0 as usize].team_points
}

/// `AiAttack_GetTargetFlags` (`aiattack.cpp:1244`) — smaller is better.
///
/// `attacker` is optional: C++ passes `nullptr` when the flags are computed for
/// task priority (`TaskKillUnit::GetPriority`), so only the target-only part
/// contributes in that case.
pub(crate) fn get_target_flags(
    world: &GameState,
    attacker: Option<&UnitInfo>,
    target: &UnitInfo,
    team: crate::team::TeamId,
) -> u32 {
    let mut result: u32 = 0;
    let target_attack = target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ATTACK);

    if target.ammo > 0 && target.orders != UnitOrder::Disable {
        if target_attack > 35 {
            result += 0x38;
        } else {
            result = ((target_attack / 8) * 8) as u32;
        }
    }

    if target.is_visible_to_team(team) {
        result += 0x80;
    }

    if target.team == crate::team::TeamId::ALIEN {
        result += 0x08;
    }

    if let Some(attacker) = attacker {
        if is_valid_sabotage_target(world, attacker, target) {
            result += (crate::combat::get_stealth_chance_percentage(
                world,
                attacker,
                target,
                UnitOrder::AwaitDisableUnit,
            ) / 13) as u32;

            if target.is_mobile() {
                result += 0x40;
            }
        } else {
            result += get_target_worth(world, attacker, target);

            let shots = i32::from(attacker.shots);
            let damage = crate::combat::get_attack_damage(attacker, target, 0);

            if shots * damage >= i32::from(target.hits) {
                result += 0x40;

                if matches!(
                    target.unit_type,
                    UnitType::RepairUnit
                        | UnitType::MiningStation
                        | UnitType::Scanner
                        | UnitType::Radar
                        | UnitType::EcoSphere
                ) {
                    result += 0x38;
                }
            }
        }
    }

    0xFF - result
}
