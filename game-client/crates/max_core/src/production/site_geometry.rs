//! Build-site search, footprint and spawn-cell geometry.
//! Split from `production` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Site and spawn cell
// ---------------------------------------------------------------------------

/// Whether a unit standing on a candidate site cell is not an obstacle for
/// `unit_type` — the `WTRPLTFM` case of `TaskManageBuildings::ClearPlannedBuildings`
/// (`taskmanagebuildings.cpp:435-453`).
///
/// A finished **own** water platform turns its water cell into land for placement
/// (`Access_GetModifiedSurfaceType`, `access.cpp:950-984`), so it does not block the
/// footprint of a building that can stand on land: C++ first marks the platform cell
/// `AREA_BUILT_IN` (an obstacle would be `> AREA_FREE`) but then un-blocks it to
/// `AREA_BLOCKED`/`AREA_RESERVED`, which `IsSafeSite` accepts as a site.
///
/// A **water-only** type (`DOCK`/`SHIPYARD`/`SEAMINE`, `land_type ==
/// SURFACE_TYPE_WATER`) keeps the platform as an obstacle — C++ leaves the cell
/// `AREA_BUILT_IN` for `is_water` (`:436-439`) — otherwise the site search could put
/// a dock on top of a platform. A foreign platform is not in the team's unit list in
/// C++, so it blocks as any other stationary object does.
pub(crate) fn platform_is_build_surface(
    team: TeamId,
    unit_type: UnitType,
    other: &UnitInfo,
) -> bool {
    other.unit_type == UnitType::WaterPlatform
        && other.team == team
        && crate::access::unit_type_land_type(unit_type) != crate::access::SURFACE_TYPE_WATER
}

/// Whether an own connector under a building footprint is a build surface for
/// `unit_type` — the `CNCT_4W` case of `Access_IsAccessible` (`access.cpp:216-224`).
///
/// A friendly connector does not block a stationary building; the building replaces
/// it when it spawns (`UnitsManager_BuildNext`, `units_manager.cpp:3813-3817`). A
/// **foreign** connector stays an obstacle, so the ownership check is the exemption
/// and connectors are never ignored wholesale. `CNCT_4W` itself, and the ground
/// cover that can share a connector cell (`WTRPLTFM`/`BRIDGE`/`ROAD`), are not
/// mounted on the connector.
pub(crate) fn connector_is_build_surface(
    team: TeamId,
    unit_type: UnitType,
    other: &UnitInfo,
) -> bool {
    other.unit_type == UnitType::Connector
        && other.team == team
        && !matches!(
            unit_type,
            UnitType::Connector | UnitType::WaterPlatform | UnitType::Bridge | UnitType::Road
        )
}

/// Site for a building/unit: all cells are inside the map, free and passable.
pub(crate) fn site_is_free(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    size: i16,
) -> bool {
    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            if state.map.index(cell.x, cell.y).is_none() {
                return false;
            }

            if state.units_at(cell).iter().any(|id| {
                state.unit(*id).is_some_and(|unit| {
                    !platform_is_build_surface(team, unit_type, unit)
                        && !connector_is_build_surface(team, unit_type, unit)
                })
            }) {
                return false;
            }

            if crate::access::is_accessible(
                state,
                unit_type,
                team,
                cell,
                crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
            ) == 0
            {
                return false;
            }
        }
    }

    true
}

/// Construction size in cells (2×2 — `Footprint::Quad`, otherwise 1×1).
pub fn footprint(unit_type: UnitType) -> i16 {
    if unit_type.is_quad() {
        2
    } else {
        1
    }
}

