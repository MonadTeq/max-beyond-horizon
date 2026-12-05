//! The hybrid of §5.4: the LLM is the strategy, a deterministic script is the micro.
//!
//! The contract does not change: the hybrid is still a [`PlayerDriver`] that returns
//! `Command`s. What changes is **what the LLM decides**. Instead of a batch of unit
//! orders that must all arrive inside one turn window, the model produces the turn's
//! *intentions* ([`StrategyPlan`]: "this unit goes there", "attack that enemy", "build a
//! light plant here"), and the micro script turns them into orders **one poll at a
//! time**, skipping units it already ordered.
//!
//! Why this is worth a separate driver (§5.4):
//!
//! * LLM latency no longer gates the units: a late plan simply starts the script later
//!   in the same turn instead of losing the turn;
//! * the cost drops — one LLM call per turn instead of one per decision;
//! * the script is deterministic and testable without an API (`DeterministicMicro` is a
//!   pure function of the plan and the observation).
//!
//! # Interface status (F2)
//!
//! The scaffold is the design's: [`MicroScript`] is the seam a real port-level script
//! (the behaviour tree of §4.6.8, or a custom executor) plugs into. The shipped
//! [`DeterministicMicro`] is deliberately small — it executes the plan's goals in the
//! model's order with a per-poll and per-turn cap — because the *micro predicate library*
//! (pathing heuristics, threat response) is the reference BT driver's job, not the LLM
//! adapter's. The numbers are not invented: the caps are configuration
//! ([`MicroSettings`]).
//!
//! # What the hybrid does not do
//!
//! It does not merge the two decisions into one silent batch: the plan goals are
//! validated by [`crate::reply::resolve_reply`] against the observation at the turn
//! boundary, and the script rebuilds each command from the **current** observation, so a
//! unit that died between the plan and its execution is simply skipped
//! ([`MicroOutcome::skipped`]).

use std::collections::{BTreeSet, VecDeque};

use max_core::input::Command;
use max_core::observer::PlayerView;
use max_drivers::{
    DriverConfig, DriverError, DriverManifest, DriverPhase, DriverSignal, DriverStatus,
    PlayerDriver,
};

use crate::client::ClientStats;
use crate::config::LlmSettings;
use crate::driver::{LlmDriver, LlmStats};
use crate::http::HttpTransport;
use crate::reply::{intent_command, ToolIntent};

/// The strategy of one turn: the goals the LLM handed to the micro script, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrategyPlan {
    goals: Vec<ToolIntent>,
    turn: i32,
}

impl StrategyPlan {
    /// An empty plan of `turn`.
    pub fn new(turn: i32) -> Self {
        Self {
            goals: Vec::new(),
            turn,
        }
    }

    /// The plan of `turn` from the model's validated intents.
    pub fn from_intents(intents: Vec<ToolIntent>, turn: i32) -> Self {
        Self {
            goals: intents,
            turn,
        }
    }

    /// The goals, in the model's order.
    pub fn goals(&self) -> &[ToolIntent] {
        &self.goals
    }

    /// The turn the plan belongs to.
    pub const fn turn(&self) -> i32 {
        self.turn
    }

    /// Whether the plan has any goal.
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty()
    }
}

/// What one micro tick produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MicroOutcome {
    /// Commands to submit, in order.
    pub commands: Vec<Command>,
    /// Every goal was handled (the turn may close once the LLM is done too).
    pub done: bool,
    /// Goals whose unit was gone or whose order could not be rebuilt.
    pub skipped: usize,
}

/// Caps of the micro script (`ai-plugin-design.md` §4.4: the per-turn order budget).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MicroSettings {
    /// Commands one poll may issue (the micro spreads the plan over the turn).
    pub orders_per_poll: usize,
    /// Commands one turn may issue in total.
    pub orders_per_turn: usize,
}

impl Default for MicroSettings {
    fn default() -> Self {
        Self {
            orders_per_poll: 2,
            orders_per_turn: 32,
        }
    }
}

