//! Saboteur stealth actions and attack range.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Stealth actions (saboteur)
// ---------------------------------------------------------------------------

/// `UnitsManager_GetStealthChancePercentage` (`units_manager.cpp:1354`).
///
/// `pub(crate)` only: the argument type is the crate-private `GameState`. The UI
/// reads the value through [`StateRef::stealth_chance_percentage`]
/// (`GameManager_IsValidStealTarget`/`IsValidDisableTarget`,
/// `game_manager.cpp:6125-6142`, pass it to
/// `Cursor_DrawStealthActionChanceCursor`).
///
/// [`StateRef::stealth_chance_percentage`]: crate::universe::StateRef::stealth_chance_percentage
pub(crate) fn get_stealth_chance_percentage(
    state: &GameState,
    unit: &UnitInfo,
    target: &UnitInfo,
    order: UnitOrder,
) -> i32 {
    let unit_turns = state
        .team_units
        .get(target.team.0 as usize)
        .map(|values| {
            values
                .current_unit_values(target.unit_type as u16)
                .get_attribute(ATTRIB_TURNS)
        })
        .unwrap_or(0);

    if unit_turns == 0 {
        // C++ divides by `turns` (risk 15): zero turns are unreachable for game
        // types; the branch guards against division by 0.
        return 90;
    }

    // `unit1->GetExperience()` in the oracle — the **derived** rank, not the raw
    // counter (`units_manager.cpp:1354-1368`). The capture quarter and the `90`
    // cap below are unchanged.
    let mut chance = (unit.rank() * 12 * 8 + 640) / unit_turns;

    if order == UnitOrder::AwaitStealUnit {
        chance /= 4;
    }

    chance.min(90)
}

/// `Task_IsAdjacent` (see `access::is_adjacent_to_grid`).
pub(crate) fn is_adjacent(unit: &UnitInfo, target: &UnitInfo) -> bool {
    access::is_adjacent_to_grid(unit, target.grid)
}

/// `UnitsManager_IsValidStealthTarget` (`units_manager.cpp:1370`).
pub(crate) fn is_valid_stealth_target(
    state: &GameState,
    unit: &UnitInfo,
    target: &UnitInfo,
    order: UnitOrder,
) -> bool {
    let target_order = target.orders;

    if target.team == unit.team
        || target.hits == 0
        || target.flags & crate::enums::unit_flags::ELECTRONIC_UNIT == 0
        || (target.is_air() && target.flags & HOVERING != 0)
        || target_order == UnitOrder::Idle
        || (target_order == UnitOrder::AwaitScaling && target.prior_orders == UnitOrder::Idle)
        || target_order == UnitOrder::Transform
        || target_order == UnitOrder::Fire
        || target_order == UnitOrder::Explode
        || target.state == UnitOrderState::Destroy
        || !is_adjacent(unit, target)
        || !access::is_valid_attack_target(state, unit, target)
    {
        return false;
    }

    if order == UnitOrder::AwaitStealUnit {
        target.is_mobile()
            && !((target.unit_type == UnitType::ArmouredPersonnelCarrier
                || target.unit_type == UnitType::SeaTransport
                || target.unit_type == UnitType::AirTransport)
                && target.storage != 0)
    } else {
        target_order != UnitOrder::Disable
    }
}

/// `Randomizer_Generate(101)` for `stealth_dice_roll` (`aiattack.cpp:421`).
///
/// Used by the AI layer (P6) and tests; the attack itself does not consume RNG.
#[cfg(test)]
pub(crate) fn roll_stealth_dice(state: &mut GameState) -> u8 {
    state.rng.generate_i64(101) as u8
}

