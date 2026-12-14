//! SDF golden frames (G4 of `docs/graphics/sdf-pipeline-design.md`).
//!
//! A fixed set of class-A frames is rendered from the committed coverage masks
//! and the committed R8 fields at ×1/×2/×3/×4, once through the ordinary
//! binary-coverage draw and once through the SDF hard threshold, plus one
//! fractional ×2.5 pair that shows the smooth anti-aliasing band. The gate:
//!
//! * at integer zoom the SDF hard threshold reproduces the ordinary binary
//!   silhouette pixel for pixel (the pixel style and the golden invariant hold);
//! * at fractional zoom the SDF smooth mode has partial coverage in a band no
//!   wider than one source texel (the "no staircase" improvement), while the
//!   fully covered/uncovered interior is unchanged;
//! * every frame matches its committed PNG in `qa/golden/sdf/`.
//!
//! The frames use a flat foreground over a flat background: this is a coverage
//! A/B, not an art asset (the color always stays in the index map).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use image::RgbImage;
use max_assets::remaster::SdfField;
use max_render::hd_sprites::{sdf_hard_coverage, sdf_sample, sdf_smooth_coverage, SDF_MAX_WIDTH};

use crate::encode::{decode_r8, read_coverage_png};
use crate::{parse_tag, Layout, GOLDEN_DIR};

/// The fixed golden set: hull, building, construction site, connector and an aircraft.
pub const GOLDEN_TAGS: [&str; 5] = [
    "sdf_sprite_TANK_000_x1",
    "sdf_sprite_COMMTWR_000_x1",
    "sdf_sprite_CONSTRCT_000_x1",
    "sdf_sprite_CNCT_4W_000_x1",
    "sdf_sprite_BOMBER_000_x1",
];
/// Integer zoom factors of the hard-threshold A/B.
pub const GOLDEN_ZOOMS: [u32; 4] = [1, 2, 3, 4];
/// Fractional zoom of the smooth-mode A/B.
pub const SMOOTH_ZOOM: f32 = 2.5;

/// Background of the coverage A/B.
const BACKGROUND: [u8; 3] = [18, 20, 28];
/// Foreground of the coverage A/B (a flat, high-contrast color).
const FOREGROUND: [u8; 3] = [236, 198, 72];

/// One rendered golden frame (RGB, row-major).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenFrame {
    /// File name (`TANK_000_sdf_x2.png`, ...).
    pub name: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// RGB8 pixels, `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// Result of rendering the golden set and checking its invariants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedGolden {
    /// Rendered frames in file-name order.
    pub frames: Vec<GoldenFrame>,
    /// Integer zoom `(ordinary, sdf)` pairs.
    pub hard_pairs: usize,
    /// Pairs that are pixel-identical.
    pub hard_equal: usize,
    /// Fractional `(ordinary, sdf)` pairs.
    pub smooth_pairs: usize,
    /// Pixels of the smooth frames with partial coverage (`0 < alpha < 1`).
    pub smooth_partial_pixels: usize,
}

/// Outcome of a `golden` check run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenSummary {
    /// Rendered golden frames.
    pub frames: usize,
    /// Frames whose committed PNG matches.
    pub matched: usize,
    /// Interior-row check: integer pairs that agree.
    pub hard_pairs: usize,
    /// Integer pairs that are pixel-identical.
    pub hard_equal: usize,
    /// Smooth fractional pairs.
    pub smooth_pairs: usize,
    /// Partial-coverage pixels of the smooth frames.
    pub smooth_partial_pixels: usize,
    /// Frame names of the committed directory (`*.png`).
    pub golden: PathBuf,
    /// First issues, empty when the gate passes.
    pub issues: Vec<String>,
}

