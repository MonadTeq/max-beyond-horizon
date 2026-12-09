//! Computer opponents in a network match.
//!
//! The owner scenario is a host party of one human and three computer jars on
//! The Cooler (`world 3`, `SNOW_4`). The lobby reserves the clientless nodes
//! `1..=4` for the computers (`CH_CMP_D`, `networkmenu.cpp:1150-1154`) and the
//! match maps them to `TeamKind::Computer`; a lockstep round then runs
//! `GameManager_TeamTurnConcurrent`, which starts the builtin AI of every
//! computer team (`game_manager.cpp:500-528`) and lets it close its own turn.
//!
//! This test drives the **real** install path (`App::initialize_game`, the same
//! entry the host and the guest run after the lobby) and ticks the simulation
//! until the three computer teams finish turn 1: the builtin AI must be able to
//! act and close the round without a client of its own.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::net::dispatcher::NetworkDispatcher;
use max_app::net::LobbyInfo;
use max_app::{App, AppConfig};
use max_core::enums::PlayMode;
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

/// Position/order signature of every computer unit, to prove the AI acted.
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
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_three_computer_teams_act_and_close_their_network_turn() {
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

    // A computer turn may legitimately run longer than its >120-tick end-turn
    // counter: every unit action sets `tasks_pending` and resets the counter
    // (`aiplayer.cpp:2882-2885`), and the 24-turn four-AI observation measured
    // 388-1247 ticks per turn. 4000 ticks is the upper bound of one busy round.
    let mut acted = false;
    for _ in 0..4000 {
        app.universe_mut().tick();

        let state = app.state_ref();
        let finished = [TeamId::GREEN, TeamId::BLUE, TeamId::GRAY]
            .iter()
            .all(|team| state.team(*team).is_some_and(|team| team.finished_turn));
        if finished {
            acted = computer_signature(&app) != before
                || [TeamId::GREEN, TeamId::BLUE, TeamId::GRAY]
                    .iter()
                    .any(|team| state.ai().players[team.0 as usize].end_turn_retry_counter > 0);
            break;
        }
    }

    let state = app.state_ref();
    for team in [TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
        let info = state.team(team).expect("computer team");
        assert!(
            info.finished_turn,
            "{team:?} did not close its turn: the network round does not run its builtin AI"
        );
        assert!(
            state.ai().players[team.0 as usize].end_turn_retry_counter > 0,
            "{team:?}: AiPlayer::CheckEndTurn never ran"
        );
    }
    assert!(
        acted,
        "the computer teams closed the turn but changed no unit and never started their AI"
    );
}
