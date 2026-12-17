//! AI-vs-AI integration gate: two computer slots led by external drivers in one
//! [`GameUniverse`], **no human player**, through the real event/command channels.
//!
//! Scenario (`ai-plugin-design.md` §4.6, variant A — one process, headless):
//!
//! ```text
//!   GameUniverse::tick()
//!        │  per slot: PlayerView (FogOfWar)
//!        ▼
//!   DriverHost::poll_turn  ──►  EventDriverHost  ──►  AiEventStream + filter_for_ai
//!        │                                              │  (per-slot event channel)
//!        │                                              ▼
//!        │                                         BtDriver tree
//!        ▼                                              │
//!   fixed phase: submit the batches of the previous     │
//!   frame in the command queue, then tick               ▼
//!        ▲                                         command channel
//!        └──────────────────────────────────────────────┘
//! ```
//!
//! # Inline adapters in the match loop, threads in the thread gates
//!
//! The match loop installs the adapters in `ThreadMode::Inline` — the mode the
//! design names for exactly this purpose (§4.6.4 item 5: "the mode the tests use to
//! prove that the engine does not depend on the thread"). A batch is produced inside
//! `poll_turn`, so the per-tick snapshot sequence is a function of the match seed and
//! the drivers alone. A *threaded* match delivers batches on OS-scheduler time by
//! design, and a per-tick byte comparison of it would measure the scheduler, not the
//! AI. The threaded adapter (the same engine over the per-slot event/command
//! channels) is covered by the non-blocking and watchdog gates below; the inline and
//! threaded modes are already pinned to identical commands by
//! `tests/event_adapter_gates.rs`.
//!
//! Both slots are `TeamKind::Computer` + [`SlotDriver::External`]: the deterministic
//! core never calls `Ai_BeginTurn` for them, so every order comes from a driver. The
//! drivers are the reference behavior tree (`plugin.bt-tree`) installed under two
//! distinct ids — the host derives the RNG seed from
//! `(match_seed, driver_id, slot, DRIVER_API_VERSION)` (§4.6.6), so the two AIs have
//! different dice.
//!
//! The gates:
//!
//! 1. **Determinism** — two runs of one `match_seed` and the same drivers produce
//!    byte-identical `snapshot_bytes` on every tick and the same command log.
//! 2. **Fair Play (N12)** — a slot's blackboard contains only its own units and the
//!    enemies the fog of war actually exposes; a new enemy id appears only together
//!    with an `EnemySpotted` event; an injected "through the fog" event is dropped by
//!    [`filter_for_ai`].
//! 3. **Non-blocking** — a driver that sleeps 100 ms per tick does not delay the
//!    simulation clock of the main thread.
//! 4. **Watchdog** — a deliberately wedged tree becomes [`DriverStatus::Failed`], the
//!    host walks the fallback ladder and the main thread stays alive.
//! 5. **Command order** — the fixed-phase queue is keyed by `(batch_seq, driver_id)`,
//!    never by wall-clock arrival: a run with driver delays submits the same commands
//!    in the same order as a run without them.
//!
//! Test placement: `docs/development/test-organization.md` — integration tests
//! through the public API live in `tests/`, unit-level invariants stay in `src/`.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType, VictoryType};
use max_core::game::SlotDriver;
use max_core::geo::{Point, MAP_TILES};
use max_core::input::{Command, OrderPayload};
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::events::{filter_for_ai, AiEventStream, AiVisibleEvent};
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::{GameUniverse, StateRef};
use max_core::UnitTypeClassify;

use max_drivers::bt::{bt_manifest, BtDriver};
use max_drivers::event::{DriverEngine, EngineOutput, EventDriverSettings};
use max_drivers::{
    driver_seed, BtBlackboard, DriverConfig, DriverHost, DriverStatus, DriverTurnOutcome,
    EventDriverHost, DRIVER_API_VERSION,
};

/// The fixed match seed of the scenario (owner task).
const MATCH_SEED: u32 = 12345;

/// Tick budget of one match run. The reference demo tree reaches a stable stand-off
/// after the first exchange, so most of the budget is spent on turn transitions; the
/// budget, not a MatchEnd, terminates the run (the task allows "MatchEnd or N ticks").
const FRAME_LIMIT: usize = 20;

/// Stable driver ids of the two AI slots. They are different on purpose: the driver
/// seed (and therefore the tie-breaking dice of the tree) depends on the id.
const RED_DRIVER_ID: &str = "plugin.bt-tree.red";
const GREEN_DRIVER_ID: &str = "plugin.bt-tree.green";

/// The two playing slots of the scenario.
const SLOTS: [TeamId; 2] = [TeamId::RED, TeamId::GREEN];

// ---------------------------------------------------------------------------
// World
// ---------------------------------------------------------------------------

