//! Surface lookup, cell accessibility and attack-range geometry.
//! Split from `access` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Surface
// ---------------------------------------------------------------------------

/// `Access_GetSurfaceType` (`access.cpp:936`) — the raw surface of a cell.
#[inline]
pub(crate) fn surface_type(state: &GameState, grid: Point) -> u8 {
    state.map.surface_at(grid.x, grid.y).bits()
}

/// `Access_GetModifiedSurfaceType` (`access.cpp:950`): a bridge/platform changes
/// the cell surface for paths. `mode == true` — from a naval unit's point of view
/// (a bridge does not hide water), otherwise a ground one (both bridge and platform = land).
pub(crate) fn modified_surface_type(state: &GameState, grid: Point, mode: bool) -> u8 {
    let mut surface = surface_type(state, grid);

    if surface == SURFACE_TYPE_WATER || surface == SURFACE_TYPE_COAST {
        for id in state.units_at(grid).iter().copied() {
            let Some(unit) = state.unit(id) else { continue };
            let unit_type = unit.unit_type;

            if mode {
                if unit_type == UnitType::WaterPlatform {
                    surface = SURFACE_TYPE_LAND;
                    break;
                } else if unit_type == UnitType::Bridge {
                    break;
                }
            } else if unit_type == UnitType::WaterPlatform || unit_type == UnitType::Bridge {
                surface = SURFACE_TYPE_LAND;
                break;
            }
        }
    }

    surface
}

// ---------------------------------------------------------------------------
// Cell accessibility
// ---------------------------------------------------------------------------

/// `Access_IsAccessible` (`access.cpp:107`) — the cost of entering a cell
/// (`0` — impassable). `unit_type` — the type of the entering unit, `team` — its team.
///
/// This is an exact port of the loop over `Hash_MapHash[Point(grid)]`: the unit order in
/// a cell is the insertion order in the [`crate::hash::MapHash`] bucket.
pub(crate) fn is_accessible(
    state: &GameState,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
    flags: u32,
) -> u32 {
    is_accessible_ignoring(state, unit_type, team, grid, flags, &[])
}

