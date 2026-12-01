//! The driver channel — a **bounded, non-blocking** link between the host and a
//! driver thread (`ai-plugin-design.md` §4.6.4).
//!
//! Two crossbeam channels, both bounded, both used only through `try_send`/`try_recv`:
//!
//! * **host → driver**: events ([`DriverInput::Event`]) and control
//!   ([`DriverInput::Observation`], [`DriverInput::Phase`], [`DriverInput::Tick`],
//!   [`DriverInput::Shutdown`]). The host never blocks on it; a full channel is a
//!   *backpressure* condition, not a stall (§4.6.4 item 2).
//! * **driver → host**: finished batches ([`DriverOutput::Orders`]) and the panic
//!   report ([`DriverOutput::Failed`]). The driver thread never blocks either: if the
//!   host has not drained the previous batch, the batch is dropped and counted.
//!
//! Both channels carry **owned DTOs only** — an [`AiVisibleEvent`], a [`PlayerView`], a
//! [`Command`]. No reference to the simulation can travel through them, which is the
//! structural half of the Fair Play gate (§4.6.3: "the state does not enter the
//! driver thread").
//!
//! # Why the events have a separate staging ring
//!
//! crossbeam's bounded channel cannot discard its **oldest** item from the sender side,
//! and the overflow rule of §4.6.4 item 3 is drop-**oldest**. The adapter therefore
//! keeps the events in a bounded staging ring (the drop-oldest point, where the loss
//! counter lives) and drains it into the channel with `try_send`; the channel itself is
//! sized above the ring, so "channel full" only means the driver thread stopped
//! consuming — the watchdog's business, not the ring's.

use crossbeam_channel::{bounded, Receiver, Sender, TryRecvError, TrySendError};
use max_core::input::Command;
use max_core::observer::{AiVisibleEvent, PlayerView};

use crate::driver::{DriverPhase, DriverSignal};

/// One observation handed to the driver: the snapshot, and why it is being resent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverObservation {
    /// The snapshot of the slot, with the aggregated history of [`PlayerView::history`].
    pub view: PlayerView,
    /// `true` — a full resync after an event overflow (§4.6.4 item 3), not a phase start.
    pub resync: bool,
    /// Events lost since the previous delivery (0 for a phase start).
    pub lost_events: u64,
    /// The state version of this observation (the `seq` its events carry).
    pub seq: u64,
}

/// What the host sends to the driver thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverInput {
    /// A full snapshot (`DriverPhase` boundary or a resync after an overflow).
    Observation(Box<DriverObservation>),
    /// One visible fact (§4.6.2).
    Event(Box<AiVisibleEvent>),
    /// A phase boundary (`DriverPhase::TurnStart`/`TurnEnd`/…).
    Phase(DriverPhase),
    /// "Process what you have and produce this tick's batch". `seq` echoes the state
    /// version the tick belongs to (the driver reports it back with its orders).
    Tick {
        /// State version of the observation the tick follows.
        seq: u64,
    },
    /// Release resources and exit the loop.
    Shutdown,
}

/// What the driver thread sends back to the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverOutput {
    /// The batch of one tick, in the order the driver produced it (§4.6.5).
    Orders {
        /// The state version the tick was asked for.
        seq: u64,
        /// The commands, in production order.
        orders: Vec<Command>,
        /// The driver's own end-of-turn request, if any.
        signal: Option<DriverSignal>,
    },
    /// The adapter caught a panic (or the engine refused to continue): the host walks
    /// the fallback ladder (§4.5).
    Failed {
        /// Human-readable reason for the log/HUD.
        message: String,
    },
}

/// The host side of the driver link.
pub struct DriverLink {
    /// Host → driver.
    pub(crate) input: Sender<DriverInput>,
    /// Driver → host.
    pub(crate) output: Receiver<DriverOutput>,
    /// Capacity of the input channel (diagnostics).
    pub(crate) input_capacity: usize,
    /// Capacity of the output channel (diagnostics).
    pub(crate) output_capacity: usize,
}

impl std::fmt::Debug for DriverLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DriverLink")
            .field("input_capacity", &self.input_capacity)
            .field("output_capacity", &self.output_capacity)
            .finish()
    }
}

/// The driver-thread side of the driver link.
pub struct DriverEnd {
    /// Host → driver.
    pub(crate) input: Receiver<DriverInput>,
    /// Driver → host.
    pub(crate) output: Sender<DriverOutput>,
}

impl DriverLink {
    /// A link with the given capacities (each at least 1).
    pub fn new(input_capacity: usize, output_capacity: usize) -> (Self, DriverEnd) {
        let input_capacity = input_capacity.max(1);
        let output_capacity = output_capacity.max(1);

        let (input_tx, input_rx) = bounded::<DriverInput>(input_capacity);
        let (output_tx, output_rx) = bounded::<DriverOutput>(output_capacity);

        (
            Self {
                input: input_tx,
                output: output_rx,
                input_capacity,
                output_capacity,
            },
            DriverEnd {
                input: input_rx,
                output: output_tx,
            },
        )
    }

    /// Tries to hand one input to the driver **without blocking**.
    ///
    /// `Err` — the channel is full (the driver thread is not consuming: the watchdog's
    /// business) or the thread is gone (the driver failed).
    pub fn try_send(&self, input: DriverInput) -> Result<(), DriverChannelError> {
        match self.input.try_send(input) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(DriverChannelError::Backpressure),
            Err(TrySendError::Disconnected(_)) => Err(DriverChannelError::Closed),
        }
    }

    /// Whether the input channel is currently full.
    pub fn is_full(&self) -> bool {
        self.input.is_full()
    }

    /// Tries to take one output **without blocking**.
    pub fn try_recv(&self) -> Option<DriverOutput> {
        self.output.try_recv().ok()
    }

    /// How many messages are waiting in the input channel.
    pub fn queued_inputs(&self) -> usize {
        self.input.len()
    }
}

impl DriverEnd {
    /// Blocks for the next input. The **driver thread** may block; the host never does.
    pub fn recv(&self) -> Option<DriverInput> {
        self.input.recv().ok()
    }

    /// Non-blocking peek, used to coalesce the queued events before a tick.
    pub fn try_recv(&self) -> Option<DriverInput> {
        match self.input.try_recv() {
            Ok(input) => Some(input),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    /// Sends one output **without blocking**; `Err` when the host is not draining.
    pub fn try_send(&self, output: DriverOutput) -> Result<(), DriverChannelError> {
        match self.output.try_send(output) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(DriverChannelError::Backpressure),
            Err(TrySendError::Disconnected(_)) => Err(DriverChannelError::Closed),
        }
    }
}

/// Why a non-blocking send did not go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverChannelError {
    /// The channel is full: the consumer has not caught up (never a stall, §4.6.4).
    Backpressure,
    /// The other side is gone.
    Closed,
}
