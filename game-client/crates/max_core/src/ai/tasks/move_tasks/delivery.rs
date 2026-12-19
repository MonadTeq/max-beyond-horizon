//! Attack-unit delivery planning: drive + bridge, air transport or sea transport.
//!
//! Oracle: `TaskMove::AttemptTransport`/`TranscribeTransportPath`
//! (`taskmove.cpp:370-422`, `taskmove.cpp:898-920`) — the original chooses a
//! transporter by ownership and falls back to bridges when the water gap is
//! narrow. This module lifts that heuristic into an explicit turns + raw
//! comparison across the three delivery modes
//! (`docs/analysis/logistics-transports.md` §3.1), taking factory ownership
//! into account, and issues the bridge construction orders.
//!
//! One score per mode, as specified by the analysis:
//!
//! `score = production turns × raw consumption rate + travel turns`
//!
//! where the first term is the raw material consumed by the production
//! (`production::total_cost` of the builder that produces the unit) and the
//! second term is the transporter / engineer travel time. An already-owned
//! transport or factory amortizes its build cost to zero.

use super::transport_base::team_has_unit;
use super::*;
use crate::ai::task_manager::TaskManager;
use crate::unit_values::ATTRIB_SPEED;

/// How a land unit crosses the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeliveryMode {
    /// Drive over bridges built by an engineer.
    Bridge,
    /// Air transport (`AIRTRANS`).
    Air,
    /// Sea transport (`SEATRANS`) or the amphibious APC (`CLNTRANS`).
    Sea,
}

/// A delivery plan for one water crossing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeliveryPlan {
    /// Chosen mode.
    pub mode: DeliveryMode,
    /// Transporter type requested for `Air`/`Sea` (for `Bridge` the legacy sea
    /// type is kept as a harmless placeholder; the caller checks `mode`).
    pub transporter: UnitType,
    /// Comparison score: raw material cost + travel turns.
    pub score: i32,
    /// Raw material consumed by the production part of the score.
    pub raw_cost: i32,
    /// Production turns of the units that must be built.
    pub build_turns: i32,
    /// Travel turns (transporter reposition + ferry, or engineer travel).
    pub travel_turns: i32,
    /// Water cells that need a bridge (`Bridge` mode only).
    pub bridge_sites: Vec<Point>,
    /// Factory that must be built to produce the transporter, if the team does
    /// not own it yet (`None` when the transport or its factory is owned).
    pub factory: Option<UnitType>,
}

/// `Access_GetSquaredDistance`-based nearest owned unit of a type.
fn nearest_unit(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    from: Point,
) -> Option<(Point, i32)> {
    let mut best: Option<(Point, i32)> = None;

    for kind in UnitListKind::ALL {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.team != team || unit.unit_type != unit_type || unit.hits == 0 {
                continue;
            }

            let distance = access::approximate_distance_points(unit.grid, from);

            if best.map(|(_, best)| distance < best).unwrap_or(true) {
                best = Some((unit.grid, distance));
            }
        }
    }

    best
}

/// A base attribute of the team's current table (`TeamUnits::GetCurrentUnitValues`).
fn unit_attribute(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
    attribute: u8,
) -> i32 {
    world
        .team_units
        .get(team.0 as usize)
        .map(|units| {
            units
                .current_unit_values(unit_type as u16)
                .get_attribute(attribute)
        })
        .unwrap_or(0)
}

/// Turns to cover `distance` cells at `speed` (at least one turn).
fn travel_turns(distance: i32, speed: i32) -> i32 {
    let speed = speed.max(1);
    (distance.max(0) + speed - 1) / speed
}

/// Production cost of one unit: `(turns, raw)` via the shared build tables
/// (`BuildMenu_GetTurnsToBuild` + `Cargo_GetRawConsumptionRate`).
fn build_estimate(world: &crate::game::GameState, team: TeamId, unit_type: UnitType) -> (i32, i32) {
    let turns = crate::ai::tasks::create::turns_to_build(world, team, unit_type).max(0);
    let raw = crate::production::builder_type(unit_type)
        .map(|builder| crate::production::total_cost(builder, turns))
        .unwrap_or(0);

    (turns, raw)
}

/// Whether the team has a construction manager (`TaskManageBuildings`), the
/// task that plans a factory for an on-demand transport.
fn team_has_manager(manager: &TaskManager, team: TeamId) -> bool {
    manager
        .tasks()
        .iter()
        .any(|task| task.team == team && matches!(task.kind, TaskKind::ManageBuildings { .. }))
}

