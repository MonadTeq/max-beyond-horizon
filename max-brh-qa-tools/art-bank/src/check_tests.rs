//! Unit tests of the `check` gates (`art-bank::check`).
//!
//! The full run needs the original game data, so here the sink is driven with a
//! one-asset synthetic bank: the PNG, the `.ktx2` and the manifest are built in a
//! temporary directory, and the gates are fed assets on purpose to see them trip.

use super::*;
use crate::bank::Asset;
use remaster_encode::encode::{encode_rgba, Codec};

fn temp_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "art-bank-check-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();

    dir
}

/// An 8×8 index map: painted texels carry `index`, everything else is transparent.
fn index_map(index: u8, extra: Option<(usize, u8)>) -> Vec<u8> {
    let mut rgba = vec![0_u8; 8 * 8 * 4];

    for texel in 0..8 * 8 {
        let painted = texel % 3 != 0;

        if painted {
            rgba[texel * 4] = index;
            rgba[texel * 4 + 3] = 255;
        }
    }

    if let Some((texel, value)) = extra {
        rgba[texel * 4] = value;
        rgba[texel * 4 + 3] = 255;
    }

    rgba
}

/// A one-asset bank: PNG source, `.ktx2` payload and manifest.
struct Fixture {
    root: std::path::PathBuf,
}