/// [`is_accessible`] with units that are **not** in the hash during the check.
///
/// C++ `UnitsManager_MoveUnitAndParent`/`UnitsManager_IssueBuildOrder` temporarily
/// remove the unit (and the builder parent) from `Hash_MapHash`, otherwise the unit's own
/// mobile unit blocks the 2×2 area of the future building. The same technique is used here without
/// changing state: the listed ids are skipped in the cell loop.
pub(crate) fn is_accessible_ignoring(
    state: &GameState,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
    flags: u32,
    ignored: &[crate::unit::UnitId],
) -> u32 {
    let props = unit_type_properties(unit_type);

    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return 0;
    }

    let mut result = 4u32;

    if flags & ACCESS_MODIFIER_IGNORE_SURFACE_CLASS == 0 {
        let mut surface = modified_surface_type(state, grid, false);

        if surface & SURFACE_TYPE_WATER != 0
            && (unit_type.is_ground() || unit_type.is_amphibious())
            && unit_type != UnitType::Surveyor
        {
            result = 4 + 8;
        }

        for id in state.units_at(grid).iter().copied() {
            if ignored.contains(&id) {
                continue;
            }
            let Some(other) = state.unit(id) else {
                continue;
            };

            if !(other.is_visible_to_team(team)
                || flags & ACCESS_MODIFIER_IGNORE_VISIBILITY != 0
                || (other.is_detected_by_team(team) && !other.is_mobile()))
            {
                continue;
            }

            if other.orders == UnitOrder::Idle && other.is_mobile() {
                continue;
            }

            if unit_type.is_air() {
                if (flags & ACCESS_MODIFIER_SAME_CLASS_BLOCKS != 0
                    || (flags & ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS != 0 && other.team != team))
                    && other.is_air()
                {
                    return 0;
                }
            } else {
                if flags & ACCESS_MODIFIER_SAME_CLASS_BLOCKS != 0
                    || (flags & ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS != 0 && other.team != team)
                {
                    if matches!(
                        other.environment(),
                        Some(Environment::Sea | Environment::Ground | Environment::Amphibious)
                    ) {
                        return 0;
                    }

                    // A landed aircraft (not in flight) blocks a ground path.
                    if other.is_air() && other.flags & HOVERING == 0 {
                        return 0;
                    }
                }

                if !unit_type.is_mobile()
                    && unit_type != UnitType::Connector
                    && (other.unit_type == UnitType::Bridge
                        || (other.unit_type as u16 >= UnitType::LargeRubble as u16
                            && other.unit_type as u16 <= UnitType::SmallCones as u16)
                        || other.unit_type == UnitType::LandMine
                        || other.unit_type == UnitType::SeaMine)
                {
                    return 0;
                }

                if !other.is_mobile() {
                    match other.unit_type {
                        UnitType::Road => {
                            if unit_type == UnitType::Road {
                                return 0;
                            }
                            result = 2;
                        }
                        UnitType::Bridge => {
                            result = 4;
                            if unit_type.is_ground() || unit_type.is_amphibious() {
                                result = 2;
                                if is_bridge_elevated(other)
                                    && flags & ACCESS_MODIFIER_MOVES_UNDER_BRIDGE != 0
                                {
                                    surface = SURFACE_TYPE_WATER;
                                } else {
                                    surface = SURFACE_TYPE_LAND;
                                }
                            } else if !is_bridge_elevated(other)
                                && flags & ACCESS_MODIFIER_MOVES_UNDER_BRIDGE != 0
                            {
                                surface = SURFACE_TYPE_LAND;
                            } else {
                                surface = SURFACE_TYPE_WATER;
                            }
                        }
                        UnitType::LandMine | UnitType::SeaMine => {
                            if other.team != team && other.is_detected_by_team(team) {
                                return 0;
                            }
                        }
                        UnitType::LargeRubble | UnitType::SmallRubble => {
                            surface = SURFACE_TYPE_LAND;
                        }
                        UnitType::LargeSlab | UnitType::SmallSlab => {
                            if unit_type == UnitType::Road {
                                return 0;
                            }
                            result = 2;
                        }
                        UnitType::Connector => {
                            if unit_type == UnitType::Connector
                                || (!unit_type.is_mobile()
                                    && other.team != team
                                    && unit_type != UnitType::WaterPlatform
                                    && unit_type != UnitType::Bridge
                                    && unit_type != UnitType::Road)
                            {
                                return 0;
                            }
                        }
                        UnitType::DeadWaldo => {}
                        UnitType::WaterPlatform => {
                            surface = SURFACE_TYPE_LAND;
                            result = 4;
                        }
                        _ => return 0,
                    }
                }
            }
        }

        if props.land_type & surface == 0 {
            result = 0;
        }
    }

    result
}

/// Accessibility for a concrete unit (type and team are taken from it).
#[inline]
pub(crate) fn is_accessible_unit(
    state: &GameState,
    unit: &UnitInfo,
    grid: Point,
    flags: u32,
) -> u32 {
    is_accessible(state, unit.unit_type, unit.team, grid, flags)
}

/// `UnitInfo::IsBridgeElevated` (`unitinfo.cpp:3030`).
#[inline]
pub fn is_bridge_elevated(unit: &UnitInfo) -> bool {
    unit.unit_type == UnitType::Bridge && unit.image_index != unit.image_base
}

// ---------------------------------------------------------------------------
// Geometry and attack range
// ---------------------------------------------------------------------------

/// `Access_GetSquaredDistance` (`access.cpp`).
#[inline]
pub fn squared_distance(first: Point, second: Point) -> i32 {
    let dx = i32::from(first.x) - i32::from(second.x);
    let dy = i32::from(first.y) - i32::from(second.y);
    dx * dx + dy * dy
}

