//! Unit tests of the terrain tiles (`art-bank::tiles`).

use super::*;
use crate::bank::AssetClass;
use crate::tile_scale::{MapPalette, TileMode};

#[test]
fn the_tile_palette_is_expanded_with_full_alpha() {
    let mut rgb = [[0_u8; 3]; 256];
    rgb[3] = [10, 20, 30];
    rgb[9] = [40, 50, 60];
    let palette = MapPalette::from_rgb(rgb);
    let tile = vec![3, 9, 3, 9];

    let rgba = tile_rgba(&tile, &palette);

    assert_eq!(rgba.len(), 16);
    assert_eq!(&rgba[..4], &[10, 20, 30, 255]);
    assert_eq!(&rgba[4..8], &[40, 50, 60, 255]);
}

#[test]
fn the_bank_maps_every_planet_tile_to_its_tag() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let data = GameData::open(&root).unwrap();
    let worlds = tile_worlds(&data).unwrap();
    let mut assets = Vec::new();

    // One world is enough for a unit test: the whole bank is the integration run.
    let (world, tile_count) = worlds
        .iter()
        .find(|(world, count)| world == "GREEN_1" && *count > 0)
        .cloned()
        .expect("GREEN_1 has tiles");

    extract_world(&data, "GREEN_1", 2, TileMode::Identity, &mut assets).unwrap();

    assert_eq!(assets.len(), usize::from(tile_count));
    assert_eq!(assets[0].tag, format!("terrain_tile_{world}_000_x2"));
    assert_eq!(assets[0].class, AssetClass::TerrainTile);
    assert_eq!((assets[0].width, assets[0].height), (128, 128));
    assert!(assets[0].rgba.chunks_exact(4).all(|texel| texel[3] == 255));
}
