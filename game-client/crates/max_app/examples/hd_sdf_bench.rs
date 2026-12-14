//! SDF silhouette benchmark: `100+` unit sprites drawn through the SDF coverage
//! path versus the ordinary HD index-map silhouette path at the same scale
//! (`docs/graphics/sdf-pipeline-design.md` §4.3).
//!
//! Headless and self-contained: it resolves one committed field from the
//! runtime remaster root (run `sdfgen stage` first), builds the ×S index map of
//! the same frame from the field's hard coverage, and times both draws into the
//! same-size frame. The two outputs must be pixel-identical before the timing.
//!
//! ```sh
//! (cd qa/tools/sdfgen && cargo run --release -- stage)
//! cargo run -p max_app --no-default-features --release --example hd_sdf_bench -- \
//!     --scale 2 --units 108 --frames 30
//! ```
//!
//! The methodology is the one of `hd_frame_bench`: a release build, a warm-up
//! pass, the median of the measured frames, and the implied fps against the
//! 60 Hz budget. The SDF path is the **silhouette** mode (one uniform color):
//! the color pass samples the same field for coverage and the recolored index
//! map for the texel color, a superset of this cost.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use max_assets::remaster::{sdf_sprite_tag, RemasterCache, SdfField};
use max_assets::sprite::{decode_sprite, SpriteSheet};
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::hd_sprites::{
    HdIndexFrame, HdIndexMap, HdRecolorState, HdSdfFrame, HdSpriteBank, HdSpriteRenderer,
};
use max_render::palette::{
    BrightnessLut, Palette, TeamColors, FULL_BRIGHTNESS_LEVEL, PALETTE_BYTES, PALETTE_SIZE,
};
use max_render::render_scale::RenderScale;

const USAGE: &str = "\
Usage: hd_sdf_bench [options]

  --scale 2|4          HD presentation scale (default 2)
  --units N            unit sprites on the frame (default 108, the gate asks for 100+)
  --frames N           measured frames (default 30)
  --tag TAG            SDF field tag (default sdf_sprite_TANK_000_x1)
  --remaster-dir DIR   runtime remaster root (default <repo>/target/remaster)
  -h, --help           this help

The field must be staged into the remaster root first:
  (cd qa/tools/sdfgen && cargo run --release -- stage)
";

/// Silhouette color of the benchmark (the same for both paths).
const SILHOUETTE: Rgba = Rgba::rgb(90, 210, 120);

struct Options {
    scale: RenderScale,
    units: usize,
    frames: usize,
    tag: String,
    remaster_dir: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        let root = repository_root();
        Self {
            scale: RenderScale::Hd2,
            units: 108,
            frames: 30,
            tag: sdf_sprite_tag("TANK", 0),
            remaster_dir: root
                .map(|root| root.join("target/remaster"))
                .unwrap_or_else(|| PathBuf::from("target/remaster")),
        }
    }
}

fn repository_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;

    for candidate in [cwd.clone(), cwd.join("..")] {
        let candidate = candidate.canonicalize().unwrap_or(candidate);
        if candidate.join("game-client").is_dir() && candidate.join("game-assets").is_dir() {
            return Some(candidate);
        }
    }

    None
}

fn parse_args() -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "--scale" => {
                let value: u32 = args
                    .next()
                    .ok_or("--scale expects a number")?
                    .parse()
                    .map_err(|_| "--scale expects 2 or 4".to_string())?;
                options.scale = RenderScale::from_scale(value)
                    .filter(|scale| scale.is_hd())
                    .ok_or_else(|| format!("--scale expects 2 or 4, got {value}"))?;
            }
            "--units" => {
                options.units = args
                    .next()
                    .ok_or("--units expects a number")?
                    .parse()
                    .map_err(|_| "--units expects a number".to_string())?;
            }
            "--frames" => {
                options.frames = args
                    .next()
                    .ok_or("--frames expects a number")?
                    .parse()
                    .map_err(|_| "--frames expects a number".to_string())?;
            }
            "--tag" => {
                options.tag = args.next().ok_or("--tag expects a field tag")?;
            }
            "--remaster-dir" => {
                options.remaster_dir =
                    PathBuf::from(args.next().ok_or("--remaster-dir expects a directory")?);
            }
            other => return Err(format!("unknown option {other}")),
        }
    }

    Ok(Some(options))
}

/// A one-frame, one-pixel `MAX.RES` sprite body: the bank only needs the frame
/// count, the benchmark draws the HD index map / SDF field supplied directly.
fn one_pixel_sheet() -> SpriteSheet {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&6_u32.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&18_u32.to_le_bytes());
    bytes.extend_from_slice(&[0_u8, 1, 1, 0xFF]);

    decode_sprite(&bytes).expect("one-pixel sprite")
}

