//! Real surface tiles from `.WRL` (what the original draws).
//!
//! In `max_render::map_render` a tile is a procedural placeholder: the base color
//! of the surface + a checkerboard pattern (this shows up as "some nonsense" instead of ground).
//! The original (and the C++ port, `Gfx_DecodeMapTile`) takes the **tile pixels** from the map:
//! `.WRL` stores `tile_ids: u16[W*H]`, `tile_count` and a buffer of `tile_count × 64×64`
//! palette indices plus the 256×RGB palette itself — all of this is already parsed by
//! [`max_assets::wrl::WrlMap`], but the renderer did not use it.
//!
//! Here — [`TerrainAtlas`] (palette + tiles + id map) and blitting of the visible part of
//! the map into [`RgbaBuffer`] taking the zoom/camera [`Viewport`] into account. Scaling is
//! nearest-neighbour, like `Gfx_ZoomLevel` in the original.
//!
//! The `.WRL` palette may be 6-bit (VGA, values `0..=63`) — such channels
//! are stretched to the full range, otherwise the map would look almost black.

use max_assets::wrl::{WrlMap, PALETTE_COLORS, PALETTE_STRIDE, TILE_PIXELS, TILE_SIZE};

use crate::buffer::{Rgba, RgbaBuffer};
use crate::viewport::Viewport;

/// `.WRL` palette in RGBA (index → color).
pub type PaletteRgba = [[u8; 4]; PALETTE_COLORS];

/// Planet surface tiles: palette + tile pixels + the `tile_id` map.
#[derive(Clone, PartialEq, Eq)]
pub struct TerrainAtlas {
    palette: PaletteRgba,
    /// `tile_count × TILE_PIXELS` palette indices (1 byte per pixel).
    tiles: Vec<u8>,
    /// `W*H` tile identifiers (row-major).
    tile_ids: Vec<u16>,
    tile_count: u16,
    width: i16,
    height: i16,
}

impl TerrainAtlas {
    /// Builds the atlas from a parsed `.WRL` map.
    pub fn from_wrl(wrl: &WrlMap) -> Self {
        Self {
            palette: palette_from_wrl(wrl.palette()),
            tiles: wrl.tiles().to_vec(),
            tile_ids: wrl.tile_map().to_vec(),
            tile_count: wrl.tile_count(),
            width: wrl.width(),
            height: wrl.height(),
        }
    }

    /// Palette of the atlas.
    pub fn palette(&self) -> &PaletteRgba {
        &self.palette
    }

    /// Map size in cells.
    pub fn size(&self) -> (i16, i16) {
        (self.width, self.height)
    }

    /// Synthetic atlas for tests in sibling modules (the fields are private to
    /// this module).
    #[cfg(test)]
    pub(crate) fn from_test_parts(
        palette: PaletteRgba,
        tiles: Vec<u8>,
        tile_ids: Vec<u16>,
        width: i16,
        height: i16,
    ) -> Self {
        let tile_count = u16::try_from(tiles.len() / TILE_PIXELS).unwrap_or(0);

        Self {
            palette,
            tiles,
            tile_ids,
            tile_count,
            width,
            height,
        }
    }

    /// Number of unique tiles.
    pub fn tile_count(&self) -> u16 {
        self.tile_count
    }

    /// `true` if there are no tiles (nothing to draw).
    pub fn is_empty(&self) -> bool {
        self.tile_count == 0 || self.tiles.is_empty() || self.tile_ids.is_empty()
    }

    /// Tile pixel by coordinates inside the tile (0..64).
    pub fn tile_pixel(&self, tile_id: u16, x: u32, y: u32) -> Option<Rgba> {
        if tile_id >= self.tile_count || x as usize >= TILE_SIZE || y as usize >= TILE_SIZE {
            return None;
        }

        let index = tile_id as usize * TILE_PIXELS + y as usize * TILE_SIZE + x as usize;
        let color = *self.tiles.get(index)?;
        let entry = self.palette[color as usize];

        Some(Rgba::rgb(entry[0], entry[1], entry[2]))
    }

    /// Palette indices of one tile (row-major, `64 × 64`).
    ///
    /// The HD terrain atlas maps an upscaled texel back to the index to animate
    /// the palette-cycle surfaces (water).
    pub fn tile_indices(&self, tile_id: u16) -> Option<&[u8]> {
        if tile_id >= self.tile_count {
            return None;
        }

        let base = tile_id as usize * TILE_PIXELS;

        self.tiles.get(base..base + TILE_PIXELS)
    }

