//! Path angles, path markers and the deterministic path steps.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Paths: `Paths_GetAngle`, `Paths_UpdateAngle`, `Paths_CalculateStep`
// ---------------------------------------------------------------------------

/// `Paths_GetAngle` (`paths.cpp`).
pub fn paths_get_angle(x: i32, y: i32) -> i32 {
    if x != 0 {
        if x <= 0 {
            if y <= 0 {
                if y != 0 {
                    7
                } else {
                    6
                }
            } else {
                5
            }
        } else if y >= 0 {
            if y != 0 {
                3
            } else {
                2
            }
        } else {
            1
        }
    } else if y >= 0 {
        4
    } else {
        0
    }
}

/// `Paths_UpdateAngle` (`paths.cpp:258`): one rotation step toward `angle`;
/// `true` if the unit is still turning (movement does not start this tick).
///
/// Copies `UnitInfo::UpdateAngle` (`unitinfo.cpp:1161`) in the part affecting
/// the simulation: for a unit with `TURRET_SPRITE` the turret rotates with the hull
/// (`turret_angle = (turret_angle + image_diff) & 7`, where `image_diff` is the same
/// 45° step). The frame cache (`image_index`/`turret_image_index`/draw zones) — UI,
/// not stored in max_core.
pub fn paths_update_angle(unit: &mut UnitInfo, angle: i32) -> bool {
    if i32::from(unit.angle) == angle {
        return false;
    }

    let mut delta_a = angle - i32::from(unit.angle);
    let mut delta_b = i32::from(unit.angle) - angle;

    if delta_a < 0 {
        delta_a += 8;
    }
    if delta_b < 0 {
        delta_b += 8;
    }

    let direction = if delta_a >= delta_b { -1 } else { 1 };

    unit.angle = ((i32::from(unit.angle) + direction) & 7) as u8;

    if unit.flags & TURRET_SPRITE != 0 {
        unit.turret_angle = ((i32::from(unit.turret_angle) + direction) & 7) as u8;
    }

    true
}

/// `GroundPath::UpdateUnitAngle` (`groundpath.cpp:430`).
///
/// C++ calls this from `UnitInfo::Move` when a cell completes
/// (`moved == GFX_MAP_TILE_SIZE`): the hull makes **one** 45° step toward
/// the next route step (if any), rather than turning instantly.
/// The next `GroundPath::Execute` finishes turning the unit and only then
/// starts movement — so rotation and movement are always consistent.
///
/// The function is extracted for tests: in [`unit_move`] the same step is performed on
/// a `PathStep` snapshot, to avoid holding a `unit.path` borrow while
/// changing `unit.angle`.
pub fn ground_path_update_unit_angle(unit: &mut UnitInfo, path: &GroundPath) -> bool {
    let next = path.step_index as usize + 1;

    if let Some(step) = path.steps.get(next) {
        paths_update_angle(unit, paths_get_angle(i32::from(step.x), i32::from(step.y)))
    } else {
        false
    }
}

/// One arrow of the unit route preview — `GroundPath::Draw`/`AirPath::Draw`
/// (`groundpath.cpp:436-556`, `airpath.cpp:297-360`) feed
/// `Paths_DrawMarker(window, angle, x, y, color)` (`paths.cpp:376`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathMarker {
    /// Anchor of the marker in **world pixels** (cell center for a ground route).
    pub x: i32,
    /// Anchor in world pixels.
    pub y: i32,
    /// Direction 0..7 (`Paths_GetAngle` order) — the triangle points this way.
    pub angle: u8,
    /// `true` — reachable within the current turn's movement points (`COLOR_GREEN`),
    /// `false` — a later turn (`COLOR_BLUE`).
    pub this_turn: bool,
}

/// The marker triangle vertices for one direction (`Paths_8DirPointsArrayMarkerA/B/C`,
/// `paths.cpp:37-44`), in world pixels at zoom 64.
pub const PATH_MARKER_POINTS: [[(i32, i32); 3]; 8] = [
    [(0, -10), (-10, 10), (10, 10)],
    [(8, -8), (-12, 0), (0, 12)],
    [(10, 0), (-10, -10), (-10, 10)],
    [(8, 8), (0, -12), (-12, 0)],
    [(0, 10), (10, -10), (-10, -10)],
    [(-8, 8), (12, 0), (0, -12)],
    [(-10, 0), (10, 10), (10, -10)],
    [(-8, -8), (0, 12), (12, 0)],
];

