//! `settings.jsonc` — the window/display settings file of the client.
//!
//! The file is JSON with `//` and `/* … */` comments and trailing commas
//! allowed (JSONC); every section and parameter is documented with a comment so
//! the file itself is the reference. The parser is a two-step pipeline:
//!
//! 1. [`strip_jsonc`] removes comments and trailing commas **in place** (bytes
//!    are replaced by spaces, newlines are preserved), so a `serde_json` error
//!    still points at the original line/column;
//! 2. the cleaned text is deserialized into strictly typed sections; unknown
//!    keys are rejected, so a typo cannot silently fall back to a default.
//!
//! # Sections
//!
//! * `display` — the presentation of the SDL window:
//!   `scale` (`1`/`2`/`4`) selects a render frame (`S`) directly, while
//!   `resolution` (`"640x480"`, `"800x600"`, …, nine standard window sizes of
//!   `window-resolutions.md`) names the **target window size**: the window opens
//!   exactly that size and `S` follows from the target. `scale` and `resolution`
//!   must agree on `S`; the parser rejects a pair that selects two different
//!   render scales. Naming either one is an explicit `S` and disables the
//!   adaptive rule. `aa` (`"off"`, `"fxaa"`, `"smaa"`, `gpu-aa-design.md`)
//!   selects the GPU anti-aliasing pass of the output layer — it is not a render
//!   multiplier, the frame stays `640·S`; `"off"` is the default, and any other
//!   value (including the retired SSAA numbers `2`/`4`) is an error. At `S = 1`
//!   the mode is forced to `Off` — the pixel-perfect frame stays byte-for-byte.
//!   `bloom` (`"off"`/`"on"`), `bloom_intensity` (`0..=100` percent) and
//!   `bloom_radius` (`1..=4` logical `640×480` pixels) select the presentation
//!   glow of `bloom-design.md` — a second output-layer pass, **off** by default
//!   (owner decision 2026-12-10: the shader/post-processing passes are a backlog
//!   item), validated the same way and forced off at `S = 1`.
//!   `bloom_flash_intensity`/`bloom_flash_radius` tune the
//!   explosion/muzzle halo (defaults larger than the base ones) and
//!   `bloom_fuel_intensity` the modest green halo of the fuel strip.
//!   `gpu_adapter` (`"auto"`, an adapter name or a `high-performance`/`low-power`
//!   token, `max_render::gpu_adapter`) picks the Vulkan adapter the AA device is
//!   created on; `"auto"` (or an absent key) keeps SDL's default, and the value
//!   chosen in the `Setup` dialog is written back to the file by
//!   [`save_gpu_adapter`] so it survives a restart.
//! * `window` — the window presentation: `scale` (`0` — fit the desktop,
//!   otherwise `1..=8`) and `fullscreen` (`true`/`false`). A window multiplier
//!   cannot be combined with `display.resolution`: the target already fixes the
//!   exact window size, so the parser rejects the pair (visible conflict).
//!
//! # Auto mode (adaptive `S`)
//!
//! When neither the CLI nor the file names a render scale or a window target
//! (`--hd`/`--hd-scale`, `--resolution`, `--scale N`, `display.*`,
//! `window.scale`), [`PresentationSettings::auto_scale`] is set: the window
//! measures its 4:3 content area on start, resize and fullscreen enter/leave.
//! Since owner decision 2026-12-10 the automatic multiplier is **`1`** — the
//! frame stays pixel-perfect and is fitted into the window; HD is an explicit
//! presentation choice only. Auto mode is therefore the opt-in path of a file
//! that does not name `display.scale`; the shipped `settings.jsonc` pins `1`.
//!
//! # Priority
//!
//! **CLI > `settings.jsonc` > default** ([`resolve`]). A CLI presentation flag
//! (`--hd`/`--hd-scale`, `--resolution`, `--aa`, `--bloom`/`--bloom-intensity`/
//! `--bloom-radius`/`--bloom-flash-intensity`/`--bloom-flash-radius`/
//! `--bloom-fuel-intensity`, `--scale`, `--fullscreen`)
//! replaces the value of the same parameter from the file; a parameter absent
//! from the file keeps the built-in default ([`DEFAULT_RENDER_SCALE`] — 1:1,
//! `AaMode::Off`, auto window scale, windowed). When **no** render scale or
//! window target is named at all, `S` is adaptive (`auto_scale`, which resolves
//! to `1`). `--resolution`
//! and `--hd-scale` are only accepted together when the target's `S` matches;
//! `--resolution` and `--scale` are mutually exclusive (the target is already a
//! window size). A legacy `--scale N` (`N > 0`) keeps the historical
//! pixel-perfect window (`640·N × 480·N`, `S = 1`) unless HD is named explicitly
//! on the CLI.
//!
//! The file is read once at launch ([`Settings::load`]). The video rows of the
//! game's `Setup` dialog ([`crate::preferences`]) change the running presentation
//! only; they do not rewrite the file — the next launch takes the value from the
//! file (and the CLI) again.
//!
//! # Why this module is pure
//!
//! Everything except [`Settings::load`] is a function of the file text: the
//! precedence and the JSONC rules are unit-tested without a window, an SDL
//! context or a real user profile.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use max_ai_llm::SlotProviders;
use max_render::bloom::{
    BloomSettings, BLOOM_INTENSITY_MAX, BLOOM_RADIUS_MAX, BLOOM_RADIUS_MIN, DEFAULT_BLOOM_ENABLED,
    DEFAULT_BLOOM_FLASH_INTENSITY, DEFAULT_BLOOM_FLASH_RADIUS, DEFAULT_BLOOM_FUEL_INTENSITY,
    DEFAULT_BLOOM_INTENSITY, DEFAULT_BLOOM_RADIUS,
};
use max_render::frame_scale::MAX_SCALE;
use max_render::gpu_adapter::AUTO_ADAPTER;
use max_render::render_scale::{
    AaMode, PresentationFilter, PresentationMode, PresentationModeError, RenderScale,
};
use max_render::widescreen::WideLayout;
use max_render::window_resolution::TargetResolution;

