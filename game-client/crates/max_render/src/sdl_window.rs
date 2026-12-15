//! Thin SDL3 layer: window, frame texture, events.
//!
//! The module builds only under the `sdl` feature (see `Cargo.toml`), so the
//! pure part of the crate and all its tests work without SDL3 installed.
//! There is no game logic and no drawing as such here: the layer takes a ready
//! [`RgbaBuffer`], uploads it into a streaming texture and hands it to the window.
//!
//! Why SDL3 and not SDL2: the C++ port (`origins/max-cpp-port`) and the original game
//! use SDL3, so the window and input match the reference by API. The
//! `sdl3` crate (crates.io) requires either a system SDL3 (`libsdl3-dev`, vcpkg) or
//! a build from source:
//!
//! ```text
//! # option 1 — system SDL3 (Linux: apt install libsdl3-dev; Windows: vcpkg):
//! cargo run -p max_render --features sdl --example window
//!
//! # option 2 — SDL3 is built from source (cmake required; docker/CI):
//! cargo run -p max_render --features sdl-from-source --example window
//! ```
//!
//! Running without the `sdl` feature gives a compilation error in the calling code
//! (the module simply does not exist) — this is deliberate: SDL must not leak into pure tests.
//!
//! # High DPI, fullscreen and focus (task 1.4.2)
//!
//! The window is created with `SDL_WINDOW_HIGH_PIXEL_DENSITY`, so the renderer owns
//! a real pixel drawable: at 150% Windows scaling a 640×480-point window has a
//! 960×720-pixel output. [`FrameScale`] is computed from the **pixel** output
//! ([`ScreenGeometry`]), the frame stays nearest-neighbour and letterboxed, and a
//! mouse point is mapped points → pixels → frame. That keeps the picture crisp
//! instead of letting the OS stretch a 640×480 back buffer bilinearly.
//!
//! `Alt+Enter` toggles borderless desktop fullscreen, as in the C++ oracle
//! (`Svga_ToggleFullscreen`, `input.cpp`); `--fullscreen` opens the window in it.
//! A fullscreen transition, a DPI/display-scale change, a resize and a monitor
//! move only recompute the geometry — the logical 640×480 frame is unchanged.
//!
//! Focus/minimize/occlusion change **drawing only** ([`PresentationState`]):
//! [`SdlWindow::present`] skips the upload while the window is hidden, but
//! [`SdlWindow::poll_input`] keeps returning `running = true` and no simulation,
//! pause or network state is touched (the oracle also keeps the loop alive on
//! `SDL_EVENT_WINDOW_FOCUS_LOST`; `input.cpp:277-288`).

use std::collections::HashMap;
use std::sync::Once;

use sdl3::event::WindowEvent;
use sdl3::keyboard::{Keycode, Mod};
use sdl3::mouse::{Cursor, MouseButton};
use sdl3::pixels::PixelFormat;
use sdl3::rect::Rect as SdlRect;
use sdl3::render::{Canvas, ScaleMode, Texture, TextureCreator};
use sdl3::surface::Surface;
use sdl3::video::{Window, WindowContext};
use sdl3::EventPump;

use crate::bloom::{BloomRegions, BloomSettings};
use crate::buffer::RgbaBuffer;
use crate::frame_scale::FrameScale;
use crate::gpu_adapter::{GpuAdapterClass, GpuAdapters};
#[cfg(feature = "telemetry")]
use crate::gpu_present::FrameStatsHook;
use crate::gpu_present::{GpuPresentError, GpuPresenter};
use crate::gpu_sprites::SpriteUpscale;
use crate::presentation::{PresentationState, ScreenGeometry};
use crate::render_scale::{AaMode, FilterMode, PresentationFilter, RenderScale};
use crate::window_resolution::TargetResolution;

// Presentation zones (`docs/development/profiling.md`). The macro is a
// compile-time no-op in a build without `profile-tracy`, so the call sites are
// unconditional: the default build pays nothing.
use max_core::tracy_zone;

// The `sdl_window` body is split by concern into private child modules
// (HR-2.2); their items are re-exported below, so the `crate::sdl_window::*`
// paths are unchanged.
mod input;
mod open;
mod present;
mod state;

