//! The construction-map spacing pass of the oracle's site search.
//!
//! Oracle: `TaskManageBuildings::MarkMiningAreas` (`taskmanagebuildings.cpp:162-197`)
//! and `TaskManageBuildings::MarkBuildingAreas` (`:199-259`), plus the unit and plan
//! obstacle clearing that runs right after them (`ClearBuildingAreas` `:261-318`,
//! `ClearPlannedBuildings` `:352-374`). The port's site search used to consider every
//! free cell in the radius, so a mine could be planned on any deposit and a building
//! on any free tile; the oracle first builds an `AccessMap`-style construction board
//! and only accepts **marked** cells as candidate anchors:
//!
//! * `MARKER < AREA_FREE` is the candidate-anchor predicate (`EvaluateSite`
//!   `taskmanagebuildings.cpp:850`); ordinary empty land stays `AREA_FREE` and is not
//!   an anchor at all.
//! * A mine's anchors are the `AREA_RESERVED` cells around deposits. While the team
//!   has no `MININGST`, every surveyed deposit gets a reserve; once a mine exists,
//!   only deposits within the ten-cell margin of an existing building are kept
//!   (`MarkMiningAreas` `:184-194`) — this is what keeps the following mines close to
//!   the base instead of scattering them over the map.
//! * Other buildings get the oracle's cross-shaped `AREA_RESERVED` placement bands
//!   around every own structure, cleared near the structure itself and blocked on the
//!   structure's own lines (`MarkBuildingAreas` `:202-259`). New buildings therefore
//!   fill the base's marked grid instead of choosing arbitrary free tiles.
//!
//! The port's site search still adds its own validity checks (accessibility, units,
//! other plans) and the connected-site preference; the marking only replaces the
//! "any free cell" candidate set and the oracle's marker penalties.
//!
//! Deliberate simplification: the oracle's terrain conversion of
//! `ClearPlannedBuildings` (water/coast/air markers) and the `LimitBlockSize` pass are
//! not ported here; the port's accessibility check already rejects unusable terrain,
//! and the requested spacing marking (`MarkMiningAreas`/`MarkBuildingAreas`) is
//! independent of them.

use crate::access;
use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::team::TeamId;
use crate::unit::{Rect, UnitListKind};

/// `AREA_BLOCKED` (`taskmanagebuildings.cpp:50`).
pub(crate) const AREA_BLOCKED: u16 = 0x0;
/// `AREA_RESERVED` (`:51`).
pub(crate) const AREA_RESERVED: u16 = 0x1;
/// `AREA_WATER_BLOCKED` (`:52`).
const AREA_WATER_BLOCKED: u16 = 0x2;
/// `AREA_WATER_RESERVED` (`:53`).
const AREA_WATER_RESERVED: u16 = 0x3;
/// `AREA_FREE` (`:54`).
pub(crate) const AREA_FREE: u16 = 0x4;
/// `AREA_BUILT_IN` (`:59`).
const AREA_BUILT_IN: u16 = 0x9;

/// The per-call construction board of one site search (`CreateMap`, `:142`).
pub(crate) struct AreaMap {
    cells: Vec<u16>,
}

impl AreaMap {
    fn new() -> Self {
        Self {
            cells: vec![AREA_FREE; crate::geo::MAP_TILES],
        }
    }

    /// `construction_map[x][y]`; off the map reads `AREA_FREE`.
    pub(crate) fn marker(&self, site: Point) -> u16 {
        if site.x < 0
            || site.y < 0
            || site.x >= crate::geo::MAP_WIDTH
            || site.y >= crate::geo::MAP_HEIGHT
        {
            return AREA_FREE;
        }

        self.cells[site.index()]
    }

    fn set(&mut self, site: Point, value: u16) {
        if site.x >= 0
            && site.y >= 0
            && site.x < crate::geo::MAP_WIDTH
            && site.y < crate::geo::MAP_HEIGHT
        {
            self.cells[site.index()] = value;
        }
    }

    /// `TaskManageBuildings::FillMap` (`:128-140`) — the rectangle is
    /// `[ulx, lrx) × [uly, lry)`, clamped to the map.
    fn fill(&mut self, ulx: i32, uly: i32, lrx: i32, lry: i32, value: u16) {
        let ulx = ulx.max(0);
        let uly = uly.max(0);
        let lrx = lrx.min(i32::from(crate::geo::MAP_WIDTH));
        let lry = lry.min(i32::from(crate::geo::MAP_HEIGHT));

        for x in ulx..lrx {
            for y in uly..lry {
                self.cells[y as usize * crate::geo::MAP_WIDTH as usize + x as usize] = value;
            }
        }
    }

    /// `EvaluateSite`'s anchor predicate: a candidate anchor is any cell below
    /// `AREA_FREE` (`taskmanagebuildings.cpp:850`).
    pub(crate) fn is_candidate_anchor(&self, site: Point) -> bool {
        self.marker(site) < AREA_FREE
    }

