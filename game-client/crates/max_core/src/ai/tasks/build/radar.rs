//! `TaskManageBuildings::EvaluateNeedForRadar` / `FindSiteForRadar`
//! (`taskmanagebuildings.cpp:1602-1725`, `:2627-2668`).
//!
//! The oracle marks an `AccessMap` with the radar scan rings of every armed
//! building that no standing or planned radar covers, clears the areas near
//! buildings and the danger cells, and picks the marked cell with the lowest
//! `(255 - mark) << 16 + approximate distance to the base` score.
//!
//! The port keeps the marking as a local grid: the oracle's `AccessMap` is not
//! ported as a persistent structure (P7), and the radar search is its only
//! consumer here. All helpers follow the C++ iteration order, so the chosen
//! site is deterministic.
//!
//! Oracle: `taskmanagebuildings.cpp:1425-1725`, `:2627-2668`;
//! `zonewalker.cpp`; `access.cpp:386` (`Access_GetApproximateDistance`).

use super::*;

use crate::ai::task::Task;
use crate::ai::tasks::create_building_state;
use crate::ai::threat::approximate_distance_points;
use crate::ai::ZoneWalker;
use crate::enums::{unit_flags, CautionLevel, Surface};
use crate::geo::{MAP_HEIGHT, MAP_TILES, MAP_WIDTH};
use crate::unit_values::{ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_RANGE, ATTRIB_SCAN};

/// `TaskManageBuildings_IsSiteValuable` (`taskmanagebuildings.cpp:71`): the team
/// has surveyed the cell and the deposit amount is at least 8 of 16.
fn is_site_valuable(world: &crate::game::GameState, team: TeamId, site: Point) -> bool {
    if world.map.index(site.x, site.y).is_none() {
        return false;
    }

    let entry = world.map.resource_at(site.x, site.y);

    entry.is_visible_to(team.0) && entry.amount() >= 8
}

/// `Access_GetModifiedSurfaceType` without the `mode` parameter: a bridge or
/// water platform turns a water/coast cell into land.
fn modified_surface_is_air(world: &crate::game::GameState, cover: &[bool], site: Point) -> bool {
    let Some(index) = world.map.index(site.x, site.y) else {
        return false;
    };

    let mut surface = world.map.surface.get(site.x, site.y);

    if (surface == Surface::WATER || surface == Surface::COAST) && cover[index] {
        surface = Surface::LAND;
    }

    surface == Surface::AIR
}

/// Cells covered by a bridge or water platform (`Access_GetModifiedSurfaceType`).
fn ground_cover_cells(world: &crate::game::GameState) -> Vec<bool> {
    let mut cover = vec![false; MAP_TILES];

    for id in world.unit_list(UnitListKind::GroundCover) {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if !matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge) {
            continue;
        }

        let size = if unit.is_quad() { 2 } else { 1 };

        for y in unit.grid.y..unit.grid.y + size {
            for x in unit.grid.x..unit.grid.x + size {
                if let Some(index) = world.map.index(x, y) {
                    cover[index] = true;
                }
            }
        }
    }

    cover
}

/// The team's current radar scan (`UnitsManager_TeamInfo[team]...RADAR`
/// `ATTRIB_SCAN`).
fn radar_scan_current(world: &crate::game::GameState, team: TeamId) -> i32 {
    world.team_units[team.0 as usize]
        .current_unit_values(UnitType::Radar as u16)
        .get_attribute(ATTRIB_SCAN)
}

