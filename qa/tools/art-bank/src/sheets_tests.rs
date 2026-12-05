//! Unit tests of the tile AI previews (`art-bank::sheets`).

use super::*;

#[test]
fn terrain_base_tags_round_trip() {
    assert_eq!(
        parse_terrain_base("terrain_tile_GREEN_1_000"),
        Some(("GREEN_1", 0))
    );
    assert_eq!(
        parse_terrain_base("terrain_tile_DESERT_6_337"),
        Some(("DESERT_6", 337)),
        "the world name contains an underscore and a digit"
    );
    assert_eq!(
        parse_terrain_base("terrain_tile_SNOW_2_154"),
        Some(("SNOW_2", 154))
    );
    assert_eq!(parse_terrain_base("unit_sprite_TANK_000"), None);
    assert_eq!(parse_terrain_base("terrain_tile_GREEN_1"), None);
    assert_eq!(parse_terrain_base("terrain_tile_GREEN_1_abc"), None);
    assert_eq!(parse_terrain_base("terrain_tile__000"), None);
    assert_eq!(parse_terrain_base("terrain_tile_GREEN_1_1000"), None);
}

#[test]
fn a_sheet_scale_is_derived_from_its_size() {
    assert_eq!(
        sheet_scale(TILE_SIDE * 3 * 2, TILE_SIDE * 3 * 2, 3),
        Some(2)
    );
    assert_eq!(
        sheet_scale(TILE_SIDE * 3 * 4, TILE_SIDE * 3 * 4, 3),
        Some(4)
    );
    assert_eq!(sheet_scale(TILE_SIDE * 3, TILE_SIDE * 3, 3), None);
    assert_eq!(
        sheet_scale(TILE_SIDE * 3 * 2 + 1, TILE_SIDE * 3 * 2, 3),
        None
    );
    assert_eq!(sheet_scale(TILE_SIDE * 3 * 3, TILE_SIDE * 3 * 3, 3), None);
}

#[test]
fn the_self_sheet_replicates_the_tile() {
    let tile: Vec<u8> = (0..TILE_SIDE * TILE_SIDE)
        .flat_map(|texel| {
            let value = (texel % 251) as u8;

            [value, value / 2, value / 3, 255]
        })
        .collect();
    let sheet = crate::tile_scale::self_sheet(&tile, 3);
    let side = (TILE_SIDE * 3) as usize;

    assert_eq!(sheet.len(), side * side * 4);

    for y in 0..side {
        for x in 0..side {
            let source =
                ((y % TILE_SIDE as usize) * TILE_SIDE as usize + (x % TILE_SIDE as usize)) * 4;
            let at = (y * side + x) * 4;

            assert_eq!(
                &sheet[at..at + 4],
                &tile[source..source + 4],
                "texel ({x}, {y})"
            );
        }
    }
}

#[test]
fn the_manifest_round_trips_through_json() {
    let manifest = SheetManifest {
        version: 1,
        grid: 3,
        tile_side: TILE_SIDE,
        entries: vec![SheetEntry {
            sheet: "sheets/terrain_tile_GREEN_1_000_sheet3x3.png".to_string(),
            single: "singles/terrain_tile_GREEN_1_000.png".to_string(),
            world: "GREEN_1".to_string(),
            tile_id: 0,
            centre: "terrain_tile_GREEN_1_000".to_string(),
            tags: vec![
                "terrain_tile_GREEN_1_000".to_string(),
                "terrain_tile_GREEN_1_007".to_string(),
            ],
        }],
    };

    let json = serde_json::to_string_pretty(&manifest).unwrap();
    let read: SheetManifest = serde_json::from_str(&json).unwrap();

    assert_eq!(read, manifest);
}

#[test]
fn the_input_mode_is_parsed_strictly() {
    assert_eq!(
        TileInputMode::parse("sheets").unwrap(),
        TileInputMode::Sheets
    );
    assert_eq!(
        TileInputMode::parse("singles").unwrap(),
        TileInputMode::Singles
    );
    assert!(TileInputMode::parse("sheet").is_err());
    assert!(TileInputMode::parse("").is_err());
}
