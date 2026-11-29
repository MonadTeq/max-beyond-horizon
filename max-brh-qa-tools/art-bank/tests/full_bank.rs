//! Integration test: the **encoded bank** resolves through the client's own
//! loaders, with the tag names the client actually asks for.
//!
//! The bank is a `target/remaster` artifact (not committed), so the test skips
//! itself with a message when the encode has not been run or the original data is
//! absent. When it runs, it is the end-to-end check of the *addressing* contract —
//! every banked tag must be found by `HdChrome`/`HdFonts`/`HdUiSkin`/
//! `HdTerrainAtlas`/`HdSpriteBank`, not merely exist in the manifest.
//!
//! This is the gate that a mis-keyed tag cannot pass: a shadow banked as
//! `unit_shadow_S_TANK_x2` exists (and `check` would verify it happily) but
//! `HdSpriteBank::load` looks up `unit_shadow_TANK_x2`, so it would silently stay
//! on the fallback.

use std::path::PathBuf;

use art_bank::data::GameData;
use max_assets::remaster::RemasterCache;
use max_render::hd_chrome::{HdChrome, HdUiSkin};
use max_render::hd_sprites::HdSpriteBank;
use max_render::hd_terrain::HdTerrainAtlas;
use max_render::hd_text::HdFonts;
use max_render::render_scale::RenderScale;
use max_render::terrain::TerrainAtlas;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the crate lives in <repo>/max-brh-qa-tools/art-bank")
}

#[test]
fn the_full_bank_resolves_through_the_client_loaders() {
    let root = repo_root();
    let remaster = root.join("target/remaster");

    if !root.join("max-original/MAX.RES").is_file() {
        eprintln!("skipped: max-original/MAX.RES отсутствует");

        return;
    }

    if !remaster.join("remaster-manifest.json").is_file() {
        eprintln!(
            "skipped: {} отсутствует (выполните `cargo run --release -- encode`)",
            remaster.display()
        );

        return;
    }

    let data = GameData::open(&root).expect("the original data opens");
    let cache = RemasterCache::open(&remaster);
    let scale = RenderScale::Hd2;

    assert!(
        !cache.manifest().is_empty(),
        "the encoded manifest is empty"
    );

    // Chrome: all three interface images.
    let chrome = HdChrome::load(&cache, scale);
    assert_eq!(chrome.hd_count(), 3, "FRAMEPIC + PANELTOP + PANELBTM");
    assert!(chrome.frame().is_some());
    assert!(chrome.panel_top().is_some());
    assert!(chrome.panel_bottom().is_some());

    // Fonts: all three GNW atlases.
    let fonts = HdFonts::load(&cache, scale);
    assert_eq!(fonts.hd_count(), 3, "FONT1 + FONT2 + FONT5");

    // UI skins: all six procedural box slots.
    let skin = HdUiSkin::load(&cache, scale);
    assert_eq!(skin.part_count(), 6, "every UiBox slot resolves");

    // Terrain: every tile of a sample planet (the convention is per `(world, id)`).
    let map = data.wrl("GREEN_1").expect("GREEN_1 parses");
    let atlas = TerrainAtlas::from_wrl(&map);
    let terrain = HdTerrainAtlas::load(&cache, "GREEN_1", atlas.clone(), scale);

    assert!(atlas.tile_count() > 0);
    assert_eq!(
        terrain.hd_tile_count(),
        usize::from(atlas.tile_count()),
        "every GREEN_1 tile resolves"
    );

    // Sprites: every body frame and every shadow of the 92 units, addressed by the
    // body resource name exactly as `HdPresenter::load` does it.
    let mut frames = 0;
    let mut shadows = 0;

    for unit in data.units() {
        let sheet = data.sprite(unit.sprite).expect("the body decodes");
        let shadow = unit.shadow.and_then(|resource| data.shadow(resource).ok());
        let bank = HdSpriteBank::load(&cache, unit.sprite, sheet.clone(), shadow.clone(), scale);

        assert_eq!(
            bank.hd_frame_count(),
            sheet.len(),
            "{}: every body frame resolves",
            unit.sprite
        );

        let expected_shadows = shadow.as_ref().map_or(0, |sheet| sheet.len());

        assert_eq!(
            bank.hd_shadow_count(),
            expected_shadows,
            "{}: every shadow frame resolves",
            unit.sprite
        );

        frames += bank.hd_frame_count();
        shadows += bank.hd_shadow_count();
    }

    assert_eq!(frames, 1530, "the bank covers the 1530 unit frames");
    assert_eq!(shadows, 1357, "and the 1357 shadow frames");
}
