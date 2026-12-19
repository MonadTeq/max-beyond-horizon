//! Site and target scoring of the tree, and its small unit predicates.
//!
//! Split from `heuristics` under HR-2.2; behaviour-neutral.

use super::*;

use crate::bt::utility;

// ---------------------------------------------------------------------------
// Site scoring (§3.4)
// ---------------------------------------------------------------------------

/// Weight of the resource window in `E_mine`.
///
/// The weights are the tree's data, tuned during the cycle-1 training run: a high
/// `SITE_WEIGHT_HUB` keeps the expansion next to the base instead of the richer but
/// distant field (the constructor then walks half the map and never finishes inside a
/// normal match). These constants are the magnitudes of the default [`ValueWeights`]
/// block (`ai-memory-architecture.md` §3.2); the scoring reads the block, the
/// constants stay as the compatibility surface.
pub const MINE_WEIGHT_ORE: i32 = ValueWeights::DEFAULT.resource;
/// Weight of the distance to the team hub in `E_mine` and `E_build`.
pub const SITE_WEIGHT_HUB: i32 = -ValueWeights::DEFAULT.proximity;
/// Weight of the threat sum in both site scores.
pub const SITE_WEIGHT_THREAT: i32 = -ValueWeights::DEFAULT.threat;
/// Penalty of an unusable (`Flat = 0`) site in `E_mine`.
pub const MINE_WEIGHT_FLAT: i32 = -ValueWeights::DEFAULT.flat;
/// Weight of the base connectivity in `E_build`.
pub const BUILD_WEIGHT_CONNECTIVITY: i32 = ValueWeights::DEFAULT.connectivity;
/// Radius of the ring scan around the resource cells and the hub (§3.4: `≤ 8`).
pub const SITE_SEARCH_RADIUS: i16 = 8;

/// `E_mine(c)` of §3.4 at a clipped, integral score.
pub fn mine_site_score(view: &PlayerView, threat: &ThreatMap, corner: Point) -> i32 {
    mine_site_score_with_weights(view, threat, corner, ValueWeights::DEFAULT)
}

/// `E_mine(c)` under an explicit weight block.
pub fn mine_site_score_with_weights(
    view: &PlayerView,
    threat: &ThreatMap,
    corner: Point,
    weights: ValueWeights,
) -> i32 {
    mine_site_score_with_ore_and_weights(
        ore_window(view, corner),
        view,
        threat,
        corner,
        None,
        weights,
    )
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
    mine_site_score_with_ore_and_weights(ore, view, threat, corner, ignore, ValueWeights::DEFAULT)
}

/// [`mine_site_score_with_ore`] under an explicit weight block.
pub fn mine_site_score_with_ore_and_weights(
    ore: i32,
    view: &PlayerView,
    threat: &ThreatMap,
    corner: Point,
    ignore: Option<UnitId>,
    weights: ValueWeights,
) -> i32 {
    let features = ValueFeatures {
        threat: threat.damage_at(corner),
        resource: ore,
        proximity: i32::from(chebyshev(corner, hub(view))),
        front: 0,
        connectivity: 0,
        flat: flat_site(view, corner, 2, ignore),
    };

    weights.mine_value(&features)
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
    let mut field = ValueField::default();

    best_mine_site_for_with(view, threat, keep, ignore, &mut field)
}

/// The cells of every unit footprint that blocks a site (`unit_blocks`), in cell order.
///
/// Precomputed once per site search: `unit_blocks` rebuilds this list for every
/// candidate corner, which made a full-visibility late-game search exceed the driver's
/// watchdog window.
pub(super) fn blocked_unit_cells(view: &PlayerView, ignore: Option<UnitId>) -> Vec<Point> {
    let mut cells: Vec<Point> = Vec::new();

    for unit in &view.own_units {
        if ignore.is_some_and(|id| id.0 == unit.id) {
            continue;
        }

        let size = if unit.flags & unit_flags::STATIONARY != 0 {
            footprint(unit.unit_type)
        } else {
            1
        };

        cells.extend(footprint_cells(unit.grid, size));
    }

    for unit in &view.visible_units {
        let size = if unit_flags_for(unit.unit_type) & unit_flags::STATIONARY != 0 {
            footprint(unit.unit_type)
        } else {
            1
        };

        cells.extend(footprint_cells(unit.grid, size));
    }

    cells.sort_by_key(|cell| (cell.x, cell.y));
    cells.dedup();

    cells
}