fn ramp_palette() -> Palette {
    let mut bytes = vec![0_u8; PALETTE_BYTES];

    for index in 0..PALETTE_SIZE {
        let value = (index % 64) as u8;
        bytes[index * 3] = value;
        bytes[index * 3 + 1] = value;
        bytes[index * 3 + 2] = value;
    }

    Palette::from_color_pal(&bytes).expect("ramp palette")
}

/// The exact ×`scale` nearest upscale of the field's hard coverage, as an HD
/// index map (payload `1` on every covered texel).
fn upscaled_index_frame(field: &SdfField, scale: u32) -> HdIndexFrame {
    let width = field.width() * scale;
    let height = field.height() * scale;
    let mut payload = vec![0_u8; (width * height) as usize];
    let mut coverage = vec![0_u8; (width * height) as usize];

    for y in 0..height {
        let source_y = (y / scale) as usize;
        for x in 0..width {
            let source_x = (x / scale) as usize;
            if field.distance()[source_y * field.width() as usize + source_x] >= 128 {
                let texel = y as usize * width as usize + x as usize;
                payload[texel] = 1;
                coverage[texel] = u8::MAX;
            }
        }
    }

    HdIndexFrame::new(
        HdIndexMap::from_indices(width, height, payload, coverage).expect("valid HD index map"),
        0,
        0,
    )
}

fn draw_ordinary(
    renderer: &HdSpriteRenderer<'_>,
    frame: &mut RgbaBuffer,
    anchors: &[(i32, i32)],
    zoom: u32,
) -> u64 {
    let mut drawn = 0_u64;

    for &anchor in anchors {
        drawn += u64::from(
            renderer
                .draw_frame_silhouette_scaled(frame, 0, anchor, zoom, SILHOUETTE)
                .drawn,
        );
    }

    drawn
}

/// The CPU reference of the SDF hard-threshold silhouette at `zoom` (the field
/// is authored at 1:1, so its destination size is `field · zoom / 64`).
fn draw_sdf_silhouette(
    frame: &mut RgbaBuffer,
    sdf: &HdSdfFrame,
    anchors: &[(i32, i32)],
    zoom: u32,
) -> u64 {
    let field = sdf.field();
    let width = i64::from(field.width());
    let height = i64::from(field.height());
    let zoom = i64::from(zoom.max(1));
    let destination_width = ((width * zoom + 63) / 64).max(1) as i32;
    let destination_height = ((height * zoom + 63) / 64).max(1) as i32;
    let (hotx, hoty) = sdf.hot_spot();
    let hotspot_x = (i64::from(hotx) * zoom).div_euclid(64) as i32;
    let hotspot_y = (i64::from(hoty) * zoom).div_euclid(64) as i32;
    let mut drawn = 0_u64;

    for &(anchor_x, anchor_y) in anchors {
        let origin_x = anchor_x - hotspot_x;
        let origin_y = anchor_y - hotspot_y;

        for y in 0..destination_height {
            let source_y = ((i64::from(y) * 64) / zoom).clamp(0, height - 1) as usize;
            let row = source_y * field.width() as usize;

            for x in 0..destination_width {
                let source_x = ((i64::from(x) * 64) / zoom).clamp(0, width - 1) as usize;

                if field.distance()[row + source_x] >= 128
                    && frame.set(origin_x + x, origin_y + y, SILHOUETTE)
                {
                    drawn += 1;
                }
            }
        }
    }

    drawn
}

fn mean(samples: &[f64]) -> f64 {
    if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f64>() / samples.len() as f64
    }
}

