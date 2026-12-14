//! Command line of the GPU sprite-pass gate.

use super::*;

/// The parsed command line of the example.
pub(crate) struct Options {
    /// Presentation scale `S` (`2` or `4`).
    pub(crate) scale: u32,
    /// Camera zoom; `None` selects the default of the mode.
    pub(crate) zoom: Option<u32>,
    /// Unit count; `None` selects the default of the mode.
    pub(crate) units: Option<usize>,
    /// Dump the rendered frames to this PPM path.
    pub(crate) dump: Option<String>,
    /// Write the fractional A/B PNGs (`ordinary.png`, `sdf.png`, `diff.png`)
    /// into this directory.
    pub(crate) png_dir: Option<String>,
    /// Run the GPU-vs-CPU performance bench.
    pub(crate) bench: bool,
    /// Fractional-zoom smoothing gate instead of the integer A/B.
    pub(crate) fractional: bool,
    /// Soak frame count (`0` = no soak).
    pub(crate) soak: u32,
    /// Measured frames of the performance bench.
    pub(crate) samples: u32,
    /// Requested adapter class.
    pub(crate) adapter: GpuAdapterClass,
    /// Presentation upscale mode of the SDF colour pass (`none`/`scalefx`).
    pub(crate) upscale: SpriteUpscale,
}

const USAGE: &str = "\
Usage: gpu_sprites [options]

  --scale 2|4          HD presentation scale (default 2)
  --zoom N             camera zoom (default 64*S; fractional mode default 160)
  --units N            unit count (default 12; bench default 108)
  --fractional         run the fractional smooth-band gate (P6)
  --bench              run the GPU-vs-CPU performance bench (P7)
  --samples N          measured bench frames (default 30)
  --soak N             present N frames of the scene without stopping
  --dump PATH          write the GPU frame (and its CPU reference) as PPM
  --png-dir DIR        write the fractional A/B PNGs (default: <repo>/qa/out/gpu-sprites-ab)
  --adapter high|low   Vulkan adapter class (default high)
  --upscale none|scalefx  sprite colour upscaler (default none; P2 gate)
";

/// The default directory of the fractional A/B PNGs: the repository's
/// `qa/out/gpu-sprites-ab` (the crate lives under `game-client/crates/max_render`).
fn default_png_dir() -> Option<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)?;

    Some(
        root.join("qa")
            .join("out")
            .join("gpu-sprites-ab")
            .to_string_lossy()
            .into_owned(),
    )
}

impl Options {
    /// Parses the arguments (without the program name); `Ok(None)` after
    /// printing the help text.
    pub(crate) fn parse(args: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut scale = 2_u32;
        let mut zoom = None;
        let mut units = None;
        let mut dump = None;
        let mut png_dir = default_png_dir();
        let mut bench = false;
        let mut fractional = false;
        let mut soak = 0_u32;
        let mut samples = 30_u32;
        let mut adapter = GpuAdapterClass::HighPerformance;
        let mut upscale = SpriteUpscale::None;
        let mut args = args;

        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => {
                    print!("{USAGE}");
                    return Ok(None);
                }
                "--scale" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--scale expects a number".to_string())?;
                    scale = match value.parse::<u32>() {
                        Ok(value) if matches!(value, 2 | 4) => value,
                        _ => return Err(format!("--scale expects 2 or 4, got {value}")),
                    };
                }
                "--zoom" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--zoom expects a number".to_string())?;
                    zoom = Some(
                        value
                            .parse::<u32>()
                            .map_err(|_| "--zoom expects a positive integer".to_string())?
                            .max(1),
                    );
                }
                "--units" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--units expects a number".to_string())?;
                    units = Some(
                        value
                            .parse::<usize>()
                            .map_err(|_| "--units expects a positive integer".to_string())?
                            .max(1),
                    );
                }
                "--dump" => {
                    dump = Some(args.next().unwrap_or_else(|| "gpu_sprites.ppm".to_string()));
                }
                "--png-dir" => {
                    png_dir = Some(
                        args.next()
                            .ok_or_else(|| "--png-dir expects a directory".to_string())?,
                    );
                }
                "--bench" => bench = true,
                "--fractional" => fractional = true,
                "--samples" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--samples expects a number".to_string())?;
                    samples = value
                        .parse::<u32>()
                        .map_err(|_| "--samples expects a positive integer".to_string())?
                        .max(1);
                }
                "--soak" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--soak expects a frame count".to_string())?;
                    soak = value
                        .parse::<u32>()
                        .map_err(|_| "--soak expects a positive integer".to_string())?;
                }
                "--adapter" => {
                    let value = args.next().unwrap_or_else(|| "high".to_string());
                    adapter = GpuAdapterClass::parse(&value)
                        .ok_or_else(|| format!("--adapter expects high or low, got {value}"))?;
                }
                "--upscale" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--upscale expects none or scalefx".to_string())?;
                    upscale = SpriteUpscale::parse_flag(&value)
                        .ok_or_else(|| format!("--upscale expects none or scalefx, got {value}"))?;
                }
                other => return Err(format!("unknown option {other}")),
            }
        }

        Ok(Some(Self {
            scale,
            zoom,
            units,
            dump,
            png_dir,
            bench,
            fractional,
            soak,
            samples,
            adapter,
            upscale,
        }))
    }
}
