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
//!   glow of `bloom-design.md` — a second output-layer pass, **on** by default
//!   (owner decision 2026-12-05), validated the same way and forced off at
//!   `S = 1`. `bloom_flash_intensity`/`bloom_flash_radius` tune the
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
//! chooses the largest `S ∈ {1, 2}` whose render frame covers its 4:3 content
//! area at `k <= 1`, so the frame is shown 1:1 or **downscaled** (sharp
//! super-sampling); a window larger than the `×2` frame is upscaled. The rule
//! is capped at `×2` — `S = 4` is an explicit choice only (`--hd-scale 4`,
//! `display.scale: 4`), because its CPU frame is ~15 fps (`adaptive-scale.md`).
//! The rule is re-evaluated on a resize and on a fullscreen transition; a
//! `Setup` video choice is explicit and stops it for the rest of the run.
//!
//! # Priority
//!
//! **CLI > `settings.jsonc` > default** ([`resolve`]). A CLI presentation flag
//! (`--hd`/`--hd-scale`, `--resolution`, `--aa`, `--bloom`/`--bloom-intensity`/
//! `--bloom-radius`/`--bloom-flash-intensity`/`--bloom-flash-radius`/
//! `--bloom-fuel-intensity`, `--scale`, `--fullscreen`)
//! replaces the value of the same parameter from the file; a parameter absent
//! from the file keeps the built-in default ([`DEFAULT_RENDER_SCALE`] — HD ×2,
//! `AaMode::Off`, auto window scale, windowed). When **no** render scale or
//! window target is named at all, `S` is adaptive (`auto_scale`). `--resolution`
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
use max_render::render_scale::{AaMode, PresentationMode, PresentationModeError, RenderScale};
use max_render::window_resolution::TargetResolution;

/// Presentation scale of a launch without flags: HD ×2 (owner decision
/// 2026-11-30).
///
/// The remaster presents the HD assets by default, so a large or fullscreen
/// window shows the `1280×960` render frame instead of stretching the `640×480`
/// pixel-perfect frame. The byte-for-byte `S = 1` path stays reachable through
/// the same switches: `--hd-scale 1`, `--resolution 640x480` or
/// `display.scale = 1` (the golden 1:1 references are drawn in that mode).
pub const DEFAULT_RENDER_SCALE: RenderScale = RenderScale::Hd2;

/// One video setting as the `Setup` dialog edits it: the standard window target
/// and the output-layer anti-aliasing mode.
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
/// The default is HD ×2 ([`DEFAULT_RENDER_SCALE`]): `1280×960`, the `×2` render
/// frame itself, so a fresh install is not pixelated on a modern desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoChoice {
    /// The window target (size in points + the derived render scale).
    pub resolution: TargetResolution,
    /// The output-layer anti-aliasing mode; always [`AaMode::Off`] at `S = 1`
    /// (the pixel-perfect frame has no HD geometry to smooth).
    pub aa: AaMode,
    /// The factory-light glow; always [`BloomSettings::off`] at `S = 1` (the
    /// pixel-perfect frame and its golden stay byte-for-byte).
    pub bloom: BloomSettings,
}

impl Default for VideoChoice {
    /// The launch default: the target of [`DEFAULT_RENDER_SCALE`] (`1280×960`).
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
    /// scale is HD.
    pub const fn new_target(resolution: TargetResolution, aa: AaMode) -> Self {
        Self {
            resolution,
            aa: if resolution.render_scale().is_hd() {
                aa
            } else {
                AaMode::Off
            },
            bloom: BloomSettings::off(),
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
    /// the glow are kept only if the new target can carry them (`S > 1`).
    pub const fn with_target(self, resolution: TargetResolution) -> Self {
        let mut choice = Self::new_target(resolution, self.aa);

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
            })
        } else {
            None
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
}

/// The `window` section: window scale and fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowSettings {
    /// `window.scale`: `None` — fit the desktop, otherwise `1..=8`.
    pub scale: Option<u32>,
    /// `window.fullscreen`; `None` — not named in the file.
    pub fullscreen: Option<bool>,
}

/// The `drivers` section: match configuration of the scripted AI drivers (cycle 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DriverSettings {
    /// The `plugin.bt-tree` training tree (`drivers.bt_tree`).
    pub bt_tree: BtTreeSettings,
}

/// The `drivers.bt_tree` section: which strategy the training tree plays.
///
/// The training tree is parameterised by a [`max_drivers::StrategyProfile`]
/// (`scripted-ai-training.md` §2.1); the owner-decided default is **CombinedArms**.
/// The `Players` screen shows the slug on the `bt-tree` badge, and the match start
/// passes it to the driver as its settings text.
///
/// A strategy the file does not name is **not** the CombinedArms decision any
/// more: the slot plays the profile its **clan** implies
/// ([`max_drivers::StrategyProfile::for_clan`], the oracle's `RANDOM` rule of
/// `aiplayer.cpp:2249-2275`). `explicit` records whether `strategy` was written in
/// the file, so the match start can tell "CombinedArms by choice" from "no choice"
/// (`analysis/glow-clan-landing.md` §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtTreeSettings {
    /// The strategy of the tree when the settings name one; the owner default
    /// otherwise.
    pub profile: max_drivers::StrategyProfile,
    /// Whether `drivers.bt_tree.strategy` was written in the settings file.
    ///
    /// `false` — the tree derives its profile from the clan of the slot (the
    /// oracle's `RANDOM` branch); `true` — the named strategy always wins.
    pub explicit: bool,
}

