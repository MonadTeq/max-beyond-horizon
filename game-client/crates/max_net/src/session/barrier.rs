//! Barrier bookkeeping: timings, retransmission actions and the tracker.
//!
//! Split from `session` under HR-2.2; behaviour-neutral.

use super::*;

/// Barrier bookkeeping (`docs/protocol.md` §8.6): repeat every 3 s, wait 30 s.
#[derive(Debug, Clone, Copy)]
pub struct BarrierTiming {
    /// Retransmit period.
    pub repeat: Duration,
    /// Give-up timeout.
    pub timeout: Duration,
}

impl Default for BarrierTiming {
    fn default() -> Self {
        Self {
            repeat: DEFAULT_BARRIER_REPEAT,
            timeout: DEFAULT_BARRIER_TIMEOUT,
        }
    }
}

/// Action produced by [`BarrierTracker::poll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarrierAction {
    /// Retransmit the packet.
    Retransmit {
        /// Packet to resend.
        packet: Packet,
        /// Retransmission number.
        attempt: u32,
    },
    /// The barrier timed out.
    TimedOut {
        /// Packet that timed out.
        packet: Packet,
    },
}

#[derive(Debug)]
struct PendingBarrier {
    packet: Packet,
    first_sent: Instant,
    last_sent: Instant,
    attempts: u32,
}

/// Tracks outgoing barrier packets.
///
/// The server arbiter does not echo barriers back (`docs/protocol.md` §8.6),
/// so the client cannot observe its own barrier being accepted. The tracker
/// therefore keeps retransmitting until the application calls
/// [`BarrierTracker::clear`] (exposed as [`SessionCommand::ClearBarriers`]),
/// and reports a timeout so the app can mark the turn as stalled.
#[derive(Debug)]
pub struct BarrierTracker {
    timing: BarrierTiming,
    pending: Vec<PendingBarrier>,
}

impl BarrierTracker {
    /// Creates a tracker with explicit timings.
    pub const fn new(timing: BarrierTiming) -> Self {
        Self {
            timing,
            pending: Vec::new(),
        }
    }

    /// Starts tracking a barrier packet at `now`.
    pub fn track(&mut self, packet: Packet, now: Instant) {
        self.pending.push(PendingBarrier {
            packet,
            first_sent: now,
            last_sent: now,
            attempts: 0,
        });
    }

    /// Number of tracked barriers.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// True when no barrier is tracked.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Drops all tracked barriers.
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// Returns due retransmits/timeouts and updates internal timestamps.
    pub fn poll(&mut self, now: Instant) -> Vec<BarrierAction> {
        let mut actions = Vec::new();
        let mut keep = Vec::with_capacity(self.pending.len());

        for mut pending in self.pending.drain(..) {
            if now.duration_since(pending.first_sent) >= self.timing.timeout {
                actions.push(BarrierAction::TimedOut {
                    packet: pending.packet,
                });
                continue;
            }
            if now.duration_since(pending.last_sent) >= self.timing.repeat {
                pending.last_sent = now;
                pending.attempts = pending.attempts.saturating_add(1);
                actions.push(BarrierAction::Retransmit {
                    packet: pending.packet.clone(),
                    attempt: pending.attempts,
                });
            }
            keep.push(pending);
        }

        self.pending = keep;
        actions
    }
}
