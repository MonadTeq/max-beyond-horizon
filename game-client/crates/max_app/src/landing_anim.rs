//! Arrival zoom of a match start — the landing sequence of the original.
//!
//! `GameManager_GameSetup` (`game_manager.cpp:1907-1927`) runs the deploy
//! (`GAME_STATE_12_DEPLOYING_UNITS`, `GameManager_ProcessTeamMissionSupplyUnits`),
//! then `GameManager_LandingSequence.OpenPanel()` and the arrival zoom:
//!
//! ```c
//! zoom_level = 4;
//! max_zoom_level = 64;
//! while (zoom_level <= max_zoom_level) {
//!     timestamp = timer_get();
//!     GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, zoom_level, 0, false);
//!     GameManager_ProcessTick(false);
//!     while ((timer_get() - timestamp) < TIMER_FPS_TO_MS(48)) { SDL_Delay(1); }
//!     zoom_level *= 2;
//! }
//! ```
//!
//! Every level is held `TIMER_FPS_TO_MS(48)` = 48 ms and the camera keeps its
//! centre, so the view arrives at 1:1 on the landed base. The port replays the
//! same series on the real frame clock; the `dt = 0` frames (QA/golden/headless)
//! never start it, so every static frame stays byte-identical.
//!
//! Presentation only: the camera and the clock are not part of the snapshot/CRC.

/// Vertical arrival series of the oracle (`zoom_level *= 2`, 4 → 64).
pub const ZOOM_LEVELS: [u32; 5] = [4, 8, 16, 32, 64];

/// `TIMER_FPS_TO_MS(48)` (`timer.h:27`): time each level is held, 48 ms.
pub const ZOOM_STEP_MS: f32 = 48.0;

/// The arrival-zoom clock of one match start.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LandingAnimation {
    /// The series runs until the last level was applied.
    running: bool,
    /// Time spent in the series (real `dt`), milliseconds.
    elapsed_ms: f32,
}

impl LandingAnimation {
    /// A match without a running arrival sequence (the resting state of a frame).
    pub const fn new() -> Self {
        Self {
            running: false,
            elapsed_ms: 0.0,
        }
    }

    /// Back to the resting state (`App::reset_visual_state`: a new match).
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Starts the series (`OpenPanel` of the same frame, `game_manager.cpp:1907`).
    pub fn start(&mut self) {
        self.running = true;
        self.elapsed_ms = 0.0;
    }

    /// Whether the series still runs.
    pub const fn is_running(self) -> bool {
        self.running
    }

    /// Advances the clock by the real frame time; `Some(level)` — the zoom level of
    /// this frame (`None` before the start, after the end or for `dt = 0`).
    ///
    /// The step is `floor(elapsed / 48 ms)`, so the frame at the boundary already
    /// shows the next level, exactly like the oracle's `while` loop.
    pub fn advance(&mut self, dt: f32) -> Option<u32> {
        if !self.running || !dt.is_finite() || dt <= 0.0 {
            return None;
        }

        self.elapsed_ms += dt * 1000.0;
        let step = ((self.elapsed_ms / ZOOM_STEP_MS) as usize).min(ZOOM_LEVELS.len() - 1);
        // The last level is the last step of the series: the next frame stops.
        self.running = step + 1 < ZOOM_LEVELS.len();

        Some(ZOOM_LEVELS[step])
    }
}

#[cfg(test)]
#[path = "landing_anim_tests.rs"]
mod tests;