/// Whether a construction-site anchor covers `builder` — the invariant the oracle
/// keeps for every `ORDER_BUILD` of a mobile builder.
///
/// `UnitInfo::StartBuilding` deploys the site utilities at `move_to` and the
/// constructor then only slides **inside** the tape
/// (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3816-3827`;
/// `PositionInTape`, `units_manager.cpp:3187`). The anchor therefore has to be the
/// cell (or the 2×2 corner) the builder himself stands on:
///
/// * the player's `GameManager_PathBuild` picks the anchor around the builder
///   (`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:4566-4598`) — the
///   confirmation covers him;
/// * the AI walks the builder onto the site first (`TaskCreateBuilding::Execute`
///   appends `TaskMove` to `site`, `taskcreatebuilding.cpp:...`, and
///   `BeginBuilding` issues `BuildOrder()` only when `grid == site`, `:227-236`).
///
/// A mobile builder whose `ORDER_BUILD` names an anchor that does not cover it
/// would raise the tape where the builder is not; the port refuses such an order
/// at the command boundary ([`crate::events`]).
pub fn site_covers_builder(unit_type: UnitType, builder: Point, site: Point) -> bool {
    let size = footprint(unit_type);

    site.x <= builder.x
        && builder.x < site.x + size
        && site.y <= builder.y
        && builder.y < site.y + size
}

/// `UnitsManager_IsAccessible` (`units_manager.cpp:4982`): whether the whole
/// footprint of the type is passable at `site` (2×2 for buildings, 1×1 for the rest).
///
/// Unlike [`find_build_site`] (AI search/fallback) there is **no**
/// requirement "no units on the cell": C++ checks only
/// `Access_IsAccessible(..., AccessModifier_SameClassBlocks)`, so a construction
/// can be laid out over own mobile units — C++ does not consider them
/// an obstacle to the building (`flags & STATIONARY` branch in `Access_IsAccessible`).
#[allow(dead_code)] // Oracle trace: C++ parity; callers use is_site_accessible_ignoring.
pub(crate) fn is_site_accessible(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
) -> bool {
    is_site_accessible_ignoring(state, team, unit_type, site, &[])
}

/// [`is_site_accessible`] with units C++ removed from the hash during
/// the check (`UnitsManager_MoveUnitAndParent`/`IssueBuildOrder` remove
/// the builder and the temporary tape, otherwise the 2×2 is "occupied" by the builder itself).
pub(crate) fn is_site_accessible_ignoring(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    ignored: &[UnitId],
) -> bool {
    let size = footprint(unit_type);

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            if state.map.index(cell.x, cell.y).is_none() {
                return false;
            }

            if crate::access::is_accessible_ignoring(
                state,
                unit_type,
                team,
                cell,
                crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ignored,
            ) == 0
            {
                return false;
            }
        }
    }

    true
}

/// `UnitsManager_IssueBuildOrder` (`units_manager.cpp:4998`): the starting cell
/// of the site "tape" when a building is ordered in `BuildMenu`.
///
/// C++ iterates exactly four 2×2 anchors, all of them contain the builder's cell
/// (shift of at most one cell per axis):
/// `(x, y)`, `(x, y-1)`, `(x-1, y-1)`, `(x-1, y)` — the order matters because
/// the first passable anchor becomes the ghost's initial position.
pub(crate) fn initial_build_site(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    builder_grid: Point,
    ignored: &[UnitId],
) -> Option<Point> {
    if footprint(unit_type) == 1 {
        // For non-buildings C++ checks only the builder's own cell.
        return is_site_accessible_ignoring(state, team, unit_type, builder_grid, ignored)
            .then_some(builder_grid);
    }

    let x = builder_grid.x;
    let y = builder_grid.y;

    [(x, y), (x, y - 1), (x - 1, y - 1), (x - 1, y)]
        .into_iter()
        .map(|(x, y)| Point::new(x, y))
        .find(|site| is_site_accessible_ignoring(state, team, unit_type, *site, ignored))
}

/// Site anchor for the cursor in site-selection mode — a port of the cursor part of
/// `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5845`) for the
/// constructor.
///
/// C++ binds the 2×2 to the builder: cursor to the right of the builder — anchor
/// `builder.x`, to the left — `builder.x - 1`; exactly on the builder's column the anchor
/// stays as before (hence `previous` is passed). On each axis
/// independently; the site always covers the builder's cell.
pub fn site_anchor_for_cursor(builder_grid: Point, cursor: Point, previous: Point) -> Point {
    let anchor_x = if cursor.x < builder_grid.x {
        builder_grid.x - 1
    } else if cursor.x > builder_grid.x {
        builder_grid.x
    } else {
        previous.x
    };
    let anchor_y = if cursor.y < builder_grid.y {
        builder_grid.y - 1
    } else if cursor.y > builder_grid.y {
        builder_grid.y
    } else {
        previous.y
    };

    Point::new(anchor_x, anchor_y)
}