/// Whether some standing or planned radar already covers `site` for a weapon
/// of `unit_range` (`TaskManageBuildings::IsSiteWithinRadarRange`,
/// `taskmanagebuildings.cpp:1602`).
fn site_within_radar_range(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    team: TeamId,
    site: Point,
    unit_range: i32,
    task: Option<u32>,
) -> bool {
    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.unit_type != UnitType::Radar {
            continue;
        }

        let distance = unit.base_values.get_attribute(ATTRIB_SCAN) - unit_range;
        let dx = i32::from(site.x) - i32::from(unit.grid.x);
        let dy = i32::from(site.y) - i32::from(unit.grid.y);

        if dx * dx + dy * dy <= distance * distance {
            return true;
        }
    }

    let current_scan = radar_scan_current(ctx.world, team);

    for task_id in manager_tasks(kind) {
        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if planned.kind.create_unit_type() != Some(UnitType::Radar) || Some(planned.id) == task {
            continue;
        }

        let distance = current_scan - unit_range;
        let position = planned.determine_position(ctx.world);
        let dx = i32::from(position.x) - i32::from(site.x);
        let dy = i32::from(position.y) - i32::from(site.y);

        if dx * dx + dy * dy <= distance * distance {
            return true;
        }
    }

    false
}

/// `TaskCreateBuilding::HasCommittedToSite` (`taskcreatebuilding.cpp:1458`).
fn has_committed_to_site(task: &Task) -> bool {
    let TaskKind::CreateBuilding {
        unit_type,
        op_state,
        tasks,
        needs_water_platforms,
        ..
    } = &task.kind
    else {
        return false;
    };

    if matches!(
        unit_type,
        UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge | UnitType::MiningStation
    ) {
        return true;
    }

    if *op_state == create_building_state::SITE_BLOCKED
        || *op_state == create_building_state::EVALUATING_SITE
    {
        return false;
    }

    *op_state >= create_building_state::MOVING_TO_SITE
        || !tasks.is_empty()
        || *needs_water_platforms
}

/// A cell rectangle in the C++ `Rect` convention (`lrx`/`lry` exclusive).
struct RadarRect {
    ulx: i32,
    uly: i32,
    lrx: i32,
    lry: i32,
}

impl RadarRect {
    /// `UnitInfo::GetBounds` for an own unit.
    fn of_unit(unit: &crate::unit::UnitInfo) -> Self {
        let size = if unit.is_quad() { 2 } else { 1 };

        Self {
            ulx: i32::from(unit.grid.x),
            uly: i32::from(unit.grid.y),
            lrx: i32::from(unit.grid.x) + size,
            lry: i32::from(unit.grid.y) + size,
        }
    }

    /// Expands the rectangle by `border` cells.
    fn expand(&mut self, border: i32) {
        self.ulx -= border;
        self.uly -= border;
        self.lrx += border;
        self.lry += border;
    }

    /// `TaskManageBuildings::ClearAreasNearBuildings` (`:1425`).
    fn clear(&self, access_map: &mut [i32]) {
        let bounds = RadarRect {
            ulx: 0,
            uly: 0,
            lrx: i32::from(MAP_WIDTH),
            lry: i32::from(MAP_HEIGHT),
        };

        for x in self.ulx..self.lrx {
            for y in self.uly..self.lry {
                if x >= bounds.ulx && y >= bounds.uly && x < bounds.lrx && y < bounds.lry {
                    let index = y as usize * MAP_WIDTH as usize + x as usize;
                    access_map[index] = 0;
                }
            }
        }
    }
}

/// `TaskManageBuildings::ClearAreasNearBuildings` (`taskmanagebuildings.cpp:1425`).
fn clear_areas_near_buildings(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    access_map: &mut [i32],
    area_expanse: i32,
    task: Option<u32>,
) {
    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if matches!(
            unit.unit_type,
            UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge
        ) {
            continue;
        }

        let unit_size = if unit.flags & unit_flags::BUILDING != 0 {
            area_expanse
        } else {
            1
        };

        let mut bounds = RadarRect::of_unit(&unit);
        bounds.expand(unit_size);
        bounds.clear(access_map);
    }

    for task_id in manager_tasks(kind) {
        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if Some(planned.id) == task || !has_committed_to_site(planned) {
            continue;
        }

        let Some(unit_type) = planned.kind.create_unit_type() else {
            continue;
        };

        if matches!(
            unit_type,
            UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge
        ) {
            continue;
        }

        let unit_size = if crate::access::unit_type_flags(unit_type) & unit_flags::BUILDING != 0 {
            area_expanse
        } else {
            1
        };

        let bounds = ctx.tm.task_get_bounds(ctx.world, task_id);
        let mut rect = RadarRect {
            ulx: bounds.ulx,
            uly: bounds.uly,
            lrx: bounds.lrx,
            lry: bounds.lry,
        };
        rect.expand(unit_size);
        rect.clear(access_map);
    }
}

