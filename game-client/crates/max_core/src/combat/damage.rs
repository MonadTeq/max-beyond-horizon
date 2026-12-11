//! Attack damage, experience and spotting.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

/// Minimum damage of `UnitsManager_GetAttackDamage` (armor not penetrated).
pub const ATTACK_DAMAGE_MIN: i32 = 1;

// ---------------------------------------------------------------------------
// Damage
// ---------------------------------------------------------------------------

/// `UnitsManager_GetAttackDamage` (`units_manager.cpp:4958`) — an exact port.
///
/// `attack_potential` — the area attack distance (`0` for a normal shot).
pub fn get_attack_damage(attacker: &UnitInfo, target: &UnitInfo, attack_potential: i32) -> i32 {
    let target_armor = target
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ARMOR);
    let mut attacker_attack = attacker.base_values.get_attribute(ATTRIB_ATTACK);

    if attack_potential > 1 {
        attacker_attack = ((5 - attack_potential) * attacker_attack) / 4;
    }

    if target.unit_type == UnitType::Submarine
        && (attacker.unit_type == UnitType::Bomber || attacker.unit_type == UnitType::AlienPlane)
    {
        attacker_attack /= 2;
    }

    if target_armor >= attacker_attack {
        ATTACK_DAMAGE_MIN
    } else {
        attacker_attack - target_armor
    }
}

