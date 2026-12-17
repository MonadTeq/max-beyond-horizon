//! Construction-site selection: the findings of `TaskManageBuildings::FindSite`
//! (`taskmanagebuildings.cpp:892-921`) on the port side.
//!
//! Split from `create_building_plan` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Site selection
// ---------------------------------------------------------------------------

/// The building site is valid: the whole footprint (2×2 or 1×1) is accessible and
/// free of units.
pub(crate) fn is_valid_building_site(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
) -> bool {
    let size = if unit_type.is_quad() { 2 } else { 1 };

    for dy in 0..size {
        for dx in 0..size {
            let grid = Point::new(site.x + dx, site.y + dy);

            if world.map.index(grid.x, grid.y).is_none() {
                return false;
            }

            if crate::access::is_accessible(
                world,
                unit_type,
                team,
                grid,
                crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
            ) == 0
            {
                return false;
            }
        }
    }

    true
}

/// Raw material in a cell (`ResourceMapEntry`): the amount.
pub(crate) fn resource_amount(world: &crate::game::GameState, site: Point) -> i32 {
    if world.map.index(site.x, site.y).is_none() {
        return 0;
    }

    let entry = world.map.resource_at(site.x, site.y);

    i32::from(entry.amount())
}

// ---------------------------------------------------------------------------
// Connected-site preference (deliberate port deviation)
// ---------------------------------------------------------------------------

/// Score added when the candidate footprint touches the team's main complex: the
/// building joins the shared stock at once and needs no connector.
const CONNECTED_SITE_BONUS: i32 = 8;
/// Score added when exactly one connector cell separates the footprint from the
/// complex.
const ONE_CONNECTOR_SITE_BONUS: i32 = 4;
/// Score added when two connector cells separate the footprint from the complex.
const TWO_CONNECTOR_SITE_BONUS: i32 = 1;

/// The team's main connected complex as a cell board — the reference of the
/// connected-site preference in [`find_build_site_for_task`].
///
/// The oracle does **not** look at connectivity when it picks a BUILD SITE
/// (`docs/ai/connected-sites-oracle.md` §2.3): its only proximity term is the
/// distance to the fixed initial base (`taskmanagebuildings.cpp:617`), and the
/// building is attached by `ReconnectBuildings` afterwards. The bonus here is a
/// **deliberate port deviation** (owner decision 2026-12-08, "connected build
/// sites"): the port does not have the oracle's `MarkBuildingAreas`/
/// `LimitBlockSize` spacing pass (`build.rs:44-49`), so nothing else keeps a new
/// plan beside the base, and every detached building costs a connector chain
/// plus, until the chain is finished, a 1-member complex without stock
/// (QA-4AI-01). The bonus only **orders** otherwise valid sites: it removes no
/// candidate, so when no connected cell is free the search still falls back to
/// the whole radius and the oracle's "place, then connect" contract holds. It is
/// deliberately small (a few squared-distance units): it breaks ties between
/// equally distant sites instead of overriding the oracle's distance and resource
/// terms, so the plan set — and with it the builder schedule — stays close to the
/// original.
struct SiteComplex {
    /// `true` for a cell of the main connected component.
    cells: Vec<bool>,
}

/// Whether a point lies on the map (`Access_IsInsideBounds`).
fn site_inside(site: Point) -> bool {
    site.x >= 0 && site.y >= 0 && site.x < crate::geo::MAP_WIDTH && site.y < crate::geo::MAP_HEIGHT
}

