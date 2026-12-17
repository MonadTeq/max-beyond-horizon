//! Tape positioning against a target cell and angles.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// The cell whose pixel the C++ `GetTargetUnitAngle` compares with `move_to`
/// while the builder is leaving a tape.
///
/// C++ keeps the **pixel** `x/y` at the tape centre during `PositionInTape`, so
/// the target direction is measured from the tape centre, not from the
/// centre of the builder's own cell. For a 2×2 tape the centre is the corner
/// between the four cells: comparing the target cell centre with it gives the
/// same sign on each axis as comparing it with the **anchor cell centre**.
/// A 1×1 tape has its centre on the builder's cell, and with no tape (a
/// clearing drive-off, `ReturnToConstructionSite`) the pixel is the builder's
/// cell centre, so in both cases the builder's own cell is the origin.
fn leave_origin_cell(state: &GameState, unit: &UnitInfo) -> Point {
    production::construction_utility(state, unit.team, unit.grid)
        .and_then(|id| state.unit(id))
        .filter(|tape| {
            tape.unit_type == UnitType::LargeTape
                && production::site_covers(tape.unit_type, tape.grid, unit.grid)
        })
        .map(|tape| tape.grid)
        .unwrap_or(unit.grid)
}

/// `UnitInfo::GetTargetUnitAngle` (`unitinfo.cpp:4147`) — the direction in
/// which the builder enters the tape center and leaves it.
///
/// * `TAPE_POSITIONING_ENTER` — by cells: the tape is on the builder's cell
///   (`Access_GetConstructionUtility(team, grid_x, grid_y)`), its `grid` is the 2×2
///   anchor. Comparing `grid_x/grid_y` with the anchor yields exactly one of the four
///   diagonal corners: both axes match — `SE`, only `x` — `NE`, only
///   `y` — `SW`, otherwise `NW`. A 2×2 builder always stands in one of the four
///   tape cells, so normally the angle is always diagonal (45°).
/// * the other states (`LEAVE`) — toward `move_to` (C++
///   `move_to_grid_x/move_to_grid_y`, in the port — `OrderData::move_to`): the sign
///   of the difference on each axis independently. C++ measures it from the
///   **tape-centre pixel** (the builder drove into it, so its cell corner is not
///   the origin any more); [`leave_origin_cell`] is that pixel's cell.
pub(crate) fn get_target_unit_angle(state: &GameState, unit: &UnitInfo, move_to: Point) -> i32 {
    const UNIT_ANGLE_NE: i32 = 1;
    const UNIT_ANGLE_SE: i32 = 3;
    const UNIT_ANGLE_SW: i32 = 5;
    const UNIT_ANGLE_NW: i32 = 7;

    if unit.state == UnitOrderState::TapePositioningEnter {
        // `Access_GetConstructionUtility(team, grid_x, grid_y)`: for a building
        // the tape is registered in the hash in all four 2×2 cells, but its
        // `grid` is the anchor (top-left corner).
        let tape_grid = production::construction_utility(state, unit.team, unit.grid)
            .and_then(|id| state.unit(id))
            .map(|tape| tape.grid)
            .unwrap_or(unit.target_grid);

        if unit.grid.x == tape_grid.x {
            if unit.grid.y == tape_grid.y {
                UNIT_ANGLE_SE
            } else {
                UNIT_ANGLE_NE
            }
        } else if unit.grid.y == tape_grid.y {
            UNIT_ANGLE_SW
        } else {
            UNIT_ANGLE_NW
        }
    } else {
        let origin = leave_origin_cell(state, unit);
        let target_x = i32::from(move_to.x) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
        let target_y = i32::from(move_to.y) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
        let x = i32::from(origin.x) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
        let y = i32::from(origin.y) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;

        if target_x > x {
            if target_y > y {
                UNIT_ANGLE_SE
            } else {
                UNIT_ANGLE_NE
            }
        } else if target_y > y {
            UNIT_ANGLE_SW
        } else {
            UNIT_ANGLE_NW
        }
    }
}

/// The entry direction of a **clearing** drive-off, where the tape no longer exists.
///
/// `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3449-3481`) removes the clearing
/// utilities (`Access_DestroyUtilities`, `:3464`) *before* it issues
/// `AWAIT_TAPE_POSITIONING`/`DEINIT` (`:3475-3480`), while the bulldozer's pixel is
/// still in the middle of the 2×2 tape. C++ then derives the drive-off angle from
/// the pixel (`GetTargetUnitAngle`); the port has no pixel offset, so it keeps the
/// known entry: a clear starts with the bulldozer exactly on the rubble's anchor
/// cell (`TaskRemoveRubble::Execute`, `taskremoverubble.cpp:102`), i.e. in the tape's
/// NW corner — entry `(1, 1)`, drive-off NW.
fn clearing_drive_off_enter(unit: &UnitInfo) -> Option<(i32, i32)> {
    (unit.unit_type == UnitType::Bulldozer
        && unit.orders == UnitOrder::AwaitTapePositioning
        && unit.state == UnitOrderState::TapePositioningLeave)
        .then_some((1, 1))
}