// The `settings` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::settings::*` paths are unchanged.
mod error;
mod file;
mod jsonc;
mod presentation;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::error::SettingsError;
pub(crate) use self::file::SettingsFile;
pub use self::jsonc::save_gpu_adapter;
pub use self::jsonc::strip_jsonc;
pub use self::jsonc::with_gpu_adapter;
pub use self::presentation::resolve;
pub use self::presentation::CliPresentation;
pub use self::presentation::PresentationSettings;

/// The `display.widescreen` / `--widescreen` switch of the wide tactical map
/// (`docs/graphics/widescreen-and-filter-design.md` §F1.4).
///
/// * [`Self::Off`] — the historical 640×480 frame (the default);
/// * [`Self::On`] — the wide logical frame `(W, 480)` of model W1;
/// * [`Self::Auto`] — on when the window target is wider than 4:3
///   ([`TargetResolution::is_wide`]); without a named target the window fits
///   the desktop, so the desktop is assumed wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WidescreenSetting {
    /// The 640×480 logical frame (default).
    #[default]
    Off,
    /// The wide logical frame W1.
    On,
    /// Enable when the window target aspect is wider than 4:3.
    Auto,
}

impl WidescreenSetting {
    /// Parses `off`, `on` or `auto` (case-insensitive).
    pub fn parse_flag(value: &str) -> Option<Self> {
        let value = value.trim();

        if value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("false") {
            Some(Self::Off)
        } else if value.eq_ignore_ascii_case("on") || value.eq_ignore_ascii_case("true") {
            Some(Self::On)
        } else if value.eq_ignore_ascii_case("auto") {
            Some(Self::Auto)
        } else {
            None
        }
    }

