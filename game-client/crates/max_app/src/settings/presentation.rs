//! Presentation settings resolution: CLI overrides and the settings file.
//!
//! Split from `settings` under HR-2.2; behaviour-neutral.

use super::*;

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
    /// `--filter nearest|linear`: the filter of the final swapchain blit
    /// (`widescreen-and-filter-design.md` §F2).
    pub filter: Option<PresentationFilter>,
    /// `--widescreen [off|on|auto]`: the wide tactical map switch.
    pub widescreen: Option<WidescreenSetting>,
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
    /// The filter of the final swapchain blit at `k >= 1`: `nearest` (default)
    /// or the opt-in `linear` (the `k < 1` downscale stays linear regardless).
    pub filter: PresentationFilter,
    /// The wide tactical map switch (model W1; the default is off).
    pub widescreen: WidescreenSetting,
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

    // The presentation filter and the widescreen switch follow the same
    // priority (`CLI > file > default`) and are presentation-only: they do not
    // touch the simulation, the snapshot/CRC or the golden 1:1 frame.
    let filter = cli
        .filter
        .or(settings.display.filter)
        .unwrap_or(PresentationFilter::Nearest);
    let widescreen = cli
        .widescreen
        .or(settings.display.widescreen)
        .unwrap_or(WidescreenSetting::Off);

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
        filter,
        widescreen,
    })
}

/// Presentation mode of a render scale: `S = 1` is the historical pipeline.
pub(crate) const fn presentation_mode(render_scale: RenderScale) -> PresentationMode {
    if render_scale.is_hd() {
        PresentationMode::Hd
    } else {
        PresentationMode::PixelPerfect
    }
}