/// The footprint cells of every own stationary building, in cell order.
fn own_building_cells(view: &PlayerView) -> Vec<Point> {
    let mut cells: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .flat_map(|unit| footprint_cells(unit.grid, footprint(unit.unit_type).max(1)))
        .collect();

    cells.sort_by_key(|cell| (cell.x, cell.y));
    cells.dedup();

    cells
}

/// The cells of every own factory's first exit (`blocks_factory_exit`).
pub(super) fn own_exit_cells(view: &PlayerView) -> Vec<Point> {
    view.own_units
        .iter()
        .filter(|unit| unit.hits > 0 && unit.flags & unit_flags::STATIONARY != 0)
        .filter(|unit| is_factory(unit.unit_type))
        .filter_map(|unit| factory_exit_cell(view, unit))
        .collect()
}

/// `flat_site` against precomputed blockers: in bounds, land, free, no factory exit.
pub(super) fn flat_for_search(
    view: &PlayerView,
    corner: Point,
    size: i16,
    blocked: &[Point],
    exits: &[Point],
) -> bool {
    let footprint = footprint_cells(corner, size.max(1));

    !footprint.is_empty()
        && footprint
            .iter()
            .all(|cell| in_bounds(*cell) && is_land(view, *cell))
        && !footprint.iter().any(|cell| sorted_contains(blocked, *cell))
        && !footprint.iter().any(|cell| sorted_contains(exits, *cell))
}

/// `Connectivity(c)` against the precomputed own-building cells.
fn connectivity_of(building_cells: &[Point], corner: Point) -> i32 {
    let neighbours = ring(corner, 1);

    if neighbours.is_empty() {
        return 0;
    }

    let connected = neighbours
        .iter()
        .filter(|cell| sorted_contains(building_cells, **cell))
        .count();

    i32::try_from(connected * 10 / neighbours.len()).unwrap_or(0)
}

/// [`best_mine_site_for`] under the weight block and lazy value field of `field`.
///
/// The candidate score is the value function `ValueWeights::mine_value` applied to the
/// candidate's integer features (the threat and hub proximity come from the value-field
/// cache); the playact `UtilitySelector` ranks the candidates, the tie key is
/// `(distance to the hub, cell.x, cell.y)`.
pub fn best_mine_site_for_with(
    view: &PlayerView,
    threat: &ThreatMap,
    keep: impl Fn(&Point) -> bool,
    ignore: Option<UnitId>,
    field: &mut ValueField,
) -> Option<Point> {
    let weights = field.weights;
    let mut candidates: Vec<(utility::UtilityScore, (i32, i16, i16), Point)> = Vec::new();

    let blocked = blocked_unit_cells(view, ignore);
    let exits = own_exit_cells(view);

    let mut corners: Vec<Point> = Vec::new();

    for resource in &view.map.resources {
        if resource.amount == 0 {
            continue;
        }

        let cell = Point::new(resource.x, resource.y);

        if !keep(&cell) {
            continue;
        }

        for radius in 1..=SITE_SEARCH_RADIUS {
            corners.extend(ring(cell, radius));
        }
    }

    corners.sort_by_key(|corner| (corner.x, corner.y));
    corners.dedup();

    for corner in corners {
        if !flat_for_search(view, corner, 2, &blocked, &exits)
            || blocks_factory_clearance(view, corner, 2, false)
        {
            continue;
        }

        // The oracle's site value for a mine is the deposit of its **own 2×2
        // footprint** (`Survey_GetTotalResourcesInArea(site, 1)`,
        // `taskmanagebuildings.cpp:596`) plus the favorable-deposit floor of
        // `IsFavorableMiningSite` (`:648`). A mine may stand flush with a neighbour
        // when that footprint pays: there is no adjacency bonus or clearance penalty
        // on a mining site.
        let ore = kept_footprint_ore(view, corner, &keep);

        if ore < MINING_SITE_FLOOR {
            continue;
        }

        let features = ValueFeatures {
            threat: field.threat_at(threat, corner),
            resource: ore,
            proximity: field.proximity_at(view, corner),
            front: 0,
            connectivity: 0,
            flat: true,
        };
        let tie = (features.proximity, corner.x, corner.y);

        candidates.push((
            utility::UtilityScore::cell(features, utility::CellPurpose::Mine),
            tie,
            corner,
        ));
    }

    utility::pick_with_ties(weights, candidates)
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
    build_site_score_with_weights(view, threat, corner, ValueWeights::DEFAULT)
}

