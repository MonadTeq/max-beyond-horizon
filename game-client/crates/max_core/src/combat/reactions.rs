//! Reaction fire and delayed attack assessment.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Reaction fire (AssessAttacks)
// ---------------------------------------------------------------------------

/// `UnitsManager_ShouldAttack` (`units_manager.cpp:4623`).
pub(crate) fn should_attack(state: &GameState, unit1: &UnitInfo, unit2: &UnitInfo) -> bool {
    if (unit1.unit_type == UnitType::MobileAntiAir
        || unit1.unit_type == UnitType::AntiAir
        || unit1.unit_type == UnitType::Escort)
        && !unit2.is_air()
    {
        return false;
    }

    if unit2.hits == 0 {
        return false;
    }

    if unit1.orders == UnitOrder::Idle
        || (unit1.has_move_order() && unit1.state != UnitOrderState::ExecutingOrder)
        || unit1.orders == UnitOrder::Disable
        || unit1.state == UnitOrderState::Explode
    {
        return false;
    }

    if !unit2.is_visible_to_team(unit1.team) {
        return false;
    }

    if (unit1.unit_type == UnitType::Infiltrator || unit1.unit_type == UnitType::Submarine)
        && !unit1.is_visible_to_team(unit2.team)
    {
        return false;
    }

    if state.teams[unit1.team.0 as usize].team_type == TeamKind::Computer {
        // A computer considers every other team hostile.
        return true;
    }

    if state.play_mode == PlayMode::TurnBased || unit1.orders == UnitOrder::Sentry {
        return true;
    }

    if state.teams[unit1.team.0 as usize].finished_turn && state.play_mode == PlayMode::Unknown {
        return true;
    }

    if unit2.shots > 0 && !unit1.disabled_reaction_fire {
        let unit1_team = unit1.team;
        let mut unit2_distance = unit2.base_values.get_attribute(ATTRIB_RANGE);
        unit2_distance *= unit2_distance;

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::MobileAir,
            UnitListKind::Stationary,
        ] {
            for id in state.unit_list(kind) {
                let Some(other) = state.unit(*id) else {
                    continue;
                };
                if other.team == unit1_team
                    && access::squared_distance(unit2.grid, other.grid) <= unit2_distance
                    && access::is_valid_attack_target(state, unit2, other)
                {
                    return true;
                }
            }
        }

        return false;
    }

    false
}

/// `UnitsManager_CheckReaction` (`units_manager.cpp:4709`): the target is in range and
/// worth attacking — issue `ORDER_FIRE`.
pub(crate) fn check_reaction(state: &mut GameState, unit1_id: UnitId, unit2_id: UnitId) -> bool {
    let Some(unit1) = state.unit(unit1_id).cloned() else {
        return false;
    };
    let Some(unit2) = state.unit(unit2_id).cloned() else {
        return false;
    };

    if unit1.shots == 0
        || unit1.delayed_reaction != 0
        || !access::is_within_attack_range(
            state,
            &unit1,
            unit2.grid,
            unit1.base_values.get_attribute(ATTRIB_RANGE),
        )
        || !access::is_valid_attack_target(state, &unit1, &unit2)
        || !should_attack(state, &unit1, &unit2)
    {
        return false;
    }

    let mut data = state.order_data(unit1_id);
    data.fire_on = unit2.grid;
    state.set_order_data(unit1_id, data);
    state.set_order(unit1_id, UnitOrder::Fire, UnitOrderState::Init);
    // `UnitsManager_ReactionsToEnemy` (`units_manager.cpp:4736-4739`): the own
    // off-screen reaction fire is voiced with `V_M250` on the client.
    state.reaction_fire_reports.push(unit1_id);
    true
}

/// `UnitsManager_IsReactionPending` (`units_manager.cpp:4749`): whether there is
/// a unit in the list ready to react to `unit`.
pub(crate) fn is_reaction_pending(state: &mut GameState, owner: TeamId, unit_id: UnitId) -> bool {
    let candidates = state
        .delayed_attack_targets
        .get(owner.0 as usize)
        .cloned()
        .unwrap_or_default();

    for candidate in candidates {
        if check_reaction(state, candidate, unit_id) {
            return true;
        }
    }

    false
}

/// `UnitsManager_IsTeamReactionPending` (`units_manager.cpp:4608`).
pub(crate) fn is_team_reaction_pending(
    state: &mut GameState,
    team: TeamId,
    unit_id: UnitId,
    kind: UnitListKind,
) -> bool {
    let ids = state.unit_list(kind).to_vec();
    for id in ids {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team && check_reaction(state, id, unit_id) {
            return true;
        }
    }
    false
}

