//! Which units the site search treats as structures.
//!
//! Oracle: `TaskManageBuildings::MarkMiningAreas`/`MarkBuildingAreas` walk the
//! manager's `units` list (`taskmanagebuildings.cpp:162-259`), while
//! `ClearBuildingAreas` walks the whole `UnitsManager_StationaryUnits` list with
//! no order/state filter (`:308-317`). The port keeps the same two views: the
//! spacing half skips a building that still waits for its builder's exit or sits
//! in a factory hold, the occupancy half marks it.

use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::team::TeamId;
use crate::unit::{UnitId, UnitListKind};

/// The manager units the oracle's marking loops walk: the team's completed
/// stationary buildings plus its water platforms and bridges (the manager receives
/// `AddBuilding` for those). Units still in a factory hold or waiting for their
/// builder to leave the site are not handed over yet and are skipped.
pub(super) fn area_units(world: &GameState, team: TeamId) -> Vec<UnitId> {
    structural_units(world, team, true)
}

/// The units of `TaskManageBuildings::ClearBuildingAreas`
/// (`taskmanagebuildings.cpp:308-317`): the team's whole stationary list, with
/// **no** order/state filter. A building that just completed but still waits for
/// its builder's exit is an obstacle here, exactly as in the oracle; the handed-
/// over filter belongs only to the spacing half ([`area_units`]).
pub(super) fn occupancy_units(world: &GameState, team: TeamId) -> Vec<UnitId> {
    structural_units(world, team, false)
}

/// Shared walk of the team's structural lists.
///
/// `handed_over_only` selects the manager `units` list: a unit in a factory hold
/// or waiting for its builder to leave the site is not handed to the manager yet
/// and is skipped. `ClearBuildingAreas` uses the full stationary list instead.
fn structural_units(world: &GameState, team: TeamId, handed_over_only: bool) -> Vec<UnitId> {
    let mut units = Vec::new();

    for list in [UnitListKind::Stationary, UnitListKind::GroundCover] {
        for id in world.unit_list(list) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.team != team || unit.hits == 0 || !unit.is_complex_member() {
                continue;
            }

            if list == UnitListKind::GroundCover
                && !matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge)
            {
                continue;
            }

            if handed_over_only
                && unit.orders == UnitOrder::Idle
                && matches!(
                    unit.state,
                    UnitOrderState::Store | UnitOrderState::BuildingReady
                )
            {
                continue;
            }

            units.push(*id);
        }
    }

    units
}