/// The cursor part of `GameManager_GetBuilderUnitCursor` for `ENGINEER`
/// (`game_manager.cpp:5854-5909`).
///
/// The engineer places a **1×1** tape (`SMLTAPE`) exactly on the cell under the cursor:
/// C++ does not bind it to the builder (`target_grid_x = grid_x`,
/// `target_grid_y = grid_y`), but allows only cells **in its own row or
/// column** (`grid_x == unit_grid_x || grid_y == unit_grid_y`), otherwise
/// `CURSOR_UNIT_NO_GO`. Passability is checked by `UnitsManager_MoveUnitAndParent`
/// (in the port — [`is_site_accessible_ignoring`] without the builder and tape).
pub fn engineer_site_covers(builder_grid: Point, cursor: Point) -> bool {
    cursor.x == builder_grid.x || cursor.y == builder_grid.y
}

/// Whether the site of `unit_type` with `anchor` covers the `cursor` cell
/// (`UnitsManager_MoveUnitAndParent` + the hit check in `GameManager_GetBuilderUnitCursor`).
pub fn site_covers(unit_type: UnitType, anchor: Point, cursor: Point) -> bool {
    let size = footprint(unit_type);

    cursor.x >= anchor.x
        && cursor.x < anchor.x + size
        && cursor.y >= anchor.y
        && cursor.y < anchor.y + size
}

/// `TaskCreateBuilding::FindBuildSite` — the nearest free site.
pub(crate) fn find_build_site(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    origin: Point,
) -> Option<Point> {
    find_build_site_excluding(state, team, unit_type, origin, &[])
}

/// Whether two footprints overlap (a `size × size` square at its anchor cell).
pub(crate) fn footprints_overlap(a: Point, a_size: i16, b: Point, b_size: i16) -> bool {
    a.x < b.x + b_size && b.x < a.x + a_size && a.y < b.y + b_size && b.y < a.y + a_size
}

/// [`find_build_site`] that also skips the cells of other **planned**
/// construction sites — the port of `TaskManageBuildings::ClearPlannedBuildings`
/// (`taskmanagebuildings.cpp:352`), whose construction map marks the footprint
/// of every other `TaskCreateBuilding` of the base as `AREA_BUILT_IN`.
///
/// Without it two plans made in one turn could pick the same cells, and the
/// second building was later placed on top of the first (manual defect "the AI
/// built a radar on top of the light vehicle plant").
///
/// The traversal order is deterministic: by ascending distance, then `y`,
/// then `x` (no hash tables), so two runs match.
pub(crate) fn find_build_site_excluding(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    origin: Point,
    planned: &[(Point, i16)],
) -> Option<Point> {
    let size = footprint(unit_type);
    let mut candidates: Vec<(i32, i16, i16)> = Vec::new();

    for dy in -SITE_SEARCH_RADIUS..=SITE_SEARCH_RADIUS {
        for dx in -SITE_SEARCH_RADIUS..=SITE_SEARCH_RADIUS {
            let x = origin.x + dx;
            let y = origin.y + dy;

            if x < 0 || y < 0 {
                continue;
            }

            candidates.push((
                i32::from(dx) * i32::from(dx) + i32::from(dy) * i32::from(dy),
                y,
                x,
            ));
        }
    }

    candidates.sort_unstable();

    for (_, y, x) in candidates {
        let site = Point::new(x, y);

        if !site_is_free(state, team, unit_type, site, size) {
            continue;
        }

        if planned.iter().any(|(planned_site, planned_size)| {
            footprints_overlap(site, size, *planned_site, *planned_size)
        }) {
            continue;
        }

        return Some(site);
    }

    None
}