    /// Name for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Auto => "auto",
        }
    }

    /// Whether the wide map is enabled for the resolved window target.
    ///
    /// `target` is the named standard resolution, if any. `Auto` with no
    /// named target follows the desktop fit, which is assumed wider than 4:3;
    /// an explicit 4:3 or 16:10 target decides by its real aspect.
    pub fn enabled_for(self, target: Option<TargetResolution>) -> bool {
        match self {
            Self::Off => false,
            Self::On => true,
            Self::Auto => target.is_none_or(TargetResolution::is_wide),
        }
    }

    /// The wide logical-frame layout of `target` under this switch (W1,
    /// aspect-fit).
    ///
    /// The launch and every later `Setup` resolution change resolve the layout
    /// through this one rule, so the wide frame follows the new target instead of
    /// keeping the launch target's frame. Without a named target the aspect is
    /// 16:9 (the desktop fit of the launch); `Off`, and `Auto` for a 4:3 target,
    /// give the native 640×480 identity.
    pub fn layout_for(self, target: Option<TargetResolution>) -> WideLayout {
        if !self.enabled_for(target) {
            return WideLayout::native();
        }

        let (width, height) = match target {
            Some(target) => target.size(),
            None => (16, 9),
        };

        WideLayout::for_aspect(width, height)
    }
}

/// Presentation scale of a launch that names no scale: pixel-perfect `S = 1`
/// (owner decision 2026-12-10 — HD is opt-in).
///
/// A fresh install and a launch without a `settings.jsonc` start with the
/// `640×480` frame; HD remains an explicit presentation choice (`--hd`,
/// `--hd-scale 2`/`4`, `display.scale: 2`/`4`, a standard HD target, the
/// `Setup` dialog). The byte-for-byte `S = 1` path is the default now, and the
/// golden 1:1 references are drawn in exactly this mode.
pub const DEFAULT_RENDER_SCALE: RenderScale = RenderScale::PixelPerfect;

/// One video setting as the `Setup` dialog edits it: the standard window target,
/// the presentation filter and the output-layer anti-aliasing mode.
///
/// A **presentation** choice, not a saved preference: `settings.jsonc` and the
/// CLI select the value at launch (`CLI > jsonc > default`), the dialog changes
/// the running window only and never rewrites the file, so the next launch is
/// back to the configured value.
///
/// The target fixes both the window size in points and the render scale
/// `S` (`window-resolutions.md`): `800×600` runs at `S = 1` with a fractional
/// fit, `1920×1080` at `S = 2` with 240 px side bars. The `Setup` dialog shows
/// the nine standard targets; the hidden `2560×1920` alias is accepted as a
/// launch value but is not offered by the dialog ([`TargetResolution::ALL`]).
///
/// The filter is the `Filter` row (`nearest`/`linear`); the dialog no longer
/// offers anti-aliasing, but the choice still carries the running mode so a
/// resolution change does not silently drop it.
///
/// The default is pixel-perfect 1:1 ([`DEFAULT_RENDER_SCALE`]): `640×480`, the
/// historical frame, so a fresh install starts without the HD render frame
/// (owner decision 2026-12-10). HD is an explicit choice of the dialog or of a
/// launch switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoChoice {
    /// The window target (size in points + the derived render scale).
    pub resolution: TargetResolution,
    /// The output-layer anti-aliasing mode; always [`AaMode::Off`] at `S = 1`
    /// (the pixel-perfect frame has no HD geometry to smooth). Kept in the
    /// choice so a resolution/filter change preserves the launch mode.
    pub aa: AaMode,
    /// The factory-light glow; always [`BloomSettings::off`] at `S = 1` (the
    /// pixel-perfect frame and its golden stay byte-for-byte).
    pub bloom: BloomSettings,
    /// The user filter of the final swapchain blit (`nearest`/`linear`).
    pub filter: PresentationFilter,
}