/// The micro-execution seam of §5.4: plan + observation → orders, one tick per poll.
pub trait MicroScript: Send {
    /// The slot's turn started: forget the previous turn's bookkeeping.
    fn begin_turn(&mut self, view: &PlayerView);
    /// One tick: at most a handful of orders, plus "the plan is handled".
    fn tick(&mut self, plan: &StrategyPlan, view: &PlayerView) -> MicroOutcome;
}

/// The shipped micro script: the plan's goals in order, one unit order at a time.
#[derive(Debug, Clone)]
pub struct DeterministicMicro {
    settings: MicroSettings,
    issued_units: BTreeSet<u16>,
    cursor: usize,
    issued_total: usize,
}

impl Default for DeterministicMicro {
    fn default() -> Self {
        Self::new(MicroSettings::default())
    }
}

impl DeterministicMicro {
    /// A micro script with explicit caps.
    pub fn new(settings: MicroSettings) -> Self {
        Self {
            settings,
            issued_units: BTreeSet::new(),
            cursor: 0,
            issued_total: 0,
        }
    }

    /// The caps.
    pub const fn settings(&self) -> MicroSettings {
        self.settings
    }
}

impl MicroScript for DeterministicMicro {
    fn begin_turn(&mut self, _view: &PlayerView) {
        self.issued_units.clear();
        self.cursor = 0;
        self.issued_total = 0;
    }

    fn tick(&mut self, plan: &StrategyPlan, view: &PlayerView) -> MicroOutcome {
        let mut outcome = MicroOutcome::default();

        if plan.is_empty() {
            return outcome;
        }

        while outcome.commands.len() < self.settings.orders_per_poll
            && self.cursor < plan.goals().len()
        {
            if self.issued_total >= self.settings.orders_per_turn {
                break;
            }

            let goal = &plan.goals()[self.cursor];
            self.cursor += 1;

            match goal {
                ToolIntent::EndTurn => {
                    outcome.done = true;
                }
                ToolIntent::Chat { .. } => {
                    // Chat is not a unit action; the adapter forwards it (a chat line is
                    // an output, not a goal of the script, §9.6 item 6).
                }
                other => {
                    let unit = goal_unit(other);

                    if let Some(unit) = unit {
                        if self.issued_units.contains(&unit) {
                            continue;
                        }
                    }

                    match intent_command(view, other) {
                        Some(command) => {
                            outcome.commands.push(command);
                            self.issued_total += 1;

                            if let Some(unit) = unit {
                                self.issued_units.insert(unit);
                            }
                        }
                        None => outcome.skipped += 1,
                    }
                }
            }
        }

        if self.cursor >= plan.goals().len() || self.issued_total >= self.settings.orders_per_turn {
            outcome.done = true;
        }

        outcome
    }
}

fn goal_unit(intent: &ToolIntent) -> Option<u16> {
    match intent {
        ToolIntent::Move { unit, .. }
        | ToolIntent::Attack { unit, .. }
        | ToolIntent::Stop { unit }
        | ToolIntent::Build { unit, .. }
        | ToolIntent::Produce { unit, .. }
        | ToolIntent::Allocate { unit, .. } => Some(*unit),
        ToolIntent::Chat { .. } | ToolIntent::EndTurn => None,
    }
}

/// The hybrid driver: `PlayerDriver` over an [`LlmDriver`] (strategy) and a
/// [`MicroScript`] (micro).
pub struct HybridDriver {
    llm: LlmDriver,
    micro: DeterministicMicro,
    plan: StrategyPlan,
    pending: VecDeque<Command>,
    signal: Option<DriverSignal>,
}

impl std::fmt::Debug for HybridDriver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HybridDriver")
            .field("llm", &self.llm)
            .field("micro", &self.micro.settings())
            .field("plan", &self.plan)
            .finish()
    }
}