/// Whether every cell of `unit_type`'s footprint at `site` lies on a surface the
/// type can stand on — the surface half of the placement invariant.
///
/// Mirrors the final surface gate of `Access_IsAccessible`
/// (`access.cpp:107-249`, `props.land_type & surface == 0` → impassable) over
/// `Access_GetModifiedSurfaceType` (`access.cpp:950-984`): a finished own
/// `WTRPLTFM`/`BRIDGE` turns its water cell into land, so a land building may stand
/// on it. The oracle's `TaskCreateBuilding::DetermineMapSurfaceRequirements`
/// (`taskcreatebuilding.cpp:1554-1615`) makes the same check for a building site;
/// `spawn`-style placement paths that skip the site search have to enforce it at
/// the placement boundary (root analysis `terrain-placement-root.md` §5.1).
pub(crate) fn site_surface_allowed(state: &GameState, unit_type: UnitType, site: Point) -> bool {
    let size = footprint(unit_type);
    let land_type = crate::access::unit_type_land_type(unit_type);

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            if state.map.index(cell.x, cell.y).is_none() {
                return false;
            }

            if crate::access::modified_surface_type(state, cell, false) & land_type == 0 {
                return false;
            }
        }
    }

    true
}

/// Whether any cell of the type's footprint at `site` carries a unit other than
/// the ones in `allowed` — the guard of the construction start.
///
/// `site_is_free` only answers for a *fresh* search; a site picked some turns
/// earlier can be taken in between (another planned building started first, a
/// unit walked in). C++ re-runs `FindBuildSite` whenever a builder has to commit
/// (`TaskCreateBuilding::Execute`, `taskcreatebuilding.cpp:822-845`); the port
/// keeps that invariant at the moment of the build order as well.
///
/// An own water platform on the footprint does not block a land building
/// ([`platform_is_build_surface`]): the cell is a building surface in the oracle
/// (`taskmanagebuildings.cpp:435-453`).
pub(crate) fn site_is_free_except(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    allowed: &[UnitId],
) -> bool {
    let size = footprint(unit_type);

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            if state.units_at(cell).iter().any(|id| {
                !allowed.contains(id)
                    && state.unit(*id).is_some_and(|unit| {
                        !platform_is_build_surface(team, unit_type, unit)
                            && !connector_is_build_surface(team, unit_type, unit)
                    })
            }) {
                return false;
            }
        }
    }

    true
}

/// Removes the friendly connectors on the footprint of a building that is about to
/// spawn (`UnitsManager_BuildNext`, `units_manager.cpp:3813-3817`).
///
/// A friendly connector under a building footprint is a build surface
/// (`Access_IsAccessible`, `access.cpp:216-224`) and the building replaces it. Only
/// cells that actually carry an own connector are touched, so the site tape and cones
/// on the other footprint cells stay until the builder leaves the site.
pub(crate) fn remove_connectors_on_footprint(
    state: &mut GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
) {
    let size = footprint(unit_type);

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);
            let has_connector = state.units_at(cell).iter().any(|unit_id| {
                state
                    .unit(*unit_id)
                    .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::Connector)
            });

            if has_connector {
                crate::access::destroy_utilities(state, cell, false, false, true, false);
            }
        }
    }
}

/// Whether the deploy tail may lay a construction site on `site`: the footprint
/// carries only mobile units plus the builder.
///
/// This is the deploy-time footprint gate required by the owner's behavioural fix
/// (`docs/analysis/site-placement-classification.md` §4.2.1). `deploy_construction_site`
/// is reached from `ORDER_BUILD`/`Init` with `unit.target_grid` (`build.rs:54`),
/// which can drift; before this gate it checked only the anchor decal and the
/// builder's own live site, so a second tape could be laid over an existing site
/// or a building.
///
/// Mobile units do not block: C++ `StartBuilding` lays the utilities at `move_to`
/// without an occupancy check and `Access_IsAccessible` treats a mobile unit as
/// non-obstructing for a stationary type; the hidden types standing on the
/// footprint are displaced by `PrepareConstructionSite` (`unitinfo.cpp:4085-4132`).
/// Everything stationary — an existing site's tape/cones/slab, a building, a
/// connector, rubble — is an obstacle, as it is for the site search.
pub(crate) fn site_footprint_has_only_mobile_units(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    builder: UnitId,
) -> bool {
    let size = footprint(unit_type);
    let mut allowed = vec![builder];

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            for id in state.units_at(cell) {
                if allowed.contains(id) {
                    continue;
                }

                if state.unit(*id).is_some_and(|unit| unit.is_mobile()) {
                    allowed.push(*id);
                }
            }
        }
    }

    site_is_free_except(state, team, unit_type, site, &allowed)
}