// Re-exports of the moved items keep the crate paths unchanged.
#[cfg(test)]
pub(crate) use self::input::{
    event_timestamp_ms, is_double_click, ClickSample, DOUBLE_CLICK_RADIUS_FRAME_PX,
    DOUBLE_CLICK_TIME_MS,
};
pub use self::input::{
    is_toggle_fullscreen_shortcut, quantize_wheel_axis, window_event_is_input_neutral, WindowInput,
    WindowKey,
};
#[cfg(test)]
pub(crate) use self::open::{auto_window_scale, resolve_window_size, WindowSize};
#[cfg(test)]
pub(crate) use self::present::{
    presentation_scale_mode, scale_mode_for_filter, sdl_supports_pixel_art,
    sdl_version_has_pixel_art,
};

/// Window/frame output initialization error.
#[derive(Debug)]
pub struct WindowError {
    /// The stage at which the error occurred (`init`, `video`, `window`, …).
    pub stage: &'static str,
    /// SDL message.
    pub message: String,
}

impl WindowError {
    fn new(stage: &'static str, error: impl std::fmt::Display) -> Self {
        Self {
            stage,
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for WindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SDL3 ({}): {}", self.stage, self.message)
    }
}

impl std::error::Error for WindowError {}

/// Which backend currently owns the window (and its swapchain).
///
/// SDL allows **one** swapchain per native window: the SDL renderer used by the
/// Canvas path claims the window when it is created, and `SDL_ClaimWindowForGPUDevice`
/// then fails with `VK_ERROR_NATIVE_WINDOW_IN_USE_KHR`. The two paths are therefore
/// never alive together — switching the anti-aliasing mode drops the backend that
/// will not be used and the next frame builds the other one (`gpu-aa-design.md`).
enum WindowOutput {
    /// The historical Canvas path (`aa = Off`): renderer + its texture creator.
    Canvas(Canvas<Window>),
    /// The GPU path (`aa != Off`, or the factory-light glow on): the window is
    /// claimed by the device.
    ///
    /// The presenter is declared first so that the device (and with it the
    /// claimed window) is released **before** the window is destroyed.
    Gpu {
        presenter: GpuPresenter,
        window: Window,
    },
    /// No backend right now: only the OS window exists (between two switches, or
    /// while a texture/device is being rebuilt). The next present creates one.
    Idle(Window),
    /// The window was taken out for a backend switch; the invariant is restored
    /// before the method returns. Never observable outside this module.
    Taken,
}

/// The streaming texture the Canvas path uploads the frame into, reused while
/// the frame size stays the same.
///
/// It lives next to its [`TextureCreator`] because the `sdl3` crate is built
/// with `unsafe_textures` (`Cargo.toml`), which turns the borrowed
/// `Texture<'creator>` into an owned handle. SDL destroys the texture together
/// with its renderer, so dropping the Canvas backend is what frees it; the
/// handle is cleared at the same time so nothing refers to a destroyed texture.
struct FrameUpload {
    width: u32,
    height: u32,
    texture: Texture,
}

impl FrameUpload {
    fn matches(&self, width: u32, height: u32) -> bool {
        self.width == width && self.height == height
    }
}

/// Presentation-only bookkeeping of the `Alt+Enter` fullscreen toggle.
///
/// The SDL window changes the mode **in place**; the render scale `S`, the
/// standard window target and the logical 640×480 frame are never touched.
/// Entering fullscreen first sizes the window to the display (the oracle's
/// `Svga_ToggleFullscreen`), which also becomes the windowed rectangle SDL
/// would restore on the way back. The toggle therefore remembers the point size
/// the window had before entering and restores exactly it on leave, so both
/// directions keep the selected resolution instead of leaving a desktop-sized
/// window behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FullscreenToggle {
    fullscreen: bool,
    /// Point size to return to; `None` while windowed (and when the window
    /// manager entered fullscreen on its own — SDL's restore applies then).
    windowed_size: Option<(u32, u32)>,
}

/// A window size with both sides at least one point (SDL rejects `0`).
const fn non_zero_size(size: (u32, u32)) -> (u32, u32) {
    (
        if size.0 == 0 { 1 } else { size.0 },
        if size.1 == 0 { 1 } else { size.1 },
    )
}