impl Default for BtTreeSettings {
    fn default() -> Self {
        Self {
            profile: max_drivers::StrategyProfile::default(),
            explicit: false,
        }
    }
}

impl BtTreeSettings {
    /// The settings with an explicit strategy (the named strategy wins the clan).
    pub const fn with_profile(profile: max_drivers::StrategyProfile) -> Self {
        Self {
            profile,
            explicit: true,
        }
    }

    /// The strategy's settings token (`combined_arms`, `scout_horde`, …).
    pub const fn slug(&self) -> &'static str {
        self.profile.slug()
    }

    /// The profile the tree plays when the settings name no strategy.
    pub const fn profile(&self) -> max_drivers::StrategyProfile {
        self.profile
    }

    /// The profile **this slot** plays: the explicit strategy, or the one its clan
    /// implies (`analysis/glow-clan-landing.md` §2.1/§2.3).
    pub const fn profile_for_clan(
        &self,
        clan: max_core::enums::TeamClan,
    ) -> max_drivers::StrategyProfile {
        if self.explicit {
            self.profile
        } else {
            max_drivers::StrategyProfile::for_clan(clan)
        }
    }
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
    /// `None` — no LLM model is configured, so the `Players` screen offers only
    /// `builtin` ⇄ `plugin` (the pre-LLM behavior). When present, the distinct
    /// models of the document are the choices the right click cycles through, and
    /// the slot's `llm.*` driver id is resolved back to these settings at match
    /// start. The API key itself is never stored here: [`max_ai_llm::ProviderConfig`]
    /// reads it from `api_key_env` ([`max_ai_llm::ProviderConfig::resolve_key`]).
    pub llm: Option<SlotProviders>,
    /// The `drivers` section (cycle 6): the training tree's strategy
    /// (`drivers.bt_tree.strategy`, CombinedArms when absent).
    pub drivers: DriverSettings,
}

impl Settings {
    /// The presentation scale selected by `display`, or
    /// [`DEFAULT_RENDER_SCALE`] (HD ×2) when the file names neither `scale` nor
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

/// `text` with `display.gpu_adapter` set to `value` (`None` → `"auto"`).
///
/// The rest of the file — every comment, the key order and the whitespace — is
/// preserved byte for byte: only the value token (or one inserted member line)
/// changes, so the hand-maintained documentation in `settings.jsonc` survives.
/// The value is stored as an adapter name or a class token
/// (`max_render::gpu_adapter`), exactly as the `Setup` dialog reported it.
///
/// * an existing key gets a new value;
/// * a `display` section without the key gets one inserted after its `{`;
/// * a file without a `display` section gets one;
/// * an empty file (or one without a JSON object) becomes a minimal document.
pub fn with_gpu_adapter(text: &str, value: Option<&str>) -> String {
    let value = escape_json_string(value.unwrap_or(GPU_ADAPTER_AUTO));
    let quoted = format!("\"{value}\"");

    let Some((body_start, body_end)) = display_body(text) else {
        return insert_display_section(text, &quoted);
    };

    let body = &text[body_start..body_end];

    match gpu_adapter_value_range(body) {
        Some((value_start, value_end)) => {
            let mut updated = String::with_capacity(text.len() + quoted.len());
            updated.push_str(&text[..body_start + value_start]);
            updated.push_str(&quoted);
            updated.push_str(&text[body_start + value_end..]);

            updated
        }
        None if body.trim().is_empty() => {
            // `"display": {}` — the member is the whole body, no comma.
            let mut updated = String::with_capacity(text.len() + quoted.len() + 24);
            updated.push_str(&text[..body_start]);
            updated.push_str(&format!("\"gpu_adapter\": {quoted}"));
            updated.push_str(&text[body_start..]);

            updated
        }
        None => {
            let mut updated = String::with_capacity(text.len() + quoted.len() + 32);
            updated.push_str(&text[..body_start]);
            updated.push_str(&format!("\n    \"gpu_adapter\": {quoted},"));
            updated.push_str(&text[body_start..]);

            updated
        }
    }
}

/// Writes `display.gpu_adapter` into `path` (the `Setup` dialog's adapter choice).
///
/// A missing file is created with a minimal document; every other I/O or parse
/// problem is returned to the caller (the dialog logs it, the run continues with
/// the in-memory choice).
pub fn save_gpu_adapter(path: impl AsRef<Path>, value: Option<&str>) -> Result<(), SettingsError> {
    let path = path.as_ref();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(source) if source.kind() == io::ErrorKind::NotFound => String::new(),
        Err(source) => {
            return Err(SettingsError::Io {
                path: path.to_path_buf(),
                source,
            })
        }
    };
    let updated = with_gpu_adapter(&text, value);

