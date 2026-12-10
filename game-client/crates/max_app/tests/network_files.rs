//! `FILES` in a network match: the `Save/Load Menu` opens, saving is allowed and
//! loading is refused.
//!
//! Oracle: the panel `FILES` button and `Alt+F` call
//! `GameManager_MenuClickFileButton(true)` (`game_manager.cpp:3957-3965`) in every
//! session, so `SaveLoadMenu_MenuLoop` opens with `is_saving_allowed = true`. In a
//! network game saving broadcasts packet 16 and writes the file
//! (`saveloadmenu.cpp:415-435`); loading is rejected with `_(1fc6)` «Unable to load
//! a saved game while remote play in progress.» (`saveloadmenu.cpp:459-467`);
//! `Alt+L` shows the same warning (`game_manager.cpp:5533-5535`).
//!
//! The port has no packet 16: saving writes the local file from the local state
//! (no simulation mutation, so the peers cannot diverge), and the header carries
//! the match's own category (`SaveLoad_Save`, `saveload.cpp:391-396`), so the file
//! is a `Multiplayer` save, not a `Custom` one.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::net::dispatcher::NetworkDispatcher;
use max_app::saveload::{SaveLoadMenu, SaveLoadMode};
use max_app::{App, AppConfig, InputEvent, SessionChannel};
use max_core::enums::{FileType, Planet, PlayMode};
use max_core::save::SaveFile;
use max_core::team::TeamId;
use max_core::victory::MissionCategory;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// A completed two-human lobby on the host's `SNOW_1`, the local player GREEN.
fn lobby() -> max_app::net::LobbyInfo {
    max_app::net::LobbyInfo {
        handshake: true,
        player_node: 11,
        host_node: 10,
        team_nodes: [10, 11, 0, 0],
        team_names: [
            max_net::WireName::from("Host"),
            max_net::WireName::from("Guest"),
            max_net::WireName::EMPTY,
            max_net::WireName::EMPTY,
        ],
        settings: Some(max_app::host::HostSessionSettings::default().lobby_settings()),
        ..max_app::net::LobbyInfo::default()
    }
}

fn network_app(save_dir: &Path) -> App<NetworkDispatcher> {
    let config = AppConfig {
        max_res: repo_path("origins/max-original/MAX.RES"),
        color_pal: repo_path("origins/max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        save_dir: Some(save_dir.to_path_buf()),
        ..AppConfig::default()
    };
    let mut app = App::<NetworkDispatcher>::new_network(config, TeamId::GREEN, PlayMode::TurnBased);
    app.initialize_game(&lobby());

    app
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_app_{name}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.subsec_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("create save dir");

    dir
}

fn click(app: &mut App<NetworkDispatcher>, x: i32, y: i32) {
    max_app::ui::handle_session_input(app, InputEvent::MouseClick(x, y));
    max_app::ui::handle_session_input(app, InputEvent::MouseRelease(x, y));
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_files_button_opens_the_save_menu_in_a_network_match() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("network-files-open");
    let mut app = network_app(&dir);

    // `FILES_OF` (17,4) 67×18 — `MENU_GUI_ITEM_FILES_BUTTON`.
    click(&mut app, 50, 12);

    let menu = app
        .save_load()
        .expect("FILES must open the Save/Load Menu in a network match");
    assert_eq!(menu.mode, SaveLoadMode::Save, "saving is allowed");
    assert_eq!(
        menu.category,
        MissionCategory::Multiplayer,
        "a network match saves as a Multiplayer game"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_network_save_writes_a_multiplayer_file_and_load_stays_forbidden() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("network-files-save");
    let mut app = network_app(&dir);

    // The same path as the panel `FILES` button (`game_manager.cpp:5524-5529`).
    click(&mut app, 50, 12);
    assert!(app.save_load().is_some(), "FILES opens the window");

    // `SaveLoadMenu_Save` in a network game writes the file (packet 16 is not in
    // our protocol, the state is not mutated).
    app.save_game_to_slot(1, "Network Match")
        .expect("network save writes the local file");
    let path = SaveLoadMenu::file_path(&dir, MissionCategory::Multiplayer, 1);
    let bytes = std::fs::read(&path).expect("saved file");
    let save = SaveFile::parse(&bytes).expect("the network save parses as V70");
    assert_eq!(
        save.header.save_game_type,
        FileType::Multiplayer,
        "`SaveLoad_Save` writes the match category (`saveload.cpp:391-396`)"
    );
    assert_eq!(
        save.header.world,
        Planet::Snowcrab,
        "the party's planet is the saved world"
    );

    // Loading is refused with the oracle's message and the window stays open.
    app.close_save_load();
    click(&mut app, 50, 12);
    {
        let menu = app.save_load_mut().expect("the window reopens");
        assert!(menu.slots[0].in_use, "slot 1 holds the save just written");
        menu.select(0);
    }

    // `Load` (`MNUBTN6U`, 514,438) — a press and a release over the button.
    click(&mut app, 514 + 54, 438 + 20);

    assert!(
        app.save_load().is_some(),
        "the refusal keeps the Save/Load Menu open"
    );
    assert!(
        app.save_load()
            .is_some_and(|menu| menu.status.contains("Unable to load a saved game")),
        "the oracle warning is shown"
    );
    assert!(
        app.hud()
            .log
            .lines()
            .iter()
            .any(|line| line.contains("Unable to load a saved game")),
        "the refusal reaches the HUD log"
    );

    // `Alt+L` / a full load window keep the same refusal.
    assert!(!app.open_load_menu(SessionChannel::Lockstep));
    assert!(
        !app.quick_load(SessionChannel::Lockstep),
        "quick load refused"
    );

    // `Alt+S`-style quick save is allowed in a network game too.
    app.close_save_load();
    app.set_last_save_slot(1);
    assert!(
        app.quick_save(SessionChannel::Lockstep),
        "quick save opens its confirmation in a network game"
    );
    app.close_save_confirm();

    std::fs::remove_dir_all(&dir).ok();
}
