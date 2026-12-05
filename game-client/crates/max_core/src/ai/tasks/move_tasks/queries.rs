//! Move result constants and usability query.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskAssistMove::IsUnitUsable` — a transport unit of the team.
pub(crate) fn assist_move_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team
        && info.hits > 0
        && matches!(
            info.unit_type,
            UnitType::SeaTransport | UnitType::AirTransport | UnitType::ArmouredPersonnelCarrier
        )
        && info.orders != UnitOrder::Idle
}

/// Result code for external observers (tests).
pub const MOVE_RESULTS: [i8; 4] = [
    TASKMOVE_RESULT_SUCCESS,
    TASKMOVE_RESULT_ALREADY_IN_RANGE,
    TASKMOVE_RESULT_BLOCKED,
    TASKMOVE_RESULT_CANCELLED,
];
