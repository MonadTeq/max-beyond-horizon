//! Unit level, experience, casualty and research-level counters.
//! Split from `victory` under HR-2.2; behaviour-neutral.

use super::*;

/// `HasUnitAboveMarkLevel()` (`scripter.cpp:699`) — the unit version (mark level)
/// is above the given one; **only** the `MobileLandSea` list is checked (as in C++).
pub(crate) fn has_unit_above_mark_level(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    mark_level: i32,
) -> bool {
    for &id in state.unit_list(UnitListKind::MobileLandSea) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == unit_type
            && i32::from(unit.base_values.version) > mark_level
        {
            return true;
        }
    }

    false
}

/// `HasUnitExperience()` (`scripter.cpp:741`): there is a unit of the type with `storage > 0`
/// (for `COMMANDO`/`REGENERATING_UNIT` `storage` is experience).
pub(crate) fn has_unit_experience(state: &GameState, team: TeamId, unit_type: UnitType) -> bool {
    for &id in state.unit_list(relevant_list(unit_type)) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team && unit.unit_type == unit_type && unit.storage > 0 {
            return true;
        }
    }

    false
}

/// `CountCasualties()` (`scripter.cpp:780`).
pub(crate) fn count_casualties(state: &GameState, team: TeamId, unit_type: UnitType) -> u32 {
    state
        .teams
        .get(team.0 as usize)
        .map(|info| info.casualties_for(unit_type as u16))
        .unwrap_or(0)
}

/// `CountDamangedUnits()` (`scripter.cpp:809`) — units with `hits != base hits`.
pub(crate) fn count_damaged_units(state: &GameState, team: TeamId, unit_type: UnitType) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(relevant_list(unit_type)) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == unit_type
            && i32::from(unit.hits) != unit.base_values.get_attribute(ATTRIB_HITS)
        {
            result += 1;
        }
    }

    result
}

/// `CountUnitsAboveAttribLevel()` (`scripter.cpp:850`).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn count_units_above_attrib_level(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    attribute: u8,
    level: i32,
) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(relevant_list(unit_type)) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team == team
            && unit.unit_type == unit_type
            && unit.base_values.get_attribute(attribute) > level
        {
            result += 1;
        }
    }

    result
}

/// `CountUnitsWithReducedAttrib()` (`scripter.cpp:900`): a unit attribute is below
/// the base (`ammo`, `speed`, `shots`/`rounds`, `hits`, `storage`).
pub(crate) fn count_units_with_reduced_attrib(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    attribute: u8,
) -> i32 {
    let mut result = 0i32;

    for &id in state.unit_list(relevant_list(unit_type)) {
        let Some(unit) = state.unit(id) else { continue };
        if unit.team != team || unit.unit_type != unit_type {
            continue;
        }

        let is_qualified = match attribute {
            ATTRIB_AMMO => i32::from(unit.ammo) != unit.base_values.get_attribute(ATTRIB_AMMO),
            ATTRIB_SPEED => i32::from(unit.speed) != unit.base_values.get_attribute(ATTRIB_SPEED),
            ATTRIB_ROUNDS => i32::from(unit.shots) != unit.base_values.get_attribute(ATTRIB_ROUNDS),
            ATTRIB_HITS => i32::from(unit.hits) != unit.base_values.get_attribute(ATTRIB_HITS),
            ATTRIB_STORAGE => {
                i32::from(unit.storage) != unit.base_values.get_attribute(ATTRIB_STORAGE)
            }
            _ => false,
        };

        if is_qualified {
            result += 1;
        }
    }

    result
}

/// `GetResearchLevel()` (`scripter.cpp:976`).
pub(crate) fn get_research_level(state: &GameState, team: TeamId, topic: ResearchTopic) -> u32 {
    state
        .teams
        .get(team.0 as usize)
        .map(|info| info.research_topics[topic as usize].research_level)
        .unwrap_or(0)
}