/// Air transport: owned `AIRTRANS` (travel only), or an owned air plant, or a
/// factory planned by the construction manager.
fn air_plan(
    world: &crate::game::GameState,
    manager: &TaskManager,
    team: TeamId,
    pickup: Point,
    dropoff: Point,
) -> Option<DeliveryPlan> {
    if !crate::ai::build_orders::is_buildable(UnitType::AirTransport) {
        return None;
    }

    let owns_transport = team_has_unit(world, team, UnitType::AirTransport);
    let owns_factory = team_has_unit(world, team, UnitType::AirUnitsPlant);

    if !owns_transport && !owns_factory && !team_has_manager(manager, team) {
        return None;
    }

    let mut build_turns = 0;
    let mut raw_cost = 0;
    let mut factory = None;

    if !owns_transport {
        if !owns_factory {
            let (turns, raw) = build_estimate(world, team, UnitType::AirUnitsPlant);
            build_turns += turns;
            raw_cost += raw;
            factory = Some(UnitType::AirUnitsPlant);
        }

        let (turns, raw) = build_estimate(world, team, UnitType::AirTransport);
        build_turns += turns;
        raw_cost += raw;
    }

    let speed = unit_attribute(world, team, UnitType::AirTransport, ATTRIB_SPEED).max(1);
    let ferry = travel_turns(access::approximate_distance_points(pickup, dropoff), speed);
    let reposition = nearest_unit(world, team, UnitType::AirTransport, pickup)
        .map(|(_, distance)| travel_turns(distance, speed))
        .unwrap_or(0);
    let travel_turns = ferry + reposition;

    Some(DeliveryPlan {
        mode: DeliveryMode::Air,
        transporter: UnitType::AirTransport,
        score: raw_cost + travel_turns,
        raw_cost,
        build_turns,
        travel_turns,
        bridge_sites: Vec::new(),
        factory,
    })
}

/// Sea transport options: `SEATRANS` (from a shipyard) and — for
/// infantry/commandos — the amphibious `CLNTRANS` APC (from the light plant).
fn sea_plan(
    world: &crate::game::GameState,
    manager: &TaskManager,
    team: TeamId,
    passenger_type: UnitType,
    pickup: Point,
    dropoff: Point,
) -> Option<DeliveryPlan> {
    let infantry = matches!(passenger_type, UnitType::Infiltrator | UnitType::Infantry);

    // `TaskMove::AttemptTransport` prefers the APC for infantry/commandos when
    // the team owns one or can produce one (the light plant), and nobody watches
    // the boarding cell. Evaluate it first so an exact cost tie goes to the APC.
    let types: &[UnitType] = if infantry {
        &[UnitType::ArmouredPersonnelCarrier, UnitType::SeaTransport]
    } else {
        &[UnitType::SeaTransport]
    };

    let mut best: Option<DeliveryPlan> = None;

    for transporter in types.iter().copied() {
        if !crate::ai::build_orders::is_buildable(transporter) {
            continue;
        }

        let owns_transport = team_has_unit(world, team, transporter);
        let factory = crate::production::builder_type(transporter);
        let owns_factory = factory
            .map(|factory| team_has_unit(world, team, factory))
            .unwrap_or(false);

        if !owns_transport && !owns_factory && !team_has_manager(manager, team) {
            continue;
        }

        let mut build_turns = 0;
        let mut raw_cost = 0;
        let mut needed_factory = None;

        if !owns_transport {
            if !owns_factory {
                if let Some(factory) = factory {
                    let (turns, raw) = build_estimate(world, team, factory);
                    build_turns += turns;
                    raw_cost += raw;
                    needed_factory = Some(factory);
                }
            }

            let (turns, raw) = build_estimate(world, team, transporter);
            build_turns += turns;
            raw_cost += raw;
        }

        let speed = unit_attribute(world, team, transporter, ATTRIB_SPEED).max(1);
        let ferry = travel_turns(access::approximate_distance_points(pickup, dropoff), speed);
        let reposition = nearest_unit(world, team, transporter, pickup)
            .map(|(_, distance)| travel_turns(distance, speed))
            .unwrap_or(0);
        let travel_turns = ferry + reposition;

        let plan = DeliveryPlan {
            mode: DeliveryMode::Sea,
            transporter,
            score: raw_cost + travel_turns,
            raw_cost,
            build_turns,
            travel_turns,
            bridge_sites: Vec::new(),
            factory: needed_factory,
        };

        if best
            .as_ref()
            .map(|best| plan.score < best.score)
            .unwrap_or(true)
        {
            best = Some(plan);
        }
    }

    best
}

/// Whether a bridge already stands on the cell.
fn bridge_exists(world: &crate::game::GameState, site: Point) -> bool {
    world.unit_list(UnitListKind::GroundCover).iter().any(|id| {
        world.unit(*id).is_some_and(|unit| {
            unit.unit_type == UnitType::Bridge && unit.grid == site && unit.hits > 0
        })
    })
}

