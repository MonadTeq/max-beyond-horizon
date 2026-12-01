//! `DriverHost` behaviour: timeouts, the fallback ladder, the manifest gate.
//!
//! `ai-plugin-design.md` В§4.1вЂ“4.5, В§6.2. Every test drives the public host API with
//! a controllable fake driver:
//!
//! * the turn window closes the turn under [`FallbackPolicy::Pass`], and hands the
//!   turn to the port's own AI under [`FallbackPolicy::BuiltinForTurn`] (the owner
//!   default, В§9.0 item 2) or retires the slot under `BuiltinForMatch`;
//! * a failed driver triggers the same ladder;
//! * an incompatible API range and an unfair driver are refused at install time
//!   (gate G5: the unfair mode does not exist in a release build).

use std::sync::{Arc, Mutex};

use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::input::{Command, Packet06FinishedTurn};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::driver::{
    DriverConfig, DriverError, DriverPhase, DriverSignal, DriverStatus, FallbackPolicy,
    PlayerDriver, DRIVER_API_VERSION,
};
use max_drivers::manifest::{DriverCaps, DriverKind, DriverManifest, Fairness};
use max_drivers::{DriverHost, DriverSlotState, DriverTurnOutcome, ScriptedDriver};

/// What the fake driver does when polled.
#[derive(Default)]
struct Behaviour {
    /// Polls before it signals `EndTurn` (0 вЂ” never).
    polls_before_end: u32,
    /// The driver reports `Failed`.
    failed: bool,
    /// Commands the driver returns on every poll.
    batch: Vec<Command>,
    /// Phases the driver was told about.
    phases: Vec<DriverPhase>,
    /// `shutdown` was called.
    shut_down: bool,
}

/// A controllable driver; sharing the log lets the test inspect the calls.
struct FakeDriver {
    manifest: DriverManifest,
    behaviour: Arc<Mutex<Behaviour>>,
    polls: u32,
}

impl FakeDriver {
    fn new(behaviour: Arc<Mutex<Behaviour>>) -> Self {
        Self {
            manifest: DriverManifest {
                id: "test.fake".to_string(),
                name: "Fake".to_string(),
                version: "0.1.0".to_string(),
                api_min: DRIVER_API_VERSION,
                api_max: DRIVER_API_VERSION,
                kind: DriverKind::Script,
                fairness: Fairness::Fair,
                capabilities: DriverCaps::default(),
            },
            behaviour,
            polls: 0,
        }
    }

    fn with_manifest(mut self, manifest: DriverManifest) -> Self {
        self.manifest = manifest;
        self
    }
}

impl PlayerDriver for FakeDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn configure(&mut self, _config: &DriverConfig) -> Result<(), DriverError> {
        Ok(())
    }

    fn on_phase(&mut self, phase: DriverPhase, _view: &PlayerView) {
        self.behaviour
            .lock()
            .expect("driver log")
            .phases
            .push(phase);

        if phase == DriverPhase::TurnStart {
            self.polls = 0;
        }
    }

    fn poll(&mut self, _view: &PlayerView) -> Vec<Command> {
        self.polls += 1;

        self.behaviour.lock().expect("driver log").batch.clone()
    }

    fn signal(&mut self) -> Option<DriverSignal> {
        let before = self.behaviour.lock().expect("driver log").polls_before_end;

        if before != 0 && self.polls >= before {
            Some(DriverSignal::EndTurn)
        } else {
            None
        }
    }

    fn status(&self) -> DriverStatus {
        if self.behaviour.lock().expect("driver log").failed {
            DriverStatus::Failed {
                message: "fake failure".to_string(),
            }
        } else {
            DriverStatus::Ready
        }
    }

    fn shutdown(&mut self) {
        self.behaviour.lock().expect("driver log").shut_down = true;
    }
}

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

fn config(fallback: FallbackPolicy, timeout_polls: u32) -> DriverConfig {
    DriverConfig {
        fallback,
        turn_timeout_polls: timeout_polls,
        ..DriverConfig::for_slot(TeamId::GREEN)
    }
}

fn install(
    host: &mut DriverHost,
    behaviour: Arc<Mutex<Behaviour>>,
    config: DriverConfig,
) -> Result<(), DriverError> {
    host.install(TeamId::GREEN, Box::new(FakeDriver::new(behaviour)), config)
}

