//! Presentation scale `S` (`docs/development/remaster-hd.md` §2.2, R3).
//!
//! The simulation, the camera and every UI coordinate stay in the original
//! 640×480 space for every `S`. The scale only changes the *render target*:
//!
//! * [`RenderScale::PixelPerfect`] — `S = 1`, a 640×480 frame, the byte-for-byte
//!   path of the original game and the golden 1:1 reference (also the launch
//!   default, `max_app::settings::DEFAULT_RENDER_SCALE`);
//! * [`RenderScale::Hd2`] / [`RenderScale::Hd4`] — `S = 2` / `S = 4`, a
//!   1280×960 / 2560×1920 frame with HD textures.
//!
//! # Coordinate chain
//!
//! ```text
//! window points -> output pixels -> render frame (640·S × 480·S) -> / S -> logical 640×480
//! ```
//!
//! [`crate::presentation::ScreenGeometry`] owns the chain: the integer window
//! scale is computed from the render frame, and a mouse point is divided by `S`
//! after the reverse window transform, so clicks and UI hit tests never see the
//! scaled space.
//!
//! # Filtering
//!
//! The filter is global per mode (guardrail 5 of the remaster plan). Nearest
//! neighbour is the `S = 1` path, [`FilterMode::PixelArt`] is the HD upscale
//! filter, and [`FilterMode::Linear`] is used **only** when the render frame is
//! downscaled to the drawable (`k < 1`, the adaptive presentation): shrinking a
//! super-sampled frame point-sampled aliases badly, so that path is filtered —
//! which is a different thing from the upscale-linear excluded on 2026-11-28
//! (`docs/development/scaling-quality.md`, owner decision of
//! 2026-11-30). At `k >= 1` the mode policy is unchanged, so the 1:1 golden and
//! the HD upscale stay byte-for-byte / crisp. The pure tile sampler is not
//! affected — it keeps the exact `Gfx_DecodeMapTile` coordinate mapping; the
//! filter belongs to the final texture upload in the SDL layer.
//!
//! # Anti-aliasing (`AaMode`)
//!
//! [`AaMode`] is an **output-layer** parameter, not a render factor of `S`
//! (`docs/development/gpu-aa-design.md`, owner decision of 2026-11-27):
//! the frame is always rendered at `640·S × 480·S`, and the presenter — the
//! SDL3 GPU FXAA pass ([`crate::gpu_present`]) or the Canvas fallback — decides
//! what happens on the way to the window. [`AaMode::Off`] is the exact
//! historical frame, `S = 1` forces it off, so the pixel-perfect frame and its
//! golden stay byte-for-byte.

use crate::frame_scale::{FRAME_HEIGHT, FRAME_WIDTH};

/// Scale of the byte-for-byte presentation (`S = 1`).
pub const PIXEL_PERFECT_SCALE: u32 = 1;
/// First HD scale (`S = 2`).
pub const HD_SCALE_X2: u32 = 2;
/// Second HD scale (`S = 4`).
pub const HD_SCALE_X4: u32 = 4;
/// Every presentation scale the remaster ships (`×2` and `×4`, owner decision
/// of 2026-11-26; `×3` is not an asset scale and is rejected by
/// [`RenderScale::from_scale`]).
pub const HD_SCALES: [u32; 2] = [HD_SCALE_X2, HD_SCALE_X4];

/// Anti-aliasing of the presentation (owner decision of 2026-11-27).
///
/// Anti-aliasing moved out of the render factor into the **output layer**
/// (`docs/development/gpu-aa-design.md`): `render_frame_hd` always draws
/// `640·S × 480·S` — `S` is the only render scale — and the window decides how
/// that frame reaches the screen:
///
/// * [`Self::Off`] — the frame is uploaded as it is (the historical path, and
///   the only path of `S = 1`);
/// * [`Self::Fxaa`] — the SDL3 GPU FXAA pass smooths the frame at render
///   resolution before the blit ([`crate::gpu_present`]);
/// * [`Self::Smaa`] — reserved for the SMAA phase of the plan; until that
///   pass exists the presenter runs FXAA and says so in the log.
///
/// The window size, the simulation, the snapshot/CRC and the golden 1:1 frame
/// do not depend on it (presentation only). `S = 1` forces [`Self::Off`]: the
/// pixel-perfect frame has no HD geometry to anti-alias and stays byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AaMode {
    /// No anti-aliasing (default; the historical frame).
    #[default]
    Off,
    /// One FXAA pass at render resolution (GPU).
    Fxaa,
    /// SMAA (phase 2 of `gpu-aa-design.md`); the presenter falls back to FXAA
    /// until the SMAA passes exist.
    Smaa,
}

