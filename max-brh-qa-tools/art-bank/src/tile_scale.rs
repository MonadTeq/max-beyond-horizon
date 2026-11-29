//! Terrain-tile scaling, map-palette quantization, context sheets and the seam
//! metric (Phase 2 of `max-brh-docs/development/hd-art-production.md`).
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

/// A reusable nearest-colour quantizer with a per-tile colour cache.
///
/// xBRZ produces a limited number of distinct blends per tile, so memoizing by
/// the exact 24-bit colour keeps the 256-entry scans cheap even on a `256 × 256`
/// tile.
pub struct Quantizer<'a> {
    palette: &'a MapPalette,
    cache: BTreeMap<u32, (u8, [u8; 3])>,
}

impl<'a> Quantizer<'a> {
    /// A quantizer over `palette`.
    pub fn new(palette: &'a MapPalette) -> Self {
        Self {
            palette,
            cache: BTreeMap::new(),
        }
    }

    /// Nearest palette index and colour of an RGB triple.
    pub fn nearest(&mut self, color: [u8; 3]) -> (u8, [u8; 3]) {
        let key = (u32::from(color[0]) << 16) | (u32::from(color[1]) << 8) | u32::from(color[2]);

        if let Some(found) = self.cache.get(&key) {
            return *found;
        }

        let index = self.palette.nearest(color);
        let found = (index, self.palette.color(index));
        self.cache.insert(key, found);

        found
    }

    /// Quantizes an RGBA buffer to opaque palette colours.
    pub fn quantize(&mut self, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(rgba.len());

        for texel in rgba.chunks_exact(4) {
            let (_, color) = self.nearest([texel[0], texel[1], texel[2]]);

            out.extend_from_slice(&[color[0], color[1], color[2], u8::MAX]);
        }

        out
    }
}

/// Quantizes an RGBA buffer to the map palette (opaque output).
pub fn quantize_tile(rgba: &[u8], palette: &MapPalette) -> Vec<u8> {
    Quantizer::new(palette).quantize(rgba)
}

