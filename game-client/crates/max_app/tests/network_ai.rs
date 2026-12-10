//! Computer opponents in a network match.
//!
//! The owner scenario is a host party of one human and three computer jars on
//! The Cooler (`world 3`, `SNOW_4`). The lobby reserves the clientless nodes
//! `1..=4` for the computers (`CH_CMP_D`, `networkmenu.cpp:1150-1154`) and the
//! match maps them to `TeamKind::Computer`.
//!
//! A **Turn Based** network round is `GameManager_TeamTurnTurnBased`
//! (`game_manager.cpp:451-498`): the teams play one after another,
//! RED → GREEN → BLUE → GRAY, and each team's turn start is the only place its
//! `Ai_BeginTurn` runs (`GameManager_UpdateGui`, `:2478`). The tests drive the
//! **real** install path (`App::initialize_game`, the same entry the host and the
//! guest run after the lobby) and the round's team advance
//! (`GameUniverse::start_next_team`), so the fixture cannot drift from the loop:
//! the builtin AI of GREEN/BLUE/GRAY must be silent during the human RED turn and
//! act only inside its own turn.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::net::dispatcher::NetworkDispatcher;
use max_app::net::LobbyInfo;
use max_app::{App, AppConfig};
use max_core::enums::PlayMode;
use max_core::events::command_finished_turn;
use max_core::team::{TeamId, TeamKind};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// The host's lobby: RED (node 10) plus three computer jars (nodes 2, 3, 4) on
/// The Cooler — `team_nodes=[10, 2, 3, 4]`, the roster the host screen produces
/// with `HostLobby::toggle_computer`.
fn lobby() -> LobbyInfo {
    let mut settings = max_app::host::HostSessionSettings::default().lobby_settings();
    settings.ini_world_index = 3;
    settings.world_name = max_net::WireName::from("SNOW_4");
    settings.rng_seed = 0x0BAD_5EED;
    let mut names = [max_net::WireName::EMPTY; 4];
    names[0] = max_net::WireName::from("Host");
    names[1] = max_net::WireName::from("Computer");
    names[2] = max_net::WireName::from("Computer");
    names[3] = max_net::WireName::from("Computer");

    LobbyInfo {
        handshake: true,
        player_node: 10,
        host_node: 10,
        team_nodes: [10, 2, 3, 4],
        team_names: names,
        settings: Some(settings),
        ..LobbyInfo::default()
    }
}

fn network_app() -> App<NetworkDispatcher> {
    let config = AppConfig {
        max_res: repo_path("origins/max-original/MAX.RES"),
        color_pal: repo_path("origins/max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        ..Default::default()
    };
    let mut app = App::<NetworkDispatcher>::new_network(config, TeamId::RED, PlayMode::TurnBased);
    app.initialize_game(&lobby());

    app
}

/// Position signature of every computer unit, to prove the AI acted (or did not).
fn computer_signature(app: &App<NetworkDispatcher>) -> Vec<(u16, TeamKind, i16, i16)> {
    let state = app.state_ref();
    let mut signature = Vec::new();

    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if unit.team == TeamId::RED || unit.team == TeamId::ALIEN {
            continue;
        }
        signature.push((
            id.0,
            state
                .team(unit.team)
                .map(|team| team.team_type)
                .unwrap_or(TeamKind::None),
            unit.grid.x,
            unit.grid.y,
        ));
    }
    signature.sort_by_key(|entry| entry.0);

    signature
}

/// Ticks until `team` closes its turn; returns the number of ticks spent.
///
/// A computer turn may legitimately run longer than its >120-tick end-turn
/// counter: every unit action sets `tasks_pending` and resets the counter
/// (`aiplayer.cpp:2882-2885`), and the 24-turn four-AI observation measured
/// 388-1247 ticks per turn. 4000 ticks is the upper bound of one busy turn.
fn tick_until_turn_closed(app: &mut App<NetworkDispatcher>, team: TeamId) -> Option<u32> {
    for tick in 0..4000 {
        app.universe_mut().tick();

        if app
            .state_ref()
            .team(team)
            .is_some_and(|info| info.finished_turn)
        {
            return Some(tick + 1);
        }
    }

    None
}