/// The construction utilities (`LRGTAPE`/`LRGCONES`/`LRGSLAB` or the small
/// variants) of `builder` on the cells of `site`'s footprint — they belong to the
/// building this builder is placing there and must not block it.
///
/// C++ `DeployConstructionSiteUtilities` (`unitinfo.cpp:3802-3827`) parents only
/// the **tape** to the builder; the cones and the slab are deployed with
/// `parent = nullptr`. A parent filter alone therefore misses a site that has
/// already been laid (the owner's `save4.dta` GREEN gold refinery: the site stood,
/// the AI re-began the plan, its own cones/slab looked like a foreign footprint
/// and the plan was relocated one cell aside, leaving two overlapping `LRGSLAB`s).
/// The utilities are collected from the cells covered by the builder's own tape,
/// so a foreign site that happens to overlap still blocks: its tape is not the
/// builder's, and the caller's `[builder, ...]` `allowed` list does not contain its
/// units.
pub(crate) fn construction_utilities_at(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
    site: Point,
    builder: UnitId,
) -> Vec<UnitId> {
    let size = footprint(unit_type);
    let mut tape: Option<(UnitType, Point)> = None;

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            for id in state.units_at(cell) {
                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if unit.team == team
                    && unit.parent_unit == Some(builder)
                    && matches!(unit.unit_type, UnitType::LargeTape | UnitType::SmallTape)
                {
                    tape = Some((unit.unit_type, unit.grid));
                    break;
                }
            }
        }
    }

    let Some((tape_type, tape_grid)) = tape else {
        return Vec::new();
    };

    let mut utilities = Vec::new();

    for dy in 0..size {
        for dx in 0..size {
            let cell = Point::new(site.x + dx, site.y + dy);

            if !site_covers(tape_type, tape_grid, cell) {
                continue;
            }

            for id in state.units_at(cell) {
                if utilities.contains(id) {
                    continue;
                }

                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if unit.team == team
                    && matches!(
                        unit.unit_type,
                        UnitType::LargeTape
                            | UnitType::SmallTape
                            | UnitType::LargeCones
                            | UnitType::SmallCones
                            | UnitType::LargeSlab
                            | UnitType::SmallSlab
                    )
                {
                    utilities.push(*id);
                }
            }
        }
    }

    utilities
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A site that is already laid is **its own** site, not a foreign footprint:
    /// only the tape carries the builder as its parent in C++
    /// (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3802-3827`), the cones
    /// and the slab are parentless. The site being planned again by its own
    /// builder must not be relocated because of them (`save4.dta` repro).
    #[test]
    fn own_site_cones_and_slab_do_not_block_the_site() {
        let mut state = crate::game::GameState::new();
        let builder = state
            .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
            .expect("constructor");
        let site = Point::new(12, 10);

        crate::production::deploy_construction_site(
            &mut state,
            builder,
            UnitType::GoldRefinery,
            site,
        )
        .expect("the site is deployed");

        let utilities =
            construction_utilities_at(&state, TeamId::RED, UnitType::GoldRefinery, site, builder);
        assert_eq!(
            utilities.len(),
            3,
            "the tape, the cones and the slab belong to the site"
        );

        let mut allowed = vec![builder];
        allowed.extend(utilities);
        assert!(
            site_is_free_except(&state, TeamId::RED, UnitType::GoldRefinery, site, &allowed),
            "the builder's own site utilities are allowed on its footprint"
        );
    }

    /// A finished own water platform is a building surface, not an obstacle:
    /// `TaskManageBuildings::ClearPlannedBuildings` un-blocks the platform cell for
    /// a non-water building (`taskmanagebuildings.cpp:435-453`). A water-only type
    /// (`DOCK`, `land_type == SURFACE_TYPE_WATER`) keeps it blocked, and a foreign
    /// platform stays an obstacle.
    #[test]
    fn an_own_platform_is_a_building_surface() {
        let mut state = crate::game::GameState::new();
        let platform = state
            .spawn_unit(UnitType::WaterPlatform, TeamId::RED, Point::new(10, 10), 0)
            .expect("platform");
        let enemy_platform = state
            .spawn_unit(
                UnitType::WaterPlatform,
                TeamId::GREEN,
                Point::new(20, 20),
                0,
            )
            .expect("enemy platform");

        assert!(
            platform_is_build_surface(
                TeamId::RED,
                UnitType::TrainingHall,
                state.unit(platform).expect("platform")
            ),
            "an own platform does not block a land building site"
        );
        assert!(
            !platform_is_build_surface(
                TeamId::RED,
                UnitType::Dock,
                state.unit(platform).expect("platform")
            ),
            "a dock is water-only and must not be placed on a platform"
        );
        assert!(
            !platform_is_build_surface(
                TeamId::RED,
                UnitType::TrainingHall,
                state.unit(enemy_platform).expect("enemy platform")
            ),
            "a foreign platform is not in the team's unit list (C++)"
        );

        // A 1x1 footprint on the platform: a land building is free, a water-only one
        // is blocked.
        assert!(site_is_free_except(
            &state,
            TeamId::RED,
            UnitType::TrainingHall,
            Point::new(10, 10),
            &[]
        ));
        assert!(!site_is_free_except(
            &state,
            TeamId::RED,
            UnitType::Dock,
            Point::new(10, 10),
            &[]
        ));
        assert!(!site_is_free_except(
            &state,
            TeamId::RED,
            UnitType::TrainingHall,
            Point::new(20, 20),
            &[]
        ));
    }

    /// A friendly connector under a building footprint is a build surface
    /// (`Access_IsAccessible`, `access.cpp:216-224`); a foreign connector stays an
    /// obstacle. The building replaces the connector when it spawns.
    #[test]
    fn an_own_connector_is_a_building_surface_but_a_foreign_one_blocks() {
        let mut state = crate::game::GameState::new();
        let own = state
            .spawn_unit(UnitType::Connector, TeamId::RED, Point::new(11, 11), 0)
            .expect("own connector");
        let enemy = state
            .spawn_unit(UnitType::Connector, TeamId::GREEN, Point::new(20, 20), 0)
            .expect("enemy connector");

        assert!(
            connector_is_build_surface(
                TeamId::RED,
                UnitType::GoldRefinery,
                state.unit(own).expect("own connector")
            ),
            "an own connector does not block a stationary building"
        );
        assert!(
            !connector_is_build_surface(
                TeamId::RED,
                UnitType::GoldRefinery,
                state.unit(enemy).expect("enemy connector")
            ),
            "a foreign connector stays an obstacle"
        );
        assert!(
            !connector_is_build_surface(
                TeamId::RED,
                UnitType::Connector,
                state.unit(own).expect("own connector")
            ),
            "a connector is not mounted on another connector"
        );

        let site = Point::new(10, 10);
        assert!(
            site_is_free_except(&state, TeamId::RED, UnitType::GoldRefinery, site, &[]),
            "an own connector on the 2x2 footprint is allowed"
        );
        assert!(
            site_is_free(&state, TeamId::RED, UnitType::GoldRefinery, site, 2),
            "the fresh-site gate treats an own connector as a build surface"
        );
        assert!(
            !site_is_free_except(
                &state,
                TeamId::RED,
                UnitType::GoldRefinery,
                Point::new(20, 20),
                &[]
            ),
            "a foreign connector blocks the footprint"
        );
        assert!(
            !site_is_free(
                &state,
                TeamId::RED,
                UnitType::GoldRefinery,
                Point::new(20, 20),
                2
            ),
            "the fresh-site gate keeps the foreign connector an obstacle"
        );
    }
}
