//! Construction-site units, exit cells and complex material accounting.
//! Split from `production` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Construction site (C++ `DeployConstructionSiteUtilities` + `PrepareConstructionSite`)
// ---------------------------------------------------------------------------

/// `DeployConstructionSiteUtilities` (`unitinfo.cpp:3802`): the "tape+cones" pair.
///
/// A `Footprint::Quad` type gets the large decals `LRGTAPE`/`LRGCONES` (2×2),
/// everything else — the small `SMLTAPE`/`SMLCONES` (1×1).
pub fn construction_utility_types(unit_type: UnitType) -> (UnitType, UnitType) {
    if unit_type.is_quad() {
        (UnitType::LargeTape, UnitType::LargeCones)
    } else {
        (UnitType::SmallTape, UnitType::SmallCones)
    }
}

/// `PrepareConstructionSite` (`unitinfo.cpp:4122`): the slab under a construction.
///
/// `LRGSLAB` for `Footprint::Quad`, `SMLSLAB` for the other types; created
/// only with the `REQUIRES_SLAB` flag.
pub fn construction_slab_type(unit_type: UnitType) -> UnitType {
    if unit_type.is_quad() {
        UnitType::LargeSlab
    } else {
        UnitType::SmallSlab
    }
}

/// Slab `image_count` — the second byte of `D_LRGSLA`/`D_DEFALT` (`MAX.RES`).
pub(crate) fn slab_image_count(unit_type: UnitType) -> i32 {
    if unit_type.is_quad() {
        LARGE_SLAB_IMAGE_COUNT
    } else {
        SMALL_SLAB_IMAGE_COUNT
    }
}

/// What the construction site placed (for tests/QA; the ids allow checking cleanup).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionSite {
    /// Source cell of the site (`DeployConstructionSiteUtilities`).
    pub site: Point,
    /// `LRGTAPE`/`SMLTAPE` — parent builder, stands until the construction ends.
    pub tape: UnitId,
    /// `LRGCONES`/`SMLCONES`; `None` on water/coast (C++ does not place cones).
    pub cones: Option<UnitId>,
    /// `LRGSLAB`/`SMLSLAB` — the slab; `None` if the type is not `REQUIRES_SLAB`.
    pub slab: Option<UnitId>,
}

/// The team's site tape on a cell (`Access_GetConstructionUtility`,
/// `access.cpp:1773`) — the tape only, for the positioning and clearing code
/// that needs the `LRGTAPE`/`SMLTAPE` itself.
pub(crate) fn construction_utility(state: &GameState, team: TeamId, site: Point) -> Option<UnitId> {
    state.units_at(site).iter().copied().find(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.team == team && matches!(unit.unit_type, UnitType::LargeTape | UnitType::SmallTape)
        })
    })
}

/// The construction-site decals of `LRGTAPE..SMLCONES` (`resourcetable.hpp:44-49`).
fn is_construction_site_decal(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::LargeTape
            | UnitType::SmallTape
            | UnitType::LargeSlab
            | UnitType::SmallSlab
            | UnitType::LargeCones
            | UnitType::SmallCones
    )
}

/// The temporary site decals — tape and cones — that mark a **live** site.
///
/// The slab is deliberately excluded: `UnitsManager_BuildingReady`
/// (`units_manager.cpp:4183`) removes the tape/cones but leaves the slab as the
/// building's foundation (`remove_slabs = false`). A builder standing on such a
/// foundation may start a later construction; a slab must not be mistaken for a
/// second live site of that order.
fn is_live_site_decal(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::LargeTape | UnitType::SmallTape | UnitType::LargeCones | UnitType::SmallCones
    )
}

/// The first live site decal (tape/cones) of the team at `site`.
fn live_site_decal_at(state: &GameState, team: TeamId, site: Point) -> Option<UnitId> {
    state.units_at(site).iter().copied().find(|id| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.team == team && is_live_site_decal(unit.unit_type))
    })
}

/// The team's construction-site decals anchored at `site` — the tape, cones and
/// slab it owns. A decal anchored at another cell is not part of this site even
/// when its footprint covers a cell of it: an overlapping foreign `LRGSLAB` must
/// stay an obstacle at the placement gate.
pub(crate) fn construction_site_decals_at(
    state: &GameState,
    team: TeamId,
    site: Point,
) -> Vec<UnitId> {
    state
        .units_at(site)
        .iter()
        .copied()
        .filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team && unit.grid == site && is_construction_site_decal(unit.unit_type)
            })
        })
        .collect()
}

