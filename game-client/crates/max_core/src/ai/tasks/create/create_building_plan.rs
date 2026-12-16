//! `TaskCreateBuilding` planning: builder request, material checks, site search and the execute step.
//! Split from `create` under HR-2.2; behaviour-neutral.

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

    // `TaskManageBuildings::FindSite` (`taskmanagebuildings.cpp:892-921`) builds the
    // construction map first: `MarkMiningAreas`/`MarkBuildingAreas` mark the spacing
    // bands, and only a cell below `AREA_FREE` can be a candidate anchor
    // (`EvaluateSite`, `:850`).
    let area = super::site_marking::build_area_map(world, team, unit_type, active_planned, planned);

    const RADIUS: i16 = 8;
    let mut best: Option<(i32, Point)> = None;
    let complex = SiteComplex::gather(world, team);

    let mut y = origin.y - RADIUS;
    while y <= origin.y + RADIUS {
        let mut x = origin.x - RADIUS;
        while x <= origin.x + RADIUS {
            let site = Point::new(x, y);

            if x >= 0
                && y >= 0
                && area.is_candidate_anchor(site)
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

                let dx = i32::from(x) - i32::from(origin.x);
                let dy = i32::from(y) - i32::from(origin.y);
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

    best.map(|(_, site)| site)
}

/// `TaskManageBuildings::ClearPlannedBuildings` (`taskmanagebuildings.cpp:352`):
/// the footprints of the other `TaskCreateBuilding` tasks of the team.
///
/// Read from the **task manager**, not from `world.ai.task_manager`: inside a task
/// handler the manager is temporarily taken out of the world (the
/// `with_task_manager` idiom).
///
/// A site that is merely planned is included as well (C++ limits the mark to
/// `HasCommittedToSite`): the builder census already counts it, so the cells are
/// taken; excluding them is what keeps two plans of one turn apart.
pub(crate) fn planned_build_footprints(
    manager: &TaskManager,
    team: TeamId,
    exclude: Option<u32>,
) -> Vec<(Point, i16)> {
    let mut planned = Vec::new();

    for task in manager.tasks() {
        if task.team != team || Some(task.id) == exclude {
            continue;
        }

        if let TaskKind::CreateBuilding {
            unit_type, site, ..
        } = &task.kind
        {
            planned.push((*site, crate::production::footprint(*unit_type)));
        }
    }

    planned
}

/// The footprints of the team's `TaskCreateBuilding` plans that are **actively
/// building** (`Task::IsActivelyBuilding`) — the `tasks` loop of
/// `TaskManageBuildings::MarkBuildingAreas` (`taskmanagebuildings.cpp:247-258`).
///
/// A plan that has not started its construction yet is not marked on the oracle's
/// connection/construction maps; only the committed plan's cross is blocked.
pub(crate) fn active_build_footprints(
    manager: &TaskManager,
    team: TeamId,
    exclude: Option<u32>,
) -> Vec<(Point, i16)> {
    let mut planned = Vec::new();

    for task in manager.tasks() {
        if task.team != team || Some(task.id) == exclude || !task.kind.is_actively_building() {
            continue;
        }

        if let TaskKind::CreateBuilding {
            unit_type, site, ..
        } = &task.kind
        {
            planned.push((*site, crate::production::footprint(*unit_type)));
        }
    }

    planned
}

// ---------------------------------------------------------------------------
// TaskCreateBuilding
// ---------------------------------------------------------------------------

pub(crate) fn create_building_request_builder(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        ..
    } = kind
    else {
        return;
    };

    let builder_type = builder_type_for(*unit_type);
    *op_state = create_building_state::GETTING_BUILDER;

    let priority = ctx.priority_of(header.id);
    let mut obtain = TaskKind::obtain_units(*site);
    obtain_units_add_type(&mut obtain, builder_type);
    ctx.append_task(header.team, Some(header.id), priority, obtain);
}

