//! Movement: `TaskMove`, `TaskMoveHome`, `TaskFindPath`,
//! `TaskSearchDestination`, `TaskRendezvous`, `TaskAssistMove`,
//! `TaskTransport`, `TaskDump`.
//!
//! Oracle: `taskmove.cpp/.hpp`, `taskmovehome.cpp/.hpp`, `taskfindpath.cpp/.hpp`,
//! `tasksearchdestination.cpp/.hpp`, `taskrendezvous.cpp/.hpp`,
//! `taskassistmove.cpp/.hpp`, `tasktransport.cpp/.hpp`, `taskdump.cpp/.hpp`.
//!
//! # Movement model
//!
//! In C++ `TaskMove` asynchronously requests a path (`TaskPathRequest` →
//! `TaskFindPath`), gets a `GroundPath` and issues an `ORDER_MOVE` with
//! the ready path. In max_core pathfinding is synchronous and deterministic
//! (`pathfinding::request_path` → `poll_results`), and the order machine
//! (`unit_order`) places the request and applies the result itself. Therefore `TaskMove`:
//!
//! 1. checks the distance (`minimum_distance`) — like `TaskMove::Search`;
//! 2. issues `ORDER_MOVE/INIT` with `move_to` (C++ — `ORDER_STATE_IN_PROGRESS` with
//!    a ready path; in the lockstep model this is equivalent, see `unit_order`);
//! 3. waits for `RemindMoveFinished` and repeats the order (`RetryMove`) until the unit
//!    arrives or is blocked;
//! 4. on completion notifies the parent with a [`TASKMOVE_RESULT_*`] code
//!    (C++ `result_callback`).
//!
//! # Transport model
//!
//! `TaskMove::AttemptTransport` (`taskmove.cpp:370`) splits a land move at the
//! water (`transport_route`): the passenger walks to the boarding cell
//! (`transport_waypoint`), waits in the transporter's hold and continues from the
//! drop-off cell (`passenger_destination`) after the release. `TaskTransport`
//! requests the transporter (`TaskObtainUnits`), picks the nearest client, drives
//! the transporter to the sea-side cell next to the boarding/drop-off cell, loads
//! (`ORDER_MOVE_TO_UNIT`) and unloads (`ORDER_ACTIVATE` + `move_to`, the
//! `TaskTransport_FinishTransport` path). The C++ `EventUnitLoaded`/
//! `EventUnitUnloaded` notifications do not exist in the port, so the hold state
//! is polled from `parent_unit`/the stored unit and the released passenger is
//! closed by `transport_cleanup_clients`.
//!
//! Delivery mode (`delivery`): the water crossing is costed as drive + bridge,
//! air transport or sea transport and the cheapest mode is used; the bridge
//! cells are ordered through `TaskCreateBuilding(Bridge)`. Zones
//! (`EventZoneCleared`) stay structural: they depend on `ZoneWalker` zone
//! clearing (P5/P7).

use crate::access;
use crate::enums::{CautionLevel, UnitOrder, UnitOrderState, UnitType};
use crate::geo::{PathStep, Point};
use crate::team::TeamId;
use crate::unit::{GroundPath, UnitId, UnitInfo, UnitListKind, UnitPath};
use crate::unit_values::ATTRIB_STORAGE;

use super::super::task::{
    task_remove_movement_tasks, task_retreat_from_danger, task_should_reserve_shot, TaskHeader,
    TASKMOVE_RESULT_ALREADY_IN_RANGE, TASKMOVE_RESULT_BLOCKED, TASKMOVE_RESULT_CANCELLED,
    TASKMOVE_RESULT_SUCCESS, TASK_PRIORITY_MOVE, TASK_TYPE_TRANSPORT,
};
use super::{TaskCtx, TaskKind};
mod delivery;
mod lifecycle;
mod move_orders;
mod move_turn;
mod queries;
mod transport_base;
mod transport_cargo;
mod transport_clients;

pub use self::lifecycle::add_unit;
pub use self::lifecycle::check_reactions;
pub use self::lifecycle::child_complete;
pub use self::lifecycle::end_turn;
pub use self::lifecycle::event_cargo_transfer;
pub use self::lifecycle::event_enemy_unit_spotted;
pub use self::lifecycle::event_unit_destroyed;
pub use self::lifecycle::event_unit_loaded;
pub use self::lifecycle::event_unit_unloaded;
pub use self::lifecycle::exchange_operator;
pub use self::lifecycle::execute;
pub use self::lifecycle::move_finished;
pub use self::lifecycle::remove_self;
pub use self::lifecycle::remove_unit;
pub(crate) use self::move_orders::home_site;
pub(crate) use self::move_orders::move_execute;
pub(crate) use self::move_orders::move_finished_self;
pub(crate) use self::move_orders::move_remove_unit;
pub(crate) use self::move_orders::move_search;
pub use self::move_turn::begin_turn;
pub(crate) use self::move_turn::find_path_run;
pub use self::move_turn::init;
pub(crate) use self::move_turn::move_end_turn;
pub(crate) use self::move_turn::move_home_end_turn;
pub(crate) use self::move_turn::rendezvous_end_turn;
pub(crate) use self::move_turn::search_destination_end_turn;
pub(crate) use self::queries::assist_move_is_unit_usable;
pub use self::queries::MOVE_RESULTS;
pub(crate) use self::transport_base::can_stand;
pub(crate) use self::transport_base::is_inside_map;
pub(crate) use self::transport_base::is_land_passenger;
pub(crate) use self::transport_base::is_transporter_type;
pub(crate) use self::transport_base::transport_request;
pub(crate) use self::transport_base::transport_route;
pub(crate) use self::transport_cargo::transport_add_unit;
pub(crate) use self::transport_cargo::transport_end_turn;
pub(crate) use self::transport_cargo::transport_execute;
pub(crate) use self::transport_cargo::transport_init;
pub(crate) use self::transport_cargo::transport_move_finished;
pub(crate) use self::transport_cargo::transport_remove_self;
pub(crate) use self::transport_cargo::transport_remove_unit;
pub(crate) use self::transport_clients::client_plan;
pub(crate) use self::transport_clients::find_dropoff;
pub(crate) use self::transport_clients::passenger_in_hold;
pub(crate) use self::transport_clients::transport_choose_client;
pub(crate) use self::transport_clients::transport_cleanup_clients;
pub(crate) use self::transport_clients::transport_client_registered;
pub(crate) use self::transport_clients::transporter_stop_site;