impl Default for VideoChoice {
    /// The launch default: the target of [`DEFAULT_RENDER_SCALE`] (`640×480`).
    fn default() -> Self {
        Self::new_target(
            TargetResolution::for_render_scale(DEFAULT_RENDER_SCALE),
            AaMode::Off,
        )
    }
}

impl VideoChoice {
    /// A choice of the `resolution` target with the `S = 1` rule applied:
    /// anti-aliasing and the glow are forced off unless the target's render
    /// scale is HD; the filter starts at `nearest`.
    pub const fn new_target(resolution: TargetResolution, aa: AaMode) -> Self {
        Self {
            resolution,
            aa: if resolution.render_scale().is_hd() {
                aa
            } else {
                AaMode::Off
            },
            bloom: BloomSettings::off(),
            filter: PresentationFilter::Nearest,
        }
    }

    /// The choice of the target a bare render scale opens
    /// ([`TargetResolution::for_render_scale`]); the compatibility constructor
    /// for the `--hd-scale`-only path and the tests.
    pub const fn new(render_scale: RenderScale, aa: AaMode) -> Self {
        Self::new_target(TargetResolution::for_render_scale(render_scale), aa)
    }

    /// The render scale `S` of the choice (derived from the target).
    pub const fn render_scale(self) -> RenderScale {
        self.resolution.render_scale()
    }

    /// The same choice with another window target; the anti-aliasing mode and
    /// the glow are kept only if the new target can carry them (`S > 1`); the
    /// filter is independent of the render scale and is always kept.
    pub const fn with_target(self, resolution: TargetResolution) -> Self {
        let mut choice = Self::new_target(resolution, self.aa);
        choice.filter = self.filter;

        if resolution.render_scale().is_hd() {
            choice.bloom = self.bloom;
        }

        choice
    }

    /// The same choice with another anti-aliasing mode; `None` at `S = 1`, where
    /// the mode is forced to [`AaMode::Off`].
    pub const fn with_aa(self, aa: AaMode) -> Option<Self> {
        if self.render_scale().is_hd() {
            Some(Self {
                resolution: self.resolution,
                aa,
                bloom: self.bloom,
                filter: self.filter,
            })
        } else {
            None
        }
    }

    /// The same choice with another glow; `None` at `S = 1`, where the effect is
    /// forced off (`bloom-design.md` §4.3).
    pub const fn with_bloom(self, bloom: BloomSettings) -> Option<Self> {
        if self.render_scale().is_hd() {
            Some(Self {
                resolution: self.resolution,
                aa: self.aa,
                bloom,
                filter: self.filter,
            })
        } else {
            None
        }
    }

    /// The same choice with another presentation filter; independent of the
    /// render scale, so there is no `None` case.
    pub const fn with_filter(self, filter: PresentationFilter) -> Self {
        Self {
            resolution: self.resolution,
            aa: self.aa,
            bloom: self.bloom,
            filter,
        }
    }

    /// The target is an HD render frame (`S > 1`).
    pub const fn is_hd(self) -> bool {
        self.render_scale().is_hd()
    }

    /// The [`PresentationSettings`] of this choice, with the window defaults; the
    /// driver keeps its own window scale/fullscreen and only reads the mode, the
    /// target, `aa` and the glow. A dialog choice is explicit, so it never asks
    /// for the adaptive render scale.
    pub fn presentation(self) -> PresentationSettings {
        PresentationSettings {
            mode: if self.render_scale().is_hd() {
                PresentationMode::Hd
            } else {
                PresentationMode::PixelPerfect
            },
            render_scale: self.render_scale(),
            resolution: Some(self.resolution),
            aa: self.aa,
            bloom: self.bloom.for_scale(self.render_scale()),
            // A video choice changes the target, the AA mode and the glow, never
            // the adapter: the driver keeps the running adapter.
            gpu_adapter: None,
            window_scale: None,
            fullscreen: false,
            auto_scale: false,
            filter: self.filter,
            widescreen: WidescreenSetting::Off,
        }
    }
}

/// File name of the client window settings.
pub const SETTINGS_FILE_NAME: &str = "settings.jsonc";