/// Why an `--aa` / `display.aa` value was rejected ([`AaMode::parse_flag`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AaModeError {
    /// The flag is not one of `off`, `fxaa`, `smaa`.
    InvalidFlag(String),
}

impl std::fmt::Display for AaModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFlag(value) => write!(
                f,
                "antialiasing: expected \"off\", \"fxaa\" or \"smaa\", got \"{value}\""
            ),
        }
    }
}

impl std::error::Error for AaModeError {}

impl AaMode {
    /// Every mode, in menu order.
    pub const ALL: [Self; 3] = [Self::Off, Self::Fxaa, Self::Smaa];

    /// No anti-aliasing.
    pub const fn is_off(self) -> bool {
        matches!(self, Self::Off)
    }

    /// Anti-aliasing is active.
    pub const fn is_on(self) -> bool {
        !self.is_off()
    }

    /// Mode from a CLI/jsonc value: `off`, `fxaa` or `smaa`
    /// (case-insensitive).
    ///
    /// The integer multipliers of the retired SSAA path (`0`, `1`, `2`, `4`) are
    /// **not** accepted: `--aa` is a clean break (owner decision), so `2`/`4` is
    /// a launch error instead of a silent alias.
    pub fn parse_flag(value: &str) -> Result<Self, AaModeError> {
        let value = value.trim();

        if value.eq_ignore_ascii_case("off") {
            return Ok(Self::Off);
        }

        if value.eq_ignore_ascii_case("fxaa") {
            return Ok(Self::Fxaa);
        }

        if value.eq_ignore_ascii_case("smaa") {
            return Ok(Self::Smaa);
        }

        Err(AaModeError::InvalidFlag(value.to_string()))
    }

    /// Name of the mode for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Fxaa => "fxaa",
            Self::Smaa => "smaa",
        }
    }

    /// Caption of the GUI menu row (`Off`, `FXAA`, `SMAA`).
    pub const fn menu_label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Fxaa => "FXAA",
            Self::Smaa => "SMAA",
        }
    }
}

/// The user-selected filter of the final swapchain blit
/// (`docs/graphics/widescreen-and-filter-design.md` §F2).
///
/// This is the presentation-only knob of the whole-frame blit at `k >= 1`:
/// [`Self::Nearest`] is the historical crisp path and the default,
/// [`Self::Linear`] is the opt-in bilinear softness of the Klei port
/// (`scale_quality = 1`). The render frame itself is never filtered — only the
/// blit into the swapchain — so the golden 1:1 frame, the snapshot and the CRC
/// do not depend on it.
///
/// A downscale (`k < 1`, the adaptive super-sampling path) stays linear
/// regardless of this choice, so the user knob governs `k >= 1` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PresentationFilter {
    /// Crisp nearest-neighbour blit (default; the historical path).
    #[default]
    Nearest,
    /// Whole-frame bilinear blit at `k >= 1` (Klei `scale_quality = 1`).
    Linear,
}

/// Why a `--filter` / `display.filter` value was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresentationFilterError {
    /// The value is neither `nearest` nor `linear`.
    InvalidFlag(String),
}

impl std::fmt::Display for PresentationFilterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFlag(value) => write!(
                f,
                "presentation filter: expected \"nearest\" or \"linear\", got \"{value}\""
            ),
        }
    }
}

impl std::error::Error for PresentationFilterError {}

impl PresentationFilter {
    /// Every user-selectable filter, in menu order.
    pub const ALL: [Self; 2] = [Self::Nearest, Self::Linear];

    /// Filter from a CLI/jsonc value: `nearest` or `linear` (case-insensitive).
    pub fn parse_flag(value: &str) -> Result<Self, PresentationFilterError> {
        let value = value.trim();

        if value.eq_ignore_ascii_case("nearest") {
            return Ok(Self::Nearest);
        }

        if value.eq_ignore_ascii_case("linear") {
            return Ok(Self::Linear);
        }

        Err(PresentationFilterError::InvalidFlag(value.to_string()))
    }

    /// Name of the filter for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Linear => "linear",
        }
    }

    /// Whether the user asked for the linear upscale blit.
    pub const fn is_linear(self) -> bool {
        matches!(self, Self::Linear)
    }
}

