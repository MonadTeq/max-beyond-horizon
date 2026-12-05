//! The command line of the GPU AA/bloom gate: one option struct and its
//! parser.
//!
//! Split from `gpu_aa` under HR-2.2; behaviour-neutral.

use super::*;

use max_render::bloom::BloomSettings;
use max_render::render_scale::AaMode;

/// The parsed command line of the gate.
///
/// Every default is the one the example always had: `--frames` absent means
/// interactive, `--aa` defaults to FXAA (the launch default of the game), the
/// glow is off and the probe runs at the presentation scale of
/// [`SCALE`].
pub(crate) struct Options {
    /// Frames to present; `0` — interactive.
    pub(crate) frames: u32,
    /// Requested anti-aliasing mode.
    pub(crate) aa: AaMode,
    /// Requested adapter class.
    pub(crate) adapter: GpuAdapterClass,
    /// Run the performance bench instead of the gate.
    pub(crate) bench: bool,
    /// Render scale `S` of the probe (`1`, `2` or `4`).
    pub(crate) scale: u32,
    /// Dump the presented frame to this PPM path.
    pub(crate) dump: Option<String>,
    /// Real captured frame replacing the synthetic one.
    pub(crate) frame_path: Option<String>,
    /// Run the mask-region A/B gate.
    pub(crate) frame_ab: bool,
    /// The factory-light glow of `bloom-design.md`.
    pub(crate) bloom: BloomSettings,
}

impl Options {
    /// Parses the arguments (without the program name); `Err` is the message to
    /// print when the command line cannot be used.
    pub(crate) fn parse(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut frames = 0u32;
        let mut aa = AaMode::Fxaa;
        let mut adapter = GpuAdapterClass::HighPerformance;
        let mut bench = false;
        let mut scale = SCALE.scale();
        let mut dump: Option<String> = None;
        // Real-frame manual gate: a captured P6 PPM replaces the synthetic frame;
        // `--ab` runs the pixel A/B of the glow against the mask regions.
        let mut frame_path: Option<String> = None;
        let mut frame_ab = false;
        // The factory-light glow of `bloom-design.md`: off by default (the launch
        // default of the game), `--bloom on` exercises the chain.
        let mut bloom = BloomSettings::off();
        let mut args = args;

        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--frames" => {
                    frames = args
                        .next()
                        .and_then(|value| value.parse::<u32>().ok())
                        .unwrap_or(0);
                }
                "--dump" => {
                    dump = Some(args.next().unwrap_or_else(|| "gpu_aa.ppm".to_string()));
                }
                "--frame" => {
                    frame_path = Some(args.next().unwrap_or_default());
                }
                "--ab" => frame_ab = true,
                "--aa" => {
                    let value = args.next().unwrap_or_else(|| "fxaa".to_string());

                    aa = AaMode::parse_flag(&value).map_err(|error| error.to_string())?;
                }
                "--bloom" => {
                    let value = args.next().unwrap_or_else(|| "on".to_string());

                    bloom = bloom.with_enabled(
                        BloomSettings::parse_flag(&value).map_err(|error| error.to_string())?,
                    );
                }
                "--bloom-intensity" => {
                    let value = args.next().unwrap_or_default();

                    match value
                        .parse::<u8>()
                        .ok()
                        .and_then(|percent| BloomSettings::on(percent, bloom.radius))
                    {
                        Some(settings) => bloom = settings,
                        None => {
                            return Err(format!("--bloom-intensity expects 0..=100, got {value}"));
                        }
                    }
                }
                "--bloom-radius" => {
                    let value = args.next().unwrap_or_default();

                    match value
                        .parse::<u8>()
                        .ok()
                        .and_then(|radius| BloomSettings::on(bloom.intensity_percent, radius))
                    {
                        Some(settings) => bloom = settings,
                        None => {
                            return Err(format!("--bloom-radius expects 1..=4, got {value}"));
                        }
                    }
                }
                "--scale" => {
                    let value = args.next().unwrap_or_default();

                    scale = match value.parse::<u32>() {
                        Ok(scale) if RenderScale::from_scale(scale).is_some() => scale,
                        _ => {
                            return Err(format!("--scale expects 1, 2 or 4, got {value}"));
                        }
                    };
                }
                "--adapter" => {
                    let value = args.next().unwrap_or_else(|| "high".to_string());

                    adapter = match GpuAdapterClass::parse(&value) {
                        Some(adapter) => adapter,
                        None => {
                            return Err(format!(
                                "--adapter expects high-performance or low-power, got {value}"
                            ));
                        }
                    };
                }
                "--bench" => bench = true,
                other => {
                    return Err(format!("неизвестная опция {other}"));
                }
            }
        }

        Ok(Self {
            frames,
            aa,
            adapter,
            bench,
            scale,
            dump,
            frame_path,
            frame_ab,
            bloom,
        })
    }
}