impl SiteComplex {
    /// Builds the board from the team's live stationary buildings and connectors,
    /// keeping the **largest** connected component (8-adjacency, the connection
    /// model of `crate::complex::update_connectors`). Ties keep the component with
    /// the lowest cell index, so the result is independent of list order.
    fn gather(world: &crate::game::GameState, team: TeamId) -> Self {
        let mut occupied = vec![false; crate::geo::MAP_TILES];

        for list in [UnitListKind::Stationary, UnitListKind::GroundCover] {
            for id in world.unit_list(list) {
                let Some(unit) = world.unit(*id) else {
                    continue;
                };

                if unit.team != team || unit.hits == 0 || !unit.is_complex_member() {
                    continue;
                }

                let size = if unit.is_quad() { 2 } else { 1 };

                for y in unit.grid.y..unit.grid.y + size {
                    for x in unit.grid.x..unit.grid.x + size {
                        let site = Point::new(x, y);
                        if site_inside(site) {
                            occupied[site.index()] = true;
                        }
                    }
                }
            }
        }

        let mut seen = vec![false; crate::geo::MAP_TILES];
        let mut best: Vec<usize> = Vec::new();

        for (index, taken) in occupied.iter().enumerate() {
            if !*taken || seen[index] {
                continue;
            }

            let mut component = Vec::new();
            let mut stack = vec![index];
            seen[index] = true;

            while let Some(index) = stack.pop() {
                component.push(index);
                let site = Point::from_index(index);

                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }

                        let next = Point::new(site.x + dx, site.y + dy);

                        if !site_inside(next) {
                            continue;
                        }

                        let next_index = next.index();

                        if occupied[next_index] && !seen[next_index] {
                            seen[next_index] = true;
                            stack.push(next_index);
                        }
                    }
                }
            }

            if component.len() > best.len() {
                best = component;
            }
        }

        let mut cells = vec![false; crate::geo::MAP_TILES];

        for index in best {
            cells[index] = true;
        }

        Self { cells }
    }

    /// Connector cells needed between the candidate footprint and the complex:
    /// `Some(0)` — the footprint touches the complex; `Some(1)`/`Some(2)` — one or
    /// two connector cells in between; `None` — farther than that (or no complex).
    ///
    /// Distance is Chebyshev: the connection model links diagonals too, so a
    /// footprint one cell away diagonally is already adjacent (`gap 0`).
    fn connector_gap(&self, unit_type: UnitType, site: Point) -> Option<i32> {
        let size = if unit_type.is_quad() { 2 } else { 1 };
        // A two-connector gap is three Chebyshev cells away from the footprint.
        const REACH: i16 = 3;
        const NO_DISTANCE: i32 = i32::MAX;
        let mut best = NO_DISTANCE;

        for y in (site.y - REACH)..=(site.y + size - 1 + REACH) {
            for x in (site.x - REACH)..=(site.x + size - 1 + REACH) {
                let point = Point::new(x, y);

                if !site_inside(point) || !self.cells[point.index()] {
                    continue;
                }

                // Chebyshev distance from the point to the footprint rectangle.
                let dx = (i32::from(site.x) - i32::from(x))
                    .max(i32::from(x) - i32::from(site.x + size - 1))
                    .max(0);
                let dy = (i32::from(site.y) - i32::from(y))
                    .max(i32::from(y) - i32::from(site.y + size - 1))
                    .max(0);
                let distance = dx.max(dy);

                if distance > 0 {
                    best = best.min(distance);
                }
            }
        }

        (best != NO_DISTANCE).then(|| (best - 1).min(2))
    }

    /// The score bonus for a candidate site of `unit_type`.
    ///
    /// A mining station keeps the oracle's resource-first choice
    /// (`EvaluateSiteValue` is `raw + gold + fuel`, `taskmanagebuildings.cpp:593`):
    /// its bonus is divided down to zero at this weight, so a deposit always wins
    /// and the connected-site term never moves a mine off the ore. Every other
    /// building keeps the full tie-breaking bonus.
    fn bonus(&self, unit_type: UnitType, site: Point) -> i32 {
        let bonus = match self.connector_gap(unit_type, site) {
            Some(0) => CONNECTED_SITE_BONUS,
            Some(1) => ONE_CONNECTOR_SITE_BONUS,
            Some(2) => TWO_CONNECTOR_SITE_BONUS,
            _ => 0,
        };

        if unit_type == UnitType::MiningStation {
            bonus / 10
        } else {
            bonus
        }
    }
}

