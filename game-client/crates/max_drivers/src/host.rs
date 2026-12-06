//! `DriverHost` — the injection layer: one driver per slot, budgets, timeout,
//! fallback.
//!
//! `ai-plugin-design.md` §3.2/§4.3–4.5. The host owns the drivers and is the only
//! place where their output meets the game:
//!
//! 1. [`DriverHost::install`] checks the manifest (contract range, fairness) and
//!    configures the driver; a refusal leaves the slot to the port's own AI.
//! 2. [`DriverHost::begin_turn`] tells the driver that its turn started
//!    (`DriverPhase::TurnStart`) — the one point where a turn-based driver begins to
//!    think.
//! 3. [`DriverHost::poll_turn`] asks for orders, runs them through the ownership
//!    filter (gate G4) and reports what the caller must do: submit the orders, close
//!    the turn, or take the fallback.
//! 4. [`DriverHost::end_turn`] closes the driver's turn (`DriverPhase::TurnEnd`).
//!
//! Timeouts are counted in **polls** (frames), not in wall-clock time: the host has
//! no clock of its own (N9 keeps time out of the simulation; the application owns
//! the frame) and a poll count is deterministic and testable.
//!
//! The host **never** touches the simulation: it returns commands, the application
//! submits them through the same channel a human uses (`max_app`: `hud.pending` →
//! `apply_now`, exactly like the menu).

use max_core::observer::PlayerView;
use max_core::team::TeamId;
use max_core::universe::StateRef;
use max_core::TEAM_SLOTS;

use crate::driver::{
    DriverConfig, DriverError, DriverPhase, DriverReport, DriverSignal, DriverStatus,
    FallbackPolicy, PlayerDriver,
};
use crate::manifest::DriverManifest;
use crate::ownership::{filter_orders, DriverFilterReport, OrderLimits, RejectedCommand};

/// What the application has to do after one [`DriverHost::poll_turn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverTurnOutcome {
    /// The driver is still working: poll again on the next frame.
    Continue,
    /// The driver finished the turn (signal `EndTurn`/`Pass`, or the time window
    /// closed with [`FallbackPolicy::Pass`]) — close the turn.
    EndTurn,
    /// The driver failed or timed out under [`FallbackPolicy::BuiltinForTurn`]: the
    /// caller runs the port's own AI for **this** turn (`Ai_BeginTurn` for the slot).
    FallbackTurn,
    /// The driver failed or timed out under [`FallbackPolicy::BuiltinForMatch`]: the
    /// caller switches the slot to [`max_core::game::SlotDriver::Builtin`] for the
    /// rest of the match.
    FallbackMatch,
    /// No driver (or a retired one) leads this slot.
    NoDriver,
}

/// Lifecycle of one installed driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverSlotState {
    /// Installed, waiting for its turn.
    Idle,
    /// Its turn is running.
    Running,
    /// The current turn was handed to the port's own AI
    /// ([`FallbackPolicy::BuiltinForTurn`]): the driver is still installed, but it is
    /// not polled until the next [`DriverHost::begin_turn`].
    Suspended,
    /// Retired (`BuiltinForMatch` fallback or a failed install): no more polls.
    Retired,
}

/// Per-slot counters of one match — the driver report of `ai-plugin-design.md` §4.4.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DriverStats {
    /// Turns the driver led.
    pub turns: u32,
    /// Commands accepted by the ownership filter.
    pub orders_accepted: u32,
    /// Commands dropped by the ownership filter.
    pub orders_rejected: u32,
    /// Turns closed because the poll window expired.
    pub timeouts: u32,
    /// Times the fallback ladder fired.
    pub fallbacks: u32,
    /// Times the driver itself reported [`DriverStatus::Failed`].
    pub failures: u32,
}

/// The result of one poll of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverPoll {
    /// The slot that was polled.
    pub slot: TeamId,
    /// Ownership-filtered commands, ready for the command channel.
    pub orders: Vec<max_core::input::Command>,
    /// What the filter dropped (report/diagnostics).
    pub rejected: Vec<RejectedCommand>,
    /// The driver's own end-of-turn request, if any.
    pub signal: Option<DriverSignal>,
    /// What the caller must do with the turn.
    pub outcome: DriverTurnOutcome,
    /// The canonical strategic-layer log lines the driver produced since the previous
    /// poll (`docs/ai/strategic-layer-risks.md` §4). The host simply forwards them; they
    /// are diagnostics, not commands.
    pub strategy_log: Vec<String>,
}

impl DriverPoll {
    /// An empty poll (`NoDriver`).
    fn empty(slot: TeamId, outcome: DriverTurnOutcome) -> Self {
        Self {
            slot,
            orders: Vec::new(),
            rejected: Vec::new(),
            signal: None,
            outcome,
            strategy_log: Vec::new(),
        }
    }
}

/// One installed driver and its per-match bookkeeping.
struct DriverSlot {
    driver: Box<dyn PlayerDriver>,
    manifest: DriverManifest,
    config: DriverConfig,
    state: DriverSlotState,
    polls: u32,
    stats: DriverStats,
}