/// Texture filtering of the final frame upload.
///
/// A single global choice per presentation mode, never per asset: the remaster
/// guardrails forbid mixing filters inside one frame.
///
/// [`Self::Linear`] is the downscale (`k < 1`) filter of the adaptive
/// presentation, where a super-sampled render frame is reduced by a linear tap
/// instead of an aliasing point sample (`scaling-quality.md`, owner decision of
/// 2026-11-30). Since `widescreen-and-filter-design.md` §F2 it is also the
/// opt-in upscale blit of a [`PresentationFilter::Linear`] request; the default
/// [`PresentationFilter::Nearest`] keeps the `k >= 1` policy
/// [`Self::Nearest`] / [`Self::PixelArt`] byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FilterMode {
    /// Nearest neighbour — every logical pixel is an exact block; the
    /// PixelPerfect path.
    #[default]
    Nearest,
    /// Nearest-neighbour sampling with SDL's improved scaling for pixel art: the
    /// HD path. The mode exists since SDL 3.4, so the window falls back to
    /// [`Self::Nearest`] (with a log line) on an older linked library.
    PixelArt,
    /// Bilinear sampling — the downscale (`k < 1`) filter only. Reducing a
    /// super-sampled frame with nearest sampling aliases the whole picture;
    /// this is super-sampling, not the upscale-linear the owner excluded.
    Linear,
}

impl FilterMode {
    /// Every filter the presentation can use, in presentation order.
    pub const ALL: [Self; 3] = [Self::Nearest, Self::PixelArt, Self::Linear];

    /// Name of the filter for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::PixelArt => "pixel-art",
            Self::Linear => "linear",
        }
    }

    /// Filter of the final frame upload: linear when the render frame is
    /// **downscaled** (`k < 1`), linear when the user asked for the opt-in
    /// linear upscale blit, otherwise the mode policy of `render_scale`.
    ///
    /// The single place that turns the geometry and the user knob into a
    /// filter, so the Canvas path and the GPU blit cannot disagree. A downscale
    /// stays linear regardless of the knob (`D7` of the design): shrinking a
    /// super-sampled frame point-sampled aliases.
    pub const fn for_presentation(
        render_scale: RenderScale,
        downscales: bool,
        presentation_filter: PresentationFilter,
    ) -> Self {
        if downscales || presentation_filter.is_linear() {
            Self::Linear
        } else {
            render_scale.filter()
        }
    }
}

/// Presentation mode: pixel-perfect `S = 1` or HD `S ∈ {2, 4}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RenderScale {
    /// `S = 1`: the original 640×480 frame, byte-for-byte.
    #[default]
    PixelPerfect,
    /// `S = 2`: a 1280×960 render frame.
    Hd2,
    /// `S = 4`: a 2560×1920 render frame.
    Hd4,
}

impl RenderScale {
    /// The multiplier `S`.
    pub const fn scale(self) -> u32 {
        match self {
            Self::PixelPerfect => PIXEL_PERFECT_SCALE,
            Self::Hd2 => HD_SCALE_X2,
            Self::Hd4 => HD_SCALE_X4,
        }
    }

    /// Scale from a raw multiplier; `None` for an unsupported `S` (e.g. 3).
    pub const fn from_scale(scale: u32) -> Option<Self> {
        match scale {
            PIXEL_PERFECT_SCALE => Some(Self::PixelPerfect),
            HD_SCALE_X2 => Some(Self::Hd2),
            HD_SCALE_X4 => Some(Self::Hd4),
            _ => None,
        }
    }

    /// The HD modes (`S > 1`).
    pub const fn is_hd(self) -> bool {
        matches!(self, Self::Hd2 | Self::Hd4)
    }

    /// The HD multiplier, or `None` in [`Self::PixelPerfect`].
    pub const fn hd_scale(self) -> Option<u32> {
        match self {
            Self::PixelPerfect => None,
            Self::Hd2 => Some(HD_SCALE_X2),
            Self::Hd4 => Some(HD_SCALE_X4),
        }
    }

    /// Filter of the final frame upload for this mode at `k >= 1`.
    ///
    /// Nearest in [`Self::PixelPerfect`] (the byte-for-byte 1:1 path) and
    /// [`FilterMode::PixelArt`] in the HD modes (owner decision of 2026-11-28).
    /// The downscale path does not come through here:
    /// [`FilterMode::for_presentation`] selects [`FilterMode::Linear`] for it.
    pub const fn filter(self) -> FilterMode {
        if self.is_hd() {
            FilterMode::PixelArt
        } else {
            FilterMode::Nearest
        }
    }

    /// Logical frame size in original pixels: always 640×480.
    pub const fn frame_size(self) -> (u32, u32) {
        (FRAME_WIDTH, FRAME_HEIGHT)
    }

    /// Render frame size in pixels: `640·S × 480·S`.
    pub const fn render_size(self) -> (u32, u32) {
        (FRAME_WIDTH * self.scale(), FRAME_HEIGHT * self.scale())
    }

    /// Size of one map tile at this scale (`64·S`): the expected size of a
    /// pre-baked HD terrain texture.
    pub const fn tile_pixels(self) -> u32 {
        crate::viewport::MAP_TILE_PIXELS as u32 * self.scale()
    }

