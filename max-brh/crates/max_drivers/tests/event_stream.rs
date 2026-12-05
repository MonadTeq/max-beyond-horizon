//! The P2 gates of the event **stream** itself (`ai-plugin-design.md` §4.6.3–§4.6.4):
//! the overflow rule (drop-oldest + loss counter + full resync with aggregated history)
//! and the **Fair Play** grep gate ("0 accesses to `GameState` from the driver thread").
//!
//! The resync test uses a recording engine: it keeps what the driver actually received
//! (the view, its history, the resync flag and the loss counter), so the test proves the
//! *driver's* side of the contract, not only the host's counters.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use max_drivers::bt::bt_manifest;
use max_drivers::event::{DriverEngine, EngineOutput, EventDriverSettings};
use max_drivers::{BtBlackboard, DriverConfig, DriverHost, DriverTurnOutcome, EventDriverHost};

/// What the driver thread saw (`W` as the engine receives it).
#[derive(Debug, Clone, Default)]
struct Seen {
    ticks: u32,
    resyncs: u32,
    lost_events: u64,
    /// `resources_opened` of the history attached to the last resync.
    opened_at_resync: usize,
    /// Window of the history attached to the last resync.
    window_at_resync: u32,
    /// `seq` of the last observed view.
    last_seq: u64,
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Seen>>);

impl Recorder {
    fn get(&self) -> Seen {
        self.0.lock().expect("recorder lock").clone()
    }
}

/// An engine that records what the blackboard holds on every tick.
struct RecordingEngine {
    recorder: Recorder,
}

impl DriverEngine for RecordingEngine {
    fn tick(&mut self, blackboard: &mut BtBlackboard) -> EngineOutput {
        let mut seen = self.recorder.0.lock().expect("recorder lock");

        seen.ticks += 1;
        seen.last_seq = blackboard.seq();

        if blackboard.resynced() {
            seen.resyncs += 1;
            seen.lost_events = blackboard.lost_events();
            seen.opened_at_resync = blackboard.history().resources_opened.len();
            seen.window_at_resync = blackboard.history().window_ticks;
        }

        EngineOutput::default()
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

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

fn view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot is playable")
}

/// The overflow rule: a full staging ring drops the **oldest** event, counts the loss and
/// the next delivery is a resync whose view carries the aggregated history.
#[test]
fn an_event_overflow_resyncs_with_the_aggregated_history() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    // Six hidden enemies: when they become visible in one observation, six events are
    // produced at once — more than the staging ring of this test keeps.
    let enemies: Vec<_> = (0..6)
        .map(|index| {
            let cell = Point::new(30 + index, 30);

            universe
                .spawn_unit(UnitType::Tank, TeamId::GREEN, cell, 0)
                .expect("green tank")
        })
        .collect();

    for id in &enemies {
        universe.unit_mut(*id).expect("green tank").visible_to_team = [false; 5];
    }

    let baseline = view(&universe);

    let recorder = Recorder::default();
    let mut host = DriverHost::new();
    let settings = EventDriverSettings::default()
        .with_event_capacity(2)
        .with_watchdog(Duration::from_millis(500));

    let adapter = EventDriverHost::new(
        RecordingEngine {
            recorder: recorder.clone(),
        },
        bt_manifest(),
    )
    .with_settings(settings);

    let mut config = DriverConfig::for_slot(TeamId::RED).with_match_seed(7);
    config.turn_timeout_polls = 1_000_000;

    host.install(TeamId::RED, Box::new(adapter), config)
        .expect("the recording driver installs");

    host.begin_turn(TeamId::RED, &baseline);

    // The first poll is the stream's first observation: it produces the phase only.
    let first = host.poll_turn(TeamId::RED, &baseline, universe.snapshot());
    assert_eq!(first.outcome, DriverTurnOutcome::Continue);

    // One resource cell opens: one aggregate event, and it enters the history.
    universe.map_mut().resources.set(
        40,
        40,
        ResourceMapEntry::new(
            7,
            Some(ResourceKind::Gold),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let with_resource = view(&universe);
    let second = host.poll_turn(TeamId::RED, &with_resource, universe.snapshot());
    assert_eq!(second.outcome, DriverTurnOutcome::Continue);

    // Six enemies appear at once: six events, a ring of two, an overflow.
    for id in &enemies {
        let unit = universe.unit_mut(*id).expect("green tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let crowded = view(&universe);
    let third = host.poll_turn(TeamId::RED, &crowded, universe.snapshot());
    assert_eq!(third.outcome, DriverTurnOutcome::Continue);

    // The resync needs a moment to reach the driver thread (the engine is quick, the
    // channel is asynchronous).
    let deadline = Instant::now() + Duration::from_secs(2);

    while recorder.get().resyncs == 0 && Instant::now() < deadline {
        let _ = host.poll_turn(TeamId::RED, &crowded, universe.snapshot());
        std::thread::sleep(Duration::from_millis(2));
    }

    let seen = recorder.get();

    assert_eq!(
        seen.resyncs, 1,
        "an overflow must produce exactly one resync, saw {seen:?}"
    );
    assert!(
        seen.lost_events > 0,
        "the resync must report the lost events, saw {seen:?}"
    );
    assert_eq!(
        seen.opened_at_resync, 1,
        "the resync view must carry the aggregated history (the opened resource)"
    );
    assert!(
        seen.window_at_resync >= 1,
        "the history window must cover at least one tick, saw {seen:?}"
    );

    host.shutdown_all();
}

/// **Gate "0 accesses to `GameState` from the driver thread"** (§4.6.3, §7 P2).
///
/// A structural check, not a promise: the modules that make up the driver side — the
/// channel, the adapter's thread body, the blackboard, the tree and the RNG — may only
/// name owned DTOs. Reading the simulation is impossible without one of the forbidden
/// identifiers below, so their absence is the gate.
#[test]
fn the_driver_side_never_names_the_simulation() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let sources = [
        "src/event/mod.rs",
        "src/event/channel.rs",
        "src/event/host.rs",
        "src/bt/mod.rs",
        "src/bt/blackboard.rs",
        "src/bt/tree.rs",
        "src/bt/driver.rs",
        "src/rng.rs",
    ];
    let forbidden = [
        "GameState",
        "StateRef",
        "GameUniverse",
        "StateDelta",
        "snapshot_bytes",
        "apply_now",
        "submit_remote",
    ];
    let mut checked = 0;

    for source in sources {
        let path = manifest_dir.join(source);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("cannot read {}: {error}", path.display());
        });

        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();

            // Comments describe the design (and quote its rule "no GameState"); the gate
            // is about the code.
            if trimmed.starts_with("//") {
                continue;
            }

            for token in forbidden {
                assert!(
                    !line.contains(token),
                    "gate: {source}:{} names `{token}` on the driver side: {line}",
                    index + 1
                );
            }

            checked += 1;
        }
    }

    assert!(
        checked > 500,
        "the gate must have inspected the driver sources, checked {checked} lines"
    );
}
