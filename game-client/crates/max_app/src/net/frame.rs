//! Frame clock of a windowed lockstep session.
//!
//! The lockstep driver of a match with a window is presentation-paced: it draws one
//! frame and runs one simulation tick per [`FRAME_INTERVAL`] (60 Hz, the C++ frame
//! rate of `GameManager_ProcessTick`). The driver must not pace itself with a
//! "sleep the tick interval after the work" timer: the rendered frame then costs
//! `render + interval` and the cadence follows the rendering time, which is felt as
//! stutter at every phase change (play loop ~40 fps, barrier wait ~50 fps). A
//! deadline clock keeps the frame rate fixed and lets a late frame restart the
//! cadence instead of accumulating a backlog.
//!
//! The clock is time only: it never advances the simulation (guardrail A2 — the
//! step count stays one tick per drawn frame).

use std::time::Duration;

/// Period of one drawn frame of a windowed lockstep session — 60 Hz.
pub(crate) const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Shortest transport wait of one frame — the floor of [`FrameClock::pump_until`].
///
/// A frame that overran its period is followed by one that is due at once
/// (`deadline == now`). The transport wait must not become zero then:
/// `pump_event` reports `Idle` **without polling the transport** when the
/// deadline has already passed, so a zero-length wait would stop applying the
/// peer's packets (and stop yielding to the async runtime) for as long as the
/// frames are late — the two-client lockstep gate deadlocks, and a live session
/// would build a packet backlog. Half a millisecond keeps the session fed and
/// costs a late HD frame ~2 % of its 27.6 ms work (≈35.5 fps instead of 36.2).
pub(crate) const MIN_TRANSPORT_WAIT: Duration = Duration::from_micros(500);

/// Deadline of the next frame of a windowed session.
#[derive(Debug, Clone)]
pub(crate) struct FrameClock {
    /// Frame period.
    period: Duration,
    /// Instant the next frame is due.
    deadline: tokio::time::Instant,
}

impl FrameClock {
    /// A clock whose first frame is due immediately.
    pub(crate) fn new(period: Duration) -> Self {
        Self {
            period,
            deadline: tokio::time::Instant::now(),
        }
    }

    /// The instant the next frame is due.
    pub(crate) fn deadline(&self) -> tokio::time::Instant {
        self.deadline
    }

    /// Instant for the transport wait that leads into the next frame.
    ///
    /// The deadline itself, but never less than [`MIN_TRANSPORT_WAIT`] from now —
    /// a late frame is due at once, and a zero-length wait would stop polling the
    /// transport (see the constant).
    pub(crate) fn pump_until(&self) -> tokio::time::Instant {
        self.deadline
            .max(tokio::time::Instant::now() + MIN_TRANSPORT_WAIT)
    }

    /// Schedules the frame after the current one.
    ///
    /// On time the cadence is kept exactly; a frame that overran its deadline
    /// starts the next one at once (`deadline = now`). The overrun itself is the
    /// whole penalty — adding a period on top of it would turn a slow path into
    /// `work + period` per frame (the HD path measured 27.6 ms of work but a
    /// 45.6 ms period, ~22 fps instead of ~36 fps).
    pub(crate) fn advance(&mut self) {
        let now = tokio::time::Instant::now();
        let next = self.deadline + self.period;

        self.deadline = if next > now { next } else { now };
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