/// A flat, fully passable world with a symmetric 2-vs-2 tank setup.
///
/// The units start out of each other's scan radius (a tank scans 4 cells) and the
/// four one-step resource cells pull the scouts toward each other; the first contact
/// therefore happens **through the event stream**, not through the initial state.
fn world() -> GameUniverse {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );

    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    // Two one-step scouting targets per side. The first turn moves each side only
    // one cell toward the other, so neither slot sees an enemy in its first
    // observation (the event stream's baseline); the first contact is a transition
    // and therefore produces `EnemySpotted`.
    for (x, y) in [(23, 20), (23, 22), (27, 20), (27, 22)] {
        map.resources.set(
            x,
            y,
            ResourceMapEntry::new(4, Some(ResourceKind::Raw), both),
        );
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_player_team(TeamId::RED);
    universe.set_rng_seed(MATCH_SEED);
    // Double unit steps: the closing-turn drain walks a cell in half the ticks. The
    // determinism gates do not depend on the pace, and the faster drain keeps the
    // per-tick `snapshot_bytes` capture cheap enough for CI.
    universe.set_fast_movement(true);
    // A duration limit far above the frame budget: the scenario is terminated by
    // `FRAME_LIMIT`, not by the oracle's default 50-turn match.
    universe.set_victory_type(VictoryType::Duration);
    universe.set_victory_limit(10_000);

    for (team, grid) in [
        (TeamId::RED, Point::new(22, 20)),
        (TeamId::RED, Point::new(22, 22)),
        (TeamId::GREEN, Point::new(28, 20)),
        (TeamId::GREEN, Point::new(28, 22)),
    ] {
        universe
            .spawn_unit(UnitType::Tank, team, grid, 0)
            .expect("the scenario spawns a tank");
    }

    universe
}

/// The fog-of-war projection of one slot — the only input a driver gets.
fn view(universe: &GameUniverse, slot: TeamId) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), slot).expect("the scenario slot is playable")
}

/// The ground truth of "what the fog exposes to `slot`": every foreign unit with
/// `visible_to_team[slot]`, as `(id, team, x, y)`.
///
/// Only `ObjectKind::Unit` objects: effects (rubble, explosions, projectiles, trails),
/// decorations and plot props are not units and never enter the projection.
fn visible_truth(state: StateRef<'_>, slot: TeamId) -> Vec<(u16, u8, i16, i16)> {
    let mut visible = Vec::new();

    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else { continue };

        if unit.team == slot || !unit.unit_type.is_unit() {
            continue;
        }

        let exposed = unit
            .visible_to_team
            .get(usize::from(slot.0))
            .copied()
            .unwrap_or(false);

        if exposed {
            visible.push((unit.id.0, unit.team.0, unit.grid.x, unit.grid.y));
        }
    }

    visible.sort_unstable();
    visible
}

// ---------------------------------------------------------------------------
// Driver engines
// ---------------------------------------------------------------------------

/// Artificial wall-clock jitter of one driver, in engine ticks (`every == 0` — none).
#[derive(Debug, Clone, Copy)]
struct Jitter {
    /// Sleep once every this many ticks.
    every: u64,
    /// How long the tick sleeps.
    delay: Duration,
}

/// The reference tree with optional wall-clock jitter and an optional blackboard spy.
struct TestBtEngine {
    inner: BtDriver,
    slot: TeamId,
    tick_no: u64,
    jitter: Option<Jitter>,
    spy: Option<Arc<Mutex<Vec<BlackboardSample>>>>,
}

impl TestBtEngine {
    fn new(
        slot: TeamId,
        jitter: Option<Jitter>,
        spy: Option<Arc<Mutex<Vec<BlackboardSample>>>>,
    ) -> Self {
        Self {
            inner: BtDriver::new(),
            slot,
            tick_no: 0,
            jitter,
            spy,
        }
    }
}

impl DriverEngine for TestBtEngine {
    fn tick(&mut self, blackboard: &mut BtBlackboard) -> EngineOutput {
        if let Some(jitter) = self.jitter {
            if jitter.every > 0 && self.tick_no.is_multiple_of(jitter.every) {
                std::thread::sleep(jitter.delay);
            }
        }

        self.tick_no += 1;

        let output = self.inner.tick(blackboard);

        if let Some(spy) = &self.spy {
            spy.lock()
                .expect("the spy mutex is never poisoned")
                .push(BlackboardSample::capture(blackboard, self.slot));
        }

        output
    }
}

/// What one driver tick saw — the Fair Play evidence of the blackboard.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BlackboardSample {
    /// The slot whose blackboard this is.
    slot: TeamId,
    /// The observation counter the adapter handed to the blackboard.
    adapter_seq: u64,
    /// Own units, as `(id, team, x, y)`.
    own: Vec<(u16, u8, i16, i16)>,
    /// Foreign units the blackboard holds, as `(id, team, x, y)`.
    visible: Vec<(u16, u8, i16, i16)>,
    /// Ids of the `EnemySpotted` events currently in the journal.
    spotted_in_journal: Vec<u16>,
}

impl BlackboardSample {
    fn capture(blackboard: &BtBlackboard, slot: TeamId) -> Self {
        let view = blackboard
            .view()
            .expect("the adapter observes a view before it ticks the engine");

        let mut own: Vec<(u16, u8, i16, i16)> = view
            .own_units
            .iter()
            .map(|unit| (unit.id, unit.team.0, unit.grid.x, unit.grid.y))
            .collect();
        own.sort_unstable();

        let mut visible: Vec<(u16, u8, i16, i16)> = view
            .visible_units
            .iter()
            .map(|unit| (unit.id, unit.team.0, unit.grid.x, unit.grid.y))
            .collect();
        visible.sort_unstable();

        let spotted_in_journal = blackboard
            .journal()
            .iter()
            .filter_map(|event| match event {
                AiVisibleEvent::EnemySpotted { unit, .. } => Some(unit.0),
                _ => None,
            })
            .collect();

        Self {
            slot,
            adapter_seq: blackboard.seq(),
            own,
            visible,
            spotted_in_journal,
        }
    }
}

