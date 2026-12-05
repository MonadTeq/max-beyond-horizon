//! Unit tests of the `check` gates (`art-bank::check`).
//!
//! The full run needs the original game data, so here the sink is driven with a
//! one-asset synthetic bank: the PNG, the `.ktx2` and the manifest are built in a
//! temporary directory, and the gates are fed assets on purpose to see them trip.

use super::*;
use crate::bank::Asset;
use max_render::palette::PALETTE_SIZE;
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
    tag: String,
    scale: u32,
    bank: ArtBank,
    cache: RemasterCache,
}

impl Fixture {
    /// A supplied asset: PNG, `.ktx2` and a manifest entry.
    fn new(label: &str, tag: &str, source: &[u8], encoded: &[u8]) -> Self {
        let (root, tag, scale) = Self::with_source(label, tag, source);
        let remaster = root.join("target/remaster");
        let ktx2 = encode_rgba(encoded, 8, 8, Codec::Uastc).unwrap();
        std::fs::write(remaster.join(format!("{tag}.uastc.ktx2")), &ktx2).unwrap();

        let mut assets = BTreeMap::new();
        assets.insert(
            tag.clone(),
            max_assets::remaster::RemasterEntry {
                path: format!("{tag}.uastc.ktx2"),
                scale,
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

        Self::finish(root, tag, scale)
    }

    /// A supplied asset on the lossless RGBA8 + zstd transport.
    fn lossless(label: &str, tag: &str, source: &[u8], encoded: &[u8]) -> Self {
        let (root, tag, scale) = Self::with_source(label, tag, source);
        let remaster = root.join("target/remaster");
        let ktx2 = encode_rgba(encoded, 8, 8, Codec::Rgba).unwrap();
        std::fs::write(remaster.join(format!("{tag}.rgba.ktx2")), &ktx2).unwrap();

        let mut assets = BTreeMap::new();
        assets.insert(
            tag.clone(),
            max_assets::remaster::RemasterEntry {
                path: format!("{tag}.rgba.ktx2"),
                scale,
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

        Self::finish(root, tag, scale)
    }

    fn with_source(label: &str, tag: &str, source: &[u8]) -> (std::path::PathBuf, String, u32) {
        let scale = crate::bank::scale_of_tag(tag).expect("fixtures carry a scale");
        let root = temp_dir(label);
        let sources = root.join(format!("max-brh-assets/hd/sources_x{scale}"));
        std::fs::create_dir_all(&sources).unwrap();
        std::fs::write(
            sources.join(format!("{tag}.png")),
            crate::png::encode(8, 8, source).unwrap(),
        )
        .unwrap();
        std::fs::create_dir_all(root.join("target/remaster")).unwrap();

        (root, tag.to_string(), scale)
    }

    fn finish(root: std::path::PathBuf, tag: String, scale: u32) -> Self {
        let bank = ArtBank::new(&root);
        let cache = RemasterCache::open(root.join("target/remaster"));

        Self {
            root,
            tag,
            scale,
            bank,
            cache,
        }
    }

    fn sink(&self, strict: bool) -> CheckSink<'_> {
        CheckSink::new(&self.bank, &self.cache, self.scale, strict)
    }

    fn asset(&self, source: Vec<u8>) -> Asset {
        Asset::new(self.tag.clone(), 8, 8, source).unwrap()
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
    let fixture = Fixture::new("identity", "unit_sprite_TANK_000_x4", &pixels, &pixels);
    let mut sink = fixture.sink(false);

    sink.check(&fixture.asset(pixels.clone())).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);

    let entry = sink.classes[&AssetClass::UnitSprite];
    assert_eq!(entry.tags, 1);
    assert_eq!(entry.gaps, 0);
    assert_eq!(entry.identity_mismatch, 0);
    assert_eq!(entry.coverage_mismatch, 0);
    assert_eq!(entry.index_escapes, 0);
    assert_eq!(entry.exact_fraction(), 1.0);
    assert_eq!(entry.decoded_bytes, 8 * 8 * 2, "two bytes per index texel");
    assert_eq!(sink.hd_sprites, 1);
    assert_eq!(sink.sprites_bytes, 8 * 8 * 2);
}

#[test]
fn an_x2_index_map_on_the_zstd_transport_is_bit_exact() {
    let pixels = index_map(7, None);
    let fixture = Fixture::lossless("lossless", "unit_sprite_TANK_000_x2", &pixels, &pixels);
    let mut sink = fixture.sink(false);

    sink.check(&fixture.asset(pixels.clone())).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);

    let entry = sink.classes[&AssetClass::UnitSprite];
    assert_eq!(entry.tags, 1);
    assert_eq!(entry.gaps, 0);
    assert_eq!(entry.missing, 0);
    assert_eq!(entry.identity_mismatch, 0);
    assert_eq!(entry.lossless_mismatch, 0);
    assert_eq!(entry.coverage_mismatch, 0);
    assert_eq!(entry.index_escapes, 0);
    assert_eq!(entry.exact_fraction(), 1.0);
    assert_eq!(entry.decoded_bytes, 8 * 8 * 2, "two bytes per index texel");
    assert_eq!(sink.hd_sprites, 1, "x2 sprites are supplied now");
}

#[test]
fn a_changed_texel_on_the_zstd_transport_trips_the_lossless_gate() {
    let source = index_map(7, None);
    let mut encoded = source.clone();
    encoded[0] = 8; // one palette index changed: zstd must not do that
    let fixture = Fixture::lossless(
        "lossless-drift",
        "unit_sprite_TANK_000_x2",
        &source,
        &encoded,
    );
    let mut sink = fixture.sink(false);

    sink.check(&fixture.asset(source)).unwrap();

    let entry = sink.classes[&AssetClass::UnitSprite];
    assert!(entry.lossless_mismatch > 0, "the payload is not bit-exact");
    assert!(sink
        .failures
        .iter()
        .any(|failure| failure.contains("lossless transport changed")));
}

#[test]
fn a_tampered_png_trips_gate_a() {
    let pixels = index_map(7, None);
    let fixture = Fixture::new("tampered", "unit_sprite_TANK_000_x4", &pixels, &pixels);
    let mut sink = fixture.sink(false);
    // The re-derived asset differs from the frozen PNG: a hand edit nobody froze.
    let mut edited = pixels.clone();
    edited[0] = 9;

    sink.check(&fixture.asset(edited)).unwrap();

    assert_eq!(sink.classes[&AssetClass::UnitSprite].identity_mismatch, 1);
    assert!(sink
        .failures
        .iter()
        .any(|failure| failure.contains("re-derived")));
}

#[test]
fn a_coverage_change_in_the_payload_trips_gate_g1() {
    let source = index_map(7, None);
    // The encoded payload lost the coverage of one texel.
    let mut encoded = source.clone();
    encoded[4] = 0;
    encoded[7] = 0;
    let fixture = Fixture::new("coverage", "unit_sprite_TANK_000_x4", &source, &encoded);
    let mut sink = fixture.sink(false);

    sink.check(&fixture.asset(source)).unwrap();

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
    let fixture = Fixture::new("escape", "unit_sprite_TANK_000_x4", &source, &encoded);
    let mut sink = fixture.sink(false);

    sink.check(&fixture.asset(source)).unwrap();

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
    let asset = fixture.asset(pixels);

    let mut lenient = fixture.sink(false);
    lenient.check(&asset).unwrap();
    assert!(lenient.failures.is_empty(), "{:?}", lenient.failures);

    let mut strict = fixture.sink(true);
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
fn the_tile_id_is_read_back_from_the_terrain_tag() {
    assert_eq!(tile_id_of_terrain_tag("terrain_tile_GREEN_1_000_x2"), Some(0));
    assert_eq!(
        tile_id_of_terrain_tag("terrain_tile_DESERT_6_123_x4"),
        Some(123)
    );
    assert_eq!(
        tile_id_of_terrain_tag("terrain_tile_SNOW_1_410_x2"),
        Some(410)
    );
    assert_eq!(tile_id_of_terrain_tag("unit_sprite_TANK_000_x2"), None);
}

#[test]
fn an_animated_terrain_tile_counts_its_index_map_bytes() {
    let palette = MapPalette::from_rgb([[10, 20, 30]; 256]);
    let mask = palette.color_mask();
    let palettes = Palettes {
        by_world: BTreeMap::from([(
            "SNOW_1".to_string(),
            WorldPalette {
                mask,
                animated: vec![false, true],
            },
        )]),
    };
    let pixels: Vec<u8> = (0..8 * 8).flat_map(|_| [10_u8, 20, 30, 255]).collect();
    let fixture = Fixture::new(
        "terrain-animated",
        "terrain_tile_SNOW_1_001_x2",
        &pixels,
        &pixels,
    );
    let mut sink = CheckSink::with_palettes(
        &fixture.bank,
        &fixture.cache,
        Some(&palettes),
        None,
        fixture.scale,
        false,
    );

    sink.check(&fixture.asset(pixels)).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);
    let entry = sink.classes[&AssetClass::TerrainTile];
    assert_eq!(
        entry.decoded_bytes,
        8 * 8 * 4 + 8 * 8,
        "RGBA pixels plus one index-map byte per HD texel of a cycle tile"
    );
    assert_eq!(
        sink.tiles_per_world["SNOW_1"],
        (1, 8 * 8 * 5),
        "the map accounting carries the index map too"
    );
}

#[test]
fn a_static_terrain_tile_counts_only_its_rgba_bytes() {
    let palette = MapPalette::from_rgb([[10, 20, 30]; 256]);
    let mask = palette.color_mask();
    let palettes = Palettes {
        by_world: BTreeMap::from([(
            "SNOW_1".to_string(),
            WorldPalette {
                mask,
                animated: vec![false, true],
            },
        )]),
    };
    let pixels: Vec<u8> = (0..8 * 8).flat_map(|_| [10_u8, 20, 30, 255]).collect();
    let fixture = Fixture::new(
        "terrain-static",
        "terrain_tile_SNOW_1_000_x2",
        &pixels,
        &pixels,
    );
    let mut sink = CheckSink::with_palettes(
        &fixture.bank,
        &fixture.cache,
        Some(&palettes),
        None,
        fixture.scale,
        false,
    );

    sink.check(&fixture.asset(pixels)).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);
    assert_eq!(
        sink.classes[&AssetClass::TerrainTile].decoded_bytes,
        8 * 8 * 4,
        "a tile with no palette-cycle indices keeps no index map"
    );
}

/// A palette whose body slot `207` and light slot `19` share `(12,12,12)`, as
/// `FRAMEPIC` has (`19`/`23`/`25` and `207` are all `(12,12,12)`); `extra_cycles`
/// carry the same colour on further cycle slots.
fn tied_palette(extra_cycles: &[u8]) -> PreviewPalette {
    let mut entries = [[0_u8; 3]; PALETTE_SIZE];

    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = [index as u8, 1, 2];
    }