/// `E_build(c)` under an explicit weight block.
pub fn build_site_score_with_weights(
    view: &PlayerView,
    threat: &ThreatMap,
    corner: Point,
    weights: ValueWeights,
) -> i32 {
    let features = ValueFeatures {
        threat: threat.damage_at(corner),
        resource: 0,
        proximity: i32::from(chebyshev(corner, hub(view))),
        front: 0,
        connectivity: connectivity(view, corner),
        flat: true,
    };

    weights.build_value(&features)
}

/// The best building corner next to the base, or `None`.
///
/// The scan walks the rings `1..=`[`SITE_SEARCH_RADIUS`] around every own building —
/// the "grow the complex" practice of §1.4 — and keeps the corner with the highest
/// [`build_site_score`]; ties resolve by distance to the hub, then the cell order.
///
/// `unit_type` selects the footprint and the factory clearance rule: a factory keeps
/// one free cell around it, the other structures may stand flush (owner task
/// 2026-12-18, rules 1-2 of `economy-placement-rules.md`).
///
/// `ignore` — the builder of the site (see [`unit_blocks`]).
pub fn best_build_site(
    view: &PlayerView,
    threat: &ThreatMap,
    unit_type: UnitType,
    ignore: Option<UnitId>,
) -> Option<Point> {
    let mut field = ValueField::default();

    best_build_site_with(view, threat, unit_type, ignore, &mut field)
}

/// Whether the cell-ordered set `cells` contains `cell`.
fn sorted_contains(cells: &[Point], cell: Point) -> bool {
    cells
        .binary_search_by_key(&(cell.x, cell.y), |p| (p.x, p.y))
        .is_ok()
}

