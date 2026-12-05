//! Terrain tiles: one pre-baked RGBA picture per unique `(world, tile_id)` pair.
//!
//! A `.WRL` map stores palette indices; the client bakes the map palette
//! (`max_render::terrain::palette_from_wrl`) exactly once into the tile pixels and
//! then draws them with nearest sampling — there are no team colours, brightness
//! levels or palette cycles on terrain (`remaster-hd.md` §R3).
//!
//! Phase 0 authored every tile as the exact `×S` nearest upscale of the baked
//! RGBA. Phase 2 replaces that placeholder with the tile pipeline of
//! [`crate::tile_scale`]:
//!
//! * **xBRZ** upscales the RGBA tile (or a `3 × 3` context sheet, for the sheet
//!   modes) by `×2`/`×4`;
//! * the blended result is quantized to the **map palette**, so every output
//!   texel is again a colour the original map can draw;
//! * the production default (`xbrz-locked`) also locks the outer 1–2 px seam band
//!   to the source edge, so adjacent tiles meet with exactly the colours the
//!   original map had.
//!
//! The R3 contract is unchanged: the bank source is pre-baked RGBA, encoded as
//! ETC1S and sampled with nearest.
//!
//! The recipe is `remaster-encode/src/sample.rs`: `WrlMap::parse` +
//! `palette_from_wrl` over the map's own 768-byte palette.

use std::collections::BTreeMap;

use anyhow::{Context, Result};

use crate::bank::{terrain_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::tile_scale::{
    compose_sheet, expand_tile, first_occurrences, scale_sheet_center, scale_tile, MapPalette,
    TileMode, DEFAULT_GRID,
};

/// Side of a `.WRL` tile in source texels (the `Gfx_DecodeMapTile` cell).
pub const TILE_SIDE: u32 = 64;

/// Extracts every tile of every planet at `scale`.
///
/// Returns the number of emitted tiles. Worlds are processed in the client's
/// order (`SNOW_1` … `DESERT_6`) and tiles by ascending id, so the bank is
/// byte-for-byte reproducible.
pub fn extract(
    data: &GameData,
    scale: u32,
    mode: TileMode,
    sink: &mut impl AssetSink,
) -> Result<usize> {
    let mut emitted = 0;

    for world in data.worlds() {
        emitted += extract_world(data, world, scale, mode, sink)?;
    }

    Ok(emitted)
}

/// Extracts the tiles of one planet at `scale` with the selected mode.
pub fn extract_world(
    data: &GameData,
    world: &str,
    scale: u32,
    mode: TileMode,
    sink: &mut impl AssetSink,
) -> Result<usize> {
    let map = data.wrl(world)?;
    let palette = MapPalette::from_wrl(map.palette());
    let occurrences = mode.uses_sheet().then(|| first_occurrences(&map));
    let mut emitted = 0;
    let mut cache: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();

    for tile_id in 0..map.tile_count() {
        let raw = map
            .tile_pixels(tile_id)
            .with_context(|| format!("`{world}` tile {tile_id} is missing bytes"))?;
        anyhow::ensure!(
            raw.len() == (TILE_SIDE * TILE_SIDE) as usize,
            "`{world}` tile {tile_id} has {} bytes, expected {}",
            raw.len(),
            TILE_SIDE * TILE_SIDE
        );

        let scaled = if let Some(occurrences) = &occurrences {
            // The context sheet is per tile id (its first occurrence), so a
            // duplicate texture with another neighbourhood is a separate sheet.
            let source = expand_tile(raw, &palette);
            let sheet = match occurrences.get(&tile_id) {
                Some((cx, cy)) => compose_sheet(&map, &palette, DEFAULT_GRID, *cx, *cy)?,
                None => crate::tile_scale::self_sheet(&source, DEFAULT_GRID),
            };

            scale_sheet_center(&sheet, DEFAULT_GRID, scale, &palette, mode, &source)?
        } else if let Some(found) = cache.get(raw) {
            // Duplicate tile textures are common inside one map; the scale is a
            // pure function of the pixels and the palette, so they share it.
            found.clone()
        } else {
            let source = tile_rgba(raw, &palette);
            let scaled = scale_tile(&source, scale, &palette, mode)?;
            cache.insert(raw.to_vec(), scaled.clone());

            scaled
        };

        sink.asset(Asset::new(
            terrain_tag(world, tile_id, scale),
            TILE_SIDE * scale,
            TILE_SIDE * scale,
            scaled,
        )?)?;
        emitted += 1;
    }

    Ok(emitted)
}

/// Expands palette indices through the map palette (RGBA, alpha 255).
pub fn tile_rgba(tile: &[u8], palette: &MapPalette) -> Vec<u8> {
    expand_tile(tile, palette)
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