impl HybridDriver {
    /// A hybrid driver whose LLM runs in [`crate::config::LlmMode::Hybrid`].
    pub fn new(mut settings: LlmSettings) -> Self {
        settings.mode = crate::config::LlmMode::Hybrid;

        Self::wrap(LlmDriver::with_settings(settings))
    }

    /// A hybrid driver over an explicitly built LLM driver (an injected transport, a
    /// per-slot id).
    pub fn wrap(llm: LlmDriver) -> Self {
        Self {
            llm,
            micro: DeterministicMicro::default(),
            plan: StrategyPlan::new(0),
            pending: VecDeque::new(),
            signal: None,
        }
    }

    /// The hybrid driver with an explicit micro script configuration.
    pub fn with_micro(mut self, micro: DeterministicMicro) -> Self {
        self.micro = micro;

        self
    }

    /// Builds a hybrid driver over an injected transport.
    pub fn with_transport(
        settings: LlmSettings,
        transport: std::sync::Arc<dyn HttpTransport>,
        id: impl Into<String>,
    ) -> Self {
        let mut settings = settings;
        settings.mode = crate::config::LlmMode::Hybrid;

        Self::wrap(LlmDriver::with_transport(settings, transport, id))
    }

    /// The strategy-side adapter (counters, model, last prompt).
    pub const fn llm(&self) -> &LlmDriver {
        &self.llm
    }

    /// The strategy-side adapter, mutably.
    pub const fn llm_mut(&mut self) -> &mut LlmDriver {
        &mut self.llm
    }

    /// The plan the script is executing.
    pub const fn plan(&self) -> &StrategyPlan {
        &self.plan
    }

    /// The LLM counters.
    pub const fn stats(&self) -> LlmStats {
        self.llm.stats()
    }

    /// The client counters.
    pub const fn client_stats(&self) -> ClientStats {
        self.llm.client_stats()
    }
}

impl PlayerDriver for HybridDriver {
    fn manifest(&self) -> &DriverManifest {
        self.llm.manifest()
    }

    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError> {
        self.llm.configure(config)?;
        self.plan = StrategyPlan::new(self.plan.turn());
        self.pending.clear();
        self.signal = None;

        Ok(())
    }

    fn on_phase(&mut self, phase: DriverPhase, view: &PlayerView) {
        self.llm.on_phase(phase, view);

        if phase == DriverPhase::TurnStart {
            self.micro.begin_turn(view);
            self.plan = StrategyPlan::new(view.phase.turn_counter);
            self.signal = None;
        }
    }

    fn poll(&mut self, view: &PlayerView) -> Vec<Command> {
        // 1. The strategy side: the adapter returns only chat in hybrid mode.
        let chat = self.llm.poll(view);
        self.pending.extend(chat);

        // 2. A fresh plan replaces the previous one (the model may revise mid-turn).
        let intents = self.llm.take_planned_intents();

        if !intents.is_empty() {
            self.plan = StrategyPlan::from_intents(intents, view.phase.turn_counter);
        }

        // 3. The micro side: a couple of orders per poll, from the current observation.
        let outcome = self.micro.tick(&self.plan, view);
        self.pending.extend(outcome.commands);

        if let Some(signal) = self.llm.signal() {
            if matches!(signal, DriverSignal::EndTurn | DriverSignal::Pass) {
                self.signal = Some(signal);
            }
        }

        // 4. The plan is executed and the strategy side has nothing in flight: close the
        //    turn ourselves — a hybrid turn must not wait for the host timeout.
        if outcome.done && !self.plan.is_empty() && !self.llm.is_waiting() {
            self.signal = Some(DriverSignal::EndTurn);
        }

        self.pending.drain(..).collect()
    }

    fn signal(&mut self) -> Option<DriverSignal> {
        self.signal.take()
    }

    fn status(&self) -> DriverStatus {
        self.llm.status()
    }

    fn shutdown(&mut self) {
        self.llm.shutdown();
        self.pending.clear();
        self.signal = None;
    }
}

#[cfg(test)]
#[path = "hybrid_tests.rs"]
mod tests;