/// The host of all drivers of one match.
#[derive(Default)]
pub struct DriverHost {
    slots: [Option<DriverSlot>; TEAM_SLOTS],
}

impl std::fmt::Debug for DriverHost {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut list = formatter.debug_list();

        for (slot, entry) in self.slots.iter().enumerate() {
            if let Some(entry) = entry {
                list.entry(&(slot, entry.manifest.id.as_str(), entry.state));
            }
        }

        list.finish()
    }
}

impl DriverHost {
    /// An empty host (every slot stays with the port's own AI).
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    /// Installs `driver` for `slot`.
    ///
    /// Refuses (with the reason) when the manifest is incompatible
    /// ([`DriverManifest::check`]) or the driver refuses the configuration — the
    /// caller then keeps [`max_core::game::SlotDriver::Builtin`] for that slot, which
    /// is the design's "fallback to builtin on an incompatible plugin".
    pub fn install(
        &mut self,
        slot: TeamId,
        mut driver: Box<dyn PlayerDriver>,
        config: DriverConfig,
    ) -> Result<(), DriverError> {
        if slot.0 as usize >= max_core::PLAYER_TEAM_COUNT {
            return Err(DriverError::Rejected(format!(
                "slot {slot:?} is not a playable team"
            )));
        }

        let manifest = driver.manifest().clone();
        manifest.check()?;

        if self
            .slots
            .iter()
            .flatten()
            .any(|entry| entry.manifest.id == manifest.id)
        {
            return Err(DriverError::DuplicateId(manifest.id));
        }

        driver.configure(&config)?;

        self.slots[slot.0 as usize] = Some(DriverSlot {
            driver,
            manifest,
            config,
            state: DriverSlotState::Idle,
            polls: 0,
            stats: DriverStats::default(),
        });

        Ok(())
    }

    /// Whether a driver leads `slot` — installed and available **for this turn**.
    ///
    /// `false` for a retired slot and for one whose current turn was handed to the
    /// port's own AI ([`DriverSlotState::Suspended`], `BuiltinForTurn`): the caller
    /// must run the built-in AI path for the rest of that turn, and the driver takes
    /// its slot back on the next [`Self::begin_turn`].
    pub fn has_driver(&self, slot: TeamId) -> bool {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .is_some_and(|entry| {
                matches!(
                    entry.state,
                    DriverSlotState::Idle | DriverSlotState::Running
                )
            })
    }

