//! `EventDriverHost` — the host-side adapter that turns an [`DriverEngine`] into a
//! [`PlayerDriver`](crate::PlayerDriver) (`ai-plugin-design.md` §4.6.4).
//!
//! The outer [`crate::DriverHost`] still calls a **synchronous** `poll`; this adapter is
//! the only place that knows a thread exists. Its public surface is the driver contract
//! plus [`Self::stats`], so an application cannot accidentally depend on the thread.
//!
//! # Lifecycle
//!
//! | driver call | adapter action |
//! |---|---|
//! | `configure` | computes the seed (§4.6.6), creates the channels and **spawns** the thread |
//! | `on_phase` | sends the snapshot (with the aggregated history) and the phase |
//! | `poll` | derives the events, stages and sends them, ticks the engine, drains the batch |
//! | `shutdown` | sends `Shutdown` and **joins** the thread (unless it was declared failed) |
//!
//! A thread that has been declared failed (panic, or a tick past the watchdog) is
//! **detached**, never joined: joining a wedged thread would hang the application, which
//! is exactly what the watchdog exists to prevent (§4.6.7).

use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use max_core::input::Command;
use max_core::observer::events::{filter_for_ai, AiEventStream, AiVisibleEvent};
use max_core::observer::PlayerView;
use max_core::team::TeamId;

use super::channel::{DriverEnd, DriverInput, DriverLink, DriverObservation, DriverOutput};
use super::{panic_message, DriverEngine, EventDriverSettings, ThreadMode};
use crate::bt::AiBlackboard;
use crate::driver::{
    DriverConfig, DriverError, DriverPhase, DriverSignal, DriverStatus, PlayerDriver,
    DRIVER_API_VERSION,
};
use crate::manifest::DriverManifest;
use crate::rng::{driver_seed, DriverRng};

/// Counters of one adapter — the driver report of `ai-plugin-design.md` §4.4 plus the
/// event-stream counters of §4.6.4.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventDriverStats {
    /// Ticks the engine executed.
    pub ticks: u64,
    /// Events handed to the driver thread.
    pub events_sent: u64,
    /// Events lost to the drop-oldest ring or to a closed channel (§4.6.4 item 3).
    pub events_dropped: u64,
    /// Full resyncs delivered after an overflow (§4.6.4 item 3).
    pub resyncs: u64,
    /// Events the N12 filter refused to deliver (`ai-plugin-design.md` §4.6.3).
    pub n12_dropped: u64,
    /// Sends refused because the driver was not draining (never a stall).
    pub backpressure: u64,
    /// Times a tick exceeded the watchdog window (§4.6.7).
    pub watchdog_expiries: u32,
    /// Times the engine panicked or reported a failure (§4.6.4 item 4).
    pub engine_failures: u32,
    /// Tree node visits across all ticks (diagnostics, §4.6.7).
    pub total_operations: u64,
}

/// The event-driven driver adapter: `PlayerDriver` over an [`DriverEngine`].
pub struct EventDriverHost<E: DriverEngine> {
    manifest: DriverManifest,
    settings: EventDriverSettings,
    config: Option<DriverConfig>,
    /// The engine, before it is moved into the thread (threaded mode) — or the engine
    /// itself (inline mode).
    engine: Option<E>,
    link: Option<DriverLink>,
    worker: Option<JoinHandle<()>>,
    stream: Option<AiEventStream>,
    /// Events waiting to be handed to the thread (the **drop-oldest** point).
    staging: VecDeque<AiVisibleEvent>,
    pending: Vec<Command>,
    signal: Option<DriverSignal>,
    status: DriverStatus,
    /// Monotonic observation counter of the slot (§4.6.2 `seq`, deterministic).
    seq: u64,
    watchdog_since: Option<Instant>,
    /// Events lost since the last delivered resync.
    lost_since_resync: u64,
    /// The next delivery must be a full resync.
    needs_resync: bool,
    /// The thread must not be joined (panic or watchdog): it is left to finish on its own.
    poisoned: bool,
    /// Inline mode: the blackboard the engine ticks on.
    blackboard: Option<AiBlackboard>,
    /// The canonical strategic-layer log lines reported by the engine (bounded).
    strategy_log: Vec<String>,
    stats: EventDriverStats,
    started: bool,
}

impl<E: DriverEngine> std::fmt::Debug for EventDriverHost<E> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EventDriverHost")
            .field("driver", &self.manifest.id.as_str())
            .field("mode", &self.settings.thread_mode)
            .field("seq", &self.seq)
            .field("stats", &self.stats)
            .finish()
    }
}