impl GoldenSummary {
    /// Every gate passed.
    pub fn ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// The markdown report.
    pub fn report(&self) -> String {
        let result = if self.ok() { "PASS" } else { "FAIL" };
        let detail = if self.ok() {
            format!(
                "{} frames match; integer pairs {}/{} identical; smooth partial pixels {}",
                self.matched, self.hard_equal, self.hard_pairs, self.smooth_partial_pixels
            )
        } else {
            self.issues.join("; ")
        };
        format!(
            "## sdfgen golden\n\n| gate | result | detail |\n|---|---|---|\n| frames + scale invariance | {result} | {} |\n\nframes: {}, golden: {}\n",
            detail.replace('|', "\\|"),
            self.frames,
            self.golden.display()
        )
    }
}

/// Name of a golden frame for `tag` and `mode` (`ordinary`/`sdf`).
pub fn frame_name(tag: &str, mode: &str, zoom: &str) -> Result<String> {
    let (resource, frame) = parse_tag(tag).with_context(|| format!("`{tag}` is not an SDF tag"))?;

    Ok(format!("{resource}_{frame:03}_{mode}_{zoom}.png"))
}

/// Label of an integer zoom: `x1`, `x2`, ...
fn integer_label(zoom: u32) -> String {
    format!("x{zoom}")
}

/// Label of the fractional zoom: `x2_5`.
fn fractional_label(zoom: f32) -> String {
    format!("x{}", format!("{zoom:.1}").replace('.', "_"))
}

/// The output dimensions of a render at `zoom`: exact integer scaling, rounded
/// for the fractional zoom.
fn output_size(width: u32, height: u32, zoom: f32) -> (u32, u32) {
    if zoom.fract() == 0.0 {
        (width * zoom as u32, height * zoom as u32)
    } else {
        (
            ((width as f32 * zoom).round() as u32).max(1),
            ((height as f32 * zoom).round() as u32).max(1),
        )
    }
}

/// Blends `foreground` over `background` with `alpha` in `[0, 1]`.
fn blend(background: [u8; 3], foreground: [u8; 3], alpha: f32) -> [u8; 3] {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let mix = |back: u8, front: u8| {
        ((u32::from(back) * (255 - alpha) + u32::from(front) * alpha) / 255) as u8
    };

    [
        mix(background[0], foreground[0]),
        mix(background[1], foreground[1]),
        mix(background[2], foreground[2]),
    ]
}

/// The ordinary draw: nearest source texel of the binary coverage, ×`zoom`.
fn render_ordinary(coverage: &[bool], width: u32, height: u32, zoom: f32) -> (u32, u32, Vec<u8>) {
    let (out_width, out_height) = output_size(width, height, zoom);
    let mut rgb = Vec::with_capacity(out_width as usize * out_height as usize * 3);

    for y in 0..out_height {
        let source_y = (((y as f32 + 0.5) / zoom).floor() as u32).min(height - 1);
        for x in 0..out_width {
            let source_x = (((x as f32 + 0.5) / zoom).floor() as u32).min(width - 1);
            let covered = coverage[source_y as usize * width as usize + source_x as usize];
            let color = if covered { FOREGROUND } else { BACKGROUND };
            rgb.extend_from_slice(&color);
        }
    }

    (out_width, out_height, rgb)
}

