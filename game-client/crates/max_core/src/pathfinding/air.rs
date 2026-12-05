//! Integer distance arithmetic, air paths and missile paths.
//! Split from `pathfinding` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Air paths and missiles
// ---------------------------------------------------------------------------

/// Integer square root (`isqrt`), without `f64` (DESIGN §1.4 item 2).
pub fn isqrt(value: u32) -> u32 {
    if value < 2 {
        return value;
    }
    let mut x = value;
    // `(value + 1) / 2`, but without the overflow at `value == u32::MAX`.
    let mut y = (value >> 1) + (value & 1);
    while y < x {
        x = y;
        y = (x + value / x) / 2;
    }
    x
}

/// Integer square root for `u64`.
pub(crate) fn isqrt_u64(value: u64) -> u64 {
    if value < 2 {
        return value;
    }
    let mut x = value;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + value / x) / 2;
    }
    x
}

/// `sqrt(dx² + dy²) * 4 + 0.5` in integer arithmetic (`paths.cpp`).
pub fn scaled_distance4(distance_x: i32, distance_y: i32) -> i32 {
    let squared = i64::from(distance_x) * i64::from(distance_x)
        + i64::from(distance_y) * i64::from(distance_y);
    let squared = squared as u64;
    let root = isqrt_u64(squared * 16);
    // floor(4*sqrt(d) + 0.5): 4*sqrt(d) >= root + 0.5
    //   ⇔ 64*d >= 4*root² + 4*root + 1.
    let round_up = u128::from(squared) * 64
        >= 4 * u128::from(root) * u128::from(root) + 4 * u128::from(root) + 1;
    (root + u64::from(round_up)) as i32
}

/// `Paths_GetAirPath` (`paths.cpp:97`) — a straight air segment.
///
/// Mutates the unit's `speed`/`move_fraction`/`max_velocity`, as C++ does.
pub(crate) fn paths_get_air_path(
    state: &GameState,
    unit: &mut UnitInfo,
    target: Point,
) -> Option<AirPath> {
    let mut end_x = target.x;
    let mut end_y = target.y;

    if unit.path.is_some() {
        let (x, y) = unit
            .path
            .as_ref()
            .map(UnitPath::end)
            .unwrap_or((end_x, end_y));
        end_x = x;
        end_y = y;
        unit.path = None;
    }

    let distance_x = i32::from(end_x) - i32::from(unit.grid.x);
    let distance_y = i32::from(end_y) - i32::from(unit.grid.y);
    // `AirPath::AirPath`: an air unit gets the angle to the target, the rest —
    // the current angle (a missile flies where `PrepareFire` pointed it).
    let angle = if unit.is_air() {
        crate::combat::get_target_angle(distance_x, distance_y)
    } else {
        i32::from(unit.angle)
    };
    let mut distance = scaled_distance4(distance_x, distance_y);

    if distance == 0 {
        return None;
    }

    distance -= i32::from(unit.move_fraction);
    if distance < 2 {
        distance = 2;
    }

    let max_distance;
    let mut steps_distance;
    let mut distance_x = distance_x;
    let mut distance_y = distance_y;

    if state.real_time {
        max_distance = distance;
    } else {
        let mut value = i32::from(unit.speed);
        if unit.group_speed != 0 {
            value = i32::from(unit.group_speed) - 1;
        }
        max_distance = if value != 0 { value * 4 } else { SHRT_MAX };
    }

    if max_distance < distance {
        let target_grid_x = (distance_x * max_distance) / distance + i32::from(unit.grid.x);
        let target_grid_y = (distance_y * max_distance) / distance + i32::from(unit.grid.y);

        distance_x = target_grid_x - i32::from(unit.grid.x);
        distance_y = target_grid_y - i32::from(unit.grid.y);
        distance = scaled_distance4(distance_x, distance_y);

        if distance > max_distance {
            distance = max_distance;
        }

        steps_distance = max_distance / 4;
        unit.move_fraction = (max_distance - distance).clamp(0, 3) as u8;

        if steps_distance == 0 || distance == 0 {
            unit.speed = 0;
            if unit.group_speed > 1 {
                unit.group_speed = 1;
            }

            distance_x = i32::from(end_x) - i32::from(unit.grid.x);
            distance_y = i32::from(end_y) - i32::from(unit.grid.y);
            distance = scaled_distance4(distance_x, distance_y);
            steps_distance = (distance + 3) / 4;
        }
    } else {
        steps_distance = (distance + 3) / 4;
        if max_distance != SHRT_MAX {
            unit.move_fraction = (distance % 4) as u8;
        }
    }

    unit.max_velocity = 4;
    let euclidean_distance = steps_distance * i32::from(unit.max_velocity);

    if euclidean_distance <= 0 {
        return None;
    }

    Some(AirPath {
        length: euclidean_distance as i16,
        angle: angle as i8,
        start_x: unit.x as i16,
        start_y: unit.y as i16,
        end_x,
        end_y,
        step_x: 0,
        step_y: 0,
        delta_x: (distance_x << 22) / euclidean_distance,
        delta_y: (distance_y << 22) / euclidean_distance,
    })
}

/// `UnitsManager_GetMissilePath` (`units_manager.cpp:4759`).
pub fn get_missile_path(unit: &UnitInfo, fire_on: Point) -> Option<AirPath> {
    let distance_x = i32::from(fire_on.x) - i32::from(unit.grid.x);
    let distance_y = i32::from(fire_on.y) - i32::from(unit.grid.y);
    let distance = scaled_distance4(distance_x, distance_y);

    if distance <= 0 {
        return None;
    }

    let length = distance / 4;
    if length <= 0 {
        return None;
    }

    Some(AirPath {
        length: length as i16,
        angle: unit.angle as i8,
        start_x: unit.x as i16,
        start_y: unit.y as i16,
        end_x: fire_on.x,
        end_y: fire_on.y,
        step_x: 0,
        step_y: 0,
        delta_x: (distance_x << 22) / length,
        delta_y: (distance_y << 22) / length,
    })
}

/// `AirPath::GetMovementCost` (`airpath.cpp:200`).
pub fn air_path_movement_cost(unit: &UnitInfo) -> i32 {
    match unit.path.as_ref() {
        Some(UnitPath::Air(path)) if unit.max_velocity != 0 => {
            (i32::from(path.length) / i32::from(unit.max_velocity)) * 4
        }
        _ => 0,
    }
}

/// The `UnitsManager_InitUnitPath` part for a missile: the path to `fire_on`.
pub fn missile_path(unit: &UnitInfo, fire_on: Point) -> Option<UnitPath> {
    get_missile_path(unit, fire_on).map(UnitPath::Air)
}

/// `AirPath::GetPosition` (`airpath.cpp:104`) — the predicted cell of an air
/// unit (for the cost map).
pub fn air_path_position(unit: &UnitInfo, path: &AirPath) -> Point {
    if !unit.is_air() {
        return unit.grid;
    }

    let mut pixel_x = i32::from(path.length) * path.delta_x + path.step_x;
    pixel_x >>= 16;
    pixel_x += i32::from(path.start_x);
    pixel_x >>= 6;

    let mut pixel_y = i32::from(path.length) * path.delta_y + path.step_y;
    pixel_y >>= 16;
    pixel_y += i32::from(path.start_y);
    pixel_y >>= 6;

    Point::new(pixel_x as i16, pixel_y as i16)
}