impl<E: DriverEngine> EventDriverHost<E> {
    /// An adapter for `engine`, declaring `manifest` to the host.
    pub fn new(engine: E, manifest: DriverManifest) -> Self {
        Self {
            manifest,
            settings: EventDriverSettings::default(),
            config: None,
            engine: Some(engine),
            link: None,
            worker: None,
            stream: None,
            staging: VecDeque::new(),
            pending: Vec::new(),
            signal: None,
            status: DriverStatus::Ready,
            seq: 0,
            watchdog_since: None,
            lost_since_resync: 0,
            needs_resync: false,
            poisoned: false,
            blackboard: None,
            strategy_log: Vec::new(),
            stats: EventDriverStats::default(),
            started: false,
        }
    }

    /// An adapter with explicit settings (`max_operations`, watchdog, capacities).
    pub fn with_settings(mut self, settings: EventDriverSettings) -> Self {
        self.settings = settings;

        self
    }

    /// The adapter settings.
    pub const fn settings(&self) -> &EventDriverSettings {
        &self.settings
    }

    /// The counters of this adapter.
    pub const fn stats(&self) -> EventDriverStats {
        self.stats
    }

    /// The seed the driver's own generator was seeded with (§4.6.6).
    ///
    /// `None` before `configure`.
    pub fn driver_seed(&self) -> Option<u64> {
        self.config.as_ref().map(|config| {
            driver_seed(
                config.match_seed,
                self.manifest.id.as_str(),
                config.slot,
                DRIVER_API_VERSION,
            )
        })
    }

    /// The engine's blackboard in inline mode (diagnostics/tests).
    pub const fn blackboard(&self) -> Option<&AiBlackboard> {
        self.blackboard.as_ref()
    }

    /// The canonical strategic-layer log lines of the last ticks (diagnostics/HUD).
    pub fn strategy_log(&self) -> &[String] {
        &self.strategy_log
    }

    /// Appends the engine's canonical strategy log lines (bounded ring).
    fn record_strategy_log(&mut self, lines: Vec<String>) {
        push_strategy_log(&mut self.strategy_log, lines);
    }

    /// The phase the adapter last delivered (diagnostics/tests).
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// The `seq` of the next observation: the caller may align it with the facade version
    /// (`GameUniverse::seq`) before the first `poll`, so that the event `seq` of the slot
    /// is the state version the events were derived from.
    pub fn align_seq(&mut self, seq: u64) {
        self.seq = seq;
    }

    /// `true` when the driver's thread was declared failed and left detached.
    pub const fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    /// Derives the events of this observation, stages them and reports how many were
    /// lost to the drop-oldest rule.
    fn stage_events(&mut self, view: &PlayerView) -> usize {
        let seq = self.seq;
        let Some(stream) = self.stream.as_mut() else {
            return 0;
        };

        let raw = stream.observe(view, seq);
        let report = filter_for_ai(view, raw);

        self.stats.n12_dropped = self
            .stats
            .n12_dropped
            .saturating_add(report.dropped_count() as u64);

        let capacity = self.settings.event_capacity.max(1);
        let mut dropped = 0;

        for event in report.kept {
            if self.staging.len() >= capacity {
                self.staging.pop_front();
                dropped += 1;
            }

            self.staging.push_back(event);
        }

        dropped
    }

    /// Hands the staged events to the driver; `Err` when the driver is not draining.
    fn flush_events(&mut self) -> Result<(), ()> {
        let Some(link) = self.link.as_ref() else {
            return Ok(());
        };

        while let Some(event) = self.staging.pop_front() {
            match link.try_send(DriverInput::Event(Box::new(event))) {
                Ok(()) => self.stats.events_sent = self.stats.events_sent.saturating_add(1),
                Err(_) => {
                    // The channel is full: the event stays staged and will be resent.
                    // The ring already dropped the oldest one, so the loss is counted.
                    self.stats.backpressure = self.stats.backpressure.saturating_add(1);

                    return Err(());
                }
            }
        }

        Ok(())
    }

    /// Sends the current snapshot (view + aggregated history) to the driver.
    fn send_observation(&mut self, view: &PlayerView) -> bool {
        let view = match self.stream.as_ref() {
            Some(stream) => stream.with_history(view.clone()),
            None => view.clone(),
        };

        let Some(link) = self.link.as_ref() else {
            return true;
        };

        match link.try_send(DriverInput::Observation(Box::new(DriverObservation {
            view,
            resync: false,
            lost_events: 0,
            seq: self.seq,
        }))) {
            Ok(()) => true,
            Err(_) => {
                self.stats.backpressure = self.stats.backpressure.saturating_add(1);

                false
            }
        }
    }