/// Expands the palette indices of a `.WRL` tile into opaque RGBA.
pub fn expand_tile(tile: &[u8], palette: &MapPalette) -> Vec<u8> {
    let mut out = Vec::with_capacity(tile.len() * 4);

    for index in tile {
        out.extend_from_slice(&palette.rgba(*index));
    }

    out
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

/// Scales one source tile with the non-sheet modes.
pub fn scale_tile(
    source: &[u8],
    scale: u32,
    palette: &MapPalette,
    mode: TileMode,
) -> Result<Vec<u8>> {
    anyhow::ensure!(
        !mode.uses_sheet(),
        "the `{}` tile mode needs a context sheet",
        mode.name()
    );
    anyhow::ensure!(
        source.len() == (TILE_SIDE * TILE_SIDE * 4) as usize,
        "a source tile is {} bytes, got {}",
        TILE_SIDE * TILE_SIDE * 4,
        source.len()
    );

    if mode.is_identity() {
        return Ok(png::nearest_upscale(TILE_SIDE, TILE_SIDE, source, scale));
    }

    let upscaled = xbrz_upscale(source, TILE_SIDE, TILE_SIDE, scale)?;
    let mut quantized = quantize_tile(&upscaled, palette);

    if mode.locks_seams() {
        lock_seams(&mut quantized, TILE_SIDE * scale, source, TILE_SIDE)?;
    }

    Ok(quantized)
}

/// Upscales a whole context sheet and cuts the centre tile out of it.
///
/// The sheet is `grid · 64` pixels square and is upscaled by `scale`; the centre
/// tile is cut at `offset = (grid / 2) · 64 · scale`, quantized to the map
/// palette, and seam-locked against `source` when the mode asks for it.
pub fn scale_sheet_center(
    sheet: &[u8],
    grid: u32,
    scale: u32,
    palette: &MapPalette,
    mode: TileMode,
    source: &[u8],
) -> Result<Vec<u8>> {
    anyhow::ensure!(
        mode.uses_sheet(),
        "the `{}` tile mode does not use a sheet",
        mode.name()
    );
    anyhow::ensure!(
        grid >= 3 && grid % 2 == 1,
        "the context grid must be odd and at least 3, got {grid}"
    );

    let sheet_side = TILE_SIDE * grid;
    anyhow::ensure!(
        sheet.len() == (sheet_side * sheet_side * 4) as usize,
        "a {grid}x{grid} sheet is {} bytes, got {}",
        sheet_side * sheet_side * 4,
        sheet.len()
    );

    let upscaled = xbrz_upscale(sheet, sheet_side, sheet_side, scale)?;
    let tile_side = TILE_SIDE * scale;
    let centre = crop_center(&upscaled, sheet_side * scale, grid, tile_side)?;
    let mut quantized = quantize_tile(&centre, palette);

    if mode.locks_seams() {
        lock_seams(&mut quantized, tile_side, source, TILE_SIDE)?;
    }

    Ok(quantized)
}

/// Cuts the centre `tile_side × tile_side` tile out of an upscaled sheet.
pub fn crop_center(
    upscaled: &[u8],
    upscaled_side: u32,
    grid: u32,
    tile_side: u32,
) -> Result<Vec<u8>> {
    anyhow::ensure!(grid >= 3 && grid % 2 == 1, "bad context grid {grid}");
    anyhow::ensure!(
        tile_side.is_multiple_of(TILE_SIDE),
        "tile side {tile_side} is not a multiple of {TILE_SIDE}"
    );
    anyhow::ensure!(
        upscaled_side == TILE_SIDE * grid * (tile_side / TILE_SIDE),
        "upscaled sheet side {upscaled_side} does not match grid {grid} and tile {tile_side}"
    );
    anyhow::ensure!(
        upscaled.len() == (upscaled_side * upscaled_side * 4) as usize,
        "upscaled sheet is {} bytes, expected {}",
        upscaled.len(),
        upscaled_side * upscaled_side * 4
    );

    let offset = (grid / 2) * tile_side;
    let mut out = Vec::with_capacity((tile_side * tile_side * 4) as usize);

    for y in 0..tile_side {
        let start = ((offset + y) * upscaled_side + offset) as usize * 4;

        out.extend_from_slice(&upscaled[start..start + (tile_side * 4) as usize]);
    }

    Ok(out)
}

/// Overwrites the outer [`SEAM_BAND`] texels of every edge with the source edge.
///
/// Every output texel `(x, y)` belongs to source texel `(x / S, y / S)`; the
/// lock writes the exact source colour of the outermost source row/column. That
/// is the identity expansion of the edge, so two adjacent tiles meet with the
/// same two colours the original map had.
pub fn lock_seams(output: &mut [u8], side: u32, source: &[u8], source_side: u32) -> Result<()> {
    anyhow::ensure!(
        source_side > 0 && side > 0 && side.is_multiple_of(source_side),
        "output side {side} is not an integer multiple of source side {source_side}"
    );
    anyhow::ensure!(
        output.len() == (side * side * 4) as usize,
        "output tile is {} bytes, expected {}",
        output.len(),
        side * side * 4
    );
    anyhow::ensure!(
        source.len() == (source_side * source_side * 4) as usize,
        "source tile is {} bytes, expected {}",
        source.len(),
        source_side * source_side * 4
    );

    let scale = side / source_side;
    let band = SEAM_BAND.min(side / 2);
    let source_side = source_side as usize;
    let side_usize = side as usize;

    // Left and right source columns for every output row.
    for y in 0..side {
        let row = (y / scale) as usize;
        let left = (row * source_side) * 4;
        let right = (row * source_side + source_side - 1) * 4;

        for offset in 0..band as usize {
            let at = (y as usize * side_usize + offset) * 4;
            output[at..at + 4].copy_from_slice(&source[left..left + 4]);

            let at = (y as usize * side_usize + side_usize - 1 - offset) * 4;
            output[at..at + 4].copy_from_slice(&source[right..right + 4]);
        }
    }

    // Top and bottom source rows for every output column.
    for x in 0..side {
        let column = (x / scale) as usize;
        let top = column * 4;
        let bottom = ((source_side - 1) * source_side + column) * 4;

        for offset in 0..band as usize {
            let at = (offset * side_usize + x as usize) * 4;
            output[at..at + 4].copy_from_slice(&source[top..top + 4]);

            let at = ((side_usize - 1 - offset) * side_usize + x as usize) * 4;
            output[at..at + 4].copy_from_slice(&source[bottom..bottom + 4]);
        }
    }

    Ok(())
}

/// Composes the `grid × grid` context sheet of the map cell `(cx, cy)`.
///
/// Coordinates are clamped at the map border (edge replication), and a cell whose
/// tile id is outside the tile set falls back to the centre tile: the sheet is
/// always opaque and always has a well-defined centre.
pub fn compose_sheet(
    map: &WrlMap,
    palette: &MapPalette,
    grid: u32,
    cx: usize,
    cy: usize,
) -> Result<Vec<u8>> {
    anyhow::ensure!(
        grid >= 3 && grid % 2 == 1,
        "the context grid must be odd and at least 3, got {grid}"
    );

    let (width, height) = (map.width() as usize, map.height() as usize);
    anyhow::ensure!(
        cx < width && cy < height,
        "cell ({cx}, {cy}) is outside the map"
    );

    let cells = map.tile_map();
    let half = grid as isize / 2;
    let side = TILE_SIDE as usize;
    let sheet_side = side * grid as usize;
    let mut tiles = Vec::with_capacity((grid * grid) as usize);

    for gy in 0..grid as isize {
        for gx in 0..grid as isize {
            let mx = (cx as isize + gx - half).clamp(0, width as isize - 1) as usize;
            let my = (cy as isize + gy - half).clamp(0, height as isize - 1) as usize;
            let id = cells[my * width + mx];
            let rgba = match map.tile_pixels(id) {
                Some(raw) => expand_tile(raw, palette),
                None => {
                    let centre_raw =
                        map.tile_pixels(cells[cy * width + cx]).with_context(|| {
                            format!("the centre tile is missing in cell ({cx}, {cy})")
                        })?;

                    expand_tile(centre_raw, palette)
                }
            };

            tiles.push(rgba);
        }
    }

    let mut sheet = Vec::with_capacity(sheet_side * sheet_side * 4);

    // Assemble row-major: for every sheet row, append the row of each tile of
    // that grid row in turn.
    for gy in 0..grid as usize {
        for row in 0..side {
            for gx in 0..grid as usize {
                let tile = &tiles[gy * grid as usize + gx];
                let start = (row * side) * 4;

                sheet.extend_from_slice(&tile[start..start + side * 4]);
            }
        }
    }

    Ok(sheet)
}

/// A `grid × grid` sheet filled with one tile (a tile never placed on its map).
///
/// The centre is the tile itself and every neighbour is the same tile: there is
/// no real context to show, so the sheet must not pretend otherwise.
pub fn self_sheet(tile: &[u8], grid: u32) -> Vec<u8> {
    let side = TILE_SIDE as usize;
    let sheet_side = side * grid as usize;
    let mut sheet = Vec::with_capacity(sheet_side * sheet_side * 4);

    for _ in 0..grid {
        for row in 0..side {
            let start = row * side * 4;

            for _ in 0..grid {
                sheet.extend_from_slice(&tile[start..start + side * 4]);
            }
        }
    }

    sheet
}

/// The first map cell of every tile id, in row-major order.
///
/// A tile may be placed many times with different neighbours; the context sheet
/// of a bank asset uses the first occurrence, which makes the export
/// deterministic. Ids that are never placed are absent.
pub fn first_occurrences(map: &WrlMap) -> BTreeMap<u16, (usize, usize)> {
    let (width, height) = (map.width() as usize, map.height() as usize);
    let cells = map.tile_map();
    let mut occurrences = BTreeMap::new();

    for y in 0..height {
        for x in 0..width {
            occurrences.entry(cells[y * width + x]).or_insert((x, y));
        }
    }

    occurrences
}

/// Axis of an adjacent tile pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeamAxis {
    /// `first` is left of `second`.
    Horizontal,
    /// `first` is above `second`.
    Vertical,
}

