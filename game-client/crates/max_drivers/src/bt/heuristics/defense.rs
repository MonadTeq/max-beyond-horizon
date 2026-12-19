//! Defense-site scoring: the fire-coverage search of
//! `TaskManageBuildings::FindDefenseSite` (`taskmanagebuildings.cpp:2675-2752`)
//! with `MarkDefenseSites` (`:1501-1557`) and `ClearDefenseSites` (`:1559-1600`).
//!
//! The tree's ordinary building score (`E_build`, `scoring.rs`) ranks a cell by
//! connectivity and distance to the hub, which chained turrets diagonally. This
//! module restores the oracle's rule: mark a ring around every own building and
//! radar, decrement the cells already covered by the fire range (`ATTRIB_RANGE`)
//! of standing or planned turrets of the same type (and, for `GunTurret` /
//! `Artillery`, also `MissileLauncher`), and pick the highest-marked free cell.
//!
//! Owner task 2026-12-19: mines are the first defense priority, factories the
//! second, and ecospheres join the mine tier in a `VICTORY_TYPE_SCORE` game.
//! This is a deliberate deviation from the oracle's equal building mark; it only
//! re-orders ring cells and never leaves the ring.

use super::scoring::{blocked_unit_cells, flat_for_search, own_exit_cells};
use super::*;

use max_core::ai::ZoneWalker;
use max_core::enums::VictoryType;
use max_core::geo::{MAP_HEIGHT, MAP_TILES, MAP_WIDTH};

/// Base access-map mark of a building ring (`FindDefenseSite`'s `value = 5`).
pub const DEFENSE_SITE_VALUE: i32 = 5;

/// The four stationary defensive weapons routed through `FindDefenseSite`
/// (`taskmanagebuildings.cpp:2760-2768`).
pub fn is_defense_structure(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::GunTurret | UnitType::Artillery | UnitType::MissileLauncher | UnitType::AntiAir
    )
}

/// Priority bonus of a building's defense ring (deliberate owner deviation).
fn defense_priority_bonus(unit_type: UnitType, victory_type: VictoryType) -> i32 {
    let score_game = victory_type == VictoryType::Score;

    if unit_type == UnitType::MiningStation || (score_game && unit_type == UnitType::EcoSphere) {
        4
    } else if is_factory(unit_type) {
        2
    } else {
        0
    }
}

/// The access-map weight of one building/radar ring (`MarkDefenseSites`).
fn defense_ring_value(unit_type: UnitType, victory_type: VictoryType, base: i32) -> i32 {
    if unit_type == UnitType::Radar {
        base + 1
    } else {
        base + defense_priority_bonus(unit_type, victory_type)
    }
}

/// `unit.flags & BUILDING` or `RADAR` — the two classes `MarkDefenseSites` marks.
fn is_defense_anchor(unit_type: UnitType) -> bool {
    unit_type == UnitType::Radar || unit_flags_for(unit_type) & unit_flags::BUILDING != 0
}

/// Stamp the access map around one anchor of the building footprint size.
fn stamp_ring(access: &mut [i32], origin: Point, size: i16, border: i16, value: i32) {
    let ulx = (i32::from(origin.x) - i32::from(border)).max(0);
    let uly = (i32::from(origin.y) - i32::from(border)).max(0);
    let lrx = (i32::from(origin.x) + i32::from(size) + i32::from(border)).min(i32::from(MAP_WIDTH));
    let lry =
        (i32::from(origin.y) + i32::from(size) + i32::from(border)).min(i32::from(MAP_HEIGHT));

    for x in ulx..lrx {
        for y in uly..lry {
            let index = y as usize * MAP_WIDTH as usize + x as usize;

            if index < access.len() {
                access[index] = value;
            }
        }
    }
}

