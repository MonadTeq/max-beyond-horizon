//! `preview` and `quantize`: the external-AI half of Phase 1.
//!
//! The plan's §3 has two steps that must not be conflated:
//!
//! 1. **Preview export** — the index map is rendered through the palette
//!    (identity LUT, full brightness) into an ordinary RGBA picture. This is what
//!    an AI upscaler (Real-ESRGAN on the unit frames, or any other experiment) is
//!    allowed to see: it has no access to the palette indices.
//!    The default export is **flattened onto opaque magenta** ([`Background`]):
//!    Real-ESRGAN is a three-channel model, and a transparent background reads as
//!    black to it, which is what made the Phase 1 result hallucinate. `--background
//!    NONE` restores the straight RGBA export. The silhouette is not taken from
//!    the picture in either case.
//! 2. **Quantization** — the AI picture comes back at `×2`/`×4` and is mapped to
//!    the source frame's **own** index set, with the original silhouette as
//!    coverage and a deterministic tie-break. Error diffusion is off by default.
//!    Texels outside that silhouette — the whole magenta field included — are
//!    skipped before they can become an index.
//!
//! The output of `quantize` is a normal bank source (`<tag>.png` with `R` =
//! palette index, `A` = coverage), so the same `encode`/`check` gates apply. Nothing
//! here runs an AI model: the tool is deterministic and the owner's acceptor is the
//! only source of an AI picture.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::background::Background;
use crate::bank::{sprite_tag, ArtBank};
use crate::data::GameData;
use crate::png;
use crate::render::tag_selected;
use crate::scale::{preview_rgba, quantize_external};
use crate::sprites::resource_table;

/// Default preview directory (`target/ai-preview`).
pub const PREVIEW_DIR: &str = "target/ai-preview";
/// Default quantized-output directory (`target/art-bank-quantized`).
pub const QUANTIZED_DIR: &str = "target/art-bank-quantized";

/// What `preview` exported.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreviewSummary {
    /// `sources_x<S>` directory written.
    pub directory: PathBuf,
    /// One count per presentation scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Background the frames were flattened onto.
    pub background: Background,
    /// Frames skipped because no `--only` pattern matched their tag.
    pub filtered: usize,
}

/// What `quantize` accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuantizeSummary {
    /// Output directory (`<out>/sources_x<S>`).
    pub directory: PathBuf,
    /// One count per presentation scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Input pictures skipped because their tag is not a unit sprite.
    pub skipped: usize,
    /// Error diffusion was requested (`false` by default).
    pub error_diffusion: bool,
}

/// Writes the RGBA preview of every unit sprite frame for every target `scale`.
///
/// The preview is at the **source** resolution (the AI upscaler is what produces
/// the `×S` output), while the file name carries the target scale
/// (`unit_sprite_TANK_000_x2.png`): `quantize` reads the scale from the tag and
/// checks that the AI picture is exactly `×S` of the source frame.
///
/// The file name is the manifest tag, so an AI tool can be run directory-wide and
/// the result keeps the association. The preview is the identity LUT at full
/// brightness — exactly the picture the palette produces, with no team or cycle.
///
/// `background` flattens every frame onto a solid fill before it is written
/// (default [`Background::Magenta`]). An external upscaler sees an ordinary
/// three-channel picture instead of a transparent rectangle, which is the whole
/// point of the option; the original silhouette still decides coverage later.
/// `only` keeps tags containing at least one pattern (case-insensitive), so a
/// single unit can be fed to the model without exporting 1530 frames.
pub fn export_preview(
    bank: &ArtBank,
    output: &Path,
    scales: &[u32],
    background: Background,
    only: &[String],
) -> Result<PreviewSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let palette = data.preview_palette()?;
    let mut summary = PreviewSummary {
        directory: output.to_path_buf(),
        background,
        ..PreviewSummary::default()
    };

    for &scale in scales {
        let directory = output.join(format!("sources_x{scale}"));
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;

        for (resource, _) in resource_table(&data) {
            let sheet = data.sprite(&resource)?;

            for index in 0..sheet.len() {
                let frame = sheet
                    .frame(index)
                    .with_context(|| format!("`{resource}` frame {index} is missing"))?;
                let frame_index =
                    u16::try_from(index).context("frame index does not fit in u16")?;
                let tag = sprite_tag(&resource, frame_index, scale);

                if !tag_selected(&tag, only) {
                    summary.filtered += 1;

                    continue;
                }

                let mut pixels = preview_rgba(frame, &palette);
                background.composite(&mut pixels);
                let path = directory.join(format!("{tag}.png"));

                png::write(
                    &path,
                    u32::from(frame.width),
                    u32::from(frame.height),
                    &pixels,
                )?;

                *summary.scales.entry(scale).or_default() += 1;
                summary.bytes += std::fs::metadata(&path)
                    .with_context(|| format!("cannot stat {}", path.display()))?
                    .len();
            }
        }
    }

    anyhow::ensure!(
        !summary.scales.is_empty(),
        "no unit-sprite frame matched the selection in {}",
        output.display()
    );

    Ok(summary)
}