/// `TaskManageBuildings::EvaluateDangers` (`taskmanagebuildings.cpp:1486`):
/// clears every cell whose damage potential for the Engineer risk group is
/// positive.
fn evaluate_dangers(world: &crate::game::GameState, team: TeamId, access_map: &mut [i32]) {
    let risk_level = crate::ai::threat::ThreatMap::get_risk_level_for_type(UnitType::Engineer);
    let mut map = crate::ai::strategy::build_threat_map(
        world,
        team,
        risk_level,
        CautionLevel::AvoidAllDamage,
    );
    let armor = crate::base_unit_values(UnitType::Engineer).get_attribute(ATTRIB_ARMOR);
    map.update(armor);

    for (index, damage) in map.damage_potential_map.iter().enumerate() {
        if *damage > 0 {
            access_map[index] = 0;
        }
    }
}

/// `TaskManageBuildings::UpdateAccessMap` (`taskmanagebuildings.cpp:1637`):
/// clears the area already covered by standing and planned radars.
fn update_access_map(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    team: TeamId,
    access_map: &mut [i32],
    task: Option<u32>,
) {
    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.unit_type != UnitType::Radar {
            continue;
        }

        let range = unit.base_values.get_attribute(ATTRIB_SCAN) / 2;

        for cell in ZoneWalker::cells(unit.grid, range) {
            if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                access_map[index] = 0;
            }
        }
    }

    let current_scan = radar_scan_current(ctx.world, team);

    for task_id in manager_tasks(kind) {
        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if planned.kind.create_unit_type() != Some(UnitType::Radar) || Some(planned.id) == task {
            continue;
        }

        let position = planned.determine_position(ctx.world);

        for cell in ZoneWalker::cells(position, current_scan / 2) {
            if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                access_map[index] = 0;
            }
        }
    }
}

/// `TaskManageBuildings::EvaluateNeedForRadar` (`taskmanagebuildings.cpp:1664`).
///
/// Returns the marked map when at least one armed building (standing or under
/// construction) is not covered by a radar, keeping the oracle's post-marking
/// passes in the same order.
fn evaluate_need_for_radar(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    team: TeamId,
    task: Option<u32>,
) -> Option<Vec<i32>> {
    let unit_scan = radar_scan_current(ctx.world, team);
    let cover = ground_cover_cells(ctx.world);
    let mut access_map = vec![0i32; MAP_TILES];
    let mut radar_needed = false;

    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.base_values.get_attribute(ATTRIB_ATTACK) <= 0 {
            continue;
        }

        let position = unit.grid;
        let unit_range = unit.base_values.get_attribute(ATTRIB_RANGE);

        if site_within_radar_range(kind, ctx, team, position, unit_range, task) {
            continue;
        }

        radar_needed = true;

        for cell in ZoneWalker::cells(position, unit_scan - unit_range) {
            if !is_site_valuable(ctx.world, team, cell)
                && !modified_surface_is_air(ctx.world, &cover, cell)
            {
                if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                    access_map[index] += 1;
                }
            }
        }
    }

    for task_id in manager_tasks(kind) {
        let Some(planned) = ctx.tm.task(task_id) else {
            continue;
        };

        if !planned.kind.is_actively_building() {
            continue;
        }

        let Some(unit_type) = planned.kind.create_unit_type() else {
            continue;
        };

        let unit_values =
            ctx.world.team_units[team.0 as usize].current_unit_values(unit_type as u16);

        if unit_values.get_attribute(ATTRIB_ATTACK) <= 0 {
            continue;
        }

        let position = planned.determine_position(ctx.world);
        let unit_range = unit_values.get_attribute(ATTRIB_RANGE);

        if site_within_radar_range(kind, ctx, team, position, unit_range, task) {
            continue;
        }

        radar_needed = true;

        for cell in ZoneWalker::cells(position, unit_scan - unit_range) {
            if !is_site_valuable(ctx.world, team, cell)
                && !modified_surface_is_air(ctx.world, &cover, cell)
            {
                if let Some(index) = ctx.world.map.index(cell.x, cell.y) {
                    access_map[index] += 1;
                }
            }
        }
    }

    if !radar_needed {
        return None;
    }

    clear_areas_near_buildings(kind, ctx, &mut access_map, 2, task);
    evaluate_dangers(ctx.world, team, &mut access_map);
    update_access_map(kind, ctx, team, &mut access_map, task);

    Some(access_map)
}

