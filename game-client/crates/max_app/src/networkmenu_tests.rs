//! Unit tests of the Multiplayer Setup Menu (`NetworkMenu`).
//!
//! The layout, the gates and the lobby projections are checked without a window:
//! the frames of the screen are the QA/golden layer (`qa/scripts/network-menu.qa`).

use max_core::enums::TeamClan;
use max_net::{GameInfo, GameStatus, LobbyGameSettings, WireName};

use super::*;
use crate::host::{HostLobby, HostLobbyConfig, HostSessionSettings, SessionPolicy};
use crate::net::LobbyInfo;
use crate::ui::SessionRequest;

fn settings() -> LobbyGameSettings {
    HostSessionSettings::default().lobby_settings()
}

fn host_form() -> NetworkMenuForm {
    NetworkMenuForm::host("Commander", 0, settings())
}

fn join_form() -> NetworkMenuForm {
    NetworkMenuForm::join("Commander", 0, settings())
}

fn game(id: &str, name: &str, players: u32) -> GameInfo {
    GameInfo {
        id: id.to_string(),
        name: name.to_string(),
        world: 0,
        status: GameStatus::Running,
        port: 31_554,
        players,
        min_players: 2,
        password_protected: false,
    }
}

fn host_lobby() -> HostLobby {
    let mut settings = HostSessionSettings::default();

    settings.seed = 0x0102_0304;

    HostLobby::new(HostLobbyConfig {
        host_name: "Host".to_string(),
        host_team: 0,
        min_players: 2,
        policy: SessionPolicy::Pause,
        settings: settings.lobby_settings(),
    })
}

#[test]
fn the_host_takes_the_first_jar_and_waits_for_a_second_player() {
    let form = host_form();

    assert_eq!(form.mode, NetworkMenuMode::Host);
    assert_eq!(form.player_team, Some(0));
    assert_eq!(form.slot_kind(0), TeamSlotKind::Player);
    assert_eq!(form.slots[0].name, "Commander");
    assert_eq!(form.seats(), 1);
    assert_eq!(form.slot_kind(1), TeamSlotKind::Closed);
    // The party definition: the host alone may create it (the guests join it later).
    assert!(form.start_enabled());
    // The oracle gate still needs a second player in a jar.
    assert!(!form.is_allowed_to_start_game());
    assert!(!form.ready_enabled());
}

#[test]
fn the_start_gate_needs_a_seat_two_players_and_the_live_lobby() {
    let mut form = host_form();

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
    };
    assert_eq!(form.seats(), 2);
    assert!(form.is_allowed_to_start_game());

    form.leave_seat();
    assert_eq!(form.player_team, None);
    assert!(!form.is_allowed_to_start_game());
}

#[test]
fn a_live_host_lobby_uses_the_oracle_start_gate() {
    let lobby = host_lobby();
    let mut form = NetworkMenuForm::from_host_lobby(&lobby, "Host", 0);

    assert_eq!(form.attachment, LobbyAttachment::Live);
    assert_eq!(form.player_team, Some(0));
    assert_eq!(form.slots[0].name, "Host");
    // One player: the oracle gate keeps `Start` disabled.
    assert!(!form.start_enabled());

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
    };
    assert!(form.start_enabled());
}

#[test]
fn a_jar_held_by_another_node_cannot_be_taken() {
    let mut form = host_form();

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(1),
    };

    assert!(!form.seat(1), "чужой банк не занимается");
    assert_eq!(form.player_team, Some(0));
    assert!(form.status.contains("taken"), "статус: {}", form.status);

    assert!(form.seat(2));
    assert_eq!(form.player_team, Some(2));
    assert_eq!(form.slot_kind(2), TeamSlotKind::Player);
    assert_eq!(
        form.slot_kind(0),
        TeamSlotKind::Closed,
        "прежний банк освобождается (ResetJar)"
    );
    assert!(
        form.seat(2),
        "повторный выбор своего же банка ничего не меняет"
    );
}

