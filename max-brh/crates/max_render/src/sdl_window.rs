//! Thin SDL3 layer: window, frame texture, events.
//!
//! The module builds only under the `sdl` feature (see `Cargo.toml`), so the
//! pure part of the crate and all its tests work without SDL3 installed.
//! There is no game logic and no drawing as such here: the layer takes a ready
//! [`RgbaBuffer`], uploads it into a streaming texture and hands it to the window.
//!
//! Why SDL3 and not SDL2: the C++ port (`max-cpp-port`) and the original game
//! use SDL3, so the window and input match the reference by API. The
//! `sdl3` crate (crates.io) requires either a system SDL3 (`libsdl3-dev`, vcpkg) or
//! a build from source:
//!
//! ```text
//! # option 1 РІР‚вЂќ system SDL3 (Linux: apt install libsdl3-dev; Windows: vcpkg):
//! cargo run -p max_render --features sdl --example window
//!
//! # option 2 РІР‚вЂќ SDL3 is built from source (cmake required; docker/CI):
//! cargo run -p max_render --features sdl-from-source --example window
//! ```
//!
//! Running without the `sdl` feature gives a compilation error in the calling code
//! (the module simply does not exist) РІР‚вЂќ this is deliberate: SDL must not leak into pure tests.
//!
//! # High DPI, fullscreen and focus (task 1.4.2)
//!
//! The window is created with `SDL_WINDOW_HIGH_PIXEL_DENSITY`, so the renderer owns
//! a real pixel drawable: at 150% Windows scaling a 640Р“вЂ”480-point window has a
//! 960Р“вЂ”720-pixel output. [`FrameScale`] is computed from the **pixel** output
//! ([`ScreenGeometry`]), the frame stays nearest-neighbour and letterboxed, and a
//! mouse point is mapped points РІвЂ вЂ™ pixels РІвЂ вЂ™ frame. That keeps the picture crisp
//! instead of letting the OS stretch a 640Р“вЂ”480 back buffer bilinearly.
//!
//! `Alt+Enter` toggles borderless desktop fullscreen, as in the C++ oracle
//! (`Svga_ToggleFullscreen`, `input.cpp`); `--fullscreen` opens the window in it.
//! A fullscreen transition, a DPI/display-scale change, a resize and a monitor
//! move only recompute the geometry РІР‚вЂќ the logical 640Р“вЂ”480 frame is unchanged.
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
use crate::gpu_present::{GpuPresentError, GpuPresenter};
use crate::presentation::{PresentationState, ScreenGeometry};
use crate::render_scale::{AaMode, FilterMode, RenderScale};
use crate::window_resolution::TargetResolution;

// Presentation zones (`max-brh-docs/development/profiling.md`). The macro is a
// compile-time no-op in a build without `profile-tracy`, so the call sites are
// unconditional: the default build pays nothing.
use max_core::tracy_zone;

/// A window key in UI terms: `max_app` does not depend on SDL types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKey {
    /// Esc.
    Escape,
    /// Enter / KpEnter.
    Enter,
    /// Tab.
    Tab,
    /// Backspace.
    Backspace,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// F1 (`GNW_KB_KEY_F1`): focus the last spotted enemy.
    F1,
    /// Printable ASCII character (SDL reports the base layout: `a`, `0`, `.`).
    ///
    /// The numpad `+`/`-` also land here: the oracle's `GNW_KB_KEY_KP_PLUS`/
    /// `GNW_KB_KEY_KP_MINUS` are the ASCII codes `43`/`45` of the printable
    /// `+`/`-` (`input.cpp:185-200`), and the game zooms on both spellings.
    Char(char),
    /// Printable ASCII character with Alt held (`Alt+P` РІР‚вЂќ pause in the game).
    Alt(char),
    /// Any other key (modifiers, F-keys, РІР‚В¦).
    Other,
}