    /// `tile_id` of a map cell.
    pub fn tile_id_at(&self, grid_x: i16, grid_y: i16) -> Option<u16> {
        if grid_x < 0 || grid_y < 0 || grid_x >= self.width || grid_y >= self.height {
            return None;
        }

        let index = grid_y as usize * self.width as usize + grid_x as usize;

        self.tile_ids.get(index).copied()
    }

    /// Draws the visible map cells into `dst`; returns the number of cells.
    pub fn render_into(&self, dst: &mut RgbaBuffer, viewport: &Viewport) -> u32 {
        self.render_into_with_palette(dst, viewport, &self.palette)
    }

    /// Draws the visible map cells through an **animated** palette snapshot.
    ///
    /// `palette` is the same 256-entry table [`Self::palette`] exposes, but with
    /// the palette cycles applied ([`crate::palette::rotate_palette`]): the
    /// original rotates system-palette slots 96–127, which is what makes the
    /// water surface move. The geometry is unchanged.
    pub fn render_into_with_palette(
        &self,
        dst: &mut RgbaBuffer,
        viewport: &Viewport,
        palette: &PaletteRgba,
    ) -> u32 {
        if self.is_empty() {
            return 0;
        }

        let Some(range) = viewport.visible_tiles() else {
            return 0;
        };

        let mut painted = 0;

        for (grid_x, grid_y) in range.cells() {
            let rect = viewport.tile_rect(grid_x, grid_y);

            if self.render_tile_into_with_palette(dst, (grid_x, grid_y), rect, palette) > 0 {
                painted += 1;
            }
        }

        painted
    }

    /// Draws one cell into the `rect` rectangle (takes the zoom into account by stretching).
    pub fn render_tile_into(
        &self,
        dst: &mut RgbaBuffer,
        grid: (i16, i16),
        rect: crate::buffer::PixelRect,
    ) -> u32 {
        self.render_tile_into_with_palette(dst, grid, rect, &self.palette)
    }

    /// [`Self::render_tile_into`] with an explicit palette table.
    pub fn render_tile_into_with_palette(
        &self,
        dst: &mut RgbaBuffer,
        grid: (i16, i16),
        rect: crate::buffer::PixelRect,
        palette: &PaletteRgba,
    ) -> u32 {
        if rect.width <= 0 || rect.height <= 0 || rect.is_empty() {
            return 0;
        }

        let Some(tile_id) = self.tile_id_at(grid.0, grid.1) else {
            return 0;
        };

        if tile_id >= self.tile_count {
            return 0;
        }

        let base = tile_id as usize * TILE_PIXELS;
        let Some(pixels) = self.tiles.get(base..base + TILE_PIXELS) else {
            return 0;
        };

        // Pixel coordinate maps are computed once per cell: `rect` may be
        // smaller/larger than 64 (zoom), while inside the cell the scale is the same.
        let rows: Vec<usize> = (0..rect.height as usize)
            .map(|local_y| (local_y * TILE_SIZE / rect.height as usize) * TILE_SIZE)
            .collect();
        let columns: Vec<usize> = (0..rect.width as usize)
            .map(|local_x| local_x * TILE_SIZE / rect.width as usize)
            .collect();

        let mut painted = 0;

        for (local_y, row) in rows.iter().enumerate() {
            for (local_x, column) in columns.iter().enumerate() {
                let color_index = pixels[row + column] as usize;
                let entry = palette[color_index];

                if dst.set(
                    rect.ulx + local_x as i32,
                    rect.uly + local_y as i32,
                    Rgba::rgb(entry[0], entry[1], entry[2]),
                ) {
                    painted += 1;
                }
            }
        }

        painted
    }

    /// Draws a cell by sampling **exactly like `Gfx_DecodeMapTile`** of the original
    /// (`gfx.cpp:125-210`) — this is needed for the landing screen (zoom 4), where C++
    /// reduces a 64×64 tile to 4×4 pixels.
    ///
    /// The difference from [`TerrainAtlas::render_tile_into`]: there each screen
    /// pixel takes the start of an equal block (`x * 64 / width`), while the original
    /// stretches the tile at the edges:
    ///
    /// ```text
    /// factor = ((64 - 1) << 16) / (size - 1) + 8;
    /// source = (i * factor) >> 16;          // size = 4 -> 0, 21, 42, 63
    /// ```
    ///
    /// With `size == 64` both formulas give an identical sample.
    pub fn render_tile_cpp_into(
        &self,
        dst: &mut RgbaBuffer,
        grid: (i16, i16),
        rect: crate::buffer::PixelRect,
    ) -> u32 {
        self.render_tile_cpp_into_with_palette(dst, grid, rect, &self.palette)
    }