/// The sign of the builder's "entry" into the tape on each axis — how many pixels it has
/// already traveled from the center of its cell to the site center
/// (`OffsetDrawZones(DIRECTION_OFFSETS[angle] * 8)`, `TAPE_STEPS` ticks).
///
/// For a 2×2 tape the builder stands in one of its four cells, so entry is
/// always diagonal: `−1` on the side where the anchor matched its cell.
/// For a 1×1 tape (engineer) the builder is exactly on its cell — there is no entry.
pub(crate) fn tape_enter_direction(state: &GameState, unit: &UnitInfo) -> (i32, i32) {
    let Some(tape) =
        production::construction_utility(state, unit.team, unit.grid).and_then(|id| state.unit(id))
    else {
        return clearing_drive_off_enter(unit).unwrap_or((0, 0));
    };

    if tape.unit_type != UnitType::LargeTape
        || !production::site_covers(tape.unit_type, tape.grid, unit.grid)
    {
        return (0, 0);
    }

    (
        if unit.grid.x == tape.grid.x { 1 } else { -1 },
        if unit.grid.y == tape.grid.y { 1 } else { -1 },
    )
}

/// Where the builder's cell shifts after four steps of 8 px
/// (`PositionInTape`: `grid_x = x / GFX_MAP_TILE_SIZE`).
///
/// The builder's pixel is the center of its cell plus `32 * enter` (entry into the tape) plus
/// `32 * leave` (exit). `x / 64` of that sum gives the cell shift:
/// `enter + leave >= 1` → `+1`, `<= -2` → `-1`, otherwise the cell does not change.
pub(crate) fn tape_leave_shift(enter: i32, leave: i32) -> i16 {
    match enter + leave {
        sum if sum >= 1 => 1,
        sum if sum <= -2 => -1,
        _ => 0,
    }
}

/// The angle of the **cancel** drive-back — C++ `CancelBuilding` → tape DEINIT
/// (`unitinfo.cpp:4280-4286`).
///
/// C++ sets `move_to_grid` to the builder's own cell, but its **pixel** still sits
/// in the tape center: `GetTargetUnitAngle` compares the pixel with the own-cell
/// center and therefore returns the diagonal **opposite** of the entry. The port
/// stores no pixel, but it knows the entry direction (the builder's cell relative
/// to the tape anchor), so the drive-back angle is `-enter`.
///
/// `None` when this is not a leaving pass (`move_to` is a real exit cell, or the
/// tape is entered — `TAPE_POSITIONING_ENTER` turns toward the tape itself) or the
/// builder does not stand in the tape (no shift to drive back).
pub(crate) fn cancel_drive_back_angle(
    state: UnitOrderState,
    move_to: Point,
    grid: Point,
    enter: (i32, i32),
) -> Option<i32> {
    if state == UnitOrderState::TapePositioningEnter
        || move_to != grid
        || (enter.0 == 0 && enter.1 == 0)
    {
        return None;
    }

    // The opposite diagonal: `-enter` in angle terms.
    Some(match (enter.0, enter.1) {
        (1, 1) => 7,  // NW
        (1, -1) => 5, // SW
        (-1, 1) => 1, // NE
        _ => 3,       // SE
    })
}

