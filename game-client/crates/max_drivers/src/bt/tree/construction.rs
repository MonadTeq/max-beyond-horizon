//! Construction branches: building sites, activation exits and releasing finished work.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

/// A free cell of the surface the released unit travels, inside the activation zone
/// `grid−1 ..= grid+size` (`builder_exit_zone_contains`, `hud.rs:1321`).
/// `mover` is the type that leaves the container; with `surface_exit` the picker keeps
/// only cells of its own surface — a hull leaves onto water
/// (`unit_flags::MOBILE_SEA_UNIT`), a land unit onto land, an air unit onto either. The
/// cycle-2 picker was land-only, so a produced ship was released ashore and never sailed.
fn exit_cell(
    blackboard: &AiBlackboard,
    building: &ViewUnit,
    mover: UnitType,
    surface_exit: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let size = heuristics::unit_footprint(building.unit_type).max(1);
    let footprint = heuristics::footprint_cells(building.grid, size);
    let surface = heuristics::surface_of(mover);
    let sea = surface_exit && surface == 1;
    let air = surface_exit && surface == 2;

    let mut candidates: Vec<(i16, i16, i16, Point)> = Vec::new();

    for dy in -1..=size {
        for dx in -1..=size {
            let cell = Point::new(
                building.grid.x.saturating_add(dx),
                building.grid.y.saturating_add(dy),
            );

            if footprint.contains(&cell) {
                continue;
            }

            let fits = if sea {
                heuristics::is_water(view, cell)
            } else if air {
                heuristics::is_land(view, cell) || heuristics::is_water(view, cell)
            } else {
                heuristics::is_land(view, cell)
            };

            if !fits || heuristics::unit_on_cell(view, cell) {
                continue;
            }

            candidates.push((
                blackboard::chebyshev(cell, building.grid),
                cell.x,
                cell.y,
                cell,
            ));
        }
    }

    candidates.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));
    candidates.first().map(|(_, _, _, cell)| *cell)
}

/// Releases every finished construction (`ORDER_ACTIVATE`).
pub fn release_finished_work_leaf(surface_exit: bool) -> BoxedNode<AiBlackboard> {
    action_leaf("ReleaseFinishedWork", move |blackboard, outbox| {
        release_finished_work(blackboard, outbox, surface_exit)
    })
}

/// Places a building of `unit_type` on the best Chebyshev site.
pub fn build_building_leaf(unit_type: UnitType) -> BoxedNode<AiBlackboard> {
    action_leaf("BuildBuilding", move |blackboard, outbox| {
        build_building(blackboard, outbox, unit_type)
    })
}

/// Reconnects a detached own building with one `CNCT_4W` (the oracle's
/// `TaskConnectionAssistant` → `TaskManageBuildings::ReconnectBuildings`).
pub fn reconnect_building_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ReconnectBuilding", |blackboard, outbox| {
        reconnect_building(blackboard, outbox)
    })
}

/// [`reconnect_building_leaf`]: build the first connector cell of the shortest free
/// route from the connected base to the nearest detached own building.
fn reconnect_building(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let builder = blackboard
        .own_builders()
        .into_iter()
        .filter(|unit| heuristics::can_be_ordered(unit) && !heuristics::is_building(unit))
        .filter(|unit| max_core::can_build(unit.unit_type, UnitType::Connector))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(builder) = builder else {
        return Status::Failure;
    };

    let builder_id = UnitId(builder.id);

    // A committed walk keeps its target until the engineer reaches the cell.
    let committed = blackboard
        .construction_site(builder_id)
        .filter(|_| blackboard.construction_type(builder_id) == Some(UnitType::Connector));

    let Some(site) = committed.or_else(|| connector_site(blackboard, builder_id)) else {
        return Status::Failure;
    };

    walk_or_build(blackboard, outbox, &builder, UnitType::Connector, site)
}