    entries[207] = [12, 12, 12];
    entries[19] = [12, 12, 12];

    for index in extra_cycles {
        entries[usize::from(*index)] = [12, 12, 12];
    }

    PreviewPalette::from_rgb(entries)
}

/// `glow-clan-landing.md` §1.2: a duplicate on a **static** slot is not an excuse
/// for a cycle group to vanish — the anchor-class tie-break keeps the body static,
/// so a body colour that ties with a cycle slot never moves into the cycle range.
#[test]
fn a_static_duplicate_does_not_excuse_a_missing_cycle_group() {
    let mut indices = [false; 256];
    indices[19] = true;

    assert!(
        !group_ties_in_other_cycles(&indices, &tied_palette(&[]), 17, 20),
        "the duplicate at the static slot 207 must not excuse the missing light group"
    );

    indices[23] = true;

    assert!(
        group_ties_in_other_cycles(&indices, &tied_palette(&[23]), 17, 20),
        "a duplicate in another cycle group still excuses the move"
    );
}

/// A bank whose cycle group carries far more texels than the source frame's own
/// share is the "glowing building" defect: the static body moved into the cycle.
#[test]
fn a_cycle_group_above_its_source_share_trips_the_gate() {
    // 64 painted texels of slot 19 (a light slot) while the original frame had a
    // single such texel: 64 > 1 source texel x2² x6.
    let mut bank = vec![0_u8; 8 * 8 * 4];

    for texel in 0..8 * 8 {
        bank[texel * 4] = 19;
        bank[texel * 4 + 3] = 255;
    }

    let fixture = Fixture::lossless("cycle-share", "unit_sprite_TANK_000_x2", &bank, &bank);
    let mut sink = fixture.sink(false);

    let mut origin = [false; 256];
    origin[19] = true;
    origin[207] = true;

    let asset = fixture
        .asset(bank.clone())
        .with_origin_indices(origin)
        .with_origin_cycle_groups([0, 0, 1, 0, 0, 0]);

    sink.check(&asset).unwrap();

    let entry = sink.classes[&AssetClass::UnitSprite];
    assert!(entry.cycle_escapes > 0, "the share bound must trip");
    assert!(
        sink.failures
            .iter()
            .any(|failure| failure.contains("palette-cycle group")
                && failure.contains("source share"))
    );
}