fn median(mut samples: Vec<f64>) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }

    samples.sort_by(f64::total_cmp);
    let mid = samples.len() / 2;

    if samples.len().is_multiple_of(2) {
        (samples[mid - 1] + samples[mid]) / 2.0
    } else {
        samples[mid]
    }
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hd_sdf_bench: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    if options.units == 0 || options.frames == 0 {
        eprintln!("hd_sdf_bench: --units and --frames must be positive");
        return ExitCode::from(2);
    }

    let cache = RemasterCache::open(&options.remaster_dir);
    let field = match cache.resolve_field(&options.tag) {
        Some(field) => field,
        None => {
            eprintln!(
                "hd_sdf_bench: no field `{}` in {} (run `sdfgen stage` first)",
                options.tag,
                options.remaster_dir.display()
            );
            return ExitCode::FAILURE;
        }
    };

    let scale = options.scale.scale();
    let zoom = 64 * scale;
    let index_frame = upscaled_index_frame(&field, scale);
    let sdf_frame = HdSdfFrame::new(field.clone(), 0, 0);
    let bank = HdSpriteBank::with_frames(
        one_pixel_sheet(),
        None,
        options.scale,
        vec![Some(index_frame)],
        vec![None],
    )
    .with_sdf_frames(vec![Some(sdf_frame.clone())]);
    let palette = ramp_palette();
    let brightness = BrightnessLut::build(&palette);
    let state = HdRecolorState::new(TeamColors::ALL[0], FULL_BRIGHTNESS_LEVEL);
    let renderer = HdSpriteRenderer::new(&bank, &palette, &brightness, state);

    let columns = 12_usize;
    let rows = options.units.div_ceil(columns);
    let unit_width = (field.width() * scale) as i32;
    let unit_height = (field.height() * scale) as i32;
    let spacing_x = unit_width + 8;
    let spacing_y = unit_height + 8;
    let frame_width = (columns as i32 * spacing_x).max(1) as u32;
    let frame_height = (rows as i32 * spacing_y).max(1) as u32;
    let mut anchors = Vec::with_capacity(options.units);

    for index in 0..options.units {
        let column = (index % columns) as i32;
        let row = (index / columns) as i32;
        anchors.push((column * spacing_x, row * spacing_y));
    }

    let mut ordinary = RgbaBuffer::new(frame_width, frame_height);
    let mut sdf = RgbaBuffer::new(frame_width, frame_height);

    // The invariant: the SDF hard threshold is the ordinary silhouette.
    let ordinary_drawn = draw_ordinary(&renderer, &mut ordinary, &anchors, zoom);
    let sdf_drawn = draw_sdf_silhouette(&mut sdf, &sdf_frame, &anchors, zoom);
    let pixels_equal = ordinary.pixels() == sdf.pixels();

    println!(
        "hd_sdf_bench: scale={} zoom={zoom} frame={frame_width}x{frame_height} units={} \
         field={}x{} tag={} remaster={}",
        options.scale.label(),
        options.units,
        field.width(),
        field.height(),
        options.tag,
        options.remaster_dir.display(),
    );
    println!(
        "hd_sdf_bench: ordinary_drawn={ordinary_drawn} sdf_drawn={sdf_drawn} pixels_equal={pixels_equal}"
    );

    if !pixels_equal {
        eprintln!("hd_sdf_bench: the SDF silhouette differs from the ordinary draw");
        return ExitCode::FAILURE;
    }

    // Warm-up: touch the caches/LUTs before the measured frames.
    for _ in 0..2 {
        ordinary.fill(Rgba::TRANSPARENT);
        draw_ordinary(&renderer, &mut ordinary, &anchors, zoom);
        sdf.fill(Rgba::TRANSPARENT);
        draw_sdf_silhouette(&mut sdf, &sdf_frame, &anchors, zoom);
    }

    let mut ordinary_samples = Vec::with_capacity(options.frames);
    let mut sdf_samples = Vec::with_capacity(options.frames);

    for frame in 0..options.frames {
        let mut measure_ordinary = || {
            let started = Instant::now();
            ordinary.fill(Rgba::TRANSPARENT);
            draw_ordinary(&renderer, &mut ordinary, &anchors, zoom);
            started.elapsed().as_secs_f64() * 1000.0
        };
        let mut measure_sdf = || {
            let started = Instant::now();
            sdf.fill(Rgba::TRANSPARENT);
            draw_sdf_silhouette(&mut sdf, &sdf_frame, &anchors, zoom);
            started.elapsed().as_secs_f64() * 1000.0
        };

        // Alternate the order so a warmed cache favours neither path.
        if frame.is_multiple_of(2) {
            ordinary_samples.push(measure_ordinary());
            sdf_samples.push(measure_sdf());
        } else {
            sdf_samples.push(measure_sdf());
            ordinary_samples.push(measure_ordinary());
        }
    }

    let ordinary_mean = mean(&ordinary_samples);
    let sdf_mean = mean(&sdf_samples);
    let ordinary_median = median(ordinary_samples);
    let sdf_median = median(sdf_samples);
    let budget_ms = 1000.0 / 60.0;
    let fps = |ms: f64| if ms > 0.0 { 1000.0 / ms } else { 0.0 };
    let ratio = if ordinary_median > 0.0 {
        sdf_median / ordinary_median
    } else {
        0.0
    };

    println!(
        "HD-SDF-BENCH mode=ordinary units={} frames={} median_ms={ordinary_median:.2} \
         mean_ms={ordinary_mean:.2} fps={:.1} budget60={:.1}%",
        options.units,
        options.frames,
        fps(ordinary_median),
        ordinary_median / budget_ms * 100.0
    );
    println!(
        "HD-SDF-BENCH mode=sdf units={} frames={} median_ms={sdf_median:.2} mean_ms={sdf_mean:.2} \
         fps={:.1} budget60={:.1}%",
        options.units,
        options.frames,
        fps(sdf_median),
        sdf_median / budget_ms * 100.0
    );
    println!(
        "HD-SDF-BENCH sdf_vs_ordinary ratio={ratio:.3} verdict={}",
        if ratio <= 1.0 { "ok" } else { "SLOWER" }
    );

    if ratio > 1.0 {
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
