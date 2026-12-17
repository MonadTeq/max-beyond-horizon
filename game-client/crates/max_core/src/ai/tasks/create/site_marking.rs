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
//! The exit/access half of `FindSite` is ported here too: `ClearPathways`
//! (`taskmanagebuildings.cpp:320-350`) reserves the lone open exit of a plant as
//! `AREA_PATHWAY`, and `LimitBlockSize`/`ClearBlocks` (`:503-588`) labels the
//! connected building blocks and turns an over-long `AREA_BLOCKED` band into
//! `AREA_PATHWAY` so it cannot grow into a wall. The oracle's terrain conversion of
//! `ClearPlannedBuildings` (water/coast/air markers) stays simplified: the port's
//! accessibility check rejects unusable terrain on the footprint.
//!
//! Factory exit-cell reserve (owner task 2026-12-17, after the AI-vs-AI
//! observation): `ClearPathways` alone only protects a plant once a **single**
//! perimeter cell is left open. In a dense base several cells still start open, so
//! the next plan can take the one the engine would use as the exit (the observed
//! second mine covered the light plant's exit cell) while parked units fill the
//! rest, and the factory's `factory_exit_cell` becomes `None`. A unit factory
//! therefore always reserves the **first open cell of the engine's activation
//! walk** (the same N, E, S, W ring walk as `unit_order::activation_exit_cell`,
//! corners included) as `AREA_PATHWAY`; no new building may cover it. The other
//! open ring cells stay buildable — the unit-clearing branch keeps the ring free of
//! parked units — and the oracle's last-open rule stays for the other structures.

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
/// `AREA_PATHWAY` (`:55`).
pub(crate) const AREA_PATHWAY: u16 = 0x5;
/// `AREA_DANGERZONE` (`:57`).
pub(crate) const AREA_DANGERZONE: u16 = 0x7;
/// `AREA_AIRZONE` (`:58`).
pub(crate) const AREA_AIRZONE: u16 = 0x8;
/// `AREA_BUILT_IN` (`:59`).
pub(crate) const AREA_BUILT_IN: u16 = 0x9;

/// `TaskManageBuildings::Block` (`taskmanagebuildings.hpp:36`) — the growing
/// overhang of one blocked cell used by `ClearBlocks`/`FillBlockMap`.
#[derive(Clone, Copy, Default)]
struct Block {
    d1: i16,
    d2: i16,
    d3: i16,
    d4: i16,
}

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
    active_plans: &[(Point, i16, UnitType)],
    planned: &[(Point, i16)],
) -> AreaMap {
    let mut map = AreaMap::new();
    let units = area_units(world, team);
    let unit_size = crate::production::footprint(unit_type);
    let active_sites: Vec<(Point, i16)> = active_plans
        .iter()
        .map(|(site, size, _)| (*site, *size))
        .collect();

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
            &active_sites,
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

    // `ClearPlannedBuildings` (`:352-484`): the exits of the own plants and of the
    // committed plans are reserved before the site evaluation.
    clear_pathways_for_structures(&mut map, world, team, active_plans, i32::from(unit_size));

    // `LimitBlockSize` (`:546-588`): a blocked band longer than six cells becomes a
    // pathway so a building can never be walled in.
    limit_block_size(&mut map, i32::from(unit_size));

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

/// The oracle's plant types whose exits `ClearPathways` reserves
/// (`taskmanagebuildings.cpp:462-465`).
fn is_pathway_structure(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Barracks
            | UnitType::Depot
            | UnitType::Dock
            | UnitType::TrainingHall
            | UnitType::LightVehiclePlant
            | UnitType::HeavyVehiclePlant
            | UnitType::Shipyard
    )
}

/// `TaskManageBuildings::ClearPlannedBuildings`' exit pass (`:460-483`): the own
/// plants and the committed plans that are building own a `ClearPathways` call.
fn clear_pathways_for_structures(
    map: &mut AreaMap,
    world: &GameState,
    team: TeamId,
    active_plans: &[(Point, i16, UnitType)],
    unit_size: i32,
) {
    for id in world.unit_list(UnitListKind::Stationary).to_vec() {
        let Some(unit) = world.unit(id) else {
            continue;
        };

        if unit.team != team || !is_pathway_structure(unit.unit_type) {
            continue;
        }

        clear_pathways(
            map,
            unit_bounds(unit),
            unit_size,
            crate::production::is_factory(unit.unit_type),
        );
    }

    for (site, size, unit_type) in active_plans {
        if matches!(
            unit_type,
            UnitType::Connector | UnitType::Bridge | UnitType::WaterPlatform
        ) {
            continue;
        }

        clear_pathways(
            map,
            Rect {
                ulx: i32::from(site.x),
                uly: i32::from(site.y),
                lrx: i32::from(site.x) + i32::from(*size),
                lry: i32::from(site.y) + i32::from(*size),
            },
            unit_size,
            crate::production::is_factory(*unit_type),
        );
    }
}