/// The connector cell next to the connected complex on the way to a detached own
/// building.
///
/// Every free cell touching a connected own building (8-neighbour cells, the connector
/// graph's adjacency) is ranked by its Chebyshev distance to the detached footprint;
/// the closest one wins, ties by cell order (deterministic, no RNG). Each turn's engineer
/// raises one `CNCT_4W` and the next turn ranks from the extended complex, so the chain
/// walks from the base to the detached building one cell at a time — the oracle's
/// `TaskConnectionAssistant` direction, without its full `AccessMap`.
fn connector_site(blackboard: &AiBlackboard, ignore: UnitId) -> Option<Point> {
    let view = blackboard.view()?;
    let primary = super::conditions::primary_complex(blackboard)?;

    let mut target_cells: Vec<Point> = Vec::new();
    let mut connected_cells: Vec<Point> = Vec::new();

    for unit in blackboard.own_units() {
        if unit.hits == 0 || unit.flags & unit_flags::STATIONARY == 0 {
            continue;
        }

        let size = heuristics::unit_footprint(unit.unit_type).max(1);
        let cells = heuristics::footprint_cells(unit.grid, size);

        if unit.complex == Some(primary) {
            connected_cells.extend(cells);
        } else if unit.unit_type != UnitType::Connector {
            target_cells.extend(cells);
        }
    }

    if target_cells.is_empty() || connected_cells.is_empty() {
        return None;
    }

    connected_cells.sort_by_key(|cell| (cell.x, cell.y));
    connected_cells.dedup();

    // Precompute the blocking footprints and factory exits once (see the same caching
    // in `heuristics/best_build_site_with`): the per-neighbour `flat_site` would repeat
    // the whole unit scan for every candidate connector cell.
    let mut blocked: Vec<Point> = Vec::new();

    for unit in &view.own_units {
        if unit.id == ignore.0 {
            continue;
        }

        let size = if unit.flags & unit_flags::STATIONARY != 0 {
            heuristics::unit_footprint(unit.unit_type).max(1)
        } else {
            1
        };

        blocked.extend(heuristics::footprint_cells(unit.grid, size));
    }

    for unit in &view.visible_units {
        let size = if heuristics::unit_flags_for(unit.unit_type) & unit_flags::STATIONARY != 0 {
            heuristics::unit_footprint(unit.unit_type).max(1)
        } else {
            1
        };

        blocked.extend(heuristics::footprint_cells(unit.grid, size));
    }

    blocked.sort_by_key(|cell| (cell.x, cell.y));
    blocked.dedup();

    let exits: Vec<Point> = view
        .own_units
        .iter()
        .filter(|unit| unit.hits > 0 && unit.flags & unit_flags::STATIONARY != 0)
        .filter(|unit| max_core::is_factory(unit.unit_type))
        .filter_map(|unit| heuristics::factory_exit_cell(view, unit))
        .collect();

    let free = |cell: Point| {
        heuristics::in_bounds(cell)
            && heuristics::is_land(view, cell)
            && !contains_cell(&blocked, cell)
            && !contains_cell(&exits, cell)
    };

    let mut best: Option<(i16, i16, i16, Point)> = None;

    for cell in &connected_cells {
        for neighbour in heuristics::ring(*cell, 1) {
            if !free(neighbour) {
                continue;
            }

            let distance = target_cells
                .iter()
                .map(|target| blackboard::chebyshev(*target, neighbour))
                .min()
                .unwrap_or(i16::MAX);
            let key = (distance, neighbour.x, neighbour.y);

            if best.is_none_or(|(best_distance, best_x, best_y, _)| {
                key < (best_distance, best_x, best_y)
            }) {
                best = Some((distance, neighbour.x, neighbour.y, neighbour));
            }
        }
    }

    best.map(|(_, _, _, cell)| cell)
}

/// Whether the cell-ordered set `cells` contains `cell`.
fn contains_cell(cells: &[Point], cell: Point) -> bool {
    cells
        .binary_search_by_key(&(cell.x, cell.y), |p| (p.x, p.y))
        .is_ok()
}

