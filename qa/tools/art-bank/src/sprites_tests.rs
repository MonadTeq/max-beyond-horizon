//! Unit tests of the sprite / shadow identity maps (`art-bank::sprites`).

use super::*;
use max_assets::sprite::SpriteFrame;

fn frame(width: u16, height: u16, pixels: Vec<Option<u8>>) -> SpriteFrame {
    SpriteFrame {
        width,
        height,
        hotx: 1,
        hoty: 2,
        rows: Vec::new(),
        pixels,
    }
}

fn shadow(width: u16, height: u16, mask: Vec<bool>) -> ShadowFrame {
    ShadowFrame {
        width,
        height,
        hotx: 0,
        hoty: 0,
        rows: Vec::new(),
        mask,
    }
}

#[test]
fn an_index_map_repeats_the_palette_index_into_blocks() {
    // 2x1 source: painted index 7 and transparent.
    let source = frame(2, 1, vec![Some(7), None]);
    let asset = index_map("TANK", 3, &source, 2).unwrap();

    assert_eq!(asset.tag, "unit_sprite_TANK_003_x2");
    assert_eq!(asset.class, crate::bank::AssetClass::UnitSprite);
    assert_eq!((asset.width, asset.height), (4, 2));

    for y in 0..2u32 {
        for x in 0..4u32 {
            let at = ((y * 4 + x) * 4) as usize;

            if x < 2 {
                assert_eq!(asset.rgba[at], 7, "R is the palette index at ({x}, {y})");
                assert_eq!(asset.rgba[at + 1], 0, "G is unused");
                assert_eq!(asset.rgba[at + 2], 0, "B is unused");
                assert_eq!(asset.rgba[at + 3], 255, "painted texel is opaque");
            } else {
                assert_eq!(&asset.rgba[at..at + 4], &[0, 0, 0, 0], "({x}, {y})");
            }
        }
    }
}

#[test]
fn a_shadow_map_carries_the_level_in_r_and_full_alpha() {
    let source = shadow(2, 1, vec![true, false]);
    // The R4 tag of a shadow is keyed by the body resource (`S_TANK` bytes are
    // `unit_shadow_TANK_*`): that is the name `HdSpriteBank::load` asks for.
    let asset = shadow_map("TANK", 0, &source, 2).unwrap();

    assert_eq!(asset.tag, "unit_shadow_TANK_000_x2");
    assert_eq!(asset.class, crate::bank::AssetClass::UnitShadow);
    assert_eq!((asset.width, asset.height), (4, 2));

    for y in 0..2u32 {
        for x in 0..4u32 {
            let at = ((y * 4 + x) * 4) as usize;
            let expected = if x < 2 { 255 } else { 0 };

            assert_eq!(asset.rgba[at], expected, "mask level at ({x}, {y})");
            assert_eq!(asset.rgba[at + 3], 255, "the mask is fully opaque");
        }
    }
}

#[test]
fn every_sprite_mode_round_trips_its_cli_name() {
    for mode in SpriteMode::ALL {
        assert_eq!(SpriteMode::parse(mode.name()).unwrap(), mode);
        assert_eq!(
            mode.algorithm().is_some(),
            !matches!(mode, SpriteMode::Identity | SpriteMode::Xbrz),
            "{mode:?}"
        );
        assert!(!mode.scaler().is_empty());
    }

    assert!(
        SpriteMode::parse("hq4x").is_err(),
        "only the mode names parse"
    );
    assert_eq!(
        SpriteMode::default(),
        SpriteMode::Xbrz,
        "the production default is xBRZ (owner decision, Phase 4)"
    );
}

#[test]
fn an_algorithmic_mode_keeps_the_tag_and_the_block_size() {
    let mut rgb = [[0_u8; 3]; max_render::palette::PALETTE_SIZE];

    for (index, entry) in rgb.iter_mut().enumerate() {
        let index = index as u8;

        *entry = [index, index.wrapping_mul(7), index.wrapping_mul(13)];
    }

    let palette = crate::scale::PreviewPalette::from_rgb(rgb);
    let source = frame(
        3,
        2,
        vec![Some(1), Some(2), Some(1), Some(2), Some(1), Some(2)],
    );

    for mode in [SpriteMode::Epx, SpriteMode::ScaleFx, SpriteMode::Hqx] {
        let asset = frame_index_map("BOMBER", 7, &source, 4, mode, &palette).unwrap();

        assert_eq!(asset.tag, "unit_sprite_BOMBER_007_x4", "{mode:?}");
        assert_eq!((asset.width, asset.height), (12, 8), "{mode:?}");
        assert!(asset.origin_indices.is_some(), "{mode:?}");
    }
}

#[test]
fn the_bank_uses_the_body_resource_in_the_sprite_and_shadow_tags() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    /// Collects tags only: the pixels of the whole set are far too large for a unit
    /// test, but the naming is exactly what the client's loaders depend on.
    struct Tags(Vec<String>);

    impl crate::bank::AssetSink for Tags {
        fn asset(&mut self, asset: crate::bank::Asset) -> anyhow::Result<()> {
            self.0.push(asset.tag);

            Ok(())
        }
    }

    let data = GameData::open(&root).unwrap();
    let mut sink = Tags(Vec::new());
    let counts = extract(&data, 2, &mut sink).unwrap();

    assert_eq!(counts.frames, 1530, "all body frames are banked");
    assert_eq!(
        sink.0
            .iter()
            .filter(|tag| tag.starts_with("unit_sprite_"))
            .count(),
        1530
    );
    assert_eq!(
        sink.0
            .iter()
            .filter(|tag| tag.starts_with("unit_shadow_"))
            .count(),
        counts.shadow_frames
    );

    assert!(sink.0.contains(&"unit_sprite_TANK_000_x2".to_string()));
    assert!(
        sink.0.contains(&"unit_shadow_TANK_000_x2".to_string()),
        "the TANK shadow is keyed by the body resource, not by S_TANK"
    );
    assert!(
        !sink.0.iter().any(|tag| tag.starts_with("unit_shadow_S_")),
        "a shadow resource name must never appear in a tag"
    );
}

#[test]
fn the_unit_table_of_the_client_is_92_sprites_without_duplicates() {
    // The number is part of the Phase 0 contract: 93 `UNIT_SPRITES` entries minus
    // `MASTER` (no body resource in the game data).
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let data = GameData::open(&root).unwrap();
    let units = data.units();

    assert_eq!(units.len(), 92, "92 unit types have a body sprite");
    assert!(
        units
            .iter()
            .all(|unit| unit.unit_type != max_core::enums::UnitType::MasterBuilder),
        "MASTER is the one type without a body resource"
    );

    let resources = data.sprite_resources();
    let mut unique = resources.clone();
    unique.sort_unstable();
    unique.dedup();

    assert_eq!(
        resources.len(),
        unique.len(),
        "body resources are deduplicated"
    );
}

#[test]
fn the_resource_table_pairs_bodies_with_their_shadow() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let data = GameData::open(&root).unwrap();
    let table = resource_table(&data);

    assert!(!table.is_empty());

    for (body, shadow) in &table {
        assert!(!body.is_empty());
        assert!(
            !body.ends_with(".SPW"),
            "tags use the resource name: {body}"
        );

        if let Some(shadow) = shadow {
            assert!(shadow.starts_with("S_"), "{shadow}");
        }
    }

    assert!(
        table
            .iter()
            .any(|(body, shadow)| body == "TANK" && shadow.as_deref() == Some("S_TANK")),
        "the table is the client's: TANK → S_TANK"
    );
}
