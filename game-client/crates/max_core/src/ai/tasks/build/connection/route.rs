//! The cell-level connector search: the oracle's straight-ray march
//! (`ConnectBuilding`/`GetConnectionDistance`) and the buildable-route fallback
//! around a blocked line. Split from `connection` under HR-2.2.
//!
//! `connect_building` reproduces `TaskManageBuildings::ConnectBuilding`
//! (`taskmanagebuildings.cpp:1982`): four orthogonal rays from the building,
//! the nearest connected square wins, and each free square on the winning line
//! is ordered as `CNCT_4W` via `update_connectors` until the chain reaches the
//! base (`MarkConnections` then marks the building connected).
//!
//! C++ does not look past a cell that already carries a unit: with a friendly
//! unit parked on the only line (QA-4AI-01: the GRAY factory behind its own
//! tanks) the `CNCT_4W` order never starts and the building stays a detached
//! 1-member complex forever. When the ray stops on such a cell, or finds no
//! line at all, [`route_connector`] searches the shortest buildable route and
//! orders its first cell — one cell per turn, the same cadence as the oracle.
//! Without obstacles the ray is used unchanged, so the ordinary (and the
//! pinned) scenarios keep the oracle's cells.

use super::*;

/// Outcome of the oracle's straight-ray march (`TaskManageBuildings::ConnectBuilding`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RayOutcome {
    /// The ray reached the connected component (the chain is ordered).
    Planned,
    /// A cell of the chain is occupied, so the straight line cannot reach the
    /// base; the caller routes around the obstacle.
    Blocked,
    /// None of the four directions reaches the connected component.
    Unreachable,
}

/// Whether a connector can be ordered on `site` right now: no unit stands there
/// (the builder must be able to enter the cell), no other construction plan
/// occupies it, and the cell is neither a surveyed deposit nor high terrain.
///
/// This is the port's guard for the builder: C++ orders a connector on any
/// square and the build order later fails on an occupied cell
/// (`UnitsManager_IssueBuildOrder`, `AccessModifier_SameClassBlocks`); with a
/// friendly unit parked there the order silently never starts (QA-4AI-01).
/// Checking it at planning time lets the route search step around such a cell.
fn connector_cell_is_free(ctx: &TaskCtx<'_>, team: TeamId, site: Point) -> bool {
    if !MarkerMap::inside(site) || !ctx.world.units_at(site).is_empty() {
        return false;
    }

    if is_site_valuable(ctx.world, site)
        || crate::access::modified_surface_type(ctx.world, site, false)
            == crate::access::SURFACE_TYPE_AIR
    {
        return false;
    }

    for task in ctx.tm.tasks() {
        if task.team != team {
            continue;
        }

        let TaskKind::CreateBuilding {
            unit_type,
            site: planned,
            ..
        } = &task.kind
        else {
            continue;
        };

        // Only a plan that is **actively building** occupies its cells on the
        // oracle's connection map (`MarkBuildings` marks `IsActivelyBuilding`,
        // `taskmanagebuildings.cpp:1770`). A plan that has only picked a site can
        // still relocate; treating it as an obstacle kept a connector from the
        // only free route to the base (S2).
        if !task.kind.is_actively_building() {
            continue;
        }

        if crate::production::footprints_overlap(
            site,
            1,
            *planned,
            crate::production::footprint(*unit_type),
        ) {
            return false;
        }
    }

    true
}