/// Last-resort settings path: `settings.jsonc` in the working directory.
///
/// [`resolve_path`] is what the launch uses; this name remains the built-in
/// default when no executable/catalog context is known, and `--settings PATH`
/// overrides both.
pub fn default_path() -> PathBuf {
    PathBuf::from(SETTINGS_FILE_NAME)
}

/// Resolves the launch `settings.jsonc` path (`distro-installers.md` §B).
///
/// Priority:
/// 1. the directory of the running executable — in the portable layout
///    `game.exe` and `settings.jsonc` share the catalog root;
/// 2. the game catalog root ([`crate::layout::Catalog`]) when the executable
///    lives in a subdirectory;
/// 3. only for a development checkout (`repository_root` is known): the
///    repository root and the working directory (the historical behavior);
/// 4. the built-in default ([`default_path`]).
///
/// An installed build therefore never reads a `settings.jsonc` from a foreign
/// working directory. A missing file is not an error: the caller applies the
/// built-in defaults. `--settings PATH` is handled by the caller and skips this
/// search.
pub fn resolve_path(
    exe: Option<&Path>,
    game_root: Option<&Path>,
    cwd: Option<&Path>,
    repository_root: Option<&Path>,
) -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    };

    if let Some(dir) = exe.and_then(Path::parent) {
        push(dir.join(SETTINGS_FILE_NAME));
    }

    if let Some(root) = game_root {
        push(root.join(SETTINGS_FILE_NAME));
    }

    // A development checkout: `cargo run` keeps the file in the repository root
    // (or next to the working directory), like before the portable layout.
    if let Some(root) = repository_root {
        push(root.join(SETTINGS_FILE_NAME));

        if let Some(cwd) = cwd {
            push(cwd.join(SETTINGS_FILE_NAME));
        }
    }

    candidates
        .iter()
        .find(|candidate| candidate.is_file())
        .cloned()
        .or_else(|| candidates.into_iter().next())
        .unwrap_or_else(default_path)
}

/// The `display` section: which resolution the window renders at.
///
/// `scale` selects a render frame directly, `resolution` names a standard
/// **window target** whose `S` follows from its size; both must agree on `S`
/// when named together ([`Settings::render_scale`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisplaySettings {
    /// `display.scale` — the render multiplier (`1`/`2`/`4`).
    pub scale: Option<RenderScale>,
    /// `display.resolution` — the target window size (`"1920x1080"` opens a
    /// 1920×1080-point window with the `×2` render frame and 240 px side bars).
    pub resolution: Option<TargetResolution>,
    /// `display.aa` — the GPU anti-aliasing mode (`off`/`fxaa`/`smaa`).
    pub aa: Option<AaMode>,
    /// `display.bloom` — the presentation glow switch (`off`/`on`,
    /// `bloom-design.md`); absent — the launch default [`DEFAULT_BLOOM_ENABLED`]
    /// (`on`, owner decision 2026-12-05).
    pub bloom: Option<bool>,
    /// `display.bloom_intensity` — base halo strength, percent (`0..=100`);
    /// absent — [`DEFAULT_BLOOM_INTENSITY`].
    pub bloom_intensity: Option<u8>,
    /// `display.bloom_radius` — base halo size in logical `640×480` pixels
    /// (`1..=4`); absent — [`DEFAULT_BLOOM_RADIUS`].
    pub bloom_radius: Option<u8>,
    /// `display.bloom_flash_intensity` — explosion/muzzle halo strength,
    /// percent (`0..=100`); absent — [`DEFAULT_BLOOM_FLASH_INTENSITY`].
    pub bloom_flash_intensity: Option<u8>,
    /// `display.bloom_flash_radius` — explosion/muzzle halo size in logical
    /// pixels (`1..=4`); absent — [`DEFAULT_BLOOM_FLASH_RADIUS`].
    pub bloom_flash_radius: Option<u8>,
    /// `display.bloom_fuel_intensity` — fuel-strip halo strength, percent
    /// (`0..=100`); absent — [`DEFAULT_BLOOM_FUEL_INTENSITY`].
    pub bloom_fuel_intensity: Option<u8>,
    /// `display.gpu_adapter` — the Vulkan adapter of the AA device: an adapter
    /// name as SDL reports it ("NVIDIA GeForce RTX 3080 Ti"), a class token
    /// (`high-performance`/`low-power`), or the [`AUTO_ADAPTER`] token / an
    /// absent key for SDL's default. The `Setup` dialog writes the choice back
    /// to the file ([`save_gpu_adapter`]).
    pub gpu_adapter: Option<String>,
    /// `display.filter` — the user filter of the final swapchain blit
    /// (`nearest` default / `linear`; `widescreen-and-filter-design.md` §F2).
    pub filter: Option<PresentationFilter>,
    /// `display.widescreen` — the wide tactical map switch
    /// (`false` default / `true` / `"auto"`).
    pub widescreen: Option<WidescreenSetting>,
}