/// An engine that sleeps on every tick while the flag is armed: the host must not
/// wait for it.
struct SlowEngine {
    delay: Duration,
    sleepy: Arc<AtomicBool>,
}

impl DriverEngine for SlowEngine {
    fn tick(&mut self, _blackboard: &mut BtBlackboard) -> EngineOutput {
        if self.sleepy.load(Ordering::Relaxed) {
            std::thread::sleep(self.delay);
        }

        EngineOutput::default()
    }
}

/// A deliberately wedged tree: its `tick` spins until the test releases it.
struct WedgedEngine {
    running: Arc<AtomicBool>,
    spins: Arc<AtomicU64>,
}

impl DriverEngine for WedgedEngine {
    fn tick(&mut self, _blackboard: &mut BtBlackboard) -> EngineOutput {
        while self.running.load(Ordering::Relaxed) {
            self.spins.fetch_add(1, Ordering::Relaxed);
            std::hint::spin_loop();
        }

        EngineOutput::default()
    }
}

// ---------------------------------------------------------------------------
// Installation helpers
// ---------------------------------------------------------------------------

/// The per-slot spy handles of one run.
#[derive(Default)]
struct Spies {
    slots: [Arc<Mutex<Vec<BlackboardSample>>>; 2],
}

impl Spies {
    fn for_slot(&self, slot: TeamId) -> Arc<Mutex<Vec<BlackboardSample>>> {
        Arc::clone(&self.slots[usize::from(slot.0)])
    }
}

fn driver_id(slot: TeamId) -> &'static str {
    match slot {
        TeamId::RED => RED_DRIVER_ID,
        TeamId::GREEN => GREEN_DRIVER_ID,
        _ => unreachable!("the scenario has exactly two driver slots"),
    }
}

fn driver_settings() -> EventDriverSettings {
    EventDriverSettings::default().inline()
}

/// Installs one inline reference-tree driver for `slot`.
///
/// One [`EventDriverHost`] is one adapter: its own `AiEventStream`, its own event
/// staging ring and its own command batch. The two slots never share a channel; the
/// fixed-phase [`CommandBatch`] queue only merges their outputs by a deterministic
/// key.
fn install_bt(
    host: &mut DriverHost,
    universe: &mut GameUniverse,
    slot: TeamId,
    jitter: Option<Jitter>,
    spy: Option<Arc<Mutex<Vec<BlackboardSample>>>>,
) {
    let mut manifest = bt_manifest();
    manifest.id = driver_id(slot).to_string();

    let engine = TestBtEngine::new(slot, jitter, spy);
    let adapter = EventDriverHost::new(engine, manifest).with_settings(driver_settings());
    let config = DriverConfig::for_slot(slot).with_match_seed(MATCH_SEED);

    host.install(slot, Box::new(adapter), config)
        .expect("the reference driver installs for a computer slot");
    universe.set_slot_driver(slot, SlotDriver::External);
}

// ---------------------------------------------------------------------------
// Fixed-phase command queue (gate 5)
// ---------------------------------------------------------------------------

/// One driver batch waiting for the next fixed submit phase.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommandBatch {
    /// The id of the driver that produced the batch.
    driver_id: String,
    /// The batch sequence assigned at collection time (never wall-clock time).
    seq: u64,
    /// The commands, in the driver's production order.
    commands: Vec<Command>,
}

/// Orders the batches by `(batch_seq, driver_id)` — the deterministic queue key.
///
/// Wall-clock arrival is deliberately absent from the key: a slow driver changes
/// *when* its batch appears, never *where* it lands in the command stream.
fn order_batches(batches: &mut [CommandBatch]) {
    batches.sort_by(|left, right| {
        (left.seq, left.driver_id.as_str()).cmp(&(right.seq, right.driver_id.as_str()))
    });
}

/// Flattens ordered batches into the submission sequence (driver id, command).
fn flatten_batches(batches: &[CommandBatch]) -> Vec<(String, Command)> {
    batches
        .iter()
        .flat_map(|batch| {
            batch
                .commands
                .iter()
                .cloned()
                .map(|command| (batch.driver_id.clone(), command))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Match harness
// ---------------------------------------------------------------------------

/// One submitted command of the run (the determinism log).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Submission {
    /// The report tick the command was submitted at.
    tick: u64,
    /// The driver that produced it.
    driver_id: String,
    /// The batch sequence of the fixed submit phase.
    batch_seq: u64,
    /// The command as text (stable across runs, used by the divergence log).
    text: String,
}

/// The fog truth of one poll, keyed by the adapter's observation counter.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PollTruth {
    slot: TeamId,
    seq: u64,
    visible: Vec<(u16, u8, i16, i16)>,
}

/// What one run produced.
#[derive(Default)]
struct RunReport {
    snapshots: Vec<Vec<u8>>,
    submissions: Vec<Submission>,
    poll_times: Vec<Duration>,
    truth: Vec<PollTruth>,
    violations: Vec<String>,
    enemy_spotted: usize,
    first_spotted_seq: [Option<u64>; 2],
    turn_starts: usize,
    rejected: usize,
    game_over: bool,
    ticks_after_close: usize,
}

/// Run options: the frame budget and the optional wall-clock jitter of the drivers.
#[derive(Debug, Clone, Copy)]
struct RunOptions {
    frames: usize,
    jitter: Option<Jitter>,
    /// Inflate every spawned unit's hit points so the 20-frame gate cannot end in a
    /// MatchEnd. The Turn Based law (only the acting team's orders execute, owner
    /// decision 2026-12-04) made the gate's four tanks fight turn by turn instead of
    /// in one shared pass, and the 24-hp tanks of both sides died inside the frame
    /// budget — a frame-bounded trace is what this determinism gate compares.
    durable: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            frames: FRAME_LIMIT,
            jitter: None,
            durable: false,
        }
    }
}