    /// Name of the mode for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PixelPerfect => "pixel-perfect",
            Self::Hd2 => "hd-2x",
            Self::Hd4 => "hd-4x",
        }
    }
}

/// Presentation mode — which pipeline a frame is drawn through (§R7).
///
/// The remaster is a switch, not a replacement: the historical 1:1 renderer is
/// the byte-for-byte reference and every HD asset falls back to it. The
/// **type** default stays [`PresentationMode::PixelPerfect`] (a caller with no
/// configuration gets the reference pipeline); the **launch** default is the
/// same 1:1 through `max_app::settings::DEFAULT_RENDER_SCALE` (owner decision
/// 2026-12-10 — HD is opt-in).
///
/// * [`PresentationMode::PixelPerfect`] — `S = 1`, the original 640×480 frame,
///   the golden concept of the project;
/// * [`PresentationMode::Hd`] — `S ∈ {2, 4}`, the `640·S × 480·S` render frame
///   with tiles/sprites/chrome/fonts resolved from the remaster layers.
///
/// The multiplier itself is a [`RenderScale`]; the mode only says whether the
/// HD layers are consulted at all. In `PixelPerfect` nothing in the HD layer is
/// even loaded ([`PresentationMode::render_scale`] returns
/// [`RenderScale::PixelPerfect`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PresentationMode {
    /// `S = 1`: the historical byte-for-byte presentation (the type default).
    #[default]
    PixelPerfect,
    /// `S > 1`: the HD presentation over the `640·S × 480·S` render frame.
    Hd,
}

/// Why a `--hd-scale` value was rejected ([`PresentationMode::from_flags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentationModeError {
    /// The scale is neither 1 nor a shipped HD multiplier
    /// ([`HD_SCALES`]).
    UnsupportedScale(u32),
}

impl PresentationModeError {
    /// The rejected multiplier.
    pub const fn scale(self) -> u32 {
        match self {
            Self::UnsupportedScale(scale) => scale,
        }
    }
}

impl std::fmt::Display for PresentationModeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedScale(scale) => write!(
                f,
                "unsupported presentation scale {scale}: the remaster ships ×2 and ×4 \
                 (a bypass asset is not authored for another multiplier)"
            ),
        }
    }
}

impl std::error::Error for PresentationModeError {}

impl PresentationMode {
    /// The HD scale `--hd` selects when no explicit `--hd-scale` is given.
    ///
    /// R0 measured `S = 2` as the largest multiplier the CPU renderer can carry
    /// (~47 fps, ~105 MiB working set; `r0-measurements.md` §1.3/§2.1), so it is
    /// the default HD mode.
    pub const DEFAULT_HD_SCALE: RenderScale = RenderScale::Hd2;

    /// The mode is HD (`S > 1`).
    pub const fn is_hd(self) -> bool {
        matches!(self, Self::Hd)
    }

    /// Name of the mode for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PixelPerfect => "pixel-perfect",
            Self::Hd => "hd",
        }
    }

    /// The render scale of the mode: [`RenderScale::PixelPerfect`] for
    /// [`Self::PixelPerfect`], the requested HD scale otherwise.
    pub const fn render_scale(self, hd_scale: RenderScale) -> RenderScale {
        match self {
            Self::PixelPerfect => RenderScale::PixelPerfect,
            Self::Hd => hd_scale,
        }
    }

    /// The mode and the render scale for the CLI flags `--hd` / `--hd-scale N`.
    ///
    /// `--hd-scale` implies `--hd` (there is no reason to name a multiplier
    /// without asking for HD); `--hd` alone takes
    /// [`Self::DEFAULT_HD_SCALE`]. A scale of 1 is the pixel-perfect mode — the
    /// historical pipeline must stay reachable through the same switch — while
    /// any other unsupported value (`3`, `8`, …) is an error: a tag, and an
    /// asset, exists only for the shipped multipliers (R0 fork 3).
    pub fn from_flags(
        hd: bool,
        hd_scale: Option<u32>,
    ) -> Result<(Self, RenderScale), PresentationModeError> {
        let Some(scale) = hd_scale else {
            return if hd {
                Ok((Self::Hd, Self::DEFAULT_HD_SCALE))
            } else {
                Ok((Self::PixelPerfect, RenderScale::PixelPerfect))
            };
        };
        let Some(render_scale) = RenderScale::from_scale(scale) else {
            return Err(PresentationModeError::UnsupportedScale(scale));
        };

        if render_scale.is_hd() {
            Ok((Self::Hd, render_scale))
        } else {
            Ok((Self::PixelPerfect, RenderScale::PixelPerfect))
        }
    }
}

#[cfg(test)]
#[path = "render_scale_tests.rs"]
mod tests;
