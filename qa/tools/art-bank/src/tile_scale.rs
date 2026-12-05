//! Terrain-tile scaling, map-palette quantization, context sheets and the seam
//! metric (Phase 2 of `docs/development/hd-art-production.md`).
//!
//! A terrain tile is **not** an index map: the `.WRL` map palette is already
//! baked into RGBA pixels (`max_render::terrain::palette_from_wrl`), and the
//! renderer draws the pre-baked picture with nearest sampling. Upscaling
//! therefore needs a different contract than the sprite index domain:
//!
//! * **xBRZ over the RGBA tile.** The tile is a picture, so xBRZ can run on it
//!   directly; there is no preview step. Its output contains blended colours
//!   that are *not* in the map palette.
//! * **Quantization to the map palette.** Every output texel is mapped to the
//!   nearest colour of the `.WRL` palette of that map (not the tile's own colour
//!   set, not the sprite palette). The result is again a pre-baked RGBA tile, so
//!   the R3 contract, the ETC1S transport and the loader are unchanged. The
//!   tie-break is deterministic: on an equal RGB distance the **lower palette
//!   index** wins.
//! * **Seam lock.** xBRZ blends the outer texel of a tile toward the
//!   out-of-bounds transparent pixel and toward the in-tile neighbour. Two tiles
//!   are upscaled independently, so their facing edge colours drift; the same
//!   happens when an AI upscales a tile without its neighbours. The seam lock
//!   overwrites the outer [`SEAM_BAND`] output texels of every edge with the
//!   exact nearest expansion of the source edge. Adjacent tiles then meet with
//!   exactly the colours the original map had, by construction.
//! * **Context sheets.** For an external AI upscaler a tile is exported as a
//!   `grid × grid` sheet of its real map neighbourhood (default `3 × 3`), so the
//!   upscaler sees the seams instead of a hard cut. After the upscale the centre
//!   tile is cut out (`offset = (grid / 2) · 64 · S`) and quantized. The whole
//!   deterministic path is the same for xBRZ on a sheet.
//!
//! The seam metric compares every **adjacent pair of the real map** (horizontal
//! and vertical, deduplicated by `(world, axis, first id, second id)`) in the
//! outer 1–2 px band after scaling and quantization:
//!
//! * `drift` — one of the two boundary colours differs from the source pair;
//! * `relation` — the source pair was equal but the derived pair is not (a new
//!   tear), or vice versa (a lost edge).
//!
//! An identity (nearest) upscale has zero drift by construction, and a
//! seam-locked upscale has zero drift by the lock. Raw per-tile xBRZ does not:
//! the measured report is what the Phase 2 batch records.
//!
//! Sheets and the external-AI acceptance live in [`crate::sheets`].

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use max_assets::wrl::WrlMap;
use max_render::terrain::palette_from_wrl;

use crate::bank::{terrain_tag, ArtBank};
use crate::data::GameData;
use crate::png;
use crate::scale::xbrz_upscale;
use crate::tiles::TILE_SIDE;

/// Number of entries in a `.WRL` palette.
pub const PALETTE_COLORS: usize = 256;
/// Default context-sheet grid (`3 × 3` tiles, the centre is the target).
pub const DEFAULT_GRID: u32 = 3;
/// Width of the seam band in **output** texels after scaling.
///
/// The plan speaks about "edges of 1–2 px after scaling"; two output texels
/// cover the outermost source texel at `×2` and half of it at `×4`, so the lock
/// and the gate use the same band.
pub const SEAM_BAND: u32 = 2;

/// A `.WRL` map palette prepared for nearest-colour quantization.
///
/// The palette is baked into the tiles, so the quantization target is exactly
/// the set of colours the original map can draw. Several indices may share an
/// RGB triple (the game palettes have duplicates); a nearest search then keeps
/// the **lower index**, which makes the result independent of iteration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPalette {
    rgb: [[u8; 3]; PALETTE_COLORS],
}

impl MapPalette {
    /// Builds the palette of a map from its raw 768-byte `.WRL` palette.
    pub fn from_wrl(raw: &[u8]) -> Self {
        let rgba = palette_from_wrl(raw);
        let mut rgb = [[0_u8; 3]; PALETTE_COLORS];

        for (slot, entry) in rgb.iter_mut().zip(rgba) {
            *slot = [entry[0], entry[1], entry[2]];
        }

        Self { rgb }
    }

    /// Builds a palette from explicit RGB entries (tests and synthetic maps).
    pub fn from_rgb(rgb: [[u8; 3]; PALETTE_COLORS]) -> Self {
        Self { rgb }
    }

    /// RGB colour of one palette index.
    pub fn color(&self, index: u8) -> [u8; 3] {
        self.rgb[usize::from(index)]
    }

    /// RGBA colour of one palette index (terrain tiles are opaque).
    pub fn rgba(&self, index: u8) -> [u8; 4] {
        let [r, g, b] = self.color(index);

        [r, g, b, u8::MAX]
    }

    /// `true` when the palette contains exactly this RGB colour.
    ///
    /// Used by the tile palette gate: a quantized tile may only use colours the
    /// map can draw.
    pub fn contains(&self, color: [u8; 3]) -> bool {
        self.rgb.contains(&color)
    }