/// `UnitInfo::PositionInTape` (`unitinfo.cpp:4414`).
///
/// The positioning loop is ported: `INIT → ENTER`, `DEINIT → LEAVE`,
/// final rotation `Paths_UpdateAngle` toward [`get_target_unit_angle`], `moved` up to 4, then
/// `RestoreOrders`. As in C++, while the builder has not turned to the center, `moved`
/// **does not grow** — first rotation in place, then sliding (four steps
/// `OffsetDrawZones` of 8 px).
///
/// `move_to` — the exit target (C++ `move_to_grid_x/move_to_grid_y`): on
/// LEAVE completion C++ recomputes the cell from the pixel position
/// (`grid_x = x / GFX_MAP_TILE_SIZE`) — the builder ends up in the tape cell
/// closest to the target, and then walks (`ActivateEngineer` → `ORDER_MOVE`).
/// When `move_to` is the builder's own cell (a cancelled build), the drive-back
/// direction comes from [`cancel_drive_back_angle`] instead.
pub(crate) fn position_in_tape(state: &mut GameState, unit: &mut UnitInfo, move_to: Point) {
    ai_task_flag(state, "Positioning in tape");

    if unit.state == UnitOrderState::TapePositioningInit {
        unit.moved = 0;
        unit.state = UnitOrderState::TapePositioningEnter;
    } else if unit.state == UnitOrderState::TapePositioningDeinit {
        unit.moved = 0;
        unit.state = UnitOrderState::TapePositioningLeave;
    }

    refresh_screen(unit);

    let (enter_x, enter_y) = tape_enter_direction(state, unit);
    let cancel_angle = cancel_drive_back_angle(unit.state, move_to, unit.grid, (enter_x, enter_y));

    if unit.moved >= 4 {
        // TODO(P3/P5): checks of `UnitsManager_IsEngaged` and site occupancy
        // (`UnitInfo_IsSiteEngaged` requires `Access_GetConstructionUtility`).
        let old_state = unit.state;
        restore_orders(unit);
        unit.moved = 0;

        if unit.unit_type == UnitType::MasterBuilder {
            // `PrepareConstructionSite` + `ScaleUnit(this, SHRINK)` — P3/P5.
            let _ = scale_unit(unit, UnitOrderState::Shrink);
        } else if unit.unit_type == UnitType::Constructor
            && old_state == UnitOrderState::TapePositioningEnter
        {
            // `PrepareConstructionSite` has already been done by `StartBuilding`
            // (the site is placed immediately on order, see
            // `production::deploy_construction_site`). C++ turns the builder once more by 45°
            // (`Paths_UpdateAngle(this, (angle + 1) & 0x07)`) and
            // draws the working pose `DrawSpriteFrame(image_index + 16)`; the frame
            // is chosen by the renderer from `ORDER_BUILD`/`BUILD_IN_PROGRESS`.
            let target_angle = (i32::from(unit.angle) + 1) & 0x07;
            let _ = paths_update_angle(unit, target_angle);
        } else if old_state != UnitOrderState::TapePositioningEnter {
            // `Hash_MapHash.Remove(this)` → `grid_x = x / GFX_MAP_TILE_SIZE` →
            // `Hash_MapHash.Add(this)`: the cell is recomputed from the pixel
            // position after four 8 px shifts.
            let angle = cancel_angle.unwrap_or_else(|| get_target_unit_angle(state, unit, move_to));
            let leave = DIRECTION_OFFSETS[usize::from((angle & 0x07) as u8)];

            unit.grid = Point::new(
                unit.grid
                    .x
                    .wrapping_add(tape_leave_shift(enter_x, i32::from(leave.x))),
                unit.grid
                    .y
                    .wrapping_add(tape_leave_shift(enter_y, i32::from(leave.y))),
            );
            // C++ derives the cell from the pixel (`grid_x = x / GFX_MAP_TILE_SIZE`,
            // after four 8 px `OffsetDrawZones` steps). The port keeps the shift in
            // the frame (`tape_center_offset`), so the simulation cell changed
            // without the pixel: align the pixel with the new cell — the pixel is
            // authoritative for the following `UnitInfo::Move` (`x/y` + `moved`).
            update_grid_position(unit);
            refresh_screen(unit);

            // back in the middle of its site after a failed way off, the builder
            // is ready to leave again (`ScheduleDelayedTasks(true)`).
            if unit.orders == UnitOrder::Build {
                schedule_delayed_tasks(state, unit.id, true);
            }

            // A cancelled build (`CancelBuilding`, `unitinfo.cpp:4269`): the site
            // utilities are removed here, after the drive-back, because the tape
            // anchored the DEINIT/LEAVE sprite shift
            // (`max_app::buildsite::tape_center_offset`).
            //
            // `hits > 0`: `CancelBuilding` is a transition of a live builder. A
            // builder that **dies** in the leave window keeps processing the order
            // (`UnitsManager_ProcessOrder` only flags `OrdersPending` for
            // `ORDER_STATE_DESTROY`), and the second `RestoreOrders` resets its order
            // to `AWAIT` — that must not be mistaken for a cancellation, or the
            // finished building's tape/cones would be removed by a dead unit
            // (`BuildClearing` keeps them: `build_time == 0`, empty queue).
            if unit.hits > 0
                && unit.unit_type == UnitType::Constructor
                && unit.orders == UnitOrder::Await
                && unit.build_list.is_empty()
            {
                // C++ `CancelBuilding` (`unitinfo.cpp:4269`):
                // `Access_DestroyUtilities(grid_x, grid_y, …)` — the **builder's**
                // cell after the drive-back, not `target_grid` (the movement goal,
                // which can drift away from the site and leave the tape behind).
                //
                // The port searches the tape by its **builder parent** as well: a
                // remote-placed site may not cover the builder's cell (only the
                // sprite drives into the tape), and a stale `target_grid` must not
                // decide which cell is cleaned. All tapes of this builder are its
                // cancelled site, so every one is removed.
                let mut sites: Vec<Point> = state
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| state.unit(id))
                    .filter(|candidate| {
                        candidate.team == unit.team
                            && candidate.parent_unit == Some(unit.id)
                            && matches!(
                                candidate.unit_type,
                                UnitType::LargeTape | UnitType::SmallTape
                            )
                    })
                    .map(|candidate| candidate.grid)
                    .collect();

                if sites.is_empty() {
                    sites.push(unit.grid);
                }

                for site in sites {
                    crate::access::destroy_utilities(state, site, true, false, false, false);
                }
            }
        }
    } else {
        // C++: `if (moved || !Paths_UpdateAngle(this, target_angle))`.
        // While `moved == 0`, each tick is one rotation step; the shift and counter
        // start only after the angle matches the target.
        let step = if unit.moved != 0 {
            true
        } else {
            let target_angle =
                cancel_angle.unwrap_or_else(|| get_target_unit_angle(state, unit, move_to));
            !paths_update_angle(unit, target_angle)
        };

        if step {
            unit.moved = unit.moved.wrapping_add(1);
            refresh_screen(unit);
        }
    }
}