    fs::write(path, updated).map_err(|source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Minimal document for a file without a JSON object.
fn insert_display_section(text: &str, quoted: &str) -> String {
    let Some(root) = text.as_bytes().iter().position(|byte| *byte == b'{') else {
        return format!(
            "// settings.jsonc - written by the client: the GPU adapter of the anti-aliasing device.\n\
             {{\n  \"display\": {{\n    \"gpu_adapter\": {quoted}\n  }}\n}}\n"
        );
    };

    let mut updated = String::with_capacity(text.len() + quoted.len() + 40);
    updated.push_str(&text[..=root]);
    updated.push_str(&format!(
        "\n  \"display\": {{ \"gpu_adapter\": {quoted} }},"
    ));
    updated.push_str(&text[root + 1..]);

    updated
}

/// Byte range of the **body** of the top-level `display` object.
///
/// Returns `(start, end)` where `start` is just past its `{` and `end` is the
/// index of its matching `}`. Comments and string literals are respected, so a
/// `}` inside a comment or a value cannot end the object early.
fn display_body(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let root = skip_trivia(bytes, 0);

    if bytes.get(root) != Some(&b'{') {
        return None;
    }

    let mut index = root + 1;

    loop {
        index = skip_trivia(bytes, index);

        // The comma between two members.
        if bytes.get(index) == Some(&b',') {
            index += 1;

            continue;
        }

        match bytes.get(index)? {
            b'}' => return None,
            b'"' => {}
            _ => return None,
        }

        let key_end = string_end(bytes, index)?;
        let key = &text[index + 1..key_end - 1];
        let colon = skip_trivia(bytes, key_end);

        if bytes.get(colon) != Some(&b':') {
            return None;
        }

        let value = skip_trivia(bytes, colon + 1);

        if key == "display" && bytes.get(value) == Some(&b'{') {
            let end = matching_brace(bytes, value)?;

            return Some((value + 1, end));
        }

        index = skip_value(bytes, value)?;
    }
}

/// Byte range of the value of `gpu_adapter` inside a `display` body.
fn gpu_adapter_value_range(body: &str) -> Option<(usize, usize)> {
    let bytes = body.as_bytes();
    let mut index = 0;

    loop {
        index = skip_trivia(bytes, index);

        // The comma between two members.
        if bytes.get(index) == Some(&b',') {
            index += 1;

            continue;
        }

        match bytes.get(index)? {
            b'}' | b']' => return None,
            b'"' => {}
            _ => return None,
        }

        let key_end = string_end(bytes, index)?;
        let key = &body[index + 1..key_end - 1];
        let colon = skip_trivia(bytes, key_end);

        if bytes.get(colon) != Some(&b':') {
            return None;
        }

        let value = skip_trivia(bytes, colon + 1);
        let end = skip_value(bytes, value)?;

        if key == "gpu_adapter" {
            return Some((value, end));
        }

        index = end;
    }
}

/// Index just past a string literal that starts at `index` (a `"`).
fn string_end(bytes: &[u8], index: usize) -> Option<usize> {
    let mut index = index + 1;

    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }

    None
}

/// Index of the `}` that closes the `{` at `open`.
fn matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = open;

    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = string_end(bytes, index)?;

                continue;
            }
            b'/' => {
                index = skip_trivia(bytes, index);

                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;

                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }

        index += 1;
    }

    None
}

/// Index just past a JSON value starting at `index` (object, array or scalar).
fn skip_value(bytes: &[u8], index: usize) -> Option<usize> {
    match *bytes.get(index)? {
        b'"' => string_end(bytes, index),
        b'{' => matching_brace(bytes, index).map(|end| end + 1),
        b'[' => {
            let mut depth = 0usize;
            let mut index = index;

            while index < bytes.len() {
                match bytes[index] {
                    b'"' => {
                        index = string_end(bytes, index)?;

                        continue;
                    }
                    b'/' => {
                        index = skip_trivia(bytes, index);

                        continue;
                    }
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;

                        if depth == 0 {
                            return Some(index + 1);
                        }
                    }
                    _ => {}
                }

                index += 1;
            }

            None
        }
        _ => {
            // A scalar (number, `true`, `false`, `null`): up to a delimiter.
            let mut index = index;

            while index < bytes.len() && !matches!(bytes[index], b',' | b'}' | b']') {
                index += 1;
            }

            Some(index)
        }
    }
}

/// Index of the first non-trivia byte from `index` (comments and blanks skipped).
fn skip_trivia(bytes: &[u8], index: usize) -> usize {
    let mut index = index;

    loop {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        match (bytes.get(index), bytes.get(index + 1)) {
            (Some(b'/'), Some(b'/')) => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                index += 2;

                while index < bytes.len()
                    && !(bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/'))
                {
                    index += 1;
                }

                index = (index + 2).min(bytes.len());
            }
            _ => return index,
        }
    }
}

