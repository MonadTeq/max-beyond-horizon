//! Unit tests of the LLM driver: manifest, configuration, the TB batch, deadlines, chat.

use std::sync::Arc;
use std::time::{Duration, Instant};

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::input::Command;
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_drivers::{DriverConfig, DriverKind, DriverPhase, DriverSignal, Fairness, PlayerDriver};

use crate::config::{LlmMode, LlmSettings, ProviderConfig, ReasoningEffort};
use crate::driver::{llm_manifest, LlmDriver, LLM_DRIVER_ID};
use crate::http::{MockResponse, MockTransport, TransportError};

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
    universe.set_turn_counter(2);
    universe.set_rng_seed(3);

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("a tank");

    universe
}

fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot")
}

fn settings() -> LlmSettings {
    LlmSettings {
        provider: ProviderConfig {
            base_url: "http://127.0.0.1:9/v1".to_string(),
            model: "test-model".to_string(),
            api_key: String::new(),
            request_timeout_ms: 500,
            retry_backoff_ms: 1,
            ..ProviderConfig::default()
        },
        mode: LlmMode::TurnBased,
        request_deadline_polls: 60,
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
        "choices": [{"message": {"role": "assistant", "content": null, "tool_calls": tool_calls}}],
        "usage": {"prompt_tokens": 300, "completion_tokens": 40, "total_tokens": 340}
    })
    .to_string()
}

/// One completion that carries a thinking trace next to its tool calls.
fn reasoning_completion(reasoning: &str, calls: &[(&str, &str)], reasoning_tokens: u32) -> String {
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
        "choices": [{
            "message": {
                "role": "assistant",
                "content": null,
                "reasoning_content": reasoning,
                "tool_calls": tool_calls
            }
        }],
        "usage": {
            "prompt_tokens": 300,
            "completion_tokens": 40,
            "total_tokens": 340,
            "completion_tokens_details": {"reasoning_tokens": reasoning_tokens}
        }
    })
    .to_string()
}

/// [`settings`] with the per-slot reasoning mode of the owner decision 2026-12-02.
fn reasoning_settings(show_reasoning: bool, max_reasoning_tokens_per_turn: usize) -> LlmSettings {
    let mut settings = settings();

    settings.provider.show_reasoning = show_reasoning;
    settings.provider.reasoning_effort = ReasoningEffort::High;
    settings.budget.max_reasoning_tokens_per_turn = max_reasoning_tokens_per_turn;

    settings
}

fn driver_with(settings: LlmSettings, transport: Arc<MockTransport>) -> LlmDriver {
    let mut driver = LlmDriver::with_transport(settings, transport, "llm.unit-test");

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");

    driver
}

/// Polls until `stop` holds or the budget expires; returns the commands and the signal.
fn poll_until<F>(
    driver: &mut LlmDriver,
    view: &PlayerView,
    stop: F,
) -> (Vec<Command>, Option<DriverSignal>)
where
    F: Fn(&mut LlmDriver) -> bool,
{
    let mut commands = Vec::new();

    for _ in 0..100 {
        commands.extend(driver.poll(view));

        if let Some(signal) = driver.signal() {
            return (commands, Some(signal));
        }

        if stop(driver) {
            break;
        }

        std::thread::sleep(Duration::from_millis(3));
    }

    (commands, None)
}

#[test]
fn the_manifest_declares_an_llm_driver() {
    let manifest = llm_manifest("llm.test-model", "test-model");

    assert_eq!(manifest.kind, DriverKind::Llm);
    assert_eq!(
        manifest.fairness,
        Fairness::Fair,
        "the LLM sees fog of war only"
    );
    assert_eq!(manifest.api_min, max_drivers::DRIVER_API_VERSION);
    assert_eq!(manifest.api_max, max_drivers::DRIVER_API_VERSION);
    assert!(manifest.id.starts_with("llm."));
    assert_eq!(
        manifest.name, "test-model",
        "the owner decision: the player is the model"
    );
    assert!(manifest
        .capabilities
        .commands
        .contains(&max_core::input::PacketKind::Chat));

    assert_eq!(LlmDriver::new().manifest().id, LLM_DRIVER_ID);
}