/// Closes `team`'s turn the way the network loop does (packet 06 for a human team,
/// the in-core close for a computer team) and starts the next playing team.
fn advance_to_next_team(app: &mut App<NetworkDispatcher>, closing: TeamId) {
    if app
        .state_ref()
        .team(closing)
        .is_some_and(|info| info.team_type == TeamKind::Player)
    {
        app.universe_mut().apply_now(command_finished_turn(closing));
    }

    let next = app.universe_mut().start_next_team();
    assert!(next.is_some(), "the round has another playing team");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_host_and_three_computers_are_the_network_party() {
    if original_data::original_data_missing() {
        return;
    }

    let app = network_app();
    let state = app.state_ref();

    assert_eq!(app.player_team(), TeamId::RED);
    assert_eq!(
        state.team(TeamId::RED).map(|team| team.team_type),
        Some(TeamKind::Player)
    );
    for team in [TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
        assert_eq!(
            state.team(team).map(|team| team.team_type),
            Some(TeamKind::Computer),
            "the reserved node of {team:?} is a computer jar"
        );
        let units = state
            .unit_ids_in_order()
            .into_iter()
            .filter(|id| state.unit(*id).is_some_and(|unit| unit.team == team))
            .count();
        assert!(units > 0, "{team:?} must land its units");
    }
    // The round opens on its first playing team (RED), not on the local player of
    // the concurrent setup: the Turn Based law is a sequential team order.
    assert_eq!(
        state.active_turn_team(),
        TeamId::RED,
        "the round opens on the first playing team"
    );
    assert_eq!(state.play_mode(), PlayMode::TurnBased);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_computer_teams_do_not_act_during_the_humans_turn() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = network_app();
    assert_eq!(app.state_ref().active_turn_team(), TeamId::RED);
    let before = computer_signature(&app);

    // The whole human turn: the AI of GREEN/BLUE/GRAY must not begin or move.
    for _ in 0..600 {
        app.universe_mut().tick();
    }

    let state = app.state_ref();
    for team in [TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
        assert!(
            !state.team(team).expect("computer team").finished_turn,
            "{team:?} closed a turn that has not started"
        );
        assert_eq!(
            state.ai().players[team.0 as usize].end_turn_retry_counter,
            0,
            "{team:?}: AiPlayer::CheckEndTurn ran in the human's turn"
        );
    }
    assert_eq!(
        computer_signature(&app),
        before,
        "a computer unit moved during the human team's turn"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_busy_computer_turn_can_be_forced_closed() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = network_app();
    // RED closes; GREEN is the first computer team of the round.
    advance_to_next_team(&mut app, TeamId::RED);
    assert_eq!(app.state_ref().active_turn_team(), TeamId::GREEN);

    // A few frames of a real AI turn: the team is acting and has not closed yet.
    for _ in 0..30 {
        app.universe_mut().tick();
    }
    assert!(
        !app.state_ref()
            .team(TeamId::GREEN)
            .expect("GREEN")
            .finished_turn,
        "the AI turn is still open"
    );

    // A human team is never force-closed through the AI entry.
    assert!(!app.universe_mut().force_finish_ai_turn(TeamId::RED));
    // The forced close is the oracle's `RefreshOrders(force)` path: the flag is
    // set and the team sequence can advance.
    assert!(app.universe_mut().force_finish_ai_turn(TeamId::GREEN));
    assert!(
        app.state_ref()
            .team(TeamId::GREEN)
            .expect("GREEN")
            .finished_turn,
        "the forced close sets finished_turn"
    );
    assert!(
        !app.universe_mut().force_finish_ai_turn(TeamId::GREEN),
        "an already closed turn is a no-op"
    );

    app.universe_mut().start_next_team();
    assert_eq!(app.state_ref().active_turn_team(), TeamId::BLUE);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn every_computer_team_acts_and_closes_only_its_own_turn() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = network_app();
    let before = computer_signature(&app);
    assert!(
        before
            .iter()
            .all(|(_, kind, _, _)| *kind == TeamKind::Computer),
        "only the three computer teams are in the signature"
    );

    // RED (human) closes; the next team is GREEN, and only GREEN's AI starts.
    advance_to_next_team(&mut app, TeamId::RED);
    assert_eq!(app.state_ref().active_turn_team(), TeamId::GREEN);
    assert_eq!(
        app.state_ref().ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter,
        0,
        "the AI of the started team begins at its turn start"
    );

    // GREEN's own turn: its AI closes the turn in-core.
    let green_ticks = tick_until_turn_closed(&mut app, TeamId::GREEN)
        .expect("GREEN closes its own turn: the network round runs its builtin AI");
    assert!(green_ticks > 0);
    let state = app.state_ref();
    assert!(
        state.ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter > 0,
        "GREEN: AiPlayer::CheckEndTurn never ran"
    );
    assert!(
        state.ai().players[TeamId::BLUE.0 as usize].end_turn_retry_counter == 0,
        "BLUE's AI ran during GREEN's turn"
    );
    assert!(
        state.ai().players[TeamId::GRAY.0 as usize].end_turn_retry_counter == 0,
        "GRAY's AI ran during GREEN's turn"
    );
    let green_acted = computer_signature(&app) != before
        || state.ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter > 0;
    assert!(green_acted, "GREEN closed the turn but never began its AI");

    // BLUE and GRAY follow their own turns, one at a time.
    for team in [TeamId::BLUE, TeamId::GRAY] {
        let closing = app.state_ref().active_turn_team();
        advance_to_next_team(&mut app, closing);
        assert_eq!(app.state_ref().active_turn_team(), team);
        tick_until_turn_closed(&mut app, team)
            .unwrap_or_else(|| panic!("{team:?} did not close its own turn"));
        assert!(
            app.state_ref().ai().players[team.0 as usize].end_turn_retry_counter > 0,
            "{team:?}: AiPlayer::CheckEndTurn never ran"
        );
    }
}