/// Route preview markers of a unit — `GroundPath::Draw` (`groundpath.cpp:436`) and
/// `AirPath::Draw` (`airpath.cpp:297`).
///
/// The marker colors encode the turn in which the unit reaches the cell: C++ walks
/// the remaining path spending the **current** movement points
/// (`limited_speed = speed * 4 + move_fraction`, the quarter-point scale of
/// `Access_IsAccessible`, diagonal steps cost 1.5×); once the points run out the cell
/// is drawn `COLOR_BLUE` (a later turn) and the next turn refills them from
/// `ATTRIB_SPEED * 4`. Cells reachable this turn are `COLOR_GREEN`.
///
/// `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:936-951`) calls the
/// path's `Draw` for the **selected** unit when it is visible to the player and
/// belongs to them; the caller applies that gate.
pub(crate) fn path_markers(state: &GameState, unit: &UnitInfo) -> Vec<PathMarker> {
    let Some(path) = unit.path.as_ref() else {
        return Vec::new();
    };

    // Raw movement points of the unit type (`ATTRIB_SPEED`): the ground route works in
    // quarter-points (`Г— 4`, `groundpath.cpp:466`), an air route in whole points.
    let base_speed = unit.base_values.get_attribute(ATTRIB_SPEED).max(0);

    match path {
        UnitPath::Ground(ground) => {
            let mut limited_speed = if unit.group_speed != 0 {
                i32::from(unit.group_speed) - 1
            } else {
                i32::from(unit.speed)
            };
            limited_speed = limited_speed * 4 + i32::from(unit.move_fraction);

            let mut grid = unit.grid;
            let mut step = (0i32, 0i32);
            let mut markers = Vec::new();
            let steps = ground
                .steps
                .get(ground.step_index as usize..)
                .unwrap_or(&[]);

            for index in 0..=steps.len() {
                if index != steps.len() {
                    step = (i32::from(steps[index].x), i32::from(steps[index].y));

                    if limited_speed < 0 {
                        limited_speed += base_speed * 4;
                    }

                    grid = Point::new(
                        grid.x.wrapping_add(step.0 as i16),
                        grid.y.wrapping_add(step.1 as i16),
                    );

                    let mut cost =
                        access::is_accessible_unit(state, unit, grid, access::ACCESS_MODIFIER_NONE)
                            as i32;

                    if step.0 != 0 && step.1 != 0 {
                        cost = (cost * 3) / 2;
                    }

                    limited_speed -= cost;
                } else {
                    // `groundpath.cpp:496` — the destination marker of a route is
                    // always "this turn" (the loop forces `limited_speed = -1`).
                    limited_speed = -1;
                }

                if step.0 != 0 || step.1 != 0 {
                    markers.push(PathMarker {
                        x: i32::from(grid.x) * 64 + 32,
                        y: i32::from(grid.y) * 64 + 32,
                        angle: paths_get_angle(step.0, step.1) as u8,
                        this_turn: limited_speed < 0,
                    });
                }
            }

            markers
        }
        UnitPath::Air(air) => {
            if unit.max_velocity == 0 {
                return Vec::new();
            }

            let steps = i32::from(air.length) / i32::from(unit.max_velocity);

            if steps == 0 {
                return Vec::new();
            }

            let mut max_speed = if unit.group_speed != 0 {
                i32::from(unit.group_speed) - 1
            } else {
                i32::from(unit.speed)
            };
            let mut step_x = air.step_x;
            let mut step_y = air.step_y;
            let mut markers = Vec::new();

            for _ in 0..=steps {
                markers.push(PathMarker {
                    x: (step_x >> 16) + i32::from(air.start_x),
                    y: (step_y >> 16) + i32::from(air.start_y),
                    angle: air.angle as u8,
                    this_turn: max_speed == 0,
                });

                if max_speed == 0 {
                    max_speed = base_speed;
                }

                max_speed -= 1;
                step_x = step_x.wrapping_add(i32::from(unit.max_velocity) * air.delta_x);
                step_y = step_y.wrapping_add(i32::from(unit.max_velocity) * air.delta_y);
            }

            markers
        }
        UnitPath::Builder(_) => Vec::new(),
    }
}