#[test]
fn the_manifest_id_survives_a_model_name_with_separators() {
    let driver = LlmDriver::with_settings(LlmSettings {
        provider: ProviderConfig {
            model: "vendor/model:tag".to_string(),
            base_url: "http://127.0.0.1:9/v1".to_string(),
            ..ProviderConfig::default()
        },
        ..LlmSettings::default()
    });

    assert_eq!(driver.manifest().id, "llm.vendor-model-tag");

    let red = LlmDriver::with_settings_for_slot(
        LlmSettings {
            provider: ProviderConfig {
                model: "same-model".to_string(),
                base_url: "http://127.0.0.1:9/v1".to_string(),
                ..ProviderConfig::default()
            },
            ..LlmSettings::default()
        },
        TeamId::GREEN,
    );

    assert_eq!(red.manifest().id, "llm.same-model.green");
}

#[cfg(not(feature = "tls"))]
#[test]
fn an_https_provider_is_refused_without_the_tls_build() {
    let mut driver = LlmDriver::new();
    let error = driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect_err("the default build is plaintext only");

    assert!(
        matches!(&error, max_drivers::DriverError::Rejected(message) if message.contains("tls")),
        "got {error}"
    );
}

#[test]
fn an_empty_provider_is_refused_with_a_reason() {
    let settings = LlmSettings {
        provider: ProviderConfig {
            base_url: String::new(),
            ..ProviderConfig::default()
        },
        ..LlmSettings::default()
    };
    let mut driver =
        LlmDriver::with_transport(settings, Arc::new(MockTransport::default()), "llm.empty");
    let error = driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect_err("no endpoint, no driver");

    assert!(error.to_string().contains("base_url"), "got {error}");
}

#[test]
fn a_turn_based_turn_returns_the_batch_and_closes() {
    let mut universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("move", r#"{"unit":1,"to":[24,20]}"#),
        ("chat", r#"{"text":"good luck"}"#),
        ("end_turn", "{}"),
    ]))]));
    let mut driver = driver_with(settings(), transport.clone());

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let (commands, signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(signal, Some(DriverSignal::EndTurn));
    assert_eq!(commands.len(), 2, "a move and the chat line: {commands:?}");
    assert!(matches!(commands[0], Command::Order(_)));
    assert!(matches!(commands[1], Command::Chat(_)));

    let stats = driver.stats();

    assert_eq!(stats.turns, 1);
    assert_eq!(stats.jobs, 1);
    assert_eq!(stats.replies, 1);
    assert_eq!(stats.accepted_commands, 2);
    assert_eq!(stats.chat_lines, 1);
    assert_eq!(stats.reported_input_tokens, 300);
    assert!(stats.last_prompt_tokens > 0);

    let prompt = driver.last_prompt().expect("the prompt was compacted");

    assert!(prompt.texture.contains("# M.A.X."));
    assert!(prompt.texture.contains("u1 TANK @20,20"));
    assert_eq!(transport.request_count(), 1);

    let sent = &transport.requests()[0];

    assert!(sent.body.contains("\"model\":\"test-model\""));
    assert!(
        !sent.body.contains("\"api_key\""),
        "the key never reaches the prompt"
    );
}

#[test]
fn a_prompt_over_the_turn_budget_passes_instead_of_spending() {
    let mut universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        completion(&[]),
    )]));
    let mut driver = LlmDriver::with_transport(
        LlmSettings {
            prompt: crate::config::PromptSettings {
                max_input_tokens: 12,
                ..crate::config::PromptSettings::default()
            },
            ..settings()
        },
        transport.clone(),
        "llm.budget",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let commands = driver.poll(&view);

    assert!(commands.is_empty());
    assert_eq!(driver.signal(), Some(DriverSignal::Pass));
    assert_eq!(driver.stats().passes, 1);
    assert_eq!(transport.request_count(), 0, "no tokens may be spent");
}