/// Escapes a value for a JSON string literal (`"` and `\`).
fn escape_json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// The CLI presentation parameters that override `settings.jsonc`.
///
/// A direct mirror of `--hd`/`--hd-scale`/`--scale`/`--fullscreen` (the binary
/// builds it in `Cli::presentation_settings`), so the precedence rule is a pure
/// function and is tested without the CLI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CliPresentation {
    /// `--hd`.
    pub hd: bool,
    /// `--hd-scale N`.
    pub hd_scale: Option<u32>,
    /// `--resolution WxH`.
    pub resolution: Option<TargetResolution>,
    /// `--aa off|fxaa|smaa`.
    pub aa: Option<AaMode>,
    /// `--bloom off|on`: the presentation glow (`bloom-design.md`).
    pub bloom: Option<bool>,
    /// `--bloom-intensity N` (percent, `0..=100`).
    pub bloom_intensity: Option<u8>,
    /// `--bloom-radius N` (logical pixels, `1..=4`).
    pub bloom_radius: Option<u8>,
    /// `--bloom-flash-intensity N` (percent, `0..=100`).
    pub bloom_flash_intensity: Option<u8>,
    /// `--bloom-flash-radius N` (logical pixels, `1..=4`).
    pub bloom_flash_radius: Option<u8>,
    /// `--bloom-fuel-intensity N` (percent, `0..=100`).
    pub bloom_fuel_intensity: Option<u8>,
    /// `--scale N` (`0` — fit the desktop). `N > 0` is the **legacy window
    /// path**: it keeps the pixel-perfect `S = 1` frame (`640·N × 480·N`
    /// points) unless HD is named explicitly ([`CliPresentation::hd`] or
    /// [`CliPresentation::hd_scale`]).
    pub window_scale: Option<u32>,
    /// `--fullscreen`.
    pub fullscreen: bool,
}

/// The effective presentation settings after applying the CLI over the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentationSettings {
    /// Presentation mode (`PixelPerfect`/`Hd`).
    pub mode: PresentationMode,
    /// The render scale `S` (`1`/`2`/`4`).
    pub render_scale: RenderScale,
    /// The standard window target (`--resolution`/`display.resolution`); the
    /// window opens exactly this size and `S` is the target's render scale.
    pub resolution: Option<TargetResolution>,
    /// The GPU anti-aliasing mode of the output layer (`Off` at `S = 1`).
    pub aa: AaMode,
    /// The factory-light glow of the output layer ([`BloomSettings::off`] at
    /// `S = 1` and while neither the CLI nor the file names it).
    pub bloom: BloomSettings,
    /// `display.gpu_adapter`: the requested Vulkan adapter (`None` — auto).
    pub gpu_adapter: Option<String>,
    /// Window scale; `None` — fit the desktop or the exact `resolution` target.
    pub window_scale: Option<u32>,
    /// Borderless desktop fullscreen at launch.
    pub fullscreen: bool,
    /// The launch named no render scale and no window target, so `S` is
    /// **adaptive**: the window picks it from its content area on start, resize
    /// and fullscreen enter/leave (`adaptive-scale.md`). Any explicit
    /// `--hd`/`--hd-scale`/`--resolution`/`--scale N`, `display.scale`,
    /// `display.resolution` or `window.scale`, and any `Setup` video choice,
    /// turns this off.
    pub auto_scale: bool,
}

impl PresentationSettings {
    /// The presentation mode is HD (`S > 1`).
    pub fn is_hd(&self) -> bool {
        self.mode.is_hd()
    }
}

