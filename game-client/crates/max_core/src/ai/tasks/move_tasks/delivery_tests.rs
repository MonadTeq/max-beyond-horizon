//! Unit tests for the delivery-mode cost model and the bridge orders.

use super::super::transport_base::TransportRoute;
use super::*;
use crate::enums::{Surface, TeamClan};
use crate::game::GameState;
use crate::geo::{MAP_HEIGHT, MAP_WIDTH};
use crate::team::TeamUnits;

/// Land everywhere except a water channel in the given x range.
fn channel_state(water: std::ops::RangeInclusive<i16>) -> GameState {
    let mut state = GameState::new();
    state.team_units[TeamId::RED.0 as usize] = TeamUnits::with_clan(TeamClan::Random);

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let surface = if water.contains(&x) {
                Surface::WATER
            } else {
                Surface::LAND
            };
            state.map.surface.set(x, y, surface);
        }
    }

    state
}

fn spawn(state: &mut GameState, unit_type: UnitType, site: Point) -> UnitInfo {
    let id = state
        .spawn_unit(unit_type, TeamId::RED, site, 0)
        .expect("unit spawned");
    state.unit(id).expect("unit").clone()
}

fn route_for(state: &GameState, unit: &UnitInfo, destination: Point) -> Option<TransportRoute> {
    transport_route(state, &state.ai.task_manager, unit, destination)
}

/// A narrow gap with an engineer and an owned shipyard: the bridge raw cost
/// (2 raw per cell) is below building a sea transport (12 raw).
#[test]
fn delivery_plan_prefers_a_bridge_for_a_narrow_gap() {
    let mut state = channel_state(16..=19);
    let tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));
    let _engineer = spawn(&mut state, UnitType::Engineer, Point::new(14, 10));
    let _shipyard = spawn(&mut state, UnitType::Shipyard, Point::new(10, 12));

    let route = route_for(&state, &tank, Point::new(24, 10)).expect("route");

    assert_eq!(route.delivery, DeliveryMode::Bridge);
    assert_eq!(
        route.bridge_sites.len(),
        4,
        "all four water cells need a bridge"
    );
}

/// A wide gap with the same owned shipyard: the sea transport (reusable, 12
/// raw) beats the per-cell bridge cost.
#[test]
fn delivery_plan_prefers_sea_transport_for_a_wide_gap() {
    let mut state = channel_state(16..=35);
    let tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));
    let _engineer = spawn(&mut state, UnitType::Engineer, Point::new(14, 10));
    let _shipyard = spawn(&mut state, UnitType::Shipyard, Point::new(10, 12));

    let route = route_for(&state, &tank, Point::new(42, 10)).expect("route");

    assert_eq!(route.delivery, DeliveryMode::Sea);
    assert_eq!(route.transporter, UnitType::SeaTransport);
}

/// With both transports owned, the faster air transport wins the travel part
/// of the score (no build cost either way).
#[test]
fn delivery_plan_prefers_the_owned_air_transport() {
    let mut state = channel_state(16..=24);
    let tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));
    let _air = spawn(&mut state, UnitType::AirTransport, Point::new(14, 10));
    let _sea = spawn(&mut state, UnitType::SeaTransport, Point::new(20, 10));

    let route = route_for(&state, &tank, Point::new(32, 10)).expect("route");

    assert_eq!(route.delivery, DeliveryMode::Air);
    assert_eq!(route.transporter, UnitType::AirTransport);
}

/// Without a sea transport, a shipyard or a manager, building a bridge is the
/// only costed mode even for a wide gap.
#[test]
fn delivery_plan_falls_back_to_bridges_when_no_ferry_can_be_produced() {
    let mut state = channel_state(16..=35);
    let tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));
    let _engineer = spawn(&mut state, UnitType::Engineer, Point::new(14, 10));

    let route = route_for(&state, &tank, Point::new(42, 10)).expect("route");

    assert_eq!(route.delivery, DeliveryMode::Bridge);
    assert_eq!(route.bridge_sites.len(), 20, "every water cell is ordered");
}

/// A team with a construction manager but no air plant and no air transport:
/// the air delivery plan carries the missing `AIRPLT` factory.
#[test]
fn air_delivery_plan_requests_the_missing_air_plant() {
    let mut state = channel_state(16..=24);
    let _tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));

    state.ai_append_task(
        TeamId::RED,
        None,
        crate::ai::task::TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(Point::new(13, 8)),
    );

    let plan = super::air_plan(
        &state,
        &state.ai.task_manager,
        TeamId::RED,
        Point::new(15, 10),
        Point::new(25, 10),
    )
    .expect("air plan");

    assert_eq!(plan.factory, Some(UnitType::AirUnitsPlant));
    assert!(plan.raw_cost > 0, "the plant and transport are not owned");
    assert!(plan.build_turns > 0);
}

/// The fixed bridge sites are ordered one per cell and deduplicated.
#[test]
fn bridge_orders_are_issued_once_per_cell() {
    use crate::ai::task::TaskHeader;

    let mut state = channel_state(16..=19);
    let tank = spawn(&mut state, UnitType::Tank, Point::new(10, 10));
    let _engineer = spawn(&mut state, UnitType::Engineer, Point::new(14, 10));

    let route = route_for(&state, &tank, Point::new(24, 10)).expect("route");
    let header = TaskHeader {
        id: 999,
        team: TeamId::RED,
        base_priority: TASK_PRIORITY_MOVE,
        parent: None,
        needs_processing: true,
    };

    let mut manager = crate::ai::task_manager::TaskManager::new();
    let issued = {
        let mut ctx = TaskCtx::new(&mut manager, &mut state);
        request_bridges(&mut ctx, header, &route.bridge_sites)
    };
    let issued_again = {
        let mut ctx = TaskCtx::new(&mut manager, &mut state);
        request_bridges(&mut ctx, header, &route.bridge_sites)
    };

    assert_eq!(issued, 4, "one bridge order per crossing cell");
    assert_eq!(issued_again, 0, "existing bridge plans are not duplicated");

    let planned = manager
        .tasks()
        .iter()
        .filter(|task| {
            matches!(
                &task.kind,
                TaskKind::CreateBuilding { unit_type, .. } if *unit_type == UnitType::Bridge
            )
        })
        .count();
    assert_eq!(planned, 4);
}