#[test]
fn a_timeout_outcome_fails_the_driver() {
    let universe = world();
    let view = view(&universe);
    let mock = MockTransport::default();

    for _ in 0..3 {
        mock.push_error(TransportError::Timeout);
    }

    let mut driver = driver_with(settings(), Arc::new(mock));

    driver.on_phase(DriverPhase::TurnStart, &view);

    let _ = poll_until(&mut driver, &view, |driver| driver.status().is_failed());

    assert!(driver.status().is_failed());
    assert!(driver.stats().timeouts >= 1);
    assert!(
        driver.poll(&view).is_empty(),
        "a failed driver emits nothing"
    );
}

#[test]
fn a_turn_without_a_reply_fails_on_the_host_poll_deadline() {
    let universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("end_turn", "{}"),
    ]))
    .with_delay(Duration::from_millis(400))]));
    let mut driver = LlmDriver::with_transport(
        LlmSettings {
            request_deadline_polls: 2,
            ..settings()
        },
        transport,
        "llm.deadline",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");

    driver.on_phase(DriverPhase::TurnStart, &view);

    for _ in 0..6 {
        let _ = driver.poll(&view);
    }

    assert!(
        driver.status().is_failed(),
        "the turn deadline must fire while the worker still waits"
    );

    match driver.status() {
        max_drivers::DriverStatus::Failed { message } => {
            assert!(message.contains("deadline"), "{message}");
        }
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn shutdown_does_not_hang_on_a_worker() {
    let universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
        ("end_turn", "{}"),
    ]))
    .with_delay(Duration::from_millis(300))]));
    let mut driver = driver_with(settings(), transport);

    driver.on_phase(DriverPhase::TurnStart, &view);

    let started = Instant::now();
    driver.shutdown();

    assert!(
        started.elapsed() < Duration::from_secs(2),
        "shutdown joined a finishing worker, it did not hang"
    );
    assert!(!driver.status().is_failed());
}

