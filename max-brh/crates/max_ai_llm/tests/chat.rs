//! Gate (f) of phase P2: an LLM chat line is `Command::Chat`, sanitized and rate-limited
//! (owner decision 2026-09.0 item 3 / §4.4 item 4).

mod support;

use std::sync::Arc;
use std::time::Duration;

use max_ai_llm::http::TcpHttpTransport;
use max_ai_llm::reply::RejectReason;
use max_ai_llm::LlmDriver;
use max_core::input::Command;
use max_core::team::TeamId;
use max_drivers::{DriverConfig, DriverHost, DriverPhase, DriverTurnOutcome, PlayerDriver};

use support::{completion, install, settings, view, world, MockServer, Reply};

/// A chat line that must not survive as sent: 300 characters, control characters and an
/// ANSI escape sequence.
fn hostile_text() -> String {
    format!("gg wp\u{7}\u{1b}[31m{}", "!".repeat(300))
}

#[test]
fn a_chat_line_is_sanitized_before_it_reaches_the_game() {
    let world = world();

    let script = completion(&[
        (
            "chat",
            &serde_json::json!({ "text": hostile_text() }).to_string(),
        ),
        ("end_turn", "{}"),
    ]);
    let server = MockServer::start(vec![Reply::json(script)]);
    let mut settings = settings(&server.base_url());
    settings.max_chat_per_turn = 2;

    let mut driver =
        LlmDriver::with_transport(settings, Arc::new(TcpHttpTransport::new()), "llm.gate.chat");

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    driver.on_phase(DriverPhase::TurnStart, &view(&world, TeamId::RED));

    let mut commands = Vec::new();

    for _ in 0..200 {
        commands.extend(driver.poll(&view(&world, TeamId::RED)));

        if driver.signal().is_some() {
            break;
        }

        std::thread::sleep(Duration::from_millis(3));
    }

    let chat: Vec<&Command> = commands
        .iter()
        .filter(|command| matches!(command, Command::Chat(_)))
        .collect();

    assert_eq!(chat.len(), 1, "one chat line was accepted");

    let Command::Chat(packet) = chat[0] else {
        panic!("the chat is packet 18");
    };

    assert_eq!(packet.sender, TeamId::RED);
    assert!(
        packet.message.chars().count() <= max_drivers::MAX_CHAT_CHARS,
        "the line is bounded: {} chars",
        packet.message.chars().count()
    );
    assert!(
        !packet.message.contains('\u{7}'),
        "control characters are gone"
    );
    assert!(
        !packet.message.contains('\u{1b}'),
        "the ANSI escape is gone"
    );
    assert!(
        packet.message.starts_with("gg wp"),
        "the text itself survives as data"
    );
    assert_eq!(driver.stats().chat_lines, 1);

    // The host's ownership filter sanitizes again — the second line of defence.
    let report = max_drivers::filter_orders(
        world.snapshot(),
        TeamId::RED,
        chat.into_iter().cloned().collect(),
        &max_drivers::OrderLimits::default(),
    );

    assert_eq!(report.accepted_count(), 1);

    if let Command::Chat(filtered) = &report.accepted[0] {
        assert_eq!(filtered.message, packet.message);
    } else {
        panic!("the filter passes a chat as a chat");
    }
}

#[test]
fn the_chat_rate_limit_drops_the_extra_lines_with_a_reason() {
    let world = world();
    let script = completion(&[
        ("chat", r#"{"text":"one"}"#),
        ("chat", r#"{"text":"two"}"#),
        ("end_turn", "{}"),
    ]);
    let server = MockServer::start(vec![Reply::json(script)]);
    let mut settings = settings(&server.base_url());
    settings.max_chat_per_turn = 1;

    let mut driver = LlmDriver::with_transport(
        settings,
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.chat-limit",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    driver.on_phase(DriverPhase::TurnStart, &view(&world, TeamId::RED));

    let mut commands = Vec::new();

    for _ in 0..200 {
        commands.extend(driver.poll(&view(&world, TeamId::RED)));

        if driver.signal().is_some() {
            break;
        }

        std::thread::sleep(Duration::from_millis(3));
    }

    assert_eq!(commands.len(), 1, "only one line passes the rate limit");
    assert!(matches!(commands[0], Command::Chat(_)));
    assert_eq!(
        driver.rejections()[0].reason,
        RejectReason::ChatBudgetExceeded
    );
    assert_eq!(driver.stats().chat_lines, 1);
}

#[test]
fn chat_can_be_disabled_per_slot() {
    let world = world();
    let script = completion(&[("chat", r#"{"text":"hi"}"#), ("end_turn", "{}")]);
    let server = MockServer::start(vec![Reply::json(script)]);
    let mut settings = settings(&server.base_url());
    settings.allow_chat = false;

    let mut driver = LlmDriver::with_transport(
        settings,
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.chat-off",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    driver.on_phase(DriverPhase::TurnStart, &view(&world, TeamId::RED));

    for _ in 0..200 {
        let _ = driver.poll(&view(&world, TeamId::RED));

        if driver.signal().is_some() {
            break;
        }

        std::thread::sleep(Duration::from_millis(3));
    }

    assert!(driver
        .rejections()
        .iter()
        .any(|rejection| rejection.reason == RejectReason::ChatDisabled));
    assert_eq!(driver.stats().chat_lines, 0);
    assert_eq!(driver.stats().accepted_commands, 0);
}

#[test]
fn a_chat_goes_through_the_host_turn_as_a_normal_command() {
    let mut world = world();
    let script = completion(&[
        ("chat", r#"{"text":"good luck, have fun"}"#),
        ("end_turn", "{}"),
    ]);
    let server = MockServer::start(vec![Reply::json(script)]);
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.chat-host",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));
    host.begin_turn(TeamId::RED, &view(&world, TeamId::RED));

    let mut outcome = DriverTurnOutcome::Continue;
    let mut commands = Vec::new();

    for _ in 0..200 {
        let poll = host.poll_turn(TeamId::RED, &view(&world, TeamId::RED), world.snapshot());

        commands.extend(poll.orders);
        outcome = poll.outcome;

        if outcome != DriverTurnOutcome::Continue {
            break;
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(outcome, DriverTurnOutcome::EndTurn);
    assert_eq!(commands.len(), 1);
    assert!(matches!(commands[0], Command::Chat(_)));
    assert_eq!(host.stats(TeamId::RED).expect("stats").orders_accepted, 1);
}