/// The effective presentation: `CLI > settings.jsonc > default`.
///
/// * a CLI presentation flag (`--hd`, `--hd-scale`, `--resolution`) wins over
///   `display`; `--resolution` fixes `S`, so `--hd-scale`/`--hd` may only agree
///   with it (a mismatch is a visible error, not a silent override);
/// * `--aa` wins over `display.aa`; the mode is forced to [`AaMode::Off`] when
///   the resolved scale is `S = 1` — the pixel-perfect frame and its golden
///   stay byte-for-byte (`gpu-aa-design.md`);
/// * `--scale` wins over `window.scale` (`--scale 0` is "fit the desktop"); a
///   window scale cannot be combined with a `resolution` target — the target is
///   already the exact window size, so the conflict is reported. `--scale N`
///   with `N > 0` is the **legacy window path**: it keeps the pixel-perfect
///   `S = 1` frame (`640·N × 480·N` points, the historical window) unless HD is
///   named explicitly (`--hd`/`--hd-scale`), so existing `--scale` invocations
///   and the live UI tests that click 640×480 points keep working;
/// * `--fullscreen` wins over `window.fullscreen` (a bare `false` in the file is
///   the default and can only be turned on by the flag).
pub fn resolve(
    cli: CliPresentation,
    settings: &Settings,
) -> Result<PresentationSettings, SettingsError> {
    let resolution = cli.resolution.or(settings.display.resolution);
    // The legacy `--scale N` (`N > 0`) window path names the window in logical
    // frame units, so it kept `S = 1` before the HD default existed. It keeps
    // that meaning unless HD is named on the command line: otherwise the new
    // default would silently turn every existing `--scale` invocation (and
    // `--scale 1` of the live UI tests) into a window of the ×2 render frame.
    // `--scale 0` is the auto-fit of the resolved scale, not a fixed window.
    let legacy_scale_window = matches!(cli.window_scale, Some(scale) if scale > 0)
        && !cli.hd
        && cli.hd_scale.is_none()
        && resolution.is_none();
    let (render_scale, mode) = match resolution {
        Some(target) => {
            let expected = target.render_scale();

            if let Some(scale) = cli.hd_scale {
                if scale != expected.scale() {
                    return Err(SettingsError::ConflictingHdScale {
                        resolution: target,
                        scale,
                        expected: expected.scale(),
                    });
                }
            }

            if cli.hd && !expected.is_hd() {
                return Err(SettingsError::ConflictingHd { resolution: target });
            }

            (expected, presentation_mode(expected))
        }
        None if cli.hd || cli.hd_scale.is_some() => {
            let render_scale = PresentationMode::from_flags(cli.hd, cli.hd_scale)?.1;

            (render_scale, presentation_mode(render_scale))
        }
        None => {
            let render_scale = if legacy_scale_window {
                RenderScale::PixelPerfect
            } else {
                settings.render_scale()
            };

            (render_scale, presentation_mode(render_scale))
        }
    };

    // A standard target is the exact point size of the window; an integer window
    // multiplier would be applied on top of it, so the pair is rejected instead
    // of silently producing a window that is not the selected resolution.
    if let Some(target) = resolution {
        if let Some(scale) = cli.window_scale {
            return Err(SettingsError::ConflictingWindowResolution {
                resolution: target,
                scale,
            });
        }

        if let Some(scale) = settings.window.scale {
            return Err(SettingsError::ConflictingWindowResolution {
                resolution: target,
                scale,
            });
        }
    }

    // `S = 1` forces anti-aliasing off: a pixel-perfect frame has no HD geometry
    // to smooth and must stay byte-for-byte.
    let aa = if render_scale.is_hd() {
        cli.aa.or(settings.display.aa).unwrap_or(AaMode::Off)
    } else {
        AaMode::Off
    };

    // The factory-light glow follows the same priority (`CLI > file > default`)
    // and the same `S = 1` rule (`bloom-design.md` §4.1/§4.3): the pixel-perfect
    // frame and its golden stay byte-for-byte. The strength and the radius are
    // resolved even when the effect is off, so a `Setup` toggle starts from the
    // configured values.
    let bloom_enabled = cli
        .bloom
        .or(settings.display.bloom)
        .unwrap_or(DEFAULT_BLOOM_ENABLED);
    let bloom_intensity = cli
        .bloom_intensity
        .or(settings.display.bloom_intensity)
        .unwrap_or(DEFAULT_BLOOM_INTENSITY);
    let bloom_radius = cli
        .bloom_radius
        .or(settings.display.bloom_radius)
        .unwrap_or(DEFAULT_BLOOM_RADIUS);
    let bloom_flash_intensity = cli
        .bloom_flash_intensity
        .or(settings.display.bloom_flash_intensity)
        .unwrap_or(DEFAULT_BLOOM_FLASH_INTENSITY);
    let bloom_flash_radius = cli
        .bloom_flash_radius
        .or(settings.display.bloom_flash_radius)
        .unwrap_or(DEFAULT_BLOOM_FLASH_RADIUS);
    let bloom_fuel_intensity = cli
        .bloom_fuel_intensity
        .or(settings.display.bloom_fuel_intensity)
        .unwrap_or(DEFAULT_BLOOM_FUEL_INTENSITY);
    let bloom = if render_scale.is_hd() {
        BloomSettings {
            enabled: bloom_enabled,
            intensity_percent: bloom_intensity,
            radius: bloom_radius,
            flash_intensity_percent: bloom_flash_intensity,
            flash_radius: bloom_flash_radius,
            fuel_intensity_percent: bloom_fuel_intensity,
        }
    } else {
        BloomSettings::off()
    };
    let window_scale = if resolution.is_some() {
        None
    } else {
        match cli.window_scale {
            Some(0) => None,
            Some(value) => Some(value.clamp(1, MAX_SCALE)),
            None => settings.window.scale,
        }
    };
    let fullscreen = cli.fullscreen || settings.window.fullscreen.unwrap_or(false);

    // Adaptive `S` is the **auto** presentation (`adaptive-scale.md`): nobody
    // named a render scale or a window target, so the window picks `S` from its
    // own 4:3 content area on start, resize and fullscreen enter/leave. Naming
    // any of them — on the CLI, in the file, or in the `Setup` dialog at run
    // time — is an explicit choice and disables the rule. `--fullscreen` and
    // `--aa` do not name `S`, so they keep auto mode.
    let auto_scale = !cli.hd
        && cli.hd_scale.is_none()
        && cli.resolution.is_none()
        && !matches!(cli.window_scale, Some(scale) if scale > 0)
        && settings.display.scale.is_none()
        && settings.display.resolution.is_none()
        && settings.window.scale.is_none();

    Ok(PresentationSettings {
        mode,
        render_scale,
        resolution,
        aa,
        bloom,
        gpu_adapter: settings.display.gpu_adapter.clone(),
        window_scale,
        fullscreen,
        auto_scale,
    })
}

/// Presentation mode of a render scale: `S = 1` is the historical pipeline.
const fn presentation_mode(render_scale: RenderScale) -> PresentationMode {
    if render_scale.is_hd() {
        PresentationMode::Hd
    } else {
        PresentationMode::PixelPerfect
    }
}

