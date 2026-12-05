//! Boarding and transport queries, side steps and unit destinations.
//! Split from `access` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Unit boarding (transport/buildings)
// ---------------------------------------------------------------------------

/// `Access_CanReceiveUnits` (`access.cpp:2150`).
#[inline]
pub fn can_receive_units(receiver: &UnitInfo) -> bool {
    receiver.hits > 0 && receiver.state != UnitOrderState::Destroy
}

/// `Access_GetReceiverUnit` (`access.cpp:2100`).
pub(crate) fn get_receiver_unit(state: &GameState, unit: &UnitInfo, grid: Point) -> Option<UnitId> {
    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    let team = unit.team;

    for id in state.units_at(grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };
        if other.team != team || other.orders == UnitOrder::Idle || !can_receive_units(other) {
            continue;
        }

        if unit.is_ground() || unit.is_amphibious() {
            let carry = (other.unit_type == UnitType::Barracks
                || other.unit_type == UnitType::ArmouredPersonnelCarrier
                || other.unit_type == UnitType::SeaTransport)
                && (unit.unit_type == UnitType::Infiltrator
                    || unit.unit_type == UnitType::Infantry);
            let depot = (other.unit_type == UnitType::Depot
                || other.unit_type == UnitType::SeaTransport)
                && unit.unit_type != UnitType::Infiltrator
                && unit.unit_type != UnitType::Infantry;
            if carry || depot {
                return Some(id);
            }
        }

        if unit.is_sea() && other.unit_type == UnitType::Dock {
            return Some(id);
        }

        if unit.is_air()
            && (other.unit_type == UnitType::LandingPad || other.unit_type == UnitType::Hangar)
        {
            return Some(id);
        }
    }

    None
}

/// `Access_GetUnit2` (`access.cpp:1555`) — another selectable, non-flying and
/// non-ground-cover unit of the team on the cell; a tape reports its own parent.
///
/// Used by `UnitsManager_LoadUnit` (`units_manager.cpp:5034`): a landing pad accepts an
/// aircraft only when no other unit occupies its cell.
pub(crate) fn get_unit2(state: &GameState, grid: Point, team: TeamId) -> Option<UnitId> {
    let result = state.units_at(grid).iter().copied().find(|id| {
        state.unit(*id).is_some_and(|other| {
            other.team == team
                && other.flags & SELECTABLE != 0
                && other.flags & (HOVERING | GROUND_COVER) == 0
                && other.unit_type != UnitType::LandingPad
                && other.orders != UnitOrder::Idle
                && !other.id.is_no_id()
        })
    });

    let unit = state.unit(result?)?;
    if unit.unit_type == UnitType::LargeTape || unit.unit_type == UnitType::SmallTape {
        unit.parent_unit
    } else {
        result
    }
}