///
/// Returns `false` if the unit lacks speed (the step does not start).
/// `real_time` — the `GameManager_RealTime` setting: the step does not spend `speed`.
pub fn paths_calculate_step(
    unit: &mut UnitInfo,
    cost: i32,
    is_diagonal_step: bool,
    fast_movement: bool,
    real_time: bool,
) -> bool {
    let mut max_velocity = if fast_movement { 16 } else { 8 };

    if unit.unit_type == UnitType::Infiltrator || unit.unit_type == UnitType::Infantry {
        max_velocity >>= 1;
        unit.velocity = max_velocity as u8;
    }

    if cost > 4 {
        max_velocity /= 2;
    } else if cost < 4 {
        max_velocity *= 2;
    }
    unit.max_velocity = max_velocity as u8;

    let mut cost = cost;
    if is_diagonal_step {
        cost = (cost * 3) / 2;
    }

    if i32::from(unit.move_fraction) > cost {
        unit.move_fraction = cost as u8;
    }

    cost -= i32::from(unit.move_fraction);

    let mut normalized_cost = (cost + 3) / 4;

    if normalized_cost > i32::from(unit.speed) {
        unit.move_fraction = unit
            .move_fraction
            .wrapping_add((i32::from(unit.speed) * 4) as u8);
        unit.speed = 0;

        if unit.group_speed != 0 {
            unit.group_speed = 1;
        }

        false
    } else {
        let base = unit.base_values;

        if real_time {
            normalized_cost = 0;
        }

        unit.speed = i32::from(unit.speed).wrapping_sub(normalized_cost) as u16;

        if unit.group_speed != 0 {
            let group_speed = i32::from(unit.group_speed) - normalized_cost;
            unit.group_speed = group_speed.max(1) as u16;
        }

        if base.get_attribute(ATTRIB_MOVE_AND_FIRE) == 0 {
            let rounds = base.get_attribute(ATTRIB_ROUNDS);
            let speed = base.get_attribute(ATTRIB_SPEED);
            if speed != 0 {
                let shots = (rounds * i32::from(unit.speed)) / speed;
                if shots < i32::from(unit.shots) {
                    unit.shots = shots as u8;
                }
            }
        }

        unit.move_fraction = (normalized_cost * 4 - cost) as u8;

        true
    }
}

/// `Paths_TakeStep` (`airpath.cpp:458`) — charging one cell of **air** movement.
///
/// `AirPath::Execute` spends `speed` not per pixel but once per
/// `m_length % max_velocity == 0` step (`airpath.cpp:272-278`): `m_length` counts
/// quarter-cells (`Paths_GetAirPath`: `length = steps_distance * max_velocity`,
/// `max_velocity = 4`), so exactly **one** `speed` point is spent per crossed cell.
/// In the port the call happens when a whole `AirPath` step completes
/// ([`air_path_execute`] spreads one step over several pixel ticks), so the
/// aircraft still flies `speed` cells, then the `speed == 0` check at the top of
/// `AirPath::Execute` (`airpath.cpp:186-199`) stops it.
///
/// Unlike [`paths_calculate_step`] (ground: `Paths_CalculateStep`, `paths.cpp:292`)
/// there is no `move_fraction`/`max_velocity` recalculation and no "not enough
/// speed" branch. `real_time` вЂ” the `GameManager_RealTime` debug setting: the step
/// costs nothing.
pub fn paths_take_step(unit: &mut UnitInfo, cost: i32, real_time: bool) {
    let cost = if real_time { 0 } else { cost };

    unit.speed = i32::from(unit.speed).wrapping_sub(cost) as u16;

    if unit.group_speed != 0 {
        let group_speed = i32::from(unit.group_speed) - cost;
        unit.group_speed = group_speed.max(1) as u16;
    }

    let base = unit.base_values;

    if base.get_attribute(ATTRIB_MOVE_AND_FIRE) == 0 {
        let rounds = base.get_attribute(ATTRIB_ROUNDS);
        let speed = base.get_attribute(ATTRIB_SPEED);

        // C++ divides by `ATTRIB_SPEED` unguarded; the port keeps the
        // `speed != 0` guard of [`paths_calculate_step`] (a type table entry with
        // zero speed would be a data error, not a rule).
        if speed != 0 {
            let shots = (rounds * i32::from(unit.speed)) / speed;

            if shots < i32::from(unit.shots) {
                unit.shots = shots as u8;
            }
        }
    }
}
