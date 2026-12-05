//! Gate **G4**: the ownership filter drops a foreign order.
//!
//! `ai-plugin-design.md` §4.4 — before a driver's orders reach the command channel,
//! the host proves they belong to the driver's slot. The test drives the public
//! filter (`max_drivers::filter_orders`) over a real state: a foreign order and a
//! lockstep barrier must be dropped **and reported**, never applied.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, Packet06FinishedTurn, Packet18Chat, Packet52EndTurnBarrier};
use max_core::order_build::order_for_unit;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::ownership::{filter_orders, OrderLimits, RejectReason};

/// RED is the driver's slot, GREEN the opponent; one tank each.
fn world() -> (GameUniverse, max_core::UnitId, max_core::UnitId) {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    let own = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("own tank");
    let foreign = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("foreign tank");

    (universe, own, foreign)
}

#[test]
fn a_foreign_order_is_dropped_and_reported() {
    let (universe, own, foreign) = world();
    let state = universe.snapshot();

    let own_order =
        order_for_unit(state, own, UnitOrder::Sentry, UnitOrderState::Init).expect("own order");
    let foreign_order = order_for_unit(state, foreign, UnitOrder::Sentry, UnitOrderState::Init)
        .expect("foreign order");

    let report = filter_orders(
        state,
        TeamId::RED,
        vec![own_order.clone(), foreign_order.clone()],
        &OrderLimits::default(),
    );

    assert_eq!(
        report.accepted,
        vec![own_order],
        "only the own order may be applied"
    );
    assert_eq!(report.rejected.len(), 1);
    assert_eq!(report.rejected[0].command, foreign_order);
    assert_eq!(
        report.rejected[0].reason,
        RejectReason::ForeignUnit,
        "a foreign order is dropped with the reason (gate G4)"
    );
}

#[test]
fn a_barrier_or_a_foreign_turn_close_never_passes() {
    let (universe, _, _) = world();
    let state = universe.snapshot();

    let batch = vec![
        Command::FinishedTurn(Packet06FinishedTurn {
            team: TeamId::GREEN,
        }),
        Command::EndTurnBarrier(Packet52EndTurnBarrier {
            team: TeamId::RED,
            counter: 3,
        }),
    ];

    let report = filter_orders(state, TeamId::RED, batch, &OrderLimits::default());

    assert!(report.accepted.is_empty(), "nothing here is the driver's");
    assert_eq!(report.rejected.len(), 2);
    assert_eq!(report.rejected[0].reason, RejectReason::ForeignTeam);
    assert_eq!(report.rejected[1].reason, RejectReason::ForbiddenCommand);
}

#[test]
fn the_order_budget_truncates_the_batch() {
    let (universe, own, _) = world();
    let state = universe.snapshot();

    let order = order_for_unit(state, own, UnitOrder::Sentry, UnitOrderState::Init).expect("order");
    let limits = OrderLimits {
        max_orders_per_turn: 2,
        ..OrderLimits::default()
    };

    let report = filter_orders(
        state,
        TeamId::RED,
        vec![order.clone(), order.clone(), order.clone(), order.clone()],
        &limits,
    );

    assert_eq!(report.accepted.len(), 2);
    assert_eq!(report.rejected.len(), 2);
    assert!(report
        .rejected
        .iter()
        .all(|rejected| rejected.reason == RejectReason::OrderBudgetExceeded));
}

#[test]
fn the_chat_rate_limit_and_the_sanitizer_apply_to_a_driver() {
    let (universe, _, _) = world();
    let state = universe.snapshot();

    let chat = |text: &str| {
        Command::Chat(Packet18Chat {
            sender: TeamId::RED,
            message: text.to_string(),
        })
    };
    let limits = OrderLimits {
        max_chat_per_turn: 1,
        ..OrderLimits::default()
    };

    let report = filter_orders(
        state,
        TeamId::RED,
        vec![chat("hi\nникто"), chat("second")],
        &limits,
    );

    assert_eq!(report.accepted.len(), 1);
    match &report.accepted[0] {
        Command::Chat(packet) => {
            assert_eq!(
                packet.message, "hiникто",
                "control characters are stripped from a driver's line"
            );
        }
        other => panic!("expected a chat command, got {other:?}"),
    }
    assert_eq!(report.rejected.len(), 1);
    assert_eq!(report.rejected[0].reason, RejectReason::ChatBudgetExceeded);
}

#[test]
fn the_filter_keeps_the_drivers_order_of_commands() {
    // Order matters: `events::apply_command` applies in receive order, so the filter
    // must not reorder a batch.
    let (universe, own, _) = world();
    let state = universe.snapshot();

    let first = order_for_unit(state, own, UnitOrder::Sentry, UnitOrderState::Init).expect("order");
    let second =
        order_for_unit(state, own, UnitOrder::Await, UnitOrderState::ClearPath).expect("order");

    let report = filter_orders(
        state,
        TeamId::RED,
        vec![first.clone(), second.clone()],
        &OrderLimits::default(),
    );

    assert_eq!(report.accepted, vec![first, second]);
}