/// `Access_GetStoredUnitCount` (`access.cpp:1291`).
pub(crate) fn get_stored_unit_count(state: &GameState, receiver: &UnitInfo) -> i32 {
    let list = if receiver.unit_type == UnitType::Hangar {
        crate::unit::UnitListKind::MobileAir
    } else {
        crate::unit::UnitListKind::MobileLandSea
    };

    let mut result = 0;
    for id in state.unit_list(list) {
        let Some(unit) = state.unit(*id) else {
            continue;
        };
        if unit.orders == UnitOrder::Idle && unit.parent_unit == Some(receiver.id) {
            result += 1;
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Engaged / pins / stealth
// ---------------------------------------------------------------------------

/// `UnitInfo::AreTherePins` (`unitinfo.cpp`): the target is pinned by a live attack.
#[inline]
pub fn are_there_pins(unit: &UnitInfo) -> bool {
    unit.pin_count > 0
}

/// `UnitsManager_IsStealthActionInProgress` (`units_manager.cpp:1383`).
pub fn is_stealth_action_in_progress(unit: &UnitInfo) -> bool {
    let order = unit.orders;
    let prior_order = unit.prior_orders;

    unit.hits > 0
        && unit.state != UnitOrderState::Destroy
        && (order == UnitOrder::AwaitStealUnit
            || order == UnitOrder::AwaitDisableUnit
            || (order == UnitOrder::AwaitScaling
                && (prior_order == UnitOrder::AwaitStealUnit
                    || prior_order == UnitOrder::AwaitDisableUnit)))
}

/// `UnitsManager_IsEngagedByInfiltrator` (`units_manager.cpp:1408`): a saboteur
/// holds the target from the order until the action resolves.
pub(crate) fn is_engaged_by_infiltrator(state: &GameState, unit: &UnitInfo) -> bool {
    for id in state.unit_list(crate::unit::UnitListKind::MobileLandSea) {
        let Some(other) = state.unit(*id) else {
            continue;
        };
        if other.unit_type == UnitType::Infiltrator
            && other.parent_unit == Some(unit.id)
            && is_stealth_action_in_progress(other)
        {
            return true;
        }
    }
    false
}

/// `UnitsManager_IsEngaged` (`units_manager.cpp:1422`).
pub(crate) fn is_engaged(state: &GameState, unit: &UnitInfo) -> bool {
    are_there_pins(unit) || is_engaged_by_infiltrator(state, unit)
}

/// `UnitsManager_GetAttackPosition` (`units_manager.cpp:4847`).
pub(crate) fn get_attack_position(
    state: &GameState,
    attacker: &UnitInfo,
    target: &UnitInfo,
) -> Point {
    if target.unit_type == UnitType::Constructor && target.orders == UnitOrder::Build {
        // `Access_GetConstructionUtility` — a P5 simplification: the build site itself.
    }

    let mut position = target.grid;

    // A 2×2 target: the attacker must stand not at its center but past the footprint (offset
    // +1 along axes where it is to the right/below). A turret (1×1) does not fall here —
    // this is layout (`is_quad()`), not "building" (`is_building()`).
    if target.is_quad() {
        if attacker.grid.x > position.x {
            position.x += 1;
        }
        if attacker.grid.y > position.y {
            position.y += 1;
        }

        if attacker.unit_type == UnitType::Submarine || attacker.unit_type == UnitType::Corvette {
            let mut direction = 4;
            while direction >= 0 {
                let surface = surface_type(state, position);
                if surface == SURFACE_TYPE_WATER || surface == SURFACE_TYPE_COAST {
                    break;
                }

                position.x = target.grid.x + (direction & 0x01);
                position.y = target.grid.y + if direction & 0x02 != 0 { 1 } else { 0 };
                direction -= 1;
            }
        }
    }

    position
}

/// `Paths_IsOccupied` (`paths.cpp:439`): a stealthy unit (submarine/saboteur/
/// transport) on a path cell tries to step aside; otherwise it is revealed and
/// blocks movement. Returns `true` if the cell is considered occupied.
pub(crate) fn paths_is_occupied(
    state: &mut GameState,
    grid: Point,
    angle: i32,
    team: TeamId,
) -> bool {
    let Some(ids) = state.units_at_opt(grid).map(|units| units.to_vec()) else {
        return false;
    };

    for id in ids {
        let Some(unit) = state.unit(id) else { continue };
        if (unit.unit_type == UnitType::Submarine
            || unit.unit_type == UnitType::Infiltrator
            || unit.unit_type == UnitType::ArmouredPersonnelCarrier)
            && !unit.is_visible_to_team(team)
            && !attempt_side_step(state, id, grid, angle)
        {
            if let Some(unit) = state.unit_mut(id) {
                unit.spot_by_team(team);
                unit.set_visible_to_team(team, true);
            }
            return true;
        }
    }

    false
}

/// `UnitInfo::AttemptSideStep` (`unitinfo.cpp:3243`) — an abridged port:
/// states/engagement/speed are checked, then a neighboring cell is chosen
/// by the same rule (maximum angle to the movement direction,
/// minimum cost; for `CLNTRANS` water has priority).
pub(crate) fn attempt_side_step(
    state: &mut GameState,
    id: UnitId,
    grid: Point,
    angle: i32,
) -> bool {
    let Some(unit) = state.unit(id).cloned() else {
        return false;
    };

    if !matches!(
        unit.orders,
        UnitOrder::Await | UnitOrder::Sentry | UnitOrder::Move
    ) || is_engaged(state, &unit)
    {
        return false;
    }

    let team = unit.team;
    let team_type = state.teams[team.0 as usize].team_type;
    if unit.speed == 0 && team_type != TeamKind::Computer {
        return false;
    }

    if unit.grid != grid {
        // C++ checks the destination cell, having temporarily removed the unit from `Hash_MapHash`, and
        // on success only stops it (`BlockedOnPathRequest(true)`):
        // the actual sidestep is performed by its own order.
        let flags = unit.flags;
        state.map_hash_remove(id, unit.grid, flags);
        let cost = is_accessible_unit(state, &unit, grid, ACCESS_MODIFIER_SAME_CLASS_BLOCKS);
        state.map_hash_add(id, unit.grid, flags);

        if cost != 0 {
            if let Some(mut unit) = state.unit(id).cloned() {
                unit_order::blocked_on_path_request(&mut unit, true, state.disable_fire);
                state.write_unit(id, unit);
            }
            return true;
        }

        return false;
    }

    if unit.orders == UnitOrder::Move
        && (unit.state == UnitOrderState::InProgress || unit.state == UnitOrderState::InTransition)
    {
        return true;
    }

    let is_clntrans = unit.unit_type == UnitType::ArmouredPersonnelCarrier;
    let mut best_cost = 0i32;
    let mut best_angle = 0i32;
    let mut best_site = unit.grid;
    let mut best_is_water = false;

    for direction in 0..8 {
        let position = Point::new(
            unit.grid.x + DIRECTION_OFFSETS[direction].x,
            unit.grid.y + DIRECTION_OFFSETS[direction].y,
        );
        let mut unit_angle = (direction as i32 - angle + 8) & 0x03;
        if unit_angle > 2 {
            unit_angle = 4 - unit_angle;
        }

        if best_cost == 0 || unit_angle > best_angle {
            let flags = unit.flags;
            state.map_hash_remove(id, unit.grid, flags);
            let mut step_cost =
                is_accessible_unit(state, &unit, position, ACCESS_MODIFIER_SAME_CLASS_BLOCKS)
                    as i32;
            state.map_hash_add(id, unit.grid, flags);

            if direction & 0x01 != 0 {
                step_cost = (step_cost * 3) / 2;
            }

            if step_cost == 0 {
                continue;
            }

            if step_cost as i64 > i64::from(unit.speed) * 4 + i64::from(unit.move_fraction)
                && team_type == TeamKind::Computer
            {
                continue;
            }

            let candidate_is_water =
                is_clntrans && modified_surface_type(state, position, false) == SURFACE_TYPE_WATER;

            let is_better = if is_clntrans {
                (candidate_is_water && !best_is_water)
                    || (candidate_is_water == best_is_water
                        && (unit_angle > best_angle
                            || (unit_angle == best_angle && step_cost < best_cost)))
            } else {
                unit_angle > best_angle
            };

            if is_better {
                best_angle = unit_angle;
                best_cost = step_cost;
                best_site = position;
                best_is_water = candidate_is_water;
            }
        }
    }

    if best_cost == 0 {
        return false;
    }

    let mut unit = unit;
    if team_type == TeamKind::Computer {
        unit.speed = unit.speed.wrapping_add(((best_cost + 3) / 4) as u16);
    }

    let flags = unit.flags;
    state.map_hash_remove(id, unit.grid, flags);
    state.map_hash_add(id, best_site, flags);

    unit.grid = best_site;
    // The sidestep changes the cell, so the pixel position follows it
    // (`UnitInfo::SetPosition`, `unitinfo.cpp:1301`): a unit destroyed right after
    // the sidestep must explode on the new cell, not on the old one.
    crate::unit_order::update_grid_position(&mut unit);
    unit.path = Some(crate::unit::UnitPath::Ground(crate::unit::GroundPath {
        end_x: best_site.x,
        end_y: best_site.y,
        step_index: 0,
        steps: vec![crate::geo::PathStep::new(
            (best_site.x - grid.x) as i8,
            (best_site.y - grid.y) as i8,
        )],
    }));
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::InProgress;
    state.write_unit(id, unit);
    true
}

// ---------------------------------------------------------------------------
// SetUnitDestination
// ---------------------------------------------------------------------------

/// `Access_SetUnitDestination` (`access.cpp:67`).
///
/// Returns `true` if the cell "yields" (the unit will move away or there is a bridge), and
/// `false` if the path must be found anew.
pub(crate) fn set_unit_destination(
    state: &mut GameState,
    _unit: &UnitInfo,
    from: Point,
    to: Point,
    mode: bool,
) -> bool {
    let mut bridge = None;

    for id in state.units_at(to).to_vec() {
        let Some(other) = state.unit(id) else {
            continue;
        };
        if other.is_sea() || other.is_ground() || other.is_amphibious() {
            if other.orders == UnitOrder::Idle {
                continue;
            }

            if other.has_move_order()
                && other.state != UnitOrderState::ExecutingOrder
                && other.path.as_ref().is_some()
                && other.grid == to
                && !path_is_in_path(other, from)
            {
                return true;
            }

            return false;
        } else if other.unit_type == UnitType::Bridge {
            bridge = Some(id);
        }
    }

    if let Some(id) = bridge {
        if let Some(mut bridge_unit) = state.unit(id).cloned() {
            if bridge_unit.orders == UnitOrder::Await {
                let order_state = if mode {
                    UnitOrderState::Lower
                } else {
                    UnitOrderState::Elevate
                };
                unit_order::set_new_order_int(&mut bridge_unit, UnitOrder::Move, order_state);
                state.write_unit(id, bridge_unit);
            }
        }
        return true;
    }

    false
}

/// `GroundPath::IsInPath` (`groundpath.cpp:146`) for a relative target.
pub(crate) fn path_is_in_path(unit: &UnitInfo, grid: Point) -> bool {
    let Some(crate::unit::UnitPath::Ground(path)) = unit.path.as_ref() else {
        return false;
    };
    let mut point = Point::ZERO;
    for step in path.steps.iter().skip(path.step_index as usize) {
        if point == grid {
            return true;
        }
        point.x += i16::from(step.x);
        point.y += i16::from(step.y);
    }
    point == grid
}