/// Window event suitable for a UI loop without leaking SDL types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowInput {
    /// Key press (auto-repeat filtered out).
    Key(WindowKey),
    /// Mouse movement in window pixels.
    MouseMove {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Left mouse button press.
    MouseClick {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Left mouse button release (ends the pressed picture, `GNW` `MOUSE_RELEASE`).
    MouseRelease {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Right mouse button press (move order/cancel in the game).
    MouseRightClick {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Vertical mouse wheel in whole notches (positive = wheel up).
    ///
    /// The SDL float delta is quantized with a remainder, exactly as the oracle
    /// does (`mouse_quantize_wheel_axis`, `max-cpp-port/src/mouse.c:302`), so
    /// high-resolution wheels accumulate into notches instead of losing sub-notch
    /// deltas.
    MouseWheel {
        /// Wheel notches since the previous event (`y` axis).
        notches: i32,
    },
}

/// Translates an SDL key with modifiers: `Alt+<printable>` РІвЂ вЂ™ [`WindowKey::Alt`]
/// (C++ `GNW_KB_KEY_LALT_P`).
fn window_key_mod(code: Keycode, modifiers: Mod) -> WindowKey {
    let alt = modifiers.intersects(Mod::LALTMOD | Mod::RALTMOD);

    if alt {
        if let raw @ 0x20..=0x7E = code as u32 {
            return WindowKey::Alt(char::from_u32(raw).unwrap_or('?'));
        }
    }

    match code {
        Keycode::Escape => WindowKey::Escape,
        Keycode::Return | Keycode::Return2 | Keycode::KpEnter => WindowKey::Enter,
        Keycode::Tab | Keycode::KpTab => WindowKey::Tab,
        Keycode::Backspace | Keycode::KpBackspace => WindowKey::Backspace,
        Keycode::Up => WindowKey::Up,
        Keycode::Down => WindowKey::Down,
        Keycode::Left => WindowKey::Left,
        Keycode::Right => WindowKey::Right,
        Keycode::PageUp => WindowKey::PageUp,
        Keycode::PageDown => WindowKey::PageDown,
        Keycode::F1 => WindowKey::F1,
        // Numpad `+`/`-` — `GNW_KB_KEY_KP_PLUS`/`GNW_KB_KEY_KP_MINUS`
        // (`input.cpp:199-200`). The oracle's codes for the pair are the ASCII
        // characters (`43` = `+`, `45` = `-`): the printable `+`/`-` keys arrive
        // through `SDL_EVENT_TEXT_INPUT` (`input.cpp:260-272`, `:185-186`) and get
        // the same codes, so both spellings are one key for the game switch
        // (`GameManager_ProcessInput` zooms on them, `game_manager.cpp:5489-5500`).
        // Mapped like `KpEnter` above — onto the shared printable key.
        Keycode::KpPlus => WindowKey::Char('+'),
        Keycode::KpMinus => WindowKey::Char('-'),
        _ => {
            // The basic SDL3 ASCII codes match ASCII (`A = 97`, `_0 = 48`).
            match code as u32 {
                raw @ 0x20..=0x7E => WindowKey::Char(char::from_u32(raw).unwrap_or('?')),
                _ => WindowKey::Other,
            }
        }
    }
}

/// `mouse_quantize_wheel_axis` (`max-cpp-port/src/mouse.c:302`) — keeps the
/// sub-notch part of a wheel delta across events and returns whole notches.
///
/// SDL reports wheel deltas as floats; the oracle accumulates them and truncates
/// toward zero, so a high-resolution wheel produces notches at the right rate
/// instead of losing every sub-notch delta.
pub fn quantize_wheel_axis(delta: f32, remainder: &mut f32) -> i32 {
    *remainder += delta;
    let notches = remainder.trunc() as i32;
    *remainder -= notches as f32;

    notches
}

/// `Alt+Enter` / `Alt+KpEnter` РІР‚вЂќ the fullscreen shortcut of the C++ oracle
/// (`input.cpp:307-310` РІвЂ вЂ™ `Svga_ToggleFullscreen`).
///
/// Handled in [`SdlWindow::poll_input`] as a presentation action: it is not
/// forwarded to the UI as a key, so a menu cannot interpret it as `Enter`.
pub fn is_toggle_fullscreen_shortcut(code: Keycode, modifiers: Mod) -> bool {
    let alt = modifiers.intersects(Mod::LALTMOD | Mod::RALTMOD);

    alt && matches!(code, Keycode::Return | Keycode::Return2 | Keycode::KpEnter)
}

/// Window/frame output initialization error.
#[derive(Debug)]
pub struct WindowError {
    /// The stage at which the error occurred (`init`, `video`, `window`, РІР‚В¦).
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

/// SDL3 window with a streaming texture for an RGBA8 frame.
///
/// The Canvas frame textures are **created once per frame size** and reused
/// across presents ([`Self::frame_uploads`]), and a frame that is byte-identical
/// to the one already uploaded is not uploaded again ([`Self::uploaded_frame`]).
/// Creating the texture on every present and uploading the whole frame 60 times
/// a second — the behavior up to 2026-11-30 — cost the GPU engine ~1,6 ms per
/// frame at `S = 2` (10,9 % of the 3D engine); see
/// `max-brh-docs/development/profiling.md`, "GPU load of the presentation".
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
    /// Logical frame size (640Р“вЂ”480 in UI mode).
    base_size: (u32, u32),
    /// Presentation scale of the render frame (`PixelPerfect` = 640×480).
    render_scale: RenderScale,
    /// Standard window target the window was opened at (`--resolution`); `None`
    /// for the legacy `--scale`/`--hd-scale` constructors. The window is exactly
    /// [`TargetResolution::size`] points, so a manual resize or a legacy reopen
    /// leaves a size that no longer matches the target.
    resolution: Option<TargetResolution>,
    /// Window points / drawable pixels / frame layout in pixels.
    geometry: ScreenGeometry,
    /// Focus/minimize/occlusion РІР‚вЂќ drawing decisions only.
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
    /// A layout or visibility change asks for one extra frame.
    /// Cursor cache: key (`CursorId | frame << 8`) РІвЂ вЂ™ SDL cursor.
    cursors: HashMap<u32, Cursor>,
    /// Which key is currently installed (the SDL cursor lives in this cache).
    active_cursor: Option<u32>,
    /// The SDL context is kept last: Rust fields are dropped in declaration
    /// order, so the window/cursors are destroyed **before** `SDL_Quit`.
    _sdl: sdl3::Sdl,
}

/// Usable desktop bounds in points, if the primary display reports them.
fn usable_bounds(video: &sdl3::VideoSubsystem) -> Option<(u32, u32)> {
    video
        .get_primary_display()
        .ok()
        .and_then(|display| display.get_usable_bounds().ok())
        .map(|rect| (rect.width(), rect.height()))
}

/// Integer window scale that fits a `render_w × render_h` frame into `bounds`.
///
/// Without usable bounds the conservative `1` is returned (the window is at least
/// as large as the render frame); the automatic choice stays in `1..=4`, while an
/// explicit window scale is clamped to [`crate::frame_scale::MAX_SCALE`].
fn auto_window_scale(bounds: Option<(u32, u32)>, render_width: u32, render_height: u32) -> u32 {
    let auto = bounds
        .map(|(width, height)| (width / render_width).min(height / render_height))
        .unwrap_or(1);

    auto.clamp(1, 4)
}

/// Point size of the window for a [`WindowSize`] request.
///
/// `Scale` is the historical rule (`frame · S · scale` points, `None` fits the
/// desktop); `Exact` is the standard target — the window is exactly the target
/// size and never multiplied again.
fn resolve_window_size(
    bounds: Option<(u32, u32)>,
    width: u32,
    height: u32,
    render_scale: RenderScale,
    size: WindowSize,
) -> (u32, u32) {
    match size {
        WindowSize::Scale(scale) => {
            let factor = render_scale.scale().max(1);
            let render_width = width.saturating_mul(factor);
            let render_height = height.saturating_mul(factor);
            let scale = match scale {
                Some(scale) => scale.clamp(1, crate::frame_scale::MAX_SCALE),
                None => auto_window_scale(bounds, render_width, render_height),
            };

            crate::presentation::window_points_for(width, height, render_scale, scale)
        }
        WindowSize::Exact(width, height) => (width.max(1), height.max(1)),
    }
}

/// How a window size is chosen by [`SdlWindow::open`]/[`SdlWindow::reopen`].
#[derive(Debug, Clone, Copy)]
enum WindowSize {
    /// The logical frame times the render scale times an integer window scale
    /// (the historical `--scale` rule; `None` fits the desktop).
    Scale(Option<u32>),
    /// The exact point size of a standard window target (`--resolution`).
    Exact(u32, u32),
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

/// Whether a linked SDL version understands `SDL_SCALEMODE_PIXELART`.
///
/// The scale mode exists since SDL 3.4 (`SDL_surface.h`), and `sdl3-sys` 0.7.3
/// binds it unconditionally — the *compile-time* constant proves nothing about
/// the library the process actually links (system SDL3 or vcpkg can be older).
/// The check is pure, so the boundary is unit-tested; `SDL_GetVersion` is safe
/// before `SDL_Init`, so no window is needed to evaluate it.
fn sdl_version_has_pixel_art(version: (u8, u8)) -> bool {
    version >= (3, 4)
}

/// The linked SDL library supports the pixel-art scale mode.
fn sdl_supports_pixel_art() -> bool {
    let version = sdl3::version::version();

    sdl_version_has_pixel_art((version.major, version.minor))
}

/// Maps the presentation filter to SDL's texture scale mode.
///
/// Guardrail 5 of the remaster plan: one filter for the whole frame, never per
/// asset. [`FilterMode::Linear`] is the downscale (`k < 1`) super-sampling
/// filter, never an upscale one. Pure on purpose (the version guard is a
/// parameter), so the mapping is unit-tested without SDL.
fn scale_mode_for_filter(filter: FilterMode, pixel_art: bool) -> ScaleMode {
    match filter {
        FilterMode::Nearest => ScaleMode::Nearest,
        FilterMode::PixelArt if pixel_art => ScaleMode::PixelArt,
        // SDL < 3.4: the enum value would be rejected by SDL, so the frame keeps
        // the historical nearest filter instead of failing.
        FilterMode::PixelArt => ScaleMode::Nearest,
        FilterMode::Linear => ScaleMode::Linear,
    }
}

/// `ScaleMode` of the final frame upload, with the SDL < 3.4 fallback.
///
/// PixelPerfect maps to `Nearest` (the byte-for-byte 1:1 path), HD to
/// `PixelArt` (owner decision of 2026-11-28, `scaling-quality.md`) and a
/// downscaled render frame (`k < 1`) to `Linear` (owner decision of 2026-11-30:
/// a reduced super-sampled frame must be filtered, not point-sampled). The
/// fallback is logged **once**: a silently ignored filter is a visual
/// regression nobody would trace back to the linked library.
fn presentation_scale_mode(filter: FilterMode) -> ScaleMode {
    let pixel_art = sdl_supports_pixel_art();

    if matches!(filter, FilterMode::PixelArt) && !pixel_art {
        static FALLBACK_LOGGED: Once = Once::new();

        FALLBACK_LOGGED.call_once(|| {
            eprintln!(
                "SDL: фильтр PixelArt требует SDL >= 3.4 (линкуется {}), кадр выводится Nearest",
                sdl3::version::version()
            );
        });
    }

    scale_mode_for_filter(filter, pixel_art)
}

impl SdlWindow {
    /// Creates a `width Р“вЂ” height` window with the title `title`.
    pub fn new(title: &str, width: u32, height: u32) -> Result<Self, WindowError> {
        Self::new_scaled(title, width, height, Some(1))
    }

    /// Creates a `width*scale Р“вЂ” height*scale` window (points); `scale = None` РІР‚вЂќ
    /// pick an integer scale for the desktop (the default, item F).
    ///
    /// The window requests `SDL_WINDOW_HIGH_PIXEL_DENSITY`: the drawable is the
    /// real pixel buffer (at 150% DPI a 640Р“вЂ”480-point window has 960Р“вЂ”720 pixels),
    /// and [`Self::present`] lays the frame out in those pixels with the
    /// fractional fit of [`ScreenGeometry`]. The window is resizable.
    pub fn new_scaled(
        title: &str,
        width: u32,
        height: u32,
        scale: Option<u32>,
    ) -> Result<Self, WindowError> {
        Self::new_with_render_scale(title, width, height, RenderScale::PixelPerfect, scale)
    }

    /// Creates a window for the logical `width × height` frame presented at
    /// `render_scale` (`max-brh-docs/development/remaster-hd.md` §R7).
    ///
    /// `width`/`height` are the **logical** frame size (640×480 in the client),
    /// never the render frame: the window opens at the render frame —
    /// [`crate::presentation::window_points_for`] gives `width·S × height·S`
    /// points — times the optional window `scale`, so the logical frame keeps its
    /// coordinates and [`Self::window_to_frame`] divides by `S` exactly once.
    /// `scale = None` picks an integer scale for the desktop.
    ///
    /// This is the constructor that knows the presentation scale. Feeding it a
    /// size that is already `×S` makes the geometry multiply it again
    /// (`640·S² × 480·S²`), which crops the interface to its centre in the window
    /// and shifts every click; [`Self::present`] guards the buffer against
    /// [`Self::render_frame_size`] in debug builds.
    pub fn new_with_render_scale(
        title: &str,
        width: u32,
        height: u32,
        render_scale: RenderScale,
        scale: Option<u32>,
    ) -> Result<Self, WindowError> {
        Self::open(
            title,
            width,
            height,
            render_scale,
            WindowSize::Scale(scale),
            None,
        )
    }

    /// Creates a window **exactly** `resolution` points wide/high, presenting the
    /// logical `width × height` frame at `resolution.render_scale()`.
    ///
    /// This is the standard-resolution constructor of
    /// `window-resolutions.md`: the window size is the target itself, never the
    /// render frame times a window scale. `800×600` opens an 800×600-point window
    /// with an `S = 1` render frame fitted at `k = 1.25`; `1920×1080` opens a
    /// 1920×1080-point window with the `S = 2` frame (1280×960) fitted at
    /// `k = 9/8`, leaving 240 px side bars. A window smaller than the render
    /// frame is reduced by the same uniform fit (`k < 1`), never cropped.
    pub fn new_with_resolution(
        title: &str,
        width: u32,
        height: u32,
        resolution: TargetResolution,
    ) -> Result<Self, WindowError> {
        Self::open(
            title,
            width,
            height,
            resolution.render_scale(),
            WindowSize::Exact(resolution.width(), resolution.height()),
            Some(resolution),
        )
    }

    /// The shared constructor of the legacy and the standard-resolution paths.
    fn open(
        title: &str,
        width: u32,
        height: u32,
        render_scale: RenderScale,
        size: WindowSize,
        resolution: Option<TargetResolution>,
    ) -> Result<Self, WindowError> {
        let width = width.max(1);
        let height = height.max(1);
        let sdl = sdl3::init().map_err(|error| WindowError::new("init", error))?;
        let video = sdl
            .video()
            .map_err(|error| WindowError::new("video", error))?;
        let (window_width, window_height) =
            resolve_window_size(usable_bounds(&video), width, height, render_scale, size);
        let window = video
            .window(title, window_width, window_height)
            .resizable()
            .high_pixel_density()
            .position_centered()
            .build()
            .map_err(|error| WindowError::new("window", error))?;
        let canvas: Canvas<Window> = window.into_canvas();
        let creator = canvas.texture_creator();
        let events = sdl
            .event_pump()
            .map_err(|error| WindowError::new("event_pump", error))?;
        let window_points = canvas.window().size();
        let output_pixels = canvas
            .output_size()
            .unwrap_or_else(|_| canvas.window().size_in_pixels());
        let display_scale = canvas.window().display_scale();
        let display_refresh_rate = canvas
            .window()
            .get_display()
            .ok()
            .and_then(|display| display.get_mode().ok())
            .map(|mode| mode.refresh_rate)
            .unwrap_or(0.0);

        Ok(Self {
            output: WindowOutput::Canvas(canvas),
            creator: Some(creator),
            frame_uploads: [None, None],
            frame_slot: 0,
            uploaded_frame: None,
            events,
            title: title.to_owned(),
            base_size: (width, height),
            render_scale,
            resolution,
            geometry: ScreenGeometry::fit_with_render_scale(
                window_points,
                output_pixels,
                width,
                height,
                render_scale,
            ),
            presentation: PresentationState::new(),
            aa: AaMode::Off,
            bloom: BloomSettings::off(),
            bloom_regions: BloomRegions::default(),
            gpu_adapter: GpuAdapterClass::default(),
            gpu_adapters: None,
            bench: false,
            fullscreen: FullscreenToggle::new(),
            display_scale,
            display_refresh_rate,
            wheel_remainder: 0.0,
            cursors: HashMap::new(),
            active_cursor: None,
            _sdl: sdl,
        })
    }

    /// The OS window, whichever backend currently owns it.
    fn window(&self) -> &Window {
        match &self.output {
            WindowOutput::Canvas(canvas) => canvas.window(),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// The OS window, mutably.
    fn window_mut(&mut self) -> &mut Window {
        match &mut self.output {
            WindowOutput::Canvas(canvas) => canvas.window_mut(),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// Drawable size in pixels (`SDL_GetRenderOutputSize`, or the window itself
    /// while the Canvas backend is not built).
    fn drawable_size(&self) -> (u32, u32) {
        match &self.output {
            WindowOutput::Canvas(canvas) => canvas
                .output_size()
                .unwrap_or_else(|_| canvas.window().size_in_pixels()),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => {
                window.size_in_pixels()
            }
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// Takes the OS window out, releasing whichever backend owned it.
    ///
    /// The renderer (Canvas) or the GPU device is dropped **before** the window
    /// changes hands: both hold a swapchain for it, and SDL allows one swapchain
    /// per window.
    fn take_window(&mut self) -> Window {
        let output = std::mem::replace(&mut self.output, WindowOutput::Taken);

        // The frame textures belong to the renderer that is about to die: SDL
        // destroys them with the renderer, so the handles must not outlive it.
        self.frame_uploads = [None, None];
        self.frame_slot = 0;
        self.uploaded_frame = None;

        // The texture creator shares the renderer's context: it must go first or
        // the renderer survives `into_window`.
        self.creator = None;

        match output {
            WindowOutput::Canvas(canvas) => canvas.into_window(),
            WindowOutput::Gpu { presenter, window } => {
                drop(presenter);

                window
            }
            WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out twice"),
        }
    }

    /// Builds the Canvas backend (`aa = Off`) if it is not the current one.
    fn ensure_canvas(&mut self) -> Result<(), WindowError> {
        if matches!(self.output, WindowOutput::Canvas(_)) {
            return Ok(());
        }

        let window = self.take_window();
        let canvas: Canvas<Window> = window.into_canvas();
        self.creator = Some(canvas.texture_creator());
        self.output = WindowOutput::Canvas(canvas);

        Ok(())
    }

    /// Drops the current backend, keeping the OS window (mode switch).
    fn release_backend(&mut self) {
        if matches!(self.output, WindowOutput::Idle(_)) {
            return;
        }

        let window = self.take_window();
        self.output = WindowOutput::Idle(window);
    }

    /// Re-opens the window at another render scale **in place**.
    ///
    /// Presentation only: the logical [`Self::base_size`] frame, the SDL context and
    /// the single [`EventPump`] are kept; the OS window is rebuilt at the render
    /// frame of `render_scale` — [`crate::presentation::window_points_for`] gives
    /// `width·S·scale` points, the same rule as [`Self::new_with_render_scale`] —
    /// and the geometry, the letterbox and the mouse transform follow.
    ///
    /// SDL3 allows only **one** `EventPump` alive at a time, so a second
    /// [`SdlWindow`] cannot be constructed next to a live one: rebuilding the
    /// presentation through the constructor failed with "an `EventPump` instance is
    /// already alive" and the resolution chosen in the window menu silently did
    /// nothing. This method is the supported way to change the presentation scale
    /// of a running window.
    ///
    /// The new window is created first and swapped in, so a failure leaves the
    /// current window, its render scale and its buffers untouched.
    pub fn reopen_with_render_scale(
        &mut self,
        render_scale: RenderScale,
        scale: Option<u32>,
    ) -> Result<(), WindowError> {
        // The same request on a legacy window is a no-op; on a standard target
        // the legacy rule names another size, so the window is rebuilt even at
        // the same `S`.
        if render_scale == self.render_scale && self.resolution.is_none() {
            return Ok(());
        }

        self.reopen(render_scale, WindowSize::Scale(scale), None)
    }

    /// Re-opens the window at a standard `resolution` target **in place**.
    ///
    /// Presentation only (the `Setup` dialog's `Resolution` cell): the window is
    /// rebuilt at exactly [`TargetResolution::size`] points with the render
    /// frame of [`TargetResolution::render_scale`], and the geometry, the
    /// letterbox and the mouse transform follow. A failure leaves the running
    /// window untouched. See [`Self::new_with_resolution`] for the layout.
    pub fn reopen_with_resolution(
        &mut self,
        resolution: TargetResolution,
    ) -> Result<(), WindowError> {
        if self.resolution == Some(resolution) && self.size() == resolution.size() {
            return Ok(());
        }

        self.reopen(
            resolution.render_scale(),
            WindowSize::Exact(resolution.width(), resolution.height()),
            Some(resolution),
        )
    }

    /// Shared rebuild of the OS window for the legacy and target paths.
    fn reopen(
        &mut self,
        render_scale: RenderScale,
        size: WindowSize,
        resolution: Option<TargetResolution>,
    ) -> Result<(), WindowError> {
        let (width, height) = self.base_size;
        let video = self
            ._sdl
            .video()
            .map_err(|error| WindowError::new("video", error))?;
        let (window_width, window_height) =
            resolve_window_size(usable_bounds(&video), width, height, render_scale, size);
        let was_fullscreen = self.fullscreen.is_fullscreen();
        let mut window = video
            .window(&self.title, window_width, window_height)
            .resizable()
            .high_pixel_density()
            .position_centered()
            .build()
            .map_err(|error| WindowError::new("window", error))?;

        if was_fullscreen {
            // `Svga_ToggleFullscreen` sizes the window to the display first; the
            // fresh window starts in the windowed state.
            if let Some(bounds) = window
                .get_display()
                .ok()
                .and_then(|display| display.get_bounds().ok())
            {
                window
                    .set_size(bounds.width(), bounds.height())
                    .map_err(|error| WindowError::new("fullscreen_size", error))?;
            }

            window
                .set_fullscreen(true)
                .map_err(|error| WindowError::new("fullscreen", error))?;
        }

        let display_scale = window.display_scale();
        let display_refresh_rate = window
            .get_display()
            .ok()
            .and_then(|display| display.get_mode().ok())
            .map(|mode| mode.refresh_rate)
            .unwrap_or(0.0);

        // The old window and its backend are destroyed only here: the new one is
        // already built, so every failure above keeps the running presentation
        // unchanged. The new window starts without a backend — the next present
        // builds the Canvas or the GPU device for it (`aa` is kept).
        let _ = self.take_window();
        self.output = WindowOutput::Idle(window);
        self.render_scale = render_scale;
        self.resolution = resolution;
        // The rebuilt window starts windowed at the requested size; when it was
        // fullscreen, that size is the one to restore on the next leave.
        self.fullscreen =
            FullscreenToggle::for_window(was_fullscreen, (window_width, window_height));
        self.display_scale = display_scale;
        self.display_refresh_rate = display_refresh_rate;
        // SDL cursors belong to the replaced window: the next frame installs the
        // cursor of the current screen again.
        self.active_cursor = None;
        self.refresh_layout();

        Ok(())
    }

    /// Window size in screen coordinates (points): what SDL mouse events carry.
    pub fn size(&self) -> (u32, u32) {
        self.window().size()
    }

    /// Drawable size in pixels (`SDL_GetRenderOutputSize`).
    pub fn output_size(&self) -> (u32, u32) {
        self.drawable_size()
    }

    /// Logical frame size.
    pub fn base_size(&self) -> (u32, u32) {
        self.base_size
    }

    /// Presentation scale of the render frame (`max-brh-docs/development/remaster-hd.md` §2.2).
    pub fn render_scale(&self) -> RenderScale {
        self.render_scale
    }

    /// Standard window target the window was opened at, if any
    /// (`--resolution`/`reopen_with_resolution`).
    ///
    /// `None` means the window came from the legacy `--scale`/`--hd-scale` rule
    /// (or `set_render_scale`/a manual resize); its point size then simply no
    /// longer corresponds to a shipped target.
    pub fn resolution(&self) -> Option<TargetResolution> {
        self.resolution
    }

    /// Render frame size in pixels (`640·S × 480·S`).
    pub fn render_frame_size(&self) -> (u32, u32) {
        self.geometry.render_frame_size()
    }

    /// Switches between the pixel-perfect (`S = 1`) and HD (`S = 2/4`) presentation.
    ///
    /// Presentation only: the window layout is recomputed, the logical 640×480
    /// frame, the camera and the simulation are untouched. In HD mode the caller
    /// hands [`Self::present`] a render frame of [`Self::render_frame_size`] and
    /// the frame is uploaded with the `PixelArt` filter (SDL >= 3.4, else
    /// nearest — see `presentation_scale_mode`); `PixelPerfect` keeps nearest
    /// neighbour and the historical 640×480 frame.
    /// [`Self::new_with_render_scale`] opens the window for a presentation scale
    /// once; this switch keeps the window as it is, and the render frame is laid
    /// out in it by the uniform fractional fit. A scale whose frame is larger
    /// than the drawable is **downscaled** (`k < 1`, shown whole and centred,
    /// filtered linearly) — the adaptive presentation uses this to follow a
    /// resize or a fullscreen transition without recreating the window.
    pub fn set_render_scale(&mut self, render_scale: RenderScale) {
        if self.render_scale == render_scale {
            return;
        }

        self.render_scale = render_scale;
        // The window is no longer the exact point size of a standard target:
        // the layout is re-fitted in place.
        self.resolution = None;
        self.refresh_layout();
    }

    /// Current integer frame scale (in drawable pixels).
    pub fn frame_scale(&self) -> FrameScale {
        self.geometry.frame_scale()
    }

    /// Anti-aliasing of the presentation, as actually applied.
    ///
    /// This is the requested mode until a GPU failure downgrades it: a missing
    /// device, an unclaimable window or a rejected shader turns the mode into
    /// [`AaMode::Off`] (one log line), so the caller/menu reports what the
    /// window really does instead of what was asked for.
    pub fn aa(&self) -> AaMode {
        self.aa
    }

    /// Requests the anti-aliasing mode of the presentation
    /// (`max-brh-docs/development/gpu-aa-design.md`).
    ///
    /// Presentation only: the frame, the simulation and the snapshot/CRC are
    /// untouched. [`AaMode::Off`] drops the GPU device when the glow is off too
    /// (the frame goes through the Canvas path and stays byte-for-byte); any
    /// active mode creates the device lazily on the next [`Self::present`].
    /// With the glow on, `Off` only skips the AA passes: the GPU path stays, the
    /// composite is what reaches the window (`bloom-design.md` §3.1).
    ///
    /// [`AaMode::Smaa`] is accepted and currently presented as FXAA (phase 2 of
    /// the plan): the mode is kept as requested, so the log and the menu name
    /// what the owner picked, while [`Self::aa`] reports the pass in use.
    pub fn set_aa(&mut self, aa: AaMode) {
        if aa == self.aa {
            return;
        }

        let canvas_before = !self.bloom().forces_gpu_path(self.aa);
        self.aa = aa;
        let canvas_after = !self.bloom().forces_gpu_path(self.aa);

        // SDL keeps one swapchain per window: the backend of the other mode is
        // released now, and the next frame builds the one this mode needs. `Off`
        // is the Canvas path (its renderer is rebuilt on the next present), any
        // other mode is the GPU path — and so is the glow on its own.
        if canvas_before != canvas_after {
            self.release_backend();
        }
    }

    /// The adapter class the GPU device is created on (`display.gpu_adapter`).
    ///
    /// SDL 3.5 selects the Vulkan adapter itself and exposes only its power
    /// class; [`Self::probe_gpu_adapters`] names the adapter behind each class.
    pub fn gpu_adapter(&self) -> GpuAdapterClass {
        self.gpu_adapter
    }

    /// The factory-light glow of the presentation, as actually applied.
    ///
    /// `S = 1` forces it off (the pixel-perfect frame stays byte-for-byte) and a
    /// GPU failure downgrades it to `off` together with the anti-aliasing mode;
    /// the `Setup` dialog reports what the window really runs.
    pub fn bloom(&self) -> BloomSettings {
        self.bloom.for_scale(self.render_scale)
    }

    /// Requests the factory-light glow of the presentation
    /// (`max-brh-docs/development/bloom-design.md`).
    ///
    /// Presentation only: the frame bytes, the simulation and the
    /// snapshot/CRC are untouched. The glow is an **output-layer** pass like the
    /// anti-aliasing mode, so it selects the GPU backend on its own: `aa = Off`
    /// plus `bloom = on` is a legal pair, while the Canvas path stays the
    /// byte-for-byte path of `aa = Off` **and** `bloom = off`. Switching the
    /// backend in either direction releases the old one now, and the next
    /// [`Self::present`] builds the one the settings need.
    pub fn set_bloom(&mut self, bloom: BloomSettings) {
        if bloom == self.bloom {
            return;
        }

        let canvas_before = !self.bloom().forces_gpu_path(self.aa);
        self.bloom = bloom;
        let canvas_after = !self.bloom().forces_gpu_path(self.aa);

        // Only a change of the *backend* drops the swapchain: a glow setting on
        // an already-GPU path (another intensity, another radius) is applied by
        // the next frame without recreating the device.
        if canvas_before != canvas_after {
            self.release_backend();
        }
    }

    /// Requests another per-frame class gate of the glow mask
    /// (`bloom-design.md` §2.6).
    ///
    /// Presentation only: the app turns the map classes off while a UI overlay
    /// is drawn over the map and the fuel class on only while a fuel-bar dialog
    /// is open. A running GPU presenter reads the new value on the next frame;
    /// no device is recreated.
    pub fn set_bloom_regions(&mut self, regions: BloomRegions) {
        if regions == self.bloom_regions {
            return;
        }

        self.bloom_regions = regions;

        if let WindowOutput::Gpu { presenter, .. } = &mut self.output {
            presenter.set_bloom_regions(regions);
        }
    }

    /// Requests another adapter class for the GPU device.
    ///
    /// Presentation only: the current device (and with it the claimed window) is
    /// dropped now and the next [`Self::present`] creates a new one on the
    /// requested adapter. Nothing of the simulation, the frame or its golden
    /// depends on it.
    pub fn set_gpu_adapter(&mut self, adapter: GpuAdapterClass) {
        if adapter == self.gpu_adapter {
            return;
        }

        self.gpu_adapter = adapter;
        self.release_backend();
    }

    /// Name of the adapter the presentation device was really created on.
    ///
    /// `None` while no GPU backend exists (`aa = Off`, or before the first GPU
    /// frame). The string comes from SDL (`SDL_PROP_GPU_DEVICE_NAME_STRING`), so
    /// it is what the driver reports, not what was requested.
    pub fn gpu_adapter_name(&self) -> Option<&str> {
        match &self.output {
            WindowOutput::Gpu { presenter, .. } => Some(presenter.adapter_name()),
            _ => None,
        }
    }

    /// Enumerates the Vulkan adapters SDL can create the presentation device on.
    ///
    /// The probe creates one device per power class and destroys it again; the
    /// result is cached for the window's lifetime, so opening the `Setup` dialog
    /// twice pays for it once. A machine without a working Vulkan device returns
    /// [`WindowError`] and the dialog falls back to `Auto`.
    pub fn probe_gpu_adapters(&mut self) -> Result<GpuAdapters, WindowError> {
        if let Some(adapters) = &self.gpu_adapters {
            return Ok(adapters.clone());
        }

        let adapters =
            GpuPresenter::probe_adapters().map_err(|error| WindowError::new("gpu_adapters", error))?;
        self.gpu_adapters = Some(adapters.clone());

        Ok(adapters)
    }

    /// The adapter probe of the window, if [`Self::probe_gpu_adapters`] ran.
    pub fn gpu_adapters(&self) -> Option<&GpuAdapters> {
        self.gpu_adapters.as_ref()
    }

    /// Current geometry: window points, drawable pixels, frame layout.
    pub fn geometry(&self) -> ScreenGeometry {
        self.geometry
    }

    /// Pixels per point at the last layout refresh (`1.0` at 100% DPI).
    pub fn dpi_scale(&self) -> f32 {
        self.display_scale
    }

    /// Display refresh rate reported by SDL (Hz; `0.0` if unknown).
    pub fn display_refresh_rate(&self) -> f32 {
        self.display_refresh_rate
    }

    /// Whether the window currently has the input focus.
    pub fn is_focused(&self) -> bool {
        self.presentation.is_focused()
    }

    /// Whether the window is minimized.
    pub fn is_minimized(&self) -> bool {
        self.presentation.is_minimized()
    }

    /// Whether a frame should be uploaded to the window.
    ///
    /// A hidden/occluded window still runs its simulation and its network loop;
    /// only the GPU upload is skipped (task 1.4.2, alt-tab gate).
    pub fn should_present(&self) -> bool {
        self.presentation.should_draw()
    }

    /// Whether the window is in borderless desktop fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen.is_fullscreen()
    }

    /// Enters or leaves borderless desktop fullscreen (`Alt+Enter`).
    ///
    /// Matches the oracle (`Svga_ToggleFullscreen`): the window is sized to the
    /// display bounds first, then switched. **Presentation only** — the render
    /// scale `S`, the standard window target and the logical 640×480 frame are
    /// untouched; only the geometry (and with it the letterbox and the mouse
    /// transform) is recomputed.
    ///
    /// The point size the window had before entering is remembered and restored
    /// on the way back, so both directions keep the selected resolution: SDL
    /// would otherwise restore the display-sized rectangle that entering sets.
    /// When the window manager toggles fullscreen itself
    /// (`EnterFullscreen`/`LeaveFullscreen`), SDL's own restore applies.
    pub fn set_fullscreen(&mut self, fullscreen: bool) -> Result<(), WindowError> {
        if fullscreen == self.fullscreen.is_fullscreen() {
            return Ok(());
        }

        if fullscreen {
            let windowed_size = self.size();
            let bounds = self
                .window()
                .get_display()
                .ok()
                .and_then(|display| display.get_bounds().ok());

            if let Some(bounds) = bounds {
                self.window_mut()
                    .set_size(bounds.width(), bounds.height())
                    .map_err(|error| WindowError::new("fullscreen_size", error))?;
            }

            self.window_mut()
                .set_fullscreen(true)
                .map_err(|error| WindowError::new("fullscreen", error))?;
            self.fullscreen.enter(windowed_size);
        } else {
            self.window_mut()
                .set_fullscreen(false)
                .map_err(|error| WindowError::new("fullscreen", error))?;

            // Both directions keep the selected resolution: the window returns
            // to the point size it had before the toggle, not to the
            // display-sized rectangle used for the fullscreen layout.
            if let Some((width, height)) = self.fullscreen.leave() {
                self.window_mut()
                    .set_size(width, height)
                    .map_err(|error| WindowError::new("fullscreen_restore", error))?;
            }
        }

        self.refresh_layout();
        eprintln!(
            "SDL: fullscreen={fullscreen}, Р С•Р С”Р Р…Р С• {}x{} РЎвЂљР С•РЎвЂЎР ВµР С” / {}x{} Р С—Р С‘Р С”РЎРѓР ВµР В»Р ВµР в„–, Р СР В°РЎРѓРЎв‚¬РЎвЂљР В°Р В± {}",
            self.size().0,
            self.size().1,
            self.output_size().0,
            self.output_size().1,
            self.geometry.scale()
        );
        Ok(())
    }

    /// Toggles fullscreen; returns the new state.
    pub fn toggle_fullscreen(&mut self) -> Result<bool, WindowError> {
        self.set_fullscreen(!self.fullscreen.is_fullscreen())?;

        Ok(self.fullscreen.is_fullscreen())
    }

    /// Recomputes the layout for the current window size and **logical** frame size.
    ///
    /// The render frame follows from [`Self::render_scale`]; in HD mode the
    /// renderer must hand [`Self::present`] a buffer of
    /// [`Self::render_frame_size`].
    pub fn update_frame_scale(&mut self, frame_width: u32, frame_height: u32) -> FrameScale {
        let (window_width, window_height) = self.size();
        let output = self.output_size();

        if (frame_width, frame_height) != self.geometry.frame_size()
            || (window_width, window_height) != self.geometry.window_points()
            || output != self.geometry.output_pixels()
        {
            self.base_size = (frame_width, frame_height);
            self.geometry = ScreenGeometry::fit_with_render_scale(
                (window_width, window_height),
                output,
                frame_width,
                frame_height,
                self.render_scale,
            );
        }

        self.geometry.frame_scale()
    }

    /// Refreshes geometry from the current window/drawable sizes and display scale.
    fn refresh_layout(&mut self) {
        let (width, height) = self.base_size;

        self.display_scale = self.window().display_scale();
        self.geometry = ScreenGeometry::fit_with_render_scale(
            self.size(),
            self.output_size(),
            width,
            height,
            self.render_scale,
        );
    }

    /// Window point (points) РІвЂ вЂ™ frame coordinates (for clicks at scale РІвЂ°В  1).
    pub fn window_to_frame(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        self.geometry.window_to_frame(x, y)
    }

    /// Window title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Changes the window title.
    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_owned();
        self.window_mut().set_title(title).ok();
    }

    /// Sets the cursor from an RGBA8 frame with a hotspot (`SDL_CreateColorCursor`).
    ///
    /// `key` is the frame identifier (`CursorId | frame << 8`): SDL cursors
    /// are cached, so a repeated call with the same key does nothing. Thus
    /// the animated `PTR_PATH` (10 frames) does not recreate the cursor every tick.
    /// Transparent pixels (`alpha == 0`) remain transparent.
    #[allow(clippy::too_many_arguments)]
    pub fn set_cursor_rgba(
        &mut self,
        key: u32,
        rgba: &[u8],
        width: u32,
        height: u32,
        hot_x: i32,
        hot_y: i32,
    ) -> Result<(), WindowError> {
        if self.active_cursor == Some(key) {
            return Ok(());
        }

        if !self.cursors.contains_key(&key) {
            if width == 0 || height == 0 {
                return Err(WindowError::new("cursor", "Р Р…РЎС“Р В»Р ВµР Р†Р С•Р в„– РЎР‚Р В°Р В·Р СР ВµРЎР‚ Р С”РЎС“РЎР‚РЎРѓР С•РЎР‚Р В°"));
            }

            let expected = width as usize * height as usize * 4;

            if rgba.len() < expected {
                return Err(WindowError::new(
                    "cursor",
                    format!("Р С”Р В°Р Т‘РЎР‚ Р С”РЎС“РЎР‚РЎРѓР С•РЎР‚Р В° Р С”Р С•РЎР‚Р С•РЎвЂЎР Вµ: {} < {expected}", rgba.len()),
                ));
            }

            let mut surface = Surface::new(width, height, PixelFormat::RGBA32)
                .map_err(|error| WindowError::new("cursor_surface", error))?;
            let pitch = surface.pitch() as usize;
            let row_bytes = width as usize * 4;

            surface.with_lock_mut(|pixels: &mut [u8]| {
                for y in 0..height as usize {
                    let source = &rgba[y * row_bytes..(y + 1) * row_bytes];
                    let start = y * pitch;

                    if start + row_bytes <= pixels.len() {
                        pixels[start..start + row_bytes].copy_from_slice(source);
                    }
                }
            });

            let cursor = Cursor::from_surface(surface, hot_x, hot_y)
                .map_err(|error| WindowError::new("cursor_create", error))?;

            self.cursors.insert(key, cursor);
        }

        if let Some(cursor) = self.cursors.get(&key) {
            cursor.set();
            self.active_cursor = Some(key);
        }

        Ok(())
    }

    /// Outputs the frame: uploads the texture and presents it to the window nearest-neighbour.
    ///
    /// The frame is not stretched over the whole window: [`FrameScale`] computes an integer
    /// scale and centers it, and black bars remain around it. Thus every
    /// pixel of the 640Р“вЂ”480 frame remains a square `NР“вЂ”N` block on any
    /// monitor (item F), and the mouse is translated back through
    /// [`Self::window_to_frame`].
    ///
    /// The upload is skipped while the window is minimized/occluded: a hidden
    /// window is not drawn, but the caller's loop keeps running (no state reset).
    ///
    /// With [`RenderScale::Hd2`]/[`RenderScale::Hd4`] the buffer is the
    /// `640·S × 480·S` render frame, the content rectangle is `640·S × 480·S`
    /// (centred, letterboxed on the same rule) and the upload uses the
    /// [`FilterMode::PixelArt`] scale mode; the mouse transform still returns
    /// logical 640×480 coordinates. When the frame is larger than the drawable
    /// the uniform fit reduces it (`k < 1`): the whole frame is shown centred
    /// and the upload is [`FilterMode::Linear`] (super-sampling), never a crop.
    ///
    /// # Anti-aliasing
    ///
    /// [`AaMode::Off`] is the historical Canvas path — upload + `copy` + present,
    /// byte-for-byte what the renderer produced. Any other mode goes through the
    /// SDL3 GPU FXAA pass ([`GpuPresenter`]): the frame is smoothed at render
    /// resolution and the result is blitted into the same content rectangle. If
    /// the GPU path cannot be set up or fails mid-frame, the mode falls back to
    /// [`AaMode::Off`] **with a log line** and the frame is presented through
    /// the Canvas path, so a window always shows something
    /// (`gpu-aa-design.md`, the fallback gate).
    ///
    /// # Factory-light glow
    ///
    /// The glow ([`Self::set_bloom`]) is an independent output-layer pass, so it
    /// selects the GPU path by itself: `aa = Off` + `bloom = on` presents through
    /// the GPU (the AA passes are simply skipped) and `aa = Off` + `bloom = off`
    /// is the Canvas path (`bloom-design.md` §3.1). A GPU failure takes both down
    /// together, in one log line.
    pub fn present(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if self.render_scale.is_hd() {
            // HD: the buffer is the render frame (640·S × 480·S) of the logical
            // 640×480 frame; its size does not change the geometry.
            self.refresh_layout();
            debug_assert_eq!(
                (buffer.width(), buffer.height()),
                self.render_frame_size(),
                "HD present expects the logical frame times S; another buffer size means the \
                 window was opened for a different scale (S applied twice), which crops the \
                 interface in the window and breaks mouse hit testing"
            );
        } else {
            // PixelPerfect keeps the historical behavior: the presented buffer
            // is the logical frame, so a different buffer size re-lays out it.
            let _ = self.update_frame_scale(buffer.width(), buffer.height());
        }

        if !self.should_present() {
            return Ok(());
        }

        // The effective glow of this scale: `S = 1` forces it off, so a
        // pixel-perfect window never leaves the byte-for-byte Canvas path.
        if !self.bloom().forces_gpu_path(self.aa) {
            return self.present_canvas(buffer);
        }

        match self.present_gpu(buffer) {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!(
                    "SDL: GPU-путь презентации недоступен ({error}) — сглаживание/свечение \
                     переключено на off, кадр выводится через Canvas"
                );
                self.aa = AaMode::Off;
                self.bloom = BloomSettings::off();
                // Drops the device: a command buffer a mid-frame failure left
                // unsubmitted is destroyed with it, and the GPU path is never
                // used again for this window.
                self.release_backend();

                self.present_canvas(buffer)
            }
        }
    }

    /// Presents `buffer` through the SDL3 GPU anti-aliasing chain.
    fn present_gpu(&mut self, buffer: &RgbaBuffer) -> Result<(), GpuPresentError> {
        self.present_gpu_frame(buffer, false)
    }

    /// Presents `buffer` through the GPU path; `reference` skips every pass.
    ///
    /// The GPU backend is created here on the first frame (it is the only place
    /// that can claim the window for the device), so the bench configuration —
    /// fence wait and `PresentMode::Immediate` — is applied to it right after
    /// creation, and so is the glow of the running presentation: the device is
    /// built before the AA mode is known to be on, and the glow is an
    /// independent pass (`aa = Off` + `bloom = on`).
    fn present_gpu_frame(
        &mut self,
        buffer: &RgbaBuffer,
        reference: bool,
    ) -> Result<(), GpuPresentError> {
        let geometry = self.geometry;
        let aa = self.aa;
        let bloom = self.bloom();
        let render_scale = self.render_scale;
        let adapter = self.gpu_adapter;
        let bench = self.bench;

        if !matches!(self.output, WindowOutput::Gpu { .. }) {
            let window = self.take_window();

            match GpuPresenter::with_adapter(&window, aa, adapter) {
                Ok(mut presenter) => {
                    // The driver's own name of the created adapter: the log and
                    // the `Setup` row report what the device really runs on, not
                    // what was requested (`display.gpu_adapter`).
                    println!(
                        "SDL: GPU-устройство AA создано на адаптере {} (класс {})",
                        presenter.adapter_name(),
                        presenter.adapter().label()
                    );

                    // The glow is a separate output-layer pass: it is on even
                    // when `aa = Off`, and its radius is measured in logical
                    // 640×480 pixels, so it needs the running scale.
                    presenter.set_bloom(bloom, render_scale);
                    presenter.set_bloom_regions(self.bloom_regions);

                    if bench {
                        presenter.set_wait_for_gpu(true);

                        // The bench measures throughput, not the display refresh.
                        if let Err(error) =
                            presenter.set_present_mode(&window, sdl3::gpu::PresentMode::Immediate)
                        {
                            eprintln!(
                                "SDL: GPU-бенч: PresentMode::Immediate недоступен ({error}) — \
                                 fps ограничен вертикальной синхронизацией"
                            );
                        }
                    }

                    self.output = WindowOutput::Gpu { presenter, window };
                }
                Err(error) => {
                    self.output = WindowOutput::Idle(window);

                    return Err(error);
                }
            }
        }

        match &mut self.output {
            WindowOutput::Gpu { presenter, window } => {
                // A device that outlived a setting change (another intensity or
                // radius, another `S`) picks the new glow up here; the passes and
                // the targets are rebuilt by the presenter when they are needed.
                presenter.set_bloom(bloom, render_scale);
                presenter.set_bloom_regions(self.bloom_regions);

                if reference {
                    presenter.present_reference(window, buffer, geometry)
                } else {
                    presenter.present(window, buffer, geometry)
                }
            }
            _ => unreachable!("the GPU backend was created above"),
        }
    }

    /// Benchmark-only: runs the AA chain offscreen and waits for the GPU.
    ///
    /// A window present is throttled by the desktop compositor to the display
    /// refresh rate, so `gpu_aa --bench` measures the pass cost here instead: the
    /// frame is uploaded and smoothed through the same chain, but not presented.
    /// Presentation only; the game never calls it.
    pub fn present_offscreen(
        &mut self,
        buffer: &RgbaBuffer,
        reference: bool,
        repeats: u32,
    ) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if !self.bench {
            return Err(WindowError::new(
                "offscreen",
                "offscreen presentation is the performance bench only (set_bench_mode)",
            ));
        }

        if !matches!(self.output, WindowOutput::Gpu { .. }) {
            // Claim the window and build the device exactly like a presented
            // frame; the frame itself stays offscreen.
            self.present_gpu_frame(buffer, true)
                .map_err(|error| WindowError::new("gpu_offscreen", error))?;
        }

        match &mut self.output {
            WindowOutput::Gpu { presenter, .. } => presenter
                .present_offscreen(buffer, reference, repeats)
                .map_err(|error| WindowError::new("gpu_offscreen", error)),
            _ => unreachable!("the GPU backend was created above"),
        }
    }

    /// Puts the window into performance-bench mode (`gpu_aa --bench`).
    ///
    /// Presentation only, and only the bench uses it: the next GPU backend is
    /// created with `PresentMode::Immediate` and a fence wait per frame, so the
    /// measured frame time is the GPU pass cost. `aa = Off` frames still go
    /// through the Canvas path; the bench uses [`Self::present_reference`] for
    /// its GPU baseline.
    pub fn set_bench_mode(&mut self, bench: bool) {
        self.bench = bench;
    }

    /// Presents the frame through the **GPU reference** path: upload + blit, no
    /// anti-aliasing pass.
    ///
    /// Benchmark-only. Production `aa = Off` is the historical Canvas path, so
    /// nothing outside `gpu_aa --bench` calls this; it exists to separate the AA
    /// pass cost from the cost of getting the frame onto the screen.
    pub fn present_reference(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if self.render_scale.is_hd() {
            self.refresh_layout();
        } else {
            let _ = self.update_frame_scale(buffer.width(), buffer.height());
        }

        if !self.should_present() {
            return Ok(());
        }

        self.present_gpu_frame(buffer, true)
            .map_err(|error| WindowError::new("gpu_reference", error))
    }

    /// Uploads the frame into a streaming texture and copies it into the window
    /// (the historical Canvas path: `aa = Off`).
    ///
    /// # Why the textures are kept and the upload is skipped
    ///
    /// Every `SDL_UpdateTexture` of the D3D11 renderer allocates a **staging
    /// texture** the size of the frame, maps it, and copies it into the frame
    /// texture with `CopySubresourceRegion` — a real GPU copy of the whole frame
    /// (`SDL_render_d3d11.c`, `D3D11_UpdateTextureInternal`). Measured on the
    /// reference machine that is ~1.6 ms of 3D-engine time per frame at `S = 2`
    /// (10.9 % of the engine at 60 fps), while the clear + copy + present of the
    /// whole window is ~0.2 ms; re-uploading an identical frame is pure waste.
    ///
    /// So the frame textures are kept across presents and an **identical frame is
    /// not uploaded again** ([`Self::uploaded_frame`]). Two textures are kept and
    /// alternate: an upload into the texture the previous frame's blit still
    /// reads makes the driver wait (a WAR hazard on the discard), which measured
    /// *worse* than the old create-per-frame path (18.5 % instead of 10.9 %);
    /// writing into the other texture keeps the fast path without the per-frame
    /// allocation.
    ///
    /// The clear + copy + present still run every frame, so the swapchain, the
    /// letterbox and the restored/occluded states behave exactly as before: only
    /// the redundant upload disappears. A frame of another size rebuilds the
    /// Canvas backend, which frees both textures with its renderer (`S = 4`
    /// frames are 19.7 MiB each, so nothing is kept per size).
    ///
    /// Zones: `canvas.frame` over the whole path, `canvas.upload` around the
    /// texture update (`canvas.skip` when there is none), `canvas.blit` around
    /// clear + copy and `canvas.present` around the swapchain present. The Canvas
    /// backend itself is D3D11 inside SDL, so its GPU passes cannot be zoned (no
    /// timestamp queries in `SDL_Renderer`): the zones measure the CPU side and
    /// the GPU cost of this path is measured externally (`profiling.md`, "GPU
    /// load of the presentation").
    fn present_canvas(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        tracy_zone!("canvas.frame");
        self.ensure_canvas()?;

        let (width, height) = (buffer.width(), buffer.height());
        let geometry = self.geometry;
        // Guardrail 5: one filter for the whole frame. A downscaled render
        // frame (`k < 1`, the adaptive presentation) is super-sampled
        // linearly; at `k >= 1` the mode policy (Nearest/PixelArt) applies.
        let filter = FilterMode::for_presentation(self.render_scale, geometry.downscales());

        // A frame of another size needs other textures. The cached ones belong to
        // the current renderer (SDL owns them), so the backend is rebuilt instead
        // of keeping a pair per size: a resize cannot leak VRAM.
        let stale = self
            .frame_uploads
            .iter()
            .flatten()
            .any(|upload| !upload.matches(width, height));

        if stale {
            self.frame_uploads = [None, None];
            self.frame_slot = 0;
            self.uploaded_frame = None;
            self.release_backend();
            self.ensure_canvas()?;
        }

        // The slot on screen, and the slot an upload must go to. With nothing
        // presented yet the first slot is the target.
        let current = self.uploaded_frame.is_some().then_some(self.frame_slot);
        let target_slot = current.map_or(0, |slot| 1 - slot);

        if self.frame_uploads[target_slot].is_none() {
            let Some(creator) = &self.creator else {
                return Err(WindowError::new(
                    "canvas",
                    "the Canvas backend was not created",
                ));
            };

            let texture = creator
                .create_texture_streaming(PixelFormat::RGBA32, width, height)
                .map_err(|error| WindowError::new("texture", error))?;

            self.frame_uploads[target_slot] = Some(FrameUpload {
                width,
                height,
                texture,
            });
        }

        // An identical frame is already in the texture on screen.
        let same = self
            .uploaded_frame
            .as_deref()
            .is_some_and(|uploaded| uploaded == buffer.pixels());

        let mut presented_slot = current.unwrap_or(target_slot);

        if !same {
            {
                tracy_zone!("canvas.upload");
                let Some(upload) = self.frame_uploads[target_slot].as_mut() else {
                    return Err(WindowError::new(
                        "canvas",
                        "the frame texture was not allocated",
                    ));
                };
                upload
                    .texture
                    .update(None, buffer.pixels(), buffer.stride())
                    .map_err(|error| WindowError::new("texture_update", error))?;
            }

            self.uploaded_frame = Some(buffer.pixels().to_vec());
            self.frame_slot = target_slot;
            presented_slot = target_slot;
        } else {
            // No upload for this frame. In a profile, the count of `canvas.skip`
            // against `canvas.upload` is the share of identical frames.
            {
                tracy_zone!("canvas.skip");
            }
        }

        let Some(upload) = self.frame_uploads[presented_slot].as_mut() else {
            return Err(WindowError::new(
                "canvas",
                "the frame texture was not allocated",
            ));
        };

        // Guardrail 5: the filter is global per mode, never per asset. PixelArt
        // keeps the HD blocks even at a fractional window scale k; on a linked
        // SDL < 3.4 it falls back to Nearest with one log line. A downscaled
        // frame is super-sampled linearly (k < 1). The filter is a property of
        // the texture, and the window scale can change under an identical frame,
        // so it is set on every present.
        upload
            .texture
            .set_scale_mode(presentation_scale_mode(filter));

        let WindowOutput::Canvas(canvas) = &mut self.output else {
            return Err(WindowError::new(
                "canvas",
                "the Canvas backend was not created",
            ));
        };

        {
            tracy_zone!("canvas.blit");
            canvas.set_draw_color(sdl3::pixels::Color::RGBA(0, 0, 0, 255));
            canvas.clear();

            let content = geometry.content_rect();
            let destination = SdlRect::new(
                content.ulx,
                content.uly,
                content.width.max(1) as u32,
                content.height.max(1) as u32,
            );

            canvas
                .copy(&upload.texture, None, destination)
                .map_err(|error| WindowError::new("copy", error))?;
        }

        {
            tracy_zone!("canvas.present");
            let _ = canvas.present();
        }

        Ok(())
    }

    /// Reads the anti-aliased frame of the last present back to the CPU.
    ///
    /// Manual gate only (`gpu_aa --dump`): the AA passes are compared pixel by
    /// pixel, which needs the render target rather than the window. `Err` when no
    /// GPU backend has presented a frame yet (`aa = Off`, or before the first
    /// frame).
    pub fn download_presented(&self) -> Result<RgbaBuffer, WindowError> {
        match &self.output {
            WindowOutput::Gpu { presenter, .. } => presenter
                .download_target()
                .map_err(|error| WindowError::new("download", error)),
            _ => Err(WindowError::new(
                "download",
                "no GPU frame was presented, so there is nothing to read back",
            )),
        }
    }

    /// Fills the window with a color (e.g. before the first frame).
    ///
    /// Only the Canvas backend can fill the window: with the GPU pass the first
    /// presented frame clears the swapchain anyway, so this is a no-op there.
    pub fn clear(&mut self, color: crate::buffer::Rgba) {
        if let WindowOutput::Canvas(canvas) = &mut self.output {
            canvas.set_draw_color(sdl3::pixels::Color::RGBA(
                color.r, color.g, color.b, color.a,
            ));
            canvas.clear();
        }
    }

    /// Polls the event queue and returns the events to the UI layer.
    ///
    /// Mouse coordinates are translated from window points to the logical frame
    /// through [`Self::window_to_frame`] (points РІвЂ вЂ™ pixels РІвЂ вЂ™ frame): at 150% DPI a
    /// click in a 640Р“вЂ”480-point window still arrives at the UI as a 640Р“вЂ”480-frame
    /// point. A click on a black bar outside the frame yields `(-1, -1)` РІР‚вЂќ the UI
    /// ignores it.
    ///
    /// `running == false` means the window was closed (`Quit`); Esc does **not** close
    /// the window at this level РІР‚вЂќ the UI decides itself (in the menu РІР‚вЂќ exit, in a subscreen РІР‚вЂќ
    /// back). For the old "Esc closes the window" behavior there is [`Self::poll`].
    ///
    /// `Alt+Enter` toggles fullscreen here (presentation only, the oracle's
    /// `Svga_ToggleFullscreen`) and does not reach the UI as a key. Focus,
    /// minimize, occlusion, resize, DPI and monitor changes update the
    /// presentation state/geometry only.
    pub fn poll_input(&mut self) -> (bool, Vec<WindowInput>) {
        let mut running = true;
        let mut inputs = Vec::new();
        // The window may have been resized since the previous frame РІР‚вЂќ update the layout before
        // recomputing the mouse coordinates.
        self.refresh_layout();
        let mut geometry = self.geometry;
        // Drain the queue first: the iterator borrows `self.events`, while the
        // handlers below need `&mut self` (fullscreen toggle, layout refresh).
        let events: Vec<sdl3::event::Event> = self.events.poll_iter().collect();

        for event in events {
            match event {
                sdl3::event::Event::Quit { .. } => running = false,
                sdl3::event::Event::KeyDown {
                    keycode: Some(code),
                    repeat: false,
                    keymod,
                    ..
                } if is_toggle_fullscreen_shortcut(code, keymod) => {
                    if let Err(error) = self.toggle_fullscreen() {
                        eprintln!("SDL: {error}");
                    }
                    geometry = self.geometry;
                }
                sdl3::event::Event::KeyDown {
                    keycode: Some(code),
                    repeat: false,
                    keymod,
                    ..
                } => inputs.push(WindowInput::Key(window_key_mod(code, keymod))),
                sdl3::event::Event::MouseMotion { x, y, .. } => {
                    let (x, y) = geometry
                        .window_to_frame(x.round() as i32, y.round() as i32)
                        .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseMove { x, y });
                }
                sdl3::event::Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) = geometry
                        .window_to_frame(x.round() as i32, y.round() as i32)
                        .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseClick { x, y });
                }
                sdl3::event::Event::MouseButtonDown {
                    mouse_btn: MouseButton::Right,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) = geometry
                        .window_to_frame(x.round() as i32, y.round() as i32)
                        .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseRightClick { x, y });
                }
                sdl3::event::Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) = geometry
                        .window_to_frame(x.round() as i32, y.round() as i32)
                        .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseRelease { x, y });
                }
                // Mouse wheel — `mouse_add_wheel_event` (`max-cpp-port/src/mouse.c:312`):
                // a float delta is quantized into notches with a remainder, so a
                // high-resolution wheel accumulates sub-notch deltas.
                sdl3::event::Event::MouseWheel { y, .. } => {
                    let notches = quantize_wheel_axis(y, &mut self.wheel_remainder);

                    if notches != 0 {
                        inputs.push(WindowInput::MouseWheel { notches });
                    }
                }
                // P4 (TC-1107), 1.4.2: alt-tab/minimize/restore do not stop the loop.
                // Presentation state only; the geometry is refreshed when the
                // drawable or the display changes. An explicit branch so that the
                // behavior is visible and covered by the tests.
                sdl3::event::Event::Window { win_event, .. } => {
                    match win_event {
                        WindowEvent::FocusLost => {
                            self.presentation.focus_lost();
                            eprintln!(
                                "SDL: Р С•Р С”Р Р…Р С• Р С—Р С•РЎвЂљР ВµРЎР‚РЎРЏР В»Р С• РЎвЂћР С•Р С”РЎС“РЎРѓ РІР‚вЂќ РЎвЂ Р С‘Р С”Р В» Р С‘ РЎРѓР С‘Р СРЎС“Р В»РЎРЏРЎвЂ Р С‘РЎРЏ Р С—РЎР‚Р С•Р Т‘Р С•Р В»Р В¶Р В°РЎР‹РЎвЂљРЎРѓРЎРЏ, \
                                 Р С”Р В°Р Т‘РЎР‚ Р Р…Р Вµ РЎР‚Р С‘РЎРѓРЎС“Р ВµРЎвЂљРЎРѓРЎРЏ РЎвЂљР С•Р В»РЎРЉР С”Р С• Р С—РЎР‚Р С‘ РЎРѓР Р†Р С•РЎР‚Р В°РЎвЂЎР С‘Р Р†Р В°Р Р…Р С‘Р С‘"
                            );
                        }
                        WindowEvent::FocusGained => {
                            self.presentation.focus_gained();
                            // A focused window is visible: do not stay in the
                            // "occluded" state if the expose event was missed.
                            self.presentation.exposed();
                            eprintln!("SDL: РЎвЂћР С•Р С”РЎС“РЎРѓ Р Р†Р С•Р В·Р Р†РЎР‚Р В°РЎвЂ°РЎвЂР Р… РІР‚вЂќ Р С”Р В°Р Т‘РЎР‚ Р С—Р ВµРЎР‚Р ВµРЎР‚Р С‘РЎРѓР С•Р Р†РЎвЂ№Р Р†Р В°Р ВµРЎвЂљРЎРѓРЎРЏ");
                        }
                        WindowEvent::Minimized | WindowEvent::Hidden => {
                            self.presentation.minimized();
                            eprintln!("SDL: Р С•Р С”Р Р…Р С• РЎРѓР Р†РЎвЂРЎР‚Р Р…РЎС“РЎвЂљР С•/РЎРѓР С”РЎР‚РЎвЂ№РЎвЂљР С• РІР‚вЂќ Р С”Р В°Р Т‘РЎР‚РЎвЂ№ Р Р…Р Вµ Р Р†РЎвЂ№Р Р†Р С•Р Т‘РЎРЏРЎвЂљРЎРѓРЎРЏ");
                        }
                        WindowEvent::Restored
                        | WindowEvent::Exposed
                        | WindowEvent::Shown
                        | WindowEvent::Maximized => {
                            self.presentation.restored();
                            self.presentation.exposed();
                        }
                        WindowEvent::Occluded => self.presentation.occluded(),
                        WindowEvent::Resized(..)
                        | WindowEvent::PixelSizeChanged(..)
                        | WindowEvent::DisplayChanged(..) => {
                            self.refresh_layout();
                            geometry = self.geometry;
                        }
                        WindowEvent::EnterFullscreen => self.fullscreen.observe(true),
                        WindowEvent::LeaveFullscreen => {
                            self.fullscreen.observe(false);
                            self.refresh_layout();
                            geometry = self.geometry;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        (running, inputs)
    }

    /// Polls the event queue.
    ///
    /// Returns `false` when it is time to close the window (window close or Esc).
    /// This is the former behavior of `--connect --sdl`; the UI loop uses
    /// [`Self::poll_input`] to handle Esc as navigation.
    pub fn poll(&mut self) -> bool {
        let (running, inputs) = self.poll_input();

        running
            && !inputs
                .iter()
                .any(|input| matches!(input, WindowInput::Key(WindowKey::Escape)))
    }
}

/// P4 (TC-1107): window events that carry no input and must not
/// stop the loop РІР‚вЂќ focus loss/gain (alt-tab), minimize,
/// restore, show/hide/redraw, cursor enter/leave.
///
/// With them the window stays alive: `poll_input` returns `running = true`, and
/// the next frame is drawn as usual. An explicit predicate РІР‚вЂќ so that this behavior
/// is visible in the code and is checked by a test without a real window.
pub fn window_event_is_input_neutral(event: WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::FocusLost
            | WindowEvent::FocusGained
            | WindowEvent::Minimized
            | WindowEvent::Restored
            | WindowEvent::Maximized
            | WindowEvent::Shown
            | WindowEvent::Hidden
            | WindowEvent::Exposed
            | WindowEvent::Occluded
            | WindowEvent::MouseEnter
            | WindowEvent::MouseLeave
    )
}

#[cfg(test)]
#[path = "sdl_window_tests.rs"]
mod tests;
