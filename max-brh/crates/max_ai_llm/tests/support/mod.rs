//! The integration harness of the LLM gates: a mock OpenAI-compatible server and a
//! deterministic match world with one LLM-led slot.
//!
//! `ai-plugin-design.md` §7 (phase P2) requires the LLM path to be proven **without a
//! real API**: the gates drive the adapter against `127.0.0.1` and assert on the
//! commands, the statuses and the replay, never on a provider.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType, VictoryType};
use max_core::game::SlotDriver;
use max_core::geo::{Point, MAP_TILES};
use max_core::input::Command;
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_drivers::{DriverConfig, DriverHost, DriverPoll, DriverTurnOutcome};

use max_ai_llm::config::{LlmMode, LlmSettings, ProviderConfig};

/// One scripted answer of the mock server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// HTTP status.
    pub status: u16,
    /// Body.
    pub body: String,
    /// Latency before the answer (the client's timeout is the observable).
    pub delay: Duration,
}

impl Reply {
    /// A `200` with a JSON body.
    pub fn json(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    /// A response with an explicit status.
    pub fn status(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    /// The same answer after `delay`.
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;

        self
    }
}

/// A real HTTP/1.1 server on `127.0.0.1`, answering one request per scripted reply.
///
/// This exercises the crate's own transport (not only the injected mock): the request
/// line, headers and body are read from a socket, and the answer is written the way a
/// provider writes it.
pub struct MockServer {
    port: u16,
    handle: Option<JoinHandle<()>>,
    requests: Arc<Mutex<Vec<String>>>,
    stopped: Arc<AtomicBool>,
}

impl MockServer {
    /// Starts a server that answers `replies` in order (a request beyond the script gets a
    /// `500`, so a test never hangs on an unexpected call).
    pub fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let log = Arc::clone(&requests);
        let flag = Arc::clone(&stopped);

        let handle = thread::spawn(move || {
            for reply in replies {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };

                let request = read_request(&mut stream);
                log.lock()
                    .expect("the request log is never poisoned")
                    .push(request);

                if !reply.delay.is_zero() {
                    thread::sleep(reply.delay);
                }

                let head = format!(
                    "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.status,
                    reply.body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(reply.body.as_bytes());
                let _ = stream.flush();
            }

            flag.store(true, Ordering::SeqCst);
        });

        Self {
            port,
            handle: Some(handle),
            requests,
            stopped,
        }
    }

    /// The base URL an `OpenAI`-compatible client appends `/chat/completions` to.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    /// The raw requests the client sent, in order.
    pub fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .expect("the request log is never poisoned")
            .clone()
    }

    /// How many requests arrived.
    pub fn request_count(&self) -> usize {
        self.requests
            .lock()
            .expect("the request log is never poisoned")
            .len()
    }

    /// Whether the script is exhausted.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Waits for the server thread to finish reading its script (with a bound).
    pub fn finish(mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        // The thread may be blocked on `accept` when a test asserts early; it is a
        // detached helper, not a resource the test owns.
        let _ = self.handle.take();
    }
}

/// Reads one HTTP request: the header block plus the `Content-Length` body.
fn read_request(stream: &mut std::net::TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1_500)));

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];

    loop {
        let read = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => break,
        };

        buffer.extend_from_slice(&chunk[..read]);

        if let Some(index) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buffer[..index]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);

            if buffer.len() >= index + 4 + length {
                break;
            }
        }
    }

    String::from_utf8_lossy(&buffer).into_owned()
}

/// A world with one land map, an own army (a builder, a tank, a factory, a mine) and a
/// visible enemy tank — enough for every tool of §5.2.
pub fn world() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    for (x, y) in [(26, 20), (18, 20)] {
        map.resources.set(
            x,
            y,
            ResourceMapEntry::new(
                6,
                Some(ResourceKind::Raw),
                team_visibility_bit(TeamId::RED.0),
            ),
        );
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_victory_type(VictoryType::Duration);
    universe.set_victory_limit(10_000);
    universe.set_rng_seed(0x5EED_1234);
    universe.set_fast_movement(true);

    universe
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(20, 20), 0)
        .expect("the builder");
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(21, 20), 0)
        .expect("the tank");
    universe
        .spawn_unit(
            UnitType::HeavyVehiclePlant,
            TeamId::RED,
            Point::new(22, 20),
            0,
        )
        .expect("the factory");
    universe
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(23, 20), 0)
        .expect("the mine");

    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(30, 20), 0)
        .expect("the enemy");

    {
        let unit = universe.unit_mut(enemy).expect("the enemy");

        for slot in [TeamId::RED, TeamId::GREEN] {
            unit.visible_to_team[slot.0 as usize] = true;
            unit.spotted_by_team[slot.0 as usize] = true;
        }
    }

    universe
}

