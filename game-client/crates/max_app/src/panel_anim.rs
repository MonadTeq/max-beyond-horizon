//! Opening and closing of the left panel — `MenuLandingSequence`
//! (`origins/max-cpp-port/src/menulandingsequence.cpp`).
//!
//! # What the original does
//!
//! The left side panel of the game window is covered by two plain metal plates,
//! `PANELTOP` (171×239 at `0,0`) and `PANELBTM` (171×241 at `0,239`). They are the
//! pictures `FRAMEPIC` paints the panel with, but **without** the interface
//! (button wells, portrait frame, statistics rows, minimap): the two panel
//! windows (`WINDOW_INTERFACE_PANEL_TOP`/`_BOTTOM`, `window_manager.cpp:108-109`)
//! are loaded with them when the in-game assets are prepared
//! (`ResourceManager_InitInGameAssets` → `GameManager_InitLandingSequenceMenu`,
//! `resource_manager.cpp:1179`, `menulandingsequence.cpp:60-97`), so the landing
//! point selection phase shows a blank metal panel.
//!
//! `MenuLandingSequence::OpenPanel` (`menulandingsequence.cpp:112-139`) starts the
//! match interface: it plays `IOPEN0` (`:114`), then in
//! [`PANEL_STEP_COUNT`] frames it restores the panel content captured at `Init`
//! (`image_1`/`image_2`, `:118-119`) and blits the two plates offset by
//! `i * step_size` — the top plate **up** (`uly - offset`, `:100`), the bottom
//! plate **down** (`uly + offset`, `:101`) — and waits
//! `TIMER_FPS_TO_MS(24)` = 42 ms per frame (`:107-109`). The plates therefore
//! slide apart from the middle of the panel and uncover the interface that the
//! restored snapshot holds under them. `step_size` is
//! `image_1->GetHeight() / PANEL_STEP_COUNT` (`:72`) = `239 / 12` = 19 px, so the
//! whole opening is 12 × 42 = 504 ms. After the last frame the plates are
//! dropped (`:124-138`) and the panel stays uncovered.
//!
//! `MenuLandingSequence::ClosePanel` (`:141-157`) runs the same 12 frames in
//! reverse — `(PANEL_STEP_COUNT - 1 - i) * step_size` (`:152`) — with `ICLOS0`
//! (`:148`), putting the plates back over the interface when the match ends
//! (`GameManager_GameLoopCleanup`, `game_manager.cpp:2013`). It runs only when
//! the display controls were initialized (`GameManager_DisplayControlsInitialized`,
//! `:142`), i.e. only for a match that really started.
//!
//! # The port
//!
//! The port draws `FRAMEPIC` — which already carries the interface — and blits
//! the same two plates over it at the same offsets and with the same 24 fps
//! cadence, so the revealed strip is the frame underneath and the animation is
//! 1:1. The clock is the real frame time (`dt`): `dt = 0` (QA/golden frames,
//! headless runs) never moves the animation, and an animation that was never
//! started draws nothing at all, so the static frames stay byte-identical.
//!
//! Presentation only: nothing here is part of the snapshot/CRC, and no
//! simulation state is read or written.

use max_render::layout;

/// `PANEL_STEP_COUNT` (`menulandingsequence.cpp:28`): frames per animation.
pub const PANEL_STEP_COUNT: u32 = 12;

/// `TIMER_FPS_TO_MS(24)` (`timer.h:27`, `menulandingsequence.cpp:107`): frame
/// time of one step in milliseconds — `(uint64_t)(1000/24 + 0.5)` = 42 ms.
pub const PANEL_STEP_MS: f32 = 42.0;

/// `step_size` (`menulandingsequence.cpp:72`): `image_1->GetHeight() / 12`,
/// where `image_1` is the 239 px tall top panel window — 19 px per step.
pub const PANEL_STEP_PX: i32 = layout::SIDE_PANEL_TOP_HEIGHT / PANEL_STEP_COUNT as i32;

/// Duration of a whole animation: 12 × 42 = 504 ms.
pub const PANEL_ANIMATION_MS: f32 = PANEL_STEP_COUNT as f32 * PANEL_STEP_MS;

/// Tolerance of the step boundary in milliseconds.
///
/// The clock adds the real frame time (`dt`) in `f32`, so a step boundary is hit
/// a few 1e-5 ms early or late after a dozen additions. The oracle's frames are
/// whole milliseconds (`timer_get()`), so the error is far below a millisecond and
/// does not change which step a frame shows.
const STEP_EPSILON_MS: f32 = 0.01;

