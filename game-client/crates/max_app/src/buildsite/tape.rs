//! `UnitInfo::PositionInTape` sprite shift — split from `buildsite` under HR-2.2;
//! behaviour-neutral.
//!
//! While the builder stands inside the construction tape its **sprite** (not its
//! grid) slides into the tape centre: `unitinfo.cpp:4414` (`PositionInTape`) plus
//! `OffsetDrawZones`. The full oracle trace is on [`tape_center_offset`].

use super::*;

/// Builder sprite shift relative to the center of its cell — a port of
/// `UnitInfo::PositionInTape` (`unitinfo.cpp:4414`) + `OffsetDrawZones`.
///
/// * `AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_{INIT,ENTER}` — `8 px` per tick
///   (`moved` 0..4, like the C++ counter), **by the current hull angle**
///   (`DIRECTION_OFFSETS[angle]`): C++ first turns the builder toward the tape
///   (`Paths_UpdateAngle`), so the sprite slides where it faces;
/// * `ORDER_BUILD`/`BUILD_IN_PROGRESS` after the orders are restored —
///   the full `32 px` to the tape center (the working pose is already in the center);
/// * `ORDER_BUILD`/`UNIT_READY` (the building is finished, the builder **waits for a player
///   order**) — the same `32 px`: C++ does not move `x`/`y` when the order changes, so
///   the constructor stays in the site center until it is sent (`TAPE_
///   POSITIONING_DEINIT` — the first shift);
/// * `AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_DEINIT` — the builder is still in
///   the tape center (`32 px` of entry), `TAPE_POSITIONING_LEAVE` — the same `32 px`
///   plus `8 px × moved` toward `move_to` (`move_to_grid_*`): this is how C++
///   moves off the site before `ActivateEngineer`;
/// * the other states (completion, `CancelBuilding`, after leaving) — `0`:
///   the sprite in the center of its cell, like `UnitInfo::Redraw`.
///
/// The entry direction is the angle to the tape center (for 2×2 it is one of the four
/// diagonals), so the shift is computed from the site geometry rather than from
/// the current hull angle: the angle could have been turned to the working pose
/// (`Paths_UpdateAngle(this, (angle + 1) & 0x07)`). The builder's grid does not
/// change on entry.
pub fn tape_center_offset(state: StateRef<'_>, unit: &UnitInfo) -> (i32, i32) {
    // Both the constructor (site positioning) and the bulldozer (clearing
    // positioning, `UnitsManager_StartClearing`/`PositionInTape`) slide their
    // sprite into the middle of the 2×2 tape.
    let is_constructor = unit.unit_type == UnitType::Constructor && unit.is_mobile();
    let is_bulldozer = unit.unit_type == UnitType::Bulldozer;

    if !is_constructor && !is_bulldozer {
        return (0, 0);
    }

    // The site tape is the one whose parent is this unit
    // (`DeployConstructionSiteUtilities`: `tape->SetParent(this)`;
    // `UnitsManager_StartClearing`: `tape_unit->SetParent(unit)`).
    let tape = state
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.unit(id))
        .find(|candidate| {
            candidate.parent_unit == Some(unit.id)
                && matches!(
                    candidate.unit_type,
                    UnitType::LargeTape | UnitType::SmallTape
                )
                // `Access_GetConstructionUtility(team, grid_x, grid_y)`: the tape is
                // looked up on the **builder's** cell. A stale tape of the same
                // builder (a completed site whose utilities were not cleaned) may
                // belong to another footprint; taking it would bind the builder's
                // sprite to the wrong site.
                && production::site_covers(candidate.unit_type, candidate.grid, unit.grid)
        });

    // Entry: the builder is in one of the four cells of the 2×2, the tape center is 32 px
    // toward its center on each axis.
    //
    // The clearing drive-off is the one positioning step without a tape: C++
    // `UnitInfo::SpawnNewUnit` (BULLDOZR) removes the utilities before
    // `AWAIT_TAPE_POSITIONING`/`DEINIT` (`unitinfo.cpp:3464/3475-3480`). A clear
    // starts with the bulldozer on the rubble's anchor cell
    // (`TaskRemoveRubble::Execute`, `taskremoverubble.cpp:102`), i.e. the tape's NW
    // corner — entry `(1, 1)`.
    let (enter_x, enter_y) = match tape {
        Some(tape) => {
            if tape.unit_type == UnitType::LargeTape {
                (
                    if unit.grid.x == tape.grid.x { 1 } else { -1 },
                    if unit.grid.y == tape.grid.y { 1 } else { -1 },
                )
            } else {
                (0, 0)
            }
        }
        None => {
            let clearing_drive_off = is_bulldozer
                && unit.orders == UnitOrder::AwaitTapePositioning
                && unit.state == UnitOrderState::TapePositioningLeave
                && state.order_data(unit.id).move_to == unit.grid;

            if clearing_drive_off {
                (1, 1)
            } else {
                return (0, 0);
            }
        }
    };

    let (enter_px_x, enter_px_y) = (enter_x * TAPE_CENTER_PIXELS, enter_y * TAPE_CENTER_PIXELS);

    match (unit.orders, unit.state) {
        (
            UnitOrder::AwaitTapePositioning,
            UnitOrderState::TapePositioningInit | UnitOrderState::TapePositioningEnter,
        ) => {
            let steps = i32::from(unit.moved.min(TAPE_STEPS));
            let direction = DIRECTION_OFFSETS[usize::from(unit.angle & 0x07)];

            (
                i32::from(direction.x) * TAPE_STEP_PIXELS * steps,
                i32::from(direction.y) * TAPE_STEP_PIXELS * steps,
            )
        }
        (UnitOrder::AwaitTapePositioning, UnitOrderState::TapePositioningDeinit) => {
            (enter_px_x, enter_px_y)
        }
        (UnitOrder::AwaitTapePositioning, UnitOrderState::TapePositioningLeave) => {
            let move_to = state.order_data(unit.id).move_to;
            // A cancelled build (`CancelBuilding`, `unitinfo.cpp:4280-4286`) and the
            // bulldozer's clearing drive-off (`SpawnNewUnit`, `:3475-3480`): C++
            // sets `move_to_grid` to the unit's own cell while its pixel is in
            // the tape center, so the drive-back is the diagonal **opposite** of
            // the entry. The port keeps no pixel; the entry gives the direction.
            let (direction_x, direction_y) =
                if move_to == unit.grid && (enter_x != 0 || enter_y != 0) {
                    (-enter_x, -enter_y)
                } else {
                    // C++ `GetTargetUnitAngle` measures from the **pixel** `x/y`,
                    // which is the tape centre while the builder slides out
                    // (`unitinfo.cpp:4147`/`:4473-4481`): the direction is toward
                    // `move_to` from the tape anchor, not from the builder's own
                    // corner cell.
                    let origin = match tape {
                        Some(tape) if tape.unit_type == UnitType::LargeTape => tape.grid,
                        _ => unit.grid,
                    };
                    let angle = leave_angle(origin, move_to);
                    let direction = DIRECTION_OFFSETS[usize::from(angle & 0x07)];

                    (i32::from(direction.x), i32::from(direction.y))
                };
            let steps = i32::from(unit.moved.min(TAPE_STEPS));

            (
                enter_px_x + direction_x * TAPE_STEP_PIXELS * steps,
                enter_px_y + direction_y * TAPE_STEP_PIXELS * steps,
            )
        }
        (UnitOrder::Build, UnitOrderState::BuildInProgress) => (enter_px_x, enter_px_y),
        // `UnitsManager_ProcessOrderClear`/`START_CLEARING` restores the clearing
        // order after the drive-in (`units_manager.cpp:4118-4122`): the bulldozer
        // works in the middle of the 2×2 rubble.
        (UnitOrder::Clear, UnitOrderState::InProgress) => (enter_px_x, enter_px_y),
        // Completion: C++ `SpawnNewUnit` (`unitinfo.cpp:3440-3592`) switches
        // the builder to `ORDER_BUILD`/`ORDER_STATE_UNIT_READY`, but its pixel
        // (`x`/`y`) stays where `PositionInTape` brought it — in the center of
        // the tape. The shift is not removed until the player's order: the first reset happens
        // only in `TAPE_POSITIONING_DEINIT`/`LEAVE`. Previously there was `0` here, and
        // the sprite was "pushed" into the site corner right after completion.
        (UnitOrder::Build, UnitOrderState::UnitReady) => (enter_px_x, enter_px_y),
        // The player's click on the cell: C++ sets `ORDER_ACTIVATE`/
        // `ORDER_STATE_IN_TRANSITION`, but the builder pixel is still in the tape center.
        (UnitOrder::Activate, UnitOrderState::InTransition) => (enter_px_x, enter_px_y),
        _ => (0, 0),
    }
}

/// `GetTargetUnitAngle` for leaving (`state != TAPE_POSITIONING_ENTER`) —
/// the sign of the difference to `move_to` on each axis from `origin` (the cell
/// the comparison is measured against); the diagonals are encoded by the angles
/// `NE/SE/SW/NW` exactly as in C++.
fn leave_angle(grid: Point, move_to: Point) -> u8 {
    let target_x = i32::from(move_to.x);
    let target_y = i32::from(move_to.y);

    if target_x > i32::from(grid.x) {
        if target_y > i32::from(grid.y) {
            3
        } else {
            1
        }
    } else if target_y > i32::from(grid.y) {
        5
    } else {
        7
    }
}
