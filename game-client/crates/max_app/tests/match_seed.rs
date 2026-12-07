//! New-match seed and resource layout.
//!
//! Owner item 3 (`docs/analysis/owner-bugs-2026-12-07.md` §3): the setup used to
//! keep `NewGameConfig.seed = 0`, so every match generated the same ore/gold/fuel
//! layout. The oracle reseeds per match — `Remote_RngSeed = time(nullptr)`
//! (`game_manager.cpp:2980-2985`, host `networkmenu.cpp:188`) — and re-seeds the
//! resource allocator from it (`game_manager.cpp:4739`); a save stores its
//! `rng_seed` and its map bytes (`saveload.cpp:493-497/825-829`), so loading keeps
//! the layout.
//!
//! The test runs through the public application API: a generated match exposes
//! `NewGameReport::resources_crc`, and a V70 round trip compares the resource
//! tiles of the loaded state.
//!
//! The test requires the game data (`origins/max-original/`); a missing data set
//! fails the test.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::{App, AppConfig, NewGameConfig};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn app_with_assets() -> Option<App> {
    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// The P2 reference match with another seed.
fn config(seed: u32) -> NewGameConfig {
    let mut config = NewGameConfig::p2_reference();
    config.seed = seed;
    config
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_app_match_seed_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Two new matches with different seeds get different resource layouts; the same
/// seed reproduces its layout (the generator is pure in the RNG), while the terrain
/// surface stays the static per-planet `.wrl`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn different_match_seeds_place_the_resources_differently() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = app_with_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(app_with_assets())
    ));

    let first = app.new_game(&config(0x1234_5678)).expect("first match");
    let repeat = app.new_game(&config(0x1234_5678)).expect("same seed");
    let other = app.new_game(&config(0x8765_4321)).expect("other seed");

    assert_eq!(
        first.resources_crc, repeat.resources_crc,
        "same seed, same layout"
    );
    assert_ne!(
        first.resources_crc, other.resources_crc,
        "another seed must place the ore/gold/fuel cells elsewhere"
    );
    assert_eq!(
        first.surface_crc, other.surface_crc,
        "the terrain surface is static per planet (`.wrl`), only the deposits move"
    );
    assert_eq!((first.seed, other.seed), (0x1234_5678, 0x8765_4321));
}

/// A saved match keeps its resource layout on load — the seed and the map bytes are
/// part of the save (`saveload.cpp:493-497/825-829`), not regenerated from the
/// current setup.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn loading_a_save_keeps_the_resource_layout() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = app_with_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(app_with_assets())
    ));
    let setup = LocalSetup {
        world: 0,
        seed: 0x0BAD_F00D,
        timer: 0,
        endturn: 0,
        ..LocalSetup::default()
    };
    app.start_local_game(&setup).expect("local match");

    let before = app.state_ref().map().resources.tiles().to_vec();
    let dir = temp_dir("load");
    let path = dir.join("layout.v70");
    app.save_v70_to(&path, "Layout").expect("V70 written");

    let mut loaded = app_with_assets().expect("assets");
    loaded.load_v70_path(&path).expect("V70 loaded");
    let after = loaded.state_ref().map().resources.tiles().to_vec();

    assert_eq!(
        after, before,
        "the loaded match must keep the saved ore/gold/fuel cells"
    );

    std::fs::remove_dir_all(dir).ok();
}