/// `Access_GetConstructionUtility` (`access.cpp:1773`): the first team site
/// decal — tape, slab or cones — at the builder's cell.
///
/// The oracle lookup is **cell-only** and ignores `parent`: the builder stands
/// on the tape because `PositionInTape` drives it there, and every decal of the
/// site has the site anchor as its `grid`. There is no fallback to a parented
/// tape on another cell — a builder that drifted off the footprint has no
/// construction utility, and `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3531`)
/// only asserts in that impossible state. The port drops the stale order
/// instead of moving the building to an abandoned site.
pub(crate) fn construction_utility_for_builder(
    state: &GameState,
    team: TeamId,
    site: Point,
) -> Option<UnitId> {
    state.units_at(site).iter().copied().find(|id| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.team == team && is_construction_site_decal(unit.unit_type))
    })
}

/// The construction tape that belongs to a mobile builder.
///
/// The oracle resolves the site by the builder's cell only
/// (`Access_GetConstructionUtility(team, grid_x, grid_y)`, `access.cpp:1773`).
/// That is lossless while the builder stands on its tape. The port's goal
/// rewrites (`target_grid`/`move_to`) broke that invariant, so a saved builder can
/// be off the footprint while its tape is still parented to it. Resolve the site
/// through the tape of the **constructed footprint**: the tape at the builder's
/// cell first, then the parented tape of the same builder. The movement goal is
/// never the site identity.
pub(crate) fn construction_tape_for_builder(
    state: &GameState,
    team: TeamId,
    builder: UnitId,
    builder_grid: Point,
    unit_type: UnitType,
) -> Option<UnitId> {
    let expected = construction_utility_types(unit_type).0;

    let at_cell = state.units_at(builder_grid).iter().copied().find(|id| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.team == team && unit.unit_type == expected)
    });

    at_cell.or_else(|| {
        state.unit_ids_in_order().into_iter().find(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team && unit.parent_unit == Some(builder) && unit.unit_type == expected
            })
        })
    })
}

/// The site decal that belongs to a **dying** builder — `UnitsManager_BuildClearing`
/// (`units_manager.cpp:3759-3778`).
///
/// Unlike the completion anchor, the clearing path accepts a site whose builder
/// cell has already drifted off the footprint: a parented site decal is found
/// through `parent_unit` (covering the builder first, then the first parented
/// one), and only then the cell lookup. This is the documented port extension of
/// `docs/analysis/owner-bugs-2026-12-07c.md` §1 (the cancel cleanup follows the
/// same parent link), not the oracle's completion lookup.
pub(crate) fn construction_utility_for_builder_clearing(
    state: &GameState,
    team: TeamId,
    builder: UnitId,
    site: Point,
) -> Option<UnitId> {
    let mut parented: Option<UnitId> = None;

    for id in state.unit_ids_in_order() {
        let Some(candidate) = state.unit(id) else {
            continue;
        };

        if candidate.team != team
            || candidate.parent_unit != Some(builder)
            || !is_construction_site_decal(candidate.unit_type)
        {
            continue;
        }

        if parented.is_none() {
            parented = Some(candidate.id);
        }

        if site_covers(candidate.unit_type, candidate.grid, site) {
            return Some(candidate.id);
        }
    }

    parented.or_else(|| construction_utility_for_builder(state, team, site))
}

/// Units standing on a new building's footprint that the site start must move off it —
/// `UnitInfo_GetUnitsToDisplace` (`unitinfo.cpp:4085-4104`).
///
/// C++ only collects the **hidden** mobile types `COMMANDO`/`SUBMARNE`/`CLNTRANS`
/// (`unitinfo.cpp:4095-4097`) and only for a `BUILDING` footprint (`:4086`): the
/// builder and ordinary units stay where they are. The list is in map-hash order,
/// which the port reproduces by walking the four cells in `(x, y)` order.
fn units_to_displace(
    state: &GameState,
    site: Point,
    unit_type: UnitType,
) -> Vec<crate::unit::UnitId> {
    if access::unit_type_flags(unit_type) & unit_flags::BUILDING == 0 {
        return Vec::new();
    }

    let mut units = Vec::new();

    for dy in 0..2 {
        for dx in 0..2 {
            let cell = Point::new(site.x.wrapping_add(dx), site.y.wrapping_add(dy));

            for &id in state.units_at(cell) {
                if units.contains(&id) {
                    continue;
                }

                let hidden = state.unit(id).is_some_and(|unit| {
                    matches!(
                        unit.unit_type,
                        UnitType::Infiltrator
                            | UnitType::Submarine
                            | UnitType::ArmouredPersonnelCarrier
                    )
                });

                if hidden {
                    units.push(id);
                }
            }
        }
    }

    units
}

