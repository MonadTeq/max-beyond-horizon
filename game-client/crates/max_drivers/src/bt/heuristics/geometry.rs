//! Chebyshev metric, cell sets, static unit data and the map the driver sees.
//!
//! Split from `heuristics` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// The metric and its cells
// ---------------------------------------------------------------------------

/// `true` when `cell` is inside the map.
pub fn in_bounds(cell: Point) -> bool {
    cell.x >= 0 && cell.y >= 0 && cell.x < MAP_WIDTH && cell.y < MAP_HEIGHT
}

/// The Chebyshev ring `R(p, radius)` clipped by the map border, in a stable order.
///
/// The order is `y` ascending then `x` ascending: the same ring is the same vector on
/// every run, which is what the deterministic tie-breaks rely on.
pub fn ring(center: Point, radius: i16) -> Vec<Point> {
    let radius = radius.max(0);
    let mut cells = Vec::with_capacity(8 * usize::try_from(radius.max(1)).unwrap_or(1));

    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx.abs().max(dy.abs()) != radius {
                continue;
            }

            let cell = Point::new(center.x.saturating_add(dx), center.y.saturating_add(dy));

            if in_bounds(cell) {
                cells.push(cell);
            }
        }
    }

    cells
}

/// The Chebyshev disc `D(p, radius)` clipped by the map border, in a stable order.
pub fn disk(center: Point, radius: i16) -> Vec<Point> {
    let radius = radius.max(0);
    let mut cells = Vec::new();

    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let cell = Point::new(center.x.saturating_add(dx), center.y.saturating_add(dy));

            if in_bounds(cell) {
                cells.push(cell);
            }
        }
    }

    cells
}

/// The 4×4 resource window of the built-in AI: `x−1..=x+2`, `y−1..=y+2`
/// (`create.rs:379-389`).
pub fn window_4x4(corner: Point) -> Vec<Point> {
    let mut cells = Vec::with_capacity(16);

    for dy in -1..=2 {
        for dx in -1..=2 {
            let cell = Point::new(corner.x.saturating_add(dx), corner.y.saturating_add(dy));

            if in_bounds(cell) {
                cells.push(cell);
            }
        }
    }

    cells
}

/// The footprint of a building — `unit_size(footprint)` cells per side.
pub fn footprint_cells(corner: Point, size: i16) -> Vec<Point> {
    let mut cells = Vec::with_capacity(usize::try_from(size.max(1)).unwrap_or(1).pow(2));

    for dy in 0..size.max(1) {
        for dx in 0..size.max(1) {
            cells.push(Point::new(
                corner.x.saturating_add(dx),
                corner.y.saturating_add(dy),
            ));
        }
    }

    cells
}

/// The perimeter cells one cell outside a `size × size` footprint at `corner`.
///
/// This is the clearance ring of a building: the oracle's `MarkBuildingAreas`
/// (`taskmanagebuildings.cpp:223-243`) keeps new anchors out of the immediate ring of
/// an existing structure, and the port keeps the same ring around a factory so a
/// second structure cannot close its exit or hem it in.
pub fn footprint_ring(corner: Point, size: i16) -> Vec<Point> {
    let footprint = footprint_cells(corner, size.max(1));
    let mut ring = Vec::new();

    for dy in -1..=size.max(1) {
        for dx in -1..=size.max(1) {
            let cell = Point::new(corner.x.saturating_add(dx), corner.y.saturating_add(dy));

            if in_bounds(cell) && !footprint.contains(&cell) {
                ring.push(cell);
            }
        }
    }

    ring
}

