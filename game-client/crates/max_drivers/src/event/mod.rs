//! The **event-driven driver adapter** (`ai-plugin-design.md` §4.6.3–§4.6.7).
//!
//! [`EventDriverHost`] wraps an engine ([`DriverEngine`] — the reference one is
//! [`crate::bt::BtDriver`]) into a [`PlayerDriver`](crate::PlayerDriver), so the rest of
//! the system keeps the synchronous poll contract of §4.1 and knows nothing about
//! threads, channels or the event stream:
//!
//! ```text
//!   host (main thread)                        driver thread
//!   ─────────────────                         ─────────────
//!   PlayerView ──► AiEventStream ──► events ──► blackboard ──► tree.tick() ──► orders
//!        ▲          (N12 filter)     bounded, try_send             │
//!        └──────────────────────────────────── try_recv ◄──────────┘
//! ```
//!
//! The rules the adapter implements (all four are gate-checked in `tests/`):
//!
//! 1. **Fair Play** (§4.6.3): the only inputs are owned DTOs — a [`PlayerView`] and
//!    [`AiVisibleEvent`]s; the adapter never takes a `StateRef`, and
//!    [`max_core::observer::filter_for_ai`] drops anything the snapshot cannot justify.
//! 2. **Non-blocking** (§4.6.4 item 2): every send is `try_send`, every receive is
//!    `try_recv`; a slow or wedged driver cannot delay a tick.
//! 3. **Overflow** (§4.6.4 item 3): events live in a bounded staging ring; the **oldest**
//!    is dropped, the loss is counted and the next delivery is a full resync whose
//!    `PlayerView` carries the aggregated history ([`ViewHistory`]).
//! 4. **Watchdog and panic** (§4.6.4 item 4, §4.6.7): a tick that produces nothing within
//!    the watchdog window, or a panic inside the engine, becomes
//!    [`DriverStatus::Failed`] — the host then walks the fallback ladder (§4.5), and
//!    neither hangs the application.
//!
//! The thread is a **detail** (§4.6.4 item 1): spawned in
//! [`PlayerDriver::configure`], joined in [`PlayerDriver::shutdown`]; the WASM tier (F4)
//! uses [`ThreadMode::Inline`], which runs the same engine inside `poll`.

use std::time::Duration;

use max_core::input::Command;
use max_core::observer::events::{DEFAULT_HISTORY_WINDOW_TICKS, DEFAULT_WATCHDOG_MILLIS};
use max_core::observer::ViewHistory;

use crate::driver::DriverSignal;

pub mod channel;
pub mod host;

pub use channel::{
    DriverChannelError, DriverEnd, DriverInput, DriverLink, DriverObservation, DriverOutput,
};
pub use host::{EventDriverHost, EventDriverStats};

/// What one engine tick produced (`C` of the tree, §4.6.8).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineOutput {
    /// Commands, in the order the driver produced them (§4.6.5).
    pub orders: Vec<Command>,
    /// The driver's end-of-turn request, if any.
    pub signal: Option<DriverSignal>,
    /// Node visits spent by the tick (diagnostics, §4.6.7).
    pub operations: u32,
    /// The canonical strategic-layer log lines of this tick
    /// (`docs/ai/strategic-layer-risks.md` §4: one line per switch/override).
    ///
    /// Additive: an engine without a strategic layer keeps the empty default, and the
    /// adapter surfaces the lines through [`crate::DriverReport::strategy_log`] for the
    /// HUD/QA log.
    pub strategy_log: Vec<String>,
}