/// `UnitInfo::StepMoveUnit` (`unitinfo.cpp:4041-4082`): moves a unit off the
/// construction site to the nearest cell passable **for that unit**.
///
/// The C++ spiral: start one cell below the site anchor, then grow a square spiral
/// (`N, E, S, W` over `range_limit` = 3, 5, 7, … cells per side) and take the first
/// cell accepted by `Access_IsAccessible(unit_type, team, …,
/// IgnoreVisibility | SameClassBlocks)`. The unit is relocated with its cell and
/// pixel (`Redraw` in C++ keeps `x/y` and shifts the draw zones; the port keeps the
/// pixel in `x/y`, so the cell is written through `update_grid_position`). A unit
/// with a movement order is stopped on the destination (`BlockedOnPathRequest`).
pub(crate) fn step_move_unit(state: &mut GameState, id: crate::unit::UnitId, site: Point) {
    let Some(unit) = state.unit(id).cloned() else {
        return;
    };

    let mut position = (i32::from(site.x), i32::from(site.y) + 1);

    for range_limit in (3..).step_by(2) {
        position.0 -= 1;
        position.1 += 1;

        for direction in (0..8).step_by(2) {
            for _ in 0..range_limit {
                let step = crate::DIRECTION_OFFSETS[direction];
                position.0 += i32::from(step.x);
                position.1 += i32::from(step.y);

                if position.0 < 0
                    || position.1 < 0
                    || position.0 >= i32::from(crate::MAP_WIDTH)
                    || position.1 >= i32::from(crate::MAP_HEIGHT)
                {
                    continue;
                }

                let destination = Point::new(position.0 as i16, position.1 as i16);

                if access::is_accessible(
                    state,
                    unit.unit_type,
                    unit.team,
                    destination,
                    access::ACCESS_MODIFIER_IGNORE_VISIBILITY
                        | access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) == 0
                {
                    continue;
                }

                let mut moved = unit.clone();
                moved.grid = destination;
                moved.target_grid = destination;
                crate::unit_order::update_grid_position(&mut moved);

                if moved.has_move_order() {
                    crate::unit_order::blocked_on_path_request(
                        &mut moved,
                        true,
                        state.disable_fire,
                    );
                    state.remove_path_request(id);
                    state.add_to_delayed_reaction_list(id);
                }

                // The port's `target_grid` mirrors `OrderData::move_to` (V70); the unit
                // has no goal after the displacement, so both point at its new cell.
                let mut data = state.order_data(id);
                data.move_to = destination;
                state.set_order_data(id, data);

                state.write_unit(id, moved);

                return;
            }
        }
    }
}

/// Whether the builder already carries a live construction site: a tape or
/// cone decal of the team parented to it or standing on its cell.
///
/// C++ deploys the site utilities once per build order (`UnitInfo::StartBuilding`,
/// `unitinfo.cpp:2776-2793`); the site search guarantees that a new plan never
/// overlaps an existing one (`TaskCreateBuilding::FindBuildSite`,
/// `taskcreatebuilding.cpp:822-845` — the occupied cells and the other plans'
/// footprints are excluded). A second deployment can only come from the port's
/// extra deploy points (`ProductionManager::commit`, the P4 packet application
/// and the path-build hook in `UnitMove`), which all re-read the plan cell after
/// the builder has already walked onto it. `save4.dta` shows the result: the
/// GREEN gold refinery's site was laid twice, `LRGSLAB`s at `(51,62)` and
/// `(50,62)`, and the refinery completed on the second one — one cell off the site
/// the plan had chosen. Any live tape/cone of the builder — at any cell, its
/// parent link intact or not — means the order already has one; refusing the
/// second site keeps the building on that first site (the builder is the unit
/// that moves, `unitinfo.cpp:3533-3534`). The permanent slab foundation is not a
/// live site (see [`is_live_site_decal`]).
fn builder_has_live_site(
    state: &GameState,
    team: TeamId,
    builder: UnitId,
    builder_grid: Point,
) -> bool {
    state.unit_ids_in_order().into_iter().any(|id| {
        state.unit(id).is_some_and(|candidate| {
            candidate.team == team
                && is_live_site_decal(candidate.unit_type)
                && (candidate.parent_unit == Some(builder)
                    || site_covers(candidate.unit_type, candidate.grid, builder_grid))
        })
    })
}

