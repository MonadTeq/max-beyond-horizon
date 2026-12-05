//! The tag helpers: reading the planet and the tile id back from a terrain tag.
//!
//! Split from `check` under HR-2.2; behaviour-neutral.

use super::*;

/// The planet of a `terrain_tile_<WORLD>_<ID:03>_x<S>` tag.
///
/// A tag without the terrain prefix is returned unchanged (it is not a tile).
pub fn world_of_terrain_tag(tag: &str) -> String {
    let Some(rest) = tag.strip_prefix(AssetClass::TerrainTile.tag_prefix()) else {
        return tag.to_string();
    };
    let rest = rest.rsplit_once('_').map(|(head, _)| head).unwrap_or(rest);
    let rest = rest.rsplit_once('_').map(|(head, _)| head).unwrap_or(rest);

    rest.to_string()
}

/// Tile id of a `terrain_tile_<WORLD>_<ID:03>_x<S>` tag.
pub fn tile_id_of_terrain_tag(tag: &str) -> Option<u16> {
    let rest = tag.strip_prefix(AssetClass::TerrainTile.tag_prefix())?;
    let (rest, _) = rest.rsplit_once('_')?;
    let (_, id) = rest.rsplit_once('_')?;

    id.parse().ok()
}