pub(crate) fn create_building_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    // Snapshot of fields: subsequent calls take `kind` whole, so field
    // borrows must not outlive the read.
    let (unit_type, state_now, builder, manager, site, tasks_empty) = match kind {
        TaskKind::CreateBuilding {
            unit_type,
            op_state,
            builder,
            tasks,
            manager,
            site,
            ..
        } => (
            *unit_type,
            *op_state,
            *builder,
            *manager,
            *site,
            tasks.is_empty(),
        ),
        _ => return,
    };

    if let Some(builder_id) = builder {
        match state_now {
            create_building_state::EVALUATING_SITE | create_building_state::SITE_BLOCKED => {
                if state_now == create_building_state::SITE_BLOCKED && !header.needs_processing {
                    return;
                }

                // `TaskCreateBuilding::FindBuildSite` aborts a connector whose
                // site is no longer valid (`taskcreatebuilding.cpp:971-975`); the
                // connector is ordered for one exact cell by the connection
                // assistant, so it is never relocated.
                if unit_type == UnitType::Connector {
                    create_building_abort(kind, ctx, header);
                    return;
                }

                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));
                let active = active_build_footprints(ctx.tm, header.team, Some(header.id));

                match crate::ai::tasks::build::find_site_for_task(
                    ctx,
                    header.team,
                    unit_type,
                    site,
                    &planned,
                    &active,
                    &[builder_id],
                    manager,
                    header.id,
                ) {
                    Some(new_site) => {
                        if let TaskKind::CreateBuilding { site, op_state, .. } = kind {
                            *site = new_site;
                            *op_state = create_building_state::MOVING_TO_SITE;
                        }
                    }
                    None => {
                        if let Some(manager_id) = manager {
                            // `manager->ChangeSite` — ask the manager for another site.
                            ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
                            ctx.remove_self(header.id);
                        } else if let TaskKind::CreateBuilding { op_state, .. } = kind {
                            *op_state = create_building_state::SITE_BLOCKED;
                            ctx.set_processing_needed(header.id, false);
                        }

                        return;
                    }
                }

                create_building_execute(kind, ctx, header, builder_id);
            }
            create_building_state::MOVING_TO_SITE => {
                let await_order = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| {
                        unit.orders == UnitOrder::Await
                            && ctx.tm.unit_task(builder_id) == Some(header.id)
                    })
                    .unwrap_or(false);

                if await_order {
                    create_building_execute(kind, ctx, header, builder_id);
                }
            }
            create_building_state::BUILDING => {
                let unit = ctx.unit(builder_id);
                let is_top = ctx.tm.unit_task(builder_id) == Some(header.id);

                if is_top {
                    match unit {
                        Some(unit) if unit.orders == UnitOrder::Await => {
                            if let TaskKind::CreateBuilding { op_state, .. } = kind {
                                *op_state = create_building_state::MOVING_TO_SITE;
                            }
                        }
                        Some(unit) if unit.state == UnitOrderState::UnitReady => {
                            create_building_activate(kind, ctx, header);
                        }
                        Some(unit)
                            if unit.orders == UnitOrder::Build
                                && unit.state == UnitOrderState::BuildInProgress
                                && crate::ai::ai_is_dangerous_location(
                                    ctx.world,
                                    &unit,
                                    site,
                                    CautionLevel::AvoidNextTurnsFire,
                                ) =>
                        {
                            // `AbandonSite`.
                            if ctx.world.is_active_turn(header.team) {
                                ctx.halt_building(builder_id);
                                if let TaskKind::CreateBuilding { op_state, .. } = kind {
                                    *op_state = create_building_state::MOVING_TO_SITE;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            create_building_state::FINISHED | create_building_state::MOVING_OFF_SITE => {
                // `TaskCreateBuilding::Execute` for these two states
                // (`taskcreatebuilding.cpp:843-849`) finishes on the builder's ORDER
                // alone: `builder->GetOrder() == ORDER_AWAIT → Finish()`. The port
                // must also finish when the builder has already been handed to the
                // next plan (`TaskObtainUnits`): the builder then drives that plan
                // (Move) and this plan would wait for an `AWAIT` that the next plan
                // immediately overwrites — the finished building then never reached
                // `TaskManageBuildings::units` and the next plan stalled.
                let builder_idle = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| unit.orders == UnitOrder::Await)
                    .unwrap_or(false);
                let builder_transferred = ctx.tm.unit_task(builder_id) != Some(header.id);

                if builder_idle || builder_transferred {
                    create_building_finish(kind, ctx, header);
                }
            }
            _ => {
                create_building_execute(kind, ctx, header, builder_id);
            }
        }

        return;
    }

    let should_request = unit_type != UnitType::GoldRefinery
        && state_now != create_building_state::GETTING_BUILDER
        && state_now < create_building_state::BUILDING
        && tasks_empty;

    if should_request {
        create_building_request_builder(kind, ctx, header);
    }
}

pub(crate) fn create_building_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        builder,
        building,
        manager,
        tasks,
        ..
    } = kind
    else {
        return;
    };

    let Some(unit_info) = ctx.unit(unit) else {
        return;
    };

    // The construction is complete: the unit stands on the site.
    if unit_info.unit_type == *unit_type
        && unit_info.grid == *site
        && unit_info.orders != UnitOrder::Idle
    {
        *op_state = create_building_state::FINISHED;
        *building = Some(unit);

        ctx.tm.remove_unit_tasks(ctx.world, unit);

        if let Some(manager_id) = *manager {
            ctx.tm.task_child_complete(ctx.world, manager_id, header.id);
            ctx.tm.task_add_unit(ctx.world, manager_id, unit);
        }

        let is_platform = matches!(*unit_type, UnitType::WaterPlatform | UnitType::Bridge);

        if !is_platform {
            ctx.clear_unit_tasks(unit, false);
        }

        if let Some(parent) = header.parent {
            if Some(parent) != *manager {
                ctx.tm.task_child_complete(ctx.world, parent, header.id);
            }
        }

        *manager = None;
        *building = None;
        tasks.clear();

        create_building_finish(kind, ctx, header);

        return;
    }

    if unit_info.unit_type == builder_type_for(*unit_type)
        && builder.is_none()
        && *op_state < create_building_state::BUILDING
    {
        *op_state = create_building_state::GETTING_MATERIALS;
        *builder = Some(unit);
        ctx.attach(header.id, unit);
        ctx.remind_move_finished(unit, false);
    }
}