/// Drop the live site of an earlier order when the builder is given a **new**
/// construction order at `site`.
///
/// A builder carries one live site. A stale tape parented to the builder used to
/// block the new site (`builder_has_live_site`) and then stand in for it — the
/// save5 Engineer stayed on its old tape's cell while the new order named
/// `(65,15)`. The cleanup belongs to the new-order paths only: a duplicate
/// `deploy_construction_site` call for the *same* order must still be refused
/// (`gold_refinery_repro_from_save4_stays_on_its_site`).
pub(crate) fn clear_abandoned_sites(
    state: &mut GameState,
    team: TeamId,
    builder: UnitId,
    site: Point,
) {
    let stale: Vec<Point> = state
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.unit(id))
        .filter(|candidate| {
            candidate.team == team
                && candidate.parent_unit == Some(builder)
                && is_live_site_decal(candidate.unit_type)
                && candidate.grid != site
        })
        .map(|candidate| candidate.grid)
        .collect();

    for grid in stale {
        crate::access::destroy_utilities(state, grid, true, false, false, false);
    }
}

/// Place a construction site — a port of `DeployConstructionSiteUtilities` +
/// `PrepareConstructionSite` at `site`.
///
/// C++ layout (`unitinfo.cpp:3802/4122`):
/// * hidden units (`COMMANDO`/`SUBMARNE`/`CLNTRANS`) standing on the footprint are
///   moved off it by `UnitInfo_GetUnitsToDisplace`/`StepMoveUnit` (`:4085`/`:4041`) —
///   the site stays where it was placed, the unit is displaced;
/// * cones `LRGCONES`/`SMLCONES` — on the site cell, angle `0`; on
///   water/coast (`SURFACE_TYPE_WATER|COAST`) they are **not placed**;
/// * tape `LRGTAPE`/`SMLTAPE` — there too, angle `0` on land and `1` on water,
///   parent — the builder;
/// * slab `LRGSLAB`/`SMLSLAB` (if `REQUIRES_SLAB`) — there too, frame
///   `Randomizer_Generate(image_count)` (5 for the large, 1 for the small), then
///   `scaler_adjust = 4` + `ScaleUnit(EXPAND)` — the growth animation.
///
/// The function is idempotent per cell: `StartBuilding` is called once in C++,
/// but the port also calls it from `ProductionManager::commit` (the order applies immediately,
/// not on the next frame) and from the order machine — a second site is not needed.
///
/// Timing: the port prepares the site at order time (the slab must appear on the
/// confirmation frame), so the displacement happens on that frame too. C++ runs
/// `PrepareConstructionSite` when the constructor has slid into the tape center
/// (`unitinfo.cpp:4448-4449`).
pub(crate) fn deploy_construction_site(
    state: &mut GameState,
    builder: UnitId,
    unit_type: UnitType,
    site: Point,
) -> Option<ConstructionSite> {
    let builder_unit = state.unit(builder)?;
    let team = builder_unit.team;
    let builder_grid = builder_unit.grid;

    // The last surface gate of the placement tail (`TaskCreateBuilding::
    // DetermineMapSurfaceRequirements` + `Access_IsAccessible`,
    // `taskcreatebuilding.cpp:1554-1615`, `access.cpp:107-249`): an order path
    // that skipped the site search must not lay a ground building's tape on raw
    // water. A finished own platform or bridge still makes its cell land
    // (`Access_GetModifiedSurfaceType`).
    if !super::site_surface_allowed(state, unit_type, site) {
        return None;
    }

    if live_site_decal_at(state, team, site).is_some() {
        return None;
    }

    if builder_has_live_site(state, team, builder, builder_grid) {
        return None;
    }

    // The deploy-tail footprint gate (`docs/analysis/site-placement-classification.md`
    // §4.2.1): the call sites above reach this function with `unit.target_grid`, a
    // movement goal that can drift onto a cell already carrying another site or a
    // building. The anchor checks above cannot see an offset footprint, so the whole
    // footprint must hold only mobile units plus the builder — otherwise refuse to
    // lay the site instead of moving or spawning it over an existing one.
    if !super::site_footprint_has_only_mobile_units(state, team, unit_type, site, builder) {
        return None;
    }

    // `PrepareConstructionSite` (`unitinfo.cpp:4122-4132`): before the tape and the
    // slab are laid, the hidden units on the footprint are moved off it. The site
    // itself does not move — only the unit standing on it.
    let displaced = units_to_displace(state, site, unit_type);

    for id in displaced {
        step_move_unit(state, id, site);
    }

    let (tape_type, cones_type) = construction_utility_types(unit_type);
    let surface = access::modified_surface_type(state, site, false);
    let on_water = surface == access::SURFACE_TYPE_WATER || surface == access::SURFACE_TYPE_COAST;
    let mut cones = None;

    if !on_water {
        cones = state.spawn_unit(cones_type, team, site, 0);
        if let Some(id) = cones {
            set_site_unit_orders(state, id, None);
        }
    }

    let tape = state.spawn_unit(tape_type, team, site, 0)?;
    if let Some(unit) = state.unit_mut(tape) {
        unit.angle = if on_water { 1 } else { 0 };
        unit.storage = 0;
    }
    set_site_unit_orders(state, tape, Some(builder));

    let slab = if access::unit_type_flags(unit_type) & unit_flags::REQUIRES_SLAB != 0 {
        let slab_type = construction_slab_type(unit_type);
        let angle = state.rng.generate_i32(slab_image_count(unit_type)) as u8;
        let id = state.spawn_unit(slab_type, team, site, 0);

        if let Some(id) = id {
            if let Some(unit) = state.unit_mut(id) {
                unit.angle = angle;
                unit.storage = 0;
            }
            set_site_unit_orders(state, id, None);

            // C++ `PrepareConstructionSite`: `scaler_adjust = 4` and
            // `UnitsManager_ScaleUnit(unit, ORDER_STATE_EXPAND)`.
            if let Some(unit) = state.unit_mut(id) {
                unit.scaler_adjust = 4;
            }
            state.scale_unit(id, UnitOrderState::Expand);
        }

        id
    } else {
        None
    };

    Some(ConstructionSite {
        site,
        tape,
        cones,
        slab,
    })
}