    /// The oracle's `EvaluateSiteValue` marker penalties for non-mine buildings
    /// (`taskmanagebuildings.cpp:618-632`). Mining stations score resources only.
    pub(crate) fn marker_penalty(&self, unit_type: UnitType, site: Point) -> i32 {
        if unit_type == UnitType::MiningStation {
            return 0;
        }

        match self.marker(site) {
            AREA_WATER_BLOCKED => -2000,
            AREA_WATER_RESERVED => -3000,
            AREA_RESERVED => -1000,
            _ => 0,
        }
    }
}

/// Builds the area board of one `FindSite` call (`taskmanagebuildings.cpp:892-921`).
///
/// `active_plans` are the footprints of the team's plans that are actively building
/// (`Task::IsActivelyBuilding`, the `tasks` loop of `MarkBuildingAreas` `:247-258`).
/// `planned` are all other plans of the team (the collision set of
/// `ClearPlannedBuildings` `:352-374`).
pub(crate) fn build_area_map(
    world: &GameState,
    team: TeamId,
    unit_type: UnitType,
    active_plans: &[(Point, i16)],
    planned: &[(Point, i16)],
) -> AreaMap {
    let mut map = AreaMap::new();
    let units = area_units(world, team);
    let unit_size = crate::production::footprint(unit_type);

    if unit_type == UnitType::MiningStation {
        mark_mining_areas(&mut map, world, &units);
    } else {
        let area_expanse = if matches!(
            unit_type,
            UnitType::Shipyard
                | UnitType::Depot
                | UnitType::Hangar
                | UnitType::Dock
                | UnitType::Barracks
        ) {
            10
        } else {
            4
        };

        mark_building_areas(
            &mut map,
            world,
            &units,
            area_expanse,
            i32::from(unit_size),
            active_plans,
        );
    }

    clear_building_areas(&mut map, world, &units);

    for (site, size) in planned {
        map.fill(
            i32::from(site.x),
            i32::from(site.y),
            i32::from(site.x) + i32::from(*size),
            i32::from(site.y) + i32::from(*size),
            AREA_BUILT_IN,
        );
    }

    map
}

/// The manager units the oracle's marking loops walk: the team's completed
/// stationary buildings plus its water platforms and bridges (the manager receives
/// `AddBuilding` for those). Units still in a factory hold or waiting for their
/// builder to leave the site are not handed over yet and are skipped.
fn area_units(world: &GameState, team: TeamId) -> Vec<crate::unit::UnitId> {
    let mut units = Vec::new();

    for list in [UnitListKind::Stationary, UnitListKind::GroundCover] {
        for id in world.unit_list(list) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.team != team || unit.hits == 0 || !unit.is_complex_member() {
                continue;
            }

            if list == UnitListKind::GroundCover
                && !matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge)
            {
                continue;
            }

            if unit.orders == UnitOrder::Idle
                && matches!(
                    unit.state,
                    UnitOrderState::Store | UnitOrderState::BuildingReady
                )
            {
                continue;
            }

            units.push(*id);
        }
    }

    units
}

/// `TaskManageBuildings::MarkMiningAreas` (`taskmanagebuildings.cpp:162-197`).
fn mark_mining_areas(map: &mut AreaMap, world: &GameState, units: &[crate::unit::UnitId]) {
    let mut mining_station_found = false;

    for id in units {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge) {
            continue;
        }

        let bounds = unit_bounds(unit);
        map.fill(
            bounds.ulx - 10,
            bounds.uly - 10,
            bounds.lrx + 10,
            bounds.lry + 10,
            AREA_BLOCKED,
        );

        if unit.unit_type == UnitType::MiningStation {
            mining_station_found = true;
        }
    }

    for x in 0..i32::from(crate::geo::MAP_WIDTH) {
        for y in 0..i32::from(crate::geo::MAP_HEIGHT) {
            let site = Point::new(x as i16, y as i16);

            if map.marker(site) != AREA_BLOCKED
                && (mining_station_found || map.marker(site) == AREA_RESERVED)
            {
                continue;
            }

            if is_valuable_deposit(world, site) {
                // `FillMap(x - 1, y - 1, x + 1, y + 1, AREA_RESERVED)` — a 2×2
                // reserve anchored at the deposit's north-west corner.
                map.fill(x - 1, y - 1, x + 1, y + 1, AREA_RESERVED);
            } else {
                map.set(site, AREA_FREE);
            }
        }
    }
}

/// A surveyed deposit of at least 8 units (`TaskManageBuildings::IsSiteValuable`,
/// `taskmanagebuildings.cpp:78-92`). The port's resource map is the AI's surveyed
/// map (the site search already reads all amounts); the per-team survey bit is not
/// re-checked here.
fn is_valuable_deposit(world: &GameState, site: Point) -> bool {
    world.map.resource_at(site.x, site.y).amount() >= 8
}