pub(crate) fn create_building_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        builder,
        manager,
        tasks,
        ..
    } = kind
    else {
        return false;
    };

    if *builder != Some(unit) || !ctx.ready_to_take_orders(unit) {
        return false;
    }

    if task_retreat_from_danger(
        ctx.tm,
        ctx.world,
        header.id,
        unit,
        CautionLevel::AvoidAllDamage,
    ) {
        return true;
    }

    match *op_state {
        create_building_state::MOVING_TO_SITE => {
            if !check_materials(ctx.world, header.team, *unit_type, unit) {
                create_building_request_materials(kind, ctx, header, unit);
                return true;
            }

            let unit_grid = ctx
                .world
                .unit(unit)
                .map(|unit| unit.grid)
                .unwrap_or(Point::ZERO);

            if unit_grid == *site {
                create_building_begin(kind, ctx, header, unit);
            } else {
                let is_connector = *unit_type == UnitType::Connector;
                let minimum_distance = if !tasks.is_empty() && !is_connector {
                    8u16
                } else {
                    0
                };

                *op_state = create_building_state::MOVING_TO_SITE;

                let dx = i32::from(unit_grid.x) - i32::from(site.x);
                let dy = i32::from(unit_grid.y) - i32::from(site.y);

                if dx * dx + dy * dy > i32::from(minimum_distance) {
                    let priority = ctx.priority_of(header.id);
                    let kind_move = TaskKind::move_to(
                        unit,
                        *site,
                        minimum_distance,
                        CautionLevel::AvoidAllDamage,
                    );
                    ctx.append_task(header.team, Some(header.id), priority, kind_move);
                }
            }

            true
        }
        create_building_state::GETTING_MATERIALS => {
            if !check_materials(ctx.world, header.team, *unit_type, unit) {
                create_building_request_materials(kind, ctx, header, unit);
                return true;
            }

            if manager.is_some() && *unit_type != UnitType::Connector {
                let planned = planned_build_footprints(ctx.tm, header.team, Some(header.id));
                let active = active_build_footprints(ctx.tm, header.team, Some(header.id));

                if let Some(new_site) = crate::ai::tasks::build::find_site_for_task(
                    ctx,
                    header.team,
                    *unit_type,
                    *site,
                    &planned,
                    &active,
                    &[unit],
                    *manager,
                    header.id,
                ) {
                    *site = new_site;
                }
            }

            *op_state = create_building_state::MOVING_TO_SITE;
            create_building_execute(kind, ctx, header, unit);

            true
        }
        create_building_state::MOVING_OFF_SITE | create_building_state::FINISHED => {
            let await_order = ctx
                .world
                .unit(unit)
                .map(|unit| unit.orders == UnitOrder::Await)
                .unwrap_or(true);

            if await_order {
                create_building_finish(kind, ctx, header);
            }

            true
        }
        _ => true,
    }
}

#[cfg(test)]
#[path = "create_building_plan_tests.rs"]
mod tests;