/// Runs one AI-vs-AI match through the public driver API.
fn run_match(options: RunOptions, spies: Option<&Spies>) -> RunReport {
    let mut universe = world();

    if options.durable {
        // The durability fixture of the determinism gate (see [`RunOptions::durable`]):
        // a MatchEnd inside the frame budget replaces the frame-bounded trace.
        for id in universe.snapshot().unit_ids_in_order() {
            if let Some(unit) = universe.unit_mut(id) {
                unit.hits = 250;
            }
        }
    }

    let mut host = DriverHost::new();

    for slot in SLOTS {
        let spy = spies.map(|spies| spies.for_slot(slot));
        install_bt(&mut host, &mut universe, slot, options.jitter, spy);
    }

    let mut report = RunReport::default();
    universe.begin_local_round();

    let mut active = universe.snapshot().active_turn_team();
    host.begin_turn(active, &view(&universe, active));
    report.turn_starts = 1;

    // The event stream of the scenario: the same projection the adapter runs, used
    // here as the N12 audit ("every event is derivable from the view at its seq").
    let mut streams: [AiEventStream; 2] = [
        AiEventStream::with_window(TeamId::RED, 32),
        AiEventStream::with_window(TeamId::GREEN, 32),
    ];

    let mut pending: Vec<CommandBatch> = Vec::new();
    let mut close_requested = false;
    let mut polls = [0u64; 2];

    for frame in 0..options.frames {
        // The fixed submit phase: everything collected on the previous frame is
        // ordered by the queue key and accepted before the simulation steps.
        order_batches(&mut pending);
        for batch in &pending {
            for command in &batch.commands {
                report.submissions.push(Submission {
                    tick: frame as u64,
                    driver_id: batch.driver_id.clone(),
                    batch_seq: batch.seq,
                    text: format!("{command:?}"),
                });
                universe.submit(command.clone());
            }
        }
        pending.clear();

        universe.tick();
        report.snapshots.push(universe.snapshot().snapshot_bytes());

        // The driver closed its turn on the previous frame. The batch was already
        // applied by the tick above, so the end-of-turn drain starts from a state
        // that contains the driver's last orders.
        if close_requested {
            host.end_turn(active, &view(&universe, active));

            if universe.end_local_turn(active) {
                report.game_over = true;
                break;
            }

            while universe.turn_close_pending() {
                universe.tick();
                report.ticks_after_close += 1;
                report.snapshots.push(universe.snapshot().snapshot_bytes());
            }

            // The machine runs inside `tick` once the closing movement is over; the
            // match result is a status query, not a simulation field. One query per
            // closed turn, not per drain tick: `evaluate_status` is a match-level
            // query, not a cheap field read.
            if universe.snapshot().evaluate_status().teams_in_play <= 1 {
                report.game_over = true;
            }

            if report.game_over {
                break;
            }

            active = universe.snapshot().active_turn_team();
            host.begin_turn(active, &view(&universe, active));
            report.turn_starts += 1;
            close_requested = false;
        }

        let current_view = view(&universe, active);

        // Fair Play evidence 1: the projection carries exactly the fog truth.
        let truth = visible_truth(universe.snapshot(), active);
        let projected: Vec<(u16, u8, i16, i16)> = {
            let mut units: Vec<_> = current_view
                .visible_units
                .iter()
                .map(|unit| (unit.id, unit.team.0, unit.grid.x, unit.grid.y))
                .collect();
            units.sort_unstable();
            units
        };

        if projected != truth {
            report.violations.push(format!(
                "fog leak at slot {active:?}: view shows {projected:?}, fog allows {truth:?}"
            ));
        }

        let slot_index = usize::from(active.0);
        polls[slot_index] += 1;
        let seq = polls[slot_index];

        report.truth.push(PollTruth {
            slot: active,
            seq,
            visible: truth,
        });

        // Fair Play evidence 2: the event stream is a function of the view only and
        // the filter never drops a genuine event of the scenario.
        let events = streams[slot_index].observe(&current_view, seq);
        let filtered = filter_for_ai(&current_view, events);

        if filtered.dropped_count() > 0 {
            report.violations.push(format!(
                "N12 filter dropped {} event(s) of the real stream at {active:?} seq {seq}: {:?}",
                filtered.dropped_count(),
                filtered
                    .dropped
                    .iter()
                    .map(|dropped| dropped.reason)
                    .collect::<Vec<_>>()
            ));
        }

        for event in &filtered.kept {
            if let AiVisibleEvent::EnemySpotted { .. } = event {
                report.enemy_spotted += 1;

                let slot = usize::from(active.0);
                if report.first_spotted_seq[slot].is_none() {
                    report.first_spotted_seq[slot] = Some(seq);
                }
            }
        }

        let started = Instant::now();
        let poll = host.poll_turn(active, &current_view, universe.snapshot());
        report.poll_times.push(started.elapsed());
        report.rejected += poll.rejected.len();

        if !poll.orders.is_empty() {
            pending.push(CommandBatch {
                driver_id: driver_id(active).to_string(),
                // The batch is submitted on the next frame; the key is the queue
                // order, not the wall-clock arrival inside the frame.
                seq: frame as u64,
                commands: poll.orders,
            });
        }

        if matches!(
            poll.outcome,
            DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver
        ) {
            close_requested = true;
        }
    }

    if let Some(spies) = spies {
        audit_blackboards(&mut report, spies);
    }

    host.shutdown_all();

    report
}

