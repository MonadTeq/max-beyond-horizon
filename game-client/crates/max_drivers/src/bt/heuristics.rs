//! Chebyshev heuristics of the training tree (`scripted-ai-training.md` §3).
//!
//! Every estimate in this module uses **one** metric: the Chebyshev distance
//! `d∞(a, b) = max(|dx|, |dy|)` of the eight-way grid. Rings are
//! `R(p, k) = { c : d∞(p, c) = k }`, discs are `D(p, k) = { c : d∞(p, c) ≤ k }`; the
//! march estimate carries the oracle's diagonal surcharge
//! `C(a, b) = d∞ + ½·min(|dx|, |dy|)` (§3.2).
//!
//! The inputs are the driver's own observation (`PlayerView`) and the static unit
//! tables of `max_core` (`SC_ATTRI`); the never-touched inputs are the simulation's
//! `AiState`, `ResourceMap` and `Randomizer` (§3.6, §4.2 of the design). The
//! score weights below are the tree's **data**, not canon: they tune the baseline
//! and are expected to change during training.
//!
//! # Formulae (analyst's §3)
//!
//! * threat rings — [`crate::bt::ThreatMap::damage_at`]: `T(c) = Σ w(e)·(R(e) −
//!   k)/R(e)`, `R(e) = range(e) + attack_radius(e)`, `w(e) = base_weight ·
//!   attack(e) · shots(e)`; a cell is lethal when `T(c) ≥ hits(u)`;
//! * mine site — [`best_mine_site`]: `E_mine(c) = α·Ore(c) − β·d∞(c, hub) −
//!   γ·T(c) − δ·(1 − Flat(c))`, `Ore(c)` summed over the 4×4 window of the
//!   built-in AI (`create.rs:379-389`), candidates by rings `d∞ ≤ 8`;
//! * building site — [`best_build_site`]: `E_build(c) = α'·Connectivity(c) −
//!   β'·d∞(c, hub) − γ'·T(c)`;
//! * target score — [`TargetScore`]: the oracle's priority/`TaskKillUnit` demand
//!   re-expressed with static type data and the Chebyshev reach of the attack.

