//! AI logistics integration tests: delivery planning drives the construction of
//! transports, shipyards and bridges.
//!
//! Oracle: `taskassistmove.cpp` (proactive transport pool),
//! `taskmove.cpp` (`AttemptTransport`/`TranscribeTransportPath`),
//! `taskmanagebuildings.cpp` (`PlanNextBuildJob`, `BuildBridge`).
//! Analysis: `docs/analysis/logistics-transports.md`.

mod support;

use max_core::ai::task::{TASK_PRIORITY_ASSIST_MOVE, TASK_PRIORITY_MANAGE_BUILDINGS};
use max_core::ai::{TaskKind, TASK_PRIORITY_MOVE};
use max_core::enums::{
    CautionLevel, GameStateType, Opponent, Surface, TeamClan, UnitOrder, UnitOrderState, UnitType,
};
use max_core::geo::Point;
use max_core::map::Map;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use support::phase5::spawn;

/// Land on the west side (`x <= 15`), water in `16..=24`, land from `x = 25`.
fn channel_map() -> Map {
    let mut map = Map::new();

    for y in 0..max_core::geo::MAP_HEIGHT {
        for x in 0..max_core::geo::MAP_WIDTH {
            let surface = if (16..=24).contains(&x) {
                Surface::WATER
            } else {
                Surface::LAND
            };
            map.surface.set(x, y, surface);
        }
    }

    map
}

fn computer_state(map: Map) -> GameUniverse {
    let mut state = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    state.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Computer;
    state.teams_mut()[TeamId::RED.0 as usize].team_clan = TeamClan::CrimsonPath;
    state.team_units_table_mut()[TeamId::RED.0 as usize] =
        TeamUnits::with_clan(TeamClan::CrimsonPath);
    state.ai_mut().settings.opponent = Opponent::Average as u8;

    state
}

/// A land move whose cheapest mode is sea transport plans the missing factory
/// of that transport: the construction manager receives a `TaskCreateBuilding`
/// for the shipyard (`TaskManageBuildings::CreateBuilding`).
#[test]
fn a_sea_delivery_plans_the_missing_shipyard() {
    let mut state = computer_state(channel_map());

    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(Point::new(13, 8)),
    );

    // An own stationary structure gives the area map its placement bands; the
    // shipyard is a water building and is anchored near the base.
    spawn(
        &mut state,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(9, 10),
    );

    let tank = state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");

    let destination = Point::new(32, 10);
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MOVE,
        TaskKind::move_to(tank, destination, 0, CautionLevel::AvoidAllDamage),
    );

    let mut shipyard_task = false;

    for _ in 0..6 {
        state.manage_economy(TeamId::RED);
        state.ai_task_begin_turn(TeamId::RED);
        state.ai_remind_move_finished(tank, true);
        state.execute_reminders();

        for _ in 0..8 {
            state.tick();
            state.execute_reminders();
        }

        state.ai_task_end_turn(TeamId::RED);
        state.execute_reminders();

        state.set_game_state(GameStateType::EndTurn);
        let _ = state.finish_turn();

        shipyard_task = state
            .snapshot()
            .ai()
            .task_manager
            .tasks()
            .iter()
            .any(|task| {
                matches!(
                    &task.kind,
                    TaskKind::CreateBuilding { unit_type, .. } if *unit_type == UnitType::Shipyard
                )
            });

        if shipyard_task {
            break;
        }
    }

    assert!(
        shipyard_task,
        "the sea delivery mode must plan a shipyard for the transport"
    );
}

