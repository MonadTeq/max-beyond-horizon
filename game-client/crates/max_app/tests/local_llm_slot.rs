//! A local match with an LLM-led slot, driven through the real application and a mock
//! provider.
//!
//! `docs/architecture/ai-plugin-design.md` §6.3/§7 (phase F2): the setup
//! screen's `llm.<model>` choice is resolved against the `SlotProviders` document at
//! match start, the adapter gets that slot, and the rest of the match keeps the port's
//! built-in AI. The mock transport stands in for the provider: no network, no key.
//!
//! What is checked end to end:
//!
//! 1. GREEN (`llm.deepseek-chat`) is marked `SlotDriver::External` and is led by the
//!    adapter; BLUE stays `SlotDriver::Builtin` (gate G1);
//! 2. the LLM's turn runs through the ordinary local phase machine, its command reaches
//!    the simulation, and the match advances to the next human turn;
//! 3. the adapter diagnostics expose the model, the prompt, the command and the tokens
//!    the provider reported — what the live smoke log writes.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use max_ai_llm::http::{MockResponse, MockTransport};
use max_ai_llm::SlotProviders;
use max_app::local::{LocalPhase, LocalSetup};
use max_app::{App, AppConfig};
use max_core::enums::PlayMode;
use max_core::game::SlotDriver;
use max_core::team::{TeamId, TeamKind};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Application with real assets (the map cannot be generated without them).
fn local_app() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui)
        // The headless gate must not write autosaves into the oracle data directory.
        .with_autosave(false);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// The `llm` document of the test: the mock endpoint is irrelevant (the transport is
/// injected), but the provider fields go through the same validation as a real file.
///
/// The slot enables the thinking mode (owner decision 2026-12-02), so the reasoning
/// channel of the adapter and of the game log is exercised end to end.
fn providers() -> SlotProviders {
    SlotProviders::from_json(
        r#"{
            "default": {
                "provider": {
                    "base_url": "http://127.0.0.1:9/v1",
                    "model": "mock-model",
                    "api_key": "test-key",
                    "request_timeout_ms": 1500,
                    "max_attempts": 1,
                    "show_reasoning": true,
                    "reasoning_effort": "high"
                },
                "request_deadline_polls": 600
            }
        }"#,
    )
    .expect("the test document is valid")
}

/// The reasoning trace of the mock reply: diagnostics, never a command.
const REASONING: &str = "The chat line is safe; I will close the turn.";

/// One OpenAI-compatible `tool_calls` completion: a chat line plus `end_turn`.
fn completion() -> String {
    serde_json::json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": null,
                "reasoning_content": REASONING,
                "tool_calls": [
                    {
                        "id": "call_chat",
                        "type": "function",
                        "function": {"name": "chat", "arguments": "{\"text\":\"smoke\"}"}
                    },
                    {
                        "id": "call_end",
                        "type": "function",
                        "function": {"name": "end_turn", "arguments": "{}"}
                    }
                ]
            }
        }],
        "usage": {
            "prompt_tokens": 120,
            "completion_tokens": 40,
            "total_tokens": 160,
            "completion_tokens_details": {"reasoning_tokens": 30}
        }
    })
    .to_string()
}

/// RED — idle human seat, GREEN — LLM (`llm.mock-model`), BLUE — built-in AI.
fn setup() -> LocalSetup {
    let mut setup = LocalSetup {
        player_name: "Tester".to_string(),
        world: 5,
        opponent: 1,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: max_core::enums::VictoryType::Duration,
        victory_limit: 50,
        team_types: [TeamKind::None; max_app::LOCAL_TEAM_COUNT],
        team_clans: [max_core::enums::TeamClan::Random; max_app::LOCAL_TEAM_COUNT],
        hot_seat: false,
        seed: 7,
        start_positions: [None; max_app::LOCAL_TEAM_COUNT],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; max_app::LOCAL_TEAM_COUNT],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; max_app::LOCAL_TEAM_COUNT],
        team_drivers: std::array::from_fn(|_| None),
        qa_all_ai: false,
    };

    setup.team_types[0] = TeamKind::Player;
    setup.team_types[usize::from(TeamId::GREEN.0)] = TeamKind::Computer;
    setup.team_types[usize::from(TeamId::BLUE.0)] = TeamKind::Computer;
    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_app::llm::driver_id_for_model("mock-model")),
    );

    setup
}

