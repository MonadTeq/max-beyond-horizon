//! Unit tests of the party `Options` sub-screen (`NetworkMenu::EventOptions`).

use super::*;
use crate::host::HostSessionSettings;

fn settings() -> LobbyGameSettings {
    HostSessionSettings::default().lobby_settings()
}

fn form() -> NetworkOptionsForm {
    NetworkOptionsForm::new(settings())
}

#[test]
fn the_custom_party_offers_the_economy_panels() {
    let form = form();
    let view = form.view();

    assert_eq!(form.mode, NetworkOptionsMode::Custom);
    assert!(!view.show_opponent, "the network screen has no AI panel");
    assert!(view.show_economy, "mode 3 keeps credit/resources/victory");
    assert_eq!(view.name, None, "no single-player name field");
    assert_eq!(view.timer_index, 3, "the default 180 s selects the 180 row");
    assert_eq!(view.play_mode, PlayMode::TurnBased);
    assert_eq!(view.victory_type, VictoryType::Duration);
}

/// The oracle hides the `Computer Opponent` panel for a network party
/// (`gameconfigmenu.cpp:328-343`); the port lists the roster in the freed block.
#[test]
fn the_freed_panel_lists_the_party_roster() {
    use crate::networkmenu::TeamSlot;

    let mut party = std::array::from_fn(|_| TeamSlot::closed());

    party[0] = TeamSlot {
        kind: crate::networkmenu::TeamSlotKind::Player,
        name: "Host".to_string(),
        clan: Some(5),
        ready: true,
    };
    party[1] = TeamSlot {
        kind: crate::networkmenu::TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(5),
        ready: true,
    };

    let form = NetworkOptionsForm::new_with_party(settings(), party.clone(), Some(0), 5);
    let lines = form.party_lines();

    assert_eq!(lines.len(), 4, "two lines per occupied jar");
    assert_eq!(lines[0].0, "1. Host");
    assert_eq!(
        lines[1].0, "Musashi - READY",
        "the local seat prints its clan and the READY flag"
    );
    assert_eq!(lines[2].0, "2. Guest");
    assert_eq!(
        lines[3].0, "READY",
        "a peer's clan is not on the wire, its READY flag is"
    );
    assert_eq!(lines[1].1, (crate::setup::GREEN, 0xA7, 0xE6));

    // A seated but not ready guest is brown.
    party[1].ready = false;
    let form = NetworkOptionsForm::new_with_party(settings(), party, Some(0), 5);
    let lines = form.party_lines();

    assert_eq!(lines[3].0, "WAITING");
    assert_eq!(lines[3].1, crate::setup::BROWN);
}

#[test]
fn a_scenario_party_offers_only_the_timers_and_the_play_mode() {
    let mut settings = settings();

    settings.is_multi_scenario = true;
    settings.ini_start_gold = 100;

    let mut form = NetworkOptionsForm::new(settings);
    let view = form.view();

    assert_eq!(form.mode, NetworkOptionsMode::Scenario);
    assert!(!view.show_economy, "mode 4 keeps the scenario values");

    // A click on the hidden credit row does not change the block: the value belongs
    // to the scenario file (`gameconfigmenu.cpp:84-89`, `:328-343`).
    let before = form.settings.ini_start_gold;
    assert_eq!(form.click(169, 332), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_start_gold, before);
}

#[test]
fn the_timer_play_mode_and_credit_rows_write_the_party_block() {
    let mut form = form();

    // `Turn Limit: 120` — `CONFIG_ITEMS[17]` (227,135)-(307,150).
    assert_eq!(form.click(267, 142), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_timer, 120);

    // `End Turn: 45` — `CONFIG_ITEMS[25]` (331,150)-(411,165).
    assert_eq!(form.click(371, 157), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_endturn, 45);

    // `Simultaneous Moves` — `CONFIG_ITEMS[30]` (480,115)-(580,145).
    assert_eq!(form.click(530, 130), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_play_mode, 1);
    assert_eq!(form.view().play_mode, PlayMode::SimultaneousMoves);

    // `Starting Credit: 100` — `CONFIG_ITEMS[39]` (144,325)-(194,340).
    assert_eq!(form.click(169, 332), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_start_gold, 100);

    // `Raw Resources: Poor` — `CONFIG_ITEMS[47]` (225,292)-(287,304).
    assert_eq!(form.click(256, 298), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_raw_resource, 0);
}

#[test]
fn the_victory_radios_and_limit_fields_follow_the_config_menu() {
    let mut form = form();

    // `Duration: Long` (400 turns) — `CONFIG_ITEMS[63]` (447,345)-(507,360).
    assert_eq!(form.click(477, 352), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_victory_type, 0);
    assert_eq!(form.settings.ini_victory_limit, 400);

    // `Score: Medium` (400 points) — `CONFIG_ITEMS[65]` (551,325)-(611,340).
    assert_eq!(form.click(581, 332), NetworkOptionsAction::None);
    assert_eq!(form.settings.ini_victory_type, 1);
    assert_eq!(form.settings.ini_victory_limit, 400);

    // The numeric `Score:` field `CONFIG_ITEMS[68]` (551,370)-(611,390).
    assert_eq!(form.click(581, 380), NetworkOptionsAction::None);
    assert_eq!(form.editing_victory, Some(VictoryType::Score));
    // The editor opens with the current value (`SetEditedText`); clear it before
    // typing, like a player does with Backspace.
    form.victory_text.clear();
    for character in "650".chars() {
        form.push_char(character);
    }
    form.apply_victory_text();
    assert_eq!(form.editing_victory, None);
    assert_eq!(form.settings.ini_victory_limit, 650);
    assert_eq!(form.settings.ini_victory_type, 1);
}

#[test]
fn the_done_action_accepts_the_typed_limit() {
    let mut form = form();

    assert_eq!(form.click(477, 380), NetworkOptionsAction::None);
    form.victory_text.clear();
    for character in "777".chars() {
        form.push_char(character);
    }

    let block = form.done();

    assert_eq!(block.ini_victory_type, 0);
    assert_eq!(block.ini_victory_limit, 777);
}

#[test]
fn the_bottom_row_returns_the_config_menu_actions() {
    let mut form = form();

    assert_eq!(
        form.click(
            crate::setup::OPTIONS_CANCEL.ulx + 2,
            crate::setup::OPTIONS_CANCEL.uly + 2
        ),
        NetworkOptionsAction::Cancel
    );
    assert_eq!(
        form.click(
            crate::setup::OPTIONS_HELP.ulx + 2,
            crate::setup::OPTIONS_HELP.uly + 2
        ),
        NetworkOptionsAction::Help
    );
    assert_eq!(
        form.click(
            crate::setup::OPTIONS_DONE.ulx + 2,
            crate::setup::OPTIONS_DONE.uly + 2
        ),
        NetworkOptionsAction::Done
    );
}