impl FullscreenToggle {
    /// A windowed window with no remembered size.
    const fn new() -> Self {
        Self {
            fullscreen: false,
            windowed_size: None,
        }
    }

    /// State of a freshly rebuilt window: it keeps the mode of the window being
    /// replaced and its own requested point size as the windowed one.
    const fn for_window(fullscreen: bool, windowed_size: (u32, u32)) -> Self {
        if fullscreen {
            Self {
                fullscreen: true,
                windowed_size: Some(non_zero_size(windowed_size)),
            }
        } else {
            Self::new()
        }
    }

    /// Whether the window is in fullscreen.
    const fn is_fullscreen(self) -> bool {
        self.fullscreen
    }

    /// Enters fullscreen, remembering `windowed_size`; `false` when the state
    /// was already fullscreen (a repeated toggle must not overwrite the size).
    fn enter(&mut self, windowed_size: (u32, u32)) -> bool {
        if self.fullscreen {
            return false;
        }

        self.fullscreen = true;
        self.windowed_size = Some(non_zero_size(windowed_size));

        true
    }

    /// Leaves fullscreen and returns the point size to restore, if one was
    /// remembered.
    fn leave(&mut self) -> Option<(u32, u32)> {
        self.fullscreen = false;

        self.windowed_size.take()
    }

    /// The window manager changed the mode on its own (`EnterFullscreen`/
    /// `LeaveFullscreen`): a leave already restored the windowed rectangle, so
    /// nothing is kept.
    fn observe(&mut self, fullscreen: bool) {
        self.fullscreen = fullscreen;

        if !fullscreen {
            self.windowed_size = None;
        }
    }
}

