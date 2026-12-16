//! Campaign GOAL button and goal modal.
//!
//! Oracle: `GameManager_MenuInitButtons` (`game_manager.cpp:7794-7800`) swaps the
//! CHAT picture and caption for `GOAL_OFF`/"Goal" when a single-player mission has
//! a description; `GameManager_MenuClickChatGoalButton` (`game_manager.cpp:3898-3916`)
//! shows `"{title}\n\n{description}"` in the modal `DialogMenu`.
//!
//! Gates:
//! 1. a campaign mission start shows GOAL and the goal text is the descriptor's
//!    title + description;
//! 2. clicking the slot opens the goal modal with exactly that wrapped text and
//!    Esc closes it;
//! 3. the panel picture and caption switch between GOAL and CHAT;
//! 4. a save loaded by its V70 header resolves the same goal;
//! 5. a network match and a custom save (empty description) keep CHAT.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use max_app::dialog::TEXT_AREA;
use max_app::local::LocalSetup;
use max_app::menu::wrap_gnw_text;
use max_app::panels::PanelButton;
use max_app::ui::{handle_session_input, InputEvent, Key};
use max_app::{App, AppConfig};
use max_assets::MissionRegistry;
use max_core::victory::MissionCategory;
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::layout;

/// `origins/max-original/SAVE1.CAM` — campaign 1 (`SC_C0001`).
const SAVE1_CAMPAIGN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test-data/save1_v70.cam"));

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn patches_res() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/PATCHES.RES")
}

fn campaign_data_dir(name: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);

    let dir = std::env::temp_dir().join(format!(
        "max_app_campaign_goal_{name}_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));

    std::fs::create_dir_all(&dir).expect("create temp data dir");
    std::fs::write(dir.join("SAVE1.CAM"), SAVE1_CAMPAIGN).expect("SAVE1.CAM");
    dir
}

fn app_in(dir: &Path) -> App {
    let root = repo_root();
    let config = AppConfig {
        max_res: root.join("origins/max-original/MAX.RES"),
        color_pal: root.join("origins/max-original/COLOR.PAL"),
        patches_res: patches_res(),
        ..Default::default()
    }
    .with_save_dir(dir)
    .with_save_data_dir(dir);
    let mut app = App::new(config);
    app.init_assets().expect("game assets load");
    app
}

fn mission_setup() -> LocalSetup {
    LocalSetup {
        player_name: "Commander".to_string(),
        ..LocalSetup::default()
    }
}

fn goal_region(frame: &RgbaBuffer) -> Vec<Option<Rgba>> {
    let rect = layout::CHAT_BUTTON;
    let mut pixels = Vec::new();

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            pixels.push(frame.get(x, y));
        }
    }

    pixels
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn campaign_mission_shows_goal_and_click_opens_the_goal_modal() {
    if original_data::original_data_missing() {
        return;
    }

    let dir = campaign_data_dir("start");
    let registry = MissionRegistry::open(patches_res(), &dir).expect("PATCHES.RES parses");
    let descriptor = registry.missions(MissionCategory::Campaign)[0].clone();
    let mut app = app_in(&dir);

    app.start_mission_from_registry(&registry, MissionCategory::Campaign, 0, &mission_setup())
        .expect("campaign 1 starts");

    let goal = app.mission_goal().expect("campaign 1 has a goal");
    assert_eq!(goal.title(), descriptor.title_text());
    assert_eq!(goal.description(), descriptor.description_text());
    assert_eq!(
        goal.text(),
        format!(
            "{}\n\n{}",
            descriptor.title_text(),
            descriptor.description_text()
        )
    );
    assert!(
        app.shows_goal_button(),
        "a single-player campaign mission with a description shows GOAL"
    );
    let expected_lines = wrap_gnw_text(&goal.text(), TEXT_AREA.width);

    // The picture and caption follow the session rule: GOAL vs CHAT.
    assert_eq!(PanelButton::chat_goal_caption(true), "Goal");
    assert_eq!(PanelButton::chat_goal_caption(false), "Chat");
    let goal_frame = app.render_frame();
    app.universe_mut().set_network_game(true);
    assert!(!app.shows_goal_button(), "a network game always shows CHAT");
    assert!(!app.open_goal_dialog(), "a network game cannot open GOAL");
    let chat_frame = app.render_frame();
    assert_ne!(
        goal_region(&goal_frame),
        goal_region(&chat_frame),
        "the CHAT/GOAL slot must repaint the picture and the caption"
    );
    app.universe_mut().set_network_game(false);

    // The panel click (`GameManager_MenuClickChatGoalButton`): a single-player
    // session opens the goal modal, not the chat window.
    let rect = layout::CHAT_BUTTON;
    let (x, y) = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    handle_session_input(&mut app, InputEvent::MouseRelease(x, y));

    assert!(
        app.chat_menu().is_none(),
        "single player must not open CHAT"
    );
    let dialog = app.goal_dialog().expect("the goal modal opened");
    assert_eq!(
        dialog.lines(),
        expected_lines.as_slice(),
        "the modal text is the title + a blank line + the description"
    );

    // The modal consumes other input and Esc closes it.
    handle_session_input(&mut app, InputEvent::MouseClick(320, 240));
    assert!(
        app.goal_dialog().is_some(),
        "a click behind the modal is ignored"
    );
    handle_session_input(&mut app, InputEvent::Key(Key::Escape));
    assert!(app.goal_dialog().is_none(), "Esc closes the goal modal");

    std::fs::remove_dir_all(&dir).ok();
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_campaign_save_resolves_its_goal_from_the_v70_header() {
    if original_data::original_data_missing() {
        return;
    }

    let dir = campaign_data_dir("load");
    let registry = MissionRegistry::open(patches_res(), &dir).expect("PATCHES.RES parses");
    let descriptor = registry.missions(MissionCategory::Campaign)[0].clone();
    let mut app = app_in(&dir);

    let bytes = std::fs::read(dir.join("SAVE1.CAM")).expect("SAVE1.CAM");
    app.start_local_game_from_save(&mission_setup(), &bytes)
        .expect("direct V70 load of campaign 1");

    let goal = app
        .mission_goal()
        .expect("the save header names campaign 1");
    assert_eq!(goal.title(), descriptor.title_text());
    assert_eq!(goal.description(), descriptor.description_text());
    assert!(app.shows_goal_button());

    std::fs::remove_dir_all(&dir).ok();
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_custom_save_without_a_description_keeps_chat() {
    if original_data::original_data_missing() {
        return;
    }

    let dir = campaign_data_dir("custom");
    let mut app = app_in(&dir);
    let bytes = std::fs::read(repo_root().join("qa/saves/sp-turn1.dta")).expect("custom save");

    app.start_local_game_from_save(&mission_setup(), &bytes)
        .expect("custom save loads");

    assert!(!app.shows_goal_button(), "an empty description shows CHAT");
    assert!(
        !app.open_goal_dialog(),
        "a custom match cannot open the goal modal"
    );

    std::fs::remove_dir_all(&dir).ok();
}