    /// Sends the full resync observation (view + aggregated history, §4.6.4 item 3).
    fn send_resync(&mut self, view: &PlayerView) -> bool {
        let view = match self.stream.as_ref() {
            Some(stream) => stream.with_history(view.clone()),
            None => view.clone(),
        };
        let lost = self.lost_since_resync;
        let seq = self.seq;
        let observation = DriverObservation {
            view,
            resync: true,
            lost_events: lost,
            seq,
        };

        let Some(link) = self.link.as_ref() else {
            return true;
        };

        match link.try_send(DriverInput::Observation(Box::new(observation))) {
            Ok(()) => {
                self.stats.resyncs = self.stats.resyncs.saturating_add(1);
                self.lost_since_resync = 0;
                self.needs_resync = false;

                true
            }
            Err(_) => {
                self.stats.backpressure = self.stats.backpressure.saturating_add(1);

                false
            }
        }
    }

    /// Drains the batches the driver produced.
    fn drain_outputs(&mut self) {
        let mut strategy_log = Vec::new();

        if let Some(link) = self.link.as_ref() {
            loop {
                let Some(output) = link.try_recv() else {
                    break;
                };

                match output {
                    DriverOutput::Orders {
                        seq: _,
                        orders,
                        signal,
                        strategy_log: lines,
                    } => {
                        self.stats.ticks = self.stats.ticks.saturating_add(1);
                        self.pending.extend(orders);
                        strategy_log.extend(lines);

                        if signal.is_some() {
                            self.signal = signal;
                        }

                        self.watchdog_since = None;
                    }
                    DriverOutput::Failed { message } => {
                        self.stats.engine_failures = self.stats.engine_failures.saturating_add(1);
                        self.status = DriverStatus::Failed { message };
                        self.poisoned = true;
                        self.pending.clear();
                        self.signal = None;
                        self.watchdog_since = None;

                        break;
                    }
                }
            }
        }

        push_strategy_log(&mut self.strategy_log, strategy_log);
    }

    /// The watchdog of §4.6.7: a tick that produced nothing in time fails the driver.
    fn check_watchdog(&mut self) {
        let Some(since) = self.watchdog_since else {
            return;
        };

        if since.elapsed() < self.settings.watchdog {
            return;
        }

        self.stats.watchdog_expiries = self.stats.watchdog_expiries.saturating_add(1);
        self.status = DriverStatus::Failed {
            message: format!(
                "driver tick exceeded the watchdog window of {} ms",
                self.settings.watchdog.as_millis()
            ),
        };
        self.poisoned = true;
        self.pending.clear();
        self.signal = None;
        self.watchdog_since = None;
    }

    /// Runs one synchronous tick of the inline mode (§4.6.4 item 5).
    fn tick_inline(&mut self, view: &PlayerView) {
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        let Some(blackboard) = self.blackboard.as_mut() else {
            return;
        };

        // Inline: the events are applied directly, the journal is bounded by the
        // blackboard, so the staging ring only has to keep the contract uniform.
        let resync = self.needs_resync;
        let lost = self.lost_since_resync;

        blackboard.observe(view.clone(), resync, lost, self.seq);
        if resync {
            self.stats.resyncs = self.stats.resyncs.saturating_add(1);
            self.lost_since_resync = 0;
            self.needs_resync = false;
        }

        while let Some(event) = self.staging.pop_front() {
            blackboard.push_event(event);
        }

        let started = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| engine.tick(blackboard)));

        match result {
            Ok(output) => {
                self.stats.ticks = self.stats.ticks.saturating_add(1);
                self.stats.total_operations = self
                    .stats
                    .total_operations
                    .saturating_add(u64::from(output.operations));
                self.pending.extend(output.orders);
                self.record_strategy_log(output.strategy_log);

                if output.signal.is_some() {
                    self.signal = output.signal;
                }

                if started.elapsed() >= self.settings.watchdog {
                    self.stats.watchdog_expiries = self.stats.watchdog_expiries.saturating_add(1);
                    self.status = DriverStatus::Failed {
                        message: format!(
                            "inline driver tick exceeded the watchdog window of {} ms",
                            self.settings.watchdog.as_millis()
                        ),
                    };
                    self.poisoned = true;
                }
            }
            Err(payload) => {
                self.stats.engine_failures = self.stats.engine_failures.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: panic_message(payload),
                };
                self.poisoned = true;
            }
        }
    }
}

