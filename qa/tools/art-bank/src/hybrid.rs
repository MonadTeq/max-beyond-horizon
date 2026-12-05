//! Hybrid interface pipeline: large pictures from the external AI, small ones from
//! xBRZ (`remaster-hd.md` §R5, Phase 5 — owner decision 2026-12-01).
//!
//! The interface class is **split by source area**:
//!
//! * **large** — every `BigImage` (the full-screen menu/dialog backgrounds) plus
//!   every `SimpleImage` whose source area is at least [`LARGE_MIN_AREA_PX2`]
//!   (6400 px²): the accepted external-AI render (`realesrgan-x4plus`, quantized
//!   to the picture's own palette with the exact nearest source alpha) becomes the
//!   ×4 source, and the ×2 source is that ×4 picture decimated 2:1 by nearest
//!   (even output texels). The decimation is exact: it samples the first texel of
//!   every `2 × 2` block of the AI picture, which is the same original texel the
//!   exact nearest ×2 coverage belongs to, so neither the palette nor the
//!   silhouette can drift;
//! * **small** — every other `SimpleImage` (buttons, fields, lists, icons): the
//!   deterministic xBRZ pipeline of [`crate::chrome`].
//!
//! The AI artifact lives outside git (`target/ai-ui/quantized/sources_x4`, the
//! output of `quantize-ui`), so the hybrid bank is reproducible from the licensed
//! original data **plus** that accepted artifact: `extract --ui-mode hybrid`
//! re-assembles it deterministically, and `check`/`reproduce ×4` replay the same
//! assembly. A picture whose artifact is missing, mis-sized or not the canonical
//! palette + exact-coverage form is a hard error — the bank never silently falls
//! back to xBRZ for half of a screen.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_assets::interface::UiImageKind;

use crate::bank::{chrome_tag, Asset};
use crate::chrome::{self, Picture};
use crate::png;

/// Source-size area (in px²) at or above which a `SimpleImage` takes the AI branch.
///
/// 6400 px² = 80 × 80. The owner's split: everything that reads as a panel or a
/// background already at the source resolution is large; everything below it is a
/// button/field/icon where the AI's text and edge reconstruction is worse than
/// xBRZ (measured: mean Δ up to 121 on 5–9 px icons).
pub const LARGE_MIN_AREA_PX2: u32 = 6400;

/// Default directory of the accepted AI-quantized ×4 interface pictures.
///
/// Not committed: it is the owner's external-AI artifact (`quantize-ui` output),
/// and it is an **input** of the hybrid bank exactly like `origins/max-original/`.
pub const AI_DIR: &str = "target/ai-ui/quantized/sources_x4";

/// Model that produced the accepted AI artifact (recorded in `meta/recipe.json`).
pub const AI_MODEL: &str = "realesrgan-x4plus";

/// SHA-256 of the model weights of that run (`realesrgan-x4plus.bin`).
///
/// Recorded as provenance, not as an input: the bank consumes the accepted PNG
/// artifact, and `AiSource::x4` re-validates every file against the picture's
/// palette and silhouette, so a different render cannot slip in silently.
pub const AI_WEIGHTS_SHA256: &str =
    "713ee713b0353afaa27976f0563a64a5043bd70b9bd8936c2e26e25ebcdbcddf";

/// Date the AI artifact was accepted for the hybrid bank (recorded in the recipe).
pub const AI_ACCEPTED: &str = "2026-12-01";

/// How the interface pictures of the bank are produced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiMode {
    /// The deterministic xBRZ bank: every picture through xBRZ + own palette.
    #[default]
    Xbrz,
    /// The owner's hybrid: large pictures from the AI ×4 artifact, small from xBRZ.
    Hybrid,
}

impl UiMode {
    /// Parses `--ui-mode` (`xbrz` | `hybrid`).
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "xbrz" => Ok(Self::Xbrz),
            "hybrid" => Ok(Self::Hybrid),
            other => anyhow::bail!("`--ui-mode` expects `xbrz` or `hybrid`, got `{other}`"),
        }
    }

    /// Stable name (`meta/recipe.json`, report).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Xbrz => "xbrz",
            Self::Hybrid => "hybrid",
        }
    }

    /// One-line description of the pipeline (report/recipe).
    pub const fn description(self) -> &'static str {
        match self {
            Self::Xbrz => {
                "identity -> xBRZ xS -> nearest over the picture's own palette, tie-break: \
                 lower index; coverage = exact nearest, transparent index = A 0"
            }
            Self::Hybrid => {
                "large (see the split): accepted AI x4 (own-palette quantization, exact nearest \
                 coverage) for x4, that x4 decimated 2:1 by nearest for x2; small: xBRZ xS + \
                 own-palette quantization"
            }
        }
    }
}

/// `true` when the picture takes the AI branch of the hybrid bank.
///
/// Every `BigImage` is large regardless of its area (the format is the full-screen
/// menu/dialog class); a `SimpleImage` is large only at or above
/// [`LARGE_MIN_AREA_PX2`]. The rule is a pure function of the classified picture,
/// so `extract`, `check` and the recipe cannot disagree about the split.
pub fn is_large(picture: &Picture) -> bool {
    picture.kind == UiImageKind::Big
        || u64::from(picture.width) * u64::from(picture.height) >= u64::from(LARGE_MIN_AREA_PX2)
}