/// `TaskManageBuildings::ReconnectBuilding` (`taskmanagebuildings.cpp:2063`).
pub(super) fn reconnect_building(
    map: &mut MarkerMap,
    bounds: crate::unit::Rect,
    target: Target,
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let upper_left = Point::new(bounds.ulx as i16, bounds.uly as i16);

    match target {
        Target::Construction => {
            if map.get(upper_left) != MARKER_CONSTRUCTION {
                return false;
            }
        }
        Target::Built => {
            if map.get(upper_left) == MARKER_CONNECTED {
                return false;
            }
        }
    }

    let mut planned = false;

    for x in bounds.ulx..bounds.lrx {
        for y in bounds.uly..bounds.lry {
            let (outcome, ray_planned) = connect_building(
                map,
                Point::new(x as i16, y as i16),
                target,
                kind,
                ctx,
                header,
            );

            planned |= ray_planned;

            match outcome {
                RayOutcome::Planned => return planned,
                RayOutcome::Blocked if ray_planned => {
                    // The straight line is blocked after some orders; route the
                    // remaining gap around the obstacle.
                    if let Some(site) = route_connector(map, bounds, target, ctx, header.team) {
                        update_connectors(map, site, kind, ctx, header);
                        planned = true;
                    }

                    return planned;
                }
                RayOutcome::Blocked | RayOutcome::Unreachable => {}
            }
        }
    }

    // The four straight rays of the oracle could not reach the base (a blocked
    // line or an L-shaped route): order the first cell of the shortest
    // buildable route instead.
    if let Some(site) = route_connector(map, bounds, target, ctx, header.team) {
        update_connectors(map, site, kind, ctx, header);
        planned = true;
    }

    planned
}

