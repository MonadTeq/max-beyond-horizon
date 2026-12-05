//! Unit tests of the bank layout, tags and classes (`art-bank::bank`).

use super::*;

#[test]
fn tags_follow_the_remaster_conventions() {
    assert_eq!(
        terrain_tag("GREEN_1", 0, 2),
        "terrain_tile_GREEN_1_000_x2",
        "R3 tag"
    );
    assert_eq!(
        terrain_base_tag("GREEN_1", 0),
        "terrain_tile_GREEN_1_000",
        "scale-less tile tag for the AI previews"
    );
    assert_eq!(
        sprite_tag("TANK", 7, 4),
        "unit_sprite_TANK_007_x4",
        "R4 tag"
    );
    assert_eq!(
        shadow_tag("TANK", 7, 2),
        "unit_shadow_TANK_007_x2",
        "R4 tag"
    );
    assert_eq!(chrome_tag("FRAMEPIC", 2), "chrome_FRAMEPIC_x2", "R5 tag");
    assert_eq!(ui_tag("button_hover", 4), "ui_button_hover_x4", "R5 tag");
    assert_eq!(font_tag_of("FONT5", 2), "font_FONT5_x2", "R6 tag");
}

#[test]
fn the_class_is_derived_from_the_tag_prefix() {
    assert_eq!(
        AssetClass::of_tag("terrain_tile_GREEN_1_000_x2"),
        Some(AssetClass::TerrainTile)
    );
    assert_eq!(
        AssetClass::of_tag("unit_sprite_TANK_000_x2"),
        Some(AssetClass::UnitSprite)
    );
    assert_eq!(
        AssetClass::of_tag("unit_shadow_TANK_000_x2"),
        Some(AssetClass::UnitShadow)
    );
    assert_eq!(
        AssetClass::of_tag("chrome_PANELTOP_x4"),
        Some(AssetClass::Chrome)
    );
    assert_eq!(AssetClass::of_tag("ui_panel_x2"), Some(AssetClass::UiSlot));
    assert_eq!(AssetClass::of_tag("font_FONT1_x2"), Some(AssetClass::Font));
    assert_eq!(AssetClass::of_tag("tank_frame"), None);
    assert_eq!(AssetClass::of_tag("ui_"), Some(AssetClass::UiSlot));
}

#[test]
fn the_scale_is_read_back_from_the_tag() {
    assert_eq!(scale_of_tag("terrain_tile_GREEN_1_000_x2"), Some(2));
    assert_eq!(scale_of_tag("font_FONT5_x4"), Some(4));
    assert_eq!(scale_of_tag("tank_frame"), None);
    assert_eq!(scale_of_tag("ui_panel_x0"), None, "zero is not a scale");
    assert_eq!(scale_of_tag("ui_panel_x"), None);
    assert_eq!(scale_of_tag("ui_panel_x2x"), None);
}

#[test]
fn the_index_domain_classes_are_uastc_and_the_pictures_are_etc1s() {
    for class in AssetClass::ALL {
        let expected = if class.is_index_domain() {
            Codec::Uastc
        } else {
            Codec::Etc1s
        };

        assert_eq!(class.primary_codec(), expected, "{}", class.name());
    }

    assert!(AssetClass::UnitSprite.is_index_domain());
    assert!(AssetClass::UnitShadow.is_index_domain());
    assert!(AssetClass::Font.is_index_domain());
    assert!(!AssetClass::TerrainTile.is_index_domain());
    assert!(!AssetClass::Chrome.is_index_domain());
    assert!(!AssetClass::UiSlot.is_index_domain());
}

#[test]
fn an_asset_derives_its_class_and_scale_and_validates_the_buffer() {
    let asset = Asset::new("ui_panel_x2".to_string(), 2, 2, vec![7; 16]).unwrap();

    assert_eq!(asset.class, AssetClass::UiSlot);
    assert_eq!(asset.scale, 2);
    assert_eq!(asset.file_name(), "ui_panel_x2.png");

    assert!(Asset::new("tank_frame".to_string(), 2, 2, vec![0; 16]).is_err());
    assert!(Asset::new("ui_panel_x2".to_string(), 2, 2, vec![0; 15]).is_err());
    assert!(Asset::new("ui_panel".to_string(), 2, 2, vec![0; 16]).is_err());
    assert!(Asset::new("ui_panel_x2".to_string(), 0, 2, vec![0; 0]).is_err());
}

#[test]
fn the_bank_has_no_allowlisted_gaps_any_more() {
    // Phase 1: the ×2 index sprites are supplied through the lossless RGBA8 +
    // zstd transport, so no tag is a gap.
    assert!(GAP_POLICIES.is_empty());
    assert_eq!(gap_policy_of_pattern("unit_sprite_*_x2"), None);
    assert_eq!(gap_policy_of_pattern("unit_shadow_*_x2"), None);
    assert_eq!(gap_of_tag("unit_sprite_TANK_000_x2"), None);
    assert_eq!(gap_of_tag("unit_shadow_TANK_000_x2"), None);
    assert_eq!(gap_of_tag("unit_sprite_TANK_000_x4"), None);
    assert_eq!(gap_of_tag("terrain_tile_GREEN_1_000_x2"), None);
    assert_eq!(gap_of_tag("tank_frame"), None);

    // Every unit body frame is on the lossless transport (xBRZ broke the ×4
    // block-constant property UASTC relied on).
    assert!(transport_is_lossless("unit_sprite_TANK_000_x2"));
    assert!(transport_is_lossless("unit_sprite_TANK_000_x4"));
    assert!(!transport_is_lossless("unit_shadow_TANK_000_x2"));
    assert!(!transport_is_lossless("terrain_tile_GREEN_1_000_x2"));
}

#[test]
fn the_bank_directories_are_fixed_relative_to_the_root() {
    let bank = ArtBank::new("repo");

    assert_eq!(bank.dir(), Path::new("repo").join(BANK_DIR));
    assert_eq!(
        bank.sources(2),
        Path::new("repo").join(BANK_DIR).join("sources_x2")
    );
    assert_eq!(
        bank.sources(4),
        Path::new("repo").join(BANK_DIR).join("sources_x4")
    );
    assert_eq!(bank.meta(), Path::new("repo").join(BANK_DIR).join("meta"));
    assert_eq!(
        bank.remaster(),
        Path::new("repo").join("target").join("remaster")
    );
    assert_eq!(
        bank.staging(),
        Path::new("repo").join("target").join("art-bank-sources")
    );
    assert_eq!(
        bank.reproduce_dir(),
        Path::new("repo").join("target").join("art-bank-reproduce")
    );
    assert_eq!(bank.data_dir(), Path::new("repo").join("origins/max-original"));
}

#[test]
fn an_explicit_root_is_taken_as_is() {
    let arguments = vec!["--root".to_string(), ".".to_string()];
    let root = find_root(&arguments).unwrap();

    assert!(root.is_absolute(), "{}", root.display());
    assert!(
        find_root(&["--root".to_string()]).is_err(),
        "value is required"
    );
}