impl SeamAxis {
    /// Stable name for reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// One unique adjacent tile pair of a map.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SeamPair {
    /// Planet (`GREEN_1`, …) whose palette the tiles use.
    pub world: String,
    /// Orientation of the adjacency.
    pub axis: SeamAxis,
    /// Left/top tile id.
    pub first: u16,
    /// Right/bottom tile id.
    pub second: u16,
}

impl SeamPair {
    /// Human-readable pair (`GREEN_1 000|001 horizontal`).
    pub fn label(&self) -> String {
        format!(
            "{} {:03}|{:03} {}",
            self.world,
            self.first,
            self.second,
            self.axis.name()
        )
    }
}

/// Result of comparing one adjacent pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PairOutcome {
    /// At least one boundary row changed one of the two colours.
    pub drift: bool,
    /// At least one row changed the equal/different relation of the pair.
    pub relation_drift: bool,
    /// Source rows with a changed boundary colour.
    pub drift_rows: u64,
    /// Source rows with a changed boundary relation.
    pub relation_rows: u64,
    /// Largest per-channel difference observed.
    pub max_delta: u8,
}

/// One boundary sample: `(colour changed, relation changed, max delta)`.
fn boundary_sample(
    source_first: &[u8],
    source_second: &[u8],
    derived_first: &[u8],
    derived_second: &[u8],
) -> (bool, bool, u8) {
    let source_equal = source_first[..3] == source_second[..3];
    let derived_equal = derived_first[..3] == derived_second[..3];
    let mut changed = false;
    let mut max_delta = 0_u8;

    for (expected, actual) in [
        (source_first, derived_first),
        (source_second, derived_second),
    ] {
        for channel in 0..3 {
            max_delta = max_delta.max(expected[channel].abs_diff(actual[channel]));
        }

        if expected[..3] != actual[..3] {
            changed = true;
        }
    }

    (changed, source_equal != derived_equal, max_delta)
}