/// New site decals — `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER`, as in
/// `UnitInfo::UnitInfo` (`unitinfo.cpp:174`); otherwise `App::draw_units` would skip
/// them as `ORDER_IDLE` and the site would be invisible.
pub(crate) fn set_site_unit_orders(state: &mut GameState, id: UnitId, parent: Option<UnitId>) {
    if let Some(unit) = state.unit_mut(id) {
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.prior_orders = UnitOrder::Await;
        unit.prior_state = UnitOrderState::ExecutingOrder;
        unit.parent_unit = parent;
    }
}

/// The completed building still stands on its site in `ORDER_IDLE`/
/// `ORDER_STATE_BUILDING_READY` — placed, not drawn and not unfolded yet, waiting for
/// the builder to leave (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3543`;
/// [`builder_awaiting_exit`] is the builder side of the same state).
///
/// Such a building is **not** a member of the complex economy yet. C++ connects it to
/// its neighbours only when the growth animation ends — `UnitsManager_UpdateConnectors`
/// runs after `ORDER_AWAIT_SCALING`/`EXPAND` (`units_manager.cpp:3166`), which is also
/// when `RestoreOrders` gives the building its final order. Until then it belongs to
/// its own one-building complex (`UnitInfo::UnitInfo`, `unitinfo.cpp:316-318`), so
/// `ProductionManager::UpdatePowerConsumption` never sees it through the owner's
/// complex (`complex == unit->GetComplex()`, `production_manager.cpp:188-196`) and
/// cannot switch it to `ORDER_POWER_ON`.
///
/// The port attaches the complex at spawn (`spawn_unit`), before the waiting order is
/// set, so the economy filters this state out explicitly. Without the filter the power
/// pass switched a finished Power Generator to `ORDER_POWER_ON` while the builder was
/// still on the site: [`builder_awaiting_exit`] then failed, the AI never issued the
/// exit (`TaskCreateBuilding::Activate`, `taskcreatebuilding.cpp:912-926`) and
/// `UnitsManager_BuildingReady` never removed the tape and cones (owner defect
/// 2026-12-07 / QA `build/qa-empty-site`).
pub(crate) fn is_awaiting_builder_exit(unit: &UnitInfo) -> bool {
    unit.orders == UnitOrder::Idle && unit.state == UnitOrderState::BuildingReady
}

