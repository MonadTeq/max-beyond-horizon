//! `TaskManageBuildings::FindDefenseSite` (`taskmanagebuildings.cpp:2675-2752`)
//! with its `MarkDefenseSites` (`:1501-1557`) and `ClearDefenseSites`
//! (`:1559-1600`) passes.
//!
//! A defensive turret is not placed by the ordinary building score: the oracle
//! marks an access map with a ring around every own building (and radar), stamps
//! fresh rings low, decrements the cells already covered by the fire range
//! (`ATTRIB_RANGE`) of standing or planned turrets of the same type, and picks
//! the free safe cell with the highest remaining mark. That is what makes
//! consecutive turrets spread into a uniform ring instead of chaining diagonally
//! along the connectivity gradient.
//!
//! Owner task 2026-12-19: the building classes carry a priority on top of the
//! oracle's equal weight — mines highest, factories second, and ecospheres join
//! the mine tier in a `VICTORY_TYPE_SCORE` game. This is a deliberate deviation
//! (the oracle marks every building `5`, radar `6`); it only re-orders otherwise
//! valid ring cells and never invents a site outside the ring.

use super::*;

use crate::ai::tasks::create::site_marking::{
    clear_building_areas, limit_block_size, AreaMap, AREA_BLOCKED, AREA_BUILT_IN, AREA_FREE,
    AREA_RESERVED,
};
use crate::ai::tasks::create::site_units::occupancy_units;
use crate::ai::tasks::create::{is_safe_site, is_valid_building_site};
use crate::ai::threat::approximate_distance_points;
use crate::ai::ZoneWalker;
use crate::enums::{unit_flags, VictoryType};
use crate::geo::{MAP_HEIGHT, MAP_WIDTH};
use crate::unit_values::ATTRIB_RANGE;

/// Whether the type is one of the four stationary defensive weapons the oracle
/// routes through `FindDefenseSite` (`taskmanagebuildings.cpp:2760-2768`).
pub(crate) fn is_defense_structure(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::GunTurret | UnitType::Artillery | UnitType::MissileLauncher | UnitType::AntiAir
    )
}

