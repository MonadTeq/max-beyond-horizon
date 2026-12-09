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
    // The oracle gate needs a second player in a jar: a solo host cannot start.
    assert!(!form.is_allowed_to_start_game());
    assert!(!form.start_enabled());
    assert!(!form.ready_enabled());
}

#[test]
fn the_start_gate_needs_a_seat_two_players_and_the_live_lobby() {
    let mut form = host_form();

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
        ready: true,
    };
    assert_eq!(form.seats(), 2);
    assert!(form.is_allowed_to_start_game());

    form.leave_seat();
    assert_eq!(form.player_team, None);
    assert!(!form.is_allowed_to_start_game());
}

/// `IsAllowedToStartGame` needs a second seat; a computer jar is always "in use"
/// (there is no client to send READY, the host drives the AI team), so the host and
/// one computer already satisfy the gate.
#[test]
fn a_computer_seat_counts_as_the_opponent_for_start() {
    let mut form = host_form();
    let centre = (
        READY_OR_START.ulx + READY_OR_START.width / 2,
        READY_OR_START.uly + READY_OR_START.height / 2,
    );

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Computer,
        name: "Computer".to_string(),
        clan: Some(0),
        ready: false,
    };

    assert_eq!(form.seats(), 2);
    assert!(
        form.is_allowed_to_start_game(),
        "the AI jar counts as in use"
    );
    assert!(form.start_enabled());
    assert_eq!(
        form.action_at(centre.0, centre.1),
        Some(NetworkMenuAction::Start)
    );

    // Without a seat of our own the gate stays closed even with a computer jar.
    form.leave_seat();
    assert!(!form.start_enabled());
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
        ready: true,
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
        ready: true,
    };

    assert!(
        !form.seat(1),
        "С‡СѓР¶РѕР№ Р±Р°РЅРє РЅРµ Р·Р°РЅРёРјР°РµС‚СЃСЏ"
    );
    assert_eq!(form.player_team, Some(0));
    assert!(
        form.status.contains("taken"),
        "СЃС‚Р°С‚СѓСЃ: {}",
        form.status
    );

    assert!(form.seat(2));
    assert_eq!(form.player_team, Some(2));
    assert_eq!(form.slot_kind(2), TeamSlotKind::Player);
    assert_eq!(
        form.slot_kind(0),
        TeamSlotKind::Closed,
        "РїСЂРµР¶РЅРёР№ Р±Р°РЅРє РѕСЃРІРѕР±РѕР¶РґР°РµС‚СЃСЏ (ResetJar)"
    );
    assert!(
        form.seat(2),
        "РїРѕРІС‚РѕСЂРЅС‹Р№ РІС‹Р±РѕСЂ СЃРІРѕРµРіРѕ Р¶Рµ Р±Р°РЅРєР° РЅРёС‡РµРіРѕ РЅРµ РјРµРЅСЏРµС‚"
    );
}

