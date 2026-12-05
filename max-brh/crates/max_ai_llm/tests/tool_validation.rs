//! Gate (c) of phase P2: tool-call validation (§5.2) over a real HTTP mock.
//!
//! One model answer carries a legal order and a set of hostile/incorrect ones: a foreign
//! unit, an unknown field, an unknown tool, a non-builder construction, a cell outside the
//! map and an invisible enemy. Only the legal order may reach the command channel; every
//! other call is dropped **with its reason** and reported, and the resulting batch passes
//! the host's ownership filter untouched (§4.4).

mod support;

use std::sync::Arc;
use std::time::Duration;

use max_ai_llm::http::TcpHttpTransport;
use max_ai_llm::reply::RejectReason;
use max_ai_llm::LlmDriver;
use max_core::input::{Command, OrderPayload};
use max_core::team::TeamId;
use max_drivers::{filter_orders, DriverConfig, DriverPhase, OrderLimits, PlayerDriver};

use support::{completion, ids, settings, view, world, MockServer, Reply};

#[test]
fn only_the_legal_tool_call_reaches_the_command_channel() {
    let world = world();
    let ids = ids(&world);

    // The tank is the only combat unit; the builder is a `CONSTRCT`, the factory a
    // `LANDPLT`. The enemy is visible but must not be orderable.
    let script = completion(&[
        ("move", &format!(r#"{{"unit":{},"to":[25,21]}}"#, ids.tank)),
        ("move", &format!(r#"{{"unit":{},"to":[25,21]}}"#, ids.enemy)),
        (
            "move",
            &format!(r#"{{"unit":{},"to":[25,21],"nuke":true}}"#, ids.tank),
        ),
        ("upgrade", r#"{"unit_type":"TANK"}"#),
        (
            "build",
            &format!(
                r#"{{"unit":{},"building":"LIGHTPLT","at":[32,32]}}"#,
                ids.tank
            ),
        ),
        ("move", &format!(r#"{{"unit":{},"to":[-1,-1]}}"#, ids.tank)),
        (
            "attack",
            &format!(r#"{{"unit":{},"target_unit":9999}}"#, ids.tank),
        ),
        ("end_turn", "{}"),
    ]);

    let server = MockServer::start(vec![Reply::json(script)]);
    let mut driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.validation",
    );

    driver
        .configure(&DriverConfig::for_slot(TeamId::RED))
        .expect("the driver installs");
    driver.on_phase(DriverPhase::TurnStart, &view(&world, TeamId::RED));

    let mut commands = Vec::new();
    let mut signal = None;

    for _ in 0..200 {
        commands.extend(driver.poll(&view(&world, TeamId::RED)));

        if let Some(reached) = driver.signal() {
            signal = Some(reached);
            break;
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(
        signal,
        Some(max_drivers::DriverSignal::EndTurn),
        "the batch ends the turn-based turn"
    );
    assert_eq!(
        commands.len(),
        1,
        "exactly one legal order among eight calls: {commands:?}"
    );

    let Command::Order(packet) = &commands[0] else {
        panic!("the legal order is packet 08");
    };
    let OrderPayload::P3(p3) = &packet.payload else {
        panic!("ORDER_MOVE is processor 3");
    };

    assert_eq!(packet.unit.0, ids.tank);
    assert_eq!((p3.move_to.x, p3.move_to.y), (25, 21));

    let reasons: Vec<RejectReason> = driver
        .rejections()
        .iter()
        .map(|rejection| rejection.reason)
        .collect();

    assert_eq!(
        reasons,
        vec![
            RejectReason::UnknownOwnUnit,
            RejectReason::UnknownField,
            RejectReason::UnknownTool,
            RejectReason::UnitCannotBuild,
            RejectReason::IllegalDestination,
            RejectReason::UnknownEnemy,
        ],
        "every dropped call carries its reason: {:?}",
        driver.rejections()
    );
    assert_eq!(driver.stats().rejected_calls, 6);
    assert_eq!(driver.stats().accepted_commands, 1);

    // The accepted batch is the driver's own: the host's ownership filter must pass it
    // (the filter is the second line of defence, not a second validation, §4.4).
    let report = filter_orders(
        world.snapshot(),
        TeamId::RED,
        commands,
        &OrderLimits::default(),
    );

    assert_eq!(report.accepted_count(), 1);
    assert_eq!(report.rejected_count(), 0);
}

#[test]
fn a_foreign_unit_cannot_be_smuggled_through_the_host_filter_either() {
    // Defence in depth: even if an adapter produced a command for a foreign unit, the
    // host filter drops it. The adapter's validator already refuses it at the intent
    // level, so this test drives the filter with a hand-built command.
    use max_core::input::Packet50StopUnit;
    use max_core::unit::UnitId;

    let world = world();
    let ids = ids(&world);
    let foreign = Command::Stop(Packet50StopUnit {
        unit: UnitId(ids.enemy),
    });
    let report = filter_orders(
        world.snapshot(),
        TeamId::RED,
        vec![foreign],
        &OrderLimits::default(),
    );

    assert_eq!(report.accepted_count(), 0);
    assert_eq!(
        report.rejected[0].reason,
        max_drivers::RejectReason::ForeignUnit
    );

    // And a legal stop of an own unit passes.
    let own = Command::Stop(Packet50StopUnit {
        unit: UnitId(ids.tank),
    });
    let report = filter_orders(
        world.snapshot(),
        TeamId::RED,
        vec![own],
        &OrderLimits::default(),
    );

    assert_eq!(report.accepted_count(), 1);
    let _ = world.snapshot();
}
