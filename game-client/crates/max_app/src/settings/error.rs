//! Settings errors and their user-facing messages.
//!
//! Split from `settings` under HR-2.2; behaviour-neutral.

use super::*;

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
    /// `display.filter` names an unsupported presentation filter.
    #[error(
        "display.filter: unsupported presentation filter {value}; supported values are \
         \"nearest\" (default) and \"linear\""
    )]
    UnsupportedFilter {
        /// The rejected value.
        value: String,
    },
    /// `display.widescreen` is neither a boolean nor `"auto"`.
    #[error(
        "display.widescreen: unsupported value {value}; supported values are false, true \
         and \"auto\""
    )]
    UnsupportedWidescreen {
        /// The rejected value.
        value: String,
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
    /// The CLI multiplier is unsupported (delegated to the presentation switch).
    #[error(transparent)]
    Presentation(#[from] PresentationModeError),
}