/// Runs frames until the human turn is in progress; `false` — the match ended.
fn run_until_player_turn(app: &mut App, limit: usize) -> bool {
    for _ in 0..limit {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return true;
        }

        if app.local().is_none_or(|local| local.finished()) {
            return false;
        }

        app.local_update(0.0);
    }

    app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_llm_slot_plays_a_turn_and_the_match_advances() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    let transport = Arc::new(MockTransport::new(
        (0..8).map(|_| MockResponse::json(completion())).collect(),
    ));

    let providers = providers();
    app.set_slot_providers(Some(providers));

    let injected: Arc<dyn max_ai_llm::HttpTransport> = transport.clone();
    app.start_local_game_with_llm_transport(&setup(), injected)
        .expect("the local match with an LLM slot starts");

    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::External,
        "the configured llm slot is led from outside"
    );
    assert_eq!(
        app.state_ref().slot_driver(TeamId::BLUE),
        SlotDriver::Builtin,
        "the other computer slot keeps the port's own AI (gate G1)"
    );

    assert!(
        run_until_player_turn(&mut app, 600),
        "the match must reach the human turn"
    );
    let turn_before = app.state_ref().turn_counter();

    // The human ends the turn: GREEN (LLM) and BLUE (builtin) play, then RED again.
    app.local_end_turn();

    let mut reached_next_round = false;
    for _ in 0..4_000 {
        app.local_update(0.0);

        if app.local().is_none_or(|local| local.finished()) {
            break;
        }

        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
            && app.state_ref().turn_counter() > turn_before
        {
            reached_next_round = true;
            break;
        }
    }

    assert!(
        reached_next_round,
        "the LLM turn must close and the next round must start"
    );

    // Let the adapter worker deliver its batch (the mock answers immediately, but the
    // result crosses a channel).
    for _ in 0..200 {
        if app
            .driver_report(TeamId::GREEN)
            .is_some_and(|report| report.calls > 0)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        app.local_update(0.0);
    }

    let report = app
        .driver_report(TeamId::GREEN)
        .expect("the LLM adapter reports its accounting");

    assert_eq!(report.model, "mock-model");
    assert_eq!(report.turns, 1, "one LLM-led turn: {report:?}");
    assert_eq!(report.calls, 1, "one request: {report:?}");
    assert_eq!(
        report.input_tokens, 120,
        "the provider-reported usage is surfaced: {report:?}"
    );
    assert_eq!(report.output_tokens, 40, "{report:?}");
    assert_eq!(
        report.reasoning_tokens, 30,
        "reasoning is counted apart from the prompt: {report:?}"
    );
    assert_eq!(
        report.reasoning.as_deref(),
        Some(REASONING),
        "the trace is diagnostics of the report, not a command: {report:?}"
    );
    assert!(
        report
            .recent_commands
            .iter()
            .any(|command| command.contains("Chat")),
        "the model's command reached the report: {report:?}"
    );
    assert!(
        report
            .last_prompt
            .as_deref()
            .is_some_and(|prompt| !prompt.is_empty()),
        "the prompt the model saw is available to the smoke log: {report:?}"
    );
    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::External,
        "the driver keeps its slot"
    );

    let log = app.hud().log.lines().join("\n");
    assert!(
        log.contains("mock-model"),
        "the turn log names the model, got:\n{log}"
    );

    // The game log carries the trace as its own "AI thinking" entry (diagnostics,
    // owner decision 2026-12-02), and that entry is not a chat line.
    let kinds = app.hud().log.kinds().to_vec();

    assert!(
        log.contains(&format!("AI thinking: {REASONING}")),
        "the reasoning channel reaches the game log, got:\n{log}"
    );
    assert!(
        kinds.contains(&max_app::hud::LogKind::AiThinking),
        "the entry has its own log kind, got {kinds:?}"
    );
}

/// Without the `llm` document the same setup is refused by the install and the slot
/// keeps the built-in AI instead of guessing a provider (the visible fallback, §6.2).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn an_llm_slot_without_a_document_falls_back_to_builtin() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    app.set_slot_providers(None);

    app.start_local_game(&setup())
        .expect("the match still starts: a refused driver is a fallback");

    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::Builtin,
        "a refused llm slot keeps the port's own AI"
    );

    let log = app.hud().log.lines().join("\n");
    assert!(
        log.contains("driver llm.mock-model unavailable"),
        "the refusal is a visible event, got:\n{log}"
    );
}
