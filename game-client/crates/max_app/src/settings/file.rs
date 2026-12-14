//! The settings file schema and its JSON presentation conversions.
//!
//! Split from `settings` under HR-2.2; behaviour-neutral.

use super::*;

/// Settings file as deserialized from JSONC (raw values).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SettingsFile {
    #[serde(default)]
    display: DisplayFile,
    #[serde(default)]
    window: WindowFile,
    /// The `llm` section: a `SlotProviders` document (default provider plus
    /// per-slot overrides, N11). Absent — no LLM document is configured.
    #[serde(default)]
    llm: Option<SlotProviders>,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DisplayFile {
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
    /// `display.filter`: `"nearest"` / `"linear"` (a number is a launch error).
    #[serde(default)]
    filter: Option<FilterFileValue>,
    /// `display.widescreen`: `false` / `true` / `"auto"`.
    #[serde(default)]
    widescreen: Option<WidescreenFileValue>,
}

/// `display.filter` as written in the file: a name (a number is reported as an
/// error, not accepted).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum FilterFileValue {
    Name(String),
    Number(i64),
}

impl std::fmt::Display for FilterFileValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
        }
    }
}

/// `display.widescreen` as written in the file: a boolean or the `"auto"` (or
/// `"on"`/`"off"`) token.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum WidescreenFileValue {
    Bool(bool),
    Name(String),
}

impl std::fmt::Display for WidescreenFileValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(value) => write!(f, "{value}"),
            Self::Name(value) => write!(f, "{value}"),
        }
    }
}

/// `display.bloom` as written in the file: a token, a boolean or a number (the
/// last two are reported as errors, not accepted).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum BloomFileValue {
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
pub(crate) enum AaFileValue {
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
pub(crate) struct WindowFile {
    #[serde(default)]
    scale: Option<u32>,
    #[serde(default)]
    fullscreen: Option<bool>,
}

impl SettingsFile {
    pub(crate) fn into_settings(self) -> Result<Settings, SettingsError> {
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
        let filter = self
            .display
            .filter
            .map(|value| {
                PresentationFilter::parse_flag(&value.to_string()).map_err(|_| {
                    SettingsError::UnsupportedFilter {
                        value: value.to_string(),
                    }
                })
            })
            .transpose()?;
        let widescreen = self
            .display
            .widescreen
            .map(|value| {
                WidescreenSetting::parse_flag(&value.to_string()).ok_or_else(|| {
                    SettingsError::UnsupportedWidescreen {
                        value: value.to_string(),
                    }
                })
            })
            .transpose()?;

        // The `llm` document is validated here rather than by the derived
        // `Deserialize`: a hand-edited endpoint/model must be a visible launch error,
        // not a silent default (the same rule as the display section).
        if let Some(llm) = &self.llm {
            llm.validate()?;
        }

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
                filter,
                widescreen,
            },
            window: WindowSettings {
                scale: window_scale,
                fullscreen: self.window.fullscreen,
            },
            llm: self.llm,
        })
    }
}

/// `display.scale` → [`RenderScale`] (`1`, `2`, `4`).
pub(crate) fn render_scale_from_multiplier(value: u32) -> Result<RenderScale, SettingsError> {
    RenderScale::from_scale(value).ok_or(SettingsError::UnsupportedScale { value })
}

/// `window.scale`: `0` — fit the desktop, otherwise `1..=MAX_SCALE`.
pub(crate) fn window_scale_from_file(value: u32) -> Result<Option<u32>, SettingsError> {
    match value {
        0 => Ok(None),
        1..=MAX_SCALE => Ok(Some(value)),
        value => Err(SettingsError::WindowScale {
            value,
            max: MAX_SCALE,
        }),
    }
}