/// Settings file as deserialized from JSONC (raw values).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsFile {
    #[serde(default)]
    display: DisplayFile,
    #[serde(default)]
    window: WindowFile,
    /// The `llm` section: a `SlotProviders` document (default provider plus
    /// per-slot overrides, N11). Absent — no LLM choice in the setup screen.
    #[serde(default)]
    llm: Option<SlotProviders>,
    /// The `drivers` section (cycle 6): the training tree's strategy.
    #[serde(default)]
    drivers: DriversFile,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DisplayFile {
    #[serde(default)]
    scale: Option<u32>,
    #[serde(default)]
    resolution: Option<String>,
    #[serde(default)]
    aa: Option<AaFileValue>,
    /// `display.bloom`: `"off"`/`"on"` (a number is reported as an error, not
    /// silently understood).
    #[serde(default)]
    bloom: Option<BloomFileValue>,
    /// `display.bloom_intensity`: kept as `i64` so a value outside `0..=100` is a
    /// visible range error instead of a `serde` type error.
    #[serde(default)]
    bloom_intensity: Option<i64>,
    /// `display.bloom_radius`: kept as `i64` for the same reason (`1..=4`).
    #[serde(default)]
    bloom_radius: Option<i64>,
    /// `display.bloom_flash_intensity`: `0..=100` (percent).
    #[serde(default)]
    bloom_flash_intensity: Option<i64>,
    /// `display.bloom_flash_radius`: `1..=4` (logical pixels).
    #[serde(default)]
    bloom_flash_radius: Option<i64>,
    /// `display.bloom_fuel_intensity`: `0..=100` (percent).
    #[serde(default)]
    bloom_fuel_intensity: Option<i64>,
    #[serde(default)]
    gpu_adapter: Option<String>,
}

/// `display.bloom` as written in the file: a token, a boolean or a number (the
/// last two are reported as errors, not accepted).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
enum BloomFileValue {
    Name(String),
    Bool(bool),
    Number(i64),
}

impl std::fmt::Display for BloomFileValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(value) => write!(f, "{value}"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
        }
    }
}

/// `display.aa` as written in the file: a mode name, or a number from the
/// retired SSAA syntax (which is reported as an error, not accepted).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
enum AaFileValue {
    Name(String),
    Number(u32),
}

impl std::fmt::Display for AaFileValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
        }
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowFile {
    #[serde(default)]
    scale: Option<u32>,
    #[serde(default)]
    fullscreen: Option<bool>,
}

/// The `drivers` section of the file: the scripted drivers' match configuration.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DriversFile {
    #[serde(default)]
    bt_tree: BtTreeFile,
}

/// The `drivers.bt_tree` section: the strategy slug (`combined_arms`, `air`, …).
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BtTreeFile {
    #[serde(default)]
    strategy: Option<String>,
}

impl SettingsFile {
    fn into_settings(self) -> Result<Settings, SettingsError> {
        let scale = self
            .display
            .scale
            .map(render_scale_from_multiplier)
            .transpose()?;
        let resolution = self
            .display
            .resolution
            .as_deref()
            .map(|value| {
                TargetResolution::parse(value).map_err(|_| SettingsError::UnsupportedResolution {
                    value: value.trim().to_string(),
                })
            })
            .transpose()?;
        let aa = self
            .display
            .aa
            .map(|value| {
                AaMode::parse_flag(&value.to_string()).map_err(|_| SettingsError::UnsupportedAa {
                    value: value.to_string(),
                })
            })
            .transpose()?;
        let bloom = self
            .display
            .bloom
            .map(|value| {
                BloomSettings::parse_flag(&value.to_string()).map_err(|_| {
                    SettingsError::UnsupportedBloom {
                        value: value.to_string(),
                    }
                })
            })
            .transpose()?;
        // The ranges are checked here, not by the `u8` type: a file with `150`
        // must say "0..=100" instead of a `serde` type error (`bloom-design.md`
        // §4.1 — a visible launch error, never a silent default).
        let bloom_intensity = self
            .display
            .bloom_intensity
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .filter(|value| *value <= BLOOM_INTENSITY_MAX)
                    .ok_or(SettingsError::BloomIntensity { value })
            })
            .transpose()?;
        let bloom_radius = self
            .display
            .bloom_radius
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .filter(|value| (BLOOM_RADIUS_MIN..=BLOOM_RADIUS_MAX).contains(value))
                    .ok_or(SettingsError::BloomRadius { value })
            })
            .transpose()?;
        let bloom_flash_intensity = self
            .display
            .bloom_flash_intensity
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .filter(|value| *value <= BLOOM_INTENSITY_MAX)
                    .ok_or(SettingsError::BloomFlashIntensity { value })
            })
            .transpose()?;
        let bloom_flash_radius = self
            .display
            .bloom_flash_radius
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .filter(|value| (BLOOM_RADIUS_MIN..=BLOOM_RADIUS_MAX).contains(value))
                    .ok_or(SettingsError::BloomFlashRadius { value })
            })
            .transpose()?;
        let bloom_fuel_intensity = self
            .display
            .bloom_fuel_intensity
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .filter(|value| *value <= BLOOM_INTENSITY_MAX)
                    .ok_or(SettingsError::BloomFuelIntensity { value })
            })
            .transpose()?;

        // `display.scale` and `display.resolution` may name the same target's
        // render scale; naming two different scales is an error (a visible
        // conflict, not a silent priority).
        if let (Some(scale), Some(resolution)) = (scale, resolution) {
            if scale != resolution.render_scale() {
                return Err(SettingsError::ConflictingDisplay {
                    scale: scale.scale(),
                    resolution: resolution.label().to_string(),
                });
            }
        }

        // A standard target is the exact window size: an integer window
        // multiplier on top of it has no meaning.
        if let (Some(resolution), Some(scale)) = (resolution, self.window.scale) {
            return Err(SettingsError::ConflictingWindowResolution { resolution, scale });
        }

        let window_scale = match self.window.scale {
            Some(value) => window_scale_from_file(value)?,
            None => None,
        };

        // `display.gpu_adapter`: an empty string means the same as an absent key
        // (auto); any other value is kept verbatim and matched against the
        // probed adapters at launch (`max_render::gpu_adapter`).
        let gpu_adapter = self
            .display
            .gpu_adapter
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        // The `llm` document is validated here rather than by the derived
        // `Deserialize`: a hand-edited endpoint/model must be a visible launch error,
        // not a silent default (the same rule as the display section).
        if let Some(llm) = &self.llm {
            llm.validate()?;
        }

        // Cycle 6: `drivers.bt_tree.strategy` selects the training tree's profile.
        // An unknown token must be a visible launch error, not a silent CombinedArms:
        // the badge promises the profile the match actually plays.
        //
        // The key being **absent** is a different thing from naming
        // `combined_arms`: the tree then derives its profile from the clan of the
        // slot (`analysis/glow-clan-landing.md` §2.3), so the flag is kept.
        let bt_tree = match self.drivers.bt_tree.strategy.as_deref() {
            None => BtTreeSettings::default(),
            Some(value) => {
                let settings = format!("{{\"strategy\":\"{value}\"}}");
                let Some(profile) = max_drivers::StrategyProfile::requested(&settings) else {
                    return Err(SettingsError::UnsupportedDriverStrategy {
                        value: value.to_string(),
                    });
                };

                BtTreeSettings::with_profile(profile)
            }
        };

        Ok(Settings {
            display: DisplaySettings {
                scale,
                resolution,
                aa,
                bloom,
                bloom_intensity,
                bloom_radius,
                bloom_flash_intensity,
                bloom_flash_radius,
                bloom_fuel_intensity,
                gpu_adapter,
            },
            window: WindowSettings {
                scale: window_scale,
                fullscreen: self.window.fullscreen,
            },
            llm: self.llm,
            drivers: DriverSettings { bt_tree },
        })
    }
}