/// `UnitsManager_AttemptStealthAction` (`units_manager.cpp:4254`).
///
/// Returns `true` if the action succeeded. `unit` is the saboteur (its
/// `parent_unit` is the target). The result (capture/disable) is applied by the caller
/// layer ([`capture_unit`]/[`disable_unit`]), as in `UnitsManager_ProcessOrder`.
pub(crate) fn attempt_stealth_action(state: &mut GameState, unit: &mut UnitInfo) -> bool {
    let Some(parent_id) = unit.parent_unit else {
        return false;
    };
    let Some(parent) = state.unit(parent_id).cloned() else {
        return false;
    };

    let stealth_chance = get_stealth_chance_percentage(state, unit, &parent, unit.orders);

    if !is_valid_stealth_target(state, unit, &parent, unit.orders) {
        return false;
    }

    if !state.real_time {
        unit.shots = unit.shots.wrapping_sub(1);
    }

    if i32::from(unit.stealth_dice_roll) <= stealth_chance {
        if parent.orders != UnitOrder::Disable {
            unit.experience = unit.experience.wrapping_add(1);
        }
        true
    } else if parent.orders == UnitOrder::Disable {
        // `units_manager.cpp:4287-4299`: the target is already disabled — only the
        // saboteur's client draws the refusal, and it has no voice.
        state
            .sabotage_failures
            .push(crate::game::SabotageFailureReport {
                attacker: unit.team,
                team: parent.team,
                unit_type: parent.unit_type,
                captured: unit.orders == UnitOrder::AwaitStealUnit,
                already_disabled: true,
            });
        false
    } else {
        // Failure: the saboteur is revealed, the target/its team sees it.
        unit.spot_by_team(parent.team);
        unit.set_visible_to_team(parent.team, true);
        state.add_to_delayed_reaction_list(unit.id);

        // `units_manager.cpp:4301-4332`: the victim's client is notified through
        // `GameManager_NotifyEvent` (event 4/5) and the saboteur's client draws the
        // refusal; both sides are voiced (`V_M012` / `V_M007`).
        state
            .sabotage_failures
            .push(crate::game::SabotageFailureReport {
                attacker: unit.team,
                team: parent.team,
                unit_type: parent.unit_type,
                captured: unit.orders == UnitOrder::AwaitStealUnit,
                already_disabled: false,
            });
        false
    }
}

/// `UnitsManager_CaptureUnit` (`units_manager.cpp:4339`): the target comes under
/// the saboteur's team control.
pub(crate) fn capture_unit(state: &mut GameState, unit_id: UnitId, parent_id: UnitId) {
    let (new_team, parent_order, target) = match (state.unit(unit_id), state.unit(parent_id)) {
        (Some(unit), Some(parent)) => (unit.team, parent.orders, (parent.team, parent.unit_type)),
        _ => return,
    };

    // `GameManager_NotifyEvent(parent, 2)` on the attacker's client / the
    // «Enemy unit captured.» message + `V_M239` on the victim's
    // (`units_manager.cpp:4344-4350`, `game_manager.cpp:3489-3494`). The report
    // leaves the simulation as a facade event, never as state; the captured unit is
    // `parent_id` (the saboteur `unit_id` only supplies the new team).
    state.sabotage_reports.push(crate::game::SabotageReport {
        attacker: new_team,
        team: target.0,
        unit_type: target.1,
        captured: true,
        turns: 0,
    });

    // `if (parent->GetOrder() == ORDER_BUILD || ORDER_CLEAR) { … CancelBuilding }`.
    if parent_order == UnitOrder::Build || parent_order == UnitOrder::Clear {
        if let Some(mut parent) = state.unit(parent_id).cloned() {
            unit_order::cancel_building(&mut parent);
            state.write_unit(parent_id, parent);
        }
    }

    change_team(state, parent_id, new_team);

    spot_unit(state, parent_id, new_team);
}