/// [`best_build_site`] under the weight block and lazy value field of `field`.
///
/// The candidate score is the value function `ValueWeights::build_value` applied to the
/// candidate's integer features (threat, hub proximity and connectivity come from the
/// value-field cache); the playact `UtilitySelector` ranks the candidates, the tie key is
/// `(distance to the hub, cell.x, cell.y)`.
pub fn best_build_site_with(
    view: &PlayerView,
    threat: &ThreatMap,
    unit_type: UnitType,
    ignore: Option<UnitId>,
    field: &mut ValueField,
) -> Option<Point> {
    let weights = field.weights;
    let size = unit_footprint(unit_type);
    let placing_factory = is_factory(unit_type);
    let anchors: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.flags & unit_flags::STATIONARY != 0)
        .map(|unit| unit.grid)
        .collect();

    if anchors.is_empty() {
        return None;
    }

    let mut candidates: Vec<(utility::UtilityScore, (i32, i16, i16), Point)> = Vec::new();

    // Every anchor scans the same rings; collect the corners once and score each unique
    // cell. The blocking footprint, the connectivity rings and the factory exit cells
    // are the same for every candidate; stamp them once instead of rebuilding a
    // `Vec<Point>` per unit inside `unit_blocks`/`connectivity`/`blocks_factory_exit` for
    // every corner (the 100-turn observation's late-game search crossed the 250 ms
    // watchdog without this).
    let blocked = blocked_unit_cells(view, ignore);
    let exits = own_exit_cells(view);
    let building_cells = own_building_cells(view);

    let mut corners: Vec<Point> = Vec::new();

    for anchor in anchors {
        for radius in 1..=SITE_SEARCH_RADIUS {
            corners.extend(ring(anchor, radius));
        }
    }

    corners.sort_by_key(|corner| (corner.x, corner.y));
    corners.dedup();

    for corner in corners {
        if !flat_for_search(view, corner, size, &blocked, &exits)
            || blocks_factory_clearance(view, corner, size, placing_factory)
        {
            continue;
        }

        let connectivity = connectivity_of(&building_cells, corner);

        let features = ValueFeatures {
            threat: field.threat_at(threat, corner),
            resource: 0,
            proximity: field.proximity_at(view, corner),
            front: 0,
            connectivity,
            flat: true,
        };
        let tie = (features.proximity, corner.x, corner.y);

        candidates.push((
            utility::UtilityScore::cell(features, utility::CellPurpose::Build),
            tie,
            corner,
        ));
    }

    utility::pick_with_ties(weights, candidates)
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
    if !flat_site(view, site, unit_footprint(unit_type), ignore)
        || blocks_factory_clearance_for_type(view, unit_type, site)
    {
        return false;
    }

    if unit_type == UnitType::MiningStation {
        return is_favorable_mining_site(view, site);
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
///
/// The magnitudes of the default [`ValueWeights`] target block; the scoring reads the
/// block, the constants stay as the compatibility surface.
pub const TARGET_WEIGHT_PRIORITY: i32 = ValueWeights::DEFAULT.target_priority;
/// Weight of the oracle's `GetTargetWorth` term.
pub const TARGET_WEIGHT_WORTH: i32 = ValueWeights::DEFAULT.target_worth;
/// Weight of the normalized Chebyshev distance to the target.
pub const TARGET_WEIGHT_DISTANCE: i32 = -ValueWeights::DEFAULT.target_distance;
/// Weight of the "how much of the target's durability is left" term.
pub const TARGET_WEIGHT_DAMAGE: i32 = -ValueWeights::DEFAULT.target_damage;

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

/// The integer features of `P(t)` for `attacker` against a target of `target_type`
/// at `target_cell` (the value function consumes these; the legacy `target_score` is
/// their default-weight projection).
pub fn target_features(
    attacker: &ViewUnit,
    target_type: UnitType,
    target_cell: Point,
    target_hits: i32,
    projected_damage: i32,
) -> TargetFeatures {
    let distance = chebyshev(attacker.grid, target_cell);
    let reach_radius = reach(attacker.unit_type).max(1);
    let one_shot = projected_damage >= target_hits;
    let hits = target_hits.max(1);

    TargetFeatures {
        priority: target_priority(target_type, one_shot),
        worth: target_worth(target_type),
        distance_term: (i32::from(distance) * 16 / i32::from(reach_radius.max(1))).min(0x200),
        damage_term: (hits - projected_damage).max(0) * 16 / hits,
        distance,
    }
}

/// `P(t)` for `attacker` against a visible enemy of `target_type` at `target_cell`.
pub fn target_score(
    attacker: &ViewUnit,
    target_type: UnitType,
    target_cell: Point,
    target_hits: i32,
    projected_damage: i32,
) -> TargetScore {
    target_score_with_weights(
        attacker,
        target_type,
        target_cell,
        target_hits,
        projected_damage,
        ValueWeights::DEFAULT,
    )
}

/// `P(t)` under an explicit weight block.
pub fn target_score_with_weights(
    attacker: &ViewUnit,
    target_type: UnitType,
    target_cell: Point,
    target_hits: i32,
    projected_damage: i32,
    weights: ValueWeights,
) -> TargetScore {
    let features = target_features(
        attacker,
        target_type,
        target_cell,
        target_hits,
        projected_damage,
    );

    weights.action_value(&features)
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

/// Whether an own mine's **own footprint** contains this resource cell.
///
/// A mine draws only from its 2×2 footprint (`SetInitialMining` /
/// `Survey_GetResourcesInArea(grid, 1)`), so a resource cell in the 4×4 planning
/// window but outside the footprint stays available for a new mine. That is what lets
/// a second mine stand flush with the first when its own square pays (owner task
/// 2026-12-18, rule 1 of `economy-placement-rules.md`).
pub fn mine_covers(mine: &ViewUnit, resource: Point) -> bool {
    footprint_cells(mine.grid, footprint(mine.unit_type).max(1)).contains(&resource)
}
