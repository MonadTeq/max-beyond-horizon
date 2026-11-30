//! External-AI experiment on the interface pictures (`remaster-hd.md` §R5).
//!
//! The UI is the third art class of the owner's AI experiment. The pipeline is the
//! same as for terrain tiles, in the **picture** domain:
//!
//! 1. **Preview** ([`export_preview`]) — every one of the 536 `MAX.RES` interface
//!    pictures is written at its original size as the identity RGBA picture,
//!    flattened onto opaque magenta (Real-ESRGAN is a three-channel model: a
//!    transparent cut-out reaches it as black). The file name is the target bank
//!    tag (`chrome_<RES>_x<S>`), so the AI output keeps the association, exactly
//!    like the sprite preview.
//! 2. **External upscale** — the owner runs `upscayl-bin` / Real-ESRGAN
//!    `realesrgan-x4plus -s 4` over the directory (no resize, no crop).
//! 3. **Quantize** ([`quantize`]) — every AI picture is mapped back to the
//!    **picture's own palette** (own palette for a `BigImage`, the `FRAMEPIC`
//!    window palette for a `SimpleImage`, tie-break: lower index), with the
//!    coverage mask taken from the original picture's alpha. The result is a
//!    normal `chrome_<RES>_x<S>` source, so the existing `encode`/`check` path can
//!    consume it once the owner accepts it.
//!
//! The run is deterministic (no model inside the tool); the only non-deterministic
//! step is the external AI. Static pictures have no frame-to-frame drift, so the
//! acceptance numbers are palette containment, mask equality and the colour
//! distance from the identity picture — reported per picture, not gated.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::background::Background;
use crate::bank::chrome_tag;
use crate::chrome::{self, Picture, UiQuantizeStats};
use crate::data::GameData;
use crate::png;
use crate::render::tag_selected;

/// Default preview/output root (`target/ai-ui`).
pub const PREVIEW_DIR: &str = "target/ai-ui";
/// Default quantized-output root (`target/art-bank-ui-quantized`).
pub const QUANTIZED_DIR: &str = "target/art-bank-ui-quantized";
/// Report of the quantizer inside the output root.
pub const REPORT_FILE: &str = "ui-quantize-report.json";

/// What `preview-ui` exported.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreviewSummary {
    /// Root directory written (`<out>/sources_x<S>`).
    pub directory: PathBuf,
    /// One count per scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Background the pictures were flattened onto.
    pub background: Background,
    /// Pictures skipped because no `--only` pattern matched their tag.
    pub filtered: usize,
}

/// What `quantize-ui` accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuantizeSummary {
    /// Output root (`<out>/sources_x<S>` and the report).
    pub directory: PathBuf,
    /// One count per scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Input pictures skipped (not a `chrome_*` tag, wrong size, scale filtered).
    pub skipped: usize,
    /// Per-picture verification lines.
    pub pictures: Vec<UiQuantizeStats>,
}

impl QuantizeSummary {
    /// Covered texels over every accepted picture.
    pub fn covered(&self) -> usize {
        self.pictures.iter().map(|stats| stats.covered).sum()
    }

    /// Covered texels that kept the identity colour.
    pub fn exact(&self) -> usize {
        self.pictures.iter().map(|stats| stats.exact).sum()
    }

    /// Coverage mismatches (must be 0: coverage is the exact nearest source alpha).
    pub fn coverage_mismatches(&self) -> usize {
        self.pictures
            .iter()
            .map(|stats| stats.coverage_mismatch)
            .sum()
    }

    /// Palette escapes (must be 0: every output colour is a palette entry).
    pub fn palette_escapes(&self) -> u64 {
        self.pictures
            .iter()
            .map(|stats| stats.palette_escapes)
            .sum()
    }

    /// Largest per-channel difference from the identity colour.
    pub fn max_delta(&self) -> u8 {
        self.pictures
            .iter()
            .map(|stats| stats.max_delta)
            .max()
            .unwrap_or(0)
    }

    /// Mean per-channel difference over every covered texel.
    pub fn mean_delta(&self) -> f64 {
        let covered = self.covered();

        if covered == 0 {
            0.0
        } else {
            let sum: u64 = self.pictures.iter().map(|stats| stats.sum_delta).sum();

            sum as f64 / (covered as f64 * 3.0)
        }
    }
}

/// The JSON report written next to the quantized sources.
#[derive(Debug, Clone, Serialize)]
struct Report<'a> {
    method: &'static str,
    quantizer: &'static str,
    coverage: &'static str,
    pictures: usize,
    covered: usize,
    exact: usize,
    exact_ratio: f64,
    mean_delta: f64,
    max_delta: u8,
    coverage_mismatches: usize,
    palette_escapes: u64,
    details: &'a [UiQuantizeStats],
}