/// The numbers and the explicit name list of one split.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Split {
    /// Pictures classified by `MAX.RES`.
    pub pictures: usize,
    /// Pictures on the AI branch.
    pub large: usize,
    /// Pictures on the xBRZ branch.
    pub small: usize,
    /// `BigImage` records among the large pictures.
    pub large_big_images: usize,
    /// `SimpleImage` records among the large pictures (area rule).
    pub large_simple_images: usize,
    /// `MAX.RES` names of the large pictures, sorted (the frozen list).
    pub large_names: Vec<String>,
}

/// Splits every interface picture by [`is_large`], in archive order.
pub fn split(pictures: &[Picture]) -> Split {
    let mut split = Split {
        pictures: pictures.len(),
        ..Split::default()
    };

    for picture in pictures {
        if is_large(picture) {
            split.large += 1;

            if picture.kind == UiImageKind::Big {
                split.large_big_images += 1;
            } else {
                split.large_simple_images += 1;
            }

            split.large_names.push(picture.name.clone());
        } else {
            split.small += 1;
        }
    }

    split.large_names.sort();

    split
}

/// The accepted AI ×4 sources of the large pictures (an input artifact).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSource {
    directory: PathBuf,
}

impl AiSource {
    /// The artifact directory of the repository at `root`.
    pub fn open(root: &Path) -> Result<Self> {
        let directory = root.join(AI_DIR);

        anyhow::ensure!(
            directory.is_dir(),
            "the hybrid UI bank needs the accepted AI x4 sources in {} (run `preview-ui`, the \
             external upscaler and `quantize-ui --in <ai-output> --scales 4 --out target/ai-ui/quantized`)",
            directory.display()
        );

        Ok(Self { directory })
    }

    /// The artifact directory.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The AI ×4 RGBA picture of one interface picture, validated.
    ///
    /// The artifact is the **accepted** render, so it must already be the canonical
    /// form `quantize-ui` produces: every opaque texel a colour of the picture's
    /// own palette and the alpha channel the exact nearest ×4 of the source
    /// silhouette. Re-running the quantizer over it is the validation — an edited,
    /// mis-quantized or re-rendered file is rejected instead of entering the bank.
    pub fn x4(&self, picture: &Picture) -> Result<Vec<u8>> {
        let path = self
            .directory
            .join(format!("{}.png", chrome_tag(&picture.name, 4)));
        let (width, height, rgba) = png::read(&path).with_context(|| {
            format!(
                "cannot read the accepted AI x4 source of `{}` from {}",
                picture.name,
                path.display()
            )
        })?;
        let expected = (picture.width * 4, picture.height * 4);

        anyhow::ensure!(
            (width, height) == expected,
            "`{}`: the AI x4 source is {width}x{height}, expected {}x{} (re-run `quantize-ui`)",
            picture.name,
            expected.0,
            expected.1
        );

        let (canonical, stats) = chrome::quantize_external(picture, 4, &rgba)?;

        if canonical != rgba {
            let diff = png::diff(&canonical, &rgba);

            anyhow::bail!(
                "`{}`: the AI x4 source is not the accepted palette + exact-coverage form \
                 ({} of {} covered texels differ, max delta {}); re-run `quantize-ui`",
                picture.name,
                diff.rgba,
                stats.covered,
                diff.max_delta
            );
        }

        Ok(rgba)
    }
}

/// The bank asset of a large picture under the hybrid mode.
///
/// ×4 is the accepted AI picture verbatim; ×2 is that picture decimated 2:1 by
/// nearest. The result is a normal `chrome_*` source, so the encoder, the runtime
/// loader and the gates do not change.
pub fn asset(picture: &Picture, scale: u32, ai: &AiSource) -> Result<Asset> {
    anyhow::ensure!(scale == 2 || scale == 4, "the hybrid UI runs at x2 or x4");

    let x4 = ai.x4(picture)?;
    let width = picture.width * 4;
    let height = picture.height * 4;

    let (out_width, out_height, rgba) = if scale == 4 {
        (width, height, x4)
    } else {
        let (half_width, half_height) = (width / 2, height / 2);

        (half_width, half_height, decimate_half(&x4, width, height)?)
    };

    Asset::new(
        chrome_tag(&picture.name, scale),
        out_width,
        out_height,
        rgba,
    )
}

/// The exact 2:1 nearest decimation of an RGBA picture (even texels).
///
/// `out(x, y) = in(2x, 2y)`: the texel sampled is the first texel of the `2 × 2`
/// block the exact nearest upscale of one source texel produced, so the result is
/// byte-for-byte the `×2` nearest view of the same AI art — no interpolation, no
/// colour blending, palette entries and coverage preserved.
pub fn decimate_half(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(
        width.is_multiple_of(2) && height.is_multiple_of(2),
        "2:1 decimation needs even dimensions, got {width}x{height}"
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "{} bytes for {width}x{height}",
        rgba.len()
    );

    let out_width = width / 2;
    let out_height = height / 2;
    let source_width = width as usize;
    let mut out = Vec::with_capacity(out_width as usize * out_height as usize * 4);

    for y in 0..out_height {
        let row = (y as usize * 2) * source_width;

        for x in 0..out_width {
            let at = (row + x as usize * 2) * 4;

            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }

    Ok(out)
}

#[cfg(test)]
#[path = "hybrid_tests.rs"]
mod tests;