/// `TaskCreateBuilding::FindBuildSite` — search for a free site nearby.
///
/// Returns the site found by the oracle's `FindSite` search (`:892-921`): the
/// construction map (`MarkMiningAreas`/`MarkBuildingAreas`, `:162-259`, plus the
/// unit/plan clearing) accepts only an anchor below `AREA_FREE` (`EvaluateSite`,
/// `:850`), so mines cluster near the base and buildings fill the marked grid
/// ([`super::site_marking`]). The cell-hash check and the other-plan exclusion stay.
///
/// On top of the oracle's distance term this search **prefers** a site that
/// touches the team's main complex, or is one/two connector cells away from it
/// ([`SiteComplex`], a deliberate deviation — see its documentation). The
/// oracle's own rule is "place, then connect"; the bonus does not replace it.
///
/// A site that is already inside the search radius around the planned site is
/// kept. When the **assigned mobile builder** (`allowed` starts with the builder;
/// `TaskObtainUnits` picks the nearest one to the planned site) stands farther
/// than that radius, the search re-anchors on the builder's cell and scores the
/// distance to it; a candidate must then also be reachable from the builder's
/// cell (a flood fill, like the following move path). The oracle's
/// `EvaluateSiteValue` measures distance to the fixed base anchor
/// (`taskmanagebuildings.cpp:617`) and its builder then walks to that site; the
/// port keeps the site within the constructor's radius instead (owner decision
/// 2026-12-17: "the site is placed next to the constructor, not across half the
/// map"). When the builder stands away from every marked placement band, the
/// second pass accepts a free cell near the builder instead of sending it back to
/// the base. The spacing marking and the connected-site bonus still apply.
///
/// `task_id` — the task that searches (its own site is not a blocker); `allowed`
/// — the units that do not block the footprint (the builder and the construction
/// utilities of that site). The ore preference of a mining station is a port
/// addition (the C++ volume search uses the resource survey instead); it is kept
/// unchanged here. `active_planned` are the footprints of the actively building
/// plans (the task loop of `MarkBuildingAreas`, `:247-258`).
pub(crate) fn find_build_site_for_task(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    origin: Point,
    planned: &[(Point, i16)],
    active_planned: &[(Point, i16)],
    allowed: &[UnitId],
) -> Option<Point> {
    let site_is_free = |site: Point| {
        crate::production::site_is_free_except(world, team, unit_type, site, allowed)
            && !planned.iter().any(|(planned_site, planned_size)| {
                crate::production::footprints_overlap(
                    site,
                    crate::production::footprint(unit_type),
                    *planned_site,
                    *planned_size,
                )
            })
    };

    const RADIUS: i16 = 8;

    // The assigned mobile builder (the first allowed unit). A site that is
    // already inside the search radius around the planned site is kept: only a
    // builder that stands farther away re-anchors the search on its own cell
    // (owner defect 2026-12-17: the site must not stay across the map from the
    // constructor). The first search has no builder and stays on the base.
    let builder = allowed
        .first()
        .and_then(|id| world.unit(*id))
        .filter(|unit| {
            unit.team == team
                && unit.unit_type == super::builder_type_for(unit_type)
                && !matches!(
                    unit_type,
                    UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge
                )
        })
        .cloned();
    let builder_far = builder.as_ref().is_some_and(|unit| {
        (i32::from(unit.grid.x) - i32::from(origin.x)).abs() > i32::from(RADIUS)
            || (i32::from(unit.grid.y) - i32::from(origin.y)).abs() > i32::from(RADIUS)
    });
    let anchor = if builder_far {
        builder.as_ref().map(|unit| unit.grid).unwrap_or(origin)
    } else {
        origin
    };
    let reachable = if builder_far {
        builder.as_ref().map(|unit| {
            crate::pathfinding::ReachableMap::new(
                world,
                unit,
                crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            )
        })
    } else {
        None
    };

    // `TaskManageBuildings::FindSite` (`taskmanagebuildings.cpp:892-921`) builds the
    // construction map first: `MarkMiningAreas`/`MarkBuildingAreas` mark the spacing
    // bands, and only a cell below `AREA_FREE` can be a candidate anchor
    // (`EvaluateSite`, `:850`).
    let area = super::site_marking::build_area_map(world, team, unit_type, active_planned, planned);

    let complex = SiteComplex::gather(world, team);
    let mut found: Option<Point> = None;

    // The marked pass keeps the oracle's spacing. The unmarked second pass is the
    // builder-proximity fallback: it only runs when a builder was far enough to
    // re-anchor the search and stands away from the marked bands (a mining station
    // always needs its deposit reserve).
    for require_marker in [true, false] {
        if !require_marker && (!builder_far || unit_type == UnitType::MiningStation) {
            break;
        }

        let mut best: Option<(i32, Point)> = None;

        let mut y = anchor.y - RADIUS;
        while y <= anchor.y + RADIUS {
            let mut x = anchor.x - RADIUS;
            while x <= anchor.x + RADIUS {
                let site = Point::new(x, y);
                let marker_ok = if require_marker {
                    area.is_candidate_anchor(site)
                } else {
                    area.marker(site) <= super::site_marking::AREA_FREE
                };

                if x >= 0
                    && y >= 0
                    && marker_ok
                    && reachable.as_ref().is_none_or(|map| map.contains(site))
                    && is_valid_building_site(world, team, unit_type, site)
                    && site_is_free(site)
                {
                    let score = if unit_type == UnitType::MiningStation {
                        let mut ore = 0;
                        for dy in -1..=2 {
                            for dx in -1..=2 {
                                ore += resource_amount(world, Point::new(x + dx, y + dy));
                            }
                        }
                        ore
                    } else {
                        0
                    };

                    let dx = i32::from(x) - i32::from(anchor.x);
                    let dy = i32::from(y) - i32::from(anchor.y);
                    let distance = dx * dx + dy * dy;
                    let value = score * 1000 - distance
                        + complex.bonus(unit_type, site)
                        + area.marker_penalty(unit_type, site);

                    match best {
                        None => best = Some((value, site)),
                        Some((best_value, _)) => {
                            if value > best_value {
                                best = Some((value, site));
                            }
                        }
                    }
                }

                x += 1;
            }
            y += 1;
        }

        if let Some((_, site)) = best {
            found = Some(site);
            break;
        }
    }

    found
}