#[test]
fn the_turn_window_closes_the_turn_under_pass() {
    let universe = world();
    let behaviour = Arc::new(Mutex::new(Behaviour {
        polls_before_end: 0,
        ..Behaviour::default()
    }));
    let mut host = DriverHost::new();
    install(&mut host, behaviour, config(FallbackPolicy::Pass, 2)).expect("install");

    host.begin_turn(TeamId::GREEN, &view(&universe));

    let mut outcome = DriverTurnOutcome::Continue;
    for _ in 0..4 {
        let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());
        outcome = report.outcome;

        if outcome != DriverTurnOutcome::Continue {
            break;
        }
    }

    assert_eq!(
        outcome,
        DriverTurnOutcome::EndTurn,
        "Pass closes the turn without orders"
    );
    assert_eq!(host.stats(TeamId::GREEN).expect("stats").timeouts, 1);
}

#[test]
fn the_turn_window_hands_the_turn_to_the_builtin_ai_by_default() {
    let universe = world();
    let behaviour = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();
    // The owner default: `BuiltinForTurn` (`ai-plugin-design.md` В§9.0 item 2).
    assert_eq!(FallbackPolicy::default(), FallbackPolicy::BuiltinForTurn);
    install(&mut host, behaviour, config(FallbackPolicy::default(), 2)).expect("install");

    host.begin_turn(TeamId::GREEN, &view(&universe));

    let mut outcome = DriverTurnOutcome::Continue;
    for _ in 0..4 {
        let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());
        outcome = report.outcome;

        if outcome != DriverTurnOutcome::Continue {
            break;
        }
    }

    assert_eq!(outcome, DriverTurnOutcome::FallbackTurn);
    // The turn belongs to the port's own AI from now on: the driver is not polled for
    // the rest of it, and it must not be asked to act again in the same turn.
    assert_eq!(
        host.slot_state(TeamId::GREEN),
        Some(DriverSlotState::Suspended)
    );
    assert!(
        !host.has_driver(TeamId::GREEN),
        "the caller must run the built-in AI path for the rest of this turn"
    );
    let again = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());
    assert_eq!(
        again.outcome,
        DriverTurnOutcome::NoDriver,
        "a suspended driver never acts in a turn it lost"
    );

    // The next turn gives the slot back to the driver.
    assert!(host.begin_turn(TeamId::GREEN, &view(&universe)));
    assert_eq!(
        host.slot_state(TeamId::GREEN),
        Some(DriverSlotState::Running)
    );
    assert!(host.has_driver(TeamId::GREEN));
}

#[test]
fn a_failed_driver_falls_back_and_builtin_for_match_retires_the_slot() {
    let universe = world();
    let behaviour = Arc::new(Mutex::new(Behaviour {
        failed: true,
        ..Behaviour::default()
    }));
    let mut host = DriverHost::new();
    install(
        &mut host,
        behaviour.clone(),
        config(FallbackPolicy::BuiltinForMatch, 100),
    )
    .expect("install");

    host.begin_turn(TeamId::GREEN, &view(&universe));
    let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());

    assert_eq!(report.outcome, DriverTurnOutcome::FallbackMatch);
    assert!(!host.has_driver(TeamId::GREEN), "the slot is retired");
    assert!(
        behaviour.lock().expect("driver log").shut_down,
        "a retired driver is shut down"
    );
    assert_eq!(host.stats(TeamId::GREEN).expect("stats").failures, 1);

    let again = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());
    assert_eq!(again.outcome, DriverTurnOutcome::NoDriver);
}

