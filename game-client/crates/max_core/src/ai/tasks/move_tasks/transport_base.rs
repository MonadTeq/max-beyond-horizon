//! Transport route selection and requests.
//! Split from `move_tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Transport (`TaskMove::AttemptTransport`, `TaskTransport`)
// ---------------------------------------------------------------------------

/// A land move split by a water gap — the data `TaskMove::TranscribeTransportPath`
/// (`taskmove.cpp:847`) writes into `transport_waypoint`/`passenger_destination`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransportRoute {
    /// Transporter type the passenger needs (`AttemptTransport`).
    pub transporter: UnitType,
    /// `transport_waypoint` — the last reachable cell before the water.
    pub pickup: Point,
    /// `passenger_destination` — the first reachable cell behind the water.
    pub dropoff: Point,
    /// Cheapest delivery mode (`docs/analysis/logistics-transports.md` §3.1).
    pub delivery: super::delivery::DeliveryMode,
    /// Water cells that need a bridge (`delivery == Bridge`).
    pub bridge_sites: Vec<Point>,
    /// Factory that must be planned for the transporter (`None` when owned).
    pub factory: Option<UnitType>,
}

/// In-map check (`Access_IsInsideBounds`).
pub(crate) fn is_inside_map(site: Point) -> bool {
    site.x >= 0 && site.y >= 0 && site.x < crate::geo::MAP_WIDTH && site.y < crate::geo::MAP_HEIGHT
}

/// Types `TaskTransport` operates: `SEATRANS`, the amphibious `CLNTRANS`
/// (`ArmouredPersonnelCarrier`) and `AIRTRANS`.
pub(crate) fn is_transporter_type(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::SeaTransport | UnitType::ArmouredPersonnelCarrier | UnitType::AirTransport
    )
}

/// A passenger whose type cannot enter water (`TaskMove::AttemptTransport`:
/// `!(GetLandType() & SURFACE_TYPE_WATER)`).
pub(crate) fn is_land_passenger(unit: &UnitInfo) -> bool {
    !unit.is_air() && access::unit_type_land_type(unit.unit_type) & access::SURFACE_TYPE_WATER == 0
}

/// Terrain passability of a cell for a type — the surface rules of
/// `AccessMap::Init` (`accessmap.cpp:372`).
pub(crate) fn can_stand(world: &crate::game::GameState, unit_type: UnitType, site: Point) -> bool {
    if !is_inside_map(site) {
        return false;
    }

    let land_type = access::unit_type_land_type(unit_type);
    let surface = access::modified_surface_type(world, site, false);

    if surface & access::SURFACE_TYPE_WATER != 0 {
        land_type & access::SURFACE_TYPE_WATER != 0
    } else if surface & access::SURFACE_TYPE_COAST != 0 {
        land_type & access::SURFACE_TYPE_COAST != 0
    } else if surface & access::SURFACE_TYPE_LAND != 0 {
        land_type & access::SURFACE_TYPE_LAND != 0
    } else {
        false
    }
}

/// Whether the team owns a unit of the type (`Task_GetReadyUnitsCount`-like;
/// only alive units count).
pub(crate) fn team_has_unit(
    world: &crate::game::GameState,
    team: TeamId,
    unit_type: UnitType,
) -> bool {
    for kind in UnitListKind::ALL {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };
            if unit.team == team && unit.unit_type == unit_type && unit.hits > 0 {
                return true;
            }
        }
    }

    false
}

/// Whether any enemy heat map covers the cell (`UnitsManager_TeamInfo[team].heat_map`).
pub(crate) fn cell_seen_by_enemies(
    world: &crate::game::GameState,
    team: TeamId,
    site: Point,
) -> bool {
    for other in 0..crate::game::PLAYER_TEAM_COUNT {
        if crate::team::TeamId(other as u8) == team
            || world.teams[other].team_type == crate::team::TeamKind::None
        {
            continue;
        }

        if world.ai.heat_maps[other].get_complete(i32::from(site.x), i32::from(site.y)) > 0 {
            return true;
        }
    }

    false
}

/// `TaskMove::AttemptTransport` transporter choice (`taskmove.cpp:370`).
///
/// An infantry man/commando boards an `APC` when the team owns one or a light
/// plant (the APC's factory) and the starting cell is not watched; otherwise an
/// owned `AIRTRANS` (or an air plant that can build one) is preferred, and the
/// sea transport is the fallback.
pub(crate) fn choose_transporter(world: &crate::game::GameState, passenger: &UnitInfo) -> UnitType {
    if matches!(
        passenger.unit_type,
        UnitType::Infiltrator | UnitType::Infantry
    ) && (team_has_unit(world, passenger.team, UnitType::ArmouredPersonnelCarrier)
        || team_has_unit(world, passenger.team, UnitType::LightVehiclePlant))
        && !cell_seen_by_enemies(world, passenger.team, passenger.grid)
    {
        return UnitType::ArmouredPersonnelCarrier;
    }

    if crate::ai::build_orders::is_buildable(UnitType::AirTransport)
        && (team_has_unit(world, passenger.team, UnitType::AirTransport)
            || team_has_unit(world, passenger.team, UnitType::AirUnitsPlant))
    {
        return UnitType::AirTransport;
    }

    UnitType::SeaTransport
}