impl<E: DriverEngine> PlayerDriver for EventDriverHost<E> {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError> {
        self.manifest.check()?;

        self.settings.history_window_ticks = self.settings.history_window();
        self.config = Some(config.clone());
        self.slot_check(config.slot)?;

        let seed = driver_seed(
            config.match_seed,
            self.manifest.id.as_str(),
            config.slot,
            DRIVER_API_VERSION,
        );
        let window = self.settings.history_window_ticks;

        self.stream = Some(AiEventStream::with_window(config.slot, window));
        self.staging.clear();
        self.pending.clear();
        self.signal = None;
        self.strategy_log.clear();
        self.status = DriverStatus::Ready;
        self.seq = 0;
        self.watchdog_since = None;
        self.lost_since_resync = 0;
        self.needs_resync = false;
        self.poisoned = false;
        self.stats = EventDriverStats::default();

        match self.settings.thread_mode {
            ThreadMode::Threaded => {
                let Some(mut engine) = self.engine.take() else {
                    return Err(DriverError::Rejected(
                        "the driver engine was already consumed".to_string(),
                    ));
                };

                // The slot configuration reaches the engine before it starts ticking
                // (the training tree reads its strategy profile from the settings).
                engine.configure(config);

                let blackboard = AiBlackboard::new(config.slot, DriverRng::from_seed(seed), window);
                let (link, end) = DriverLink::new(
                    self.settings.event_capacity + 8,
                    self.settings.command_capacity,
                );
                let worker = thread::Builder::new()
                    .name(format!("max-driver-{}", self.manifest.id))
                    .spawn(move || run_engine(engine, blackboard, end))
                    .map_err(|error| DriverError::Rejected(format!("driver thread: {error}")))?;

                self.link = Some(link);
                self.worker = Some(worker);
                self.blackboard = None;
            }
            ThreadMode::Inline => {
                if let Some(engine) = self.engine.as_mut() {
                    engine.configure(config);
                }

                self.blackboard = Some(AiBlackboard::new(
                    config.slot,
                    DriverRng::from_seed(seed),
                    window,
                ));
                self.link = None;
                self.worker = None;
            }
        }

        self.started = true;

        Ok(())
    }

    fn on_phase(&mut self, phase: DriverPhase, view: &PlayerView) {
        if !self.started {
            return;
        }

        match self.settings.thread_mode {
            ThreadMode::Threaded => {
                let snapshot = match self.stream.as_ref() {
                    Some(stream) => stream.with_history(view.clone()),
                    None => view.clone(),
                };
                let observation = DriverObservation {
                    view: snapshot,
                    resync: false,
                    lost_events: 0,
                    seq: self.seq,
                };

                if let Some(link) = self.link.as_ref() {
                    if link
                        .try_send(DriverInput::Observation(Box::new(observation)))
                        .is_err()
                    {
                        self.stats.backpressure = self.stats.backpressure.saturating_add(1);
                    }

                    if link.try_send(DriverInput::Phase(phase)).is_err() {
                        self.stats.backpressure = self.stats.backpressure.saturating_add(1);
                    }
                }
            }
            ThreadMode::Inline => {
                if let Some(blackboard) = self.blackboard.as_mut() {
                    blackboard.observe(view.clone(), false, 0, self.seq);
                }
            }
        }
    }

    fn poll(&mut self, view: &PlayerView) -> Vec<Command> {
        if self.status.is_failed() {
            return Vec::new();
        }

        self.seq = self.seq.saturating_add(1);

        // 1. The delta of this observation (N12-filtered, §4.6.3).
        let dropped = self.stage_events(view);
        self.stats.events_dropped = self.stats.events_dropped.saturating_add(dropped as u64);
        self.lost_since_resync = self.lost_since_resync.saturating_add(dropped as u64);

        if dropped > 0 {
            // Overflow: the surviving staged events are *also* discarded; the resync
            // carries the aggregated history that represents them (§4.6.4 item 3).
            self.stats.events_dropped = self
                .stats
                .events_dropped
                .saturating_add(self.staging.len() as u64);
            self.staging.clear();
            self.needs_resync = true;
        }

        match self.settings.thread_mode {
            ThreadMode::Inline => self.tick_inline(view),
            ThreadMode::Threaded => {
                // 2. Delivery: the current snapshot, the staged delta (or the full resync
                // after an overflow), then the tick request. Sending the snapshot with
                // every tick keeps the blackboard's `PlayerView` truthful (the design's
                // "last accepted view + journal"): the view is an owned projection that the
                // application already built, so no world is serialized here — the cost
                // argument of §4.6.1 (N6/N8) is about the LLM prompt path.
                let resync = self.needs_resync;
                let delivered = if resync {
                    self.send_resync(view)
                } else {
                    self.send_observation(view)
                };

                if delivered && !resync {
                    let _ = self.flush_events();
                }

                if delivered {
                    if let Some(link) = self.link.as_ref() {
                        if link.try_send(DriverInput::Tick { seq: self.seq }).is_err() {
                            self.stats.backpressure = self.stats.backpressure.saturating_add(1);
                        }
                    }

                    if self.watchdog_since.is_none() {
                        self.watchdog_since = Some(Instant::now());
                    }
                }
            }
        }

        self.drain_outputs();
        self.check_watchdog();

        if self.status.is_failed() {
            self.pending.clear();
            self.signal = None;
        }

        std::mem::take(&mut self.pending)
    }