#[test]
fn the_join_list_offers_the_hosts_and_a_click_joins_one() {
    let mut form = join_form();

    form.replace_hosts(vec![
        LobbyHost::from_game(&game("g1", "Alpha", 1)),
        LobbyHost::from_game(&game("g2", "Beta", 2)),
    ]);

    assert!(!form.shows_party(), "до выбора хоста виден список");
    assert_eq!(form.host_row_at(TEXT_WINDOW.uly + 1), Some(0));
    assert_eq!(
        form.host_row_at(TEXT_WINDOW.uly + HOST_ROW_HEIGHT + 2),
        Some(1)
    );
    assert_eq!(
        form.host_row_at(TEXT_WINDOW.uly + HOST_ROW_HEIGHT * 3),
        None,
        "строк больше нет"
    );
    assert_eq!(
        form.action_at(TEXT_WINDOW.ulx + 10, TEXT_WINDOW.uly + 2),
        Some(NetworkMenuAction::TextRow(0))
    );

    assert!(form.join_host(1));
    assert!(form.shows_party(), "после входа — настройки партии и банки");
    assert_eq!(
        form.request,
        Some(SessionRequest {
            game_id: "g2".to_string(),
            password: None,
        })
    );
    assert_eq!(form.player_team, Some(0));
    assert_eq!(form.slot_kind(0), TeamSlotKind::Player);
    assert!(form.ready_enabled());
    assert!(!form.start_enabled());
}

#[test]
fn start_is_the_host_button_and_ready_the_client_button() {
    let mut form = host_form();
    let centre = (
        READY_OR_START.ulx + READY_OR_START.width / 2,
        READY_OR_START.uly + READY_OR_START.height / 2,
    );

    assert_eq!(
        form.action_at(centre.0, centre.1),
        Some(NetworkMenuAction::Start)
    );
    assert_eq!(NetworkMenuAction::Start.index(), 23);

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
    };
    let mut client = NetworkMenuForm::join("Commander", 0, settings());

    client.replace_hosts(vec![LobbyHost::from_game(&game("g1", "Alpha", 1))]);
    assert_eq!(
        client.action_at(centre.0, centre.1),
        None,
        "Ready выключен до входа в партию"
    );
    client.join_host(0);
    assert_eq!(
        client.action_at(centre.0, centre.1),
        Some(NetworkMenuAction::Ready)
    );
    assert_eq!(NetworkMenuAction::Ready.index(), 22);
}

#[test]
fn the_map_load_and_scenarios_buttons_belong_to_the_host_lobby() {
    let form = host_form();

    assert_eq!(
        form.action_at(MAP_BUTTON.ulx + 1, MAP_BUTTON.uly + 1),
        Some(NetworkMenuAction::Map)
    );
    assert_eq!(
        form.action_at(LOAD_BUTTON.ulx + 1, LOAD_BUTTON.uly + 1),
        Some(NetworkMenuAction::Load)
    );
    assert_eq!(
        form.action_at(SCENARIO_BUTTON.ulx + 1, SCENARIO_BUTTON.uly + 1),
        Some(NetworkMenuAction::Scenario)
    );
    assert_eq!(
        form.action_at(JARS[1].ulx + 2, JARS[1].uly + 2),
        Some(NetworkMenuAction::Jar(1))
    );

    let mut client = join_form();

    client.replace_hosts(vec![LobbyHost::from_game(&game("g1", "Alpha", 1))]);
    assert_eq!(
        client.action_at(MAP_BUTTON.ulx + 1, MAP_BUTTON.uly + 1),
        None,
        "в режиме join кнопки карты нет (DrawTextWindow — только у хоста)"
    );
    assert_eq!(
        client.action_at(CHAT_BUTTON.ulx + 1, CHAT_BUTTON.uly + 1),
        None,
        "чат закрыт до входа в партию (InitJoinScreen)"
    );
}

