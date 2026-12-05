//! Readiness, unit-list and caution-level queries of the task layer (`task.cpp`).
//! Split from `task` under HR-2.2; behaviour-neutral.

use super::*;

/// `Task::GetCautionLevel` (`task.cpp:583`).
pub(crate) fn default_caution_level(world: &GameState, unit: &UnitInfo) -> CautionLevel {
    let opponent = world.ai.settings.opponent;

    if unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE)
        != 0
        && opponent >= Opponent::Average as u8
    {
        if unit.shots > 0 {
            CautionLevel::AvoidReactionFire
        } else {
            CautionLevel::AvoidAllDamage
        }
    } else if unit.ammo != 0 {
        CautionLevel::AvoidNextTurnsFire
    } else {
        CautionLevel::AvoidAllDamage
    }
}

// ---------------------------------------------------------------------------
// Free `Task_*` functions (`task.cpp`)
// ---------------------------------------------------------------------------

/// `Task_GetUnitList` — the unit list by type flags (`task.cpp:535`).
pub fn task_unit_list_kind(unit_type: UnitType) -> crate::unit::UnitListKind {
    let flags = crate::access::unit_type_flags(unit_type);

    if !unit_type.is_mobile() {
        if flags & unit_flags::GROUND_COVER != 0 {
            crate::unit::UnitListKind::GroundCover
        } else {
            crate::unit::UnitListKind::Stationary
        }
    } else if unit_type.is_air() {
        crate::unit::UnitListKind::MobileAir
    } else {
        crate::unit::UnitListKind::MobileLandSea
    }
}

/// `Task_GetReadyUnitsCount` (`task.cpp:557`).
pub(crate) fn task_get_ready_units_count(
    world: &GameState,
    team: TeamId,
    unit_type: UnitType,
) -> i32 {
    let mut count = 0;

    for id in world.unit_list(task_unit_list_kind(unit_type)) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if unit.team == team
            && unit.unit_type == unit_type
            && unit.state != UnitOrderState::BuildingReady
        {
            count += 1;
        }
    }

    count
}

/// `Task_IsReadyToTakeOrders` (`task.cpp:105`).
pub(crate) fn task_is_ready_to_take_orders(world: &GameState, unit_id: UnitId) -> bool {
    let Some(unit) = world.unit(unit_id) else {
        return false;
    };

    if unit.hits == 0 || world.play_mode == crate::enums::PlayMode::Unknown {
        return false;
    }

    let accepts_order = unit.orders == UnitOrder::Await
        || unit.orders == UnitOrder::Sentry
        || (unit.orders == UnitOrder::Move && unit.state == UnitOrderState::ExecutingOrder)
        || (unit.orders == UnitOrder::MoveToUnit && unit.state == UnitOrderState::ExecutingOrder);

    if !accepts_order {
        return false;
    }

    // `Access_GetActiveLoader(unit) == nullptr` — the unit is not loaded into a transport.
    // Only air transports hold `ORDER_LOAD`.
    for id in world.unit_list(crate::unit::UnitListKind::MobileAir) {
        let Some(loader) = world.unit(*id) else {
            continue;
        };
        if loader.orders == UnitOrder::Load && loader.parent_unit == Some(unit_id) {
            return false;
        }
    }

    true
}

/// `Task_IsAdjacent` (`task.cpp:311`) — adjacency considering the 2×2 footprint.
pub fn task_is_adjacent(unit: &UnitInfo, grid_x: i16, grid_y: i16) -> bool {
    let unit_size: i16 = if unit.is_quad() { 2 } else { 1 };

    unit.grid.x - 1 <= grid_x
        && unit.grid.x + unit_size >= grid_x
        && unit.grid.y - 1 <= grid_y
        && unit.grid.y + unit_size >= grid_y
}

/// `Task_IsRepairDue` (`task.cpp:325`).
pub fn task_is_repair_due(unit: &UnitInfo, is_lead_unit: bool) -> bool {
    let base_hits = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_HITS);

    i32::from(unit.hits) < base_hits / 4 || (is_lead_unit && i32::from(unit.hits) < base_hits / 2)
}

/// `Task_EstimateTurnsTillMissionEnd` (`task.cpp:350`).
///
/// Victory mode (`victory_type`/`victory_limit`, state-model §3.1) — a game
/// setting that comes from the setup layer in max_core (P7, DESIGN risk 20):
/// here the C++ default limit is used (1000 turns minus the current turn).
/// The Score mode formula (by greenhouses) repeats C++ and is called when
/// `victory_type == Score` becomes part of `GameState`.
pub(crate) fn task_estimate_turns_till_mission_end(world: &GameState) -> i32 {
    const VICTORY_LIMIT_DEFAULT: i32 = 1000;

    let mut remaining_turns = VICTORY_LIMIT_DEFAULT;
    let mut score_turns = VICTORY_LIMIT_DEFAULT;

    for team in 0..PLAYER_TEAM_COUNT {
        if world.teams[team].team_type == TeamKind::None {
            continue;
        }

        let mut count = 0;
        for id in world.unit_list(crate::unit::UnitListKind::Stationary) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team == TeamId(team as u8)
                && unit.unit_type == UnitType::EcoSphere
                && unit.orders == UnitOrder::PowerOn
            {
                count += 1;
            }
        }

        if count > 0 {
            let points = i32::try_from(world.teams[team].team_points).unwrap_or(i32::MAX);
            let turns = (VICTORY_LIMIT_DEFAULT - points) / count;

            if turns < score_turns {
                score_turns = turns;
            }
        }
    }

    // Duration mode (`victory_type != SCORE` by default in C++).
    remaining_turns -= world.turn_counter;
    if remaining_turns <= 0 {
        remaining_turns = 1;
    }

    let _ = score_turns;
    remaining_turns
}

/// `AIPlayer::IsEnemyTeam` (`aiplayer.cpp:2208`).
pub(crate) fn is_enemy_team(world: &GameState, team: TeamId) -> bool {
    let kind = world.teams[team.0 as usize].team_type;

    kind != TeamKind::None && kind != TeamKind::Eliminated
}