/// Quantizes every `<tag>.png` under `input` into `<output>/sources_x<S>`.
///
/// Only `unit_sprite_*` tags are accepted (the class the plan lets AI touch);
/// other pictures are skipped and reported. A picture whose size is not exactly
/// `×S` is an error: a resize by the AI would move the silhouette, and the plan
/// fixes coverage to the original nearest upscale anyway.
pub fn quantize(
    bank: &ArtBank,
    input: &Path,
    output: &Path,
    scales: &[u32],
    error_diffusion: bool,
) -> Result<QuantizeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let mut paths = Vec::new();
    png::collect_pngs(input, &mut paths)?;
    paths.sort();

    anyhow::ensure!(!paths.is_empty(), "no PNG pictures in {}", input.display());

    let data = GameData::open(bank.root())?;
    let palette = data.preview_palette()?;
    let mut summary = QuantizeSummary {
        directory: output.to_path_buf(),
        error_diffusion,
        ..QuantizeSummary::default()
    };

    for path in paths {
        let Some(tag) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_string)
        else {
            summary.skipped += 1;

            continue;
        };

        let Some((resource, frame_index, scale)) = parse_sprite_tag(&tag) else {
            eprintln!("warning: `{tag}` is not a unit sprite preview; skipped");
            summary.skipped += 1;

            continue;
        };

        if !scales.contains(&scale) {
            continue;
        }

        let sheet = data
            .sprite(resource)
            .with_context(|| format!("`{tag}`: MAX.RES has no `{resource}` sprite"))?;
        let frame = sheet
            .frame(usize::from(frame_index))
            .with_context(|| format!("`{tag}`: `{resource}` has no frame {frame_index}"))?;

        let (width, height, rgba) = png::read(&path)?;
        let asset = quantize_external(
            resource,
            usize::from(frame_index),
            frame,
            scale,
            &rgba,
            &palette,
            error_diffusion,
        )
        .with_context(|| format!("cannot quantize {}", path.display()))?;

        anyhow::ensure!(
            (width, height) == (asset.width, asset.height),
            "`{tag}`: AI picture is {width}x{height}, expected {}x{}",
            asset.width,
            asset.height
        );

        let directory = output.join(format!("sources_x{scale}"));
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        let out_path = directory.join(format!("{tag}.png"));

        png::write(&out_path, asset.width, asset.height, &asset.rgba)?;

        *summary.scales.entry(scale).or_default() += 1;
        summary.bytes += std::fs::metadata(&out_path)
            .with_context(|| format!("cannot stat {}", out_path.display()))?
            .len();
    }

    Ok(summary)
}

/// Splits a `unit_sprite_<RES>_<FRAME:03>_x<S>` tag.
pub fn parse_sprite_tag(tag: &str) -> Option<(&str, u16, u32)> {
    let rest = tag.strip_prefix("unit_sprite_")?;
    let (rest, scale) = rest.rsplit_once("_x")?;
    let scale: u32 = scale.parse().ok()?;
    let (resource, frame) = rest.rsplit_once('_')?;
    let frame: u16 = frame.parse().ok()?;

    if resource.is_empty() || !(scale == 2 || scale == 4) {
        return None;
    }

    Some((resource, frame, scale))
}

#[cfg(test)]
#[path = "quantize_tests.rs"]
mod tests;