/// The builder completed the building and **waits for an order to leave the site**.
///
/// C++ `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3536-3592`, not a stationary
/// builder): the building is placed on the tape cell in `ORDER_IDLE`/
/// `ORDER_STATE_BUILDING_READY` and is not drawn (`UnitInfoGroup::IsRelevant`),
/// the builder gets `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` and stays on
/// the site; mutual parents (`this->SetParent(&*utility_unit)` +
/// `utility_unit->SetParent(this)`). The exit is initiated by the **player** — a cell click
/// (`game_manager.cpp:6879-6890`: for the selected builder the state
/// `ORDER_STATE_UNIT_READY` → `ORDER_ACTIVATE`/`ORDER_STATE_IN_TRANSITION`), by
/// the AI — `TaskCreateBuilding::Activate`/`TaskActivate` (`taskactivate.cpp:104`).
///
/// Returns the parent building id while the builder stands on the site.
pub(crate) fn builder_awaiting_exit(state: &GameState, builder_id: UnitId) -> Option<UnitId> {
    let builder = state.unit(builder_id)?;

    if builder.orders != UnitOrder::Build || builder.state != UnitOrderState::UnitReady {
        return None;
    }

    let building = state.unit(builder.parent_unit?)?;

    if building.orders == UnitOrder::Idle && building.state == UnitOrderState::BuildingReady {
        Some(building.id)
    } else {
        None
    }
}

/// The cell the builder leaves to from a completed site — a port of the search
/// `TaskActivate::Activate` (`taskactivate.cpp:104-167`).
///
/// C++ iterates cells around the parent building (2×2): start at
/// `(grid_x - 1, grid_y + unit_size)`, then four directions
/// (`N, E, S, W` — `direction += 2`) for `unit_size + 1` steps, cumulatively —
/// the first passable cell becomes the target. This is the **AI** target (`TaskActivate`);
/// the player sets any cell by clicking (`move_to` = click), so for them
/// `builder_exit_cell` is not used.
pub(crate) fn builder_exit_cell(
    state: &GameState,
    builder: &UnitInfo,
    building: &UnitInfo,
) -> Option<Point> {
    crate::unit_order::activation_exit_cell(state, builder, building)
}

/// A 2×2 (`Footprint::Quad`) or 1×1 rectangle in cells —
/// `UnitInfo::GetBounds` + `Access_IsInsideBounds` (`access.cpp`).
pub fn unit_bounds_contains(unit: &UnitInfo, grid: Point) -> bool {
    let size: i16 = if unit.is_quad() { 2 } else { 1 };

    grid.x >= unit.grid.x
        && grid.y >= unit.grid.y
        && grid.x < unit.grid.x.wrapping_add(size)
        && grid.y < unit.grid.y.wrapping_add(size)
}

/// The cell from which the factory's ready unit **exits** it — a port of
/// `TaskActivate::Activate` (`taskactivate.cpp:104-167`) for the
/// `ORDER_ACTIVATE`.
///
/// C++ iterates cells around the container, starting from
/// `(grid_x - 1, grid_y + unit_size)`, then four directions (`N, E, S, W` —
/// `direction += 2`) for `unit_size + 1` steps, cumulatively; the first passable
/// cell becomes the target. `unit_size` — the **container** size (2 for a building),
/// passability is checked for the **exiting** type.
///
/// Returns `None` if there is no passable cell nearby — then C++
/// (`UnitsManager_ActivateUnit`, `units_manager.cpp:3832-3836`) does not
/// execute the order and returns the previous one.
pub(crate) fn factory_exit_cell(
    state: &GameState,
    container: &UnitInfo,
    client: &UnitInfo,
) -> Option<Point> {
    crate::unit_order::activation_exit_cell(state, client, container)
}