/// The same shape inside the tolerance passes: xBRZ border blends legitimately
/// add a few texels to a small group.
#[test]
fn a_cycle_group_inside_the_share_tolerance_passes() {
    let mut bank = vec![0_u8; 8 * 8 * 4];

    for texel in 0..20 {
        bank[texel * 4] = 19;
        bank[texel * 4 + 3] = 255;
    }

    let fixture = Fixture::lossless("cycle-share-ok", "unit_sprite_TANK_000_x2", &bank, &bank);
    let mut sink = fixture.sink(false);

    let mut origin = [false; 256];
    origin[19] = true;
    origin[207] = true;

    let asset = fixture
        .asset(bank.clone())
        .with_origin_indices(origin)
        .with_origin_cycle_groups([0, 0, 1, 0, 0, 0]);

    sink.check(&asset).unwrap();

    assert!(sink.failures.is_empty(), "{:?}", sink.failures);
}

#[test]
fn the_channel_contract_matches_the_class() {
    assert_eq!(Channel::of(AssetClass::UnitSprite), Channel::IndexMap);
    assert_eq!(Channel::of(AssetClass::UnitShadow), Channel::Payload);
    assert_eq!(Channel::of(AssetClass::Font), Channel::Coverage);
    assert_eq!(Channel::of(AssetClass::TerrainTile), Channel::Tile);
    assert_eq!(Channel::of(AssetClass::Chrome), Channel::Picture);
    assert_eq!(Channel::of(AssetClass::UiSlot), Channel::Picture);
}

#[test]
fn an_empty_class_check_is_perfectly_exact() {
    let empty = ClassCheck::default();

    assert_eq!(empty.exact_fraction(), 1.0);
    assert_eq!(empty.decoded_mib(), 0.0);
}