/// Gate 2 audit of the blackboards the drivers actually held.
fn audit_blackboards(report: &mut RunReport, spies: &Spies) {
    let mut problems = Vec::new();

    for slot in SLOTS {
        let samples = spies
            .for_slot(slot)
            .lock()
            .expect("the spy mutex is never poisoned")
            .clone();

        if samples.is_empty() {
            problems.push(format!("slot {slot:?}: the driver never ticked"));
            continue;
        }

        let mut known: BTreeSet<u16> = BTreeSet::new();

        for sample in &samples {
            if sample.slot != slot {
                problems.push(format!(
                    "slot {slot:?}: a blackboard of another slot was captured"
                ));
            }

            for (id, team, _, _) in &sample.own {
                if *team != slot.0 {
                    problems.push(format!(
                        "slot {slot:?}: foreign unit {id} of team {team} in own_units"
                    ));
                }
            }

            for (id, team, _, _) in &sample.visible {
                if *team == slot.0 {
                    problems.push(format!(
                        "slot {slot:?}: own unit {id} leaked into visible_units"
                    ));
                }
            }

            let Some(truth) = report
                .truth
                .iter()
                .find(|truth| truth.slot == slot && truth.seq == sample.adapter_seq)
            else {
                problems.push(format!(
                    "slot {slot:?}: no fog truth recorded for adapter seq {}",
                    sample.adapter_seq
                ));
                continue;
            };

            if sample.visible != truth.visible {
                problems.push(format!(
                    "slot {slot:?} seq {}: blackboard holds {:?}, fog allows {:?}",
                    sample.adapter_seq, sample.visible, truth.visible
                ));
            }

            for (id, _, _, _) in &sample.visible {
                if !known.contains(id) && !sample.spotted_in_journal.contains(id) {
                    problems.push(format!(
                        "slot {slot:?} seq {}: enemy {id} appeared without EnemySpotted",
                        sample.adapter_seq
                    ));
                }

                known.insert(*id);
            }
        }
    }

    report.violations.extend(problems);
}

// ---------------------------------------------------------------------------
// Gate 1: determinism
// ---------------------------------------------------------------------------

/// Reports the first divergence with the tick index and the commands that shaped it.
fn assert_same_trace(first: &RunReport, second: &RunReport) {
    assert_eq!(
        first.snapshots.len(),
        second.snapshots.len(),
        "gate: determinism — the two runs must have the same number of ticks"
    );

    for (tick, (left, right)) in first
        .snapshots
        .iter()
        .zip(second.snapshots.iter())
        .enumerate()
    {
        if left != right {
            let first_mismatch = left
                .iter()
                .zip(right.iter())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| left.len().min(right.len()));

            let commands: Vec<&Submission> = first
                .submissions
                .iter()
                .filter(|submission| submission.tick <= tick as u64)
                .collect();
            let recent = &commands[commands.len().saturating_sub(8)..];

            panic!(
                "gate: determinism — snapshot_bytes diverged at tick {}: \
                 lengths {} vs {}, first differing byte {first_mismatch}; \
                 recent commands: {recent:?}; full log size {}",
                tick + 1,
                left.len(),
                right.len(),
                first.submissions.len()
            );
        }
    }

    assert_eq!(
        first.submissions.len(),
        second.submissions.len(),
        "gate: determinism — the two runs must submit the same number of commands"
    );

    for (index, (left, right)) in first
        .submissions
        .iter()
        .zip(second.submissions.iter())
        .enumerate()
    {
        if left != right {
            let previous = &first.submissions[..index];

            panic!(
                "gate: determinism — command stream diverged at entry {index} (tick {}): \
                 {left:?} vs {right:?}; previous commands: {:?}",
                left.tick, previous
            );
        }
    }
}