#[test]
fn a_new_turn_starts_from_a_clean_batch() {
    let mut universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![
        MockResponse::json(completion(&[("move", r#"{"unit":1,"to":[24,20]}"#)])),
        MockResponse::json(completion(&[("stop", r#"{"unit":1}"#)])),
    ]));
    let mut driver = driver_with(settings(), transport.clone());

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);
    let (first, first_signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(first_signal, Some(DriverSignal::EndTurn));
    driver.on_phase(DriverPhase::TurnEnd, &view);

    driver.on_phase(DriverPhase::TurnStart, &view);
    let (second, second_signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(second_signal, Some(DriverSignal::EndTurn));
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1, "the previous batch is not repeated");
    assert!(matches!(second[0], Command::Order(_)));
    assert_eq!(driver.stats().turns, 2);
}

/// Owner decision 2026-12-02 (a): a reply that carries both `reasoning_content`
/// and `tool_calls` still turns **only the tool calls** into commands; the trace goes
/// to the report (and, through the host, to the game log).
#[test]
fn reasoning_and_tool_calls_keep_the_commands_from_the_tool_calls_only() {
    let mut universe = world();
    let view = view(&universe);
    let trace = "The tank should move east; the factory is safe.";
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        reasoning_completion(
            trace,
            &[("move", r#"{"unit":1,"to":[24,20]}"#), ("end_turn", "{}")],
            30,
        ),
    )]));
    let mut driver = driver_with(reasoning_settings(true, 256), transport.clone());

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let (commands, signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(signal, Some(DriverSignal::EndTurn));
    assert_eq!(
        commands.len(),
        1,
        "the trace is diagnostics, not an order: {commands:?}"
    );
    assert!(
        matches!(commands[0], Command::Order(_)),
        "the single command comes from `move`: {commands:?}"
    );

    let report = driver.report().expect("the adapter reports its accounting");

    assert_eq!(report.reasoning.as_deref(), Some(trace));
    assert_eq!(report.reasoning_tokens, 30);
    assert_eq!(driver.stats().reported_reasoning_tokens, 30);
    assert_eq!(driver.stats().reasoning_overruns, 0);
    assert_eq!(driver.stats().rejected_calls, 0);

    let sent = &transport.requests()[0];
    let body: serde_json::Value =
        serde_json::from_str(&sent.body).expect("the request body is JSON");

    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["reasoning_effort"], "high");
    assert!(
        body.get("temperature").is_none(),
        "thinking mode does not send the ignored sampler: {}",
        sent.body
    );
}

/// Owner decision 2026-12-02 (b): `show_reasoning = false` sends no thinking
/// directive and ignores a trace the provider returns anyway.
#[test]
fn a_slot_without_show_reasoning_sends_no_thinking_and_ignores_the_trace() {
    let mut universe = world();
    let view = view(&universe);
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        reasoning_completion(
            "I thought about it, but the slot did not ask.",
            &[("move", r#"{"unit":1,"to":[24,20]}"#)],
            30,
        ),
    )]));
    let mut driver = driver_with(reasoning_settings(false, 256), transport.clone());

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let (commands, signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(signal, Some(DriverSignal::EndTurn));
    assert_eq!(commands.len(), 1, "the orders still flow: {commands:?}");

    let report = driver.report().expect("the adapter reports its accounting");

    assert!(
        report.reasoning.is_none(),
        "the trace is ignored when the slot does not enable show_reasoning"
    );
    assert_eq!(
        driver.stats().reasoning_only_passes,
        0,
        "ignoring the trace must not change the turn shape"
    );

    let sent = &transport.requests()[0];
    let body: serde_json::Value =
        serde_json::from_str(&sent.body).expect("the request body is JSON");

    assert!(body.get("thinking").is_none(), "{}", sent.body);
    assert!(body.get("reasoning_effort").is_none(), "{}", sent.body);
    assert_eq!(body["temperature"], 0.0, "the plain request keeps §5.3");
}

/// Owner decision 2026-12-02 (c): an overrun of the reasoning budget truncates the
/// trace and passes the turn — the batch is not issued and no further request is
/// spent.
#[test]
fn a_reasoning_overrun_truncates_the_trace_and_passes_the_turn() {
    let mut universe = world();
    let view = view(&universe);
    let trace = "thinking ".repeat(50); // 450 characters, far over 16 tokens
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        reasoning_completion(&trace, &[("move", r#"{"unit":1,"to":[24,20]}"#)], 500),
    )]));
    let mut driver = driver_with(reasoning_settings(true, 16), transport.clone());

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let (commands, signal) = poll_until(&mut driver, &view, |_| false);

    assert_eq!(signal, Some(DriverSignal::Pass));
    assert!(
        commands.is_empty(),
        "an over-budget batch is not issued: {commands:?}"
    );

    let report = driver.report().expect("the adapter reports its accounting");
    let shown = report.reasoning.expect("the truncated trace is kept");

    assert!(
        shown.chars().count() <= 16 * crate::client::REASONING_CHARS_PER_TOKEN,
        "the trace is truncated to the budget: {} chars",
        shown.chars().count()
    );
    assert!(shown.ends_with('…'), "truncation is visible: {shown:?}");
    assert_eq!(driver.stats().reasoning_overruns, 1);
    assert_eq!(
        transport.request_count(),
        1,
        "the overrun costs no further request; the ladder closes the turn"
    );
}

/// Owner decision 2026-12-02 (d): a reply with reasoning but no `content` and no
/// `tool_calls` is a Pass without commands, not an empty batch.
#[test]
fn a_reply_with_reasoning_only_passes_without_commands() {
    let mut universe = world();
    let view = view(&universe);
    let trace = "I need more information before acting.";
    let transport = Arc::new(MockTransport::new(vec![MockResponse::json(
        reasoning_completion(trace, &[], 12),
    )]));
    let mut driver = driver_with(reasoning_settings(true, 256), transport);

    universe.begin_local_round();
    driver.on_phase(DriverPhase::TurnStart, &view);

    let (commands, signal) = poll_until(&mut driver, &view, |_| false);

    assert!(
        commands.is_empty(),
        "there is no command to issue: {commands:?}"
    );
    assert_eq!(signal, Some(DriverSignal::Pass));
    assert_eq!(driver.stats().reasoning_only_passes, 1);
    assert_eq!(
        driver.report().and_then(|report| report.reasoning),
        Some(trace.to_string()),
        "the report still carries what the model thought"
    );
}
