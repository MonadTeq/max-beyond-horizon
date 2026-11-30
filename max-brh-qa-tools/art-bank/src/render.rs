//! `render`: RGBA preview of the bank's index maps.
//!
//! A unit-sprite bank source is not a picture: `R` is a palette index and `A` is
//! coverage ([`crate::scale::preview_rgba`]). Read back in an image viewer it looks
//! like a red mask, which is useless for a visual acceptance. This command applies
//! the identity LUT at full brightness of the art plan to every painted texel, so
//! a human can look at the result of `extract`, `quantize` or a hand edit without
//! running the game.
//!
//! Only `unit_sprite_*` tags are rendered: they are the one palette-index class of
//! the bank. Shadows (`R` = darkening level) and fonts (`A` = ink) are not palette
//! maps, so passing them through the palette would invent colours. They are
//! counted as skipped. `--only` keeps a subset by tag substring, which is how a
//! single unit is pulled out of the 1530-frame bank. `--background` flattens the
//! result onto a solid fill, so an identity and an AI-quantized frame can be
//! compared on the same field (the review package uses magenta for both).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};

use crate::background::Background;
use crate::bank::{scale_of_tag, ArtBank, AssetClass};
use crate::data::GameData;
use crate::png::{self, collect_pngs};
use crate::scale::PreviewPalette;

/// Default output directory of `render` (`target/art-bank-render`).
pub const RENDER_DIR: &str = "target/art-bank-render";

/// What `render` wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderSummary {
    /// Output directory (flat: one `<tag>.png` per rendered frame).
    pub directory: PathBuf,
    /// One count per presentation scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Pictures skipped because they are not `unit_sprite_*` index maps.
    pub skipped: usize,
    /// Unit sprites skipped because no `--only` pattern matched their tag.
    pub filtered: usize,
    /// Background the preview was flattened onto.
    pub background: Background,
}

/// Renders an index map (`R` = palette index, `A` = coverage) into RGBA.
///
/// A painted texel takes its palette colour at full alpha; an unpainted texel
/// becomes `(0, 0, 0, 0)`. That is exactly
/// [`crate::scale::preview_rgba`]'s rule (identity LUT, full brightness), applied
/// to a PNG instead of a [`max_assets::sprite::SpriteFrame`], so the on-disk
/// bank and a freshly decoded frame preview identically.
pub fn rgba_preview(index_map: &[u8], palette: &PreviewPalette) -> Result<Vec<u8>> {
    ensure!(
        index_map.len().is_multiple_of(4),
        "index map is {} bytes, not RGBA8",
        index_map.len()
    );

    let mut rgba = vec![0_u8; index_map.len()];

    for (source, target) in index_map.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        // The payload of a transparent texel is meaningless; the preview shows
        // transparency, never the index that happens to sit in `R`.
        if source[3] == 0 {
            continue;
        }

        target.copy_from_slice(&palette.rgba(source[0]));
    }

    Ok(rgba)
}

/// `true` when the tag matches at least one `--only` pattern (an empty list
/// matches every tag).
///
/// Matching is a case-insensitive substring test so `--only unit_sprite_bomber`
/// and `--only BOMBER` both select the BOMBER frames of a bank directory.
pub fn tag_selected(tag: &str, only: &[String]) -> bool {
    if only.is_empty() {
        return true;
    }

    let tag = tag.to_ascii_lowercase();

    only.iter()
        .any(|pattern| tag.contains(&pattern.to_ascii_lowercase()))
}

/// Renders the selected index maps of a bank or of an external directory.
///
/// Without `--in` the bank's `sources_x<S>` directories are read; with `--in` the
/// directory is scanned recursively (that is how a `quantize` output is inspected).
/// The output is flat — the tag already carries the presentation scale — and one
/// file per tag is written into `output`.
pub fn render(
    bank: &ArtBank,
    input: Option<&Path>,
    output: &Path,
    scales: &[u32],
    only: &[String],
    background: Background,
) -> Result<RenderSummary> {
    ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let palette = data.preview_palette()?;
    let mut paths = Vec::new();

    match input {
        Some(directory) => collect_pngs(directory, &mut paths)?,
        None => {
            for &scale in scales {
                let directory = bank.sources(scale);

                collect_pngs(&directory, &mut paths)
                    .with_context(|| format!("cannot list the x{scale} bank"))?;
            }
        }
    }

    paths.sort();

    ensure!(!paths.is_empty(), "no PNG pictures to render");

    render_files(&paths, output, &palette, scales, only, background)
}

/// Renders `paths` into `output`: the file-I/O half, without the game data.
fn render_files(
    paths: &[PathBuf],
    output: &Path,
    palette: &PreviewPalette,
    scales: &[u32],
    only: &[String],
    background: Background,
) -> Result<RenderSummary> {
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;

    let mut summary = RenderSummary {
        directory: output.to_path_buf(),
        background,
        ..RenderSummary::default()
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

        if AssetClass::of_tag(&tag) != Some(AssetClass::UnitSprite) {
            // Terrain tiles, chrome, shadows and fonts are not palette-index maps.
            summary.skipped += 1;

            continue;
        }

        let Some(scale) = scale_of_tag(&tag) else {
            summary.skipped += 1;

            continue;
        };

        if !scales.contains(&scale) {
            continue;
        }

        if !tag_selected(&tag, only) {
            summary.filtered += 1;

            continue;
        }

        let (width, height, index_map) = png::read(path)?;
        let mut rgba = rgba_preview(&index_map, palette)
            .with_context(|| format!("cannot render {}", path.display()))?;
        background.composite(&mut rgba);
        let out_path = output.join(format!("{tag}.png"));

        png::write(&out_path, width, height, &rgba)?;

        *summary.scales.entry(scale).or_default() += 1;
        summary.bytes += std::fs::metadata(&out_path)
            .with_context(|| format!("cannot stat {}", out_path.display()))?
            .len();
    }

    ensure!(
        !summary.scales.is_empty(),
        "no unit-sprite index map matched the selection in {}",
        output.display()
    );

    Ok(summary)
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
