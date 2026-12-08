//! `TaskConnectionAssistant` — connector planning between the base and its
//! detached buildings.
//!
//! Oracle: `taskconnectionassistant.cpp` (`BeginTurn` → `ReconnectBuildings`),
//! `taskmanagebuildings.cpp:1352-1381` (`MakeConnectors`), `:1727-1810`
//! (`MarkBuildings`), `:1812-1910` (`MarkConnections`), `:1912-1920`
//! (`UpdateConnectors`), `:1922-1980` (`GetConnectionDistance`), `:1982-2061`
//! (`ConnectBuilding`), `:2063-2132` (`ReconnectBuilding`), `:2134-2160`
//! (`FindMarkedSite`), `:2441-2519` (`ReconnectBuildings`).
//!
//! # Model
//!
//! Every AI turn the manager marks its own buildings and construction plans on a
//! map of connection markers, floods the connected component from an anchor (a
//! mining station, otherwise the first building) and, for every building that
//! is not in it, orders `CNCT_4W` cells along the straight orthogonal rays to
//! the nearest connected square. A finished connector joins the complexes in
//! [`crate::complex::update_connectors`], so the detached factory starts sharing
//! the base stock (materials, power, workers).
//!
//! The oracle reuses the pathfinding `AccessMap` as a `uint16_t` board; the port
//! allocates a [`MarkerMap`]. The recursive scanline `MarkConnections` is
//! replaced by an explicit stack flood fill over the same marker cells — the
//! connected set is the same.
//!
//! The straight-ray march, the route fallback around an occupied cell and the
//! per-cell decisions live in [`route`]; this module owns the manager pass and
//! the marker board.
//!
//! Deliberate simplification: `MakeConnectors` orders the connector for every
//! cell of the passed rect; the port orders the one cell the oracle's
//! `UpdateConnectors` passes in practice (`site..site+1`).

use self::route::reconnect_building;
use super::*;
mod route;

/// `MARKER_EMPTY_SQUARE`.
const MARKER_EMPTY: u16 = 0;
/// `MARKER_BUILT_SQUARE`.
const MARKER_BUILT: u16 = 2;
/// `MARKER_CONNECTED_SQUARE`.
const MARKER_CONNECTED: u16 = 3;
/// `MARKER_CONSTRUCTION_SQUARE`.
const MARKER_CONSTRUCTION: u16 = 4;
/// `MARKER_CONNECTED_CONSTRUCTION`.
const MARKER_CONNECTED_CONSTRUCTION: u16 = 5;

/// `ConnectionMapMarkers` value: what the connector is planned against.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    /// `MARKER_BUILT_SQUARE` — a finished building.
    Built,
    /// `MARKER_CONSTRUCTION_SQUARE` — a construction plan that is under way.
    Construction,
}

impl Target {
    /// The marker a square of this target carries.
    fn marker(self) -> u16 {
        match self {
            Self::Built => MARKER_BUILT,
            Self::Construction => MARKER_CONSTRUCTION,
        }
    }

    /// The marker a connected square of this target carries.
    fn connected(self) -> u16 {
        match self {
            Self::Built => MARKER_CONNECTED,
            Self::Construction => MARKER_CONNECTED_CONSTRUCTION,
        }
    }
}

// ---------------------------------------------------------------------------
// Connection marker map
// ---------------------------------------------------------------------------

/// The C++ `AccessMap` board used as a `uint16_t` grid (map geometry is fixed).
struct MarkerMap {
    cells: Vec<u16>,
}

impl MarkerMap {
    fn new() -> Self {
        Self {
            cells: vec![MARKER_EMPTY; crate::geo::MAP_TILES],
        }
    }

    /// `Access_IsInsideBounds`.
    fn inside(site: Point) -> bool {
        site.x >= 0
            && site.y >= 0
            && site.x < crate::geo::MAP_WIDTH
            && site.y < crate::geo::MAP_HEIGHT
    }

    /// `access_map(x, y)`.
    fn get(&self, site: Point) -> u16 {
        if Self::inside(site) {
            self.cells[site.index()]
        } else {
            MARKER_EMPTY
        }
    }

    /// `access_map(x, y) = value`.
    fn set(&mut self, site: Point, value: u16) {
        if Self::inside(site) {
            let index = site.index();
            self.cells[index] = value;
        }
    }
}

/// `Access_GetApproximateDistance(point1, point2)`.
fn connection_distance(first: Point, second: Point) -> i32 {
    crate::access::approximate_distance(
        i32::from(first.x) - i32::from(second.x),
        i32::from(first.y) - i32::from(second.y),
    )
}

