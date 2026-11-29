//! Terrain tiles: one identity RGBA picture per unique `(world, tile_id)` pair.
//!
//! A `.WRL` map stores palette indices; the client bakes the map palette
//! (`max_render::terrain::palette_from_wrl`) exactly once into the tile pixels and
//! then draws them with nearest sampling — there are no team colours, brightness
//! levels or palette cycles on terrain (`remaster-hd.md` §R3). The identity bank
//! therefore only has to repeat every source texel `S × S` times, which is the
//! same transformation the renderer performs when it stretches a `64 × 64` tile
//! into a `64·S` screen cell.
//!
//! The recipe is `remaster-encode/src/sample.rs`: `WrlMap::parse` +
//! `palette_from_wrl` over the map's own 768-byte palette.

use anyhow::{Context, Result};

use crate::bank::{terrain_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::png::nearest_upscale;

/// Side of a `.WRL` tile in source texels (the `Gfx_DecodeMapTile` cell).
pub const TILE_SIDE: u32 = 64;

/// Extracts every tile of every planet at `scale`.
///
/// Returns the number of emitted tiles. Worlds are processed in the client's
/// order (`SNOW_1` … `DESERT_6`) and tiles by ascending id, so the bank is
/// byte-for-byte reproducible.
pub fn extract(data: &GameData, scale: u32, sink: &mut impl AssetSink) -> Result<usize> {
    let mut emitted = 0;

    for world in data.worlds() {
        emitted += extract_world(data, world, scale, sink)?;
    }

    Ok(emitted)
}

/// Extracts the tiles of one planet at `scale`.
pub fn extract_world(
    data: &GameData,
    world: &str,
    scale: u32,
    sink: &mut impl AssetSink,
) -> Result<usize> {
    let map = data.wrl(world)?;
    let palette = max_render::terrain::palette_from_wrl(map.palette());
    let mut emitted = 0;

    for tile_id in 0..map.tile_count() {
        let source = map
            .tile_pixels(tile_id)
            .with_context(|| format!("`{world}` tile {tile_id} is missing bytes"))?;
        anyhow::ensure!(
            source.len() == (TILE_SIDE * TILE_SIDE) as usize,
            "`{world}` tile {tile_id} has {} bytes, expected {}",
            source.len(),
            TILE_SIDE * TILE_SIDE
        );

        let rgba = tile_rgba(source, &palette);

        sink.asset(Asset::new(
            terrain_tag(world, tile_id, scale),
            TILE_SIDE * scale,
            TILE_SIDE * scale,
            nearest_upscale(TILE_SIDE, TILE_SIDE, &rgba, scale),
        )?)?;
        emitted += 1;
    }

    Ok(emitted)
}

/// Expands palette indices through the map palette (RGBA, alpha 255).
fn tile_rgba(tile: &[u8], palette: &[[u8; 4]; 256]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(tile.len() * 4);

    for index in tile {
        rgba.extend_from_slice(&palette[usize::from(*index)]);
    }

    rgba
}

/// The `(world, tile count)` pairs of every planet, for the diagnostics of
/// `check` (which world's tiles a match would load).
pub fn tile_worlds(data: &GameData) -> Result<Vec<(String, u16)>> {
    let mut worlds = Vec::new();

    for world in data.worlds() {
        let map = data.wrl(world)?;

        worlds.push(((*world).to_string(), map.tile_count()));
    }

    Ok(worlds)
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