/// Removes construction-site utilities whose builder is no longer building: the
/// tape, cones and slab of a site that has no building and no active constructor.
///
/// A builder that was mid-construction at save time keeps its site (and its
/// `ORDER_BUILD`); an idle builder with no queue and no parent building is a
/// leftover. The V70 save does not persist the AI task queue, so after a load the
/// site of an idle builder has no task to clean it up. This is a load repair for
/// port-only residue (`clear_orphaned_construction_sites` in the AI path; the
/// same check now also runs for a human team on load).
pub(crate) fn clear_orphaned_construction_sites(state: &mut GameState, team: TeamId) {
    let mut sites = Vec::new();

    for id in state.unit_list(UnitListKind::GroundCover).to_vec() {
        let Some(tape) = state.unit(id) else {
            continue;
        };

        if tape.team != team || !matches!(tape.unit_type, UnitType::LargeTape | UnitType::SmallTape)
        {
            continue;
        }

        let Some(builder) = tape.parent_unit.and_then(|parent| state.unit(parent)) else {
            continue;
        };

        if builder.team != team || builder.hits == 0 {
            continue;
        }

        // An active construction (or a finished builder waiting for its exit)
        // keeps its site; an idle builder with no queue is a leftover.
        if matches!(builder.orders, UnitOrder::Build | UnitOrder::HaltBuilding)
            || !builder.build_list.is_empty()
            || builder.parent_unit.is_some()
        {
            continue;
        }

        let size: i16 = if tape.unit_type == UnitType::LargeTape {
            2
        } else {
            1
        };
        let building_on_site = (0..size).any(|dy| {
            (0..size).any(|dx| {
                let cell = Point::new(tape.grid.x + dx, tape.grid.y + dy);
                state.units_at(cell).iter().any(|id| {
                    state.unit(*id).is_some_and(|unit| {
                        unit.team == team
                            && unit.is_building()
                            && !matches!(
                                unit.unit_type,
                                UnitType::LargeTape
                                    | UnitType::SmallTape
                                    | UnitType::LargeSlab
                                    | UnitType::SmallSlab
                                    | UnitType::LargeCones
                                    | UnitType::SmallCones
                            )
                    })
                })
            })
        });

        if !building_on_site {
            sites.push(tape.grid);
        }
    }

    for site in sites {
        crate::access::destroy_utilities(state, site, true, false, false, false);
    }
}

// ---------------------------------------------------------------------------
// Complex materials (C++ `Complex::GetCargoInfo` + `Complex::Transfer`)
// ---------------------------------------------------------------------------

/// Complex materials — `Complex::GetCargoInfo(materials, capacity)` →
/// `materials.raw` (`complex.cpp:136-147`).
///
/// The sum of `storage` of **all connected** complex buildings with cargo type
/// `CARGO_TYPE_RAW` (`victory::cargo_type_of`): mines, `ADUMP`, greenhouses and
/// barracks. This "common pool" is what the factory spends
/// (`UnitInfo::StartBuilding`, `unitinfo.cpp:2757`).
pub(crate) fn complex_raw_materials(
    state: &GameState,
    team: TeamId,
    complex: crate::team::ComplexId,
) -> i32 {
    crate::alloc::get_cargo_info(state, team, complex).0.raw
}

/// Charges `amount` of **complex** materials: a port of `Complex::Transfer`
/// (`complex.cpp:178-203`) for a negative amount.
///
/// C++ distributes the negative amount over member storages in
/// `UnitsManager_StationaryUnits` order (`Complex::TransferCargo`), so the charge
/// is deterministic. Returns `false` (having charged nothing) if there are fewer
/// materials than the rate — the port does not allow C++ debt (`storage`/`complex->material`
/// going negative) (a QA requirement), and the factory pauses instead.
pub(crate) fn spend_complex_raw_materials(
    state: &mut GameState,
    team: TeamId,
    complex: crate::team::ComplexId,
    amount: i32,
) -> bool {
    if amount <= 0 {
        return true;
    }

    if complex_raw_materials(state, team, complex) < amount {
        return false;
    }

    let mut remaining = amount;
    let raw = crate::victory::CargoType::Raw;

    for id in state.unit_list(UnitListKind::Stationary).to_vec() {
        if remaining <= 0 {
            break;
        }

        let Some(unit) = state.unit(id).cloned() else {
            continue;
        };

        if unit.team != team
            || unit.complex != Some(complex)
            || crate::victory::cargo_type_of(unit.unit_type) != raw
        {
            continue;
        }

        let take = i32::from(unit.storage).max(0).min(remaining);

        if take > 0 {
            if let Some(target) = state.unit_mut(id) {
                target.storage -= take as i16;
            }
            remaining -= take;
        }
    }

    remaining == 0
}