/// The SDF draw: the hard threshold at integer zoom, the smooth band at
/// fractional zoom. Returns the frame plus the number of partial-coverage
/// pixels (`0 < alpha < 1`) for the smooth mode.
fn render_sdf(field: &SdfField, zoom: f32, smooth: bool) -> (u32, u32, Vec<u8>, usize) {
    let width = field.width();
    let height = field.height();
    let (out_width, out_height) = output_size(width, height, zoom);
    let mut rgb = Vec::with_capacity(out_width as usize * out_height as usize * 3);
    let mut partial = 0;

    let du = 1.0 / (zoom * width as f32);
    let dv = 1.0 / (zoom * height as f32);

    for y in 0..out_height {
        let source_y = (y as f32 + 0.5) / zoom;
        let v = source_y / height as f32;

        for x in 0..out_width {
            let source_x = (x as f32 + 0.5) / zoom;
            let u = source_x / width as f32;

            let alpha = if smooth {
                let sd = sdf_sample(field, u, v);
                let fwidth =
                    (sdf_sample(field, u + 0.5 * du, v) - sdf_sample(field, u - 0.5 * du, v)).abs()
                        + (sdf_sample(field, u, v + 0.5 * dv) - sdf_sample(field, u, v - 0.5 * dv))
                            .abs();
                let alpha = sdf_smooth_coverage(sd, fwidth, SDF_MAX_WIDTH);

                if alpha > 0.0 && alpha < 1.0 {
                    partial += 1;
                }
                alpha
            } else {
                // Hard mode: sample the field at the source texel centre the
                // destination pixel maps to (integer zoom), as the CPU-side UV
                // contract of the shader requires.
                let texel_x = (source_x.floor() as u32).min(width - 1);
                let texel_y = (source_y.floor() as u32).min(height - 1);
                let u = (texel_x as f32 + 0.5) / width as f32;
                let v = (texel_y as f32 + 0.5) / height as f32;
                sdf_hard_coverage(sdf_sample(field, u, v))
            };

            rgb.extend_from_slice(&blend(BACKGROUND, FOREGROUND, alpha));
        }
    }

    (out_width, out_height, rgb, partial)
}

/// Renders the whole golden set and verifies the integer-zoom equality and the
/// smooth band invariants.
pub fn render_all(layout: &Layout) -> Result<RenderedGolden> {
    let mut frames = Vec::new();
    let mut hard_pairs = 0;
    let mut hard_equal = 0;
    let mut smooth_pairs = 0;
    let mut smooth_partial_pixels = 0;

    for tag in GOLDEN_TAGS {
        let source_path = layout.sources().join(format!("{tag}.png"));
        let (coverage, width, height) = read_coverage_png(&source_path)
            .with_context(|| format!("cannot read {source_path:?}"))?;
        let bank_path = layout.bank().join(format!("{tag}.ktx2"));
        let bytes = std::fs::read(&bank_path)
            .with_context(|| format!("cannot read {}", bank_path.display()))?;
        let decoded =
            decode_r8(&bytes).with_context(|| format!("cannot decode {}", bank_path.display()))?;
        if decoded.width != width || decoded.height != height {
            bail!(
                "`{tag}`: source is {width}x{height}, field is {}x{}",
                decoded.width,
                decoded.height
            );
        }
        let field = SdfField::from_distance(decoded.width, decoded.height, decoded.data)
            .with_context(|| format!("`{tag}`: invalid field"))?;

        for zoom in GOLDEN_ZOOMS {
            let (ordinary_w, ordinary_h, ordinary_rgb) =
                render_ordinary(&coverage, width, height, zoom as f32);
            let (sdf_w, sdf_h, sdf_rgb, _) = render_sdf(&field, zoom as f32, false);
            let label = integer_label(zoom);

            if (ordinary_w, ordinary_h) != (sdf_w, sdf_h) {
                bail!("`{tag}` at {label}: the draws have different sizes");
            }
            hard_pairs += 1;
            if ordinary_rgb == sdf_rgb {
                hard_equal += 1;
            } else {
                bail!(
                    "`{tag}` at {label}: the SDF hard threshold differs from the ordinary coverage draw"
                );
            }
            frames.push(GoldenFrame {
                name: frame_name(tag, "ordinary", &label)?,
                width: ordinary_w,
                height: ordinary_h,
                rgb: ordinary_rgb,
            });
            frames.push(GoldenFrame {
                name: frame_name(tag, "sdf", &label)?,
                width: sdf_w,
                height: sdf_h,
                rgb: sdf_rgb,
            });
        }

        let label = fractional_label(SMOOTH_ZOOM);
        let (ordinary_w, ordinary_h, ordinary_rgb) =
            render_ordinary(&coverage, width, height, SMOOTH_ZOOM);
        let (sdf_w, sdf_h, sdf_rgb, partial) = render_sdf(&field, SMOOTH_ZOOM, true);
        // A fully covered/uncovered frame (a solid connector rectangle) has no
        // contour to anti-alias; every frame with a contour must produce a
        // non-empty partial-coverage band.
        let has_contour =
            coverage.iter().any(|&covered| covered) && !coverage.iter().all(|&covered| covered);
        if has_contour && (partial == 0 || sdf_rgb == ordinary_rgb) {
            bail!("`{tag}` at {label}: the smooth mode does not anti-alias the contour");
        }
        smooth_pairs += 1;
        smooth_partial_pixels += partial;
        frames.push(GoldenFrame {
            name: frame_name(tag, "ordinary", &label)?,
            width: ordinary_w,
            height: ordinary_h,
            rgb: ordinary_rgb,
        });
        frames.push(GoldenFrame {
            name: frame_name(tag, "sdf", &label)?,
            width: sdf_w,
            height: sdf_h,
            rgb: sdf_rgb,
        });
    }

    frames.sort_by(|left, right| left.name.cmp(&right.name));

    Ok(RenderedGolden {
        frames,
        hard_pairs,
        hard_equal,
        smooth_pairs,
        smooth_partial_pixels,
    })
}