/// Priority bonus of a building's defense ring (deliberate owner deviation).
///
/// Mines are the first tier; in a Score game ecospheres join them (colonists are
/// the score). Factories are the second tier; every other structure keeps the
/// oracle's base weight. Radar keeps its oracle `+1`.
fn defense_priority_bonus(unit_type: UnitType, victory_type: VictoryType) -> i32 {
    let score_game = victory_type == VictoryType::Score;

    if unit_type == UnitType::MiningStation || (score_game && unit_type == UnitType::EcoSphere) {
        4
    } else if crate::production::is_factory(unit_type) {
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
    unit_type == UnitType::Radar
        || crate::access::unit_type_flags(unit_type) & unit_flags::BUILDING != 0
}

/// The footprint rectangle of an own unit (`UnitInfo::GetBounds`).
fn unit_bounds(unit: &crate::unit::UnitInfo) -> (i32, i32, i32, i32) {
    let size = if unit.is_quad() { 2 } else { 1 };
    let ulx = i32::from(unit.grid.x);
    let uly = i32::from(unit.grid.y);

    (ulx, uly, ulx + size, uly + size)
}

/// `TaskManageBuildings::MarkDefenseSites` (`taskmanagebuildings.cpp:1501`).
fn mark_defense_sites(
    manager_kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    task: Option<u32>,
    value: i32,
    construction_map: &mut AreaMap,
    access_map: &mut [i32],
) {
    let victory_type = ctx.world.victory_type;

    for unit_id in manager_units(manager_kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if !is_defense_anchor(unit.unit_type) {
            continue;
        }

        let (ulx, uly, lrx, lry) = unit_bounds(&unit);

        construction_map.fill(ulx - 2, uly - 2, lrx + 2, lry + 2, AREA_RESERVED);
        construction_map.fill(ulx - 1, uly - 1, lrx + 1, lry + 1, AREA_BLOCKED);

        let ulx = (ulx - 2).max(0);
        let uly = (uly - 2).max(0);
        let lrx = (lrx + 2).min(i32::from(MAP_WIDTH));
        let lry = (lry + 2).min(i32::from(MAP_HEIGHT));
        let access_value = defense_ring_value(unit.unit_type, victory_type, value);

        for x in ulx..lrx {
            for y in uly..lry {
                if let Some(index) = ctx.world.map.index(x as i16, y as i16) {
                    access_map[index] = access_value;
                }
            }
        }
    }

    for task_id in manager_tasks(manager_kind) {
        if Some(task_id) == task {
            continue;
        }

        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if !planned.kind.is_actively_building() {
            continue;
        }

        let Some(planned_type) = planned.kind.create_unit_type() else {
            continue;
        };

        if !is_defense_anchor(planned_type) {
            continue;
        }

        let bounds = ctx.tm.task_get_bounds(ctx.world, task_id);
        let ulx = (bounds.ulx - 1).max(0);
        let uly = (bounds.uly - 1).max(0);
        let lrx = (bounds.lrx + 1).min(i32::from(MAP_WIDTH));
        let lry = (bounds.lry + 1).min(i32::from(MAP_HEIGHT));
        let access_value = defense_ring_value(planned_type, victory_type, value);

        construction_map.fill(
            bounds.ulx - 1,
            bounds.uly - 1,
            bounds.lrx + 1,
            bounds.lry + 1,
            AREA_BLOCKED,
        );

        for x in ulx..lrx {
            for y in uly..lry {
                if let Some(index) = ctx.world.map.index(x as i16, y as i16) {
                    access_map[index] = access_value;
                }
            }
        }
    }
}

/// `TaskManageBuildings::ClearDefenseSites` (`taskmanagebuildings.cpp:1559`): a
/// cell inside the fire range (`ATTRIB_RANGE`) of an existing turret of the same
/// type (and of a planned turret at or below the request priority) loses one mark.
fn clear_defense_sites(
    manager_kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    team: TeamId,
    unit_type: UnitType,
    task: Option<u32>,
    task_priority: u16,
    access_map: &mut [i32],
) {
    for unit_id in manager_units(manager_kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.unit_type != unit_type {
            continue;
        }

        let range = unit.base_values.get_attribute(ATTRIB_RANGE);

        for cell in ZoneWalker::cells(unit.grid, range) {
            if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                if access_map[index] > 0 {
                    access_map[index] -= 1;
                }
            }
        }
    }

    for task_id in manager_tasks(manager_kind) {
        if Some(task_id) == task {
            continue;
        }

        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if planned.kind.create_unit_type() != Some(unit_type)
            || planned.compare_priority(ctx.world, task_priority) > 0
        {
            continue;
        }

        let range = ctx.world.team_units[team.0 as usize]
            .current_unit_values(unit_type as u16)
            .get_attribute(ATTRIB_RANGE);
        let position = planned.determine_position(ctx.world);

        for cell in ZoneWalker::cells(position, range) {
            if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                if access_map[index] > 0 {
                    access_map[index] -= 1;
                }
            }
        }
    }
}

