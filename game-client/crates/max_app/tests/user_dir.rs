//! Player-data root (`--user-dir`/`--save-dir`, `distro-installers.md` §B).
//!
//! Two roots are kept apart: the game data directory (`MAX.RES`, the maps, the
//! media — the original game folder) is read-only for the client, while the player
//! data (V70 saves, `missions/`, `preferences.ini`, the UAT autosaves) lives in the
//! install folder. The tests cover:
//!
//! 1. an explicit user root: a save/load round trip writes and reads only inside
//!    it, and `preferences.ini` lands there too;
//! 2. both save categories (`FilePathGamePref` and `FilePathGameData`) resolve
//!    under the user root, and the directories are created on the first write;
//! 3. the Windows install model: the original folder is the parent of the launch
//!    folder, which becomes the player-data root;
//! 4. the historical default without a user root (a library/test configuration):
//!    the `MAX.RES` directory stays in effect, so existing QA callers do not move.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::{App, AppConfig};
use max_core::MissionCategory;

/// Path inside the repository (`game-client/crates/max_app/../../..`).
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Unique temporary directory of the test.
fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_app_user_dir_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// `App` with the real assets and the given configuration.
fn local_app(config: AppConfig) -> App {
    let mut app = App::new(config);
    app.init_assets().expect("the original game data must load");
    app
}

/// The V70 save fixture (a real game state, staged by `build.rs`).
fn save_fixture() -> PathBuf {
    repo_path("game-client/crates/max_app/tests/data/save1_v70.cam")
}

/// 1 + 2: an explicit user root owns the saves, the mission saves and the
/// preferences; the data directory keeps none of them.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn saves_and_preferences_are_written_into_the_user_dir() {
    if original_data::original_data_missing() {
        return;
    }
    let data = repo_path("origins/max-original");
    let dir = temp_dir("explicit");
    let user = dir.join("install");
    std::fs::create_dir_all(&user).expect("install folder");

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_user_dir(&user);

    assert_eq!(
        App::new(config.clone()).user_dir(),
        user,
        "the explicit user root wins"
    );

    let mut app = local_app(config.clone());
    app.load_v70_path(save_fixture())
        .expect("V70 fixture loads");
    app.universe_mut()
        .set_mission_category(MissionCategory::Custom);

    assert_eq!(app.save_dir(), user.join("saves"));
    assert_eq!(app.save_data_dir(), user.join("missions"));
    assert_eq!(app.preferences_path(), user.join("preferences.ini"));

    // `FilePathGamePref` (custom): `saves/`, created on the first write.
    let saved = app
        .save_game_to_slot(1, "User data")
        .expect("save into the user root");
    assert_eq!(saved, user.join("saves/save1.dta"));
    assert!(saved.is_file());
    assert!(
        !saved.starts_with(&data),
        "{} must not be written next to the original MAX.RES",
        saved.display()
    );

    // `FilePathGameData` (campaign): `missions/`, created on the first write.
    app.universe_mut()
        .set_mission_category(MissionCategory::Campaign);
    let campaign = app
        .save_game_to_slot(1, "Campaign")
        .expect("campaign save into the user root");
    assert_eq!(campaign, user.join("missions/save1.cam"));
    assert!(campaign.is_file());
    assert_eq!(
        app.save_root(MissionCategory::Campaign),
        user.join("missions")
    );

    // `preferences.ini` lives in the user root, not next to MAX.RES.
    app.persist_preferences();
    assert!(user.join("preferences.ini").is_file());
    assert!(
        !app.preferences_path().starts_with(&data),
        "{} must not be written next to the original MAX.RES",
        app.preferences_path().display()
    );

    // The save loads back from the user root in a fresh application.
    let turn = app.state_ref().turn_counter();
    let mut fresh = local_app(config);
    fresh
        .load_v70_path(&saved)
        .expect("the user-dir save loads");
    assert_eq!(
        fresh.state_ref().turn_counter(),
        turn,
        "the loaded turn matches the saved one"
    );

    std::fs::remove_dir_all(dir).ok();
}

/// 3: the Windows install model — the install folder is the working folder inside
/// the original game folder, and therefore the player-data root.
#[test]
fn an_install_folder_inside_the_original_is_the_player_data_root() {
    let dir = temp_dir("install_inside");
    let original = dir.join("original");
    let install = original.join("MAX - Beyond Rust Horizon");
    std::fs::create_dir_all(&install).expect("install folder");
    std::fs::write(original.join("MAX.RES"), b"RES0").expect("MAX.RES");
    std::fs::write(install.join("game.exe"), b"").expect("game.exe");

    let catalog = max_app::layout::detect(
        &AppConfig::default(),
        Some(&install.join("game.exe")),
        Some(&install),
    )
    .expect("the original data is found from the install folder");
    let config = AppConfig::default().with_catalog(&catalog);

    assert_eq!(config.max_res, original.join("MAX.RES"));
    assert_eq!(catalog.data_dir(), original);

    let app = App::new(config);
    assert_eq!(app.user_dir(), install);
    assert_eq!(app.save_dir(), install.join("saves"));
    assert_eq!(app.save_data_dir(), install.join("missions"));
    assert_eq!(app.preferences_path(), install.join("preferences.ini"));
    assert_eq!(
        app.uat_saves_dir(),
        install.join("qa-uat/saves"),
        "the UAT autosaves follow the player-data root too"
    );
    assert!(
        !app.save_dir().starts_with(original.join("saves")),
        "the client must not write next to the original MAX.RES"
    );

    std::fs::remove_dir_all(dir).ok();
}

/// 4: without a user root and without a catalog the historical `MAX.RES`
/// directory stays in effect (existing library/QA callers do not move).
#[test]
fn without_a_user_root_the_historical_data_directory_is_kept() {
    let data = PathBuf::from("D:/Games/MAXGAME");
    let app = App::new(AppConfig::default().with_data_dir(&data));

    assert_eq!(app.user_dir(), data);
    assert_eq!(app.save_dir(), data, "historical FilePathGamePref default");
    assert_eq!(
        app.save_data_dir(),
        data,
        "historical FilePathGameData default"
    );
    assert_eq!(
        app.preferences_path(),
        data.join("preferences.ini"),
        "preferences.ini follows the historical save directory"
    );
}