/// `TaskManageBuildings::ClearPathways` (`taskmanagebuildings.cpp:320-350`): walks
/// the footprint perimeter; exactly one open exit cell — or two collinear ones for a
/// 2×2 building — becomes `AREA_PATHWAY`, so the last way out of the plant cannot be
/// built over.
///
/// `reserve_ring` — the port's explicit factory exit-cell reserve (owner task
/// 2026-12-17): a **unit factory** always reserves the first open cell of the
/// engine's activation walk (`unit_order::activation_exit_cell`: N, E, S, W over
/// `size + 1` cells per side, corners included), in addition to the oracle's
/// last-open/two-collinear rule. The rest of the ring stays buildable; the driver's
/// exit-clearing branch keeps parked units out of it. The oracle's rule alone stays
/// for the other structures.
fn clear_pathways(map: &mut AreaMap, bounds: Rect, unit_size: i32, reserve_ring: bool) {
    let range = bounds.lrx - bounds.ulx;
    let mut location = (bounds.ulx - 1, bounds.lry);
    let mut directions: Vec<(i32, i32)> = Vec::new();

    for direction in (0..8usize).step_by(2) {
        let step = crate::DIRECTION_OFFSETS[direction];

        for _ in 0..range {
            location.0 += i32::from(step.x);
            location.1 += i32::from(step.y);

            if location.0 >= 0
                && location.0 < i32::from(crate::geo::MAP_WIDTH)
                && location.1 >= 0
                && location.1 < i32::from(crate::geo::MAP_HEIGHT)
                && map.marker(Point::new(location.0 as i16, location.1 as i16)) < AREA_DANGERZONE
            {
                directions.push(location);
            }
        }

        location.0 += i32::from(step.x);
        location.1 += i32::from(step.y);
    }

    if reserve_ring {
        let mut position = (bounds.ulx - 1, bounds.lry);

        'ring: for direction in (0..8usize).step_by(2) {
            let step = crate::DIRECTION_OFFSETS[direction];

            for _ in 0..=range {
                position.0 += i32::from(step.x);
                position.1 += i32::from(step.y);

                if position.0 >= 0
                    && position.0 < i32::from(crate::geo::MAP_WIDTH)
                    && position.1 >= 0
                    && position.1 < i32::from(crate::geo::MAP_HEIGHT)
                    && map.marker(Point::new(position.0 as i16, position.1 as i16))
                        < AREA_DANGERZONE
                {
                    map.set(
                        Point::new(position.0 as i16, position.1 as i16),
                        AREA_PATHWAY,
                    );
                    break 'ring;
                }
            }
        }
    }

    if directions.len() == 1 {
        map.set(
            Point::new(directions[0].0 as i16, directions[0].1 as i16),
            AREA_PATHWAY,
        );
    } else if directions.len() == 2
        && unit_size == 2
        && (directions[0].0 == directions[1].0 || directions[0].1 == directions[1].1)
    {
        for (x, y) in directions {
            map.set(Point::new(x as i16, y as i16), AREA_PATHWAY);
        }
    }
}

/// `TaskManageBuildings::FillBlockMap` (`taskmanagebuildings.cpp:486-501`): tracks
/// the cell's overhang and reports whether the block stays within the six-cell limit.
fn fill_block_map(
    ul1: i32,
    lr1: i32,
    ul2: i32,
    lr2: i32,
    address_a: &mut i16,
    address_b: &mut i16,
) -> bool {
    let distance = ul1 - ul2;

    if ul1 > ul2 && distance > i32::from(*address_a) {
        *address_a = distance as i16;
    }

    let distance = lr2 - lr1;

    if lr1 < lr2 && distance > i32::from(*address_b) {
        *address_b = distance as i16;
    }

    lr1 + i32::from(*address_b) + i32::from(*address_a) - ul1 <= 6
}

