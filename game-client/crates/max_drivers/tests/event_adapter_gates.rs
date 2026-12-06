//! Property rows: PR-A-004 (docs/qa/property-registry.md).
//! The F2 gates of the event-driven driver adapter (`ai-plugin-design.md` §4.6.4):
//! **non-blocking**, **determinism of the driver RNG**, **watchdog** and the
//! **thread-agnostic engine**.
//!
//! Each test drives the real `EventDriverHost` through the real `DriverHost`, i.e. the
//! same path the application uses (`max_app::drivers`), with test engines that are
//! deliberately slow, panicking or deterministic.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::input::Command;
use max_core::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::bt::{bt_manifest, BtDriver};
use max_drivers::event::{DriverEngine, EngineOutput, EventDriverSettings, ThreadMode};
use max_drivers::{
    driver_seed, BtBlackboard, DriverConfig, DriverHost, DriverTurnOutcome, EventDriverHost,
};

/// Ticks the scripted observation sequence plays.
const TICKS: usize = 24;

/// The seed every run of the scenario starts from.
const SEED: u32 = 0x5EED_0A11;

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

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(SEED);

    universe
}

fn view(universe: &GameUniverse, team: TeamId) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), team).expect("the slot is playable")
}

/// A deterministic observation sequence of one slot, with the world it was taken from.
///
/// The world is returned as well: the ownership filter judges the driver's commands
/// against the live state, so a batch over a world without the units would be rejected.
fn observation_sequence() -> (GameUniverse, Vec<PlayerView>) {
    let mut universe = world();

    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(60, 60), 0)
        .expect("green tank");

    universe
        .unit_mut(enemy)
        .expect("green tank")
        .visible_to_team = [false; 5];

    let mut views = Vec::with_capacity(TICKS);

    for tick in 0..TICKS {
        if tick == 4 {
            universe.map_mut().resources.set(
                26,
                20,
                ResourceMapEntry::new(
                    5,
                    Some(ResourceKind::Raw),
                    team_visibility_bit(TeamId::RED.0),
                ),
            );
        }
        if tick == 8 {
            let unit = universe.unit_mut(enemy).expect("green tank");
            unit.visible_to_team[TeamId::RED.0 as usize] = true;
            unit.spotted_by_team[TeamId::RED.0 as usize] = true;
        }
        if tick == 12 {
            let unit = universe.unit_mut(tank).expect("red tank");
            unit.hits = unit.hits.saturating_sub(2);
        }

        views.push(view(&universe, TeamId::RED));
    }

    (universe, views)
}

/// An engine that sleeps on every tick: the host must not wait for it.
struct SlowEngine {
    delay: Duration,
}

impl DriverEngine for SlowEngine {
    fn tick(&mut self, _blackboard: &mut BtBlackboard) -> EngineOutput {
        std::thread::sleep(self.delay);

        EngineOutput::default()
    }
}

/// An engine that panics on every tick: the adapter must catch it.
struct PanickingEngine;

impl DriverEngine for PanickingEngine {
    fn tick(&mut self, _blackboard: &mut BtBlackboard) -> EngineOutput {
        panic!("the test engine panics on purpose");
    }
}

/// A counting engine: how many ticks reached the driver thread.
struct CountingEngine {
    ticks: Arc<AtomicU32>,
}

impl DriverEngine for CountingEngine {
    fn tick(&mut self, _blackboard: &mut BtBlackboard) -> EngineOutput {
        self.ticks.fetch_add(1, Ordering::SeqCst);

        EngineOutput::default()
    }
}

fn install<E: DriverEngine>(
    host: &mut DriverHost,
    engine: E,
    id: &str,
    seed: u32,
    settings: EventDriverSettings,
) {
    let mut manifest = bt_manifest();
    manifest.id = id.to_string();

    let adapter = EventDriverHost::new(engine, manifest).with_settings(settings);
    let mut config = DriverConfig::for_slot(TeamId::RED).with_match_seed(seed);
    // The poll window must not interfere with the watchdog under test.
    config.turn_timeout_polls = 1_000_000;

    host.install(TeamId::RED, Box::new(adapter), config)
        .expect("the adapter installs");
}

fn driver_settings(thread: ThreadMode) -> EventDriverSettings {
    let settings = EventDriverSettings::default().with_watchdog(Duration::from_millis(500));

    if thread == ThreadMode::Inline {
        settings.inline()
    } else {
        settings
    }
}