#[test]
fn the_settings_window_follows_the_party_block() {
    let mut form = host_form();

    form.settings.ini_world_index = 3;
    form.settings.ini_play_mode = 1;
    form.settings.ini_timer = 120;
    form.settings.ini_endturn = 45;
    form.settings.ini_start_gold = 250;
    form.settings.ini_raw_resource = 0;
    form.settings.ini_alien_derelicts = 2;
    form.settings.ini_victory_type = 1;
    form.settings.ini_victory_limit = 400;

    let lines = form.settings_lines();

    assert_eq!(lines[0], "Game Setup:");
    assert_eq!(lines[1], "Map: The Cooler");
    assert_eq!(lines[2], "File: ");
    assert_eq!(lines[3], "Play Mode: Simultaneous");
    assert_eq!(lines[4], "Turn Time: 120 - End Turn: 45");
    assert_eq!(lines[5], "Starting Credit: 250");
    assert_eq!(lines[6], "Raw Resources: Poor");
    assert_eq!(lines[9], "Alien Derelicts: Common");
    assert_eq!(lines[10], "Victory: 400 points");
}

#[test]
fn the_map_button_cycles_the_twenty_four_worlds() {
    let mut form = host_form();

    form.settings.ini_world_index = 23;
    form.cycle_world();
    assert_eq!(form.settings.ini_world_index, 0);
    assert_eq!(form.world_name(), "Snowcrab");
    assert!(form.settings.is_map_changed);
}

#[test]
fn the_name_editor_renames_the_jar_and_falls_back_to_no_name() {
    let mut form = host_form();

    form.begin_edit(NetworkField::Name);
    assert_eq!(form.name_text(), "Commander");
    form.edit_buffer.clear();
    for character in "Ada".chars() {
        form.push_char(character);
    }
    form.commit_edit();

    assert_eq!(form.player_name, "Ada");
    assert_eq!(form.slots[0].name, "Ada");
    assert_eq!(form.field, None);

    form.begin_edit(NetworkField::Name);
    form.edit_buffer.clear();
    form.commit_edit();
    assert_eq!(form.player_name, NO_NAME);
    assert_eq!(form.slots[0].name, NO_NAME);
}

#[test]
fn the_chat_editor_moves_the_line_to_the_message_bar() {
    let mut form = host_form();

    form.begin_edit(NetworkField::Chat);
    assert_eq!(form.chat_text(), "");
    for character in "hello".chars() {
        form.push_char(character);
    }
    form.send_chat();

    assert_eq!(form.chat_input, "hello");
    assert_eq!(form.chat_message, "hello");
    assert_eq!(form.field, None);

    form.begin_edit(NetworkField::Chat);
    form.edit_buffer.clear();
    form.cancel_edit();
    assert_eq!(form.chat_input, "", "Esc очищает строку ввода");
    assert_eq!(form.chat_message, "hello");
}

#[test]
fn the_guest_lobby_projects_into_the_same_screen() {
    let info = LobbyInfo {
        handshake: true,
        player_node: 11,
        host_node: 10,
        team_nodes: [10, 11, 0, 0],
        team_names: [
            WireName::from("Host"),
            WireName::from("Guest"),
            WireName::EMPTY,
            WireName::EMPTY,
        ],
        settings: Some(settings()),
        ..LobbyInfo::default()
    };
    let form = NetworkMenuForm::from_lobby_info(&info, "Guest", 0);

    assert_eq!(form.mode, NetworkMenuMode::Join);
    assert_eq!(form.attachment, LobbyAttachment::Live);
    assert!(form.shows_party());
    assert_eq!(form.slot_kind(0), TeamSlotKind::Remote);
    assert_eq!(form.slot_kind(1), TeamSlotKind::Player);
    assert_eq!(form.slots[0].name, "Host");
    assert_eq!(form.slots[1].name, "Guest");
    assert_eq!(form.player_team, Some(1));
    assert_eq!(form.seats(), 2);
    // The gate of the client is `Ready`; `Start` belongs to the host.
    assert!(form.ready_enabled());
    assert!(!form.start_enabled());
}

