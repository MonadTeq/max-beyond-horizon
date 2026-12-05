//! The deterministic tile pipeline: quantization, scaling modes and context
//! sheets.
//!
//! Split from `tile_scale` under HR-2.2; behaviour-neutral.

use super::*;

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