use max_core::enums::{unit_flags, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::ResourceKind;
use max_core::observer::{PlayerView, ViewUnit};
use max_core::production::{footprint, is_factory, is_mobile_builder};
use max_core::unit::UnitId;
use max_core::{
    base_unit_values, ATTRIB_ATTACK, ATTRIB_ATTACK_RADIUS, ATTRIB_HITS, ATTRIB_RANGE,
    ATTRIB_ROUNDS, ATTRIB_TURNS,
};

use super::blackboard::{chebyshev, ThreatMap};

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
pub fn can_be_ordered(unit: &ViewUnit) -> bool {
    is_mobile(unit)
        && !unit.in_transit
        && unit.path_end.is_none()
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
/// `ignore` — a unit that does not block the site (see [`unit_blocks`]): the builder
/// himself stands on the anchor of his own construction site.
pub fn flat_site(view: &PlayerView, corner: Point, size: i16, ignore: Option<UnitId>) -> bool {
    let cells = footprint_cells(corner, size.max(1));

    !cells.is_empty()
        && cells
            .iter()
            .all(|cell| in_bounds(*cell) && is_land(view, *cell))
        && !unit_blocks(view, corner, size.max(1), ignore)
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

// ---------------------------------------------------------------------------
// Site scoring (§3.4)
// ---------------------------------------------------------------------------

/// Weight of the resource window in `E_mine`.
///
/// The weights are the tree's data, tuned during the cycle-1 training run: a high
/// `SITE_WEIGHT_HUB` keeps the expansion next to the base instead of the richer but
/// distant field (the constructor then walks half the map and never finishes inside a
/// normal match).
pub const MINE_WEIGHT_ORE: i32 = 1;
/// Weight of the distance to the team hub in `E_mine` and `E_build`.
pub const SITE_WEIGHT_HUB: i32 = 4;
/// Weight of the threat sum in both site scores.
pub const SITE_WEIGHT_THREAT: i32 = 2;
/// Penalty of an unusable (`Flat = 0`) site in `E_mine`.
pub const MINE_WEIGHT_FLAT: i32 = 24;
/// Weight of the base connectivity in `E_build`.
pub const BUILD_WEIGHT_CONNECTIVITY: i32 = 8;
/// Radius of the ring scan around the resource cells and the hub (§3.4: `≤ 8`).
pub const SITE_SEARCH_RADIUS: i16 = 8;

/// `E_mine(c)` of §3.4 at a clipped, integral score.
pub fn mine_site_score(view: &PlayerView, threat: &ThreatMap, corner: Point) -> i32 {
    mine_site_score_with_ore(ore_window(view, corner), view, threat, corner, None)
}

/// `E_mine(c)` with an explicit resource value (the caller may count only unmined
/// resource cells) and an ignored unit (see [`unit_blocks`]).
pub fn mine_site_score_with_ore(
    ore: i32,
    view: &PlayerView,
    threat: &ThreatMap,
    corner: Point,
    ignore: Option<UnitId>,
) -> i32 {
    let distance = i32::from(chebyshev(corner, hub(view)));
    let danger = threat.damage_at(corner);
    let flat = if flat_site(view, corner, 2, ignore) {
        1
    } else {
        0
    };

    MINE_WEIGHT_ORE * ore
        - SITE_WEIGHT_HUB * distance
        - SITE_WEIGHT_THREAT * danger
        - MINE_WEIGHT_FLAT * (1 - flat)
}

/// The best mine corner next to a resource cell, or `None` when every candidate is
/// unusable.
///
/// Candidates are the rings `1..=`[`SITE_SEARCH_RADIUS`] around every resource cell the
/// slot can see (§3.4); the tie-break is the plain Chebyshev distance to the hub, then
/// the cell order — never the RNG, so a construction site is reproducible.
pub fn best_mine_site(view: &PlayerView, threat: &ThreatMap) -> Option<Point> {
    best_mine_site_for(view, threat, |_| true, None)
}

/// [`best_mine_site`] restricted to resource cells the predicate accepts.
///
/// `ignore` — the builder of the site: his own footprint does not make the anchor
/// unusable (the site covers him, `UnitInfo::StartBuilding`).
pub fn best_mine_site_for(
    view: &PlayerView,
    threat: &ThreatMap,
    keep: impl Fn(&Point) -> bool,
    ignore: Option<UnitId>,
) -> Option<Point> {
    let team_hub = hub(view);
    let mut candidates: Vec<(i32, i32, i16, i16, Point)> = Vec::new();

    for resource in &view.map.resources {
        if resource.amount == 0 {
            continue;
        }

        let cell = Point::new(resource.x, resource.y);

        if !keep(&cell) {
            continue;
        }

        for radius in 1..=SITE_SEARCH_RADIUS {
            for corner in ring(cell, radius) {
                if !flat_site(view, corner, 2, ignore) {
                    continue;
                }

                // A mine that does not stand on a deposit mines nothing (§1.4): the
                // 4×4 window of the candidate must carry resources the caller still
                // wants mined. Without this the `−β·d∞` term can pull the site to the
                // far edge of the search ring, where only an already-mined deposit is
                // in the window.
                let ore = kept_ore(view, corner, &keep);

                if ore <= 0 {
                    continue;
                }

                let score = mine_site_score_with_ore(ore, view, threat, corner, ignore);
                let distance = i32::from(chebyshev(corner, team_hub));

                candidates.push((score, distance, corner.x, corner.y, corner));
            }
        }
    }

    candidates
        .sort_by_key(|(score, distance, x, y, _)| (std::cmp::Reverse(*score), *distance, *x, *y));

    candidates.first().map(|(_, _, _, _, cell)| *cell)
}

/// `Connectivity(c)` of §3.4 — the share of ring-1 cells occupied by an own building.
pub fn connectivity(view: &PlayerView, corner: Point) -> i32 {
    let buildings: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .flat_map(|unit| {
            let size = footprint(unit.unit_type);

            footprint_cells(unit.grid, size)
        })
        .collect();

    let neighbours = ring(corner, 1);

    if neighbours.is_empty() {
        return 0;
    }

    let connected = neighbours
        .iter()
        .filter(|cell| buildings.contains(cell))
        .count();

    i32::try_from(connected * 10 / neighbours.len()).unwrap_or(0)
}

/// `E_build(c)` of §3.4.
pub fn build_site_score(view: &PlayerView, threat: &ThreatMap, corner: Point) -> i32 {
    let link = connectivity(view, corner);
    let distance = i32::from(chebyshev(corner, hub(view)));
    let danger = threat.damage_at(corner);

    BUILD_WEIGHT_CONNECTIVITY * link - SITE_WEIGHT_HUB * distance - SITE_WEIGHT_THREAT * danger
}

/// The best building corner next to the base, or `None`.
///
/// The scan walks the rings `1..=`[`SITE_SEARCH_RADIUS`] around every own building —
/// the "grow the complex" practice of §1.4 — and keeps the corner with the highest
/// [`build_site_score`]; ties resolve by distance to the hub, then the cell order.
///
/// `ignore` — the builder of the site (see [`unit_blocks`]).
pub fn best_build_site(
    view: &PlayerView,
    threat: &ThreatMap,
    size: i16,
    ignore: Option<UnitId>,
) -> Option<Point> {
    let anchors: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .map(|unit| unit.grid)
        .collect();

    if anchors.is_empty() {
        return None;
    }

    let team_hub = hub(view);
    let mut candidates: Vec<(i32, i32, i16, i16, Point)> = Vec::new();

    for anchor in anchors {
        for radius in 1..=SITE_SEARCH_RADIUS {
            for corner in ring(anchor, radius) {
                if !flat_site(view, corner, size, ignore) {
                    continue;
                }

                candidates.push((
                    build_site_score(view, threat, corner),
                    i32::from(chebyshev(corner, team_hub)),
                    corner.x,
                    corner.y,
                    corner,
                ));
            }
        }
    }

    candidates
        .sort_by_key(|(score, distance, x, y, _)| (std::cmp::Reverse(*score), *distance, *x, *y));

    candidates.first().map(|(_, _, _, _, cell)| *cell)
}

/// The building footprint of a type in cells (`production::footprint`, 1 or 2).
pub fn unit_footprint(unit_type: UnitType) -> i16 {
    footprint(unit_type)
}

/// The site anchors that cover `builder` — the builder stands on the site.
///
/// A 1×1 construction anchor is the builder's own cell; a 2×2 building has four
/// corners that contain it (`PointInFootprint`). `UnitInfo::StartBuilding` deploys the
/// utilities at `move_to` and the constructor only slides inside the tape
/// (`unitinfo.cpp:3816-3827`), so an order at one of these anchors starts the site
/// without a walk (the player's `GameManager_PathBuild` confirmation is such an
/// anchor). The order is deterministic: `(by-1, bx-1)`, ..., `(by, bx)`.
pub fn covering_sites(builder: Point, unit_type: UnitType) -> Vec<Point> {
    if unit_footprint(unit_type) == 1 {
        return vec![builder];
    }

    let mut sites = Vec::with_capacity(4);

    for dy in -1..=0 {
        for dx in -1..=0 {
            sites.push(Point::new(
                builder.x.saturating_add(dx),
                builder.y.saturating_add(dy),
            ));
        }
    }

    sites
}

/// Whether `site` is within [`SITE_SEARCH_RADIUS`] of an own stationary building — the
/// anchor set of [`best_build_site`].
pub fn near_own_building(view: &PlayerView, site: Point) -> bool {
    view.own_units
        .iter()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .any(|unit| chebyshev(unit.grid, site) <= SITE_SEARCH_RADIUS)
}

/// Whether a committed construction site is still worth walking to: flat ground for
/// the footprint, and for a mine an ore window that still carries resources.
///
/// Used when the tree keeps its construction intent across turns instead of
/// re-picking the corner every turn (the site score depends on the moving team hub —
/// see [`super::blackboard::AiBlackboard::construction_site`]). `ignore` — the builder
/// himself: he may stand on the anchor (see [`unit_blocks`]).
pub fn site_still_usable(
    view: &PlayerView,
    unit_type: UnitType,
    site: Point,
    ignore: Option<UnitId>,
) -> bool {
    if !flat_site(view, site, unit_footprint(unit_type), ignore) {
        return false;
    }

    if unit_type == UnitType::MiningStation {
        return ore_window(view, site) > 0;
    }

    true
}

/// A 2×2 building (the site search of the tree works on its corner cell).
pub fn is_quad(unit_type: UnitType) -> bool {
    unit_footprint(unit_type) == 2
}

// ---------------------------------------------------------------------------
// Target scoring (§3.5)
// ---------------------------------------------------------------------------

/// Constants of the target score `P(t)` (§3.5); tree data, not canon.
pub const TARGET_WEIGHT_PRIORITY: i32 = 3;
/// Weight of the oracle's `GetTargetWorth` term.
pub const TARGET_WEIGHT_WORTH: i32 = 2;
/// Weight of the normalized Chebyshev distance to the target.
pub const TARGET_WEIGHT_DISTANCE: i32 = 4;
/// Weight of the "how much of the target's durability is left" term.
pub const TARGET_WEIGHT_DAMAGE: i32 = 2;

/// The score of one visible enemy for one attacker (§3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetScore {
    /// `P(t)` — higher is better.
    pub score: i32,
    /// The Chebyshev distance the score was computed at.
    pub distance: i16,
}

/// `Worth(t)` of §2.3 as a type-level value (1..=7).
///
/// The oracle's formula is `rounds × damage × turns × 7 / (hits × 12)` clamped to
/// `1..=7`; all three inputs are static type data, so the driver can compute it
/// without touching the built-in AI's target table.
pub fn target_worth(unit_type: UnitType) -> i32 {
    let values = base_unit_values(unit_type);
    let rounds = values.get_attribute(ATTRIB_ROUNDS).max(1);
    let damage = values.get_attribute(ATTRIB_ATTACK).max(0) * rounds;
    let turns = values.get_attribute(ATTRIB_TURNS).max(1);
    let hits = values.get_attribute(ATTRIB_HITS).max(1);

    ((rounds * damage * turns * 7) / (hits * 12)).clamp(1, 7)
}

/// The priority part of `P(t)`: the oracle's `0xFF − flags` re-expressed as a bonus.
///
/// Armed targets are worth more; a target the group can kill in one exchange and a key
/// facility (§2.3 `IsKeyFacility`) get the oracle's extra weights.
pub fn target_priority(unit_type: UnitType, one_shot: bool) -> i32 {
    let values = base_unit_values(unit_type);
    let attack = values.get_attribute(ATTRIB_ATTACK).max(0);
    let mut score = 0;

    if attack > 0 {
        score += 0x20 + (attack / 8) * 8;
    }

    if one_shot {
        score += 0x40;
    }

    if is_key_facility(unit_type) {
        score += 0x38;
    }

    score
}

/// `AiPlayer::IsKeyFacility` (`strategy.rs:575-590`).
pub fn is_key_facility(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::MiningStation
            | UnitType::EcoSphere
            | UnitType::GoldRefinery
            | UnitType::ResearchCentre
            | UnitType::LightVehiclePlant
            | UnitType::HeavyVehiclePlant
            | UnitType::Shipyard
            | UnitType::AirUnitsPlant
            | UnitType::TrainingHall
            | UnitType::PowerGenerator
            | UnitType::PowerStation
    )
}

/// `P(t)` for `attacker` against a visible enemy of `target_type` at `target_cell`.
pub fn target_score(
    attacker: &ViewUnit,
    target_type: UnitType,
    target_cell: Point,
    target_hits: i32,
    projected_damage: i32,
) -> TargetScore {
    let distance = chebyshev(attacker.grid, target_cell);
    let reach_radius = reach(attacker.unit_type).max(1);
    let one_shot = projected_damage >= target_hits;
    let hits = target_hits.max(1);

    let priority = target_priority(target_type, one_shot);
    let worth = target_worth(target_type);
    let distance_term = i32::from(distance) * 16 / i32::from(reach_radius.max(1));
    let damage_term = (hits - projected_damage).max(0) * 16 / hits;

    TargetScore {
        score: TARGET_WEIGHT_PRIORITY * priority + TARGET_WEIGHT_WORTH * worth
            - TARGET_WEIGHT_DISTANCE * distance_term.min(0x200)
            - TARGET_WEIGHT_DAMAGE * damage_term,
        distance,
    }
}

// ---------------------------------------------------------------------------
// Small predicates used by the tree
// ---------------------------------------------------------------------------

/// `true` for a mobile construction unit (constructor/engineer/bulldozer).
pub fn is_builder(unit: &ViewUnit) -> bool {
    is_mobile_builder(unit.unit_type) && is_mobile(unit)
}

/// `true` when a builder is already on a site: it must not receive a second
/// `ORDER_BUILD` (a constructor switches to `ORDER_AWAIT_TAPE_POSITIONING` while it
/// builds, so the order alone does not tell the site is running).
pub fn is_building(unit: &ViewUnit) -> bool {
    !unit.build_list.is_empty()
        || unit.build_time > 0
        || matches!(
            unit.orders,
            UnitOrder::Build
                | UnitOrder::AwaitTapePositioning
                | UnitOrder::Clear
                | UnitOrder::HaltBuilding
                | UnitOrder::HaltBuilding2
        )
}

/// `true` for a factory (unit producer).
pub fn is_producer(unit: &ViewUnit) -> bool {
    is_factory(unit.unit_type)
}

/// The cheapest observation of "an own mine already covers this resource cell".
pub fn mine_covers(mine: &ViewUnit, resource: Point) -> bool {
    window_4x4(mine.grid).contains(&resource)
}