/// `display.scale` → [`RenderScale`] (`1`, `2`, `4`).
fn render_scale_from_multiplier(value: u32) -> Result<RenderScale, SettingsError> {
    RenderScale::from_scale(value).ok_or(SettingsError::UnsupportedScale { value })
}

/// `window.scale`: `0` — fit the desktop, otherwise `1..=MAX_SCALE`.
fn window_scale_from_file(value: u32) -> Result<Option<u32>, SettingsError> {
    match value {
        0 => Ok(None),
        1..=MAX_SCALE => Ok(Some(value)),
        value => Err(SettingsError::WindowScale {
            value,
            max: MAX_SCALE,
        }),
    }
}

/// `settings.jsonc` error.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The file exists but cannot be read.
    #[error("cannot read settings file {path}: {source}")]
    Io {
        /// The path that was read.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The file exists but cannot be written (the `Setup` adapter choice).
    #[error("cannot write settings file {path}: {source}")]
    Write {
        /// The path that was written.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The cleaned JSONC text is not valid JSON.
    #[error("settings.jsonc is not valid JSONC at line {line}, column {column}: {message}")]
    Syntax {
        /// Line in the original file (comments are replaced in place).
        line: usize,
        /// Column in the original file.
        column: usize,
        /// `serde_json` message.
        message: String,
    },
    /// `display.scale` names an unsupported multiplier.
    #[error(
        "display.scale: unsupported multiplier {value}; supported values are 1 (640x480), \
         2 (1280x960) and 4 (2560x1920)"
    )]
    UnsupportedScale {
        /// The rejected value.
        value: u32,
    },
    /// `display.resolution` names an unsupported size.
    #[error(
        "display.resolution: unsupported window resolution \"{value}\"; supported values are \
         {}",
        TargetResolution::SUPPORTED_LABELS
    )]
    UnsupportedResolution {
        /// The rejected value.
        value: String,
    },
    /// `display.scale` and `display.resolution` disagree on the render scale.
    #[error(
        "display.scale = {scale} and display.resolution = \"{resolution}\" select different \
         render scales; name only one of them"
    )]
    ConflictingDisplay {
        /// The multiplier of `display.scale`.
        scale: u32,
        /// The target named by `display.resolution`.
        resolution: String,
    },
    /// A window multiplier was named together with a standard target.
    #[error(
        "window scale {scale} cannot be combined with the window resolution target; the \
         target already fixes the exact window size — remove the window scale (or use only \
         one of --resolution/--scale)"
    )]
    ConflictingWindowResolution {
        /// The target that fixes the window size.
        resolution: TargetResolution,
        /// The rejected window multiplier (`0` — fit the desktop).
        scale: u32,
    },
    /// `--hd-scale` (or a bare `--hd`) disagrees with the target's render scale.
    #[error(
        "--hd-scale {scale} disagrees with the {resolution} target, whose render scale is \
         {expected} (S = {expected}); name only the target or the matching HD scale"
    )]
    ConflictingHdScale {
        /// The target that fixes the render scale.
        resolution: TargetResolution,
        /// The rejected HD multiplier.
        scale: u32,
        /// `S` of the target.
        expected: u32,
    },
    /// A bare `--hd` was combined with a pixel-perfect target (`S = 1`).
    #[error(
        "--hd requires an HD render frame, but the {resolution} target runs at S = 1 \
         (pixel-perfect); name only the target"
    )]
    ConflictingHd {
        /// The pixel-perfect target.
        resolution: TargetResolution,
    },
    /// `display.aa` names an unsupported anti-aliasing mode.
    #[error(
        "display.aa: unsupported antialiasing mode {value}; supported values are \"off\", \
         \"fxaa\" and \"smaa\" (the SSAA multipliers 2 and 4 are retired)"
    )]
    UnsupportedAa {
        /// The rejected value.
        value: String,
    },
    /// `display.bloom` is neither `"off"` nor `"on"`.
    #[error(
        "display.bloom: unsupported value {value}; supported values are \"off\" and \"on\" \
         (a boolean or a number is not a glow switch)"
    )]
    UnsupportedBloom {
        /// The rejected value.
        value: String,
    },
    /// `display.bloom_intensity` is outside `0..=100`.
    #[error("display.bloom_intensity: expected 0..=100 (percent), got {value}")]
    BloomIntensity {
        /// The rejected value.
        value: i64,
    },
    /// `display.bloom_radius` is outside `1..=4`.
    #[error("display.bloom_radius: expected 1..=4 (logical 640x480 pixels), got {value}")]
    BloomRadius {
        /// The rejected value.
        value: i64,
    },
    /// `display.bloom_flash_intensity` is outside `0..=100`.
    #[error("display.bloom_flash_intensity: expected 0..=100 (percent), got {value}")]
    BloomFlashIntensity {
        /// The rejected value.
        value: i64,
    },
    /// `display.bloom_flash_radius` is outside `1..=4`.
    #[error("display.bloom_flash_radius: expected 1..=4 (logical 640x480 pixels), got {value}")]
    BloomFlashRadius {
        /// The rejected value.
        value: i64,
    },
    /// `display.bloom_fuel_intensity` is outside `0..=100`.
    #[error("display.bloom_fuel_intensity: expected 0..=100 (percent), got {value}")]
    BloomFuelIntensity {
        /// The rejected value.
        value: i64,
    },
    /// `window.scale` is outside `0..=MAX_SCALE`.
    #[error("window.scale: expected 1..={max} (or 0 to fit the desktop), got {value}")]
    WindowScale {
        /// The rejected value.
        value: u32,
        /// [`MAX_SCALE`].
        max: u32,
    },
    /// The `llm` section parsed but is unusable (empty URL/model, unknown slot).
    #[error("llm: {0}")]
    Llm(#[from] max_ai_llm::ConfigError),
    /// `drivers.bt_tree.strategy` names an unknown strategy.
    #[error(
        "drivers.bt_tree.strategy: unsupported strategy \"{value}\"; supported tokens are \
         \"random\", \"defensive\", \"missiles\", \"air\", \"sea\", \"scout_horde\", \
         \"tank_horde\", \"fast_attack\", \"combined_arms\" and \"espionage\""
    )]
    UnsupportedDriverStrategy {
        /// The rejected value.
        value: String,
    },
    /// The CLI multiplier is unsupported (delegated to the presentation switch).
    #[error(transparent)]
    Presentation(#[from] PresentationModeError),
}