/// State of the cover plates (`MenuLandingSequence` + its panel images).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelPhase {
    /// No animation ever ran: the panel shows the interface and there is nothing
    /// to close. The resting state of a frame — `dt = 0`, every static frame, a
    /// headless run — so nothing changes until a driver starts the animation.
    Rest,
    /// `OpenPanel` runs: step `0..=11`, offsets `0, 19, … 209`.
    Opening,
    /// `OpenPanel` finished: the plates are dropped, the panel shows the
    /// interface.
    Open,
    /// `ClosePanel` runs: step `0..=11`, offsets `209, 190, … 0`.
    Closing,
    /// `ClosePanel` finished: the plates are at rest over the interface
    /// (`AnimateStep(0)`, `menulandingsequence.cpp:152`).
    Covered,
}

impl Default for PanelPhase {
    fn default() -> Self {
        // A frame is uncovered until the presentation asks for the animation:
        // this is what keeps every existing 1:1 frame unchanged.
        Self::Rest
    }
}

/// The `MenuLandingSequence` animation clock and its 12-frame progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelAnimation {
    phase: PanelPhase,
    /// Time spent in the current phase in milliseconds (real `dt`).
    elapsed_ms: f32,
}

impl Default for PanelAnimation {
    fn default() -> Self {
        Self {
            phase: PanelPhase::default(),
            elapsed_ms: 0.0,
        }
    }
}

impl PanelAnimation {
    /// A frame whose panel is fully visible and was never animated.
    pub const fn new() -> Self {
        Self {
            phase: PanelPhase::Rest,
            elapsed_ms: 0.0,
        }
    }

    /// Back to the resting state (`App::reset_visual_state`: a new match).
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Current phase (tests/diagnostics).
    pub const fn phase(self) -> PanelPhase {
        self.phase
    }

    /// `MenuLandingSequence::OpenPanel`: start the opening animation.
    ///
    /// `false` — the animation is already running (a repeated trigger must not
    /// jump back to the covered frame). A close in progress is restarted from the
    /// covered frame, exactly like the oracle's `for (i = 0; …)` loop.
    pub fn open(&mut self) -> bool {
        if self.phase == PanelPhase::Opening {
            return false;
        }

        self.phase = PanelPhase::Opening;
        self.elapsed_ms = 0.0;

        true
    }

    /// `MenuLandingSequence::ClosePanel`: start the closing animation.
    ///
    /// `false` — nothing to close: the panel is not fully open (still opening, or
    /// already covered), so the caller leaves without the animation. The oracle
    /// guards the same way with `GameManager_DisplayControlsInitialized`
    /// (`menulandingsequence.cpp:142`).
    pub fn close(&mut self) -> bool {
        if self.phase != PanelPhase::Open {
            return false;
        }

        self.phase = PanelPhase::Closing;
        self.elapsed_ms = 0.0;

        true
    }

    /// Advances the clock by the real frame time; `true` when the phase ended.
    ///
    /// `dt = 0` (QA/golden/headless frames) keeps the current frame: the 1:1
    /// frames cannot drift with the animation.
    pub fn advance(&mut self, dt: f32) -> bool {
        if !dt.is_finite() || dt <= 0.0 {
            return false;
        }

        let finished = match self.phase {
            PanelPhase::Rest | PanelPhase::Open | PanelPhase::Covered => return false,
            PanelPhase::Opening | PanelPhase::Closing => {
                self.elapsed_ms += dt * 1000.0;
                self.elapsed_ms + STEP_EPSILON_MS >= PANEL_ANIMATION_MS
            }
        };

        if finished {
            self.phase = match self.phase {
                PanelPhase::Opening => PanelPhase::Open,
                _ => PanelPhase::Covered,
            };
            self.elapsed_ms = 0.0;
        }

        finished
    }

    /// The step of the 12-frame sequence the current frame shows (`0..=11`).
    ///
    /// The oracle draws step `i` at the start of its frame and holds it for
    /// `TIMER_FPS_TO_MS(24)` (`menulandingsequence.cpp:107-109`), so the visible
    /// step is `floor(elapsed / 42)`.
    pub fn step(self) -> u32 {
        let step = ((self.elapsed_ms + STEP_EPSILON_MS) / PANEL_STEP_MS) as u32;

        step.min(PANEL_STEP_COUNT - 1)
    }

    /// Offset of the plates in pixels for the current frame,
    /// `None` — the plates are not on screen.
    ///
    /// `OpenPanel` uses `i * step_size` (`menulandingsequence.cpp:121`),
    /// `ClosePanel` the reverse order `(11 - i) * step_size` (`:152`). The offset
    /// is the distance the top plate travels **up** and the bottom plate
    /// **down**.
    pub fn cover_offset(self) -> Option<i32> {
        match self.phase {
            PanelPhase::Rest | PanelPhase::Open => None,
            PanelPhase::Covered => Some(0),
            PanelPhase::Opening => Some(self.step() as i32 * PANEL_STEP_PX),
            PanelPhase::Closing => {
                Some((PANEL_STEP_COUNT - 1 - self.step()) as i32 * PANEL_STEP_PX)
            }
        }
    }
}

#[cfg(test)]
#[path = "panel_anim_tests.rs"]
mod tests;