/// The fog-of-war projection of `slot`.
pub fn view(universe: &GameUniverse, slot: TeamId) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), slot).expect("the slot is playable")
}

/// The ids of the scenario units, in spawn order.
pub struct Ids {
    pub builder: u16,
    pub tank: u16,
    pub factory: u16,
    pub mine: u16,
    pub enemy: u16,
}

/// Reads the scenario ids from the observation (ids are not hard-coded: the harness must
/// survive a change of the spawn order).
pub fn ids(universe: &GameUniverse) -> Ids {
    let view = view(universe, TeamId::RED);
    let by_type = |unit_type: UnitType| {
        view.own_units
            .iter()
            .find(|unit| unit.unit_type == unit_type)
            .map(|unit| unit.id)
            .expect("the scenario spawned that type")
    };

    Ids {
        builder: by_type(UnitType::Constructor),
        tank: by_type(UnitType::Tank),
        factory: by_type(UnitType::HeavyVehiclePlant),
        mine: by_type(UnitType::MiningStation),
        enemy: view
            .visible_units
            .first()
            .map(|unit| unit.id)
            .expect("the scenario spawned a visible enemy"),
    }
}

/// The slot settings of a server (turn-based by default).
pub fn settings(base_url: &str) -> LlmSettings {
    LlmSettings {
        provider: ProviderConfig {
            base_url: base_url.to_string(),
            model: "mock-model".to_string(),
            api_key: "test-key".to_string(),
            request_timeout_ms: 1_500,
            max_attempts: 3,
            retry_backoff_ms: 5,
            max_output_tokens: 256,
            ..ProviderConfig::default()
        },
        request_deadline_polls: 400,
        ..LlmSettings::default()
    }
}

/// [`settings`] with an explicit turn shape.
pub fn settings_mode(base_url: &str, mode: LlmMode) -> LlmSettings {
    LlmSettings {
        mode,
        ..settings(base_url)
    }
}

/// An OpenAI-compatible `tool_calls` completion body.
pub fn completion(calls: &[(&str, &str)]) -> String {
    let tool_calls: Vec<serde_json::Value> = calls
        .iter()
        .map(|(name, arguments)| {
            serde_json::json!({
                "id": format!("call_{name}"),
                "type": "function",
                "function": {"name": name, "arguments": arguments}
            })
        })
        .collect();

    serde_json::json!({
        "choices": [{"message": {"role": "assistant", "content": null, "tool_calls": tool_calls}}],
        "usage": {"prompt_tokens": 900, "completion_tokens": 60, "total_tokens": 960}
    })
    .to_string()
}

/// Installs the driver for `slot` and marks the slot as externally led (the engine seam
/// of §3.3).
pub fn install(
    host: &mut DriverHost,
    universe: &mut GameUniverse,
    slot: TeamId,
    driver: Box<dyn max_drivers::PlayerDriver>,
) {
    let config = DriverConfig::for_slot(slot).with_match_seed(0x5EED_1234);

    host.install(slot, driver, config)
        .expect("the LLM driver installs for a playable slot");
    universe.set_slot_driver(slot, SlotDriver::External);
}

/// The result of one scripted match run.
pub struct MatchRun {
    /// `snapshot_bytes` after every tick, in order.
    pub snapshots: Vec<Vec<u8>>,
    /// `(tick index, commands)` for every batch the driver produced.
    pub commands: Vec<(u64, Vec<Command>)>,
    /// Tick indices **before** which the application closed a turn (the same host
    /// decision a replay has to make: it is not part of the LLM's output).
    pub closes: Vec<u64>,
    /// How many ticks the run took.
    pub ticks: u64,
    /// The turn outcomes the host reported.
    pub outcomes: Vec<DriverTurnOutcome>,
}