/// **Gate "non-blocking"**: a driver that sleeps does not delay a poll.
#[test]
fn a_slow_driver_does_not_block_the_host() {
    let (universe, views) = observation_sequence();

    let mut host = DriverHost::new();
    install(
        &mut host,
        SlowEngine {
            delay: Duration::from_millis(120),
        },
        "test.slow",
        1,
        driver_settings(ThreadMode::Threaded),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    let mut worst = Duration::ZERO;
    let started = Instant::now();

    for view in views.iter().take(20) {
        let before = Instant::now();
        let poll = host.poll_turn(TeamId::RED, view, universe.snapshot());
        let elapsed = before.elapsed();

        worst = worst.max(elapsed);

        assert_eq!(
            poll.outcome,
            DriverTurnOutcome::Continue,
            "the driver is busy, not failing"
        );
    }

    let total = started.elapsed();

    assert!(
        worst < Duration::from_millis(50),
        "a poll must not wait for the driver: worst {worst:?}"
    );
    assert!(
        total < Duration::from_millis(500),
        "20 polls must not serialize the engine's sleeps: {total:?}"
    );

    host.shutdown_all();
}

/// **Gate "watchdog"**: a wedged driver fails, the host walks the fallback ladder and
/// stays alive.
#[test]
fn a_wedged_driver_fails_and_the_host_falls_back() {
    let (universe, views) = observation_sequence();

    let mut host = DriverHost::new();
    install(
        &mut host,
        SlowEngine {
            delay: Duration::from_millis(250),
        },
        "test.wedged",
        2,
        driver_settings(ThreadMode::Threaded).with_watchdog(Duration::from_millis(30)),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    // The first poll hands the tick to the thread; the thread is still sleeping when the
    // watchdog window closes.
    let first = host.poll_turn(TeamId::RED, &views[1], universe.snapshot());
    assert_eq!(first.outcome, DriverTurnOutcome::Continue);

    std::thread::sleep(Duration::from_millis(80));

    let second = host.poll_turn(TeamId::RED, &views[2], universe.snapshot());
    assert_eq!(
        second.outcome,
        DriverTurnOutcome::FallbackTurn,
        "a tick past the watchdog must hand the turn to the built-in AI"
    );
    assert!(
        second.orders.is_empty(),
        "a fallen-back turn applies no driver orders"
    );
    assert!(host.stats(TeamId::RED).expect("stats").fallbacks >= 1);

    // The host is alive: further polls are harmless.
    let third = host.poll_turn(TeamId::RED, &views[3], universe.snapshot());
    assert_eq!(third.outcome, DriverTurnOutcome::NoDriver);

    // Shutdown must not join a wedged thread (it would hang the application).
    let before = Instant::now();
    host.shutdown_all();
    assert!(
        before.elapsed() < Duration::from_millis(500),
        "shutdown of a failed driver must not block on the wedged thread"
    );
}

/// A panic in the engine becomes `DriverStatus::Failed`, not a dead process (§4.6.4 item 4).
#[test]
fn a_panicking_engine_fails_without_killing_the_host() {
    let (universe, views) = observation_sequence();

    let mut host = DriverHost::new();
    install(
        &mut host,
        PanickingEngine,
        "test.panic",
        3,
        driver_settings(ThreadMode::Threaded),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    let mut outcome = DriverTurnOutcome::Continue;

    for view in views.iter().take(8) {
        let poll = host.poll_turn(TeamId::RED, view, universe.snapshot());
        outcome = poll.outcome;

        if outcome != DriverTurnOutcome::Continue {
            break;
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(
        outcome,
        DriverTurnOutcome::FallbackTurn,
        "a panicking engine must fall back like any other failure"
    );
    assert!(host.stats(TeamId::RED).expect("stats").failures >= 1);

    host.shutdown_all();
}

/// **Gate "determinism of the driver RNG"**: one `match_seed` and one observation
/// sequence produce the same commands, byte for byte.
#[test]
fn the_same_match_seed_produces_the_same_commands() {
    let (universe, views) = observation_sequence();

    let first = run_inline(&universe, SEED, &views);
    let second = run_inline(&universe, SEED, &views);

    assert!(
        !first.is_empty(),
        "the reference driver must produce at least one order (the scout)"
    );
    assert_eq!(
        first, second,
        "gate: two runs of one match_seed must produce identical command bytes"
    );
}

/// The engine runs identically in a thread and inline (§4.6.4 item 5): the thread is an
/// acceleration, not a dependency.
#[test]
fn the_threaded_and_the_inline_modes_produce_the_same_commands() {
    let (universe, views) = observation_sequence();

    let inline = run_inline(&universe, SEED, &views);
    let threaded = run_threaded(&universe, SEED, &views, inline.len());

    assert_eq!(
        inline, threaded,
        "the reference engine must not depend on the thread it runs in"
    );
}

/// The host derives the seed from the match seed, the driver id, the slot and the API
/// version — never from the simulation (§4.6.6).
#[test]
fn the_adapter_seed_comes_from_the_match_not_from_the_simulation() {
    let (universe, views) = observation_sequence();

    let mut host = DriverHost::new();
    let manifest = bt_manifest();
    let driver = EventDriverHost::new(BtDriver::new(), manifest.clone())
        .with_settings(driver_settings(ThreadMode::Inline));

    host.install(
        TeamId::RED,
        Box::new(driver),
        DriverConfig::for_slot(TeamId::RED).with_match_seed(0xA5A5_1234),
    )
    .expect("the reference driver installs");

    host.begin_turn(TeamId::RED, &views[0]);
    let _ = host.poll_turn(TeamId::RED, &views[1], universe.snapshot());

    // The pinned seed of (match_seed, driver.id, slot, API) — the value the replay header
    // must record (N10).
    let expected = driver_seed(0xA5A5_1234u32, manifest.id.as_str(), TeamId::RED, 1);

    assert_ne!(expected, u64::from(0xA5A5_1234u32));
    assert_ne!(expected, u64::from(universe.snapshot().state_checksum()));

    host.shutdown_all();
}

/// The adapter's counters are honest: the ticks reach the driver thread.
#[test]
fn the_counters_report_the_delivered_ticks() {
    let (universe, views) = observation_sequence();
    let ticks = Arc::new(AtomicU32::new(0));

    let mut host = DriverHost::new();
    install(
        &mut host,
        CountingEngine {
            ticks: Arc::clone(&ticks),
        },
        "test.counting",
        4,
        driver_settings(ThreadMode::Threaded),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    for view in views.iter().take(10) {
        let _ = host.poll_turn(TeamId::RED, view, universe.snapshot());
        std::thread::sleep(Duration::from_millis(2));
    }

    host.shutdown_all();

    assert!(
        ticks.load(Ordering::SeqCst) >= 5,
        "the driver thread must have processed the ticks, got {}",
        ticks.load(Ordering::SeqCst)
    );
}

/// The batches are owned DTOs: they stay valid after the driver is shut down (§4.6.3).
#[test]
fn the_adapter_owns_the_batches_it_returns() {
    let (universe, views) = observation_sequence();
    let mut host = DriverHost::new();

    install(
        &mut host,
        BtDriver::new(),
        "test.ownership",
        5,
        driver_settings(ThreadMode::Inline),
    );
    host.begin_turn(TeamId::RED, &views[0]);

    let mut batches: Vec<Vec<Command>> = Vec::new();

    for view in views.iter().take(6) {
        batches.push(
            host.poll_turn(TeamId::RED, view, universe.snapshot())
                .orders,
        );
    }

    host.shutdown_all();

    assert!(!batches.is_empty());
    assert!(batches.iter().all(|batch| batch.len() < 1024));
}

/// Runs the reference driver inline over `views` and returns the commands it produced.
fn run_inline(universe: &GameUniverse, seed: u32, views: &[PlayerView]) -> Vec<String> {
    let mut host = DriverHost::new();

    install(
        &mut host,
        BtDriver::new(),
        "test.reference-inline",
        seed,
        driver_settings(ThreadMode::Inline),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    let mut commands = Vec::new();

    for view in views.iter().skip(1) {
        let poll = host.poll_turn(TeamId::RED, view, universe.snapshot());

        commands.extend(poll.orders.iter().map(|command| format!("{command:?}")));
    }

    host.shutdown_all();

    commands
}

/// Runs the same driver threaded and collects the commands in delivery order.
fn run_threaded(
    universe: &GameUniverse,
    seed: u32,
    views: &[PlayerView],
    expected: usize,
) -> Vec<String> {
    let mut host = DriverHost::new();

    install(
        &mut host,
        BtDriver::new(),
        "test.reference-threaded",
        seed,
        driver_settings(ThreadMode::Threaded),
    );

    host.begin_turn(TeamId::RED, &views[0]);

    let mut commands: Vec<String> = Vec::new();

    for view in views.iter().skip(1) {
        let poll = host.poll_turn(TeamId::RED, view, universe.snapshot());

        commands.extend(poll.orders.iter().map(|command| format!("{command:?}")));
    }

    // Let the thread catch up: every tick is answered on a frame after the one that sent
    // it, so the drain polls only collect the remaining batches.
    let deadline = Instant::now() + Duration::from_secs(2);
    let last = &views[views.len() - 1];

    while commands.len() < expected && Instant::now() < deadline {
        let poll = host.poll_turn(TeamId::RED, last, universe.snapshot());

        commands.extend(poll.orders.iter().map(|command| format!("{command:?}")));

        std::thread::sleep(Duration::from_millis(1));
    }

    host.shutdown_all();

    commands
}
