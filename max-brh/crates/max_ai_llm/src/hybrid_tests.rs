//! Unit tests of the hybrid (§5.4): plan execution, caps, and the driver composition.

use std::sync::Arc;

use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, OrderPayload};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use crate::config::{LlmMode, LlmSettings, ProviderConfig};
use crate::http::{MockResponse, MockTransport};
use crate::hybrid::{DeterministicMicro, HybridDriver, MicroScript, MicroSettings, StrategyPlan};
use crate::reply::{ReplySettings, ToolIntent};
use max_drivers::{DriverConfig, DriverPhase, DriverSignal, PlayerDriver};

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(4);
    universe.set_rng_seed(11);

    for x in 20..24 {
        universe
            .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(x, 20), 0)
            .expect("a tank");
    }

    universe
}

fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot")
}

fn plan(goals: Vec<ToolIntent>) -> StrategyPlan {
    StrategyPlan::from_intents(goals, 4)
}

fn move_goal(unit: u16, x: i16) -> ToolIntent {
    ToolIntent::Move {
        unit,
        to: Point::new(x, 22),
    }
}

#[test]
fn the_micro_issues_a_few_orders_per_poll_and_never_repeats_a_unit() {
    let universe = world();
    let observation = view(&universe);
    let mut micro = DeterministicMicro::new(MicroSettings {
        orders_per_poll: 2,
        orders_per_turn: 8,
    });

    micro.begin_turn(&observation);

    let plan = plan(vec![move_goal(1, 22), move_goal(2, 22), move_goal(1, 30)]);

    let first = micro.tick(&plan, &observation);

    assert_eq!(first.commands.len(), 2, "the poll cap");
    assert!(!first.done, "the plan is not finished yet");

    let second = micro.tick(&plan, &observation);

    assert!(
        second.commands.is_empty(),
        "unit 1 is already ordered, unit 2 too, and the plan is consumed"
    );
    assert!(second.done || second.commands.is_empty());

    let units: Vec<u16> = first
        .commands
        .iter()
        .filter_map(|command| match command {
            Command::Order(packet) => Some(packet.unit.0),
            _ => None,
        })
        .collect();

    assert_eq!(units, vec![1, 2]);
}

#[test]
fn the_micro_skips_goals_whose_unit_vanished() {
    let universe = world();
    let observation = view(&universe);
    let mut micro = DeterministicMicro::default();

    micro.begin_turn(&observation);

    let outcome = micro.tick(
        &plan(vec![move_goal(99, 22), move_goal(1, 22)]),
        &observation,
    );

    assert_eq!(outcome.skipped, 1, "unit 99 is not in the observation");
    assert_eq!(outcome.commands.len(), 1);
}

#[test]
fn the_micro_honours_the_per_turn_budget() {
    let universe = world();
    let observation = view(&universe);
    let mut micro = DeterministicMicro::new(MicroSettings {
        orders_per_poll: 10,
        orders_per_turn: 2,
    });

    micro.begin_turn(&observation);

    let goals = (1..=4).map(|unit| move_goal(unit, 22)).collect();
    let outcome = micro.tick(&plan(goals), &observation);

    assert_eq!(outcome.commands.len(), 2);
    assert!(outcome.done, "the turn budget ends the plan");
}

#[test]
fn the_micro_rebuilds_the_same_packet_the_adapter_would_issue() {
    let universe = world();
    let observation = view(&universe);
    let mut micro = DeterministicMicro::default();

    micro.begin_turn(&observation);

    let outcome = micro.tick(&plan(vec![move_goal(1, 22)]), &observation);
    let Command::Order(packet) = &outcome.commands[0] else {
        panic!("a move is packet 08");
    };
    let OrderPayload::P3(p3) = &packet.payload else {
        panic!("ORDER_MOVE is processor 3");
    };

    assert_eq!(p3.p2.p1.order, UnitOrder::Move);
    assert_eq!(p3.move_to, Point::new(22, 22));
}

fn hybrid_settings(base_url: &str) -> LlmSettings {
    LlmSettings {
        provider: ProviderConfig {
            base_url: base_url.to_string(),
            model: "hybrid-model".to_string(),
            api_key: String::new(),
            request_timeout_ms: 500,
            retry_backoff_ms: 1,
            ..ProviderConfig::default()
        },
        mode: LlmMode::Hybrid,
        request_deadline_polls: 50,
        ..LlmSettings::default()
    }
}

fn completion(calls: &[(&str, &str)]) -> String {
    let tool_calls: Vec<serde_json::Value> = calls
        .iter()
        .map(|(name, arguments)| {
            serde_json::json!({
                "id": "call",
                "type": "function",
                "function": {"name": name, "arguments": arguments}
            })
        })
        .collect();

    serde_json::json!({
        "choices": [{"message": {"role": "assistant", "content": null, "tool_calls": tool_calls}}]
    })
    .to_string()
}

#[test]
fn the_hybrid_driver_turns_the_plan_into_orders_over_several_polls() {
    let mut universe = world();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("move", r#"{"unit":1,"to":[22,22]}"#),
        ("move", r#"{"unit":2,"to":[23,22]}"#),
        ("attack", r#"{"unit":3,"target_unit":999}"#),
    ]))]));
    let mut driver = HybridDriver::with_transport(
        hybrid_settings("http://127.0.0.1:9/v1"),
        transport,
        "llm.hybrid.test",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the hybrid installs");

    let mut observation = view(&universe);
    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &observation);

    let mut commands = Vec::new();
    let mut signal = None;

    for _ in 0..30 {
        observation = view(&universe);
        commands.extend(driver.poll(&observation));

        if let Some(reached) = driver.signal() {
            signal = Some(reached);
            break;
        }

        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    assert_eq!(
        commands.len(),
        2,
        "two legal goals, the unknown enemy is dropped"
    );
    assert_eq!(signal, Some(DriverSignal::EndTurn));
    assert_eq!(
        driver.plan().goals().len(),
        2,
        "the invalid attack never entered the plan"
    );
    assert_eq!(driver.stats().rejected_calls, 1);
}

#[test]
fn the_hybrid_driver_closes_the_turn_when_the_model_returns_no_goal() {
    let mut universe = world();
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("end_turn", "{}"),
    ]))]));
    let mut driver = HybridDriver::with_transport(
        hybrid_settings("http://127.0.0.1:9/v1"),
        transport,
        "llm.hybrid.empty",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the hybrid installs");

    universe.begin_local_round();
    let mut observation = view(&universe);
    driver.on_phase(DriverPhase::TurnStart, &observation);

    let mut signal = None;

    for _ in 0..30 {
        observation = view(&universe);
        let _ = driver.poll(&observation);

        if let Some(reached) = driver.signal() {
            signal = Some(reached);
            break;
        }

        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    assert_eq!(signal, Some(DriverSignal::EndTurn));
    assert!(driver.plan().is_empty());
    assert_eq!(driver.stats().replies, 1);
}

#[test]
fn the_plan_is_data_of_the_turn() {
    let empty = StrategyPlan::new(3);

    assert!(empty.is_empty());
    assert_eq!(empty.turn(), 3);

    let plan = StrategyPlan::from_intents(vec![ToolIntent::Stop { unit: 1 }], 3);

    assert_eq!(plan.goals().len(), 1);
    assert_eq!(plan.turn(), 3);
    let _ = ReplySettings::default();
}
