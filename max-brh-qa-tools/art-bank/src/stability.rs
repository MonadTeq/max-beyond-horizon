//! Frame-to-frame palette stability: the flicker gate of an AI-quantized sprite.
//!
//! An AI upscaler is run frame by frame, so nothing forces two adjacent frames of
//! one animation to land on the same palette mix even when the frames themselves
//! barely change. The quantizer confines every texel to the source frame's index
//! set, which rules out an invented colour, but it cannot stop the *proportions*
//! from jumping: a wing that flips between two neighbouring greys on every frame
//! reads as flicker in the game while each individual frame still passes Г2.
//!
//! This module measures that drift on the accepted index maps:
//!
//! * for every frame, the histogram of the palette indices over painted texels
//!   (`A != 0`), normalised to a distribution — the colour histogram is the same
//!   distribution merged by the actual palette RGB, so duplicate palette entries
//!   cannot hide a jump;
//! * for every adjacent pair, the **total-variation distance** of the two
//!   histograms (`0` — identical mix, `1` — disjoint), one value for the identity
//!   bank and one for the AI frames of the same pair.
//!
//! The identity bank is the reference: it is the original art upscaled by the exact
//! nearest rule, so its frame-to-frame distance is the drift the animation itself
//! has. The gate accepts an AI pair when its distance is at most `factor` times the
//! corresponding identity distance, with the **mean** identity drift as the floor
//! for a locally calm pair (a static segment of the animation still has to stay
//! inside the bank's typical variation, otherwise a small baseline of zero would
//! either allow arbitrary flicker or reject every AI frame).
//!
//! The command is separate from `check`: the bank is identity today, while an AI
//! candidate lives in its own directory until the owner accepts it. `stability
//! --in <quantized>` compares the candidate with the bank and exits non-zero on a
//! rejected pair, so it can be used as a build step after `quantize`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::bank::ArtBank;
use crate::data::GameData;
use crate::png::{self, collect_pngs};
use crate::quantize::parse_sprite_tag;
use crate::render::tag_selected;
use crate::scale::PreviewPalette;

/// Default acceptance factor over the identity bank's own drift (`2x`).
pub const DEFAULT_FACTOR: f64 = 2.0;
/// Default absolute tolerance added to the scaled baseline (total-variation units).
pub const DEFAULT_FLOOR: f64 = 0.01;
/// Slack for floating-point comparisons of two sums of `f64` shares.
const EPSILON: f64 = 1e-9;

/// Normalised histogram of the palette indices of one frame (painted texels only).
#[derive(Debug, Clone, PartialEq)]
pub struct FrameHistogram {
    /// Bank tag the histogram was read from (`unit_sprite_BOMBER_000_x4`).
    pub tag: String,
    /// Frame width in texels.
    pub width: u32,
    /// Frame height in texels.
    pub height: u32,
    /// Number of painted texels (`A != 0`).
    pub painted: usize,
    /// Number of distinct palette indices used.
    pub distinct_indices: usize,
    /// Share of each palette index over the painted texels (`Σ = 1`).
    pub indices: [f64; 256],
    /// Share of each palette RGB over the painted texels (`Σ = 1`, duplicate
    /// palette entries merged).
    pub colors: BTreeMap<u32, f64>,
}

impl FrameHistogram {
    /// Measures an index map (`R` = palette index, `G`/`B` = 0, `A` = coverage).
    pub fn from_index_map(
        tag: impl Into<String>,
        width: u32,
        height: u32,
        rgba: &[u8],
        palette: &PreviewPalette,
    ) -> Result<Self> {
        let tag = tag.into();

        anyhow::ensure!(width > 0 && height > 0, "`{tag}` has no texels");
        anyhow::ensure!(
            rgba.len() == width as usize * height as usize * 4,
            "`{tag}`: {} bytes for {width}x{height}",
            rgba.len()
        );
        anyhow::ensure!(
            is_index_map(rgba),
            "`{tag}` is not an index map (G/B must be 0 and A 0 or 255); \
             run `art-bank quantize` on the AI picture first"
        );

        let mut counts = [0_usize; 256];
        let mut painted = 0;

        for texel in rgba.chunks_exact(4) {
            if texel[3] == 0 {
                continue;
            }

            counts[usize::from(texel[0])] += 1;
            painted += 1;
        }

        let mut indices = [0.0_f64; 256];
        let mut colors: BTreeMap<u32, f64> = BTreeMap::new();

        if painted > 0 {
            let painted = painted as f64;

            for (index, count) in counts.iter().enumerate() {
                if *count == 0 {
                    continue;
                }

                let share = *count as f64 / painted;
                indices[index] = share;

                let [r, g, b] = palette.color(index as u8);
                *colors.entry(pack(r, g, b)).or_insert(0.0) += share;
            }
        }

        Ok(Self {
            tag,
            width,
            height,
            painted,
            distinct_indices: counts.iter().filter(|count| **count > 0).count(),
            indices,
            colors,
        })
    }