#[test]
fn a_driver_that_ends_its_turn_keeps_its_orders() {
    let universe = world();
    let tank = universe.snapshot().unit_ids_in_order()[0];

    let behaviour = Arc::new(Mutex::new(Behaviour {
        polls_before_end: 1,
        batch: vec![Command::FinishedTurn(Packet06FinishedTurn {
            team: TeamId::GREEN,
        })],
        ..Behaviour::default()
    }));
    let mut host = DriverHost::new();
    install(
        &mut host,
        behaviour.clone(),
        config(FallbackPolicy::Pass, 100),
    )
    .expect("install");

    host.begin_turn(TeamId::GREEN, &view(&universe));
    let report = host.poll_turn(TeamId::GREEN, &view(&universe), universe.snapshot());

    assert_eq!(report.outcome, DriverTurnOutcome::EndTurn);
    assert_eq!(report.orders.len(), 1);
    assert_eq!(host.stats(TeamId::GREEN).expect("stats").orders_accepted, 1);

    // The driver's own turn-close packet is its to send, and it is filtered for the
    // right team (gate G4: a foreign `06` would be dropped instead).
    assert_eq!(
        report.orders[0],
        Command::FinishedTurn(Packet06FinishedTurn {
            team: TeamId::GREEN
        })
    );

    host.end_turn(TeamId::GREEN, &view(&universe));
    assert_eq!(
        behaviour.lock().expect("driver log").phases,
        vec![DriverPhase::TurnStart, DriverPhase::TurnEnd]
    );
    let _ = tank;
}

#[test]
fn an_incompatible_api_range_is_refused() {
    let behaviour = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();
    let manifest = DriverManifest {
        api_min: DRIVER_API_VERSION + 1,
        api_max: DRIVER_API_VERSION + 3,
        ..FakeDriver::new(behaviour.clone()).manifest
    };
    let driver = FakeDriver::new(behaviour).with_manifest(manifest);

    let error = host
        .install(
            TeamId::GREEN,
            Box::new(driver),
            config(FallbackPolicy::Pass, 10),
        )
        .expect_err("an incompatible driver must be refused");

    assert!(
        matches!(error, DriverError::ApiVersion { .. }),
        "got {error:?}"
    );
    assert!(!host.has_driver(TeamId::GREEN));
}

#[test]
fn an_unfair_driver_is_refused_in_a_release_build() {
    // Gate G5 at the driver level: the manifest asks for the unfair observation, and
    // a build without `dev-unfair-observer` cannot install it at all.
    if max_core::observer::full_visibility_available() {
        return;
    }

    let behaviour = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();
    let manifest = DriverManifest {
        fairness: Fairness::Unfair,
        ..FakeDriver::new(behaviour.clone()).manifest
    };
    let driver = FakeDriver::new(behaviour).with_manifest(manifest);

    let error = host
        .install(
            TeamId::GREEN,
            Box::new(driver),
            config(FallbackPolicy::Pass, 10),
        )
        .expect_err("an unfair driver must be refused");

    assert_eq!(error, DriverError::UnfairModeUnavailable);
}

#[test]
fn the_same_driver_id_cannot_lead_two_slots() {
    let first = Arc::new(Mutex::new(Behaviour::default()));
    let second = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();

    host.install(
        TeamId::GREEN,
        Box::new(FakeDriver::new(first)),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("first install");

    let error = host
        .install(
            TeamId::BLUE,
            Box::new(FakeDriver::new(second)),
            DriverConfig::for_slot(TeamId::BLUE),
        )
        .expect_err("a duplicate id must be refused");

    assert!(
        matches!(error, DriverError::DuplicateId(_)),
        "got {error:?}"
    );
    assert_eq!(
        host.install(
            TeamId::RED,
            Box::new(ScriptedDriver::new()),
            DriverConfig::for_slot(TeamId::RED)
        )
        .map_err(|error| format!("{error:?}")),
        Ok(())
    );
}

#[test]
fn a_slot_outside_the_playable_teams_is_refused() {
    let behaviour = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();

    let error = host
        .install(
            TeamId::ALIEN,
            Box::new(FakeDriver::new(behaviour)),
            DriverConfig::for_slot(TeamId::ALIEN),
        )
        .expect_err("the derelict slot is not a team");

    assert!(matches!(error, DriverError::Rejected(_)), "got {error:?}");
}

#[test]
fn shutdown_all_releases_every_driver() {
    let behaviour = Arc::new(Mutex::new(Behaviour::default()));
    let mut host = DriverHost::new();
    install(
        &mut host,
        behaviour.clone(),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("install");

    host.shutdown_all();

    assert!(behaviour.lock().expect("driver log").shut_down);
    assert!(!host.has_driver(TeamId::GREEN));
}