/// Compares the seam band of one adjacent pair.
///
/// `first`, `second` are the derived `side × side` tiles; `source_first`,
/// `source_second` are the original `source_side × source_side` tiles. `side`
/// must be `source_side · scale`. Both the outer [`SEAM_BAND`] output texels and
/// all `scale` sub-rows of a source row are compared.
#[allow(clippy::too_many_arguments)]
pub fn compare_pair(
    first: &[u8],
    second: &[u8],
    source_first: &[u8],
    source_second: &[u8],
    side: u32,
    source_side: u32,
    axis: SeamAxis,
    scale: u32,
) -> Result<PairOutcome> {
    anyhow::ensure!(
        side == source_side * scale,
        "derived side {side} is not {source_side} x {scale}"
    );
    let expected_derived = (side * side * 4) as usize;
    let expected_source = (source_side * source_side * 4) as usize;

    for (label, buffer) in [("first", first), ("second", second)] {
        anyhow::ensure!(
            buffer.len() == expected_derived,
            "the {label} derived tile is {} bytes, expected {expected_derived}",
            buffer.len()
        );
    }

    for (label, buffer) in [("first", source_first), ("second", source_second)] {
        anyhow::ensure!(
            buffer.len() == expected_source,
            "the {label} source tile is {} bytes, expected {expected_source}",
            buffer.len()
        );
    }

    let band = SEAM_BAND.min(side / 2);
    let source_side = source_side as usize;
    let side_usize = side as usize;
    let scale = scale as usize;
    let mut outcome = PairOutcome::default();

    for r in 0..source_side {
        let mut row_exact = false;
        let mut row_relation = false;

        for offset in 0..band as usize {
            for sub in 0..scale {
                let (source_at_first, source_at_second, derived_at_first, derived_at_second) =
                    match axis {
                        SeamAxis::Horizontal => {
                            let y = r * scale + sub;
                            let source_x = (side_usize - 1 - offset) / scale;
                            let source_second_x = offset / scale;

                            (
                                (r * source_side + source_x) * 4,
                                (r * source_side + source_second_x) * 4,
                                (y * side_usize + side_usize - 1 - offset) * 4,
                                (y * side_usize + offset) * 4,
                            )
                        }
                        SeamAxis::Vertical => {
                            let x = r * scale + sub;
                            let source_y = (side_usize - 1 - offset) / scale;
                            let source_second_y = offset / scale;

                            (
                                (source_y * source_side + r) * 4,
                                (source_second_y * source_side + r) * 4,
                                ((side_usize - 1 - offset) * side_usize + x) * 4,
                                (offset * side_usize + x) * 4,
                            )
                        }
                    };

                let (exact, relation, delta) = boundary_sample(
                    &source_first[source_at_first..source_at_first + 4],
                    &source_second[source_at_second..source_at_second + 4],
                    &first[derived_at_first..derived_at_first + 4],
                    &second[derived_at_second..derived_at_second + 4],
                );

                row_exact |= exact;
                row_relation |= relation;
                outcome.max_delta = outcome.max_delta.max(delta);
            }
        }

        if row_exact {
            outcome.drift = true;
            outcome.drift_rows += 1;
        }

        if row_relation {
            outcome.relation_drift = true;
            outcome.relation_rows += 1;
        }
    }

    Ok(outcome)
}

