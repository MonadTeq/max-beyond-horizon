//! Base connection: the oracle's `TaskConnectionAssistant` в†’
//! `TaskManageBuildings::ReconnectBuildings` (`taskmanagebuildings.cpp:2441-2519`).
//!
//! The oracle reconnects the built component first and then the construction squares of
//! every plan that is `IsActivelyBuilding()`, so the connector is ordered **in parallel**
//! with the construction. The driver does the same: a detached own building and a
//! still-running construction site are both targets of the connector chain.
//!
//! Split from `construction` under HR-2.2; behaviour-neutral for the built pass, the
//! advance pass is owner task 2026-12-18 rule 3 of `economy-placement-rules.md`.

use super::*;

/// A stationary structure an own builder is raising (or has committed to raise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlannedStructure {
    unit_type: UnitType,
    site: Point,
}

/// Whether a planned structure joins the primary complex on its own (a footprint cell
/// touches a connected member, the connector graph's 8-neighbour adjacency).
fn touches_primary(blackboard: &AiBlackboard, plan: PlannedStructure) -> bool {
    let Some(primary) = super::super::conditions::primary_complex(blackboard) else {
        return false;
    };
    let size = heuristics::unit_footprint(plan.unit_type).max(1);
    let target = heuristics::footprint_cells(plan.site, size);

    blackboard.own_units().iter().any(|unit| {
        if unit.hits == 0
            || unit.flags & unit_flags::STATIONARY == 0
            || unit.complex != Some(primary)
        {
            return false;
        }

        let cells = heuristics::footprint_cells(
            unit.grid,
            heuristics::unit_footprint(unit.unit_type).max(1),
        );

        target.iter().any(|cell| {
            cells
                .iter()
                .any(|other| blackboard::chebyshev(*cell, *other) <= 1)
        })
    })
}

/// Whether a building type is a stationary structure the connector chain can join.
fn is_connection_target(unit_type: UnitType) -> bool {
    unit_type != UnitType::Connector
        && heuristics::unit_flags_for(unit_type) & unit_flags::STATIONARY != 0
}

/// A builder's committed or active construction plan, if it is a stationary structure.
fn builder_plan(blackboard: &AiBlackboard, builder: &ViewUnit) -> Option<PlannedStructure> {
    let id = UnitId(builder.id);

    // A committed walk already carries its building type and site (`walk_or_build`).
    if let (Some(unit_type), Some(site)) = (
        blackboard.construction_type(id),
        blackboard.construction_site(id),
    ) {
        if is_connection_target(unit_type) {
            return Some(PlannedStructure { unit_type, site });
        }
    }

    // A started site: the builder's `build_list` names the constructed type and the
    // order data carries the anchor. Once the site is ready the building appears in the
    // view at the next step; the finished case is the built pass above.
    if !heuristics::is_building(builder) || builder.state == UnitOrderState::UnitReady {
        return None;
    }

    let unit_type = builder
        .build_list
        .iter()
        .copied()
        .find(|unit_type| is_connection_target(*unit_type))?;
    let site = if heuristics::in_bounds(builder.move_to) {
        builder.move_to
    } else {
        builder.grid
    };

    Some(PlannedStructure { unit_type, site })
}

/// The stationary building type and site a builder is committed to or actively raising.
///
/// Shared with the storage rule so a mine under construction counts as a mining source
/// and a storage under construction counts its capacity in advance.
pub(crate) fn planned_building(
    blackboard: &AiBlackboard,
    builder: &ViewUnit,
) -> Option<(UnitType, Point)> {
    builder_plan(blackboard, builder).map(|plan| (plan.unit_type, plan.site))
}

/// Every stationary structure the slot is building or committed to build, in a stable
/// order (the oracle's `IsActivelyBuilding()` plans, `taskmanagebuildings.cpp:2454-2473`).
fn planned_structures(blackboard: &AiBlackboard) -> Vec<PlannedStructure> {
    let mut plans: Vec<PlannedStructure> = blackboard
        .own_builders()
        .into_iter()
        .filter_map(|builder| builder_plan(blackboard, builder))
        .collect();

    plans.sort_by_key(|plan| (plan.site.x, plan.site.y));
    plans.dedup();
    plans
}

/// Planned structures that will not join the primary complex on their own and therefore
/// need connectors before they finish.
fn unconnected_plans(blackboard: &AiBlackboard) -> Vec<PlannedStructure> {
    planned_structures(blackboard)
        .into_iter()
        .filter(|plan| !touches_primary(blackboard, *plan))
        .collect()
}

/// Whether an engineer can place the next connector now.
fn connector_builder_available(blackboard: &AiBlackboard) -> bool {
    blackboard.own_builders().into_iter().any(|unit| {
        heuristics::can_be_ordered(unit)
            && !heuristics::is_building(unit)
            && max_core::can_build(unit.unit_type, UnitType::Connector)
    })
}

/// Whether the built pass has a detached own building to reconnect
/// (`taskmanagebuildings.cpp:2441-2519`, the built component first).
pub(crate) fn connection_needed(blackboard: &AiBlackboard) -> bool {
    connector_builder_available(blackboard)
        && super::super::conditions::station_detached(blackboard)
}

/// Whether the construction pass has a planned site that will stand outside the primary
/// complex: the oracle marks the construction squares of every `IsActivelyBuilding()`
/// plan and reconnects them in parallel with the construction (`taskmanagebuildings.cpp:2454-2473`).
pub(crate) fn advance_connection_needed(blackboard: &AiBlackboard) -> bool {
    connector_builder_available(blackboard) && !unconnected_plans(blackboard).is_empty()
}

/// Reconnects a detached own building (or an unconnected construction site) with one
/// `CNCT_4W` per turn.
pub fn reconnect_building_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ReconnectBuilding", |blackboard, outbox| {
        reconnect_building(blackboard, outbox)
    })
}

/// [`reconnect_building_leaf`]: build the first connector cell of the shortest free
/// route from the connected base to the nearest detached target.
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

/// Whether the cell-ordered set `cells` contains `cell`.
fn contains_cell(cells: &[Point], cell: Point) -> bool {
    cells
        .binary_search_by_key(&(cell.x, cell.y), |p| (p.x, p.y))
        .is_ok()
}

/// The connector cell next to the connected complex on the way to a detached own
/// building or an unconnected construction site.
///
/// Every free cell touching a connected own building (8-neighbour cells, the connector
/// graph's adjacency) is ranked by its Chebyshev distance to the target footprint; the
/// closest one wins, ties by cell order (deterministic, no RNG). Each turn's engineer
/// raises one `CNCT_4W` and the next turn ranks from the extended complex, so the chain
/// walks from the base to the target one cell at a time — the oracle's
/// `TaskConnectionAssistant` direction, without its full `AccessMap`.
fn connector_site(blackboard: &AiBlackboard, ignore: UnitId) -> Option<Point> {
    let view = blackboard.view()?;
    let primary = super::super::conditions::primary_complex(blackboard)?;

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

    // The oracle's second pass: connect the construction squares of the plans that are
    // still forming, in parallel with the construction (`taskmanagebuildings.cpp:2454-2473`).
    for plan in unconnected_plans(blackboard) {
        let size = heuristics::unit_footprint(plan.unit_type).max(1);
        target_cells.extend(heuristics::footprint_cells(plan.site, size));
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