/// `TaskManageBuildings::MarkBuildingAreas` (`taskmanagebuildings.cpp:199-259`).
fn mark_building_areas(
    map: &mut AreaMap,
    world: &GameState,
    units: &[crate::unit::UnitId],
    area_expanse: i32,
    area_offset: i32,
    active_plans: &[(Point, i16)],
) {
    let is_connector_like = |unit_type: UnitType| {
        matches!(
            unit_type,
            UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge
        )
    };

    // The reserved bands around every own structure.
    for id in units {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if matches!(unit.unit_type, UnitType::WaterPlatform | UnitType::Bridge) {
            continue;
        }

        let bounds = unit_bounds(unit);

        if access::surface_type(world, Point::new(bounds.ulx as i16, bounds.uly as i16))
            == access::SURFACE_TYPE_WATER
        {
            map.fill(
                bounds.ulx - 10 - area_offset + 1,
                bounds.uly,
                bounds.lrx + 10,
                bounds.lry,
                AREA_RESERVED,
            );
            map.fill(
                bounds.ulx,
                bounds.uly - 10 - area_offset + 1,
                bounds.lrx,
                bounds.lry + 10,
                AREA_RESERVED,
            );
        } else {
            map.fill(
                bounds.ulx - area_expanse - area_offset + 1,
                bounds.uly,
                bounds.lrx + area_expanse,
                bounds.lry,
                AREA_RESERVED,
            );
            map.fill(
                bounds.ulx,
                bounds.uly - area_expanse - area_offset + 1,
                bounds.lrx,
                bounds.lry + area_expanse,
                AREA_RESERVED,
            );
        }
    }

    // The free clearance around every structure.
    for id in units {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if is_connector_like(unit.unit_type) {
            continue;
        }

        let bounds = unit_bounds(unit);
        map.fill(
            bounds.ulx - area_offset - 1,
            bounds.uly - area_offset - 1,
            bounds.lrx + 2,
            bounds.lry + 2,
            AREA_FREE,
        );
    }

    // The blocked cross on the structure's own lines.
    for id in units {
        let Some(unit) = world.unit(*id) else {
            continue;
        };

        if is_connector_like(unit.unit_type) {
            continue;
        }

        let bounds = unit_bounds(unit);
        map.fill(
            bounds.ulx - area_offset,
            bounds.uly - area_offset + 1,
            bounds.lrx + 1,
            bounds.lry,
            AREA_BLOCKED,
        );
        map.fill(
            bounds.ulx - area_offset + 1,
            bounds.uly - area_offset,
            bounds.lrx,
            bounds.lry + 1,
            AREA_BLOCKED,
        );
    }

    // The same crosses around the plans that are actively building (`:247-258`).
    for (site, size) in active_plans {
        let bounds = Rect {
            ulx: i32::from(site.x),
            uly: i32::from(site.y),
            lrx: i32::from(site.x) + i32::from(*size),
            lry: i32::from(site.y) + i32::from(*size),
        };

        map.fill(
            bounds.ulx - area_offset,
            bounds.uly - area_offset + 1,
            bounds.lrx + 1,
            bounds.lry,
            AREA_BLOCKED,
        );
        map.fill(
            bounds.ulx - area_offset + 1,
            bounds.uly - area_offset,
            bounds.lrx,
            bounds.lry + 1,
            AREA_BLOCKED,
        );
    }
}

/// `TaskManageBuildings::ClearBuildingAreas` (`taskmanagebuildings.cpp:261-318`):
/// the team's stationary structures are obstacles (`AREA_BUILT_IN`); minefields,
/// rubble and the damage-potential map are not ported (the port's site validation
/// checks the live cells directly).
fn clear_building_areas(map: &mut AreaMap, world: &GameState, units: &[crate::unit::UnitId]) {
    for unit_id in units {
        let Some(unit) = world.unit(*unit_id) else {
            continue;
        };

        if unit.unit_type == UnitType::Connector {
            continue;
        }

        let bounds = unit_bounds(unit);
        map.fill(
            bounds.ulx,
            bounds.uly,
            bounds.lrx,
            bounds.lry,
            AREA_BUILT_IN,
        );
    }
}

/// `UnitInfo::GetBounds` — the footprint rectangle (exclusive upper-right).
fn unit_bounds(unit: &crate::unit::UnitInfo) -> Rect {
    let size = if unit.is_quad() { 2 } else { 1 };

    Rect {
        ulx: i32::from(unit.grid.x),
        uly: i32::from(unit.grid.y),
        lrx: i32::from(unit.grid.x) + size,
        lry: i32::from(unit.grid.y) + size,
    }
}

#[cfg(test)]
#[path = "site_marking_tests.rs"]
mod tests;
