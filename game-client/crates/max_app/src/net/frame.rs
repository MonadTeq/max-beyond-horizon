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

    /// Schedules the frame after the current one.
    ///
    /// On time the cadence is kept exactly; an overrun (a slow frame) restarts it
    /// from now, so a late frame is not followed by a burst of faster ones.
    pub(crate) fn advance(&mut self) {
        let now = tokio::time::Instant::now();
        let next = self.deadline + self.period;

        self.deadline = if next > now { next } else { now + self.period };
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