/// Whether a candidate footprint at `corner` breaks the factory clearance rule.
///
/// Two directions of the rule:
/// * **any** new structure may not stand in the one-cell ring of an existing
///   factory (`MarkBuildingAreas` / `ClearPathways`, `taskmanagebuildings.cpp:223-243`);
///   the factory must keep its exits and its approach free;
/// * a **new factory** must itself have a free one-cell ring in the footprint of every
///   other own structure, so the clearance is symmetric at placement time.
///
/// The other structures (mines, dumps, power) are deliberately exempt: the oracle's
/// resource-first mining placement allows a mine flush with a neighbour when the
/// deposit pays (`TaskManageBuildings::EvaluateSiteValue`, `:590-636`, has no
/// neighbour bonus or penalty).
pub fn blocks_factory_clearance(
    view: &PlayerView,
    corner: Point,
    size: i16,
    placing_factory: bool,
) -> bool {
    let site = footprint_cells(corner, size.max(1));
    let structure = |unit: &ViewUnit| {
        unit.hits > 0
            && unit.flags & unit_flags::STATIONARY != 0
            && unit.unit_type != UnitType::Connector
    };

    for unit in view.own_units.iter().filter(|unit| structure(unit)) {
        if is_factory(unit.unit_type) && unit_exit_ring(unit).iter().any(|cell| site.contains(cell))
        {
            return true;
        }
    }

    if !placing_factory {
        return false;
    }

    let ring = footprint_ring(corner, size.max(1));

    view.own_units
        .iter()
        .filter(|unit| structure(unit))
        .any(|unit| {
            let occupied = footprint_cells(unit.grid, footprint(unit.unit_type).max(1));

            ring.iter().any(|cell| occupied.contains(cell))
        })
}

/// [`blocks_factory_clearance`] for a unit type's footprint.
pub fn blocks_factory_clearance_for_type(
    view: &PlayerView,
    unit_type: UnitType,
    corner: Point,
) -> bool {
    blocks_factory_clearance(
        view,
        corner,
        footprint(unit_type).max(1),
        is_factory(unit_type),
    )
}

/// The summed amount of every resource kind in the **own 2×2 footprint** of a mine —
/// the oracle's `Survey_GetTotalResourcesInArea(site, 1)` (`taskmanagebuildings.cpp:596`).
pub fn footprint_ore(view: &PlayerView, corner: Point) -> i32 {
    let cells = footprint_cells(corner, 2);

    view.map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .filter(|resource| cells.contains(&Point::new(resource.x, resource.y)))
        .map(|resource| i32::from(resource.amount))
        .sum()
}

/// [`footprint_ore`] restricted to the resource cells the caller still wants mined.
pub fn kept_footprint_ore(view: &PlayerView, corner: Point, keep: &impl Fn(&Point) -> bool) -> i32 {
    let cells = footprint_cells(corner, 2);

    view.map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .filter_map(|resource| {
            let cell = Point::new(resource.x, resource.y);

            (cells.contains(&cell) && keep(&cell)).then_some(i32::from(resource.amount))
        })
        .sum()
}

/// The oracle's hard mining-site floor: `raw + gold + fuel >= 10`
/// (`TaskManageBuildings::IsFavorableMiningSite`, `taskmanagebuildings.cpp:648`).
pub const MINING_SITE_FLOOR: i32 = 10;

/// Whether the deposit in a mine's own footprint reaches the oracle's floor.
pub fn is_favorable_mining_site(view: &PlayerView, corner: Point) -> bool {
    footprint_ore(view, corner) >= MINING_SITE_FLOOR
}

/// The perimeter cells one cell outside a container's footprint — its **exit ring**.
///
/// The engine's factory exit (`unit_order::activation_exit_cell`, `taskactivate.cpp:106-167`)
/// starts at `(grid.x - 1, grid.y + size)` and walks the ring in the N, E, S, W order,
/// `size + 1` cells per side. Every ring cell is a possible exit, so the driver treats
/// the whole ring as the factory's exit in the site search and in the exit-clearing
/// branch (owner task 2026-12-17: no plan and no parked own unit may close it).
pub fn unit_exit_ring(unit: &ViewUnit) -> Vec<Point> {
    let size = footprint(unit.unit_type).max(1);
    let footprint = footprint_cells(unit.grid, size);
    let mut ring = Vec::new();

    for dy in -1..=size {
        for dx in -1..=size {
            let cell = Point::new(
                unit.grid.x.saturating_add(dx),
                unit.grid.y.saturating_add(dy),
            );

            if in_bounds(cell) && !footprint.contains(&cell) {
                ring.push(cell);
            }
        }
    }

    ring
}