/// `TaskManageBuildings::FindSiteForRadar` (`taskmanagebuildings.cpp:2627`).
///
/// Scans the map column by column (`x` outer, `y` inner — the oracle's loop
/// order), keeping the first cell of the lowest `(255 - mark) << 16 +
/// approximate distance to the building site` score.
pub(crate) fn find_site_for_radar(
    kind: &TaskKind,
    ctx: &TaskCtx<'_>,
    team: TeamId,
    task: Option<u32>,
    building_site: Point,
) -> Option<Point> {
    let access_map = evaluate_need_for_radar(kind, ctx, team, task)?;
    let mut best: Option<(i32, Point)> = None;

    for x in 1..i32::from(MAP_WIDTH) - 1 {
        for y in 1..i32::from(MAP_HEIGHT) - 1 {
            let value = access_map[y as usize * MAP_WIDTH as usize + x as usize];

            if value == 0 {
                continue;
            }

            let location = Point::new(x as i16, y as i16);
            let score =
                ((255 - value) << 16) + approximate_distance_points(location, building_site);

            if best.is_none_or(|(best_score, _)| score < best_score) {
                best = Some((score, location));
            }
        }
    }

    best.map(|(_, site)| site)
}

/// The site search of a building task: a radar asks the manager for the
/// need-based radar site (`TaskManageBuildings::ChangeSite` /
/// `FindSiteForRadar`, `taskmanagebuildings.cpp:2760-2762`), every other type
/// uses the generic site search.
pub(crate) fn find_site_for_task(
    ctx: &mut TaskCtx<'_>,
    team: TeamId,
    unit_type: UnitType,
    origin: Point,
    planned: &[(Point, i16)],
    active_planned: &[(Point, i16, UnitType)],
    allowed: &[UnitId],
    manager: Option<u32>,
    task: u32,
) -> Option<Point> {
    let cargo_demand = manager
        .and_then(|manager_id| ctx.tm.task(manager_id))
        .and_then(|manager| match &manager.kind {
            TaskKind::ManageBuildings { cargo_demand, .. } => Some(*cargo_demand),
            _ => None,
        })
        .unwrap_or_else(Cargo::init);

    if unit_type == UnitType::Radar {
        if let Some(manager_id) = manager {
            let manager_kind = ctx
                .tm
                .task(manager_id)
                .map(|manager| manager.kind.clone())?;
            let site_base = manager_site(&manager_kind)?;

            return find_site_for_radar(&manager_kind, ctx, team, Some(task), site_base);
        }
    }

    if is_defense_structure(unit_type) {
        if let Some(manager_id) = manager {
            let manager_kind = ctx
                .tm
                .task(manager_id)
                .map(|manager| manager.kind.clone())?;
            let priority = ctx
                .tm
                .task(task)
                .map(|current| current.get_priority(ctx.world))
                .unwrap_or(crate::ai::task::TASK_PRIORITY_BUILDING_DEFENSE);

            return find_defense_site(&manager_kind, ctx, team, unit_type, Some(task), priority, 5);
        }
    }

    crate::ai::tasks::create::find_build_site_for_task(
        ctx.world,
        team,
        unit_type,
        origin,
        planned,
        active_planned,
        allowed,
        cargo_demand,
    )
}