    /// The manifest of `slot`'s driver.
    pub fn manifest(&self, slot: TeamId) -> Option<&DriverManifest> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .map(|entry| &entry.manifest)
    }

    /// The configuration of `slot`'s driver.
    pub fn config(&self, slot: TeamId) -> Option<&DriverConfig> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .map(|entry| &entry.config)
    }

    /// The lifecycle state of `slot`'s driver.
    pub fn slot_state(&self, slot: TeamId) -> Option<DriverSlotState> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .map(|entry| entry.state)
    }

    /// The counters of `slot`'s driver.
    pub fn stats(&self, slot: TeamId) -> Option<DriverStats> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .map(|entry| entry.stats)
    }

    /// Adapter diagnostics of `slot` (`None` — no driver or the adapter reports nothing).
    pub fn report(&self, slot: TeamId) -> Option<DriverReport> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .and_then(|entry| entry.driver.report())
    }

    /// The driver's own status (for the HUD/report).
    pub fn status(&self, slot: TeamId) -> Option<DriverStatus> {
        self.slots
            .get(slot.0 as usize)
            .and_then(Option::as_ref)
            .map(|entry| entry.driver.status())
    }

    /// Starts `slot`'s turn for the driver: `DriverPhase::TurnStart` with a fresh
    /// observation, budgets and the poll counter reset.
    ///
    /// Returns `false` when no driver leads the slot (the caller keeps its own AI
    /// path).
    pub fn begin_turn(&mut self, slot: TeamId, view: &PlayerView) -> bool {
        let Some(entry) = self
            .slots
            .get_mut(usize::from(slot.0))
            .and_then(Option::as_mut)
        else {
            return false;
        };

        if entry.state == DriverSlotState::Retired {
            return false;
        }

        entry.state = DriverSlotState::Running;
        entry.polls = 0;
        entry.stats.turns += 1;
        entry.driver.on_phase(DriverPhase::TurnStart, view);

        true
    }

    /// Polls `slot`'s driver once and applies the ownership filter.
    ///
    /// `state` is the live read-only state the filter judges against: a driver may
    /// only command units of its own slot (gate G4). The caller submits
    /// [`DriverPoll::orders`] through the ordinary command channel and acts on
    /// [`DriverPoll::outcome`].
    pub fn poll_turn(
        &mut self,
        slot: TeamId,
        view: &PlayerView,
        state: StateRef<'_>,
    ) -> DriverPoll {
        let Some(entry) = self
            .slots
            .get_mut(usize::from(slot.0))
            .and_then(Option::as_mut)
        else {
            return DriverPoll::empty(slot, DriverTurnOutcome::NoDriver);
        };

        match entry.state {
            // Retired: never polled again. Suspended: this turn was handed to the
            // port's own AI — the driver must not act in it any more.
            DriverSlotState::Retired | DriverSlotState::Suspended => {
                return DriverPoll::empty(slot, DriverTurnOutcome::NoDriver);
            }
            DriverSlotState::Running => {}
            DriverSlotState::Idle => {
                // A turn was not announced (a driver installed mid-turn): start it
                // here so that the contract "`on_phase(TurnStart)` before `poll`"
                // always holds.
                entry.state = DriverSlotState::Running;
                entry.polls = 0;
                entry.stats.turns += 1;
                entry.driver.on_phase(DriverPhase::TurnStart, view);
            }
        }

        // The driver failed (`DriverStatus::Failed`) or its turn window is already
        // exhausted: the ladder replaces the whole turn, so nothing of this poll is
        // applied and the counters stay honest.
        let exhausted = entry.polls >= entry.config.turn_timeout_polls.max(1);

        if entry.driver.status().is_failed() {
            entry.stats.failures += 1;

            return self.fallback(slot);
        }

        if exhausted {
            entry.stats.timeouts += 1;

            return self.fallback(slot);
        }

        let commands = entry.driver.poll(view);

        // The driver may fail **during** the poll (a panic in its engine, a watchdog that
        // fired inside the adapter — `ai-plugin-design.md` §4.6.4 item 4, §4.6.7): the
        // batch of this poll is then discarded and the ladder replaces the turn, exactly
        // as for a failure reported before the poll.
        if entry.driver.status().is_failed() {
            entry.stats.failures += 1;

            return self.fallback(slot);
        }

        let report: DriverFilterReport = filter_orders(state, slot, commands, &entry.config.limits);

        entry.polls += 1;
        entry.stats.orders_accepted += report.accepted_count() as u32;
        entry.stats.orders_rejected += report.rejected_count() as u32;

        let signal = entry.driver.signal();
        let strategy_log = entry.driver.take_strategy_log();

        DriverPoll {
            slot,
            orders: report.accepted,
            rejected: report.rejected,
            signal,
            outcome: match signal {
                Some(DriverSignal::EndTurn | DriverSignal::Pass) => DriverTurnOutcome::EndTurn,
                None => DriverTurnOutcome::Continue,
            },
            strategy_log,
        }
    }

    /// Closes `slot`'s turn: `DriverPhase::TurnEnd`.
    pub fn end_turn(&mut self, slot: TeamId, view: &PlayerView) {
        let Some(entry) = self
            .slots
            .get_mut(usize::from(slot.0))
            .and_then(Option::as_mut)
        else {
            return;
        };

        if entry.state == DriverSlotState::Running {
            entry.state = DriverSlotState::Idle;
            entry.polls = 0;
            entry.driver.on_phase(DriverPhase::TurnEnd, view);
        }
    }

    /// Retires `slot`'s driver: it is shut down and never polled again.
    pub fn retire(&mut self, slot: TeamId) {
        let Some(entry) = self
            .slots
            .get_mut(usize::from(slot.0))
            .and_then(Option::as_mut)
        else {
            return;
        };

        entry.state = DriverSlotState::Retired;
        entry.driver.shutdown();
    }

    /// Shuts every driver down (end of the match).
    pub fn shutdown_all(&mut self) {
        for entry in self.slots.iter_mut().flatten() {
            entry.state = DriverSlotState::Retired;
            entry.driver.shutdown();
        }
    }

    /// The fallback ladder of `ai-plugin-design.md` §4.5.
    ///
    /// The policy decides whether the slot stays with the driver at all:
    ///
    /// * [`FallbackPolicy::Pass`] — the turn is closed without orders;
    /// * [`FallbackPolicy::BuiltinForTurn`] — the caller runs the port's own AI for
    ///   this turn; the driver keeps the slot for the following turns;
    /// * [`FallbackPolicy::BuiltinForMatch`] — the driver is retired and the slot
    ///   belongs to the port's own AI for the rest of the match.
    fn fallback(&mut self, slot: TeamId) -> DriverPoll {
        let Some(entry) = self
            .slots
            .get_mut(usize::from(slot.0))
            .and_then(Option::as_mut)
        else {
            return DriverPoll::empty(slot, DriverTurnOutcome::NoDriver);
        };

        entry.stats.fallbacks += 1;

        let outcome = match entry.config.fallback {
            FallbackPolicy::Pass => DriverTurnOutcome::EndTurn,
            FallbackPolicy::BuiltinForTurn => {
                // The turn belongs to the port's own AI now; the driver takes its slot
                // back on the next `begin_turn`.
                entry.state = DriverSlotState::Suspended;
                entry.polls = 0;

                DriverTurnOutcome::FallbackTurn
            }
            FallbackPolicy::BuiltinForMatch => {
                entry.state = DriverSlotState::Retired;
                entry.driver.shutdown();

                DriverTurnOutcome::FallbackMatch
            }
        };

        DriverPoll::empty(slot, outcome)
    }

    /// The budgets of `slot`'s driver (the host enforces them; the UI shows them).
    pub fn limits(&self, slot: TeamId) -> Option<OrderLimits> {
        self.config(slot).map(|config| config.limits)
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