    /// Total-variation distance of the two index histograms (`0..=1`).
    pub fn index_tv(&self, other: &Self) -> f64 {
        let sum = self
            .indices
            .iter()
            .zip(other.indices.iter())
            .map(|(left, right)| (left - right).abs())
            .sum::<f64>();

        (0.5 * sum).clamp(0.0, 1.0)
    }

    /// Total-variation distance of the two palette-colour histograms (`0..=1`).
    pub fn color_tv(&self, other: &Self) -> f64 {
        let keys: BTreeSet<u32> = self
            .colors
            .keys()
            .chain(other.colors.keys())
            .copied()
            .collect();
        let sum = keys
            .into_iter()
            .map(|key| {
                (self.colors.get(&key).copied().unwrap_or(0.0)
                    - other.colors.get(&key).copied().unwrap_or(0.0))
                .abs()
            })
            .sum::<f64>();

        (0.5 * sum).clamp(0.0, 1.0)
    }
}

/// One adjacent frame pair, measured on both sides.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PairDrift {
    /// Earlier frame number.
    pub previous: u16,
    /// Later frame number.
    pub next: u16,
    /// Identity-bank index drift of the pair.
    pub identity: f64,
    /// AI index drift of the same pair.
    pub ai: f64,
    /// Identity-bank colour drift of the pair.
    pub identity_color: f64,
    /// AI colour drift of the pair.
    pub ai_color: f64,
    /// AI vs identity histogram distance of the later frame (colour fidelity, not
    /// a flicker measure).
    pub same_frame: f64,
    /// Allowance derived from the identity baseline for this pair.
    pub allowed: f64,
    /// The pair exceeds [`Self::allowed`].
    pub over_limit: bool,
}

/// Stability of one resource at one presentation scale.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResourceStability {
    /// Body resource (`BOMBER`).
    pub resource: String,
    /// Presentation scale.
    pub scale: u32,
    /// Adjacent pairs compared.
    pub pairs: Vec<PairDrift>,
    /// Reference frames without an AI counterpart.
    pub missing: Vec<String>,
    /// AI frames the reference does not have.
    pub extra: Vec<String>,
    /// AI frames whose size differs from the reference.
    pub size_mismatch: Vec<String>,
    /// AI frames whose painted-texel count differs from the original coverage.
    pub coverage_mismatch: Vec<String>,
    /// Reference frame count.
    pub frames: usize,
    /// AI frame count.
    pub ai_frames: usize,
    /// Reference index drift, maximum over pairs.
    pub identity_max: f64,
    /// Reference index drift, mean over pairs.
    pub identity_mean: f64,
    /// AI index drift, maximum over pairs.
    pub ai_max: f64,
    /// AI index drift, mean over pairs.
    pub ai_mean: f64,
    /// Largest AI/identity ratio of the pair maxima.
    pub max_ratio: f64,
    /// AI/identity ratio of the pair means.
    pub mean_ratio: f64,
    /// Largest per-pair allowance.
    pub allowed_max: f64,
    /// Mean allowance.
    pub allowed_mean: f64,
    /// Reference colour drift, maximum over pairs.
    pub identity_color_max: f64,
    /// Reference colour drift, mean over pairs.
    pub identity_color_mean: f64,
    /// AI colour drift, maximum over pairs.
    pub ai_color_max: f64,
    /// AI colour drift, mean over pairs.
    pub ai_color_mean: f64,
    /// Largest same-frame AI/identity histogram distance.
    pub same_frame_max: f64,
    /// Mean same-frame AI/identity histogram distance.
    pub same_frame_mean: f64,
    /// Smallest distinct-index count of the reference frames.
    pub identity_distinct_min: usize,
    /// Largest distinct-index count of the reference frames.
    pub identity_distinct_max: usize,
    /// Smallest distinct-index count of the AI frames.
    pub ai_distinct_min: usize,
    /// Largest distinct-index count of the AI frames.
    pub ai_distinct_max: usize,
    /// Acceptance factor over the identity baseline.
    pub factor: f64,
    /// Absolute tolerance added to the scaled baseline.
    pub floor: f64,
    /// Human-readable gate failures.
    pub failures: Vec<String>,
}