    fn signal(&mut self) -> Option<DriverSignal> {
        self.signal.take()
    }

    fn status(&self) -> DriverStatus {
        self.status.clone()
    }

    fn take_strategy_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.strategy_log)
    }

    fn shutdown(&mut self) {
        if let Some(link) = self.link.take() {
            let _ = link.try_send(DriverInput::Shutdown);
        }

        // A poisoned thread (panic or watchdog) must not be joined: it may be wedged
        // inside the engine, and joining would hang the application — the very failure
        // mode the watchdog exists to prevent (§4.6.7).
        if let Some(worker) = self.worker.take() {
            if !self.poisoned {
                let _ = worker.join();
            }
        }

        self.engine = None;
        self.blackboard = None;
        self.stream = None;
        self.staging.clear();
        self.pending.clear();
        self.signal = None;
        self.strategy_log.clear();
        self.watchdog_since = None;
        self.started = false;
        self.status = DriverStatus::Ready;
    }
}

impl<E: DriverEngine> EventDriverHost<E> {
    /// The driver must lead a playable team (`PLAYER_TEAM_COUNT` slots).
    fn slot_check(&self, slot: TeamId) -> Result<(), DriverError> {
        if usize::from(slot.0) >= max_core::PLAYER_TEAM_COUNT {
            return Err(DriverError::Rejected(format!(
                "slot {slot:?} is not a playable team"
            )));
        }

        Ok(())
    }
}

/// Appends canonical strategy log lines to `ring`, dropping the oldest on overflow.
///
/// A free function rather than a method: the threaded drain holds an immutable borrow
/// of the driver link while it mutates its own counters (disjoint field borrows).
fn push_strategy_log(ring: &mut Vec<String>, lines: Vec<String>) {
    for line in lines {
        if ring.len() >= crate::bt::STRATEGY_LOG_CAPACITY {
            ring.remove(0);
        }

        ring.push(line);
    }
}

/// The driver thread: applies inputs to the blackboard and ticks the engine.
///
/// The loop **may block** on the channel — the thread is allowed to wait; the host never
/// does (§4.6.4 item 2). Every engine call is wrapped in `catch_unwind`, so a panic
/// becomes a [`DriverOutput::Failed`] report instead of a dead process (§4.6.4 item 4).
fn run_engine<E: DriverEngine>(mut engine: E, mut blackboard: AiBlackboard, end: DriverEnd) {
    while let Some(input) = end.recv() {
        match input {
            DriverInput::Shutdown => break,
            DriverInput::Observation(observation) => {
                blackboard.observe(
                    observation.view,
                    observation.resync,
                    observation.lost_events,
                    observation.seq,
                );
            }
            DriverInput::Event(event) => blackboard.push_event(*event),
            DriverInput::Phase(_phase) => {
                // The phase is part of the observation the host sends with it; the
                // blackboard derives `phase()` from the view (§4.6.2 `Phase`).
            }
            DriverInput::Tick { seq } => {
                let result = catch_unwind(AssertUnwindSafe(|| engine.tick(&mut blackboard)));

                match result {
                    Ok(output) => {
                        let _ = end.try_send(DriverOutput::Orders {
                            seq,
                            orders: output.orders,
                            signal: output.signal,
                            strategy_log: output.strategy_log,
                        });
                    }
                    Err(payload) => {
                        let _ = end.try_send(DriverOutput::Failed {
                            message: panic_message(payload),
                        });

                        break;
                    }
                }
            }
        }
    }
}