/// `TaskAssistMove::BeginTurn`: ten mobile land units against a standing air
/// plant order one `AIRTRANS` (10 + 10) / 20 = 1.
#[test]
fn assist_move_orders_an_air_transport_from_the_air_plant() {
    let mut state = computer_state(channel_map());

    // The air plant makes the air transport producible; the constructor census
    // of `TaskCreateBuilding` is not reached because only the order is checked.
    let air_plant = spawn(
        &mut state,
        UnitType::AirUnitsPlant,
        TeamId::RED,
        Point::new(8, 8),
    );
    state.unit_mut(air_plant).expect("air plant").orders = UnitOrder::PowerOn;

    for offset in 0..10 {
        spawn(
            &mut state,
            UnitType::Tank,
            TeamId::RED,
            Point::new(4 + offset * 2, 12),
        );
    }

    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_ASSIST_MOVE,
        TaskKind::AssistMove {
            transporters: Vec::new(),
        },
    );

    state.ai_task_begin_turn(TeamId::RED);
    state.execute_reminders();

    let ordered = state
        .snapshot()
        .ai()
        .task_manager
        .tasks()
        .iter()
        .any(|task| {
            matches!(
                &task.kind,
                TaskKind::CreateUnit { unit_type, .. } if *unit_type == UnitType::AirTransport
            )
        });

    assert!(
        ordered,
        "the assist-move pool must order an AIRTRANS for ten land units"
    );
}

/// A land move across a channel with an engineer available plans and issues
/// bridge construction (`TaskManageBuildings::BuildBridge`).
#[test]
fn an_attack_move_issues_bridge_construction_for_a_narrow_channel() {
    let mut state = computer_state(channel_map());

    let tank = state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(13, 10), 0)
        .expect("engineer");
    state.set_order(engineer, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);

    let destination = Point::new(32, 10);
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MOVE,
        TaskKind::move_to(tank, destination, 0, CautionLevel::AvoidAllDamage),
    );

    let mut bridge_task = false;

    for _ in 0..6 {
        state.manage_economy(TeamId::RED);
        state.ai_task_begin_turn(TeamId::RED);
        state.ai_remind_move_finished(tank, true);
        state.ai_remind_move_finished(engineer, true);
        state.execute_reminders();

        for _ in 0..8 {
            state.tick();
            state.execute_reminders();
        }

        state.ai_task_end_turn(TeamId::RED);
        state.execute_reminders();

        state.set_game_state(GameStateType::EndTurn);
        let _ = state.finish_turn();

        bridge_task = state
            .snapshot()
            .ai()
            .task_manager
            .tasks()
            .iter()
            .any(|task| {
                matches!(
                    &task.kind,
                    TaskKind::CreateBuilding { unit_type, .. } if *unit_type == UnitType::Bridge
                )
            });

        if bridge_task {
            break;
        }
    }

    assert!(
        bridge_task,
        "the delivery plan must order bridge construction across the channel"
    );
}

/// Without an engineer the bridge mode is not a candidate: the delivery plan
/// falls back to a sea transport request.
#[test]
fn a_land_move_without_an_engineer_requests_a_sea_transport() {
    let mut state = computer_state(channel_map());

    let tank = state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");

    let destination = Point::new(32, 10);
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MOVE,
        TaskKind::move_to(tank, destination, 0, CautionLevel::AvoidAllDamage),
    );

    let mut request = false;

    for _ in 0..4 {
        state.manage_economy(TeamId::RED);
        state.ai_task_begin_turn(TeamId::RED);
        state.ai_remind_move_finished(tank, true);
        state.execute_reminders();

        for _ in 0..8 {
            state.tick();
            state.execute_reminders();
        }

        state.ai_task_end_turn(TeamId::RED);
        state.execute_reminders();

        state.set_game_state(GameStateType::EndTurn);
        let _ = state.finish_turn();

        request = state
            .snapshot()
            .ai()
            .task_manager
            .tasks()
            .iter()
            .any(|task| {
                matches!(
                    &task.kind,
                    TaskKind::Transport {
                        transporter_unit_type: UnitType::SeaTransport,
                        ..
                    }
                )
            });

        if request {
            break;
        }
    }

    assert!(
        request,
        "without an engineer the delivery plan must request a sea transport"
    );
}