/// The decision machine inside the adapter (`ai-plugin-design.md` §4.6.8).
///
/// The trait is deliberately **tiny**: it sees the blackboard (`W`) and returns commands
/// (`C`). It cannot ask for the simulation, cannot block on time and cannot spawn its own
/// runtime — the three properties the design requires of the reference engine. Being
/// `Send + 'static`, the same value runs in a thread ([`ThreadMode::Threaded`]) or inline
/// ([`ThreadMode::Inline`]).
pub trait DriverEngine: Send + 'static {
    /// Applies the slot configuration before the first tick.
    ///
    /// Additive (the contract version stays): the reference engine reads its strategy
    /// profile from `DriverConfig::settings` here ("strategies as data",
    /// `scripted-ai-training.md` §2.1), an engine without settings keeps the no-op.
    fn configure(&mut self, _config: &crate::driver::DriverConfig) {}

    /// One tick: read the blackboard, write the batch.
    fn tick(&mut self, blackboard: &mut AiBlackboard) -> EngineOutput;
}

/// The blackboard (`W`) the engine sees.
pub use crate::bt::AiBlackboard;

/// Where the engine runs (§4.6.4 items 1 and 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThreadMode {
    /// A `std::thread` per driver slot — the desktop form.
    #[default]
    Threaded,
    /// The engine runs inside `poll` — the WASM tier of F4, and the mode the tests use
    /// to prove that the engine does not depend on the thread.
    Inline,
}

/// How many events the reference adapter stages (the drop-oldest point of §4.6.4).
pub const DEFAULT_EVENT_CAPACITY: usize = 64;
/// How many output batches the reference adapter may queue for the host.
pub const DEFAULT_COMMAND_CAPACITY: usize = 8;

/// The adapter settings (§4.6.7: internal configuration, never part of the API).
///
/// The trait and `DRIVER_API_VERSION` do not change when a driver is tuned: timeouts and
/// budgets are settings of the adapter, as the design requires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDriverSettings {
    /// How long one tick may take before the watchdog closes it (§4.6.7).
    pub watchdog: Duration,
    /// How many events the staging ring keeps (the drop-oldest point, §4.6.4 item 3).
    pub event_capacity: usize,
    /// How many output batches the driver may queue for the host.
    pub command_capacity: usize,
    /// The tree's own operation budget (§4.6.7).
    pub max_operations: u32,
    /// The aggregation window of the resync history (≥ the watchdog window).
    pub history_window_ticks: u32,
    /// Threaded (desktop) or inline (WASM tier) execution.
    pub thread_mode: ThreadMode,
}

impl Default for EventDriverSettings {
    fn default() -> Self {
        Self {
            watchdog: Duration::from_millis(u64::from(DEFAULT_WATCHDOG_MILLIS)),
            event_capacity: DEFAULT_EVENT_CAPACITY,
            command_capacity: DEFAULT_COMMAND_CAPACITY,
            max_operations: crate::bt::BT_MAX_OPERATIONS,
            history_window_ticks: DEFAULT_HISTORY_WINDOW_TICKS,
            thread_mode: ThreadMode::Threaded,
        }
    }
}

impl EventDriverSettings {
    /// The settings with an explicit watchdog window.
    pub fn with_watchdog(mut self, watchdog: Duration) -> Self {
        self.watchdog = watchdog;

        self
    }

    /// The settings with an explicit staging capacity (the overflow gate).
    pub fn with_event_capacity(mut self, event_capacity: usize) -> Self {
        self.event_capacity = event_capacity.max(1);

        self
    }

    /// The settings of an inline (threadless) driver — the WASM tier of §4.6.4 item 5.
    pub fn inline(mut self) -> Self {
        self.thread_mode = ThreadMode::Inline;

        self
    }

    /// The window the resync history must cover (§4.6.4 item 3): at least the watchdog.
    pub fn history_window(&self) -> u32 {
        let millis = self.watchdog.as_millis().min(u128::from(u32::MAX)) as u32;
        let watchdog_window = ViewHistory::window_for_watchdog(millis);

        self.history_window_ticks.max(watchdog_window).max(1)
    }
}

/// The panic payload as a log line (§4.6.4 item 4: a panic must not kill the app).
pub(crate) fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }

    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }

    "driver engine panicked".to_string()
}