/// `UnitInfo::AttackUnit` (`unitinfo.cpp:1556`) — applies damage to target
/// `target_id`, with `attacker_id` as the attacker.
///
/// This is a method of the **target** in C++ (the call `target->AttackUnit(attacker, …)`).
/// UI messages and AI notifications (`GameManager_NotifyEvent`,
/// `Ai_AddUnitToTrackerList`, `Ai_UnitSpotted`) are not ported; visibility
/// is updated via [`spot_unit`].
pub(crate) fn attack_unit(
    state: &mut GameState,
    target_id: UnitId,
    attacker_id: UnitId,
    attack_potential: i32,
    direction: i32,
) {
    let Some(mut target) = state.unit(target_id).cloned() else {
        return;
    };
    let Some(attacker) = state.unit(attacker_id).cloned() else {
        return;
    };

    let mut attack_damage = get_attack_damage(&attacker, &target, attack_potential);

    if target.hits == 0 {
        return;
    }

    target.damaged_this_turn = true;

    if !attacker.is_visible_to_team(target.team) {
        spot_unit(state, attacker_id, target.team);
    }

    if attack_damage > i32::from(target.hits) {
        attack_damage = i32::from(target.hits);
    }

    target.hits = u16::try_from((i32::from(target.hits) - attack_damage).max(0)).unwrap_or(0);

    // `GameManager_NotifyEvent` of `UnitInfo::AttackUnit` (`unitinfo.cpp:1594-1610`):
    // the victim's client learns about the hit, while a client that sees the
    // destroyed enemy gets the coordinate report (`game_manager.cpp:3473-3487`). The
    // report is a UI event and never part of the snapshot/CRC.
    let player = state.player_team;
    if target.team == player && attacker.team != target.team {
        state.combat_notices.push(crate::game::CombatNotice {
            kind: if target.hits == 0 {
                crate::game::CombatNoticeKind::OwnDestroyed
            } else {
                crate::game::CombatNoticeKind::OwnUnderAttack
            },
            unit_type: target.unit_type,
            grid: target.grid,
            unit: Some(target.id),
        });
    } else if target.hits == 0 && target.is_visible_to_team(player) {
        state.combat_notices.push(crate::game::CombatNotice {
            kind: crate::game::CombatNoticeKind::EnemyDestroyed,
            unit_type: target.unit_type,
            grid: target.grid,
            unit: Some(target.id),
        });
    }

    if target.hits > 0 {
        // `ScheduleDelayedTasks(true)` and `Ai_AddUnitToTrackerList` (`ai.cpp:182`):
        // a computer team gets a reaction check, and the unit's top task
        // receives a reminder about state completion.
        state.write_unit(target_id, target.clone());
        // C++ `UnitInfo::AttackUnit` (`unitinfo.cpp:1575`): the reaction tracker —
        // only for the target's computer team. `PLAYER_TEAM_ALIEN` has no
        // `AiPlayer` (`team_type == TEAM_TYPE_NONE`), so we skip it.
        if (target.team.0 as usize) < PLAYER_TEAM_COUNT
            && state.teams[target.team.0 as usize].team_type == TeamKind::Computer
        {
            crate::ai::ai_add_unit_to_tracker_list(state, target_id);
        }
    }

    if target.hits == 0 {
        state.remove_delayed_attack_target(target.team, target.id);
        state.remove_pending_attack(target.id);

        // `RemoveTasks`/`RemoveDelayedTasks`/`Ai_RemoveUnit` (`ai.cpp:295`).
        if target.unit_type == UnitType::Infantry || target.unit_type == UnitType::Infiltrator {
            target.angle = ((direction + 5) & 0x07) as u8;
        }
    }

    unit_order::check_if_destroyed(&mut target);

    if target.hits == 0
        || (target.orders != UnitOrder::Explode && target.state != UnitOrderState::Destroy)
    {
        unit_order::set_new_order_int(&mut target, UnitOrder::Explode, UnitOrderState::Init);
    }

    // Attacker experience: `enemy->GainExperience(...)` in C++ (`unitinfo.cpp:1622`):
    // `target.TURNS * damage * 5 / (attacker.TURNS * target.HITS)`. The target is
    // `this` in C++, the attacker is `enemy`.
    let damaged_unit_turns = target.base_values.get_attribute(ATTRIB_TURNS);
    let attacker_turns = attacker.base_values.get_attribute(ATTRIB_TURNS);
    let damaged_unit_max_hits = target.base_values.get_attribute(ATTRIB_HITS);
    state.write_unit(target_id, target);

    let denominator = attacker_turns * damaged_unit_max_hits;
    if denominator != 0 {
        let gain = (damaged_unit_turns * attack_damage * 5) / denominator;
        // C++ (`unitinfo.cpp:1620-1625`) pays experience only when the **attacker's**
        // team is neither remote nor eliminated (`enemy` is the attacker, `this`
        // is the target); a remote team is simulated by its own client.
        let kind = state.teams[attacker.team.0 as usize].team_type;
        if kind != TeamKind::Remote && kind != TeamKind::Eliminated {
            gain_experience(state, attacker_id, gain);
        }
    }
}

/// `UnitInfo::GainExperience` (`unitinfo.cpp:1468`) — the
/// `REGENERATING_UNIT` branch (alien units) is ported; upgrade topics (`Randomizer_Generate`) —
/// P3/P6, marked TODO(risk 1).
pub(crate) fn gain_experience(state: &mut GameState, id: UnitId, gain: i32) {
    let Some(mut unit) = state.unit(id).cloned() else {
        return;
    };

    if unit.flags & crate::enums::unit_flags::REGENERATING_UNIT == 0 {
        return;
    }

    unit.experience = unit.experience.wrapping_add(gain as i16);

    // TODO(risk 1/P6): the loop `while (upgrade_cost <= experience)` with
    // `ExpResearchTopics[Randomizer_Generate(sizeof)]` — research tables.
    state.write_unit(id, unit);
}

/// `Ai_UnitSpotted`/`UnitInfo::SpotByTeam` — the minimal simulation part:
/// the unit becomes visible and "spotted" for the team.
pub(crate) fn spot_unit(state: &mut GameState, id: UnitId, team: TeamId) {
    let Some(mut unit) = state.unit(id).cloned() else {
        return;
    };
    unit.set_visible_to_team(team, true);
    unit.spot_by_team(team);
    state.write_unit(id, unit);
}
