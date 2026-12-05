//! Unit portrait in `WINDOW_CORNER_FLIC` — an FLC animation (`GameManager_Flic`).
//!
//! Oracle (`origins/max-cpp-port/src/game_manager.cpp`):
//!
//! * `GameManager_MenuUnitSelect` → `GameManager_MenuCreateFlic(unit_type, …)`:
//!   the `WINDOW_CORNER_FLIC` 128×128 window, the animation is taken from
//!   `Unit::GetFlicsAnimation()` (tag `F_*`), the file is `*.FLC` next to `MAX.RES`;
//!   `flicsmgr_construct(…, animate = 2, load_flic_palette = 0)` — a looping
//!   animation, the window palette (not the FLC palette);
//! * **playback is stopped by default**: `GameManager_PlayFlic = false`
//!   (`game_manager.cpp:3016`, `GameManager_InitGame`) and `GameManager_AdvanceFlic`
//!   (`:7041-7057`) only advances while `PlayFlic` is set;
//! * a left click on the portrait **below its 14 px name strip** toggles the
//!   playback (`:6637-6642`); the strip itself is the `Gamemanager_FlicButton`
//!   rename button (`:4088-4092`), so a click there opens the in-place rename;
//! * `Play`/`Pause` panel buttons (`MENU_GUI_ITEM_PLAY_BUTTON`/`PAUSE_BUTTON`,
//!   `:1007-1010`, `:5700-5710`) set `PlayFlic` to `true`/`false`;
//! * `GameManager_AdvanceFlic`: the frame changes once per `TIMER_FPS_TO_MS(15)` —
//!   **15 frames per second** (the `speed` field of the FLC header is not used) and
//!   only while `settings["effects"]` is on (`:7042`);
//! * `GameManager_MenuUnitSelect(nullptr)` → `GameManager_MenuDeleteFlic` +
//!   `FillOrRestoreWindow(WINDOW_CORNER_FLIC, COLOR_BLACK)` — black background;
//! * if there is no FLC (`INVALID_ID` for 22 types), `flicsmgr_construct` draws
//!   nothing; the Rust client in this case shows a static sprite ×2
//!   (see `panels::draw_portrait`).
//!
//! # Determinism
//!
//! The frame is derived from accumulated time: `floor(elapsed * 15) % frames`.
//! In headless/QA frames are drawn with `dt = 0` ([`crate::App::local_update`]),
//! so `elapsed` does not grow and the portrait stays on frame 0 — golden frames
//! are stable. In the GUI `dt = 1/60` (`main.rs`), the animation runs at 15 FPS
//! **after the player starts it** (the default is stopped, like the original).
//!
//! Frames are decoded once on selection ([`max_assets::flic::Flic::decode_all`]),
//! so rendering does not depend on the playback history and cannot "drift"
//! from the reference.

use max_assets::flic::{Flic, FlicError, FlicFrame};
use max_core::enums::UnitType;
use max_core::unit::UnitId;
use max_core::universe::Dispatcher;

use crate::App;

/// Portrait frame rate (`GameManager_AdvanceFlic`,
/// `TIMER_FPS_TO_MS(15)`).
pub const PORTRAIT_FPS: u32 = 15;

/// Height of the portrait's name strip — the `Gamemanager_FlicButton`
/// (`game_manager.cpp:4089`: height 14). A click above it opens the rename, below
/// it toggles the animation (`:6639`).
pub const NAME_STRIP_HEIGHT: i32 = 14;

/// Animation of the selected unit's portrait: all FLC frames + the animation phase.
#[derive(Debug, Clone)]
pub struct PortraitAnim {
    unit: UnitId,
    unit_type: UnitType,
    frames: Vec<FlicFrame>,
    elapsed: f64,
}

impl PortraitAnim {
    /// Decodes all FLC frames (like `flicsmgr_construct` + `AdvanceFlic`).
    ///
    /// # Errors
    ///
    /// [`FlicError`] — corrupted frames; the caller falls back to the sprite.
    pub fn load(unit: UnitId, unit_type: UnitType, flic: &Flic) -> Result<Self, FlicError> {
        let frames = flic.decode_all()?;

        Ok(Self {
            unit,
            unit_type,
            frames,
            elapsed: 0.0,
        })
    }

    /// Selected unit the animation belongs to.
    #[inline]
    pub fn unit(&self) -> UnitId {
        self.unit
    }

    /// Unit type (owner of the `F_*` resource).
    #[inline]
    pub fn unit_type(&self) -> UnitType {
        self.unit_type
    }

    /// All decoded frames.
    #[inline]
    pub fn frames(&self) -> &[FlicFrame] {
        &self.frames
    }