/// The access map of one defense-site search: building rings and the fire-range
/// decrement of the standing and planned turrets.
fn defense_access_map(
    view: &PlayerView,
    unit_type: UnitType,
    planned: &[(UnitType, Point)],
) -> Vec<i32> {
    let victory_type = view.phase.victory_type;
    let mut access = vec![0i32; MAP_TILES];

    // `MarkDefenseSites` building loop: every own building (and radar) stamps its
    // `±2` ring; the `±1` ring is blocked on the construction map only.
    for unit in &view.own_units {
        if !is_defense_anchor(unit.unit_type) {
            continue;
        }

        let value = defense_ring_value(unit.unit_type, victory_type, DEFENSE_SITE_VALUE);
        stamp_ring(
            &mut access,
            unit.grid,
            footprint(unit.unit_type).max(1),
            2,
            value,
        );
    }

    // `MarkDefenseSites` tasks loop: a plan under construction marks its `±1` ring.
    for (planned_type, site) in planned {
        if !is_defense_anchor(*planned_type) {
            continue;
        }

        let value = defense_ring_value(*planned_type, victory_type, DEFENSE_SITE_VALUE);
        stamp_ring(
            &mut access,
            *site,
            footprint(*planned_type).max(1),
            1,
            value,
        );
    }

    // `ClearDefenseSites`: decrement the cells inside the fire range of every
    // standing or planned turret that shares or outranks the request.
    let mut cleared = [unit_type; 2];
    let clear_count = if matches!(unit_type, UnitType::GunTurret | UnitType::Artillery) {
        cleared[1] = UnitType::MissileLauncher;
        2
    } else {
        1
    };

    for clear_type in &cleared[..clear_count] {
        for unit in &view.own_units {
            if unit.unit_type != *clear_type {
                continue;
            }

            let range = base_unit_values(*clear_type).get_attribute(ATTRIB_RANGE);

            for cell in ZoneWalker::cells(unit.grid, range) {
                if let Some(index) = in_bounds_index(cell) {
                    if access[index] > 0 {
                        access[index] -= 1;
                    }
                }
            }
        }

        for (planned_type, site) in planned {
            if planned_type != clear_type {
                continue;
            }

            let range = base_unit_values(*clear_type).get_attribute(ATTRIB_RANGE);

            for cell in ZoneWalker::cells(*site, range) {
                if let Some(index) = in_bounds_index(cell) {
                    if access[index] > 0 {
                        access[index] -= 1;
                    }
                }
            }
        }
    }

    access
}

fn in_bounds_index(cell: Point) -> Option<usize> {
    if cell.x < 0 || cell.y < 0 || cell.x >= MAP_WIDTH || cell.y >= MAP_HEIGHT {
        return None;
    }

    Some(cell.index())
}

/// The site `FindDefenseSite` picks: highest access mark, then the smallest
/// approximate distance to the target location (the oracle's `GetTargetLocation`
/// fallback is the map centre; the BT has no target location), then cell order.
pub fn best_defense_site(
    view: &PlayerView,
    unit_type: UnitType,
    ignore: Option<UnitId>,
) -> Option<Point> {
    best_defense_site_with(view, unit_type, ignore, &[])
}

/// [`best_defense_site`] with the committed construction plans of the same turn.
pub fn best_defense_site_with(
    view: &PlayerView,
    unit_type: UnitType,
    ignore: Option<UnitId>,
    planned: &[(UnitType, Point)],
) -> Option<Point> {
    let size = unit_footprint(unit_type);
    let access = defense_access_map(view, unit_type, planned);
    let blocked = blocked_unit_cells(view, ignore);
    let exits = own_exit_cells(view);
    let target = Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2);
    let mut best_value = 1i32;
    let mut minimum_distance = i32::MAX;
    let mut result: Option<Point> = None;

    for x in 1..i32::from(MAP_WIDTH) - 1 {
        for y in 1..i32::from(MAP_HEIGHT) - 1 {
            let location = Point::new(x as i16, y as i16);
            let Some(index) = in_bounds_index(location) else {
                continue;
            };
            let access_value = access[index];

            if access_value < best_value || access_value == 0 {
                continue;
            }

            let distance = max_core::access::approximate_distance_points(location, target);

            if result.is_none() || access_value > best_value || distance < minimum_distance {
                if !flat_for_search(view, location, size, &blocked, &exits)
                    || blocks_factory_clearance(view, location, size, false)
                {
                    continue;
                }

                result = Some(location);
                best_value = access_value;
                minimum_distance = distance;
            }
        }
    }

    result
}
