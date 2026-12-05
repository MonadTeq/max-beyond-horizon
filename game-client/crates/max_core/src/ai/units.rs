//! Unit spotting, mines, danger estimates and reaction state (`ai.cpp`).
//! Split from `ai` under HR-2.2; behaviour-neutral.

use super::*;

/// The radar-ping filter of `UnitInfo::RadarPing` (`unitinfo.cpp:3711-3717`).
///
/// C++:
///
/// ```text
/// if (orders != ORDER_BUILD && orders != ORDER_CLEAR &&
///     (!(flags & STATIONARY) || unit_type == LANDMINE || unit_type == SEAMINE) &&
///     (flags & SELECTABLE)) { PlaySfx(RADRPING); GameManager_NotifyEvent(this, 0); }
/// ```
///
/// `SpotByTeam` called it for **every** newly spotted unit of the player's team.
/// Effects (`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD`, `RKTSMOKE`,
/// `TRPBUBLE`, rubble) carry `STATIONARY` and no `SELECTABLE` in `SC_UNITS`
/// ([`crate::classification::EFFECT_UNIT_TYPES`] — effects are non-units), so the
/// oracle never showed the "enemy in radar range" message for them.
pub(crate) fn radar_ping_reports(unit: &UnitInfo) -> bool {
    unit.orders != UnitOrder::Build
        && unit.orders != UnitOrder::Clear
        && (unit.flags & STATIONARY == 0
            || matches!(unit.unit_type, UnitType::LandMine | UnitType::SeaMine))
        && unit.flags & SELECTABLE != 0
}

/// `Ai_IsDangerousLocation` (`ai.cpp:190`).
pub(crate) fn ai_is_dangerous_location(
    world: &GameState,
    unit: &UnitInfo,
    destination: Point,
    caution_level: CautionLevel,
) -> bool {
    if world.teams[unit.team.0 as usize].team_type != TeamKind::Computer
        || caution_level == CautionLevel::None
    {
        return false;
    }

    let mut unit_hits = i32::from(unit.hits);

    if caution_level == CautionLevel::AvoidAllDamage {
        unit_hits = 1;
    }

    strategy::get_damage_potential(world, unit.team, unit, destination, caution_level) >= unit_hits
}

/// `Ai_UpdateTerrainDistanceField` (`ai.cpp:215`) — in max_core
/// `TerrainDistanceField` is not set up (P5 — only `pathfinding::TerrainDistanceField`
/// within path search), so the second half is ported: accounting for military strength.
#[allow(dead_code)] // Oracle trace: partial C++ port kept for the future full port.
pub(crate) fn ai_update_terrain_distance_field(world: &mut GameState, unit: UnitId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    // `PLAYER_TEAM_ALIEN` has no `AiPlayer` (C++ `team_type == TEAM_TYPE_NONE`).
    if info.team.0 as usize >= PLAYER_TEAM_COUNT {
        return;
    }

    if world.teams[info.team.0 as usize].team_type == TeamKind::Computer
        && info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_AMMO)
            > 0
    {
        let team = info.team;
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.add_military_unit(world, unit);

        world.ai.players[team.0 as usize] = player;
    }
}

/// `Ai_DetermineCautionLevel` (`ai.cpp:279`).
pub(crate) fn ai_determine_caution_level(world: &GameState, unit: UnitId) -> CautionLevel {
    let Some(info) = world.unit(unit) else {
        return CautionLevel::AvoidNextTurnsFire;
    };

    if info.ai_state_bits & crate::enums::AI_STATE_NO_RETREAT != 0 {
        return CautionLevel::None;
    }

    if let Some(task_id) = world.ai.task_manager.unit_task(unit) {
        if let Some(task) = world.ai.task_manager.task(task_id) {
            return task.get_caution_level(world, info);
        }
    }

    CautionLevel::AvoidNextTurnsFire
}

/// `Ai_RemoveUnit` (`ai.cpp:295`).
pub(crate) fn ai_remove_unit(world: &mut GameState, unit: UnitId) {
    for team in 0..PLAYER_TEAM_COUNT {
        world.ai.players[team].remove_unit(unit);
    }

    world.with_task_manager(|task_manager, world| {
        task_manager.remove_destroyed_unit(world, unit);
    });
}

/// `Ai_UnitSpotted` (`ai.cpp:347`).
pub(crate) fn ai_unit_spotted(world: &mut GameState, unit: UnitId, team: TeamId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    let is_computer = (team.0 as usize) < PLAYER_TEAM_COUNT
        && world.teams[team.0 as usize].team_type == TeamKind::Computer;

    if is_computer && info.flags & crate::enums::unit_flags::SELECTABLE != 0 {
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.unit_spotted(world, unit);

        world.ai.players[team.0 as usize] = player;
    }

    world.with_task_manager(|task_manager, world| {
        task_manager.add_spotted_unit(world, unit);
    });
}

/// `Ai_UnitHidden` (`ai.cpp:355`).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_unit_hidden(world: &mut GameState, unit: UnitId, team: TeamId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    let is_computer = (team.0 as usize) < PLAYER_TEAM_COUNT
        && world.teams[team.0 as usize].team_type == TeamKind::Computer;

    if is_computer && info.flags & crate::enums::unit_flags::SELECTABLE != 0 {
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.unit_hidden(world, unit);

        world.ai.players[team.0 as usize] = player;
    }
}

/// `Ai_CheckMines` (`ai.cpp:365`) — the minelayer reports mines to teams.
pub(crate) fn ai_check_mines(world: &mut GameState, unit: UnitId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    for team in 0..PLAYER_TEAM_COUNT {
        let team_id = TeamId(team as u8);

        if info.team != team_id
            && world.teams[team].team_type == TeamKind::Computer
            && info.is_visible_to_team(team_id)
        {
            let mut player = std::mem::replace(&mut world.ai.players[team], AiPlayer::new(team_id));

            player.find_mines(world, unit);

            world.ai.players[team] = player;
        }
    }
}

/// `Ai_AreThereActiveCombatEffects` (`ai.cpp:374`).
pub(crate) fn ai_are_there_active_combat_effects(world: &GameState) -> bool {
    !world.unit_list(UnitListKind::Particle).is_empty()
        || !world.pending_attacks.is_empty()
        || world.combat_effects_active
}

/// `Ai_AreThereMovingUnits` (`ai.cpp:387`).
pub(crate) fn ai_are_there_moving_units(world: &GameState) -> bool {
    for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.orders == UnitOrder::Move
                && matches!(
                    unit.state,
                    crate::enums::UnitOrderState::InProgress
                        | crate::enums::UnitOrderState::InTransition
                )
            {
                return true;
            }
        }
    }

    false
}

/// `Ai_CheckReactions` (`ai.cpp:407`).
pub(crate) fn ai_check_reactions(world: &mut GameState) {
    world.ai_check_reactions();
}

/// `Ai_GetReactionState`.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_get_reaction_state(world: &GameState) -> AiReactionState {
    world.ai.reaction_state
}

/// `Ai_SetReactionState`.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_set_reaction_state(world: &mut GameState, state: AiReactionState) {
    world.ai.reaction_state = state;
}

/// `TaskManager_NeedToReserveRawMaterials` (`ai.cpp:434`).
pub(crate) fn task_manager_need_to_reserve_raw_materials(world: &GameState, team: TeamId) -> bool {
    tasks::create::need_to_reserve_raw_materials(world, team)
}
