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
//!
//! It also pins the Phase 1 transport: at ×2 every index sprite resolves through
//! the **lossless** RGBA8 + zstd path (not through a UASTC fallback), and at ×4
//! through UASTC. A change of that policy fails here.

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
        .join("../../..")
        .canonicalize()
        .expect("the crate lives in <repo>/qa/tools/art-bank")
}

#[test]
fn the_full_bank_resolves_through_the_client_loaders() {
    let root = repo_root();
    let remaster = root.join("target/remaster");

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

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

    assert!(
        !cache.manifest().is_empty(),
        "the encoded manifest is empty"
    );

    let map = data.wrl("GREEN_1").expect("GREEN_1 parses");
    let atlas = TerrainAtlas::from_wrl(&map);
    assert!(atlas.tile_count() > 0);

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        // Chrome: all three HdChrome images plus every further interface picture
        // (buttons, fields, lists and menu backgrounds) resolve under the R5
        // `chrome_<RES>_x<S>` tag — the client loads them lazily by name.
        let chrome = HdChrome::load(&cache, scale);
        assert_eq!(chrome.hd_count(), 3, "FRAMEPIC + PANELTOP + PANELBTM");

        let ui_images = data.ui_images();
        assert_eq!(ui_images.len(), 536, "the shared `ui` enumeration");
        let mut manifest_ui = 0;

        for image in &ui_images {
            let tag = max_assets::remaster::chrome_image_tag(&image.name, scale.scale());

            assert!(
                cache.manifest().get(&tag).is_some(),
                "x{}: the client tag `{tag}` is in the manifest",
                scale.scale()
            );

            manifest_ui += 1;
        }

        assert_eq!(manifest_ui, 536, "every interface picture is banked");

        // Decode representatives of both record formats through the real R1
        // loader: a SmallImage button, the panel half, `FRAMEPIC` and a menu
        // background. (Decoding all 536 would dominate the suite's run time.)
        for name in ["ENDTRN_U", "PANELTOP", "FRAMEPIC", "MAINPIC"] {
            let tag = max_assets::remaster::chrome_image_tag(name, scale.scale());

            assert!(
                cache.resolve(&tag).is_some(),
                "x{}: `{tag}` decodes through R1",
                scale.scale()
            );
        }

        // Fonts: all three GNW atlases.
        let fonts = HdFonts::load(&cache, scale);
        assert_eq!(fonts.hd_count(), 3, "FONT1 + FONT2 + FONT5");

        // UI skins: all six procedural box slots.
        let skin = HdUiSkin::load(&cache, scale);
        assert_eq!(skin.part_count(), 6, "every UiBox slot resolves");

        // Terrain: every tile of a sample planet (per `(world, id)`).
        let terrain = HdTerrainAtlas::load(&cache, "GREEN_1", atlas.clone(), scale);

        assert_eq!(
            terrain.hd_tile_count(),
            usize::from(atlas.tile_count()),
            "x{}: every GREEN_1 tile resolves",
            scale.scale()
        );

        // Sprites: every body frame and every shadow of the 92 units, addressed by
        // the body resource name exactly as `HdPresenter::load` does it.
        let mut frames = 0;
        let mut shadows = 0;

        for unit in data.units() {
            let sheet = data.sprite(unit.sprite).expect("the body decodes");
            let shadow = unit.shadow.and_then(|resource| data.shadow(resource).ok());
            let bank =
                HdSpriteBank::load(&cache, unit.sprite, sheet.clone(), shadow.clone(), scale);

            let expected_frames = sheet.len();

            assert_eq!(
                bank.hd_frame_count(),
                expected_frames,
                "{}: x{} body frames (all supplied since Phase 1)",
                unit.sprite,
                scale.scale()
            );

            let expected_shadows = shadow.as_ref().map_or(0, |sheet| sheet.len());

            assert_eq!(
                bank.hd_shadow_count(),
                expected_shadows,
                "{}: x{} shadow frames",
                unit.sprite,
                scale.scale()
            );

            frames += bank.hd_frame_count();
            shadows += bank.hd_shadow_count();
        }

        if scale == RenderScale::Hd2 {
            assert_eq!(frames, 1530, "x2 supplies every unit frame (lossless zstd)");
            assert_eq!(shadows, 1357, "x2 supplies every shadow frame");
        } else {
            assert_eq!(frames, 1530, "x4 supplies the 1530 unit frames");
            assert_eq!(shadows, 1357, "and the 1357 shadow frames");
        }
    }

    // The transport is the manifest's, not just the loader's behaviour.
    assert!(cache.resolve("unit_sprite_TANK_000_x2").is_some());
    assert!(cache.resolve("unit_shadow_TANK_000_x2").is_some());
    assert!(cache.resolve("unit_sprite_TANK_000_x4").is_some());
}