/// Summary of the seam metric over every adjacent pair of a bank or a mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeamReport {
    /// Unique adjacent pairs checked.
    pub pairs: usize,
    /// Source boundary rows compared (`pairs × 64`).
    pub boundary_rows: u64,
    /// Pairs where at least one boundary colour changed.
    pub drift_pairs: usize,
    /// Boundary rows where a colour changed.
    pub drift_rows: u64,
    /// Pairs where the equal/different relation changed.
    pub relation_pairs: usize,
    /// Boundary rows where the relation changed.
    pub relation_rows: u64,
    /// Largest per-channel difference seen.
    pub max_delta: u8,
    /// First few deviating pairs (for the report).
    pub examples: Vec<SeamPair>,
    /// Source texels of the bank that are not map-palette colours.
    pub palette_escapes: u64,
    /// Source texels of the bank whose alpha is not `255`.
    pub alpha_escapes: u64,
}

impl SeamReport {
    /// Maximum number of deviating pairs kept for the report.
    pub const MAX_EXAMPLES: usize = 8;

    /// The hard gate: no colour and no relation drift.
    pub fn passed(&self) -> bool {
        self.drift_pairs == 0 && self.relation_pairs == 0
    }

    /// Adds one pair to the report.
    pub fn add(&mut self, pair: &SeamPair, outcome: PairOutcome) {
        self.pairs += 1;
        self.boundary_rows += u64::from(TILE_SIDE);

        if outcome.drift {
            self.drift_pairs += 1;
        }

        if outcome.relation_drift {
            self.relation_pairs += 1;
        }

        self.drift_rows += outcome.drift_rows;
        self.relation_rows += outcome.relation_rows;
        self.max_delta = self.max_delta.max(outcome.max_delta);

        if (outcome.drift || outcome.relation_drift) && self.examples.len() < Self::MAX_EXAMPLES {
            self.examples.push(pair.clone());
        }
    }
}

/// Where the seam report takes its derived tiles from.
#[derive(Debug, Clone, Copy)]
pub enum SeamSource<'a> {
    /// The PNG sources already on disk (`check`).
    Bank(&'a ArtBank),
    /// A deterministic tile mode computed from `.WRL` (`seams`).
    Mode(TileMode),
}

/// Every unique adjacent tile pair of a map, horizontal and vertical.
pub fn adjacency_pairs(map: &WrlMap, world: &str) -> Vec<SeamPair> {
    let width = map.width() as usize;
    let height = map.height() as usize;
    let count = map.tile_count();
    let cells = map.tile_map();
    let mut pairs = BTreeSet::new();

    for y in 0..height {
        for x in 0..width {
            let id = cells[y * width + x];

            if id >= count {
                continue;
            }

            if x + 1 < width {
                let right = cells[y * width + x + 1];

                if right < count {
                    pairs.insert(SeamPair {
                        world: world.to_string(),
                        axis: SeamAxis::Horizontal,
                        first: id,
                        second: right,
                    });
                }
            }

            if y + 1 < height {
                let below = cells[(y + 1) * width + x];

                if below < count {
                    pairs.insert(SeamPair {
                        world: world.to_string(),
                        axis: SeamAxis::Vertical,
                        first: id,
                        second: below,
                    });
                }
            }
        }
    }

    pairs.into_iter().collect()
}

