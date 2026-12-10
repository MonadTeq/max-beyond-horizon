//! The End Turn button in a network match (frame test).
//!
//! Oracle: `GameManager_MenuClickEndTurnButton` (`game_manager.cpp:3977-3983`)
//! copies the down image `R_ENDT_D + ActiveTurnTeam` and presses the button; the
//! click path sends packet 06 and presses it right away (`:878-887`).
//! `GameManager_UpdateGui` releases it for `TEAM_TYPE_PLAYER` (`:2438`), presses
//! it for `TEAM_TYPE_COMPUTER` (`:2480`) and leaves it untouched for
//! `TEAM_TYPE_REMOTE` (`:2483-2487`) — the "turn passed" cue stays for the whole
//! peer wait. The label is baked per team in `FontColor(team + 1, team + 1,
//! 0x3F)` (`:7860-7883`), so the pressed caption is the colour of the team whose
//! turn is active.
//!
//! The test builds a network client whose local team is GREEN (not the RED
//! default of a fresh world), closes its turn exactly the way the network loop
//! does (the End Turn release sets the lockstep request, the loop applies packet
//! 06), and checks the drawn frame: pressed + GREEN caption while the turn is
//! passed; released + the yellowish raised `ENDTRN_U` label once it returns —
//! the team colour lives only in the pressed state, exactly as in the oracle.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::net::dispatcher::NetworkDispatcher;
use max_app::panels::{
    PanelButton, UiPalette, END_TURN_OUTLINE, END_TURN_TEXT, SHADOW, TEAM_TEXT_SHADOW,
};
use max_app::{App, AppConfig};
use max_core::enums::{GameStateType, PlayMode};
use max_core::events::command_finished_turn;
use max_core::team::{TeamId, TeamKind};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// `WINDOW_ENDTURN_BUTTON` — (390,2) 72x21 (`window_manager.cpp:54`).
const END_TURN_RECT: PixelRect = PixelRect::new(390, 2, 72, 21);

/// Pixels of exactly this RGBA inside the rectangle.
fn count_color(frame: &RgbaBuffer, rect: PixelRect, color: Rgba) -> usize {
    let mut count = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            if frame.get(x, y) == Some(color) {
                count += 1;
            }
        }
    }

    count
}

/// Pixels that differ between the two frames inside the rectangle.
fn changed_pixels(before: &RgbaBuffer, after: &RgbaBuffer, rect: PixelRect) -> usize {
    let mut changed = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            if before.get(x, y) != after.get(x, y) {
                changed += 1;
            }
        }
    }

    changed
}

/// Saves a frame to `qa/out/network-end-turn/` (the gitignored QA drop
/// directory) so the three states can be inspected with the eyes, as the other
/// frame tests of this crate do (`air_intercept_visual_halt`).
fn save_frame(frame: &RgbaBuffer, name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../qa/out/network-end-turn");
    let _ = std::fs::create_dir_all(&dir);
    let image = max_app::qa::png::Image::from_rgba(frame.width(), frame.height(), frame.pixels());
    let _ = max_app::qa::png::write(dir.join(format!("{name}.png")), &image);
}

/// A completed lobby of a two-human party on the host's `SNOW_1`: nodes 10/11 in
/// the RED/GREEN jars, the local player is GREEN (`Remote_SetupPlayers`,
/// `remote.cpp:672-734`).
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