#[cfg(test)]
mod transport_tests {
    use super::*;
    use crate::enums::Surface;
    use crate::enums::TeamClan;
    use crate::game::GameState;
    use crate::geo::{MAP_HEIGHT, MAP_WIDTH};
    use crate::team::TeamUnits;

    /// Land on the west side (`x <= 15`), water in `16..=24`, land from `x = 25`.
    fn channel_state() -> GameState {
        let mut state = GameState::new();
        state.team_units[TeamId::RED.0 as usize] = TeamUnits::with_clan(TeamClan::Random);

        for y in 0..MAP_HEIGHT {
            for x in 0..MAP_WIDTH {
                let surface = if (16..=24).contains(&x) {
                    Surface::WATER
                } else {
                    Surface::LAND
                };
                state.map.surface.set(x, y, surface);
            }
        }

        state
    }

    fn unit_at(state: &mut GameState, unit_type: UnitType, site: Point) -> UnitInfo {
        let id = state
            .spawn_unit(unit_type, TeamId::RED, site, 0)
            .expect("unit spawned");
        state.unit(id).expect("unit").clone()
    }

    /// `TranscribeTransportPath`: the boarding cell is the last land cell in
    /// front of the water, the drop-off cell the first land cell behind it.
    #[test]
    fn transport_route_splits_a_land_move_at_the_channel() {
        let mut state = channel_state();
        let tank = unit_at(&mut state, UnitType::Tank, Point::new(10, 10));

        let route = transport_route(&state, &state.ai.task_manager, &tank, Point::new(32, 10))
            .expect("transport route");

        assert_eq!(route.pickup, Point::new(15, 10));
        assert_eq!(route.dropoff, Point::new(25, 10));
        assert_eq!(route.transporter, UnitType::SeaTransport);
    }

    /// An infantry man boards the APC when the team owns one and nobody watches.
    #[test]
    fn transport_route_uses_the_apc_for_infantry_when_it_is_available() {
        let mut state = channel_state();
        let _apc = unit_at(
            &mut state,
            UnitType::ArmouredPersonnelCarrier,
            Point::new(13, 10),
        );
        let infantry = unit_at(&mut state, UnitType::Infantry, Point::new(10, 10));

        let route = transport_route(
            &state,
            &state.ai.task_manager,
            &infantry,
            Point::new(32, 10),
        )
        .expect("transport route");

        assert_eq!(route.transporter, UnitType::ArmouredPersonnelCarrier);
    }

    /// A ground detour around the water makes the transporter unnecessary
    /// (`AttemptTransport` runs only after a failed full path search).
    #[test]
    fn transport_route_is_none_when_land_connects_the_points() {
        let mut state = channel_state();

        // Close the channel above and below the straight route: the tank walks
        // around the pond.
        for y in 0..MAP_HEIGHT {
            for x in 16..=24 {
                if !(9..=11).contains(&y) {
                    state.map.surface.set(x, y, Surface::LAND);
                }
            }
        }

        let tank = unit_at(&mut state, UnitType::Tank, Point::new(10, 10));

        assert_eq!(
            transport_route(&state, &state.ai.task_manager, &tank, Point::new(32, 10)),
            None
        );
    }

    /// Units that can enter water themselves and aircraft never request a sea
    /// transporter (`AttemptTransport`).
    #[test]
    fn transport_route_is_none_without_a_water_gap() {
        let mut state = channel_state();
        let tank = unit_at(&mut state, UnitType::Tank, Point::new(10, 10));

        assert_eq!(
            transport_route(&state, &state.ai.task_manager, &tank, Point::new(14, 10)),
            None
        );
    }

    /// `TaskMove::AttemptTransport`: `GetLandType() & SURFACE_TYPE_WATER`.
    #[test]
    fn only_land_bound_units_are_passengers() {
        let mut state = channel_state();

        let tank = unit_at(&mut state, UnitType::Tank, Point::new(10, 10));
        assert!(is_land_passenger(&tank));

        let ferry = unit_at(&mut state, UnitType::SeaTransport, Point::new(20, 10));
        assert!(!is_land_passenger(&ferry));

        let apc = unit_at(
            &mut state,
            UnitType::ArmouredPersonnelCarrier,
            Point::new(12, 12),
        );
        assert!(!is_land_passenger(&apc));

        let plane = unit_at(&mut state, UnitType::Fighter, Point::new(13, 13));
        assert!(!is_land_passenger(&plane));
    }
}