/// The cell the engine uses as the factory's exit when no mobile unit blocks it:
/// the first ring cell of `activation_exit_cell`'s N, E, S, W walk that no own
/// stationary unit occupies.
pub fn factory_exit_cell(view: &PlayerView, factory: &ViewUnit) -> Option<Point> {
    let size = footprint(factory.unit_type).max(1);
    let blocked: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.hits > 0 && unit.flags & unit_flags::STATIONARY != 0)
        .flat_map(|unit| footprint_cells(unit.grid, footprint(unit.unit_type).max(1)))
        .collect();

    let mut position = Point::new(
        factory.grid.x.saturating_sub(1),
        factory.grid.y.saturating_add(size),
    );

    for direction in (0..8usize).step_by(2) {
        let step = max_core::geo::DIRECTION_OFFSETS[direction];

        for _ in 0..=size {
            position = Point::new(
                position.x.saturating_add(step.x),
                position.y.saturating_add(step.y),
            );

            if in_bounds(position) && !blocked.contains(&position) {
                return Some(position);
            }
        }
    }

    None
}

/// Whether a candidate footprint covers the exit cell of an own factory.
///
/// `flat_site` rejects such a site: the site search reserves the factory exit cell the
/// same way `ClearPathways` reserves it for the built-in AI, so a new building can
/// never close the factory's first way out. The rest of the exit ring stays buildable.
pub fn blocks_factory_exit(view: &PlayerView, corner: Point, size: i16) -> bool {
    let site = footprint_cells(corner, size.max(1));

    view.own_units
        .iter()
        .filter(|unit| unit.hits > 0 && unit.flags & unit_flags::STATIONARY != 0)
        .filter(|unit| is_factory(unit.unit_type))
        .filter_map(|unit| factory_exit_cell(view, unit))
        .any(|cell| site.contains(&cell))
}

/// `C(a, b)` of §3.2 in **half cells**: `2·d∞ + min(|dx|, |dy|)`.
///
/// The oracle charges one per orthogonal step and 1.5 per diagonal one, so the full
/// march cost is `C = d∞ + ½·min`; the doubled form keeps the arithmetic integral.
pub fn march_cost_half(from: Point, to: Point) -> i32 {
    let dx = (i32::from(from.x) - i32::from(to.x)).abs();
    let dy = (i32::from(from.y) - i32::from(to.y)).abs();

    dx.max(dy) * 2 + dx.min(dy)
}

// ---------------------------------------------------------------------------
// Static type data (SC_ATTRI), never the simulation
// ---------------------------------------------------------------------------

/// `R(t) = ATTRIB_RANGE + ATTRIB_ATTACK_RADIUS` — the threat radius of the built-in AI
/// (`strategy.rs:2278-2279`).
pub fn reach(unit_type: UnitType) -> i16 {
    let values = base_unit_values(unit_type);

    i16::try_from(values.get_attribute(ATTRIB_RANGE) + values.get_attribute(ATTRIB_ATTACK_RADIUS))
        .unwrap_or(0)
        .max(0)
}

/// `attack(t) · shots(t)` — the damage of one shot burst (`strategy.rs:2422`).
///
/// `ATTRIB_ROUNDS` is the shot count the oracle multiplies by.
pub fn damage(unit_type: UnitType) -> i32 {
    let values = base_unit_values(unit_type);

    values.get_attribute(ATTRIB_ATTACK).max(0) * values.get_attribute(ATTRIB_ROUNDS).max(0)
}

/// Base `hits` of the type — the durability the threat comparison uses.
pub fn hits(unit_type: UnitType) -> i32 {
    base_unit_values(unit_type)
        .get_attribute(ATTRIB_HITS)
        .max(1)
}

