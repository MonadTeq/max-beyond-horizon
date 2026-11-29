//! Unit tests of the encode driver (`art-bank::encode`).

use super::*;
use crate::bank::{Asset, AssetSink};

fn temp_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "art-bank-encode-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    dir
}

/// A bank with two 8×8 PNGs: one picture class, one index-domain class.
fn tiny_bank(root: &std::path::Path) {
    let bank = ArtBank::new(root);
    let mut sink = Vec::new();

    for (tag, texel) in [
        ("ui_panel_x2", [40, 0, 0, 255]),
        ("unit_sprite_TANK_000_x2", [7, 0, 0, 255]),
    ] {
        let pixels: Vec<u8> = (0..8 * 8).flat_map(|_| texel).collect();

        sink.asset(Asset::new(tag.to_string(), 8, 8, pixels).unwrap())
            .unwrap();
    }

    for asset in sink {
        let directory = bank.sources(asset.scale);
        std::fs::create_dir_all(&directory).unwrap();
        crate::png::write(
            &directory.join(asset.file_name()),
            asset.width,
            asset.height,
            &asset.rgba,
        )
        .unwrap();
    }
}

#[test]
fn the_primary_codec_follows_the_class() {
    assert_eq!(primary_for("unit_sprite_TANK_000_x2"), Codec::Uastc);
    assert_eq!(primary_for("unit_shadow_S_TANK_000_x2"), Codec::Uastc);
    assert_eq!(primary_for("font_FONT5_x4"), Codec::Uastc);
    assert_eq!(primary_for("terrain_tile_GREEN_1_000_x2"), Codec::Etc1s);
    assert_eq!(primary_for("chrome_FRAMEPIC_x2"), Codec::Etc1s);
    assert_eq!(primary_for("ui_button_x2"), Codec::Etc1s);
    assert_eq!(
        primary_for("tank_frame"),
        Codec::Etc1s,
        "a foreign tag is not lossless"
    );
}

#[test]
fn staging_flattens_the_two_scale_directories() {
    let root = temp_dir("stage");
    tiny_bank(&root);
    let bank = ArtBank::new(&root);

    let staged = stage(&bank, &[2]).unwrap();

    assert_eq!(staged, 2);
    assert!(bank.staging().join("ui_panel_x2.png").is_file());
    assert!(bank.staging().join("unit_sprite_TANK_000_x2.png").is_file());

    // A second staging run recreates the directory (no stale source survives).
    std::fs::write(bank.staging().join("stale.png"), b"x").unwrap();
    stage(&bank, &[2]).unwrap();
    assert!(!bank.staging().join("stale.png").exists());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_missing_scale_directory_is_reported() {
    let root = temp_dir("missing");
    let bank = ArtBank::new(&root);

    assert!(stage(&bank, &[2]).is_err());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn an_encode_writes_both_codecs_and_the_class_primary() {
    let root = temp_dir("run");
    tiny_bank(&root);
    let bank = ArtBank::new(&root);
    let out = root.join("remaster");

    let summary = run(&bank, &out, &[2], false).unwrap();

    assert_eq!(summary.tags, 2);
    assert_eq!(summary.files, 4);
    assert!(summary.bytes > 0);
    assert_eq!(summary.manifest_sha256.len(), 64, "sha256 hex");

    let cache = max_assets::remaster::RemasterCache::open(&out);
    let sprite = cache.manifest().get("unit_sprite_TANK_000_x2").unwrap();
    let panel = cache.manifest().get("ui_panel_x2").unwrap();

    assert_eq!(sprite.path, "unit_sprite_TANK_000_x2.uastc.ktx2");
    assert_eq!(panel.path, "ui_panel_x2.etc1s.ktx2");
    assert_eq!(sprite.scale, 2);
    assert_eq!(
        cache
            .resolve("ui_panel_x2")
            .map(|texture| (texture.width(), texture.height())),
        Some((8, 8))
    );

    std::fs::remove_dir_all(&root).ok();
}