/// `TaskManageBuildings_IsSiteValuable` (`taskmanagebuildings.cpp:78`): a cell
/// whose survey shows a deposit of at least 8 units. The port has no per-team
/// cargo map; the resource map amount is used directly (a surveyed deposit is
/// what stops the connector ray, so the connector never paves over the ore).
fn is_site_valuable(world: &crate::game::GameState, site: Point) -> bool {
    world.map.resource_at(site.x, site.y).amount() >= 8
}

// ---------------------------------------------------------------------------
// TaskConnectionAssistant
// ---------------------------------------------------------------------------

/// `TaskConnectionAssistant::BeginTurn` (`taskconnectionassistant.cpp:40`).
pub(crate) fn connection_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::ConnectionAssistant { manager } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    let Some((mut manager_kind, manager_header)) = read_manager_kind(ctx, manager_id) else {
        ctx.remove_self(header.id);
        return;
    };

    if !ctx.tm.has_task(manager_id) {
        ctx.remove_self(header.id);
        return;
    }

    reconnect_buildings(&mut manager_kind, ctx, manager_header);

    write_manager_kind(ctx, manager_id, manager_kind);
}

// ---------------------------------------------------------------------------
// ReconnectBuildings and its steps
// ---------------------------------------------------------------------------

/// `TaskManageBuildings::ReconnectBuildings` (`taskmanagebuildings.cpp:2441`).
///
/// Returns `true` when at least one connector was ordered (the oracle returns
/// the same; `TaskConnectionAssistant::BeginTurn` ignores it).
pub(crate) fn reconnect_buildings(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let mut map = MarkerMap::new();

    let Some(anchor) = mark_buildings(kind, ctx, &mut map) else {
        return false;
    };

    mark_connections(&mut map, anchor, MARKER_BUILT, MARKER_CONNECTED);
    mark_construction_connections(kind, ctx, &mut map);

    let mut result = false;

    // `ReconnectBuilding(..., MARKER_BUILT_SQUARE)` for every finished building.
    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if is_connection_ignored(unit.unit_type) {
            continue;
        }

        let bounds = unit_bounds(&unit);

        if reconnect_building(&mut map, bounds, Target::Built, kind, ctx, header) {
            result = true;
        }
    }

    // `ReconnectBuilding(..., MARKER_CONSTRUCTION_SQUARE)` for every plan.
    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        let Some(unit_type) = task.kind.create_unit_type() else {
            continue;
        };

        if is_connection_ignored(unit_type) || !task.kind.is_actively_building() {
            continue;
        }

        let bounds = task_bounds(ctx, task_id);

        if reconnect_building(&mut map, bounds, Target::Construction, kind, ctx, header) {
            result = true;
        }
    }

    result
}

/// Whether a type is excluded from the reconnect pass (the oracle's list at
/// `taskmanagebuildings.cpp:2478-2481`): connectors, water platforms, bridges
/// and the stationary weapons/radar never search for a connection.
fn is_connection_ignored(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Connector
            | UnitType::WaterPlatform
            | UnitType::Bridge
            | UnitType::GunTurret
            | UnitType::Artillery
            | UnitType::MissileLauncher
            | UnitType::AntiAir
            | UnitType::Radar
    )
}

/// `UnitInfo::GetBounds` for a building — the footprint rectangle.
fn unit_bounds(unit: &crate::unit::UnitInfo) -> crate::unit::Rect {
    let size = if unit.is_quad() { 2 } else { 1 };
    crate::unit::Rect {
        ulx: i32::from(unit.grid.x),
        uly: i32::from(unit.grid.y),
        lrx: i32::from(unit.grid.x) + size,
        lry: i32::from(unit.grid.y) + size,
    }
}

/// `Task::GetBounds` for a construction plan.
fn task_bounds(ctx: &TaskCtx<'_>, task_id: u32) -> crate::unit::Rect {
    ctx.tm.task_get_bounds(ctx.world, task_id)
}