/// `turns_to_build` of the type — the cost basis of the metrics and the `build_time`
/// of a construction order (the team upgrade value is not visible to a driver).
pub fn turns(unit_type: UnitType) -> i32 {
    base_unit_values(unit_type)
        .get_attribute(ATTRIB_TURNS)
        .max(1)
}

/// The raw-material value of one unit — `GetNormalRateBuildCost`
/// (`turns × rate`, `strategy.rs:2563-2572`; naval/complex units pay the heavy
/// plant's rate of 3, the rest the constructor's 2).
pub fn unit_value(unit_type: UnitType) -> i32 {
    let rate = if unit_flags_for(unit_type) & unit_flags::MOBILE_SEA_UNIT != 0 {
        3
    } else {
        2
    };

    turns(unit_type) * rate
}

/// Flags of the type from `SC_UNITS` (`max_core::access::unit_type_flags`).
pub fn unit_flags_for(unit_type: UnitType) -> u32 {
    max_core::unit_type_flags(unit_type)
}

/// A mobile unit that can still act.
pub fn is_mobile(unit: &ViewUnit) -> bool {
    unit.hits > 0 && unit.flags & unit_flags::STATIONARY == 0
}

/// A unit that carries a weapon with ammunition left.
pub fn is_armed(unit: &ViewUnit) -> bool {
    is_mobile(unit) && unit.ammo > 0 && damage(unit.unit_type) > 0
}

/// `true` when `unit` can be given a new movement/attack order this turn.
///
/// A unit that is already walking keeps its route: a second packet would reset it.
/// An **idle** unit (`Await`/`Sentry`) with a leftover route is the exception: a route
/// on an idle unit is stale residue (the engine normalizes the order before the
/// driver sees it), and treating it as busy kept the reference AI from ever re-tasking
/// the engineer of the owner's autosave. A new order replaces the stale route.
pub fn can_be_ordered(unit: &ViewUnit) -> bool {
    let idle = matches!(unit.orders, UnitOrder::Await | UnitOrder::Sentry);

    is_mobile(unit)
        && !unit.in_transit
        && (unit.path_end.is_none() || idle)
        && !matches!(
            unit.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        )
}

// ---------------------------------------------------------------------------
// The map the driver sees
// ---------------------------------------------------------------------------

/// `true` when the cell is land (`SURFACE_TYPE_LAND`, the bit the map bytes carry).
pub fn is_land(view: &PlayerView, cell: Point) -> bool {
    let Some(index) = map_index(view, cell) else {
        return false;
    };

    view.map
        .surface
        .get(index)
        .is_some_and(|byte| byte & 0x01 != 0)
}

/// `true` when the cell is water (`SURFACE_TYPE_WATER`, the bit a hull needs).
pub fn is_water(view: &PlayerView, cell: Point) -> bool {
    let Some(index) = map_index(view, cell) else {
        return false;
    };

    view.map
        .surface
        .get(index)
        .is_some_and(|byte| byte & 0x02 != 0)
}

/// The surface a type travels on, from its `SC_UNITS` flags
/// ([`heuristics::unit_flags_for`]): `0` — land, `1` — sea, `2` — air.
///
/// Several `SC_UNITS` types are **amphibious** (`MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`:
/// `SCOUT`, `CONSTRCT`, `ENGINEER`, `SURVEYOR`, `CLNTRANS`,
/// `access_tests.rs:1245`); they are land types for this classification — a scout
/// fights a tank, not a hull.
pub fn surface_of(unit_type: UnitType) -> u8 {
    let flags = unit_flags_for(unit_type);
    let air = flags & unit_flags::MOBILE_AIR_UNIT != 0;
    let sea = flags & unit_flags::MOBILE_SEA_UNIT != 0;
    let land = flags & unit_flags::MOBILE_LAND_UNIT != 0;

    if air {
        2
    } else if sea && !land {
        1
    } else {
        0
    }
}