/// A network client of a two-human party; the local player is GREEN.
///
/// The world comes from [`App::initialize_game`] — the same install path the
/// guest and the host run after the lobby — so the fixture cannot drift from the
/// real match setup (team types, player team, active turn team). The frame test
/// inspects the panel, not the map.
fn network_app() -> App<NetworkDispatcher> {
    let config = AppConfig {
        max_res: repo_path("origins/max-original/MAX.RES"),
        color_pal: repo_path("origins/max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        ..Default::default()
    };
    let mut app = App::<NetworkDispatcher>::new_network(config, TeamId::GREEN, PlayMode::TurnBased);
    app.initialize_game(&lobby());

    app
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_world_install_opens_the_round_on_its_first_team() {
    if original_data::original_data_missing() {
        return;
    }

    let app = network_app();
    let state = app.state_ref();

    assert_eq!(app.player_team(), TeamId::GREEN);
    assert_eq!(
        state.team(TeamId::GREEN).map(|team| team.team_type),
        Some(TeamKind::Player),
        "packet 30's own node is the player team"
    );
    assert_eq!(
        state.team(TeamId::RED).map(|team| team.team_type),
        Some(TeamKind::Remote),
        "the host's node is a remote team"
    );
    // `GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`
    // (`game_manager.cpp:458`): a Turn Based round opens on the RED host, not on
    // the local player of a concurrent round. The round entry runs after
    // `install_world`, which replaces the universe.
    assert_eq!(
        state.active_turn_team(),
        TeamId::RED,
        "the round's first playing team is the active turn team"
    );
    assert!(
        !max_app::panels::end_turn_turn_passed(state),
        "the local turn is not passed"
    );
    // Turn 1 of the round has every team's `finished_turn` false. The button
    // reports the first playing team of the round — the RED host — so the GREEN
    // guest sees the host's pressed button with the RED caption, not its own
    // released one. This observer gate must work from the very first turn.
    assert_eq!(
        max_app::panels::end_turn_shown_team(state),
        TeamId::RED,
        "turn 1: the first playing team of the round is the host"
    );
    assert!(
        max_app::panels::end_turn_shown_pressed(state),
        "turn 1 on the guest: the button is pressed for the playing host"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_observers_button_shows_the_playing_peers_colour() {
    if original_data::original_data_missing() {
        return;
    }

    // Turn 1 of the sequential round: the host (RED) plays, the guest observes.
    let mut app = network_app();
    assert_eq!(app.player_team(), TeamId::GREEN);
    assert_eq!(
        app.state_ref().active_turn_team(),
        TeamId::RED,
        "the round opens on the host"
    );

    let palette = UiPalette::from_assets(app.assets().expect("assets")).expect("FRAMEPIC palette");
    let usual = palette.rgba(END_TURN_TEXT);
    let red = palette.rgba(1);
    let green = palette.rgba(2);

    let (frame, _) = app.render_frame_with_stats();
    save_frame(&frame, "end-turn-observing-the-host");

    // `R_ENDT_D` — the RED down image — under the RED caption
    // (`CopyDown(R_ENDT_D + ActiveTurnTeam)`, `game_manager.cpp:3977-3983`;
    // `FontColor(team + 1, ...)`, `:7860-7883`).
    assert!(
        count_color(&frame, END_TURN_RECT, red) > 0,
        "the pressed caption takes the playing (RED) team's colour"
    );
    assert_eq!(
        count_color(&frame, END_TURN_RECT, usual),
        0,
        "the released light caption is not drawn"
    );
    assert_eq!(
        count_color(&frame, END_TURN_RECT, green),
        0,
        "the local (GREEN) team's colour is not drawn while the peer plays"
    );

    // The host closes its turn (packet 06) and the sequential round starts the
    // local GREEN team: the button is released with the yellowish raised label
    // again (`GameManager_TeamTurnTurnBased`, `game_manager.cpp:451-498`).
    app.universe_mut()
        .apply_now(command_finished_turn(TeamId::RED));
    app.universe_mut()
        .start_next_team()
        .expect("the local team follows the host");
    assert_eq!(
        max_app::panels::end_turn_shown_team(app.state_ref()),
        TeamId::GREEN,
        "the host has passed: the local team is the acting one"
    );
    assert!(
        !max_app::panels::end_turn_shown_pressed(app.state_ref()),
        "my own open turn releases the button"
    );

    let (after, _) = app.render_frame_with_stats();
    save_frame(&after, "end-turn-my-turn");

    assert_eq!(
        count_color(&after, END_TURN_RECT, green),
        0,
        "my turn: the released caption is not team-coloured"
    );
    assert!(
        count_color(&after, END_TURN_RECT, usual) > 0,
        "my turn: the yellowish raised label is back"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn end_turn_is_pressed_with_the_active_team_colour_after_the_turn_is_passed() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = network_app();
    assert_eq!(app.player_team(), TeamId::GREEN);
    assert!(
        app.chrome_active(),
        "640x480 + FRAMEPIC: the 1:1 panel is drawn"
    );
    // `GameManager_TeamTurnTurnBased` starts the round on RED
    // (`game_manager.cpp:458`): the local GREEN team is not the active one while
    // the host opens the round.
    assert_eq!(
        app.state_ref().active_turn_team(),
        TeamId::RED,
        "the round opens on the RED host"
    );

    let palette = UiPalette::from_assets(app.assets().expect("assets")).expect("FRAMEPIC palette");
    let usual = palette.rgba(END_TURN_TEXT);
    let red = palette.rgba(1);
    let green = palette.rgba(2);

    // --- Turn 1: the host (RED) is the first playing team of the round --------
    let (first, _) = app.render_frame_with_stats();
    save_frame(&first, "end-turn-first-turn-observer");

    assert!(
        count_color(&first, END_TURN_RECT, red) > 0,
        "turn 1: the pressed caption is the first playing (RED) team's colour"
    );
    assert_eq!(
        count_color(&first, END_TURN_RECT, usual),
        0,
        "turn 1: the released light caption is not drawn"
    );
    assert_eq!(
        count_color(&first, END_TURN_RECT, green),
        0,
        "turn 1: the local (GREEN) colour is not drawn while the host acts"
    );

    // --- The host closes its turn: the local turn is now the shown one --------
    app.universe_mut()
        .apply_now(command_finished_turn(TeamId::RED));
    // The team-turn machine advances to the local GREEN team of the same round
    // (`GameManager_TeamTurnTurnBased`): from this point the local player commands
    // its units and may close the turn.
    app.universe_mut()
        .start_next_team()
        .expect("the local team follows the host");
    assert_eq!(
        app.state_ref().active_turn_team(),
        TeamId::GREEN,
        "the host has passed: the local team is the acting one"
    );
    assert_eq!(
        max_app::panels::end_turn_shown_team(app.state_ref()),
        TeamId::GREEN,
        "the host has passed: the local team is the acting one"
    );

    let (mine, _) = app.render_frame_with_stats();
    save_frame(&mine, "end-turn-my-turn");

    // Oracle: the released `ENDTRN_U` carries the baked raised yellowish label
    // (`FontColor(0xA0, 0xA2, 0xE6)`); the team colour lives in the pressed down
    // image only (`R_ENDT_D + ActiveTurnTeam`, `game_manager.cpp:7860-7883`).
    let released = max_app::panels::caption_pixels(
        &mine,
        &palette,
        PanelButton::EndTurn,
        (END_TURN_TEXT, END_TURN_OUTLINE, SHADOW),
        TEAM_TEXT_SHADOW,
    )
    .expect("the End Turn button has a caption");
    assert!(released.base > 0, "my turn: the released glyph is drawn");
    assert!(
        released.outline > 0,
        "my turn: the released glyph keeps its raised relief"
    );
    assert!(
        released.shadow > 0,
        "my turn: the released glyph keeps its shadow"
    );
    assert_eq!(
        released.wrong_shadow, 0,
        "my turn: the released glyph shadow is not the team shadow"
    );
    assert_eq!(
        released.other, 0,
        "my turn: every glyph pixel uses the released palette indices"
    );
    assert_eq!(
        count_color(&mine, END_TURN_RECT, green),
        0,
        "my turn: the released caption is not team-coloured"
    );

    // --- Pass the turn: the click sets the lockstep request, the loop applies 06
    //
    // `session_end_turn` (`ui/session_world.rs:650`) sets the HUD request for a
    // lockstep session; `run_game_loop` applies packet 06 immediately
    // (`net/game_loop.rs:150-157`) and then waits at the 52 barrier, painting
    // frames through `FrameSink::wait_frame`.
    let (x, y) = (
        END_TURN_RECT.ulx + END_TURN_RECT.width / 2,
        END_TURN_RECT.uly + END_TURN_RECT.height / 2,
    );
    max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseClick(x, y));
    let transition =
        max_app::ui::handle_session_input(&mut app, max_app::ui::InputEvent::MouseRelease(x, y));
    assert_eq!(transition, max_app::ui::Transition::None);
    assert!(
        app.hud_mut().take_end_turn_request(),
        "the End Turn release requests the turn close of the lockstep session"
    );

    app.universe_mut()
        .apply_now(command_finished_turn(TeamId::GREEN));
    assert!(
        app.state_ref()
            .team(TeamId::GREEN)
            .expect("GREEN")
            .finished_turn
    );
    assert_eq!(
        app.state_ref().game_state(),
        GameStateType::EndTurn,
        "packet 06 enters the end-turn phase in TurnBased (`remote.cpp:1949`)"
    );

    // Every team passed: the local team the `06` left stays shown and its colour
    // (`G_ENDT_D` + the GREEN caption, `CopyDown(R_ENDT_D + ActiveTurnTeam)`).
    let (both_passed, _) = app.render_frame_with_stats();
    save_frame(&both_passed, "end-turn-both-passed");

    assert_eq!(
        max_app::panels::end_turn_shown_team(app.state_ref()),
        TeamId::GREEN,
        "every team passed: the local team stays shown"
    );
    assert!(
        count_color(&both_passed, END_TURN_RECT, green) > 0,
        "every team passed: the pressed caption is the GREEN team colour (index 2)"
    );
    assert_eq!(
        count_color(&both_passed, END_TURN_RECT, red),
        0,
        "every team passed: the peer's colour is not drawn"
    );
    assert_eq!(
        count_color(&both_passed, END_TURN_RECT, usual),
        0,
        "every team passed: the usual light caption is not drawn"
    );
    assert!(
        changed_pixels(&mine, &both_passed, END_TURN_RECT) > 100,
        "the down image switches from `ENDTRN_U` to `G_ENDT_D`"
    );

    // --- The next round: the round clears `finished_turn` ----------------------
    //
    // `GameState::finish_turn` resets the flag for every team (`game/turn.rs:432-434`)
    // and the network loop re-enters the round with `begin_round` +
    // `start_next_team` (`net/game_loop.rs`), which starts RED again
    // (`GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`,
    // `game_manager.cpp:458`). The 45 barrier and the next 53/06 round are the
    // peer wait this test skips.
    for team in [TeamId::GREEN, TeamId::RED] {
        app.universe_mut()
            .team_mut(team)
            .expect("playing team")
            .finished_turn = false;
    }
    app.universe_mut().set_game_state(GameStateType::InGame);
    app.universe_mut().begin_round();
    app.universe_mut()
        .start_next_team()
        .expect("RED opens the next round");

    let (back, _) = app.render_frame_with_stats();
    save_frame(&back, "end-turn-returned");

    assert_eq!(
        max_app::panels::end_turn_shown_team(app.state_ref()),
        TeamId::RED,
        "the next round starts with the first playing team again"
    );
    assert!(
        count_color(&back, END_TURN_RECT, red) > 0,
        "the next round: the guest observes the RED host's open turn"
    );
    assert_eq!(
        count_color(&back, END_TURN_RECT, green),
        0,
        "the next round: the local colour is not drawn while the host acts"
    );
}