impl ResourceStability {
    /// No failure was recorded.
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }

    /// Pairs exceeding their identity-based allowance.
    pub fn over_limit_pairs(&self) -> usize {
        self.pairs.iter().filter(|pair| pair.over_limit).count()
    }

    /// The pair with the largest AI drift, for the report.
    pub fn worst_pair(&self) -> Option<&PairDrift> {
        self.pairs
            .iter()
            .max_by(|left, right| left.ai.total_cmp(&right.ai))
    }
}

/// Result of a `stability` run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StabilitySummary {
    /// Directory of the AI/quantized candidate.
    pub input: PathBuf,
    /// Reference directory actually used, per presentation scale.
    pub references: BTreeMap<u32, PathBuf>,
    /// One entry per measured resource and scale, ordered by resource then scale.
    pub resources: Vec<ResourceStability>,
    /// Acceptance factor over the identity baseline.
    pub factor: f64,
    /// Absolute tolerance added to the scaled baseline.
    pub floor: f64,
    /// Global failures (nothing measured, bad arguments).
    pub failures: Vec<String>,
}

impl StabilitySummary {
    /// Every resource passed.
    pub fn passed(&self) -> bool {
        self.failures.is_empty() && self.resources.iter().all(ResourceStability::passed)
    }

    /// Every failure, global ones first.
    pub fn all_failures(&self) -> Vec<String> {
        let mut failures = self.failures.clone();

        for resource in &self.resources {
            failures.extend(resource.failures.iter().cloned());
        }

        failures
    }
}

/// Measures `input` against `reference` (the bank's `sources_x<S>` by default).
///
/// Only `unit_sprite_*` frames of the selected scales are read; `only` filters by
/// tag substring exactly like `render --only`. An empty selection is an error.
pub fn run(
    bank: &ArtBank,
    input: &Path,
    reference: Option<&Path>,
    scales: &[u32],
    only: &[String],
    factor: f64,
    floor: f64,
) -> Result<StabilitySummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");
    anyhow::ensure!(
        factor.is_finite() && factor > 0.0,
        "`--factor` must be positive, got {factor}"
    );
    anyhow::ensure!(
        floor.is_finite() && floor >= 0.0,
        "`--floor` must be non-negative, got {floor}"
    );

    let data = GameData::open(bank.root())?;
    let palette = data.preview_palette()?;
    let mut summary = StabilitySummary {
        input: input.to_path_buf(),
        factor,
        floor,
        ..StabilitySummary::default()
    };

    for &scale in scales {
        let reference_dir = reference
            .map(Path::to_path_buf)
            .unwrap_or_else(|| bank.sources(scale));
        summary.references.insert(scale, reference_dir.clone());
        let reference_series = load_series(&reference_dir, scale, only, &palette)
            .with_context(|| format!("cannot read the reference {}", reference_dir.display()))?;
        let ai_series = load_series(input, scale, only, &palette)
            .with_context(|| format!("cannot read the AI output {}", input.display()))?;

        let resources: BTreeSet<&String> =
            reference_series.keys().chain(ai_series.keys()).collect();

        for resource in resources {
            let empty = BTreeMap::new();
            let reference_frames = reference_series.get(resource).unwrap_or(&empty);
            let ai_frames = ai_series.get(resource).unwrap_or(&empty);

            summary.resources.push(assess(
                resource,
                scale,
                reference_frames,
                ai_frames,
                factor,
                floor,
            ));
        }
    }

    if summary.resources.is_empty() {
        summary
            .failures
            .push("no unit-sprite frames matched the selection".to_string());
    }

    Ok(summary)
}