/// `UnitsManager_CheckDelayedReactions(team)` (`units_manager.cpp:4888`).
pub(crate) fn check_delayed_reactions(state: &mut GameState, team: TeamId) -> bool {
    // C++ (`units_manager.cpp:4891`): reaction fire only for teams with
    // `team_type != TEAM_TYPE_NONE`. `PLAYER_TEAM_ALIEN` has type `NONE`, but in
    // max_core the slot is marked `Computer`, so we check the index explicitly:
    // alien units must not receive reaction orders.
    if team.0 as usize >= PLAYER_TEAM_COUNT {
        return false;
    }

    let team_type = state.teams[team.0 as usize].team_type;
    if team_type == TeamKind::None || team_type == TeamKind::Eliminated {
        return false;
    }

    if let Some(unit1_id) = state.units_active[team.0 as usize] {
        let Some(unit1) = state.unit(unit1_id).cloned() else {
            return false;
        };
        let Some(unit2_id) = unit1.enemy_unit else {
            return false;
        };
        let Some(unit2) = state.unit(unit2_id).cloned() else {
            return false;
        };

        // Live target gate (owner defect 2026-12-07 b/1). This is the last live defence
        // before the shot and the target's flight state is read here, not when the order
        // was issued: an aircraft that took off keeps `MOBILE_AIR_UNIT` and only an AA
        // attacker matches it (`Access_IsValidAttackTarget`, `access.cpp:1968-1993`).
        // C++ (`units_manager.cpp:4895-4921`) fires unconditionally and the shot lands on
        // the cell for no damage (`UnitInfo::Attack`, `unitinfo.cpp:2700-2724`); the
        // pursuit is then dropped one pass later by `AiAttack_EvaluateAttack`
        // (`aiattack.cpp:716-718`). The port drops it here, through the same
        // `enemy_unit = nullptr` branch as `UnitsManager_PursueEnemy`
        // (`units_manager.cpp:3582-3593`).
        if !access::is_valid_attack_target(state, &unit1, &unit2) {
            state.units_active[team.0 as usize] = None;

            if let Some(mut unit) = state.unit(unit1_id).cloned() {
                unit.enemy_unit = None;
                state.write_unit(unit1_id, unit);
            }

            state.set_order(unit1_id, UnitOrder::Await, UnitOrderState::ClearPath);
            crate::unit_order::schedule_delayed_tasks(state, unit1_id, false);

            return false;
        }

        let position = access::get_attack_position(state, &unit1, &unit2);

        let mut data = state.order_data(unit1_id);
        data.fire_on = position;
        state.set_order_data(unit1_id, data);

        if state.teams[unit1.team.0 as usize].team_type == TeamKind::Computer
            && unit1.base_values.get_attribute(ATTRIB_MOVE_AND_FIRE) != 0
            && unit1.shots == 1
        {
            state.set_order(unit1_id, UnitOrder::Await, UnitOrderState::ExecutingOrder);
            if let Some(mut unit) = state.unit(unit1_id).cloned() {
                unit.enemy_unit = None;
                state.write_unit(unit1_id, unit);
            }
        }

        state.set_order(unit1_id, UnitOrder::Fire, UnitOrderState::Init);
        // `units_manager.cpp:4913-4915`: the delayed reaction is voiced the same way.
        state.reaction_fire_reports.push(unit1_id);
        return true;
    }

    for other in 0..PLAYER_TEAM_COUNT {
        let other_team = TeamId(other as u8);
        if team == other_team {
            continue;
        }

        let targets = state.delayed_attack_targets[other].clone();
        for target in &targets {
            let visible = state
                .unit(*target)
                .map(|unit| unit.is_visible_to_team(team))
                .unwrap_or(false);
            if visible && is_reaction_pending(state, team, *target) {
                return true;
            }
        }

        for target in &targets {
            let visible = state
                .unit(*target)
                .map(|unit| unit.is_visible_to_team(team))
                .unwrap_or(false);
            if !visible {
                continue;
            }

            if is_team_reaction_pending(state, team, *target, UnitListKind::MobileLandSea)
                || is_team_reaction_pending(state, team, *target, UnitListKind::MobileAir)
                || is_team_reaction_pending(state, team, *target, UnitListKind::Stationary)
            {
                return true;
            }
        }
    }

    false
}

/// `UnitsManager_IsAttackScheduled` (`units_manager.cpp:4822`).
pub(crate) fn is_attack_scheduled(state: &GameState) -> bool {
    for kind in [
        UnitListKind::MobileAir,
        UnitListKind::MobileLandSea,
        UnitListKind::Stationary,
    ] {
        for id in state.unit_list(kind) {
            if let Some(unit) = state.unit(*id) {
                if unit.orders == UnitOrder::Fire {
                    return true;
                }
            }
        }
    }
    false
}

/// `UnitsManager_AssessAttacks` (`units_manager.cpp:4490`) — the local part
/// without network synchronization of delayed reactions.
pub(crate) fn assess_attacks(state: &mut GameState) -> bool {
    if state.disable_fire {
        return false;
    }

    let mut are_attacks_delayed = false;

    for team in 0..TEAM_SLOTS {
        let has_pending =
            !state.delayed_attack_targets[team].is_empty() || state.units_active[team].is_some();

        if state.teams[team].team_type == TeamKind::Eliminated {
            continue;
        }

        if has_pending {
            are_attacks_delayed = true;
        }
    }

    if !are_attacks_delayed {
        state.delayed_reactions_pending = false;
        return false;
    }

    // C++ iterates teams starting from `UnitsManager_DelayedReactionsTeam` and
    // returns `true` on the first triggered reaction; otherwise it clears the state.
    let start = state.delayed_reactions_team.0;
    let mut team = start;

    loop {
        let triggered = check_delayed_reactions(state, TeamId(team));
        team = (team + 1) % crate::game::PLAYER_TEAM_MAX;
        state.delayed_reactions_team = TeamId(team);

        if triggered {
            return true;
        }

        if team == start {
            break;
        }
    }

    state.clear_delayed_reactions();
    is_attack_scheduled(state)
}