/// Removes JSONC comments and trailing commas, preserving the byte layout.
///
/// Bytes of a comment (or of a removed trailing comma) are replaced with spaces,
/// and line breaks are kept, so `serde_json` line/column numbers point into the
/// original file. String literals are respected: `//` inside `"http://…"` is
/// part of the value, not a comment.
pub fn strip_jsonc(text: &str) -> String {
    let source = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;

    while index < bytes.len() {
        let byte = bytes[index];

        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }

            index += 1;
            continue;
        }

        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    out[index] = b' ';
                    index += 1;
                }
            }
            b'/' if bytes.get(index + 1) == Some(&b'*') => {
                out[index] = b' ';
                out[index + 1] = b' ';
                index += 2;

                while index < bytes.len() {
                    if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                        out[index] = b' ';
                        out[index + 1] = b' ';
                        index += 2;
                        break;
                    }

                    if bytes[index] != b'\n' {
                        out[index] = b' ';
                    }

                    index += 1;
                }
            }
            _ => index += 1,
        }
    }

    remove_trailing_commas(&mut out);

    // Replacing whole comment bytes with ASCII spaces keeps the text valid
    // UTF-8: only ASCII bytes inside comments are touched.
    String::from_utf8(out).expect("comment stripping keeps valid UTF-8")
}

/// Replaces a comma that is followed only by whitespace and `}`/`]` with a space.
fn remove_trailing_commas(bytes: &mut [u8]) {
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0;

    while index < bytes.len() {
        let byte = bytes[index];

        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }

            index += 1;
            continue;
        }

        match byte {
            b'"' => {
                in_string = true;
                index += 1;
            }
            b',' => {
                let mut lookahead = index + 1;

                while lookahead < bytes.len() && bytes[lookahead].is_ascii_whitespace() {
                    lookahead += 1;
                }

                if matches!(bytes.get(lookahead), Some(b'}') | Some(b']')) {
                    bytes[index] = b' ';
                }

                index += 1;
            }
            _ => index += 1,
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