/// `Access_GetTargetClass` (`access.cpp:724`) — the target class that the
/// unit itself is (not to be confused with the attack group `Access_GetAttackTargetGroup`,
/// [`crate::game::GameState::attack_target_group`]).
///
/// Needed by `enemy_halt`: `Access_UpdateMapStatus` compares the class of spotted
/// enemies with the class of the unit itself (and its group) so as not to stop
/// movement because of a target it cannot attack anyway.
pub(crate) fn target_class(state: &GameState, unit: &UnitInfo) -> u32 {
    if unit.unit_type == UnitType::Infiltrator || state.is_unit_under_water(unit) {
        for team_index in 0..crate::game::PLAYER_TEAM_COUNT {
            let team = TeamId(team_index as u8);

            if unit.team != team
                && state.teams[team_index].team_type != TeamKind::None
                && unit.is_visible_to_team(team)
            {
                return if unit.unit_type == UnitType::Infiltrator {
                    TARGET_CLASS_LAND
                } else {
                    TARGET_CLASS_WATER
                };
            }
        }

        if unit.unit_type == UnitType::Infiltrator {
            TARGET_CLASS_LAND_STEALTH
        } else {
            TARGET_CLASS_SEA_STEALTH
        }
    } else if unit.is_air() {
        TARGET_CLASS_AIR
    } else if unit.is_sea() || unit.is_amphibious() {
        TARGET_CLASS_WATER
    } else {
        TARGET_CLASS_LAND
    }
}

/// `Access_GetApproximateDistance(distance_x, distance_y)`.
#[inline]
pub fn approximate_distance(distance_x: i32, distance_y: i32) -> i32 {
    let dx = distance_x.abs();
    let dy = distance_y.abs();
    if dx >= dy {
        2 * dx + dy
    } else {
        2 * dy + dx
    }
}

/// `Access_GetApproximateDistance(point1, point2)`.
#[inline]
pub fn approximate_distance_points(first: Point, second: Point) -> i32 {
    approximate_distance(
        i32::from(first.x) - i32::from(second.x),
        i32::from(first.y) - i32::from(second.y),
    )
}

/// `Access_IsWithinAttackRange` (`access.cpp:395`).
///
/// For submarines and corvettes it is additionally checked that the line of fire does not
/// cross land: C++ walks the pixel line and checks `Access_GetSurfaceType`.
pub(crate) fn is_within_attack_range(
    state: &GameState,
    unit: &UnitInfo,
    grid: Point,
    range: i32,
) -> bool {
    let attack_range = (range * 64) * (range * 64);
    let mut distance_x = (i32::from(grid.x) - i32::from(unit.grid.x)) * 64;
    let mut distance_y = (i32::from(grid.y) - i32::from(unit.grid.y)) * 64;
    let distance = distance_x * distance_x + distance_y * distance_y;

    if distance > attack_range {
        return false;
    }

    if unit.unit_type != UnitType::Submarine && unit.unit_type != UnitType::Corvette {
        return true;
    }

    let mut distance = distance_x.abs().max(distance_y.abs()) / 64;

    if distance <= 0 {
        return true;
    }

    let ratio_x = (distance_x << 16) / distance;
    let ratio_y = (distance_y << 16) / distance;
    distance_x = ratio_x + ((unit.x as i32) << 16);
    distance_y = ratio_y + ((unit.y as i32) << 16);

    while {
        distance -= 1;
        distance > 0
    } {
        let surface = surface_type(
            state,
            Point::new(
                ((distance_x >> 16) >> 6) as i16,
                ((distance_y >> 16) >> 6) as i16,
            ),
        );

        if surface != SURFACE_TYPE_WATER && surface != SURFACE_TYPE_COAST {
            return false;
        }

        distance_x += ratio_x;
        distance_y += ratio_y;
    }

    true
}