/// Runs `turns` turns of the LLM-led slot through the real host and the real engine.
///
/// The frame order is the design's fixed phase (§4.6.5): poll → submit → tick.
pub fn run_turns(
    universe: &mut GameUniverse,
    host: &mut DriverHost,
    slot: TeamId,
    turns: usize,
    max_polls: usize,
) -> MatchRun {
    let mut run = MatchRun {
        snapshots: Vec::new(),
        commands: Vec::new(),
        closes: Vec::new(),
        ticks: 0,
        outcomes: Vec::new(),
    };

    universe.begin_local_round();

    for _ in 0..turns {
        let active = universe.snapshot().active_turn_team();

        if active != slot {
            break;
        }

        host.begin_turn(active, &view(universe, active));

        let mut closed = false;

        for _ in 0..max_polls {
            let observation = view(universe, active);
            let poll: DriverPoll = host.poll_turn(active, &observation, universe.snapshot());

            run.outcomes.push(poll.outcome);

            if !poll.orders.is_empty() {
                run.commands.push((run.ticks, poll.orders.clone()));

                for command in &poll.orders {
                    universe.submit(command.clone());
                }
            }

            universe.tick();
            run.ticks += 1;
            run.snapshots.push(universe.snapshot().snapshot_bytes());

            match poll.outcome {
                DriverTurnOutcome::Continue => {}
                DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => {
                    closed = true;

                    break;
                }
                DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch => {
                    return run;
                }
            }
        }

        if !closed {
            return run;
        }

        host.end_turn(active, &view(universe, active));

        // The application's turn close is a host decision, not the model's output: the
        // replay must make the same one at the same tick.
        run.closes.push(run.ticks);

        if universe.end_local_turn(active) {
            break;
        }

        while universe.turn_close_pending() {
            universe.tick();
            run.ticks += 1;
            run.snapshots.push(universe.snapshot().snapshot_bytes());
        }
    }

    run
}

/// Replays the recorded batches into a **fresh** world and returns the snapshots.
///
/// `commands` is the command log the LLM run produced, `closes` the ticks before which
/// the application closed a turn — the two things a replay needs; the LLM itself is
/// replaced by the recording, no HTTP request is made.
///
/// `driver_slots` is part of the **match configuration**, not of the LLM's output: the
/// slots led from outside are marked `SlotDriver::External` before the round starts, so
/// the engine does not run the built-in AI for them (which would change the state and
/// would be a different match). The replay header records that configuration (N10).
pub fn replay_ticks(
    universe: &mut GameUniverse,
    driver_slots: &[TeamId],
    commands: &[(u64, Vec<Command>)],
    closes: &[u64],
    total_ticks: u64,
) -> Vec<Vec<u8>> {
    for slot in driver_slots {
        universe.set_slot_driver(*slot, SlotDriver::External);
    }

    universe.begin_local_round();

    let mut snapshots = Vec::new();
    let mut submitted = 0usize;

    for tick in 0..total_ticks {
        while submitted < commands.len() && commands[submitted].0 == tick {
            for command in &commands[submitted].1 {
                universe.submit(command.clone());
            }

            submitted += 1;
        }

        if closes.contains(&tick) {
            let active = universe.snapshot().active_turn_team();
            let _ = universe.end_local_turn(active);
        }

        universe.tick();
        snapshots.push(universe.snapshot().snapshot_bytes());
    }

    snapshots
}

/// A digest of a snapshot sequence (the replay comparison without dumping megabytes).
pub fn snapshots_digest(snapshots: &[Vec<u8>]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;

    for snapshot in snapshots {
        for byte in snapshot {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }

        hash = hash.wrapping_add(snapshot.len() as u64);
    }

    hash
}

/// The first index at which two snapshot sequences differ.
pub fn first_difference(left: &[Vec<u8>], right: &[Vec<u8>]) -> Option<usize> {
    left.iter()
        .zip(right)
        .position(|(left, right)| left != right)
        .or_else(|| (left.len() != right.len()).then_some(left.len().min(right.len())))
}
