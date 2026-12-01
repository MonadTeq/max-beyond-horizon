//! Unit tests of the private lifecycle bookkeeping of [`crate::host`].
//!
//! The behavioural gates of the host (timeout в†’ fallback, `BuiltinForMatch`
//! retirement, API refusal) are asserted through the public API in
//! `max_drivers/tests/driver_host.rs`; here the internal `DriverSlotState`
//! transitions and counters are pinned вЂ” they are not visible from outside.

use max_core::geo::Point;
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::UnitType;

use crate::driver::DriverConfig;
use crate::host::{DriverHost, DriverSlotState, DriverTurnOutcome};
use crate::scripted::ScriptedDriver;

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(40, 40), 0)
        .expect("green tank");

    universe
}

fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::observe(universe.snapshot(), TeamId::GREEN, Visibility::FogOfWar).expect("view")
}

#[test]
fn a_fresh_slot_is_idle_and_becomes_running_on_begin_turn() {
    let universe = world();
    let mut host = DriverHost::new();
    host.install(
        TeamId::GREEN,
        Box::new(ScriptedDriver::new()),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("scripted driver installs");

    assert_eq!(host.slot_state(TeamId::GREEN), Some(DriverSlotState::Idle));

    assert!(host.begin_turn(TeamId::GREEN, &view(&universe)));
    assert_eq!(
        host.slot_state(TeamId::GREEN),
        Some(DriverSlotState::Running)
    );
    assert_eq!(host.stats(TeamId::GREEN).expect("stats").turns, 1);

    host.end_turn(TeamId::GREEN, &view(&universe));
    assert_eq!(host.slot_state(TeamId::GREEN), Some(DriverSlotState::Idle));
}

#[test]
fn a_poll_without_begin_turn_starts_the_turn_itself() {
    // The contract says `on_phase(TurnStart)` precedes `poll`; the host enforces it
    // even when the caller forgot to announce the turn.
    let universe = world();
    let mut host = DriverHost::new();
    host.install(
        TeamId::GREEN,
        Box::new(ScriptedDriver::new()),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("install");

    let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());

    assert_eq!(host.stats(TeamId::GREEN).expect("stats").turns, 1);
    assert_eq!(report.outcome, DriverTurnOutcome::EndTurn);
    assert_eq!(
        host.slot_state(TeamId::GREEN),
        Some(DriverSlotState::Running)
    );
}

#[test]
fn a_retired_slot_is_never_polled_again() {
    let universe = world();
    let mut host = DriverHost::new();
    host.install(
        TeamId::GREEN,
        Box::new(ScriptedDriver::new()),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("install");

    host.retire(TeamId::GREEN);

    assert_eq!(
        host.slot_state(TeamId::GREEN),
        Some(DriverSlotState::Retired)
    );
    assert!(!host.has_driver(TeamId::GREEN));
    assert!(!host.begin_turn(TeamId::GREEN, &view(&universe)));

    let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());
    assert_eq!(report.outcome, DriverTurnOutcome::NoDriver);
}

#[test]
fn a_slot_without_a_driver_reports_no_driver() {
    let universe = world();
    let mut host = DriverHost::new();

    assert!(!host.has_driver(TeamId::BLUE));
    assert_eq!(host.slot_state(TeamId::BLUE), None);
    assert!(!host.begin_turn(TeamId::BLUE, &view(&universe)));
    assert_eq!(
        host.poll_turn(TeamId::BLUE, &view(&universe), universe.snapshot())
            .outcome,
        DriverTurnOutcome::NoDriver
    );
}
