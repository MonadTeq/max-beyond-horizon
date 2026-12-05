//! The `extract` driver: writes the bank.
//!
//! For every class of the art plan and every presentation scale the driver asks
//! the class extractor for each asset and stores it as `<sources_x<S>>/<tag>.png`;
//! the extraction order is fixed (planets, tiles, then the client's sprite table,
//! then chrome, UI slots and fonts), so two runs produce byte-identical files.
//!
//! Since Phase 2 the terrain tiles are produced by [`crate::tile_scale`] instead
//! of the exact nearest upscale: xBRZ over the pre-baked RGBA tile (or a `3 × 3`
//! context sheet), quantization to the `.WRL` map palette and, in the default
//! `xbrz-locked` mode, the seam-band lock. `--tile-mode` selects the pipeline;
//! the mode is recorded in `meta/recipe.json`, and the ×4 reproducibility replay
//! re-derives the bank with the **same** mode.
//!
//! Two small metadata files make the bank self-describing:
//!
//! * `meta/sources.sha256` — the **freeze list**: the SHA-256 of every PNG, the
//!   contract of the art pipeline ("the sources are frozen once, CI never runs an
//!   upscaler again"). A human edit of one PNG changes exactly one line;
//! * `meta/recipe.json` — how the sources were produced (scaler, quantizer, tile
//!   mode, seam contract, the per-class counts and sizes).
//!
//! Stale PNGs in a source directory are removed before writing, so the directory
//! always matches the extraction (a renamed or dropped asset cannot survive).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use remaster_encode::hash::sha256_hex;
use serde::Serialize;

use crate::bank::{ArtBank, Asset, AssetClass, AssetSink, RECIPE_FILE, SCALES, SOURCES_FILE};
use crate::data::GameData;
use crate::hybrid::{self, AiSource, Split, UiMode};
use crate::sprites::SpriteMode;
use crate::tile_scale::TileMode;
use crate::{chrome, fonts, png, sprites, tiles};

/// Assets and bytes of one class at one scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClassTotals {
    /// Number of PNG files.
    pub tags: usize,
    /// Total PNG bytes on disk.
    pub bytes: u64,
}

/// Outcome of the extraction of one scale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleSummary {
    /// Presentation scale.
    pub scale: u32,
    /// Per-class totals.
    pub classes: BTreeMap<AssetClass, ClassTotals>,
    /// Number of PNG files.
    pub files: usize,
    /// Total PNG bytes.
    pub bytes: u64,
}

/// Outcome of an extraction run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractSummary {
    /// One entry per extracted scale, in [`SCALES`] order.
    pub scales: Vec<ScaleSummary>,
    /// Total PNG bytes of every scale.
    pub bytes: u64,
    /// The interface pipeline the run used (`xbrz` | `hybrid`).
    pub ui_mode: UiMode,
    /// The interface split of the run (the frozen 81/455 list).
    pub ui_split: Split,
}

/// Outcome of a `freeze` run (accepting hand-edited / AI sources).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FreezeSummary {
    /// One entry per frozen scale.
    pub scales: Vec<ScaleSummary>,
    /// Total PNG bytes of every scale.
    pub bytes: u64,
    /// Freeze-list entries written.
    pub entries: usize,
}

impl ExtractSummary {
    /// Totals of one class over every scale.
    pub fn class_totals(&self, class: AssetClass) -> ClassTotals {
        self.scales
            .iter()
            .filter_map(|scale| scale.classes.get(&class))
            .fold(ClassTotals::default(), |mut total, totals| {
                total.tags += totals.tags;
                total.bytes += totals.bytes;

                total
            })
    }
}

/// Extracts the whole bank at `scales`.
pub fn run(
    bank: &ArtBank,
    scales: &[u32],
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
    ui_mode: UiMode,
) -> Result<ExtractSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let ai = open_ai(bank, ui_mode)?;
    let ui_split = hybrid::split(&chrome::pictures(&data)?);
    let mut summary = ExtractSummary {
        ui_mode,
        ui_split,
        ..ExtractSummary::default()
    };
    let mut freeze: Vec<(String, String)> = Vec::new();

    for &scale in scales {
        let (scale_summary, mut entries) = extract_scale(
            &data,
            &bank.sources(scale),
            scale,
            tile_mode,
            sprite_mode,
            ui_mode,
            ai.as_ref(),
        )?;

        summary.bytes += scale_summary.bytes;
        summary.scales.push(scale_summary);
        freeze.append(&mut entries);
    }

    freeze.sort();
    write_freeze(bank, &freeze)?;
    write_recipe(bank, &summary, tile_mode, sprite_mode)?;

    Ok(summary)
}

/// Opens the accepted AI artifact when the interface mode needs it.
fn open_ai(bank: &ArtBank, ui_mode: UiMode) -> Result<Option<AiSource>> {
    if ui_mode == UiMode::Hybrid {
        Ok(Some(AiSource::open(bank.root())?))
    } else {
        Ok(None)
    }
}

// The `extract` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::extract::*` paths are
// unchanged.
mod freeze;
mod recipe;
mod reproduce;
mod sink;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::freeze::file_sha256;
pub use self::freeze::freeze;
pub use self::freeze::read_freeze;
pub use self::recipe::recipe_sprite_mode;
pub use self::recipe::recipe_tile_mode;
pub use self::recipe::recipe_ui;
pub use self::recipe::recipe_ui_mode;
pub use self::recipe::UiRecipe;
pub use self::reproduce::reproduce;
pub use self::reproduce::ReproduceSummary;

// Private helpers kept in the module scope of `run`.
use self::freeze::write_freeze;
use self::recipe::write_recipe;
use self::sink::extract_scale;
// Private helpers kept in the module scope of the unit tests (`extract_tests.rs`).
#[cfg(test)]
use self::sink::{remove_stale_pngs, BankSink};

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