/// `TaskManageBuildings::ClearBlocks` (`taskmanagebuildings.cpp:503-544`): a
/// blocked cell attached to a built-in block of `bounds` becomes `AREA_PATHWAY`
/// once the block would grow past six cells.
fn clear_blocks(
    map: &mut AreaMap,
    blocks: &mut [Block],
    bounds: Rect,
    area_marker: u16,
    unit_size: i32,
) {
    let limits_ulx = (bounds.ulx - unit_size).max(0);
    let limits_uly = (bounds.uly - unit_size).max(0);
    let limits_lrx = (bounds.lrx + 1).min(i32::from(crate::geo::MAP_WIDTH));
    let limits_lry = (bounds.lry + 1).min(i32::from(crate::geo::MAP_HEIGHT));

    for x in limits_ulx..limits_lrx {
        for y in limits_uly..limits_lry {
            let cell = Point::new(x as i16, y as i16);

            if map.marker(cell) != AREA_BLOCKED {
                continue;
            }

            let ulx = (x - 1).max(0);
            let uly = (y - 1).max(0);
            let lrx = (x + 1 + unit_size).min(i32::from(crate::geo::MAP_WIDTH));
            let lry = (y + 1 + unit_size).min(i32::from(crate::geo::MAP_HEIGHT));
            let mut attached = false;

            'search: for px in ulx..lrx {
                for py in uly..lry {
                    if map.marker(Point::new(px as i16, py as i16)) == area_marker {
                        attached = true;
                        break 'search;
                    }
                }
            }

            if !attached {
                continue;
            }

            let block = &mut blocks[cell.index()];
            let horizontal = fill_block_map(
                x,
                x + unit_size,
                bounds.ulx,
                bounds.lrx,
                &mut block.d1,
                &mut block.d2,
            );
            let vertical = horizontal
                && fill_block_map(
                    y,
                    y + unit_size,
                    bounds.uly,
                    bounds.lry,
                    &mut block.d3,
                    &mut block.d4,
                );

            if !horizontal || !vertical {
                map.set(cell, AREA_PATHWAY);
            }
        }
    }
}

/// Flood-fills the connected `AREA_BUILT_IN` (value 9) component of `seed` with the
/// unique site marker (`SiteMarker::Fill`, `sitemarker.cpp:65`), returning the
/// component's bounding rectangle (`MAXFloodFill::GetBounds`).
fn fill_built_in_component(map: &mut AreaMap, seed: Point, value: u16) -> Rect {
    let mut min_x = i32::from(seed.x);
    let mut max_x = min_x;
    let mut min_y = i32::from(seed.y);
    let mut max_y = min_y;
    let mut stack = vec![seed];

    map.set(seed, value);

    while let Some(point) = stack.pop() {
        for direction in (0..8usize).step_by(2) {
            let step = crate::DIRECTION_OFFSETS[direction];
            let next = Point::new(point.x + step.x, point.y + step.y);

            if next.x < 0
                || next.y < 0
                || next.x >= crate::geo::MAP_WIDTH
                || next.y >= crate::geo::MAP_HEIGHT
                || map.marker(next) != AREA_BUILT_IN
            {
                continue;
            }

            map.set(next, value);
            let x = i32::from(next.x);
            let y = i32::from(next.y);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            stack.push(next);
        }
    }

    Rect {
        ulx: min_x,
        uly: min_y,
        lrx: max_x + 1,
        lry: max_y + 1,
    }
}

/// `TaskManageBuildings::LimitBlockSize` (`taskmanagebuildings.cpp:546-588`): every
/// connected built-in block gets a unique marker (`>= 10`, the value the
/// `IsSafeSite` ring walk looks for) and its surrounding blocked band is limited.
fn limit_block_size(map: &mut AreaMap, unit_size: i32) {
    let mut blocks = vec![Block::default(); crate::geo::MAP_TILES];
    let mut marker = AREA_BLOCKED;

    for x in 0..i32::from(crate::geo::MAP_WIDTH) {
        for y in 0..i32::from(crate::geo::MAP_HEIGHT) {
            let site = Point::new(x as i16, y as i16);

            if map.marker(site) != AREA_BUILT_IN {
                continue;
            }

            marker += 1;
            let value = marker + 10;
            let bounds = fill_built_in_component(map, site, value);
            clear_blocks(map, &mut blocks, bounds, value, unit_size);
        }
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