/// `TaskManageBuildings::ConnectBuilding` (`taskmanagebuildings.cpp:1982`).
fn connect_building(
    map: &mut MarkerMap,
    site: Point,
    target: Target,
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> (RayOutcome, bool) {
    let mut site = site;
    let mut planned = false;

    loop {
        let directions = [
            Point::new(-1, 0),
            Point::new(1, 0),
            Point::new(0, -1),
            Point::new(0, 1),
        ];

        let mut distances = [1000i32; 4];
        let mut endpoints = [site; 4];

        for (index, direction) in directions.iter().enumerate() {
            endpoints[index] = site;
            distances[index] =
                get_connection_distance(map, &mut endpoints[index], *direction, ctx, target);
        }

        let mut minimum_distance = i32::from(crate::geo::MAP_WIDTH);

        for distance in distances {
            minimum_distance = minimum_distance.min(distance);
        }

        if minimum_distance == 0 {
            mark_connections(map, site, target.marker(), target.connected());
            return (RayOutcome::Planned, planned);
        }

        let mut next = None;

        for (index, distance) in distances.iter().enumerate() {
            if *distance == minimum_distance {
                next = Some(endpoints[index]);
                break;
            }
        }

        let Some(next) = next else {
            return (RayOutcome::Unreachable, planned);
        };

        if !connector_cell_is_free(ctx, header.team, next) {
            return (RayOutcome::Blocked, planned);
        }

        site = next;
        update_connectors(map, site, kind, ctx, header);
        planned = true;
    }
}

/// `MARKER_CONNECTED_SQUARE`/`MARKER_CONNECTED_CONSTRUCTION` as a connection
/// target: a finished building accepts only the built component, a construction
/// plan also accepts the connected construction cells.
fn is_connection_target(value: u16, target: Target) -> bool {
    value == MARKER_CONNECTED
        || (target == Target::Construction && value == MARKER_CONNECTED_CONSTRUCTION)
}

/// Whether `site` is orthogonally adjacent to a connected square.
fn has_connection_target_neighbor(map: &MarkerMap, site: Point, target: Target) -> bool {
    [
        Point::new(site.x - 1, site.y),
        Point::new(site.x + 1, site.y),
        Point::new(site.x, site.y - 1),
        Point::new(site.x, site.y + 1),
    ]
    .iter()
    .any(|next| MarkerMap::inside(*next) && is_connection_target(map.get(*next), target))
}

/// Shortest buildable route from the detached building to the connected base —
/// the port's fallback for the oracle's four straight rays.
///
/// The building's component (`MARKER_BUILT` and, for a plan, its
/// `MARKER_CONSTRUCTION` cells) is the source; `MARKER_EMPTY` cells that a
/// connector may occupy ([`connector_cell_is_free`]) are the steps; the first
/// connected square found is the target. Returns the connector cell closest to
/// the component — one new `CNCT_4W` per call, so the chain grows one cell per
/// AI turn exactly like the oracle's repeated `UpdateConnectors` steps.
fn route_connector(
    map: &mut MarkerMap,
    bounds: crate::unit::Rect,
    target: Target,
    ctx: &TaskCtx<'_>,
    team: TeamId,
) -> Option<Point> {
    // The component of the detached building: target-marker squares reachable
    // from its footprint, plus the finished buildings/connectors behind it.
    let mut component = Vec::new();
    let mut seen = vec![false; crate::geo::MAP_TILES];
    let mut stack = Vec::new();

    for x in bounds.ulx..bounds.lrx {
        for y in bounds.uly..bounds.lry {
            let site = Point::new(x as i16, y as i16);
            let value = map.get(site);

            if value == target.marker() || value == MARKER_BUILT {
                stack.push(site);
            }
        }
    }

    while let Some(site) = stack.pop() {
        if !MarkerMap::inside(site) {
            continue;
        }

        let index = site.index();

        if seen[index] {
            continue;
        }

        let value = map.get(site);

        if value != target.marker() && value != MARKER_BUILT {
            continue;
        }

        seen[index] = true;
        component.push(site);

        stack.push(Point::new(site.x - 1, site.y));
        stack.push(Point::new(site.x + 1, site.y));
        stack.push(Point::new(site.x, site.y - 1));
        stack.push(Point::new(site.x, site.y + 1));
    }

    if component.is_empty() {
        return None;
    }

    // A component square that touches the base means the building is connected.
    if component
        .iter()
        .any(|site| has_connection_target_neighbor(map, *site, target))
    {
        if let Some(first) = component
            .iter()
            .find(|site| map.get(**site) == target.marker())
        {
            mark_connections(map, *first, target.marker(), target.connected());
        }

        return None;
    }

    let mut parent = vec![u32::MAX; crate::geo::MAP_TILES];
    let mut visited = vec![false; crate::geo::MAP_TILES];
    let mut queue = std::collections::VecDeque::new();

    for site in &component {
        visited[site.index()] = true;
        queue.push_back(*site);
    }

    let directions = [
        Point::new(-1, 0),
        Point::new(1, 0),
        Point::new(0, -1),
        Point::new(0, 1),
    ];
    let mut found = None;

    'search: while let Some(site) = queue.pop_front() {
        for direction in directions {
            let next = Point::new(site.x + direction.x, site.y + direction.y);

            if !MarkerMap::inside(next) {
                continue;
            }

            let index = next.index();

            if visited[index] {
                continue;
            }

            let value = map.get(next);

            if is_connection_target(value, target) {
                parent[index] = site.index() as u32;
                found = Some(next);
                break 'search;
            }

            let passable = if value == MARKER_BUILT || value == target.marker() {
                // Another building/connector: the route may lead through it, but
                // no connector is ordered on its cells.
                true
            } else {
                value == MARKER_EMPTY && connector_cell_is_free(ctx, team, next)
            };

            if passable {
                visited[index] = true;
                parent[index] = site.index() as u32;
                queue.push_back(next);
            }
        }
    }

    let mut site = found?;

    // Walk back to the component: the last empty cell on the path (the one
    // closest to the building) is the connector to order now.
    let mut connector = None;

    loop {
        if map.get(site) == MARKER_EMPTY && connector_cell_is_free(ctx, team, site) {
            connector = Some(site);
        }

        let previous = parent[site.index()];

        if previous == u32::MAX {
            break;
        }

        site = Point::from_index(previous as usize);
    }

    connector
}

