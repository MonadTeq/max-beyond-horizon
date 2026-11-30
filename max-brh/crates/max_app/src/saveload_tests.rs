//! Unit tests of the save/load window geometry, 1:1 with `saveloadmenu.cpp`.

use super::*;

/// The slot plates and the edit line are the resource rectangles of the oracle.
#[test]
fn slot_plates_match_the_original_resources() {
    // `FNAME_UP` is 100x18 at slot-local (40,16); `FTYPE_UP` -- 48x18 at (145,16).
    assert_eq!(SLOT_NAME_PLATE, PixelRect::new(40, 16, 100, 18));
    assert_eq!(SLOT_TYPE_PLATE, PixelRect::new(145, 16, 48, 18));
    // `Text_TextBox(..., 0, 0, 40, 70)` -- the number is centered in the whole slot.
    assert_eq!(SLOT_NUMBER_BOX, PixelRect::new(0, 0, 40, 70));
    // `TextEdit(..., 45, 39, 143, 17, ...)` with `uly += (17 - 10) / 2 = 42`.
    assert_eq!(SLOT_NAME_EDIT, PixelRect::new(45, 42, 143, 10));
}

/// The bottom row is the C++ `buttons[]` array (`saveloadmenu.cpp:248-267`):
/// pages 33/63, `Save` 132, `Quit` 243, `Return`/`Cancel` 354, `?` 465, `Load` 514.
#[test]
fn bottom_button_row_matches_saveloadmenu() {
    assert_eq!(PAGE_UP, PixelRect::new(33, 438, 28, 29));
    assert_eq!(PAGE_DOWN, PixelRect::new(63, 438, 28, 29));
    assert_eq!(SAVE_BUTTON, PixelRect::new(132, 438, 109, 40));
    assert_eq!(QUIT_BUTTON, PixelRect::new(243, 438, 109, 40));
    assert_eq!(CANCEL_BUTTON, PixelRect::new(354, 438, 109, 40));
    assert_eq!(HELP_BUTTON, PixelRect::new(465, 438, 48, 40));
    assert_eq!(LOAD_BUTTON, PixelRect::new(514, 438, 109, 40));

    let dir = std::env::temp_dir().join("max_brh_saveload_tests");
    let _ = std::fs::create_dir_all(&dir);

    let mut save = SaveLoadMenu::new(SaveLoadMode::Save, MissionCategory::Custom, &dir);
    // `MNUBTN4U` (354) is the save-mode `Return` (`_(6b01)`), not a load.
    assert_eq!(save.click(400, 450), SaveLoadAction::Cancel);
    assert_eq!(save.click(297, 450), SaveLoadAction::QuitToMainMenu);
    assert_eq!(save.click(489, 450), SaveLoadAction::Help);
    // `Save`/`Quit` exist only in save mode.
    let mut load = SaveLoadMenu::new(SaveLoadMode::Load, MissionCategory::Custom, &dir);
    assert_eq!(
        load.click(297, 450),
        SaveLoadAction::None,
        "load mode has no Quit"
    );
    assert_eq!(
        load.click(200, 450),
        SaveLoadAction::None,
        "load mode has no Save"
    );
    assert_eq!(load.click(489, 450), SaveLoadAction::Help);

    let _ = std::fs::remove_dir_all(&dir);
}

/// Titles of the two modes (`_(5426)` "Save/Load Menu" / `_(63e7)` "Load Menu").
#[test]
fn mode_titles_match_the_language_file() {
    assert_eq!(SaveLoadMode::Save.title(), "Save/Load Menu");
    assert_eq!(SaveLoadMode::Load.title(), "Load Menu");
}

/// `SaveLoadMenu_SaveTypeTitles`: an existing file keeps the save-file category,
/// an empty slot keeps the mission category (`saveloadmenu.cpp:187-197`).
#[test]
fn save_type_titles_follow_the_saveloadmenu_table() {
    // In use: custom/training/campaign/demo/scenario -- all `Custom` (the
    // save-file category, `saveload.cpp:1741`).
    for category in [
        MissionCategory::Custom,
        MissionCategory::Training,
        MissionCategory::Campaign,
        MissionCategory::Demo,
        MissionCategory::Scenario,
    ] {
        assert_eq!(save_type_title(category, true), "Custom", "{category:?}");
    }
    assert_eq!(save_type_title(MissionCategory::HotSeat, true), "Hot seat");
    assert_eq!(save_type_title(MissionCategory::Multiplayer, true), "Multi");

    // Empty slot: the title index is the **mission** category
    // (`slots[i].save_file_type = mission_category`).
    assert_eq!(
        save_type_title(MissionCategory::Training, false),
        "Learning"
    );
    assert_eq!(
        save_type_title(MissionCategory::Campaign, false),
        "Campaign"
    );
    assert_eq!(
        save_type_title(MissionCategory::Scenario, false),
        "Scenario"
    );
    assert_eq!(
        save_type_title(MissionCategory::MultiPlayerScenario, false),
        "MPS"
    );
}

/// The slot grid is two columns of five rows (`402*(i/5)+16`, `76*(i%5)+44`),
/// 200x70 (`FILE*_UP`).
#[test]
fn slot_grid_matches_the_resource_layout() {
    assert_eq!(slot_rect(0), PixelRect::new(16, 44, 200, 70));
    assert_eq!(slot_rect(4), PixelRect::new(16, 348, 200, 70));
    assert_eq!(slot_rect(5), PixelRect::new(418, 44, 200, 70));
    assert_eq!(slot_rect(9), PixelRect::new(418, 348, 200, 70));
}