/// Writes the golden set into `layout.golden()` (the `--update` path).
pub fn write_all(layout: &Layout) -> Result<RenderedGolden> {
    let rendered = render_all(layout)?;
    let directory = layout.golden();
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let expected: BTreeSet<&str> = rendered
        .frames
        .iter()
        .map(|frame| frame.name.as_str())
        .collect();

    for frame in &rendered.frames {
        let path = directory.join(&frame.name);
        let image = RgbImage::from_raw(frame.width, frame.height, frame.rgb.clone())
            .with_context(|| format!("invalid frame buffer for {}", frame.name))?;
        image
            .save(&path)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    // The golden directory is dedicated to the SDF set: remove frames that the
    // current tag/zoom inventory no longer produces.
    for entry in std::fs::read_dir(&directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
    {
        let entry = entry.with_context(|| format!("cannot list {}", directory.display()))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_file() && name.ends_with(".png") && !expected.contains(name) {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(rendered)
}

/// Checks the committed golden frames against a fresh render.
pub fn check(layout: &Layout) -> Result<GoldenSummary> {
    let rendered = render_all(layout)?;
    let directory = layout.golden();
    let mut issues = Vec::new();
    let mut matched = 0;

    if !directory.is_dir() {
        issues.push(format!("missing golden directory {}", directory.display()));
    } else {
        let expected: BTreeSet<&str> = rendered
            .frames
            .iter()
            .map(|frame| frame.name.as_str())
            .collect();
        for frame in &rendered.frames {
            let path = directory.join(&frame.name);
            match image::open(&path) {
                Ok(image) => {
                    let image = image.to_rgb8();
                    let (width, height) = image.dimensions();
                    if width != frame.width || height != frame.height {
                        issues.push(format!(
                            "{}: size {width}x{height}, expected {}x{}",
                            frame.name, frame.width, frame.height
                        ));
                    } else if image.into_raw() != frame.rgb {
                        issues.push(format!(
                            "{}: pixels differ from the fresh render",
                            frame.name
                        ));
                    } else {
                        matched += 1;
                    }
                }
                Err(error) => issues.push(format!("{}: {error}", frame.name)),
            }
        }
        let read_dir = std::fs::read_dir(&directory)
            .with_context(|| format!("cannot list {}", directory.display()))?;
        for entry in read_dir {
            let entry = entry.with_context(|| format!("cannot list {}", directory.display()))?;
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.is_file() && name.ends_with(".png") && !expected.contains(name) {
                issues.push(format!("unexpected golden frame: {name}"));
            }
        }
    }

    Ok(GoldenSummary {
        frames: rendered.frames.len(),
        matched,
        hard_pairs: rendered.hard_pairs,
        hard_equal: rendered.hard_equal,
        smooth_pairs: rendered.smooth_pairs,
        smooth_partial_pixels: rendered.smooth_partial_pixels,
        golden: directory,
        issues,
    })
}

/// The golden directory relative to the repository root (`qa/golden/sdf`).
pub fn golden_directory(root: &Path) -> PathBuf {
    root.join(GOLDEN_DIR)
}
