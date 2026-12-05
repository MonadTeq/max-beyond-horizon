//! Gate (d) of phase F2: the token budgets of §5.3 — trimming, `Pass`, match exhaustion.

mod support;

use std::sync::Arc;
use std::time::Duration;

use max_ai_llm::http::{MockResponse, MockTransport, TcpHttpTransport};
use max_ai_llm::{LlmDriver, PromptCompactor};
use max_core::team::TeamId;
use max_drivers::{DriverConfig, DriverHost, DriverPhase, DriverTurnOutcome, PlayerDriver};

use support::{completion, install, settings, view, world, MockServer, Reply};

/// Runs one turn of the driver directly and returns the prompt it sent.
fn one_turn(driver: &mut LlmDriver, world: &mut max_core::universe::GameUniverse) {
    driver.on_phase(DriverPhase::TurnStart, &view(world, TeamId::RED));

    for _ in 0..200 {
        let _ = driver.poll(&view(world, TeamId::RED));

        if driver.signal().is_some() {
            break;
        }

        std::thread::sleep(Duration::from_millis(3));
    }
}

fn probe_full_prompt_tokens(world: &mut max_core::universe::GameUniverse) -> usize {
    let mut probe = LlmDriver::with_transport(
        settings("http://127.0.0.1:9/v1"),
        Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
            ("end_turn", "{}"),
        ]))])),
        "llm.gate.budget.probe",
    );

    probe
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the probe installs");
    one_turn(&mut probe, world);

    probe
        .last_prompt()
        .expect("the probe compacted a prompt")
        .stats
        .estimated_tokens
}

#[test]
fn a_budget_below_the_full_prompt_trims_the_events_first() {
    use max_ai_llm::http::MockResponse;

    let mut world = world();
    let full = probe_full_prompt_tokens(&mut world);

    assert!(
        full > 40,
        "the scenario prompt has a meaningful size: {full}"
    );

    // A budget one token below the full texture: only a trim can make it fit, and the
    // first thing §5.1 allows to drop is the event journal.
    let mut settings = settings("http://127.0.0.1:9/v1");
    settings.prompt.max_input_tokens = full - 1;
    settings.provider.request_timeout_ms = 200;

    let mut driver = LlmDriver::with_transport(
        settings.clone(),
        Arc::new(MockTransport::new(vec![MockResponse::json(completion(&[
            ("end_turn", "{}"),
        ]))])),
        "llm.gate.budget.trim",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    one_turn(&mut driver, &mut world);

    let prompt = driver.last_prompt().expect("the prompt was compacted");

    assert!(!prompt.stats.trims.is_empty(), "the ladder had to trim");
    assert_eq!(
        prompt.stats.trims.first(),
        Some(&max_ai_llm::TrimStep::DropOldestEvents),
        "events are trimmed first (§5.1)"
    );
    assert!(
        prompt.is_sendable(),
        "the trimmed texture must fit the budget"
    );
    assert!(prompt.stats.estimated_tokens <= settings.prompt.max_input_tokens);
    assert_eq!(driver.stats().passes, 0, "a fitting prompt is sent");
}

#[test]
fn an_unaffordable_prompt_passes_the_turn_without_a_request() {
    let server = MockServer::start(vec![Reply::json(completion(&[("end_turn", "{}")]))]);
    let world = world();
    let mut settings = settings(&server.base_url());
    settings.prompt.max_input_tokens = 4;

    let mut driver = LlmDriver::with_transport(
        settings,
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.budget.pass",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    driver.on_phase(DriverPhase::TurnStart, &view(&world, TeamId::RED));

    let commands = driver.poll(&view(&world, TeamId::RED));

    assert!(commands.is_empty());
    assert_eq!(
        driver.signal(),
        Some(max_drivers::DriverSignal::Pass),
        "§5.3: an unaffordable prompt is a Pass, not a paid call"
    );
    assert_eq!(driver.stats().passes, 1);
    assert_eq!(server.request_count(), 0, "no request may be sent");
}

#[test]
fn the_match_budget_ends_the_llm_after_the_last_paid_call() {
    let server = MockServer::start(vec![
        Reply::json(completion(&[("end_turn", "{}")])),
        Reply::json(completion(&[("end_turn", "{}")])),
    ]);
    let mut world = world();
    let mut host = DriverHost::new();
    let mut settings = settings(&server.base_url());
    settings.budget.max_calls_per_match = 1;

    let driver = LlmDriver::with_transport(
        settings,
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.budget.match",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));

    let run = support::run_turns(&mut world, &mut host, TeamId::RED, 2, 200);

    assert!(
        run.outcomes
            .iter()
            .any(|outcome| *outcome == DriverTurnOutcome::FallbackTurn),
        "the second turn exceeds the match budget and falls back: {:?}",
        run.outcomes
    );
    assert_eq!(
        server.request_count(),
        1,
        "the budget admits exactly one call"
    );
}

#[test]
fn the_compactor_reports_its_sections_and_budget() {
    let world = world();
    let view = view(&world, TeamId::RED);
    let compactor = PromptCompactor::new();
    let prompt = compactor.compact(&view, &[]);

    assert!(prompt.stats.estimated_tokens > 0);
    assert_eq!(prompt.stats.over_budget, false);
    assert_eq!(
        prompt.stats.map_radius,
        compactor.options().map_window_radius
    );
    assert_eq!(prompt.stats.own_units, view.own_units.len());
    assert!(prompt.stats.section_tokens("actions") > 0);
    assert!(prompt.stats.section_tokens("map") > 0);

    // The whole texture is the sum of its sections, within the estimate's rounding.
    let sections: usize = prompt
        .stats
        .sections
        .iter()
        .map(|section| section.tokens)
        .sum();

    assert!(
        sections <= prompt.stats.estimated_tokens + 8,
        "sections {sections} vs texture {}",
        prompt.stats.estimated_tokens
    );
}