/// `TaskManageBuildings::MarkBuildings` (`taskmanagebuildings.cpp:1727`) — fills
/// the marker map with the manager's buildings/plans and returns the anchor.
///
/// The anchor is a mining station when the manager owns one (the base complex
/// the connectors are pulled toward), otherwise the first building. The oracle
/// tracks the largest mine complex; every building is marked, so any member of
/// the base component gives the same connected set.
fn mark_buildings(kind: &TaskKind, ctx: &TaskCtx<'_>, map: &mut MarkerMap) -> Option<Point> {
    let mut anchor: Option<Point> = None;
    let mut anchor_is_mine = false;

    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if matches!(
            unit.unit_type,
            UnitType::WaterPlatform | UnitType::Bridge | UnitType::Connector
        ) {
            continue;
        }

        let bounds = unit_bounds(&unit);
        let is_mine = unit.unit_type == UnitType::MiningStation;

        if anchor.is_none() || (is_mine && !anchor_is_mine) {
            anchor = Some(Point::new(bounds.ulx as i16, bounds.uly as i16));
            anchor_is_mine = is_mine;
        }

        fill_bounds(map, bounds, MARKER_BUILT);
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        let Some(unit_type) = task.kind.create_unit_type() else {
            continue;
        };

        if matches!(
            unit_type,
            UnitType::WaterPlatform | UnitType::Bridge | UnitType::Connector
        ) || !task.kind.is_actively_building()
        {
            continue;
        }

        let bounds = task_bounds(ctx, task_id);

        if anchor.is_none() {
            anchor = Some(Point::new(bounds.ulx as i16, bounds.uly as i16));
        }

        fill_bounds(map, bounds, MARKER_CONSTRUCTION);
    }

    // Connectors: built ones by their cell, ordered ones by their site.
    for unit_id in manager_units(kind) {
        if let Some(unit) = ctx.unit(unit_id) {
            if unit.unit_type == UnitType::Connector {
                map.set(unit.grid, MARKER_BUILT);
            }
        }
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if task.kind.create_unit_type() == Some(UnitType::Connector) {
            let bounds = task_bounds(ctx, task_id);
            map.set(
                Point::new(bounds.ulx as i16, bounds.uly as i16),
                MARKER_BUILT,
            );
        }
    }

    anchor
}

/// Fills every cell of a bounds rectangle with `value`.
fn fill_bounds(map: &mut MarkerMap, bounds: crate::unit::Rect, value: u16) {
    for x in bounds.ulx..bounds.lrx {
        for y in bounds.uly..bounds.lry {
            map.set(Point::new(x as i16, y as i16), value);
        }
    }
}

/// `TaskManageBuildings::MarkConnections` (`taskmanagebuildings.cpp:1812`) —
/// floods the connected component (4-adjacency) of `value` cells from `start`.
fn mark_connections(map: &mut MarkerMap, start: Point, value: u16, connected: u16) {
    if map.get(start) != value {
        return;
    }

    let mut stack = vec![start];

    while let Some(site) = stack.pop() {
        if !MarkerMap::inside(site) || map.get(site) != value {
            continue;
        }

        map.set(site, connected);

        stack.push(Point::new(site.x - 1, site.y));
        stack.push(Point::new(site.x + 1, site.y));
        stack.push(Point::new(site.x, site.y - 1));
        stack.push(Point::new(site.x, site.y + 1));
    }
}

/// `TaskManageBuildings::FindMarkedSite` (`taskmanagebuildings.cpp:2134`) — the
/// footprint border touches a connected square.
fn find_marked_site(map: &MarkerMap, bounds: crate::unit::Rect) -> bool {
    let limits = crate::unit::Rect {
        ulx: bounds.ulx.max(0),
        uly: bounds.uly.max(0),
        lrx: bounds.lrx.min(i32::from(crate::geo::MAP_WIDTH) - 1),
        lry: bounds.lry.min(i32::from(crate::geo::MAP_HEIGHT) - 1),
    };

    // Left and right columns of the footprint.
    for x in (limits.ulx - 1)..limits.lrx {
        for y in bounds.uly..bounds.lry {
            let site = Point::new(x as i16, y as i16);
            if MarkerMap::inside(site) && map.get(site) == MARKER_CONNECTED {
                return true;
            }
        }
    }

    // Top and bottom rows of the footprint.
    for x in bounds.ulx..bounds.lrx {
        for y in (limits.uly - 1)..limits.lry {
            let site = Point::new(x as i16, y as i16);
            if MarkerMap::inside(site) && map.get(site) == MARKER_CONNECTED {
                return true;
            }
        }
    }

    false
}

/// `TaskManageBuildings::ReconnectBuildings` construction pass
/// (`taskmanagebuildings.cpp:2454-2473`): a plan that touches the connected base
/// is connected too, so the connectors ordered for it are not duplicated.
fn mark_construction_connections(kind: &TaskKind, ctx: &TaskCtx<'_>, map: &mut MarkerMap) {
    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        let Some(unit_type) = task.kind.create_unit_type() else {
            continue;
        };

        if matches!(
            unit_type,
            UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge
        ) || !task.kind.is_actively_building()
        {
            continue;
        }

        let bounds = task_bounds(ctx, task_id);

        if !find_marked_site(map, bounds) {
            continue;
        }

        for x in bounds.ulx..bounds.lrx {
            for y in bounds.uly..bounds.lry {
                let site = Point::new(x as i16, y as i16);
                if map.get(site) == MARKER_CONSTRUCTION {
                    mark_connections(
                        map,
                        site,
                        MARKER_CONSTRUCTION,
                        MARKER_CONNECTED_CONSTRUCTION,
                    );
                }
            }
        }
    }
}