/// Assesses one resource's AI frames against the identity reference frames.
///
/// This is the pure half of the gate (no file I/O), so the acceptance rule is
/// testable on synthetic histograms.
pub fn assess(
    resource: &str,
    scale: u32,
    reference: &BTreeMap<u16, FrameHistogram>,
    ai: &BTreeMap<u16, FrameHistogram>,
    factor: f64,
    floor: f64,
) -> ResourceStability {
    let mut report = ResourceStability {
        resource: resource.to_string(),
        scale,
        frames: reference.len(),
        ai_frames: ai.len(),
        factor,
        floor,
        ..ResourceStability::default()
    };

    for (frame, histogram) in reference {
        match ai.get(frame) {
            None => report.missing.push(histogram.tag.clone()),
            Some(other) => {
                if (histogram.width, histogram.height) != (other.width, other.height) {
                    report.size_mismatch.push(format!(
                        "{}: AI is {}x{}, reference is {}x{}",
                        histogram.tag, other.width, other.height, histogram.width, histogram.height
                    ));
                }

                if histogram.painted != other.painted {
                    report.coverage_mismatch.push(format!(
                        "{}: AI has {} painted texels, original coverage has {}",
                        histogram.tag, other.painted, histogram.painted
                    ));
                }
            }
        }
    }

    for (frame, histogram) in ai {
        if !reference.contains_key(frame) {
            report.extra.push(histogram.tag.clone());
        }
    }

    report.identity_distinct_min = reference
        .values()
        .map(|histogram| histogram.distinct_indices)
        .min()
        .unwrap_or(0);
    report.identity_distinct_max = reference
        .values()
        .map(|histogram| histogram.distinct_indices)
        .max()
        .unwrap_or(0);
    report.ai_distinct_min = ai
        .values()
        .map(|histogram| histogram.distinct_indices)
        .min()
        .unwrap_or(0);
    report.ai_distinct_max = ai
        .values()
        .map(|histogram| histogram.distinct_indices)
        .max()
        .unwrap_or(0);

    // Adjacent pairs in animation order. A pair needs the frame on both sides in
    // both directories, otherwise it is covered by `missing`/`extra` already.
    let frames: Vec<u16> = reference.keys().copied().collect();

    for window in frames.windows(2) {
        let (previous, next) = (window[0], window[1]);
        let (Some(reference_previous), Some(reference_next)) =
            (reference.get(&previous), reference.get(&next))
        else {
            continue;
        };
        let (Some(ai_previous), Some(ai_next)) = (ai.get(&previous), ai.get(&next)) else {
            continue;
        };

        let identity = reference_previous.index_tv(reference_next);
        let ai_drift = ai_previous.index_tv(ai_next);
        let identity_color = reference_previous.color_tv(reference_next);
        let ai_color = ai_previous.color_tv(ai_next);
        let same_frame = reference_next.index_tv(ai_next);

        report.pairs.push(PairDrift {
            previous,
            next,
            identity,
            ai: ai_drift,
            identity_color,
            ai_color,
            same_frame,
            ..PairDrift::default()
        });
    }

    let identity_pairs: Vec<f64> = report.pairs.iter().map(|pair| pair.identity).collect();
    let ai_pairs: Vec<f64> = report.pairs.iter().map(|pair| pair.ai).collect();
    let identity_color_pairs: Vec<f64> = report
        .pairs
        .iter()
        .map(|pair| pair.identity_color)
        .collect();
    let ai_color_pairs: Vec<f64> = report.pairs.iter().map(|pair| pair.ai_color).collect();
    let same_frame: Vec<f64> = report.pairs.iter().map(|pair| pair.same_frame).collect();

    report.identity_max = maximum(&identity_pairs);
    report.identity_mean = mean(&identity_pairs);
    report.ai_max = maximum(&ai_pairs);
    report.ai_mean = mean(&ai_pairs);
    report.identity_color_max = maximum(&identity_color_pairs);
    report.identity_color_mean = mean(&identity_color_pairs);
    report.ai_color_max = maximum(&ai_color_pairs);
    report.ai_color_mean = mean(&ai_color_pairs);
    report.same_frame_max = maximum(&same_frame);
    report.same_frame_mean = mean(&same_frame);
    report.max_ratio = ratio(report.ai_max, report.identity_max);
    report.mean_ratio = ratio(report.ai_mean, report.identity_mean);

    // The allowance of a pair is the scaled identity drift, with the bank's mean
    // drift as the floor: a static segment must still stay inside the variation
    // the identity animation has on average, so a local baseline of zero cannot
    // turn any AI change into a pass (nor reject every AI frame that differs a
    // little from a frozen reference pair).
    let mut allowances = Vec::new();

    for pair in &mut report.pairs {
        pair.allowed = factor * pair.identity.max(report.identity_mean) + floor;
        pair.over_limit = pair.ai > pair.allowed + EPSILON;
        allowances.push(pair.allowed);
    }

    report.allowed_max = maximum(&allowances);
    report.allowed_mean = factor * report.identity_mean + floor;

    if report.pairs.is_empty() {
        report
            .failures
            .push("no adjacent frame pair could be compared".to_string());
    }

    if !report.missing.is_empty() {
        report.failures.push(format!(
            "{} reference frame(s) absent from the AI output (first: {})",
            report.missing.len(),
            report.missing[0]
        ));
    }

    if !report.extra.is_empty() {
        report.failures.push(format!(
            "{} AI frame(s) the reference does not have (first: {})",
            report.extra.len(),
            report.extra[0]
        ));
    }

    if !report.size_mismatch.is_empty() {
        report.failures.push(format!(
            "{} AI frame(s) are not the x{scale} size of the source (first: {})",
            report.size_mismatch.len(),
            report.size_mismatch[0]
        ));
    }

    if !report.coverage_mismatch.is_empty() {
        report.failures.push(format!(
            "{} AI frame(s) do not carry the original coverage (first: {})",
            report.coverage_mismatch.len(),
            report.coverage_mismatch[0]
        ));
    }

    let over_limit = report.over_limit_pairs();

    if over_limit > 0 {
        let worst = report.worst_pair().map(|pair| {
            format!(
                "{}->{}: AI {:.4} > allowed {:.4}",
                pair.previous, pair.next, pair.ai, pair.allowed
            )
        });

        report.failures.push(format!(
            "{over_limit} of {} adjacent pair(s) exceed the identity-based allowance \
             (worst {})",
            report.pairs.len(),
            worst.as_deref().unwrap_or("-")
        ));
    }

    if report.ai_mean > report.allowed_mean + EPSILON {
        report.failures.push(format!(
            "AI mean drift {:.4} exceeds the identity-based allowance {:.4}",
            report.ai_mean, report.allowed_mean
        ));
    }

    report
}