/// Cells of every own factory's exit ring, deduplicated and in cell order.
///
/// The engine picks the exiting cell from this ring (`activation_exit_cell`), so the
/// driver treats the whole ring as the factory's exit (owner task 2026-12-17: no plan
/// and no parked own unit may close it).
pub(super) fn own_factory_exit_rings(blackboard: &AiBlackboard) -> Vec<Point> {
    let mut cells: Vec<Point> = blackboard
        .own_producers()
        .into_iter()
        .filter(|factory| factory.hits > 0)
        .flat_map(heuristics::unit_exit_ring)
        .collect();

    cells.sort_by_key(|cell| (cell.x, cell.y));
    cells.dedup();

    cells
}

/// Own mobile units that park on an own factory's exit ring.
///
/// Only a unit the oracle's `TaskClearZone` would move is eligible: an idle mobile unit
/// (`Await`/`Sentry`, `can_be_ordered`) that is not held inside a container and not
/// building. The tree gives those units a move out of the ring so the factory can keep
/// releasing work (`taskactivate.cpp:168-185` sends the `ClearZone` request when no exit
/// cell is accessible).
fn factory_exit_blockers(blackboard: &AiBlackboard) -> Vec<ViewUnit> {
    let rings = own_factory_exit_rings(blackboard);

    if rings.is_empty() {
        return Vec::new();
    }

    blackboard
        .own_mobile_units()
        .into_iter()
        .filter(|unit| unit.parent_unit.is_none())
        .filter(|unit| unit.state != UnitOrderState::Store)
        .filter(|unit| matches!(unit.orders, UnitOrder::Await | UnitOrder::Sentry))
        .filter(|unit| can_be_ordered(unit))
        .filter(|unit| rings.contains(&unit.grid))
        .cloned()
        .collect()
}

/// Whether an own mobile unit parks on an own factory's exit ring.
pub(super) fn factory_exit_blocked(blackboard: &AiBlackboard) -> bool {
    !factory_exit_blockers(blackboard).is_empty()
}

/// Releases the factory exit ring: every parked blocker steps to the nearest free cell
/// outside every own factory ring. This is the driver's counterpart of the oracle's
/// `TaskClearZone` request from `TaskActivate`; without it the last released unit
/// never receives another order and the factory deadlocks in `Build/UnitReady`.
pub fn clear_factory_exits_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ClearFactoryExits", |blackboard, outbox| {
        clear_factory_exits(blackboard, outbox)
    })
}