    /// A 2 MiB bit mask of every RGB triple the palette contains.
    ///
    /// The tile palette gate scans hundreds of millions of texels; a per-texel
    /// 256-entry search would dominate the run. The mask is built once per
    /// planet and then answers containment in one bit test.
    pub fn color_mask(&self) -> Vec<u8> {
        let mut mask = vec![0_u8; (1 << 24) / 8];

        for entry in &self.rgb {
            let key = packed_rgb(*entry);
            mask[key >> 3] |= 1 << (key & 7);
        }

        mask
    }

    /// Nearest palette index of an RGB colour.
    ///
    /// Ties go to the lower index: the loop uses a strict `<`, so the first
    /// (smallest) index that reaches the minimal squared distance wins.
    pub fn nearest(&self, color: [u8; 3]) -> u8 {
        nearest_index(&self.rgb, color)
    }
}

/// Packed 24-bit key of an RGB triple.
fn packed_rgb(color: [u8; 3]) -> usize {
    (usize::from(color[0]) << 16) | (usize::from(color[1]) << 8) | usize::from(color[2])
}

/// Tests a colour against a [`MapPalette::color_mask`].
pub fn mask_contains(mask: &[u8], color: [u8; 3]) -> bool {
    let key = packed_rgb(color);

    mask[key >> 3] & (1 << (key & 7)) != 0
}

/// Nearest entry of a 256-colour RGB table, tie-break lower index.
fn nearest_index(entries: &[[u8; 3]; PALETTE_COLORS], color: [u8; 3]) -> u8 {
    let mut best = 0_u8;
    let mut best_distance = i32::MAX;

    for (index, entry) in entries.iter().enumerate() {
        let dr = i32::from(color[0]) - i32::from(entry[0]);
        let dg = i32::from(color[1]) - i32::from(entry[1]);
        let db = i32::from(color[2]) - i32::from(entry[2]);
        let distance = dr * dr + dg * dg + db * db;

        // Strictly smaller: an equal distance keeps the earlier (lower) index.
        if distance < best_distance {
            best_distance = distance;
            best = index as u8;
        }
    }

    best
}

/// How the deterministic tile pipeline produces a `terrain_tile_*` source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TileMode {
    /// Exact `×S` nearest upscale of the baked RGBA (the Phase 0 identity).
    Identity,
    /// Raw per-tile xBRZ + map-palette quantization (no seam lock).
    Xbrz,
    /// xBRZ + quantization + the seam-band lock. The production default.
    #[default]
    XbrzLocked,
    /// xBRZ over a `3 × 3` context sheet, centre cut out, quantized, no lock.
    Sheet,
    /// Context sheet with the seam-band lock.
    SheetLocked,
}

impl TileMode {
    /// Every mode, the production default first.
    pub const ALL: [Self; 5] = [
        Self::XbrzLocked,
        Self::Identity,
        Self::Xbrz,
        Self::Sheet,
        Self::SheetLocked,
    ];

    /// Parses the `--tile-mode` value.
    pub fn parse(value: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.name() == value)
            .with_context(|| {
                format!(
                    "`--tile-mode`: `{value}` is not one of {}",
                    Self::ALL
                        .iter()
                        .map(|mode| mode.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }

    /// Stable name (CLI, `meta/recipe.json`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Xbrz => "xbrz",
            Self::XbrzLocked => "xbrz-locked",
            Self::Sheet => "sheet",
            Self::SheetLocked => "sheet-locked",
        }
    }

    /// The mode cuts the centre out of a context sheet.
    pub const fn uses_sheet(self) -> bool {
        matches!(self, Self::Sheet | Self::SheetLocked)
    }

    /// The mode locks the outer seam band to the source edge.
    pub const fn locks_seams(self) -> bool {
        matches!(self, Self::XbrzLocked | Self::SheetLocked)
    }

    /// The mode is the exact nearest identity.
    pub const fn is_identity(self) -> bool {
        matches!(self, Self::Identity)
    }

    /// Human-readable scaler recorded in the recipe.
    pub const fn scaler(self) -> &'static str {
        match self {
            Self::Identity => "nearest (identity)",
            Self::Xbrz => "xbrz-rs 0.1 (xBRZ 1.8), per tile",
            Self::XbrzLocked => "xbrz-rs 0.1 (xBRZ 1.8), per tile + seam lock",
            Self::Sheet => "xbrz-rs 0.1 (xBRZ 1.8), 3x3 context sheet",
            Self::SheetLocked => "xbrz-rs 0.1 (xBRZ 1.8), 3x3 context sheet + seam lock",
        }
    }
}

// The `tile_scale` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::tile_scale::*` paths are
// unchanged.
mod pipeline;
mod seams;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::pipeline::compose_sheet;
pub use self::pipeline::crop_center;
pub use self::pipeline::expand_tile;
pub use self::pipeline::first_occurrences;
pub use self::pipeline::lock_seams;
pub use self::pipeline::quantize_tile;
pub use self::pipeline::scale_sheet_center;
pub use self::pipeline::scale_tile;
pub use self::pipeline::self_sheet;
pub use self::pipeline::Quantizer;
pub use self::seams::adjacency_pairs;
pub use self::seams::compare_pair;
pub use self::seams::seam_report;
pub use self::seams::PairOutcome;
pub use self::seams::SeamAxis;
pub use self::seams::SeamPair;
pub use self::seams::SeamReport;
pub use self::seams::SeamSource;

#[cfg(test)]
#[path = "tile_scale_tests.rs"]
mod tests;