/// `true` when the buffer is an index map: `G`/`B` are zero and `A` is 0 or 255.
fn is_index_map(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4)
        .all(|texel| texel[1] == 0 && texel[2] == 0 && (texel[3] == 0 || texel[3] == 255))
}

/// Packs an RGB triple into a stable histogram key.
fn pack(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

/// Largest value of a list (`0` for an empty list).
fn maximum(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0_f64, f64::max)
}

/// Mean of a list (`0` for an empty list).
fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

/// `numerator / denominator`, with a zero baseline handled explicitly.
fn ratio(numerator: f64, denominator: f64) -> f64 {
    if denominator > 1e-12 {
        numerator / denominator
    } else if numerator > 1e-12 {
        f64::INFINITY
    } else {
        1.0
    }
}

/// Loads the `<resource, frame>` series of one directory at one scale.
fn load_series(
    directory: &Path,
    scale: u32,
    only: &[String],
    palette: &PreviewPalette,
) -> Result<BTreeMap<String, BTreeMap<u16, FrameHistogram>>> {
    let mut paths = Vec::new();
    collect_pngs(directory, &mut paths)?;
    paths.sort();

    let mut series: BTreeMap<String, BTreeMap<u16, FrameHistogram>> = BTreeMap::new();

    for path in paths {
        let Some(tag) = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let Some((resource, frame, tag_scale)) = parse_sprite_tag(&tag) else {
            continue;
        };

        if tag_scale != scale || !tag_selected(&tag, only) {
            continue;
        }

        let (width, height, rgba) = png::read(&path)?;
        let histogram = FrameHistogram::from_index_map(&tag, width, height, &rgba, palette)
            .with_context(|| format!("cannot measure {}", path.display()))?;
        let frames = series.entry(resource.to_string()).or_default();

        anyhow::ensure!(
            frames.insert(frame, histogram).is_none(),
            "`{resource}` frame {frame} appears twice in {}",
            directory.display()
        );
    }

    Ok(series)
}

#[cfg(test)]
#[path = "stability_tests.rs"]
mod tests;