/// [`clear_factory_exits_leaf`]: move the parked own units off the factory exit rings.
fn clear_factory_exits(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let blockers = factory_exit_blockers(blackboard);

    if blockers.is_empty() {
        return Status::Failure;
    }

    let rings = own_factory_exit_rings(blackboard);
    let mut claimed: Vec<Point> = Vec::new();
    let mut produced = 0;

    for unit in blockers {
        let Some(destination) = exit_clear_destination(blackboard, &unit, &rings, &claimed) else {
            continue;
        };

        if already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        if let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            claimed.push(destination);
            produced += 1;
        }
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// Search radius of the nearest free cell outside the factory exit rings (Chebyshev).
const EXIT_CLEAR_SEARCH_RADIUS: i16 = 12;

/// The nearest cell outside every own factory exit ring that the unit can occupy.
///
/// Mirrors the oracle's zone-clear search (`TaskClearZone::EvaluateSite`): a free,
/// accessible cell at the smallest Chebyshev distance, in the ring's stable cell order.
/// Cells of the ring itself and cells occupied by units or buildings are skipped, and
/// the surface must match the unit (`unit_order::activation_exit_cell` uses the same
/// type surface).
fn exit_clear_destination(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    rings: &[Point],
    claimed: &[Point],
) -> Option<Point> {
    let view = blackboard.view()?;
    let surface = heuristics::surface_of(unit.unit_type);

    for radius in 1..=EXIT_CLEAR_SEARCH_RADIUS {
        for cell in heuristics::ring(unit.grid, radius) {
            if rings.contains(&cell) || claimed.contains(&cell) {
                continue;
            }

            let fits = match surface {
                2 => true,
                1 => heuristics::is_water(view, cell),
                _ => heuristics::is_land(view, cell),
            };

            if !fits {
                continue;
            }

            if heuristics::unit_blocks(view, cell, 1, Some(UnitId(unit.id))) {
                continue;
            }

            return Some(cell);
        }
    }

    None
}

/// [`release_finished_work_leaf`]: `ORDER_ACTIVATE` for every finished construction.
pub(super) fn release_finished_work(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    surface_exit: bool,
) -> Status {
    let work = finished_work(blackboard);
    let mut produced = 0;

    for unit in work {
        let is_builder = heuristics::is_builder(&unit);

        // The exit zone belongs to the container: the building site for a mobile
        // builder, the factory itself for a produced unit.
        let anchor = match unit.parent_unit {
            Some(parent) => match blackboard.own_unit(UnitId(parent)) {
                Some(building) if is_builder => building.clone(),
                _ => unit.clone(),
            },
            None => unit.clone(),
        };

        // The released unit travels on its own surface: a hull leaves onto water. At a
        // factory the container holds the ready unit (`parent_unit` is the client,
        // `activate_unit`), at a site the builder itself leaves.
        let mover = if is_builder {
            unit.unit_type
        } else {
            unit.parent_unit
                .and_then(|held| blackboard.own_unit(UnitId(held)))
                .map_or(unit.unit_type, |held| held.unit_type)
        };

        let Some(destination) = exit_cell(blackboard, &anchor, mover, surface_exit) else {
            continue;
        };

        if already_issued(blackboard, &unit, UnitOrder::Activate, destination) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = destination;

        // The player's two exit paths: a builder leaves with `IN_TRANSITION`
        // (`hud.rs:1280-1310`), a factory releases the unit with `EXECUTING_ORDER`
        // (`hud.rs:1375-1435`).
        let state = if is_builder {
            UnitOrderState::InTransition
        } else {
            UnitOrderState::ExecutingOrder
        };

        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::Activate,
            state,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Activate, destination);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// [`build_building_leaf`]: `ORDER_BUILD` (`08/P4`) on an idle builder.
///
/// The site is the best Chebyshev corner ranked by the value function under the active
/// `ValueWeights`: `E_mine(c)` for a mining station and `E_build(c)` for the other
/// buildings (the lazy `ValueField` of the blackboard caches the shared features).
pub(super) fn build_building(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    unit_type: UnitType,
) -> Status {
    // A builder places only the types its own build menu offers (`BUILDABLE`): a
    // constructor cannot raise a power generator, an engineer cannot raise a mine. The
    // filter runs before the pick, so a slot whose only constructor is a lower id still
    // lets its engineer raise the structure the strategy asks for.
    //
    // A builder already committed to `unit_type` owns the walk: the branch resumes with
    // that builder (or waits for it to arrive) instead of letting a second builder start
    // the same building. A builder committed to another type is left to that type.
    let committed = blackboard
        .own_builders()
        .into_iter()
        .filter(|unit| blackboard.construction_type(UnitId(unit.id)) == Some(unit_type))
        .min_by_key(|unit| unit.id)
        .cloned();

    let builder = if let Some(builder) = committed {
        if !heuristics::can_be_ordered(&builder) || heuristics::is_building(&builder) {
            return Status::Failure;
        }

        Some(builder)
    } else {
        blackboard
            .own_builders()
            .into_iter()
            .filter(|unit| heuristics::can_be_ordered(unit) && !heuristics::is_building(unit))
            .filter(|unit| max_core::can_build(unit.unit_type, unit_type))
            .filter(|unit| blackboard.construction_type(UnitId(unit.id)).is_none())
            .min_by_key(|unit| unit.id)
            .cloned()
    };

    let Some(builder) = builder else {
        return Status::Failure;
    };

    let builder_id = UnitId(builder.id);

    // `TaskCreateBuilding::CheckMaterials` (`taskcreatebuilding.cpp:1013-1055`): a
    // mobile builder pays from its own cargo, so a freshly produced Engineer starts
    // empty and the order would pause. The oracle appends `TaskGetMaterials`; this
    // driver has no task layer, so it issues the same `TaskGetMaterials::DoTransfer`
    // (`taskgetmaterials.cpp:158`) itself: a raw source transfers the missing
    // amount to the builder. The source's stationary complex pool is read when the
    // receiver has no complex of its own (`TransferMenu_GetUnitCargoInfo`).
    if builder.flags & (unit_flags::MOBILE_LAND_UNIT | unit_flags::MOBILE_SEA_UNIT) != 0
        && supply_builder(blackboard, outbox, &builder, unit_type)
    {
        return Status::Success;
    }

    let mines: Vec<ViewUnit> = blackboard.own_mines().into_iter().cloned().collect();
    let keep_cell = |cell: &Point| {
        !mines
            .iter()
            .any(|mine| heuristics::mine_covers(mine, *cell))
    };
    let size = heuristics::unit_footprint(unit_type);

    // A site that covers the builder can start at once (no walk): the player's
    // `GameManager_PathBuild` confirmation is exactly such an anchor. It is taken only
    // when it is also a good site — the building then still stands next to the base
    // (`near_own_building`) or, for a mine, over the ore (`site_still_usable`).
    let covering: Vec<Point> = {
        let Some(view) = blackboard.view() else {
            return Status::Failure;
        };

        heuristics::covering_sites(builder.grid, unit_type)
            .into_iter()
            .filter(|site| heuristics::site_still_usable(view, unit_type, *site, Some(builder_id)))
            .filter(|site| {
                unit_type == UnitType::MiningStation || heuristics::near_own_building(view, *site)
            })
            .filter(|site| unit_type != UnitType::MiningStation || keep_cell(site))
            .collect()
    };
    let covering = covering
        .into_iter()
        .max_by_key(|site| blackboard.site_score(unit_type, *site));

    // A builder already walking to a committed site keeps that target. The site
    // score carries the Chebyshev distance to the team hub (`E_mine`/`E_build`), and
    // the hub is the centroid of all own units: a walking builder drags it along, so
    // a fresh pick every turn flips between two adjacent corners and the builder
    // oscillates instead of arriving. The oracle's `TaskCreateBuilding` owns its
    // `site` for the whole walk (`taskcreatebuilding.cpp`: a task field until
    // `Finish`/`Abort`); the blackboard intent is that commitment.
    let walking = {
        let Some(view) = blackboard.view() else {
            return Status::Failure;
        };

        blackboard
            .construction_site(builder_id)
            .filter(|site| heuristics::site_still_usable(view, unit_type, *site, Some(builder_id)))
    };

    let mut site = if walking.is_some() {
        // A committed walk is not abandoned for a covering corner on the way.
        walking
    } else {
        covering
    };

    if site.is_none() {
        site = if unit_type == UnitType::MiningStation {
            blackboard.best_mine_site_for(keep_cell, Some(builder_id))
        } else {
            blackboard.best_build_site(size, Some(builder_id))
        };
    }

    let Some(site) = site else {
        return Status::Failure;
    };

    if already_issued(blackboard, &builder, UnitOrder::Build, site) {
        return Status::Failure;
    }

    walk_or_build(blackboard, outbox, &builder, unit_type, site)
}

/// Walk `builder` to `site` and raise `unit_type` there: the shared tail of
/// [`build_building`] and [`reconnect_building`].
///
/// A construction site can only be raised under its builder: `UnitInfo::StartBuilding`
/// deploys the tape at `move_to` and the constructor only slides **inside** it
/// (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3816-3827`), so an anchor away
/// from the builder leaves a tape nobody walks to. The oracle's AI therefore walks
/// the builder to the site first and issues `BuildOrder()` once `grid == site`
/// (`TaskCreateBuilding::Execute` appends a `TaskMove` to `site`,
/// `taskcreatebuilding.cpp:735-...`, and `BeginBuilding` sends the order at
/// `:227-236`). The tree picks the site by the map score, not by the builder's cell,
/// so a builder that does not stand on (or inside the 2×2 anchor of) the chosen
/// site walks there first; the build is re-issued on the next turn, when it stands
/// on the anchor.
fn walk_or_build(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    builder: &ViewUnit,
    unit_type: UnitType,
    site: Point,
) -> Status {
    let builder_id = UnitId(builder.id);
    let size = heuristics::unit_footprint(unit_type);

    let mut source = OrderSource::from_view(builder);
    source.build_list = vec![unit_type];
    source.build_time = heuristics::turns(unit_type).clamp(1, 255) as u8;
    source.build_rate = 1;
    source.repeat_build = false;
    source.move_to = site;

    let covers = heuristics::footprint_cells(site, size).contains(&builder.grid);

    if !covers {
        if already_issued(blackboard, builder, UnitOrder::Move, site) {
            return Status::Failure;
        }

        let Some(command) = move_order_from_source(&source, builder_id, site) else {
            return Status::Failure;
        };

        outbox.push(command);
        blackboard.mark_issued(builder_id, UnitOrder::Move, site);
        blackboard.remember_construction_site(builder_id, unit_type, site);

        return Status::Success;
    }

    if already_issued(blackboard, builder, UnitOrder::Build, site) {
        return Status::Failure;
    }

    // The builder stands on the anchor: the walk is over and the site is started.
    blackboard.forget_construction_site(builder_id);

    let Some(command) = order_from_source(
        &source,
        builder_id,
        UnitOrder::Build,
        UnitOrderState::Init,
        source.disabled_reaction_fire,
    ) else {
        return Status::Failure;
    };

    outbox.push(command);
    blackboard.mark_issued(builder_id, UnitOrder::Build, site);

    Status::Success
}

/// Bring the mobile builder's `storage` up to the planned construction cost.
///
/// `TaskCreateBuilding::CheckMaterials` (`taskcreatebuilding.cpp:1013-1055`) checks
/// the builder's own cargo against `turns × Cargo_GetRawConsumptionRate(builder, 1)`
/// and appends `TaskGetMaterials` when it is short. The tree has no task layer, so
/// it issues the `TaskGetMaterials::DoTransfer` (`taskgetmaterials.cpp:158`) order
/// itself: a raw source (stationary buildings first — their transfer reads the
/// complex pool, `TransferMenu_GetUnitCargoInfo`) sends the missing amount to the
/// builder with `ORDER_TRANSFER`/P3. Returns `true` when the build must wait for
/// that transfer.
fn supply_builder(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    builder: &ViewUnit,
    unit_type: UnitType,
) -> bool {
    let demand = heuristics::turns(unit_type)
        * max_core::victory::cargo_raw_consumption_rate(builder.unit_type, 1);
    let missing = demand - i32::from(builder.storage);

    if missing <= 0 {
        return false;
    }

    let (source, available) = {
        let Some(view) = blackboard.view() else {
            return false;
        };
        let raw = max_core::victory::CargoType::Raw;
        let source = blackboard
            .own_units()
            .iter()
            .filter(|unit| unit.id != builder.id)
            .filter(|unit| unit.orders != UnitOrder::Transfer)
            .filter(|unit| max_core::victory::cargo_type_of(unit.unit_type) == raw)
            .filter(|unit| match unit.complex {
                Some(complex_id) => view
                    .economy
                    .complexes
                    .iter()
                    .any(|complex| complex.id == complex_id && complex.raw > 0),
                None => unit.storage > 0,
            })
            .min_by_key(|unit| (unit.flags & unit_flags::STATIONARY == 0, unit.id))
            .cloned();
        let Some(source) = source else {
            return false;
        };
        let available = match source.complex {
            Some(complex_id) => view
                .economy
                .complexes
                .iter()
                .find(|complex| complex.id == complex_id)
                .map_or(0, |complex| i32::from(complex.raw)),
            None => i32::from(source.storage.max(0)),
        };
        (source, available)
    };
    let amount = missing.min(available);

    if amount <= 0 {
        return false;
    }

    if already_issued(blackboard, &source, UnitOrder::Transfer, builder.grid) {
        return true;
    }

    let mut order_source = OrderSource::from_view(&source);
    order_source.parent_unit = Some(UnitId(builder.id));
    order_source.transfer_cargo = amount as i16;
    order_source.move_to = source.grid;

    let Some(command) = order_from_source(
        &order_source,
        UnitId(source.id),
        UnitOrder::Transfer,
        UnitOrderState::Init,
        order_source.disabled_reaction_fire,
    ) else {
        return false;
    };

    outbox.push(command);
    blackboard.mark_issued(UnitId(source.id), UnitOrder::Transfer, builder.grid);

    true
}