/// Builds the seam report of a bank or of a deterministic tile mode at `scale`.
///
/// For a bank it also counts the two source gates of the tile class: every PNG
/// texel must be an exact map-palette colour and fully opaque. The report is
/// computed per planet (the palette is per map): one planet's tile sources stay
/// resident at a time, and a tag is read exactly once per scale.
pub fn seam_report(data: &GameData, scale: u32, source: SeamSource<'_>) -> Result<SeamReport> {
    anyhow::ensure!(
        scale == 2 || scale == 4,
        "the bank only has x2 and x4, not x{scale}"
    );

    let mut report = SeamReport::default();

    for world in data.worlds() {
        let map = data.wrl(world)?;
        let palette = MapPalette::from_wrl(map.palette());
        let pairs = adjacency_pairs(&map, world);

        if pairs.is_empty() {
            continue;
        }

        let occurrences = first_occurrences(&map);
        let mask = palette.color_mask();
        let mut sources: BTreeMap<u16, Vec<u8>> = BTreeMap::new();
        let mut derived: BTreeMap<u16, Vec<u8>> = BTreeMap::new();

        for id in 0..map.tile_count() {
            let raw = map
                .tile_pixels(id)
                .with_context(|| format!("tile {id} is missing from `{world}`"))?;
            let source_rgba = expand_tile(raw, &palette);
            let produced = match source {
                SeamSource::Bank(bank) => {
                    let tag = terrain_tag(world, id, scale);
                    let path = bank.sources(scale).join(format!("{tag}.png"));
                    let (width, height, rgba) = png::read(&path)
                        .with_context(|| format!("cannot read the bank tile {}", path.display()))?;

                    anyhow::ensure!(
                        (width, height) == (TILE_SIDE * scale, TILE_SIDE * scale),
                        "{} is {width}x{height}, expected {}x{}",
                        path.display(),
                        TILE_SIDE * scale,
                        TILE_SIDE * scale
                    );

                    let (palette_escapes, alpha_escapes) = scan_palette(&rgba, &mask);

                    report.palette_escapes += palette_escapes;
                    report.alpha_escapes += alpha_escapes;

                    rgba
                }
                SeamSource::Mode(mode) if mode.uses_sheet() => {
                    let sheet = match occurrences.get(&id) {
                        Some((cx, cy)) => compose_sheet(&map, &palette, DEFAULT_GRID, *cx, *cy)?,
                        None => self_sheet(&source_rgba, DEFAULT_GRID),
                    };

                    scale_sheet_center(&sheet, DEFAULT_GRID, scale, &palette, mode, &source_rgba)?
                }
                SeamSource::Mode(mode) => scale_tile(&source_rgba, scale, &palette, mode)?,
            };

            sources.insert(id, source_rgba);
            derived.insert(id, produced);
        }

        for pair in &pairs {
            let outcome = compare_pair(
                &derived[&pair.first],
                &derived[&pair.second],
                &sources[&pair.first],
                &sources[&pair.second],
                TILE_SIDE * scale,
                TILE_SIDE,
                pair.axis,
                scale,
            )?;

            report.add(pair, outcome);
        }
    }

    Ok(report)
}

/// Counts source texels outside the map palette and texels that are not opaque.
fn scan_palette(rgba: &[u8], mask: &[u8]) -> (u64, u64) {
    let mut palette_escapes = 0_u64;
    let mut alpha_escapes = 0_u64;

    for texel in rgba.chunks_exact(4) {
        if texel[3] != u8::MAX {
            alpha_escapes += 1;
        }

        if !mask_contains(mask, [texel[0], texel[1], texel[2]]) {
            palette_escapes += 1;
        }
    }

    (palette_escapes, alpha_escapes)
}

#[cfg(test)]
#[path = "tile_scale_tests.rs"]
mod tests;