/// The `window` section: window scale and fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowSettings {
    /// `window.scale`: `None` — fit the desktop, otherwise `1..=8`.
    pub scale: Option<u32>,
    /// `window.fullscreen`; `None` — not named in the file.
    pub fullscreen: Option<bool>,
}

/// Parsed `settings.jsonc`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// Display/presentation section.
    pub display: DisplaySettings,
    /// Window section.
    pub window: WindowSettings,
    /// LLM slot providers (`llm` section, `ai-plugin-design.md` §6.3, N11).
    ///
    /// `None` — no LLM model is configured. The document stays a settings-file
    /// feature of the LLM adapter; the setup screen no longer offers an `llm.*`
    /// driver choice (owner decision: only `bt-tree` leads an AI slot).
    pub llm: Option<SlotProviders>,
}

impl Settings {
    /// The presentation scale selected by `display`, or
    /// [`DEFAULT_RENDER_SCALE`] (1:1) when the file names neither `scale` nor
    /// `resolution`.
    ///
    /// `scale` wins over `resolution` when both are named; the parser already
    /// rejects a file whose two values imply different render scales
    /// ([`SettingsError::ConflictingDisplay`]).
    pub fn render_scale(&self) -> RenderScale {
        self.display
            .scale
            .or_else(|| self.display.resolution.map(TargetResolution::render_scale))
            .unwrap_or(DEFAULT_RENDER_SCALE)
    }

    /// The standard window target named by `display.resolution`, if any.
    pub fn resolution(&self) -> Option<TargetResolution> {
        self.display.resolution
    }

    /// Parses JSONC text into [`Settings`].
    ///
    /// Comments and trailing commas are removed first; an empty file (or a file
    /// with comments only) is the default configuration.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        let stripped = strip_jsonc(text);

        if stripped.trim().is_empty() {
            return Ok(Self::default());
        }

        let file: SettingsFile =
            serde_json::from_str(&stripped).map_err(|error| SettingsError::Syntax {
                line: error.line(),
                column: error.column(),
                message: error.to_string(),
            })?;

        file.into_settings()
    }

    /// Reads and parses `path`; `Ok(None)` when the file does not exist.
    ///
    /// A missing file is not an error (the built-in defaults apply). Any other
    /// I/O error or a parse/validation error is returned to the caller: a
    /// broken configuration must be visible at launch, not silently ignored.
    pub fn load(path: impl AsRef<Path>) -> Result<Option<Self>, SettingsError> {
        let path = path.as_ref();

        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map(Some),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// [`Self::load`] with the defaults for a missing file.
    pub fn load_or_default(path: impl AsRef<Path>) -> Result<Self, SettingsError> {
        Ok(Self::load(path)?.unwrap_or_default())
    }
}

/// The `display.gpu_adapter` value that means "let SDL choose the adapter".
pub const GPU_ADAPTER_AUTO: &str = AUTO_ADAPTER;

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