#[test]
fn the_jar_type_follows_the_node_range() {
    assert_eq!(slot_kind(0, 11), TeamSlotKind::Closed);
    assert_eq!(slot_kind(11, 11), TeamSlotKind::Player);
    assert_eq!(slot_kind(1, 11), TeamSlotKind::Computer);
    assert_eq!(slot_kind(4, 11), TeamSlotKind::Computer);
    assert_eq!(slot_kind(10, 11), TeamSlotKind::Remote);
}

#[test]
fn the_create_parameters_carry_the_party_settings() {
    let mut form = host_form();

    form.settings.ini_world_index = 5;
    form.settings.ini_timer = 120;
    form.settings.ini_start_gold = 100;

    let params = form.create_params();

    assert_eq!(params.name.as_deref(), Some("Commander's game"));
    assert_eq!(params.world, Some(5));
    assert_eq!(params.timer, Some(120));
    assert_eq!(params.start_gold, Some(100));
    assert_eq!(params.min_players, Some(2), "партия ждёт второго игрока");
    assert_eq!(params.password, None);
}

#[test]
fn the_clan_pick_applies_to_the_player_and_every_occupied_jar() {
    let mut form = host_form();

    assert_eq!(form.clan(), TeamClan::Random);
    assert_eq!(form.slots[0].clan, Some(0));

    form.apply_clan(TeamClan::Musashi);

    assert_eq!(form.clan, 5);
    assert_eq!(form.clan(), TeamClan::Musashi);
    assert_eq!(form.slots[0].clan, Some(5), "the seated player picks it up");

    // A jar taken after the pick inherits the chosen clan.
    assert!(form.seat(1));
    assert_eq!(form.slots[1].clan, Some(5));

    // `Random` is not a regular cycle step: it is its own value again. The pick
    // follows the occupied jar (`seat(1)` moved the player out of jar 0).
    form.apply_clan(TeamClan::Random);
    assert_eq!(form.clan(), TeamClan::Random);
    assert_eq!(form.slots[1].clan, Some(0));
}

/// The screen really draws on the `MULTGAME` resources when the game data is present.
#[test]
fn the_screen_paints_the_multgame_party_frame() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let max_res_path = root.join("origins/max-original/MAX.RES");

    if !max_res_path.is_file() {
        eprintln!("пропуск: нет {}", max_res_path.display());

        return;
    }

    let archive = max_assets::ResArchive::open(&max_res_path).expect("MAX.RES");
    let menu = crate::menu::MenuAssets::load(&archive).expect("menu assets");
    let form = host_form();
    let mut frame = max_render::buffer::RgbaBuffer::new(640, 480);

    let painted = draw_network_menu(
        &mut frame,
        &menu,
        &form,
        Some(&root.join("origins/max-original")),
        "",
    );

    assert!(painted > 0, "кадр пуст");
    // The `MULTGAME` background is there: the top-left corner is not the cleared buffer.
    assert_eq!(
        frame.get(10, 10),
        menu.join_background()
            .rgb(10, 10)
            .map(max_render::buffer::Rgba::from_rgb),
        "фон экрана — MULTGAME"
    );
}

#[test]
fn the_party_settings_block_is_the_host_session_block() {
    let lobby = host_lobby();
    let form = NetworkMenuForm::from_host_lobby(&lobby, "Host", 0);

    assert_eq!(&form.settings, lobby.settings());
    assert_eq!(form.settings.ini_victory_limit, 50);
    assert_eq!(
        form.settings.mission_category,
        max_core::victory::MissionCategory::Multiplayer
    );
    assert_eq!(form.slots[0].clan, Some(0));
    assert_eq!(
        u8::from(TeamClan::Random),
        0,
        "клан 0 — Random, как у CLN0LOGO"
    );
}