/// Whether a weapon of `attacker` can reach a target of `target`.
///
/// The oracle's `GetExtendedWeightTable` zeroes the types whose weapon does not reach the
/// surface of the target (`build_orders.rs:198-275`, §2.2 of the training document): a
/// shore gun does not shoot a submerged hull, a tank does not shoot a ship, a hull does
/// not shoot a plane. Air reaches everything; sea reaches sea; land reaches land and the
/// buildings that stand on it. The rule keeps the tree from marching a land group into
/// the sea after an enemy it could never hit.
pub fn reaches_surface(attacker: UnitType, target: UnitType) -> bool {
    match surface_of(attacker) {
        2 => true,
        1 => surface_of(target) == 1,
        _ => surface_of(target) == 0,
    }
}

/// Whether the weapon of `attacker` can hit a target of type `target`
/// (`Access_IsValidAttackTarget` / `Access_GetValidAttackTargetTypes`,
/// `access.cpp:1841-1993`).
///
/// The oracle's target-type mask supersedes the movement-surface rule of
/// [`reaches_surface`]: the anti-air family (`SP_FLAK`, `ANTIAIR`, `FASTBOAT`,
/// `FIGHTER`) carries an air-only target set while its own hull is land, sea or a
/// stationary turret, so the surface rule would wrongly exclude the aircraft it
/// exists to shoot. The mask is still combined with the surface rule for the other
/// weapons, so a land group does not march into the sea after a hull it cannot reach.
/// For `MobileAntiAir` (`SP_FLAK`) this rejects a ground `Scout`: the type mask is
/// `MOBILE_AIR_UNIT` only.
pub fn can_attack_target(attacker: UnitType, target: UnitType) -> bool {
    if !max_core::access::is_valid_attack_target_type(attacker, target) {
        return false;
    }

    if max_core::access::valid_attack_target_types(attacker) == unit_flags::MOBILE_AIR_UNIT {
        return true;
    }

    reaches_surface(attacker, target)
}

/// The `y * width + x` index of a cell in the view's surface.
pub fn map_index(view: &PlayerView, cell: Point) -> Option<usize> {
    if !in_bounds(cell) {
        return None;
    }

    Some(
        usize::try_from(cell.y).ok()? * usize::try_from(view.map.width).ok()?
            + usize::try_from(cell.x).ok()?,
    )
}

/// Any own or visible unit occupying `cell`, footprint aware.
pub fn unit_on_cell(view: &PlayerView, cell: Point) -> bool {
    unit_blocks(view, cell, 1, None)
}

/// `true` when the footprint of a unit overlaps the footprint of `corner`.
///
/// A 2×2 building occupies four cells, not only its corner: two buildings that share a
/// corner cell are an overlap even though their `grid` differs.
///
/// `ignore` — a unit that does not block the site. The construction site of a mobile
/// builder covers the builder himself (`UnitInfo::StartBuilding` deploys the utilities
/// under the buyer; `PrepareConstructionSite` displaces the other units,
/// `unitinfo.cpp:4122-4145`), so the builder must not disqualify the only cells he is
/// allowed to build on.
pub fn unit_blocks(view: &PlayerView, corner: Point, size: i16, ignore: Option<UnitId>) -> bool {
    let cells = footprint_cells(corner, size.max(1));

    let own = view.own_units.iter().any(|unit| {
        if ignore.is_some_and(|id| id.0 == unit.id) {
            return false;
        }

        let unit_size = if unit.flags & unit_flags::STATIONARY != 0 {
            footprint(unit.unit_type)
        } else {
            1
        };

        footprint_cells(unit.grid, unit_size)
            .iter()
            .any(|cell| cells.contains(cell))
    });

    if own {
        return true;
    }

    view.visible_units.iter().any(|unit| {
        let unit_size = if unit_flags_for(unit.unit_type) & unit_flags::STATIONARY != 0 {
            footprint(unit.unit_type)
        } else {
            1
        };

        footprint_cells(unit.grid, unit_size)
            .iter()
            .any(|cell| cells.contains(cell))
    })
}

