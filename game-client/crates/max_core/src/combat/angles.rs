//! Firing angles and the area attack.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Angles
// ---------------------------------------------------------------------------

/// `UnitsManager_GetTargetAngle` (`units_manager.cpp:1711`).
pub fn get_target_angle(distance_x: i32, distance_y: i32) -> i32 {
    let level_x = distance_x.abs();
    let level_y = distance_y.abs();

    if distance_x > 0 || distance_y > 0 {
        if distance_x >= 0 && distance_y >= 0 {
            if level_y / 2 > level_x || level_x == 0 {
                4
            } else if level_x / 2 > level_y || level_y == 0 {
                2
            } else {
                3
            }
        } else if distance_x > 0 {
            if level_y / 2 > level_x || level_x == 0 {
                0
            } else if level_x / 2 > level_y || level_y == 0 {
                2
            } else {
                1
            }
        } else if level_y / 2 > level_x || level_x == 0 {
            4
        } else if level_x / 2 > level_y || level_y == 0 {
            6
        } else {
            5
        }
    } else if level_y / 2 > level_x || level_x == 0 {
        0
    } else if level_x / 2 > level_y || level_y == 0 {
        6
    } else {
        7
    }
}

/// `UnitsManager_GetFiringAngle` (`units_manager.cpp:1767`) — 0..15
/// (the direction of the firing sprite).
pub fn get_firing_angle(distance_x: i32, distance_y: i32) -> i32 {
    let level_x = distance_x.abs();
    let level_y = distance_y.abs();

    if distance_x > 0 || distance_y > 0 {
        if distance_x >= 0 && distance_y >= 0 {
            if level_y / 4 > level_x || level_x == 0 {
                8
            } else if level_x / 4 > level_y || level_y == 0 {
                4
            } else if level_y / 2 >= level_x {
                7
            } else if level_x / 2 >= level_y {
                5
            } else {
                6
            }
        } else if distance_x > 0 {
            if level_y / 4 > level_x || level_x == 0 {
                0
            } else if level_x / 4 > level_y || level_y == 0 {
                4
            } else if level_y / 2 >= level_x {
                1
            } else if level_x / 2 >= level_y {
                3
            } else {
                2
            }
        } else if level_y / 4 > level_x || level_x == 0 {
            8
        } else if level_x / 4 > level_y || level_y == 0 {
            12
        } else if level_y / 2 >= level_x {
            9
        } else if level_x / 2 >= level_y {
            11
        } else {
            10
        }
    } else if level_y / 4 > level_x || level_x == 0 {
        0
    } else if level_x / 4 > level_y || level_y == 0 {
        12
    } else if level_y / 2 >= level_x {
        15
    } else if level_x / 2 >= level_y {
        13
    } else {
        14
    }
}

// ---------------------------------------------------------------------------
// Area attack (ZoneWalker + GetAreaAttackTargets)
// ---------------------------------------------------------------------------

/// Walk of cells in a circle of radius `range` — `ZoneWalker` (`zonewalker.cpp`):
/// rows by ascending `y`, within a row by ascending `x`; cells outside
/// the circle are not visited, edges are clipped by the map.
pub fn zone_cells(grid: Point, range: i32) -> Vec<Point> {
    let mut result = Vec::new();
    if range < 0 {
        return result;
    }

    let start_x = i32::from(grid.x);
    let start_y = i32::from(grid.y);
    let distance = range * range;

    let mut y = start_y - range;
    if y < 0 {
        y = 0;
    }
    let limit_y = (start_y + range).min(i32::from(crate::geo::MAP_HEIGHT) - 1);

    while y <= limit_y {
        let distance_y = (y - start_y) * (y - start_y);

        let mut x = start_x - range;
        while x <= start_x {
            let distance_x = (x - start_x) * (x - start_x);
            if distance_x + distance_y <= distance {
                break;
            }
            x += 1;
        }

        let limit_x = (start_x * 2 - x).min(i32::from(crate::geo::MAP_WIDTH) - 1);
        let mut x = x.max(0);

        while x <= limit_x {
            if (x - start_x) * (x - start_x) + distance_y <= distance {
                result.push(Point::new(x as i16, y as i16));
            }
            x += 1;
        }

        y += 1;
    }

    result
}