/// Splits a land move at the water — the heart of `TaskMove::AttemptTransport`
/// and `TranscribeTransportPath`.
///
/// Returns `None` when the passenger reaches the destination on the ground
/// (`find_ground_path` succeeds) or when no landing cell exists behind the water.
///
/// The route also carries the cheapest delivery mode of
/// [`plan_delivery`](super::delivery::plan_delivery): when the bridge mode wins
/// the caller issues bridge construction orders instead of a ferry request.
pub(crate) fn transport_route(
    world: &crate::game::GameState,
    manager: &crate::ai::task_manager::TaskManager,
    unit: &UnitInfo,
    destination: Point,
) -> Option<TransportRoute> {
    let steps = crate::pathfinding::append_linear_steps(unit.grid, destination);
    let mut position = unit.grid;
    let mut pickup: Option<Point> = None;
    let mut dropoff: Option<Point> = None;
    let mut saw_water = false;
    let mut crossing: Vec<Point> = Vec::new();

    for step in steps {
        let next = Point::new(
            position.x.wrapping_add(i16::from(step.x)),
            position.y.wrapping_add(i16::from(step.y)),
        );

        if !is_inside_map(next) {
            return None;
        }

        let stand = can_stand(world, unit.unit_type, next);

        if pickup.is_none() {
            if !stand {
                pickup = Some(position);
            }
        } else if stand {
            dropoff = Some(next);
            break;
        }

        let is_water = !stand
            && access::modified_surface_type(world, next, false) & access::SURFACE_TYPE_WATER != 0;

        if is_water {
            saw_water = true;

            if pickup.is_some() {
                crossing.push(next);
            }
        }

        position = next;
    }

    let (pickup, dropoff) = (pickup?, dropoff?);

    if !saw_water {
        // Blocked by something other than water — a bridge or a zone.
        return None;
    }

    // The C++ `AttemptTransport` runs after a failed full path search: a ground
    // detour around the water makes the transporter unnecessary.
    if crate::pathfinding::find_ground_path(
        world,
        unit,
        destination,
        access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
        0,
    )
    .is_some()
    {
        return None;
    }

    let plan = super::delivery::plan_delivery(world, manager, unit, pickup, dropoff, &crossing);

    Some(match plan {
        Some(plan) => TransportRoute {
            transporter: plan.transporter,
            pickup,
            dropoff,
            delivery: plan.mode,
            bridge_sites: plan.bridge_sites,
            factory: plan.factory,
        },
        None => {
            let transporter = choose_transporter(world, unit);
            TransportRoute {
                transporter,
                pickup,
                dropoff,
                delivery: if transporter == UnitType::AirTransport {
                    super::delivery::DeliveryMode::Air
                } else {
                    super::delivery::DeliveryMode::Sea
                },
                bridge_sites: Vec::new(),
                factory: None,
            }
        }
    })
}

/// `TaskTransport::WillTransportNewClient` — free capacity of the transporter.
pub(crate) fn transport_has_room(
    world: &crate::game::GameState,
    team: TeamId,
    kind: &TaskKind,
) -> bool {
    let TaskKind::Transport {
        transporter_unit_type,
        move_tasks,
        ..
    } = kind
    else {
        return false;
    };

    let storage = world.team_units[team.0 as usize]
        .current_unit_values(*transporter_unit_type as u16)
        .get_attribute(ATTRIB_STORAGE)
        .max(1) as usize;

    move_tasks.len() < storage
}

/// The transporter's current cell, or the boarding cell it heads to.
pub(crate) fn transport_position(world: &crate::game::GameState, kind: &TaskKind) -> Option<Point> {
    let TaskKind::Transport {
        unit_transporter,
        task_move,
        ..
    } = kind
    else {
        return None;
    };

    if let Some(transporter) = unit_transporter {
        return world.unit(*transporter).map(|unit| unit.grid);
    }

    task_move.and_then(
        |id| match world.ai.task_manager.task(id).map(|task| &task.kind) {
            Some(TaskKind::Move(state)) => Some(state.transport_waypoint),
            _ => None,
        },
    )
}

/// Joins an existing `TaskTransport` of the team or creates one
/// (`TaskMove::FindTransport`, `taskmove.cpp:1399`).
pub(crate) fn transport_request(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    _unit: UnitId,
    transporter_type: Option<UnitType>,
    pickup: Point,
) -> Option<u32> {
    let transporter_type = transporter_type?;
    let team = header.team;

    let mut best: Option<(u32, i32)> = None;

    for task in ctx.tm.tasks() {
        if task.team != team || task.get_type() != TASK_TYPE_TRANSPORT {
            continue;
        }

        let TaskKind::Transport {
            transporter_unit_type,
            ..
        } = &task.kind
        else {
            continue;
        };

        if *transporter_unit_type != transporter_type
            || !transport_has_room(ctx.world, team, &task.kind)
        {
            continue;
        }

        let site = transport_position(ctx.world, &task.kind).unwrap_or(pickup);
        let distance = access::squared_distance(site, pickup);

        if best
            .map(|(_, best_distance)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((task.id, distance));
        }
    }

    if let Some((task_id, _)) = best {
        if let Some(task) = ctx.tm.task_mut(task_id) {
            if let TaskKind::Transport {
                move_tasks,
                task_move,
                ..
            } = &mut task.kind
            {
                if !move_tasks.contains(&header.id) {
                    move_tasks.push(header.id);
                }

                if task_move.is_none() {
                    *task_move = Some(header.id);
                }

                return Some(task_id);
            }
        }

        return None;
    }

    let priority = ctx.priority_of(header.id);
    let kind = TaskKind::transport(header.id, transporter_type);

    Some(ctx.append_task(team, None, priority, kind))
}
