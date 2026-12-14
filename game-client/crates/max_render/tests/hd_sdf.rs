//! Integration tests of the SDF seam of the HD sprite bank
//! (`docs/graphics/sdf-pipeline-design.md` §3.2).
//!
//! The fixture is the committed `sdf_sprite_TANK_000_x1.ktx2` field plus the
//! real `TANK` sprite sheet; the checks are the per-tag load, the original
//! (unscaled) hot spot and the per-asset fallback when the tag is absent.

use std::path::{Path, PathBuf};

use max_assets::remaster::{sdf_sprite_tag, RemasterCache, RemasterManifest};
use max_assets::sprite::{decode_shadow, decode_sprite, ShadowSheet, SpriteSheet};
use max_render::hd_sprites::HdSpriteBank;
use max_render::render_scale::RenderScale;

fn assets_data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("max_assets")
        .join("tests")
        .join("data")
        .join(name)
}

fn remaster_root() -> PathBuf {
    assets_data("remaster")
}

fn tank() -> (SpriteSheet, ShadowSheet) {
    let sprite = decode_sprite(&std::fs::read(assets_data("sprite_TANK.bin")).unwrap())
        .expect("TANK sprite fixture");
    let shadow = decode_shadow(&std::fs::read(assets_data("sprite_S_TANK.bin")).unwrap())
        .expect("S_TANK shadow fixture");

    (sprite, shadow)
}

fn sdf_manifest(tag: &str, path: &str) -> RemasterManifest {
    RemasterManifest::parse(&format!(
        r#"{{"version":1,"assets":{{"{tag}":{{"path":"{path}","scale":1}}}}}}"#
    ))
    .expect("test manifest")
}

#[test]
fn a_bank_resolves_the_sdf_field_by_tag_with_the_original_hot_spot() {
    let (sheet, shadows) = tank();
    let tag = sdf_sprite_tag("TANK", 0);
    let cache = RemasterCache::with_manifest(
        remaster_root(),
        sdf_manifest(&tag, "sdf_sprite_TANK_000_x1.ktx2"),
    );
    let bank = HdSpriteBank::load(
        &cache,
        "TANK",
        sheet.clone(),
        Some(shadows.clone()),
        RenderScale::Hd2,
    );

    let source = sheet.frame(0).expect("TANK frame 0");
    let sdf = bank.sdf_frame(0).expect("the field of TANK frame 0");
    let expected = cache.resolve_field(&tag).expect("the fixture field");

    assert_eq!((sdf.width(), sdf.height()), (44, 45));
    assert_eq!(sdf.field(), &expected);
    assert_eq!(
        sdf.hot_spot(),
        (source.hotx, source.hoty),
        "the field is 1:1 and keeps the original hot spot verbatim"
    );
    assert_eq!(bank.sdf_frame_count(), 1);
    assert_eq!(bank.sdf_bytes(), 44 * 45);
    assert!(bank.is_hd(), "an SDF field alone makes the bank an HD bank");
    assert_eq!(
        bank.hd_frame(0),
        None,
        "no HD index map was supplied: the color path falls back"
    );
    assert!(
        bank.sdf_frame(1).is_none(),
        "a frame without a field falls back per asset"
    );
    assert!(bank.sdf_frame(sheet.len()).is_none());
}

#[test]
fn a_bank_without_the_sdf_tag_has_no_field() {
    let (sheet, shadows) = tank();
    let cache = RemasterCache::open("__no_such_remaster_root__");
    let bank = HdSpriteBank::load(
        &cache,
        "TANK",
        sheet.clone(),
        Some(shadows),
        RenderScale::Hd2,
    );

    assert_eq!(bank.sdf_frame_count(), 0);
    assert_eq!(bank.sdf_bytes(), 0);
    assert!(bank.sdf_frame(0).is_none());
    assert!(!bank.is_hd(), "no HD layer at all");
}

#[test]
fn a_field_the_manifest_does_not_list_falls_back_per_asset() {
    let (sheet, shadows) = tank();
    // The manifest lists a missing tag, not the TANK field.
    let cache = RemasterCache::with_manifest(
        remaster_root(),
        sdf_manifest("sdf_sprite_OTHER_000_x1", "sdf_sprite_TANK_000_x1.ktx2"),
    );
    let bank = HdSpriteBank::load(&cache, "TANK", sheet, Some(shadows), RenderScale::Hd2);

    assert_eq!(
        bank.sdf_frame_count(),
        0,
        "the tag is per resource and frame"
    );
    assert!(bank.sdf_frame(0).is_none());
}