/// SDL3 window with a streaming texture for an RGBA8 frame.
///
/// The Canvas frame textures are **created once per frame size** and reused
/// across presents ([`Self::frame_uploads`]), and a frame that is byte-identical
/// to the one already uploaded is not uploaded again ([`Self::uploaded_frame`]).
/// Creating the texture on every present and uploading the whole frame 60 times
/// a second — the behavior up to 2026-11-30 — cost the GPU engine ~1,6 ms per
/// frame at `S = 2` (10,9 % of the 3D engine); see
/// `docs/development/profiling.md`, "GPU load of the presentation".
pub struct SdlWindow {
    /// The backend that currently presents the window.
    output: WindowOutput,
    /// Texture creator of the Canvas backend; `None` while the GPU backend is in
    /// use (it borrows the renderer's context and must not outlive it).
    creator: Option<TextureCreator<WindowContext>>,
    /// The two Canvas frame textures (double buffered), reused across presents.
    /// Dropped whenever the Canvas backend is dropped: SDL owns them through the
    /// renderer, and textures of another size must not be kept around (VRAM).
    frame_uploads: [Option<FrameUpload>; 2],
    /// Index of [`Self::frame_uploads`] that holds the frame currently on screen.
    frame_slot: usize,
    /// The bytes currently in the frame texture on screen: an identical frame is
    /// not uploaded again (the D3D11 upload of one frame costs more GPU time than
    /// the clear + copy + present of the whole window, see `profiling.md`).
    uploaded_frame: Option<Vec<u8>>,
    events: EventPump,
    title: String,
    /// Resolved logical frame size (640×480 in UI mode; the wide `(W, 480)`
    /// frame in widescreen). Stable: a smaller presented buffer (a native
    /// menu inside the wide frame) must not redefine the window for later
    /// re-layouts and reopens.
    base_size: (u32, u32),
    /// Logical frame of the buffer presented in pixel-perfect mode: native
    /// 640×480 for menus, the wide frame for a session. The geometry is laid
    /// out for it; `base_size` stays the resolved content frame.
    present_size: (u32, u32),
    /// Presentation scale of the render frame (`PixelPerfect` = 640×480).
    render_scale: RenderScale,
    /// Standard window target the window was opened at (`--resolution`); `None`
    /// for the legacy `--scale`/`--hd-scale` constructors. The window is exactly
    /// [`TargetResolution::size`] points, so a manual resize or a legacy reopen
    /// leaves a size that no longer matches the target.
    resolution: Option<TargetResolution>,
    /// Window points / drawable pixels / frame layout in pixels.
    geometry: ScreenGeometry,
    /// The logical sub-frame that receives mouse coordinates, when the screen
    /// is a native 640×480 menu centered inside a wide HD render frame
    /// ([`ScreenGeometry::window_to_centered_frame`]); `None` maps to the
    /// window's own logical frame.
    input_frame: Option<(u32, u32)>,
    /// Focus/minimize/occlusion — drawing decisions only.
    presentation: PresentationState,
    /// Anti-aliasing of the presentation (effective: `Off` after a GPU fallback).
    aa: AaMode,
    /// Factory-light glow of the presentation (effective: `off` after a GPU
    /// fallback and at `S = 1`, `bloom-design.md`). Its own pass selects the GPU
    /// path even at `aa = Off`.
    bloom: BloomSettings,
    /// Per-frame classes of the glow (`bloom-design.md` §2.6): the map lights
    /// and flashes only when the map is visible without a UI overlay, the fuel
    /// bars only while one of their dialogs is open.
    bloom_regions: BloomRegions,
    /// Presentation upscale mode of the SDF sprite colour pass
    /// (`docs/graphics/pixelart-upscaling.md`), forwarded to the GPU presenter.
    sprite_upscale: SpriteUpscale,
    /// User-selected filter of the final swapchain blit
    /// (`docs/graphics/widescreen-and-filter-design.md` §F2). It only governs
    /// the `k >= 1` blit; a downscale (`k < 1`) stays linear because it is
    /// super-sampling.
    presentation_filter: PresentationFilter,
    /// Adapter class the GPU device is created on (`display.gpu_adapter`, the
    /// `Setup` dialog). SDL 3.5 selects the adapter itself and exposes only this
    /// power class; see [`crate::gpu_adapter`].
    gpu_adapter: GpuAdapterClass,
    /// Adapter probe of the last [`Self::probe_gpu_adapters`] call (cached).
    gpu_adapters: Option<GpuAdapters>,
    /// Performance-bench mode (`gpu_aa --bench`): the GPU backend presents with
    /// `PresentMode::Immediate` and waits for a fence, so a frame time is the GPU
    /// cost instead of the display refresh. Presentation only; the game never
    /// enables it.
    bench: bool,
    /// Frame-stats observation hook (Ar10/R8), forwarded to the GPU presenter
    /// whenever its device is (re)created; `None` in every default run.
    #[cfg(feature = "telemetry")]
    frame_stats_hook: Option<FrameStatsHook>,
    /// The window is in (borderless desktop) fullscreen; the point size to
    /// restore when it leaves fullscreen is kept next to the flag
    /// ([`FullscreenToggle`], `Alt+Enter`).
    fullscreen: FullscreenToggle,
    /// Display scale reported by SDL at the last layout refresh.
    display_scale: f32,
    /// Refresh rate of the display at creation (Hz; diagnostics only).
    display_refresh_rate: f32,
    /// Sub-notch part of the wheel delta (`mouse_wheel_remainder_y`, `mouse.c:47`).
    wheel_remainder: f32,
    /// Last left press of the double-click detector: the event timestamp in
    /// milliseconds and the frame point. `SDL_MouseButtonEvent.clicks` is the
    /// primary signal; this sample is the 500 ms fallback
    /// (`sdl_window::is_double_click`).
    last_click: Option<input::ClickSample>,
    /// A layout or visibility change asks for one extra frame.
    /// Cursor cache: (key `CursorId | frame << 8 | bar << 16`, scale in 1/100)
    /// → SDL cursor.
    cursors: HashMap<(u32, u32), Cursor>,
    /// Which key is currently installed (the SDL cursor lives in this cache).
    active_cursor: Option<(u32, u32)>,
    /// The SDL context is kept last: Rust fields are dropped in declaration
    /// order, so the window/cursors are destroyed **before** `SDL_Quit`.
    _sdl: sdl3::Sdl,
}

#[cfg(test)]
#[path = "sdl_window_tests.rs"]
mod tests;