    /// [`Self::render_tile_cpp_into`] with an explicit palette table.
    pub fn render_tile_cpp_into_with_palette(
        &self,
        dst: &mut RgbaBuffer,
        grid: (i16, i16),
        rect: crate::buffer::PixelRect,
        palette: &PaletteRgba,
    ) -> u32 {
        if rect.width <= 0 || rect.height <= 0 || rect.is_empty() {
            return 0;
        }

        let Some(tile_id) = self.tile_id_at(grid.0, grid.1) else {
            return 0;
        };

        if tile_id >= self.tile_count {
            return 0;
        }

        let base = tile_id as usize * TILE_PIXELS;
        let Some(pixels) = self.tiles.get(base..base + TILE_PIXELS) else {
            return 0;
        };

        let columns = cpp_tile_sample_offsets(rect.width);
        let rows: Vec<usize> = cpp_tile_sample_offsets(rect.height)
            .into_iter()
            .map(|row| row * TILE_SIZE)
            .collect();
        let mut painted = 0;

        for (local_y, row) in rows.iter().enumerate() {
            for (local_x, column) in columns.iter().enumerate() {
                let color_index = pixels[row + column] as usize;
                let entry = palette[color_index];

                if dst.set(
                    rect.ulx + local_x as i32,
                    rect.uly + local_y as i32,
                    Rgba::rgb(entry[0], entry[1], entry[2]),
                ) {
                    painted += 1;
                }
            }
        }

        painted
    }
}

/// Offsets of the source tile pixels for `size` screen pixels —
/// verbatim `map_tile_zoom_factor` from `Gfx_DecodeMapTile` (`gfx.cpp:128`).
///
/// `size == 1` — the single tile pixel (C++ would divide by zero).
pub fn cpp_tile_sample_offsets(size: i32) -> Vec<usize> {
    cpp_tile_sample_offsets_for(TILE_SIZE, size)
}

/// The same `Gfx_DecodeMapTile` sampling for a source of `source` pixels.
///
/// The original tile is `64×64`; R3 feeds this function the dimensions of a
/// pre-baked HD tile (`64·S`, [`crate::hd_terrain::HdTerrainAtlas`]) so the
/// coordinate mapping is identical to [`cpp_tile_sample_offsets`] at the HD
/// resolution.
///
/// ```text
/// factor = ((source - 1) << 16) / (size - 1) + 8;
/// offset = (i * factor) >> 16;
/// ```
///
/// `size == source` yields the identity offsets, so a 1:1 HD tile keeps every
/// texel.
pub fn cpp_tile_sample_offsets_for(source: usize, size: i32) -> Vec<usize> {
    let size = size.max(1) as usize;

    if size == 1 {
        return vec![0];
    }

    if source == 0 {
        return Vec::new();
    }

    let factor = (((source as i32 - 1) << 16) / (size as i32 - 1) + 8) as u32;

    (0..size)
        .map(|index| ((index as u32 * factor) >> 16) as usize)
        .collect()
}

impl std::fmt::Debug for TerrainAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerrainAtlas")
            .field("size", &(self.width, self.height))
            .field("tile_count", &self.tile_count)
            .field("tiles_bytes", &self.tiles.len())
            .finish()
    }
}

/// `.WRL` palette (768 bytes RGB) in RGBA, with stretching of the 6-bit channels.
pub fn palette_from_wrl(raw: &[u8]) -> PaletteRgba {
    let mut palette = [[0u8, 0, 0, 255]; PALETTE_COLORS];
    let usable = raw.len().min(PALETTE_COLORS * PALETTE_STRIDE);

    if usable < PALETTE_COLORS * PALETTE_STRIDE {
        return palette;
    }

    // VGA palettes store 6 bits per channel; if the whole file is in 0..=63 — stretch.
    let six_bit = raw[..usable].iter().copied().max().unwrap_or(0) <= 63;

    for (index, entry) in palette.iter_mut().enumerate() {
        let r = raw[index * PALETTE_STRIDE];
        let g = raw[index * PALETTE_STRIDE + 1];
        let b = raw[index * PALETTE_STRIDE + 2];

        let scale = |value: u8| -> u8 {
            if six_bit {
                ((u16::from(value) * 255 + 31) / 63) as u8
            } else {
                value
            }
        };

        *entry = [scale(r), scale(g), scale(b), 255];
    }

    palette
}

#[cfg(test)]
#[path = "terrain_tests.rs"]
mod tests;