/// **Gate 1** — one `match_seed` and the same drivers give byte-identical snapshots.
#[test]
fn gate1_two_runs_with_one_seed_are_byte_identical() {
    let options = RunOptions {
        durable: true,
        ..RunOptions::default()
    };
    let first = run_match(options, None);
    let second = run_match(options, None);

    assert_same_trace(&first, &second);

    // The scenario must exercise the AI/event path, not an empty world.
    assert!(
        first.submissions.len() >= 6,
        "the scenario must produce orders from both slots, got {}",
        first.submissions.len()
    );
    assert!(
        first.enemy_spotted >= 2,
        "both AIs must receive EnemySpotted at least once, got {}",
        first.enemy_spotted
    );
    assert_eq!(
        first.rejected, 0,
        "gate: the ownership filter must accept every order of a fair driver"
    );
    assert!(
        first.turn_starts >= 4,
        "the turn machine must have advanced through several AI turns, got {}",
        first.turn_starts
    );
    assert!(
        first.ticks_after_close > 0,
        "the per-tick capture must include the end-of-turn movement drain"
    );
    assert!(
        first.snapshots.len() > FRAME_LIMIT,
        "the closing drain must add ticks to the captured trace: {} vs {FRAME_LIMIT} frames",
        first.snapshots.len()
    );
    assert!(
        !first.game_over,
        "the scenario is terminated by the frame budget, not by an early MatchEnd \
         (turns={}, snapshots={}, game_over={})",
        first.turn_starts,
        first.snapshots.len(),
        first.game_over
    );
}

// ---------------------------------------------------------------------------
// Gate 2: Fair Play (N12)
// ---------------------------------------------------------------------------

/// **Gate 2** — no foreign unit/position reaches a blackboard before `EnemySpotted`.
#[test]
fn gate2_blackboards_never_see_an_unspotted_enemy() {
    let spies = Spies::default();
    let report = run_match(RunOptions::default(), Some(&spies));

    assert!(
        report.violations.is_empty(),
        "gate: Fair Play — {:?}",
        report.violations
    );

    assert!(
        report.enemy_spotted >= 2,
        "the scenario must produce EnemySpotted for both slots, got {}",
        report.enemy_spotted
    );

    for slot in SLOTS {
        let first = report.first_spotted_seq[usize::from(slot.0)];
        assert!(first.is_some(), "slot {slot:?} never received EnemySpotted");
        assert!(
            first.unwrap_or(0) > 1,
            "slot {slot:?} spotted an enemy on its first observation — the fog window is empty"
        );

        let samples = spies
            .for_slot(slot)
            .lock()
            .expect("the spy mutex is never poisoned")
            .clone();
        let first_visible = samples
            .iter()
            .find(|sample| !sample.visible.is_empty())
            .map(|sample| sample.adapter_seq);
        assert_eq!(
            first_visible,
            first,
            "slot {slot:?}: the first visible enemy and the first EnemySpotted must be the same observation"
        );
    }

    // The leak that must never work: a fabricated event that names a unit the fog
    // does not expose at the same seq.
    let universe = world();
    let red_view = view(&universe, TeamId::RED);
    assert!(
        red_view.visible_units.is_empty(),
        "the initial scenario must start with no visible enemy"
    );

    let state = universe.snapshot();
    let green = state
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            state
                .unit(*id)
                .is_some_and(|unit| unit.team == TeamId::GREEN)
        })
        .expect("the scenario has a green unit");
    let green_unit = state.unit(green).expect("the green unit exists");
    let green_grid = green_unit.grid;

    let leak = AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(green_unit.id.0),
        unit_type: green_unit.unit_type,
        team: TeamId::GREEN,
        grid: green_grid,
        hits: None,
        order: None,
    };
    let filtered = filter_for_ai(&red_view, [leak.clone()]);

    assert_eq!(
        filtered.kept_count(),
        0,
        "gate: a through-the-fog EnemySpotted must be dropped"
    );
    assert_eq!(filtered.dropped_count(), 1);
    assert_eq!(
        filtered.dropped[0].reason,
        "the spotted unit is not visible in the view"
    );

    let aggregate = AiVisibleEvent::AttackAggregate {
        seq: 1,
        enemy: UnitId(green_unit.id.0),
        unit_type: green_unit.unit_type,
        attacks: 1,
        window_ticks: 32,
        first_seq: 1,
        last_seq: 1,
    };
    let filtered = filter_for_ai(&red_view, [aggregate]);
    assert_eq!(
        filtered.kept_count(),
        0,
        "gate: an aggregate about a hidden enemy must be dropped"
    );

    // The same event is legitimate once the fog actually exposes the unit.
    let mut exposed = universe.clone();
    let unit = exposed.unit_mut(green).expect("the green unit exists");
    unit.visible_to_team[usize::from(TeamId::RED.0)] = true;
    unit.spotted_by_team[usize::from(TeamId::RED.0)] = false;

    let exposed_view = view(&exposed, TeamId::RED);
    let filtered = filter_for_ai(&exposed_view, [leak]);

    assert_eq!(
        filtered.kept_count(),
        1,
        "gate: an event about a visible enemy must be kept (the filter is not a blanket ban)"
    );
}

// ---------------------------------------------------------------------------
// Gate 3: non-blocking
// ---------------------------------------------------------------------------

