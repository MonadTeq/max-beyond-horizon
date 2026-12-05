//! Gate (a)/(b) of phase F2: the fallback ladder of §4.5 over a real HTTP mock.
//!
//! * (a) an API timeout — the per-request budget expires, the adapter reports
//!   `DriverStatus::Failed`, the host walks the ladder and (the owner decision) hands the
//!   turn to the port's own AI: `DriverTurnOutcome::FallbackTurn`;
//! * (b) a refusal — `429` retried to the configured attempt count, then `RateLimited` →
//!   `FallbackTurn`; a transient `429` followed by a `200` still produces the batch, and a
//!   non-retryable refusal (`400`) fails the turn at the first attempt.

mod support;

use std::sync::Arc;
use std::time::Duration;

use max_ai_llm::http::TcpHttpTransport;
use max_ai_llm::{LlmDriver, LlmStatus};
use max_core::team::TeamId;
use max_drivers::{DriverHost, DriverTurnOutcome};

use support::{completion, install, settings, view, world, MockServer, Reply};

/// Polls the host until the turn is over (any outcome other than `Continue`).
fn poll_until_turn_end(
    host: &mut DriverHost,
    world: &mut max_core::universe::GameUniverse,
) -> (DriverTurnOutcome, usize, usize) {
    let mut polls = 0;
    let mut orders = 0;

    for _ in 0..600 {
        let observation = view(world, TeamId::RED);
        let poll = host.poll_turn(TeamId::RED, &observation, world.snapshot());

        polls += 1;
        orders += poll.orders.len();

        if poll.outcome != DriverTurnOutcome::Continue {
            return (poll.outcome, polls, orders);
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    panic!("the turn never ended: the fallback ladder did not fire");
}

#[test]
fn a_timeout_hands_the_turn_to_the_builtin_ai() {
    let server = MockServer::start(vec![
        Reply::json(completion(&[("end_turn", "{}")])).with_delay(Duration::from_millis(600))
    ]);
    let mut world = world();
    let mut host = DriverHost::new();
    let mut settings = settings(&server.base_url());
    settings.provider.request_timeout_ms = 80;
    settings.provider.max_attempts = 2;
    settings.request_deadline_polls = 600;

    let driver = LlmDriver::with_transport(
        settings,
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.timeout",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let (outcome, polls, orders) = poll_until_turn_end(&mut host, &mut world);

    assert_eq!(
        outcome,
        DriverTurnOutcome::FallbackTurn,
        "the owner decision (§9.0 item 2): BuiltinForTurn by default"
    );
    assert_eq!(orders, 0, "a failed turn submits nothing");
    assert!(polls >= 1);
    assert!(
        host.stats(TeamId::RED).expect("stats").fallbacks >= 1,
        "the ladder is counted"
    );
    assert!(
        matches!(
            host.status(TeamId::RED),
            Some(max_drivers::DriverStatus::Failed { .. })
        ),
        "the failure is visible to the HUD"
    );
}

#[test]
fn a_permanent_rate_limit_is_retried_then_falls_back() {
    let server = MockServer::start(vec![
        Reply::status(429, "{\"error\":{\"message\":\"slow down\"}}"),
        Reply::status(429, "{\"error\":{\"message\":\"slow down\"}}"),
        Reply::status(429, "{\"error\":{\"message\":\"slow down\"}}"),
    ]);
    let mut world = world();
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.rate-limit",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let (outcome, _, orders) = poll_until_turn_end(&mut host, &mut world);

    assert_eq!(outcome, DriverTurnOutcome::FallbackTurn);
    assert_eq!(orders, 0);
    assert_eq!(
        server.request_count(),
        3,
        "§5.3: max_attempts requests, no more"
    );
}

#[test]
fn a_transient_rate_limit_still_produces_the_batch() {
    let server = MockServer::start(vec![
        Reply::status(429, "{}"),
        Reply::status(429, "{}"),
        Reply::json(completion(&[("end_turn", "{}")])),
    ]);
    let mut world = world();
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.retry-ok",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let (outcome, _, orders) = poll_until_turn_end(&mut host, &mut world);

    assert_eq!(outcome, DriverTurnOutcome::EndTurn);
    assert_eq!(orders, 0, "the model asked to finish the turn");
    assert_eq!(server.request_count(), 3);
}

#[test]
fn an_authentication_refusal_is_not_retried() {
    let server = MockServer::start(vec![Reply::status(401, "{\"error\":\"bad key\"}")]);
    let mut world = world();
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.auth",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let (outcome, _, _) = poll_until_turn_end(&mut host, &mut world);

    assert_eq!(outcome, DriverTurnOutcome::FallbackTurn);
    assert_eq!(server.request_count(), 1, "a retry cannot fix a key");
}

#[test]
fn a_protocol_error_object_is_a_fallback_too() {
    let server = MockServer::start(vec![Reply::json(
        serde_json::json!({"error": {"message": "model not found"}}).to_string(),
    )]);
    let mut world = world();
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.error-object",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let (outcome, _, _) = poll_until_turn_end(&mut host, &mut world);

    assert_eq!(outcome, DriverTurnOutcome::FallbackTurn);
}

#[test]
fn the_status_ladder_bits_match_the_design() {
    assert!(LlmStatus::Timeout.triggers_fallback());
    assert!(LlmStatus::RateLimited.triggers_fallback());
    assert!(LlmStatus::Error.triggers_fallback());
    assert!(!LlmStatus::MalformedResponse.triggers_fallback());
    assert!(!LlmStatus::Ok.triggers_fallback());
}