/// `UnitInfo::GetAreaAttackTargets` (`unitinfo.cpp:3919`): unique targets within
/// the radius, with a minimal `Access_GetApproximateDistance` to the center.
pub(crate) fn get_area_attack_targets(
    state: &GameState,
    unit: &UnitInfo,
    grid: Point,
) -> Vec<(UnitId, i32)> {
    let radius = unit.base_values.get_attribute(ATTRIB_ATTACK_RADIUS);
    let mut targets: Vec<(UnitId, i32)> = Vec::new();

    for location in zone_cells(grid, radius) {
        let Some(ids) = state.units_at_opt(location) else {
            continue;
        };
        let distance = access::approximate_distance_points(location, grid);

        for id in ids.iter().copied() {
            let Some(other) = state.unit(id) else {
                continue;
            };

            if other.flags & SELECTABLE == 0
                || other.orders == UnitOrder::Idle
                || !access::is_valid_attack_target_point(state, unit, other, grid)
            {
                continue;
            }

            if (other.unit_type == UnitType::Bridge || other.unit_type == UnitType::WaterPlatform)
                && access::is_unit_busy_at_location(state, other)
            {
                continue;
            }

            match targets.iter_mut().find(|(target, _)| *target == id) {
                Some(entry) => {
                    if distance < entry.1 {
                        entry.1 = distance;
                    }
                }
                None => targets.push((id, distance)),
            }
        }
    }

    targets
}

/// `UnitInfo::AttackAreaTargets` (`unitinfo.cpp:3961`).
pub(crate) fn attack_area_targets(state: &mut GameState, attacker_id: UnitId, grid: Point) {
    let Some(attacker) = state.unit(attacker_id).cloned() else {
        return;
    };

    for (target, distance) in get_area_attack_targets(state, &attacker, grid) {
        let Some(target_unit) = state.unit(target).cloned() else {
            continue;
        };
        let direction = get_target_angle(
            i32::from(target_unit.grid.x) - i32::from(grid.x),
            i32::from(target_unit.grid.y) - i32::from(grid.y),
        );
        attack_unit(state, target, attacker_id, distance, direction);
    }
}

// ---------------------------------------------------------------------------
// Shot (UnitInfo::Attack)
// ---------------------------------------------------------------------------

/// `UnitInfo::Attack` (`unitinfo.cpp:2700`) — a shot at a cell.
///
/// Called from `ProgressFire` after `EndAttack` (not from the FIRE order).
pub(crate) fn attack(state: &mut GameState, id: UnitId, grid: Point) {
    let Some(unit) = state.unit(id).cloned() else {
        return;
    };

    let mut fire_target = access::get_attack_target(state, &unit, grid, false);

    if fire_target.is_none() {
        if let Some(target) = access::get_attack_target2(state, &unit, grid) {
            if let Some(target_unit) = state.unit(target) {
                let team = target_unit.team;
                let _ = team;
            }
            // `target->SetVisibleToTeam(team, true)` in C++.
            if let Some(mut target_unit) = state.unit(target).cloned() {
                target_unit.set_visible_to_team(unit.team, true);
                state.write_unit(target, target_unit);
            }
            fire_target = Some(target);
        } else {
            let enemy = access::get_team_unit(state, grid, unit.team, SELECTABLE);
            if enemy.is_none()
                && unit.unit_type != UnitType::AntiAir
                && unit.unit_type != UnitType::MobileAntiAir
                && unit.unit_type != UnitType::Escort
            {
                let flags = access::unit_type_flags(UnitType::HitExplosion);
                state.spawn_unit(UnitType::HitExplosion, unit.team, grid, flags);
            } else if let Some(enemy_id) = enemy {
                if let Some(enemy_unit) = state.unit(enemy_id) {
                    if access::is_valid_attack_target_point(state, &unit, enemy_unit, grid) {
                        fire_target = Some(enemy_id);
                    }
                }
            }
        }
    }

    let target_angle = if unit.flags & MISSILE_UNIT != 0 {
        i32::from(unit.angle) / 2
    } else {
        get_target_angle(
            i32::from(grid.x) - i32::from(unit.grid.x),
            i32::from(grid.y) - i32::from(unit.grid.y),
        )
    };

    if unit.base_values.get_attribute(ATTRIB_ATTACK_RADIUS) != 0 {
        attack_area_targets(state, id, grid);
    } else if let Some(target) = fire_target {
        attack_unit(state, target, id, 0, target_angle);
    }

    if unit.shots == 0 {
        if let Some(unit) = state.unit_mut(id) {
            unit.targeting_mode = 0;
        }
    }
}