/// **Gate 3** — a driver sleeping 100 ms per tick does not delay the simulation clock.
#[test]
fn gate3_a_sleeping_driver_does_not_delay_the_match_clock() {
    let mut universe = world();
    let mut host = DriverHost::new();

    let mut manifest = bt_manifest();
    manifest.id = "test.slow".to_string();
    let sleepy = Arc::new(AtomicBool::new(true));
    let engine = SlowEngine {
        delay: Duration::from_millis(100),
        sleepy: Arc::clone(&sleepy),
    };
    let adapter =
        EventDriverHost::new(engine, manifest).with_settings(EventDriverSettings::default());
    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED).with_match_seed(MATCH_SEED),
    )
    .expect("the slow driver installs");
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);

    universe.begin_local_round();
    let active = universe.snapshot().active_turn_team();
    host.begin_turn(active, &view(&universe, active));

    let polls = 24;
    let mut worst_tick = Duration::ZERO;
    let mut worst_poll = Duration::ZERO;
    let started = Instant::now();

    for _ in 0..polls {
        let tick_started = Instant::now();
        universe.tick();
        worst_tick = worst_tick.max(tick_started.elapsed());

        let current_view = view(&universe, active);
        let poll_started = Instant::now();
        let _ = host.poll_turn(active, &current_view, universe.snapshot());
        worst_poll = worst_poll.max(poll_started.elapsed());
    }

    let total = started.elapsed();

    assert!(
        worst_tick < Duration::from_millis(50),
        "gate: non-blocking — the simulation clock waited {worst_tick:?} for a driver"
    );
    assert!(
        worst_poll < Duration::from_millis(50),
        "gate: non-blocking — poll_turn waited {worst_poll:?} for the driver thread"
    );
    assert!(
        total < Duration::from_millis(1_000),
        "gate: non-blocking — {polls} iterations took {total:?}; a serialized 100 ms/tick \
         driver would take at least {} ms",
        polls * 100
    );

    // Disarm the engine before joining it: the queued ticks then finish instantly,
    // so the test does not spend the serialized 100 ms/tick budget on shutdown.
    sleepy.store(false, Ordering::Relaxed);
    host.shutdown_all();
}

// ---------------------------------------------------------------------------
// Gate 4: watchdog
// ---------------------------------------------------------------------------

/// **Gate 4** — a wedged tree fails, the host falls back, the main thread lives.
#[test]
fn gate4_a_wedged_tree_fails_and_the_match_survives() {
    let mut universe = world();
    let mut host = DriverHost::new();

    let running = Arc::new(AtomicBool::new(true));
    let spins = Arc::new(AtomicU64::new(0));

    let mut manifest = bt_manifest();
    manifest.id = "test.wedged".to_string();
    let engine = WedgedEngine {
        running: Arc::clone(&running),
        spins: Arc::clone(&spins),
    };
    let settings = EventDriverSettings::default().with_watchdog(Duration::from_millis(30));
    let adapter = EventDriverHost::new(engine, manifest).with_settings(settings);

    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED).with_match_seed(MATCH_SEED),
    )
    .expect("the wedged driver installs");
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);

    universe.begin_local_round();
    let active = universe.snapshot().active_turn_team();
    host.begin_turn(active, &view(&universe, active));

    let first = host.poll_turn(active, &view(&universe, active), universe.snapshot());
    assert_eq!(
        first.outcome,
        DriverTurnOutcome::Continue,
        "the first poll only hands the tick to the driver thread"
    );

    // The thread is inside the wedged `tick`; wait until it is actually spinning so
    // the watchdog window is measured against real work (a slow thread start must
    // not turn the gate into a timing race), then let the window close.
    let deadline = Instant::now() + Duration::from_secs(1);

    while spins.load(Ordering::Relaxed) == 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }

    assert!(
        spins.load(Ordering::Relaxed) > 0,
        "the wedged engine must have started its loop"
    );

    std::thread::sleep(Duration::from_millis(80));

    let second = host.poll_turn(active, &view(&universe, active), universe.snapshot());

    assert_eq!(
        second.outcome,
        DriverTurnOutcome::FallbackTurn,
        "gate: watchdog — a wedged tree must hand its turn to the built-in AI"
    );
    assert!(
        matches!(host.status(TeamId::RED), Some(DriverStatus::Failed { .. })),
        "gate: watchdog — the adapter must report DriverStatus::Failed"
    );

    let stats = host.stats(TeamId::RED).expect("the slot has stats");
    assert!(stats.failures >= 1, "the failure counter must be honest");
    assert!(stats.fallbacks >= 1, "the fallback ladder must have run");
    assert!(
        spins.load(Ordering::Relaxed) > 0,
        "the test engine must actually have been wedged"
    );

    // The main thread is alive and can still step the simulation.
    let started = Instant::now();
    universe.tick();
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "gate: watchdog — the main thread stalled after the failure"
    );

    // A wedged thread is detached, never joined; release it and make sure the
    // shutdown of the host does not wait for a joint that cannot happen.
    running.store(false, Ordering::Relaxed);
    let started = Instant::now();
    host.shutdown_all();
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "gate: watchdog — shutdown must not block on the wedged thread"
    );
}

// ---------------------------------------------------------------------------
// Gate 5: command order
// ---------------------------------------------------------------------------

/// Two real commands of the reference driver, for the queue-order gate.
fn sample_commands() -> Vec<Command> {
    let mut universe = world();
    let mut host = DriverHost::new();

    install_bt(&mut host, &mut universe, TeamId::RED, None, None);
    universe.begin_local_round();

    let active = universe.snapshot().active_turn_team();
    host.begin_turn(active, &view(&universe, active));
    let orders = host
        .poll_turn(active, &view(&universe, active), universe.snapshot())
        .orders;

    host.shutdown_all();

    assert!(
        !orders.is_empty(),
        "the sample driver must produce an order"
    );

    orders
}