    /// Number of frames (1 — static FLC).
    #[inline]
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Whether the FLC is animated (`frames > 1`, like `frame_count > 1` in C++).
    #[inline]
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Accumulated animation time, seconds.
    #[inline]
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Frame number: `floor(elapsed * 15)`, wrapped.
    ///
    /// With `elapsed == 0` (headless/QA, `dt = 0`) always 0.
    pub fn frame_index(&self) -> usize {
        if self.frames.len() <= 1 {
            return 0;
        }

        let step = f64::from(self.elapsed.max(0.0)) * f64::from(PORTRAIT_FPS);
        let index = step as usize;

        index % self.frames.len()
    }

    /// Current frame.
    pub fn frame(&self) -> &FlicFrame {
        let index = self.frame_index().min(self.frames.len().saturating_sub(1));

        &self.frames[index]
    }

    /// Advances the animation by `dt` seconds.
    ///
    /// `dt <= 0` (headless/QA) — stays in place: golden frames are deterministic.
    /// Negative and NaN values are ignored (like `dt.max(0.0)` in
    /// `update_visual_units`).
    pub fn advance(&mut self, dt: f32) {
        if !self.is_animated() || !(dt > 0.0) {
            return;
        }

        self.elapsed += f64::from(dt);
    }

    /// Resets the phase (for tests/golden: "the portrait was just selected").
    pub fn reset(&mut self) {
        self.elapsed = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Integration with App
// ---------------------------------------------------------------------------

// The portrait depends only on the selection and the assets, never on the
// transport policy, so it belongs to the dispatcher-agnostic `App<D>` surface
// (`game-universe-stage-c.md` §2): `App::update_visual_units` and `App::select_unit`
// are generic and drive it.
impl<D: Dispatcher> App<D> {
    /// Current FLC portrait animation (`None` — no selection/FLC).
    #[inline]
    pub fn portrait(&self) -> Option<&PortraitAnim> {
        self.portrait.as_ref()
    }

    /// Whether the portrait is playing — C++ `GameManager_PlayFlic`
    /// (`game_manager.cpp:202`); `false` until the player starts it.
    #[inline]
    pub fn portrait_playing(&self) -> bool {
        self.portrait_playing
    }

    /// Sets the portrait playback — C++ `GameManager_MenuClickPlayFlicButton`
    /// (`game_manager.cpp:3866-3869`) / `…PauseFlicButton` (`:3871-3874`).
    ///
    /// Starting from a stopped portrait continues from the frozen frame: C++
    /// toggles `PlayFlic` without recreating the FLC (`:3866-3874`).
    #[inline]
    pub fn set_portrait_playing(&mut self, playing: bool) {
        self.portrait_playing = playing;
    }

    /// A left click on the portrait below the name strip:
    /// `GameManager_PlayFlic = !GameManager_PlayFlic` (`game_manager.cpp:6637-6642`).
    ///
    /// Returns the new state.
    pub fn toggle_portrait_animation(&mut self) -> bool {
        self.portrait_playing = !self.portrait_playing;

        self.portrait_playing
    }

    /// Synchronizes the animation with the selection: when the unit changes it decodes its FLC
    /// (frame 0); when the selection is cleared it frees it.
    ///
    /// Called from [`App::update_portrait`] and [`App::select_unit`], so
    /// the portrait always corresponds to the selected unit (including in QA frames,
    /// which are drawn without a game frame). The playback flag is global and is
    /// **not** reset: C++ `GameManager_MenuCreateFlic` recreates the FLC at frame 0
    /// but leaves `GameManager_PlayFlic` untouched (`game_manager.cpp:6990-7021`,
    /// `:7141-7255`).
    pub fn refresh_portrait(&mut self) {
        let selected = self.selected_unit().map(|unit| (unit.id, unit.unit_type));

        match selected {
            None => self.portrait = None,
            Some((id, unit_type)) => {
                if self
                    .portrait
                    .as_ref()
                    .is_some_and(|portrait| portrait.unit() == id)
                {
                    return;
                }

                let animation = self
                    .assets
                    .as_ref()
                    .and_then(|assets| assets.flic(unit_type))
                    .and_then(|flic| PortraitAnim::load(id, unit_type, flic).ok());

                self.portrait = animation;
            }
        }
    }

    /// One step of the portrait animation: synchronization with the selection + `dt` seconds.
    ///
    /// The frame advances only while the player has started the animation
    /// (`GameManager_PlayFlic`) and `settings["effects"]` is on — the two gates of
    /// `GameManager_AdvanceFlic` (`game_manager.cpp:7042`). `dt = 0` (headless/QA)
    /// does not advance the frame either, so the portrait stays on frame 0 and the
    /// golden frames are deterministic.
    pub fn update_portrait(&mut self, dt: f32) {
        self.refresh_portrait();

        if self.portrait_playing && self.preferences.effects {
            if let Some(portrait) = self.portrait.as_mut() {
                portrait.advance(dt);
            }
        }
    }
}

#[cfg(test)]
#[path = "portrait_tests.rs"]
mod tests;
