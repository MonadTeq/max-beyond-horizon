//! Landing proximity ring expansion — the clock of `GameManager_DrawProximityZones`.
//!
//! `GameManager_DrawProximityZones` (`game_manager.cpp:8209-8244`) grows the two
//! proximity rings one map cell per game tick:
//!
//! ```c
//! for (int32_t proximity_range = 1; proximity_range <= ini_proximity_range; ++proximity_range) {
//!     base_values->SetAttribute(ATTRIB_SCAN, proximity_range);
//!     if (range < ini_exclude_range) {
//!         ++range;
//!         base_values->SetAttribute(ATTRIB_RANGE, range);
//!     }
//!     GameManager_AddDrawBounds(&bounds);
//!     while (!GameManager_ProcessTick(false)) {
//!         MouseEvent::ProcessInput();
//!     }
//! }
//! ```
//!
//! One iteration is one tick of `TIMER_FPS_TO_MS(24)` = 42 ms and draws the radii
//! of that iteration; the loop waits one tick after the last one as well, so the
//! whole expansion lasts 14 × 42 = 588 ms. The radius is a whole map cell — the
//! oracle interpolates nothing between two integer radii.
//!
//! Presentation only: the clock is advanced by the real frame time, is not part
//! of the snapshot/CRC, and `dt = 0` frames (QA/golden/headless) stand still.
//! A started clock that has not been advanced yet draws the settled picture, so a
//! static capture of a selected site keeps the two settled rings.

/// `TIMER_FPS_TO_MS(24)` (`timer.h:27`): one radius step, milliseconds.
pub const RING_STEP_MS: u64 = 42;

/// `proximity_range` (`settings.cpp:43`): the number of steps of the expansion.
pub const RING_STEPS: u32 = 14;

/// The expansion clock of one site selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RingExpansion {
    /// The series runs until the last step has been held for its tick.
    running: bool,
    /// Time spent in the series (real `dt`), microseconds.
    ///
    /// Microseconds keep the type comparable and the step arithmetic exact; the
    /// value derives from `dt` seconds, not from the simulation clock.
    elapsed_us: u64,
}

impl RingExpansion {
    /// A clock without a running expansion (the resting state of a frame).
    pub const fn new() -> Self {
        Self {
            running: false,
            elapsed_us: 0,
        }
    }

    /// Starts the expansion from its first step (`GameManager_DrawProximityZones`).
    pub fn start(&mut self) {
        self.running = true;
        self.elapsed_us = 0;
    }

    /// Whether the expansion still runs.
    pub const fn is_running(self) -> bool {
        self.running
    }

    /// The ring radius (in cells) drawn at the current clock position.
    ///
    /// `None` means the settled picture: the clock has not been advanced by a real
    /// frame (`dt = 0` capture) or the expansion is over.
    pub fn step(&self) -> Option<u32> {
        if !self.running || self.elapsed_us == 0 {
            return None;
        }

        let step = (self.elapsed_us / (RING_STEP_MS * 1_000)) as u32 + 1;

        Some(step.min(RING_STEPS))
    }

    /// Advances the clock by the real frame time; `Some(radius)` — the ring radius
    /// (in cells) of this frame, `None` before the start, after the end or for
    /// `dt = 0`.
    ///
    /// The step is `floor(elapsed / 42 ms) + 1`, so the frame at the boundary
    /// already shows the next radius. The clock keeps running through the final
    /// step's 42 ms hold, like the oracle's `while (!ProcessTick(false))` after
    /// the last `AddDrawBounds`.
    pub fn advance(&mut self, dt: f32) -> Option<u32> {
        if !self.running || !dt.is_finite() || dt <= 0.0 {
            return None;
        }

        let added = (f64::from(dt) * 1_000_000.0).round().max(0.0) as u64;
        self.elapsed_us = self.elapsed_us.saturating_add(added);

        let total_us = RING_STEP_MS * 1_000 * u64::from(RING_STEPS);
        if self.elapsed_us >= total_us {
            self.running = false;

            return None;
        }

        self.step()
    }
}

#[cfg(test)]
#[path = "ring_anim_tests.rs"]
mod tests;