/// Writes the identity preview of every interface picture at every target scale.
///
/// The preview is at the **source** size (the AI upscaler produces the `×S`
/// output); the file name carries the target tag, and `quantize-ui` reads the
/// scale back from it. `only` keeps tags containing a pattern (case-insensitive).
pub fn export_preview(
    data: &GameData,
    output: &Path,
    scales: &[u32],
    background: Background,
    only: &[String],
) -> Result<PreviewSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let pictures = chrome::pictures(data)?;
    let mut summary = PreviewSummary {
        directory: output.to_path_buf(),
        background,
        ..PreviewSummary::default()
    };

    for &scale in scales {
        let directory = output.join(format!("sources_x{scale}"));
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;

        for picture in &pictures {
            let tag = chrome_tag(&picture.name, scale);

            if !tag_selected(&tag, only) {
                summary.filtered += 1;

                continue;
            }

            let rgba = chrome::preview_rgba(picture, background);
            let path = directory.join(format!("{tag}.png"));

            png::write(&path, picture.width, picture.height, &rgba)?;
            *summary.scales.entry(scale).or_default() += 1;
            summary.bytes += std::fs::metadata(&path)
                .with_context(|| format!("cannot stat {}", path.display()))?
                .len();
        }
    }

    anyhow::ensure!(
        !summary.scales.is_empty(),
        "no interface picture matched the selection in {}",
        output.display()
    );

    Ok(summary)
}

/// Quantizes every AI picture under `input` into `<output>/sources_x<S>`.
///
/// Only `chrome_<RES>_x<S>` tags are accepted; a picture whose size is not exactly
/// `×S` of the source is skipped with a warning (a resize would move the cut-out).
/// The coverage comes from the original picture, never from the AI alpha.
pub fn quantize(
    data: &GameData,
    input: &Path,
    output: &Path,
    scales: &[u32],
) -> Result<QuantizeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let mut paths = Vec::new();
    png::collect_pngs(input, &mut paths)?;
    paths.sort();

    anyhow::ensure!(!paths.is_empty(), "no PNG pictures in {}", input.display());

    let pictures: BTreeMap<String, Picture> = chrome::pictures(data)?
        .into_iter()
        .map(|picture| (picture.name.clone(), picture))
        .collect();
    let mut summary = QuantizeSummary {
        directory: output.to_path_buf(),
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

        let Some((name, scale)) = parse_tag(&tag) else {
            eprintln!("warning: `{tag}` is not a chrome_* UI preview; skipped");
            summary.skipped += 1;

            continue;
        };

        if !scales.contains(&scale) {
            continue;
        }

        let Some(picture) = pictures.get(name) else {
            eprintln!("warning: `{tag}`: MAX.RES has no `{name}` interface picture; skipped");
            summary.skipped += 1;

            continue;
        };

        let (width, height, rgba) = png::read(&path)?;
        let expected = (picture.width * scale, picture.height * scale);

        if (width, height) != expected {
            eprintln!(
                "warning: `{tag}`: AI picture is {width}x{height}, expected {}x{}; skipped",
                expected.0, expected.1
            );
            summary.skipped += 1;

            continue;
        }

        let (quantized, stats) = chrome::quantize_external(picture, scale, &rgba)
            .with_context(|| format!("cannot quantize {}", path.display()))?;
        let directory = output.join(format!("sources_x{scale}"));
        std::fs::create_dir_all(&directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        let out_path = directory.join(format!("{tag}.png"));

        png::write(&out_path, expected.0, expected.1, &quantized)?;
        summary.bytes += std::fs::metadata(&out_path)
            .with_context(|| format!("cannot stat {}", out_path.display()))?
            .len();
        *summary.scales.entry(scale).or_default() += 1;
        summary.pictures.push(stats);
    }

    anyhow::ensure!(
        !summary.pictures.is_empty(),
        "no chrome_* picture was quantized from {}",
        input.display()
    );

    write_report(output, &summary)?;

    Ok(summary)
}

/// Writes the per-picture report next to the quantized sources.
fn write_report(output: &Path, summary: &QuantizeSummary) -> Result<()> {
    let covered = summary.covered();
    let report = Report {
        method: "external AI picture -> nearest colour of the picture's own palette",
        quantizer: "nearest RGB over the whole picture palette, tie-break: lower index",
        coverage: "exact xS nearest of the source alpha; a cut-out stays A = 0",
        pictures: summary.pictures.len(),
        covered,
        exact: summary.exact(),
        exact_ratio: if covered == 0 {
            0.0
        } else {
            summary.exact() as f64 / covered as f64
        },
        mean_delta: summary.mean_delta(),
        max_delta: summary.max_delta(),
        coverage_mismatches: summary.coverage_mismatches(),
        palette_escapes: summary.palette_escapes(),
        details: &summary.pictures,
    };

    let mut json = serde_json::to_string_pretty(&report).context("cannot serialize the report")?;
    json.push('\n');
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;
    let path = output.join(REPORT_FILE);

    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))
}

/// Splits a `chrome_<RES>_x<S>` tag.
pub fn parse_tag(tag: &str) -> Option<(&str, u32)> {
    let rest = tag.strip_prefix("chrome_")?;
    let (name, scale) = rest.rsplit_once("_x")?;
    let scale: u32 = scale.parse().ok()?;

    if name.is_empty() || !(scale == 2 || scale == 4) {
        return None;
    }

    Some((name, scale))
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod tests;