/// Whether a bridge construction order is already planned for the cell.
fn bridge_planned(manager: &TaskManager, team: TeamId, site: Point) -> bool {
    manager.tasks().iter().any(|task| {
        task.team == team
            && matches!(
                &task.kind,
                TaskKind::CreateBuilding { unit_type, site: planned, .. }
                    if *unit_type == UnitType::Bridge && *planned == site
            )
    })
}

/// Drive + bridge: `Σ` bridge raw cost of the missing crossing cells plus the
/// engineer's travel to the first missing cell.
fn bridge_plan(
    world: &crate::game::GameState,
    manager: &TaskManager,
    team: TeamId,
    crossing: &[Point],
) -> Option<DeliveryPlan> {
    if crossing.is_empty() {
        return None;
    }

    let mut missing = Vec::new();

    for cell in crossing {
        if bridge_exists(world, *cell) || bridge_planned(manager, team, *cell) {
            continue;
        }
        missing.push(*cell);
    }

    let anchor = missing
        .first()
        .copied()
        .or_else(|| crossing.first().copied());

    // The builder of a bridge is the Engineer (`Builder_GetBuilderType`); no
    // engineer means no bridge.
    let (engineer_grid, _) = nearest_unit(
        world,
        team,
        UnitType::Engineer,
        anchor.unwrap_or(Point::ZERO),
    )?;

    let (turns, raw) = build_estimate(world, team, UnitType::Bridge);
    let cells = missing.len() as i32;

    let build_turns = turns * cells;
    let raw_cost = raw * cells;

    let speed = unit_attribute(world, team, UnitType::Engineer, ATTRIB_SPEED).max(1);
    let travel_turns = anchor
        .map(|site| {
            travel_turns(
                access::approximate_distance_points(engineer_grid, site),
                speed,
            )
        })
        .unwrap_or(0);

    Some(DeliveryPlan {
        mode: DeliveryMode::Bridge,
        transporter: UnitType::SeaTransport,
        score: raw_cost + travel_turns,
        raw_cost,
        build_turns,
        travel_turns,
        bridge_sites: missing,
        factory: None,
    })
}

/// Picks the cheapest delivery mode for the crossing.
///
/// `crossing` are the water cells between `pickup` and `dropoff`. A mode whose
/// prerequisite is absent (no engineer for bridges, no factory/manager and no
/// owned transport for air or sea) is not a candidate. Returns `None` when no
/// mode can be costed; the caller keeps the legacy `TaskMove::AttemptTransport`
/// choice then.
pub(crate) fn plan_delivery(
    world: &crate::game::GameState,
    manager: &TaskManager,
    passenger: &UnitInfo,
    pickup: Point,
    dropoff: Point,
    crossing: &[Point],
) -> Option<DeliveryPlan> {
    let team = passenger.team;

    let mut candidates = Vec::new();

    if let Some(plan) = bridge_plan(world, manager, team, crossing) {
        candidates.push(plan);
    }

    if let Some(plan) = air_plan(world, manager, team, pickup, dropoff) {
        candidates.push(plan);
    }

    if let Some(plan) = sea_plan(world, manager, team, passenger.unit_type, pickup, dropoff) {
        candidates.push(plan);
    }

    // The bridge candidate is pushed first, so an equal score keeps the cheap
    // local option (no new factory). The comparison itself is strict.
    let mut best: Option<DeliveryPlan> = None;

    for plan in candidates {
        if best
            .as_ref()
            .map(|best| plan.score < best.score)
            .unwrap_or(true)
        {
            best = Some(plan);
        }
    }

    best
}

/// Issues the bridge construction orders for a `Bridge` delivery plan
/// (`TaskManageBuildings::BuildBridge`, `taskmanagebuildings.cpp:111`).
///
/// One `TaskCreateBuilding(Bridge)` per crossing cell, deduplicated against an
/// existing bridge or an already planned construction, and attached to the
/// team's construction manager when one exists.
pub(crate) fn request_bridges(ctx: &mut TaskCtx<'_>, header: TaskHeader, sites: &[Point]) -> usize {
    let team = header.team;
    let priority = ctx.priority_of(header.id);

    let manager = ctx.tm.tasks().iter().find_map(|task| {
        if task.team == team && matches!(task.kind, TaskKind::ManageBuildings { .. }) {
            Some(task.id)
        } else {
            None
        }
    });

    let mut issued = 0;

    for site in sites {
        if bridge_exists(ctx.world, *site) || bridge_planned(ctx.tm, team, *site) {
            continue;
        }

        let kind = TaskKind::create_building(UnitType::Bridge, *site, manager);
        let id = ctx.append_task(team, manager, priority, kind);

        if let Some(manager) = manager {
            if let Some(task) = ctx.tm.task_mut(manager) {
                if let TaskKind::ManageBuildings { tasks, .. } = &mut task.kind {
                    tasks.push(id);
                }
            }
        }

        issued += 1;
    }

    issued
}

#[cfg(test)]
#[path = "delivery_tests.rs"]
mod tests;