/// `TaskManageBuildings::GetConnectionDistance` (`taskmanagebuildings.cpp:1922`).
fn get_connection_distance(
    map: &MarkerMap,
    site1: &mut Point,
    direction: Point,
    ctx: &TaskCtx<'_>,
    target: Target,
) -> i32 {
    loop {
        site1.x += direction.x;
        site1.y += direction.y;

        if !MarkerMap::inside(*site1) {
            return 1000;
        }

        let value = map.get(*site1);

        if value != target.marker() && value != MARKER_BUILT {
            break;
        }
    }

    let mut site3 = *site1;

    loop {
        if !MarkerMap::inside(site3) {
            return 1000;
        }

        let value = map.get(site3);

        if value > MARKER_EMPTY
            || is_site_valuable(ctx.world, site3)
            || crate::access::modified_surface_type(ctx.world, site3, false)
                == crate::access::SURFACE_TYPE_AIR
        {
            if value == MARKER_CONNECTED
                || (value == MARKER_CONNECTED_CONSTRUCTION && target == Target::Construction)
            {
                return connection_distance(site3, *site1);
            }

            return 1000;
        }

        site3.x += direction.x;
        site3.y += direction.y;

        if !MarkerMap::inside(site3) {
            return 1000;
        }

        let offset = Point::new(direction.y.abs(), direction.x.abs());

        for side in [
            Point::new(site3.x + offset.x, site3.y + offset.y),
            Point::new(site3.x - offset.x, site3.y - offset.y),
        ] {
            if MarkerMap::inside(side) {
                let value = map.get(side);

                if value == MARKER_CONNECTED
                    || (value == MARKER_CONNECTED_CONSTRUCTION && target == Target::Construction)
                {
                    return connection_distance(site3, *site1) + 2;
                }
            }
        }
    }
}

/// `TaskManageBuildings::UpdateConnectors` (`taskmanagebuildings.cpp:1912`) —
/// marks the square built and orders the `CNCT_4W` construction there.
fn update_connectors(
    map: &mut MarkerMap,
    site: Point,
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    map.set(site, MARKER_BUILT);
    plan_connector(kind, ctx, header, site);
}