/// The summed resource amount of one kind inside the 4×4 window of `corner`.
pub fn ore_of_kind(view: &PlayerView, corner: Point, kind: ResourceKind) -> i32 {
    let window = window_4x4(corner);

    view.map
        .resources
        .iter()
        .filter(|resource| resource.kind == kind)
        .filter(|resource| window.contains(&Point::new(resource.x, resource.y)))
        .map(|resource| i32::from(resource.amount))
        .sum()
}

/// The summed resource amount of one kind in the **footprint** of a mining station:
/// the square `[corner, corner + 1]` of the 2×2 building, exactly the area
/// `Survey_GetResourcesInArea(grid, 1)` / `SetInitialMining` (`alloc.rs`,
/// `units_manager.cpp:1490`) reads.
///
/// Distinct from [`ore_of_kind`]: that is the built-in AI's 4×4 **planning** window
/// (`create.rs:379-389`). A mine can stand next to ore in the planning window and still
/// have a barren own footprint, so the allocation must follow this footprint and never
/// assign a kind the mine cannot draw (`Q-AI-08`).
pub fn footprint_ore_of_kind(view: &PlayerView, corner: Point, kind: ResourceKind) -> i32 {
    let cells = footprint_cells(corner, footprint(UnitType::MiningStation));

    view.map
        .resources
        .iter()
        .filter(|resource| resource.kind == kind)
        .filter(|resource| cells.contains(&Point::new(resource.x, resource.y)))
        .map(|resource| i32::from(resource.amount))
        .sum()
}

/// `Ore(c)` of §3.4 — every resource kind summed over the 4×4 window.
pub fn ore_window(view: &PlayerView, corner: Point) -> i32 {
    ore_of_kind(view, corner, ResourceKind::Raw)
        + ore_of_kind(view, corner, ResourceKind::Fuel)
        + ore_of_kind(view, corner, ResourceKind::Gold)
}

/// `Ore(c)` restricted to the resource cells the caller still wants mined.
pub fn kept_ore(view: &PlayerView, corner: Point, keep: &impl Fn(&Point) -> bool) -> i32 {
    let window = window_4x4(corner);

    view.map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .filter(|resource| {
            let cell = Point::new(resource.x, resource.y);

            window.contains(&cell) && keep(&cell)
        })
        .map(|resource| i32::from(resource.amount))
        .sum()
}

/// `Flat(c)` of §3.4 — the building footprint is land and free of units.
///
/// A footprint that would cover an own factory's exit cell is not flat either: that
/// cell is the factory's first way out (`factory_exit_cell`).
///
/// `ignore` — a unit that does not block the site (see [`unit_blocks`]): the builder
/// himself stands on the anchor of his own construction site.
pub fn flat_site(view: &PlayerView, corner: Point, size: i16, ignore: Option<UnitId>) -> bool {
    let cells = footprint_cells(corner, size.max(1));

    !cells.is_empty()
        && cells
            .iter()
            .all(|cell| in_bounds(*cell) && is_land(view, *cell))
        && !unit_blocks(view, corner, size.max(1), ignore)
        && !blocks_factory_exit(view, corner, size.max(1))
}

/// The team's centre of mass (`team_cluster_coordinates`, `strategy.rs:2607-2636`),
/// rounded towards zero so the value is stable.
pub fn hub(view: &PlayerView) -> Point {
    let units: Vec<&ViewUnit> = view.own_units.iter().filter(|unit| unit.hits > 0).collect();

    if units.is_empty() {
        return Point::new(0, 0);
    }

    let count = i32::try_from(units.len()).unwrap_or(1);
    let mut sum_x = 0i32;
    let mut sum_y = 0i32;

    for unit in units {
        sum_x += i32::from(unit.grid.x);
        sum_y += i32::from(unit.grid.y);
    }

    Point::new((sum_x / count) as i16, (sum_y / count) as i16)
}