/// `TaskManageBuildings::FindDefenseSite` (`taskmanagebuildings.cpp:2675`).
///
/// `task` is the searching `TaskCreateBuilding` (its own footprint is not a
/// blocker and its priority is not cleared), `task_priority` its priority and
/// `value` the base access-map mark (the assistant uses `1`, the regular plan
/// `5`, as the oracle does). `None` when no safe ring cell exists.
pub(crate) fn find_defense_site(
    manager_kind: &TaskKind,
    ctx: &mut TaskCtx<'_>,
    team: TeamId,
    unit_type: UnitType,
    task: Option<u32>,
    task_priority: u16,
    value: i32,
) -> Option<Point> {
    let cargo_demand = match manager_kind {
        TaskKind::ManageBuildings { cargo_demand, .. } => *cargo_demand,
        _ => Cargo::init(),
    };
    let planned = crate::ai::tasks::create::planned_build_footprints(ctx.tm, team, task);
    let active = crate::ai::tasks::create::active_build_footprints(ctx.tm, team, task);

    let mut construction_map = AreaMap::new();
    let mut access_map = vec![0i32; crate::geo::MAP_TILES];

    mark_defense_sites(
        manager_kind,
        ctx,
        task,
        value,
        &mut construction_map,
        &mut access_map,
    );

    // `ClearBuildingAreas`: own structures (and live site decals) are obstacles.
    let occupancy = occupancy_units(ctx.world, team);
    clear_building_areas(&mut construction_map, ctx.world, &occupancy);

    // `ClearPlannedBuildings`: the other plans' footprints are committed.
    for (site, size) in &planned {
        construction_map.fill(
            i32::from(site.x),
            i32::from(site.y),
            i32::from(site.x) + i32::from(*size),
            i32::from(site.y) + i32::from(*size),
            AREA_BUILT_IN,
        );
    }

    let _ = &active;
    limit_block_size(
        &mut construction_map,
        i32::from(crate::production::footprint(unit_type)),
    );

    clear_defense_sites(
        manager_kind,
        ctx,
        team,
        unit_type,
        task,
        task_priority,
        &mut access_map,
    );

    if matches!(unit_type, UnitType::GunTurret | UnitType::Artillery) {
        clear_defense_sites(
            manager_kind,
            ctx,
            team,
            UnitType::MissileLauncher,
            task,
            task_priority,
            &mut access_map,
        );
    }

    let target_location = ctx.world.ai.players[team.0 as usize].get_target_location();
    let mut best_value = 1i32;
    let mut minimum_distance = i32::MAX;
    let mut result: Option<Point> = None;
    let size = crate::production::footprint(unit_type);

    for x in 1..i32::from(MAP_WIDTH) - 1 {
        for y in 1..i32::from(MAP_HEIGHT) - 1 {
            let location = Point::new(x as i16, y as i16);
            let Some(index) = ctx.world.map.index(location.x, location.y) else {
                continue;
            };
            let access_value = access_map[index];

            if access_value < best_value || construction_map.marker(location) >= AREA_FREE {
                continue;
            }

            let distance = approximate_distance_points(location, target_location);

            if result.is_none() || access_value > best_value || distance < minimum_distance {
                let allowed: Vec<UnitId> = Vec::new();

                if !is_valid_building_site(ctx.world, team, unit_type, location)
                    || !crate::production::site_is_free_except(
                        ctx.world, team, unit_type, location, &allowed,
                    )
                    || planned.iter().any(|(planned_site, planned_size)| {
                        crate::production::footprints_overlap(
                            location,
                            size,
                            *planned_site,
                            *planned_size,
                        )
                    })
                    || !is_safe_site(
                        ctx.world,
                        &construction_map,
                        unit_type,
                        location,
                        cargo_demand,
                    )
                {
                    continue;
                }

                result = Some(location);
                minimum_distance = distance;
                best_value = access_value;
            }
        }
    }

    // `FindDefenseSite` removes a not-yet-building bridge plan on the chosen
    // cell (the turret takes the crossing cell).
    if let Some(site) = result {
        for task_id in manager_tasks(manager_kind) {
            let Some(planned) = ctx.tm.task(task_id) else {
                continue;
            };

            if planned.kind.create_unit_type() != Some(UnitType::Bridge)
                || planned.kind.is_actively_building()
            {
                continue;
            }

            let position = planned.determine_position(ctx.world);

            if position == site {
                ctx.tm.task_remove_self(ctx.world, task_id);
            }
        }
    }

    result
}

#[cfg(test)]
#[path = "defense_tests.rs"]
mod tests;