/// `TaskManageBuildings::MakeConnectors` (`taskmanagebuildings.cpp:1352`): the
/// `TaskCreateBuilding(CNCT_4W, site, manager)` order.
fn plan_connector(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, site: Point) {
    // The port addition: one plan per cell (the marker map covers the in-turn
    // duplicates; this guards a plan ordered by another detached building), and
    // no connector on a cell an **actively building** plan of the team occupies.
    // An uncommitted plan does not block the oracle's connection map
    // (`MarkBuildings` marks `IsActivelyBuilding` only, `taskmanagebuildings.cpp:1770`);
    // it may still relocate. The connector is the more urgent task (`0x0800`).
    for task in ctx.tm.tasks() {
        if task.team != header.team {
            continue;
        }

        let TaskKind::CreateBuilding {
            unit_type,
            site: planned,
            ..
        } = &task.kind
        else {
            continue;
        };

        if *unit_type == UnitType::Connector {
            if *planned == site {
                return;
            }
        } else if task.kind.is_actively_building()
            && crate::production::footprints_overlap(
                site,
                1,
                *planned,
                crate::production::footprint(*unit_type),
            )
        {
            return;
        }
    }

    if ctx.world.units_at(site).iter().any(|unit| {
        ctx.world
            .unit(*unit)
            .map(|unit| unit.unit_type == UnitType::Connector)
            .unwrap_or(false)
    }) {
        return;
    }

    let child = TaskKind::create_building(UnitType::Connector, site, Some(header.id));
    let task_id = ctx.append_task(
        header.team,
        Some(header.id),
        TASK_PRIORITY_BUILDING_CONNECTOR,
        child,
    );

    if let TaskKind::ManageBuildings { tasks, .. } = kind {
        tasks.push(task_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Surface, TeamClan};
    use crate::game::GameState;
    use crate::map::Map;
    use crate::team::TeamKind;

    fn land_map() -> Map {
        let mut map = Map::new();

        for y in 0..crate::geo::MAP_HEIGHT {
            for x in 0..crate::geo::MAP_WIDTH {
                map.surface.set(x, y, Surface::LAND);
            }
        }

        map
    }

    fn computer_state() -> GameState {
        let mut state = GameState::with_setup(
            land_map(),
            [
                TeamKind::Computer,
                TeamKind::Computer,
                TeamKind::None,
                TeamKind::None,
            ],
        );

        for team in 0..2 {
            state.teams[team].team_type = TeamKind::Computer;
            state.teams[team].team_clan = TeamClan::Musashi;
        }

        crate::ai::ai_init(&mut state);
        state.ai.settings.opponent = crate::enums::Opponent::Average as u8;
        state
    }

    fn add_uncommitted_plan(state: &mut GameState) -> (u32, u32, Point) {
        let manager = state.ai_append_task(
            TeamId::RED,
            None,
            crate::ai::task::TASK_PRIORITY_MANAGE_BUILDINGS,
            TaskKind::manage_buildings(Point::new(10, 10)),
        );
        let site = Point::new(13, 10);
        let other = state.ai_append_task(
            TeamId::RED,
            Some(manager),
            crate::ai::task::TASK_PRIORITY_BUILDING_HEAVY_PLANT,
            TaskKind::create_building(UnitType::HeavyVehiclePlant, site, Some(manager)),
        );

        (manager, other, site)
    }

    /// S2: a plan that only picked a site (not actively building yet) is not on the
    /// oracle's connection map (`MarkBuildings` marks `IsActivelyBuilding` only,
    /// `taskmanagebuildings.cpp:1770`). The connector of the only free route must be
    /// ordered even though the uncommitted 2×2 plan covers its cell.
    #[test]
    fn an_uncommitted_plan_does_not_block_a_connector() {
        let mut state = computer_state();
        let (manager, _other, site) = add_uncommitted_plan(&mut state);

        let (free, ordered) = state.with_task_manager(|tm, world| {
            let header = tm.task(manager).expect("manager").header();
            let mut kind = tm.task(manager).expect("manager").kind.clone();
            let mut ctx = TaskCtx::new(tm, world);
            let free = connector_cell_is_free(&ctx, header.team, site);
            plan_connector(&mut kind, &mut ctx, header, site);
            let ordered = ctx.tm.tasks().iter().any(|task| {
                matches!(
                    &task.kind,
                    TaskKind::CreateBuilding { unit_type: UnitType::Connector, site: planned, .. }
                        if *planned == site
                )
            });
            (free, ordered)
        });

        assert!(
            free,
            "an uncommitted plan's footprint must not make the connector cell unavailable"
        );
        assert!(
            ordered,
            "the connector plan must be ordered on the cell of the uncommitted plan"
        );
    }

    /// The control: once the other plan is actively building, its footprint is a
    /// construction obstacle (`MarkBuildings` `MARKER_CONSTRUCTION_SQUARE`) and the
    /// connector may not be ordered there.
    #[test]
    fn an_actively_building_plan_blocks_a_connector() {
        let mut state = computer_state();
        let (manager, other, site) = add_uncommitted_plan(&mut state);

        if let Some(task) = state.ai.task_manager.task_mut(other) {
            if let TaskKind::CreateBuilding { op_state, .. } = &mut task.kind {
                *op_state = crate::ai::tasks::create_building_state::BUILDING;
            }
        }

        let (free, ordered) = state.with_task_manager(|tm, world| {
            let header = tm.task(manager).expect("manager").header();
            let mut kind = tm.task(manager).expect("manager").kind.clone();
            let mut ctx = TaskCtx::new(tm, world);
            let free = connector_cell_is_free(&ctx, header.team, site);
            plan_connector(&mut kind, &mut ctx, header, site);
            let ordered = ctx.tm.tasks().iter().any(|task| {
                matches!(
                    &task.kind,
                    TaskKind::CreateBuilding { unit_type: UnitType::Connector, site: planned, .. }
                        if *planned == site
                )
            });
            (free, ordered)
        });

        assert!(!free, "an active construction blocks its footprint");
        assert!(
            !ordered,
            "no connector may be ordered on an active construction plan's footprint"
        );
    }
}