#[test]
fn the_join_list_offers_the_hosts_and_a_click_joins_one() {
    let mut form = join_form();

    form.replace_hosts(vec![
        LobbyHost::from_game(&game("g1", "Alpha", 1)),
        LobbyHost::from_game(&game("g2", "Beta", 2)),
    ]);

    assert!(
        !form.shows_party(),
        "РґРѕ РІС‹Р±РѕСЂР° С…РѕСЃС‚Р° РІРёРґРµРЅ СЃРїРёСЃРѕРє"
    );
    assert_eq!(form.host_row_at(TEXT_WINDOW.uly + 1), Some(0));
    assert_eq!(
        form.host_row_at(TEXT_WINDOW.uly + HOST_ROW_HEIGHT + 2),
        Some(1)
    );
    assert_eq!(
        form.host_row_at(TEXT_WINDOW.uly + HOST_ROW_HEIGHT * 3),
        None,
        "СЃС‚СЂРѕРє Р±РѕР»СЊС€Рµ РЅРµС‚"
    );
    assert_eq!(
        form.action_at(TEXT_WINDOW.ulx + 10, TEXT_WINDOW.uly + 2),
        Some(NetworkMenuAction::TextRow(0))
    );

    assert!(form.join_host(1));
    assert!(
        form.shows_party(),
        "РїРѕСЃР»Рµ РІС…РѕРґР° вЂ” РЅР°СЃС‚СЂРѕР№РєРё РїР°СЂС‚РёРё Рё Р±Р°РЅРєРё"
    );
    assert_eq!(
        form.request,
        Some(SessionRequest {
            game_id: "g2".to_string(),
            password: None,
            endpoint: None,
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

    // A solo host has no opponent yet: the oracle `CopyDisabled` state leaves the
    // `Start` control absent and the click unarmed.
    assert_eq!(form.action_at(centre.0, centre.1), None);
    assert_eq!(NetworkMenuAction::Start.index(), 23);

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
        ready: true,
    };
    assert_eq!(
        form.action_at(centre.0, centre.1),
        Some(NetworkMenuAction::Start)
    );
    let mut client = NetworkMenuForm::join("Commander", 0, settings());

    client.replace_hosts(vec![LobbyHost::from_game(&game("g1", "Alpha", 1))]);
    assert_eq!(
        client.action_at(centre.0, centre.1),
        None,
        "Ready РІС‹РєР»СЋС‡РµРЅ РґРѕ РІС…РѕРґР° РІ РїР°СЂС‚РёСЋ"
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
        "РІ СЂРµР¶РёРјРµ join РєРЅРѕРїРєРё РєР°СЂС‚С‹ РЅРµС‚ (DrawTextWindow вЂ” С‚РѕР»СЊРєРѕ Сѓ С…РѕСЃС‚Р°)"
    );
    assert_eq!(
        client.action_at(CHAT_BUTTON.ulx + 1, CHAT_BUTTON.uly + 1),
        None,
        "С‡Р°С‚ Р·Р°РєСЂС‹С‚ РґРѕ РІС…РѕРґР° РІ РїР°СЂС‚РёСЋ (InitJoinScreen)"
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

/// The roster block of the settings window carries what the jar captions cannot:
/// the local clan and the packet-35 READY flag (D3/D7).
#[test]
fn the_roster_block_shows_the_local_clan_and_the_ready_flag() {
    let mut form = host_form();

    form.apply_clan(TeamClan::Musashi);
    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(5),
        ready: true,
    };

    let lines = form.settings_lines();

    assert_eq!(lines[11], "Players:");
    assert_eq!(lines[12], "1 Commander - Musashi READY");
    assert_eq!(lines[13], "2 Guest READY");

    // A guest that has not sent packet 35 is listed without READY.
    form.slots[1].ready = false;
    assert_eq!(form.settings_lines()[13], "2 Guest");

    // Every occupied jar is shown; a free jar is not.
    form.slots[2] = TeamSlot {
        kind: TeamSlotKind::Computer,
        name: "Computer".to_string(),
        clan: None,
        ready: true,
    };
    assert_eq!(form.settings_lines()[14], "3 Computer READY");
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
    assert_eq!(
        form.chat_input, "",
        "Esc РѕС‡РёС‰Р°РµС‚ СЃС‚СЂРѕРєСѓ РІРІРѕРґР°"
    );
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
    assert_eq!(
        params.min_players,
        Some(2),
        "РїР°СЂС‚РёСЏ Р¶РґС‘С‚ РІС‚РѕСЂРѕРіРѕ РёРіСЂРѕРєР°"
    );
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
        eprintln!("РїСЂРѕРїСѓСЃРє: РЅРµС‚ {}", max_res_path.display());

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

    assert!(painted > 0, "РєР°РґСЂ РїСѓСЃС‚");
    // The `MULTGAME` background is there: the top-left corner is not the cleared buffer.
    assert_eq!(
        frame.get(10, 10),
        menu.join_background()
            .rgb(10, 10)
            .map(max_render::buffer::Rgba::from_rgb),
        "С„РѕРЅ СЌРєСЂР°РЅР° вЂ” MULTGAME"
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
        "РєР»Р°РЅ 0 вЂ” Random, РєР°Рє Сѓ CLN0LOGO"
    );
}

use crate::host::HOST_NODE_ID;
use max_net::{LobbyPacket, Packet};

/// `IsAllowedToStartGame` also needs every occupied jar **in use** - a guest that
/// is seated but has not sent READY (packet 35) keeps `Start` disabled.
#[test]
fn a_seated_guest_that_is_not_ready_keeps_start_off() {
    let mut form = NetworkMenuForm::from_host_lobby(&host_lobby(), "Host", 0);

    form.slots[1] = TeamSlot {
        kind: TeamSlotKind::Remote,
        name: "Guest".to_string(),
        clan: Some(0),
        ready: false,
    };

    assert_eq!(form.seats(), 2);
    assert!(
        !form.is_allowed_to_start_game(),
        "team_nodes[1] != 0 but team_jar_in_use[1] == 0"
    );
    assert!(!form.start_enabled());

    form.slots[1].ready = true;

    assert!(form.is_allowed_to_start_game());
    assert!(form.start_enabled());
}

/// The host's live lobby projects the guest's packet-35 READY into the jar.
#[test]
fn the_live_lobby_is_ready_only_after_the_guest_packet_35() {
    let mut lobby = host_lobby();

    lobby.on_verified(7);
    lobby.on_packet(7, &lobby_packet(LobbyPacket::EnterLobby { node: 0 }));
    let actions = lobby.on_packet(
        7,
        &lobby_packet(LobbyPacket::Register {
            host_node: HOST_NODE_ID,
        }),
    );
    let node = actions
        .iter()
        .find_map(|action| match &action.packet {
            LobbyPacket::Welcome(welcome) => Some(welcome.player_node),
            _ => None,
        })
        .expect("29 must welcome the guest");

    let select = |ready: bool| {
        lobby_packet(LobbyPacket::TeamSelect {
            host_node: HOST_NODE_ID,
            player_node: node,
            team_slot: 1,
            ready,
            team_name: "Guest".to_string(),
        })
    };

    lobby.on_packet(7, &select(false));
    let form = NetworkMenuForm::from_host_lobby(&lobby, "Host", 0);
    assert_eq!(form.slots[1].kind, TeamSlotKind::Remote);
    assert!(!form.slots[1].ready);
    assert!(!form.start_enabled());

    lobby.on_packet(7, &select(true));
    let form = NetworkMenuForm::from_host_lobby(&lobby, "Host", 0);
    assert!(form.slots[1].ready);
    assert!(form.is_allowed_to_start_game());
    assert!(form.start_enabled());
}

fn lobby_packet(packet: LobbyPacket) -> Packet {
    Packet::Lobby(packet)
}