/// `UnitInfo::ChangeTeam` (`unitinfo.cpp`) — the simulation part: changing the team
/// while resetting path/target/parent/group and visibility.
pub(crate) fn change_team(state: &mut GameState, target_id: UnitId, target_team: TeamId) {
    let Some(mut unit) = state.unit(target_id).cloned() else {
        return;
    };
    let old_team = unit.team;
    if old_team == target_team {
        return;
    }

    state.remove_path_request(target_id);
    state.remove_delayed_attack_target(old_team, target_id);
    access::clear_unit_group(state, target_id);

    unit.parent_unit = None;
    unit.enemy_unit = None;
    unit_order::stop_move(&mut unit, state.disable_fire);
    unit.path = None;
    unit.set_visible_to_team(old_team, false);
    unit.team = target_team;

    if unit.orders == UnitOrder::Disable {
        unit_order::restore_orders(&mut unit);
        unit.disabled_turns_remaining = 0;
    }

    unit.set_visible_to_team(target_team, true);
    unit.spot_by_team(target_team);
    state.write_unit(target_id, unit);
}

/// `UnitsManager_DisableUnit` (`units_manager.cpp:4395`): the target is disabled for
/// `service_disable_turns` turns; path/order are reset.
pub(crate) fn disable_unit(state: &mut GameState, unit_id: UnitId, parent_id: UnitId) {
    let Some(infiltrator) = state.unit(unit_id).cloned() else {
        return;
    };
    let Some(parent) = state.unit(parent_id).cloned() else {
        return;
    };

    let turns = access::disable_turns(&infiltrator, &parent);

    // `GameManager_NotifyEvent(parent, 3)` on the attacker's client / the
    // «Enemy unit disabled for %i turns.» message + `V_M244` on the victim's
    // (`units_manager.cpp:4415-4433`, `game_manager.cpp:3496-3501`). The report
    // leaves the simulation as a facade event, never as state.
    state.sabotage_reports.push(crate::game::SabotageReport {
        attacker: infiltrator.team,
        team: parent.team,
        unit_type: parent.unit_type,
        captured: false,
        turns: u8::try_from(turns).unwrap_or(u8::MAX),
    });

    if let Some(mut parent) = state.unit(parent_id).cloned() {
        // `parent->StopMove()`.
        unit_order::stop_move(&mut parent, state.disable_fire);

        match parent.orders {
            UnitOrder::Build | UnitOrder::Clear => {
                unit_order::cancel_building(&mut parent);
            }
            UnitOrder::PowerOn => {
                unit_order::set_new_order_int(
                    &mut parent,
                    UnitOrder::PowerOff,
                    UnitOrderState::ExecutingOrder,
                );
                unit_order::power_down(state, &mut parent);

                if parent.unit_type == UnitType::ResearchCentre {
                    // `UnitInfo::PowerDown` (`unitinfo.cpp:5134`).
                    state.update_research_progress(parent.team, parent.research_topic, -1);
                }
            }
            _ => {}
        }

        parent.path = None;
        unit_order::set_new_order_int(
            &mut parent,
            UnitOrder::Disable,
            UnitOrderState::ExecutingOrder,
        );
        parent.disabled_turns_remaining = turns as u8;
        state.write_unit(parent_id, parent);
    }

    if let Some(unit) = state.unit(unit_id) {
        let team = unit.team;
        spot_unit(state, parent_id, team);
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `UnitInfo::GetAttackRange` wrapper (see [`access::get_attack_range`]).
#[inline]
pub fn get_attack_range(unit: &UnitInfo) -> i32 {
    access::get_attack_range(unit)
}

/// `UnitInfo::InitStealthStatus` (`unitinfo.cpp:2796`) — mines, saboteurs and
/// submarines are invisible to all, the rest are visible only if
/// `GameManager_AllVisible` is enabled; the own team always sees them.
pub fn init_stealth_status(unit: &mut UnitInfo, all_visible: bool) {
    let stealth = matches!(
        unit.unit_type,
        UnitType::LandMine | UnitType::SeaMine | UnitType::Infiltrator | UnitType::Submarine
    );

    for index in 0..TEAM_SLOTS {
        unit.visible_to_team[index] = !stealth && all_visible;
        unit.spotted_by_team[index] = false;
    }

    unit.set_visible_to_team(unit.team, true);
}