/// **Gate 5** — the queue key is `(batch_seq, driver_id)`, not wall-clock arrival.
#[test]
fn gate5_command_order_is_keyed_not_wall_clock() {
    let commands = sample_commands();
    let alpha = commands[0].clone();
    let beta = commands[commands.len() - 1].clone();

    let make = |driver_id: &str, seq: u64, command: Command| CommandBatch {
        driver_id: driver_id.to_string(),
        seq,
        commands: vec![command],
    };

    let first = make("zz.slot", 0, alpha.clone());
    let second = make("aa.slot", 0, beta.clone());
    let third = make("zz.slot", 1, alpha.clone());

    // Three arrival orders of the same batch set: the queue output must not change.
    let mut expected_batches = vec![third.clone(), first.clone(), second.clone()];
    order_batches(&mut expected_batches);
    let expected = flatten_batches(&expected_batches);

    for arrival in [
        vec![first.clone(), second.clone(), third.clone()],
        vec![second.clone(), first.clone(), third.clone()],
        vec![third.clone(), second.clone(), first.clone()],
    ] {
        let mut batches = arrival;
        order_batches(&mut batches);

        assert_eq!(
            flatten_batches(&batches),
            expected,
            "gate: command order — wall-clock arrival must not change the queue order"
        );
    }

    // Integration half of the gate: the same match with per-driver jitter submits
    // exactly the same command stream as the run without jitter.
    let baseline = run_match(RunOptions::default(), None);
    let delayed = run_match(
        RunOptions {
            frames: FRAME_LIMIT,
            jitter: Some(Jitter {
                every: 7,
                delay: Duration::from_millis(3),
            }),
            durable: false,
        },
        None,
    );

    assert!(
        delayed
            .poll_times
            .iter()
            .any(|time| *time >= Duration::from_millis(3)),
        "the delayed run must actually spend wall-clock time inside the driver"
    );

    assert_same_trace(&baseline, &delayed);
}

// ---------------------------------------------------------------------------
// Scenario colour: the driver RNG seed depends on the driver id
// ---------------------------------------------------------------------------

/// The driver seeds of the two slots are different because their ids are different.
#[test]
fn different_driver_ids_get_different_dice() {
    let red = driver_seed(MATCH_SEED, RED_DRIVER_ID, TeamId::RED, DRIVER_API_VERSION);
    let green = driver_seed(
        MATCH_SEED,
        GREEN_DRIVER_ID,
        TeamId::GREEN,
        DRIVER_API_VERSION,
    );
    let same_id = driver_seed(MATCH_SEED, RED_DRIVER_ID, TeamId::GREEN, DRIVER_API_VERSION);

    assert_ne!(
        red, green,
        "the scenario requires different dice for the two AI slots"
    );
    assert_ne!(
        red, same_id,
        "the driver seed must depend on the slot as well as on the id"
    );
    assert_ne!(
        red,
        u64::from(MATCH_SEED),
        "the driver seed is a hash of the match seed, not the match seed itself"
    );

    // The two canonical ids of the reference driver share the tree shape: the dice
    // only change the tie-breaking branches (exact diagonal / equal-distance cells).
    let ring = [
        Point::new(21, 20),
        Point::new(20, 21),
        Point::new(19, 20),
        Point::new(20, 19),
    ];

    let first = first_scout_destination(RED_DRIVER_ID);
    let second = first_scout_destination(GREEN_DRIVER_ID);

    assert!(
        ring.contains(&first) && ring.contains(&second),
        "the tied scout destination must be one of the equal-distance cells: {first:?} / {second:?}"
    );
    assert_ne!(
        first, second,
        "different driver ids must resolve the tied resource ring differently"
    );
}

/// Runs one RED-only reference driver over a tied resource ring and returns the
/// destination of the first (scout) order.
fn first_scout_destination(id: &str) -> Point {
    let mut map = Map::from_parts(
        SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
        ResourceMap::new(),
    );
    let both = team_visibility_bit(TeamId::RED.0) | team_visibility_bit(TeamId::GREEN.0);

    for (x, y) in [(21, 20), (20, 21), (19, 20), (20, 19)] {
        map.resources.set(
            x,
            y,
            ResourceMapEntry::new(4, Some(ResourceKind::Raw), both),
        );
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_player_team(TeamId::RED);
    universe.set_rng_seed(MATCH_SEED);
    universe.set_victory_limit(10_000);
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("the tie world spawns the red tank");

    let mut host = DriverHost::new();
    let mut manifest = bt_manifest();
    manifest.id = id.to_string();

    let engine = TestBtEngine::new(TeamId::RED, None, None);
    let adapter = EventDriverHost::new(engine, manifest).with_settings(driver_settings());
    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED).with_match_seed(MATCH_SEED),
    )
    .expect("the tie driver installs");
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);

    universe.begin_local_round();
    host.begin_turn(TeamId::RED, &view(&universe, TeamId::RED));

    let orders = host
        .poll_turn(
            TeamId::RED,
            &view(&universe, TeamId::RED),
            universe.snapshot(),
        )
        .orders;

    host.shutdown_all();

    orders
        .iter()
        .find_map(|command| match command {
            Command::Order(packet) => match &packet.payload {
                OrderPayload::P3(payload) => Some(payload.move_to),
                _ => None,
            },
            _ => None,
        })
        .expect("the scout branch must produce a move order")
}