impl Fixture {
    fn new(label: &str, tag: &str, source: &[u8], encoded: &[u8]) -> Self {
        let root = temp_dir(label);
        let sources = root.join("max-brh-assets/hd/sources_x2");
        std::fs::create_dir_all(&sources).unwrap();
        std::fs::write(
            sources.join(format!("{tag}.png")),
            crate::png::encode(8, 8, source).unwrap(),
        )
        .unwrap();

        let remaster = root.join("target/remaster");
        std::fs::create_dir_all(&remaster).unwrap();
        let ktx2 = encode_rgba(encoded, 8, 8, Codec::Uastc).unwrap();
        std::fs::write(remaster.join(format!("{tag}.uastc.ktx2")), &ktx2).unwrap();

        let mut assets = BTreeMap::new();
        assets.insert(
            tag.to_string(),
            max_assets::remaster::RemasterEntry {
                path: format!("{tag}.uastc.ktx2"),
                scale: 2,
                palette: None,
                recolor: None,
                shadow: None,
                hash: None,
            },
        );
        let manifest = max_assets::remaster::RemasterManifest { version: 1, assets };
        std::fs::write(
            remaster.join("remaster-manifest.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        Self { root }
    }

    fn bank(&self) -> ArtBank {
        ArtBank::new(&self.root)
    }

    fn cache(&self) -> RemasterCache {
        RemasterCache::open(self.root.join("target/remaster"))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn an_identity_index_map_passes_both_gates_and_counts_as_two_bytes_per_texel() {
    let pixels = index_map(7, None);
    let fixture = Fixture::new("identity", "unit_sprite_TANK_000_x2", &pixels, &pixels);
    let bank = fixture.bank();
    let cache = fixture.cache();
    let mut sink = CheckSink::new(&bank, &cache, 2, false);
    let asset = Asset::new("unit_sprite_TANK_000_x2".to_string(), 8, 8, pixels.clone()).unwrap();

    sink.check(&asset).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);

    let entry = sink.classes[&AssetClass::UnitSprite];
    assert_eq!(entry.tags, 1);
    assert_eq!(entry.identity_mismatch, 0);
    assert_eq!(entry.coverage_mismatch, 0);
    assert_eq!(entry.index_escapes, 0);
    assert_eq!(entry.exact_fraction(), 1.0);
    assert_eq!(entry.decoded_bytes, 8 * 8 * 2, "two bytes per index texel");
    assert_eq!(sink.hd_sprites, 1);
    assert_eq!(sink.sprites_bytes, 8 * 8 * 2);
}

#[test]
fn a_tampered_png_trips_gate_a() {
    let pixels = index_map(7, None);
    let fixture = Fixture::new("tampered", "unit_sprite_TANK_000_x2", &pixels, &pixels);
    let bank = fixture.bank();
    let cache = fixture.cache();
    let mut sink = CheckSink::new(&bank, &cache, 2, false);
    // The re-derived asset differs from the frozen PNG: a hand edit nobody froze.
    let mut edited = pixels.clone();
    edited[0] = 9;
    let asset = Asset::new("unit_sprite_TANK_000_x2".to_string(), 8, 8, edited).unwrap();

    sink.check(&asset).unwrap();

    assert_eq!(sink.classes[&AssetClass::UnitSprite].identity_mismatch, 1);
    assert!(sink
        .failures
        .iter()
        .any(|failure| failure.contains("identity upscale")));
}

#[test]
fn a_coverage_change_in_the_payload_trips_gate_g1() {
    let source = index_map(7, None);
    // The encoded payload lost the coverage of one texel.
    let mut encoded = source.clone();
    encoded[4] = 0;
    encoded[7] = 0;
    let fixture = Fixture::new("coverage", "unit_sprite_TANK_000_x2", &source, &encoded);
    let bank = fixture.bank();
    let cache = fixture.cache();
    let mut sink = CheckSink::new(&bank, &cache, 2, false);
    let asset = Asset::new("unit_sprite_TANK_000_x2".to_string(), 8, 8, source).unwrap();

    sink.check(&asset).unwrap();

    assert_eq!(sink.classes[&AssetClass::UnitSprite].coverage_mismatch, 1);
    assert!(sink
        .failures
        .iter()
        .any(|failure| failure.contains("coverage drifted")));
}

#[test]
fn an_index_outside_the_source_frame_trips_gate_g2() {
    let source = index_map(7, None);
    let encoded = index_map(7, Some((1, 200)));
    let fixture = Fixture::new("escape", "unit_sprite_TANK_000_x2", &source, &encoded);
    let bank = fixture.bank();
    let cache = fixture.cache();
    let mut sink = CheckSink::new(&bank, &cache, 2, false);
    let asset = Asset::new("unit_sprite_TANK_000_x2".to_string(), 8, 8, source).unwrap();

    sink.check(&asset).unwrap();

    assert!(
        sink.classes[&AssetClass::UnitSprite].index_escapes > 0,
        "a palette index the source frame never used must be flagged"
    );
    assert!(sink
        .failures
        .iter()
        .any(|failure| failure.contains("outside the source frame")));
}

#[test]
fn a_picture_class_is_reported_but_only_gated_in_strict_mode() {
    let pixels = index_map(7, None);
    let mut encoded = pixels.clone();
    encoded[0] = 8; // ETC1S/colour drift of one texel
    let fixture = Fixture::new("picture", "ui_panel_x2", &pixels, &encoded);
    let bank = fixture.bank();
    let cache = fixture.cache();
    let asset = Asset::new("ui_panel_x2".to_string(), 8, 8, pixels).unwrap();

    let mut lenient = CheckSink::new(&bank, &cache, 2, false);
    lenient.check(&asset).unwrap();
    assert!(lenient.failures.is_empty(), "{:?}", lenient.failures);

    let mut strict = CheckSink::new(&bank, &cache, 2, true);
    strict.check(&asset).unwrap();
    assert!(!strict.failures.is_empty(), "strict mode gates pictures");
}

#[test]
fn the_terrain_world_is_read_back_from_the_tag() {
    assert_eq!(
        world_of_terrain_tag("terrain_tile_GREEN_1_000_x2"),
        "GREEN_1"
    );
    assert_eq!(
        world_of_terrain_tag("terrain_tile_DESERT_6_123_x4"),
        "DESERT_6"
    );
    assert_eq!(world_of_terrain_tag("terrain_tile_SNOW_1_000_x2"), "SNOW_1");
    assert_eq!(world_of_terrain_tag("tank_frame"), "tank_frame");
}

#[test]
fn the_channel_contract_matches_the_class() {
    assert_eq!(Channel::of(AssetClass::UnitSprite), Channel::IndexMap);
    assert_eq!(Channel::of(AssetClass::UnitShadow), Channel::Payload);
    assert_eq!(Channel::of(AssetClass::Font), Channel::Coverage);
    assert_eq!(Channel::of(AssetClass::TerrainTile), Channel::Picture);
    assert_eq!(Channel::of(AssetClass::Chrome), Channel::Picture);
    assert_eq!(Channel::of(AssetClass::UiSlot), Channel::Picture);
}

#[test]
fn an_empty_class_check_is_perfectly_exact() {
    let empty = ClassCheck::default();

    assert_eq!(empty.exact_fraction(), 1.0);
    assert_eq!(empty.decoded_mib(), 0.0);
}
