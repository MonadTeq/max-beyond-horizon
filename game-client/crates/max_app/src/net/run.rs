//! Running a network session: the entry point and settings helpers.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

/// Network run without a window: [`run_network_with_sink`] with `sink = None`.
pub async fn run_network(app: &mut App, options: &NetworkOptions) -> Result<NetworkReport> {
    run_network_with_sink(app, options, None).await
}

/// Full network mode: Horizon → ENet → lobby → game loop.
///
/// `sink` gets a frame after each turn (an SDL window in the binary). If
/// [`crate::session::SessionFrame::render`] returned `false`, the loop ends and the session closes
/// cleanly.
///
/// With [`NetworkOptions::endpoint`] the Horizon step is skipped (P2P host mode):
/// the guest connects directly to the host's ENet server, reuses [`run_lobby`]
/// and then plays the match through the same generic [`HostIo`] driver the host
/// uses (`PLAN-host-mode.md` §5 H3).
pub async fn run_network_with_sink(
    app: &mut App,
    options: &NetworkOptions,
    mut sink: Option<NetFrame<'_>>,
) -> Result<NetworkReport> {
    let config = app.config().clone();
    // The handshake counts PATCHES.RES at its own path: the server's `game_data` may
    // not contain the file, and then its hash part is empty. Assets are loaded
    // separately (`App::init_assets` → `assets::resolve_patches_res`), so
    // a nonexistent `--handshake-patches` does not leave the game without a map.
    //
    // Without an explicit `--handshake-patches` we try two variants (full → MAX.RES
    // only): this way Create game works against a server without PATCHES.RES without
    // a workaround flag.
    let hashes = handshake_data_hashes(&config)?;
    let (game_id, session_config, mut handle, data_hash, join_attempts) =
        if let Some(endpoint) = options.endpoint.as_ref() {
            let (session_config, handle, hash, attempts) =
                open_direct_session(&config, endpoint, options, &hashes, &mut sink).await?;
            (endpoint.to_string(), session_config, handle, hash, attempts)
        } else {
            let (joined, session_config, handle, hash, attempts) =
                open_network_session(&config, options, &hashes, &mut sink).await?;
            (joined.game_id, session_config, handle, hash, attempts)
        };

    // The lobby runs on the local application (`game-universe-stage-c.md` §4.2):
    // it only collects the setup data (A4), no command reaches a dispatcher.
    let lobby = run_lobby(&mut handle, &session_config, &config, options, &mut sink).await?;

    // Local team: the slot occupied by our node in `Welcome.team_nodes`
    // (usually `--team`), otherwise — the requested slot.
    let local_team = local_team_of(&lobby, config.team_slot);

    // Stage C §4.2: after the lobby the client is a **network** application; the
    // mode switch is creating `App<NetworkDispatcher>` (ADR §7.8, no enum, no
    // `Box<dyn Dispatcher>`). The user settings of the lobby application are
    // carried over (`--ui` may have read `settings.json`).
    let play_mode = lobby
        .settings
        .as_ref()
        .map(play_mode_from_settings)
        .unwrap_or(PlayMode::TurnBased);
    let mut game = App::<NetworkDispatcher>::new_network(config.clone(), local_team, play_mode);
    game.adopt_user_settings(app);

    // Host mode (H3): the guest keeps the lobby-identity line of the H2 gate in
    // its log; the match itself runs through the same generic driver as the host.
    if options.endpoint.is_some() {
        tracing::info!("{}", lobby.summary());
    }

    tracing::info!(
        "сессия готова: game={} local_team={} лобби={:?}",
        game_id,
        local_team.0,
        lobby.settings.as_ref().map(|settings| settings.world_name)
    );

    // H3/H4: the game loop is transport-agnostic (`I: HostIo`).
    //
    // A direct P2P guest (`--connect <host:port>`) runs the H4 transport with
    // host-failure detection, deterministic election, takeover and quorum; the
    // Horizon server path keeps the plain session with its reconnect policy.
    //
    // The **start phases** (mobilization + landing site, packet 12) run on the
    // same transport before the world is generated (`run_client_session`), so the
    // host and the guest cannot take different paths to the match.
    let stats = match options.endpoint.clone() {
        Some(endpoint) => {
            let roster = p2p::P2pRoster::new(lobby.player_node, lobby.host_node, lobby.team_nodes);
            let session_io = SessionIo::new(handle, session_config.clone(), options.reconnect);
            let mut io = p2p::P2pTransport::guest(
                session_io,
                session_config,
                endpoint,
                roster,
                local_team,
                crate::host::SessionPolicy::default(),
                options.host_timeout,
                options.reconnect,
            );
            let stats =
                run_client_session(&mut game, &mut io, &lobby, &config, options, &mut sink).await?;
            io.shutdown().await;
            stats
        }
        None => {
            let mut io = SessionIo::new(handle, session_config, options.reconnect);
            let stats =
                run_client_session(&mut game, &mut io, &lobby, &config, options, &mut sink).await?;
            io.shutdown().await;
            stats
        }
    };

    if stats.reconnect_pending_state {
        tracing::warn!(
            "reconnect: транспорт восстановлен, но партия не продолжена \
             (попытки исчерпаны/реконнект выключен)"
        );
    }

    let digest = game.digest();
    Ok(NetworkReport {
        game_id,
        handshake: lobby.handshake,
        lobby_complete: true,
        local_team,
        ticks: game.ticks(),
        commands_applied: game.applied_commands(),
        turns_finished: stats.turns_finished,
        barrier_timeouts: stats.barrier_timeouts,
        desyncs: stats.desyncs,
        reconnects: stats.reconnects,
        host_timeouts: stats.host_timeouts,
        migrations: stats.migrations,
        eliminations: stats.eliminations,
        reconnect_attempts: stats.reconnect_attempts,
        reconnect_pending_state: stats.reconnect_pending_state,
        data_hash: data_hash.to_hex(),
        join_attempts,
        sent: stats.sent,
        received: stats.received,
        audits: stats.audits,
        digest,
        shared: SharedDigest::capture(digest),
    })
}

/// `Remote_SetupPlayers` (`remote.cpp:705-729`): the team type by its node.
///
/// `team_nodes[team] > 4` — the slot is occupied by a client; own node → `Player`, foreign →
/// `Remote`. The clientless nodes `1..=4` are the computer jars (`CH_CMP_D`,
/// `networkmenu.cpp:1150-1154`): the host drives those teams with the builtin AI,
/// so every client simulates them as [`TeamKind::Computer`]. The oracle maps the
/// range to `TEAM_TYPE_NONE` (`remote.cpp:582-585`) because its lobby has no
/// computer-seat control; the port adds one on the host screen
/// ([`crate::host::HostLobby::toggle_computer`]). An unoccupied slot stays `None`.
pub(crate) fn team_kinds_from_nodes(
    player_node: u16,
    team_nodes: &[u16; 4],
) -> [TeamKind; PLAYER_TEAM_COUNT] {
    std::array::from_fn(|team| {
        let node = team_nodes.get(team).copied().unwrap_or(0);
        if node > 4 {
            if node == player_node {
                TeamKind::Player
            } else {
                TeamKind::Remote
            }
        } else if crate::host::is_computer_node(node) {
            TeamKind::Computer
        } else {
            TeamKind::None
        }
    })
}

/// Planet from the lobby settings: `ini_world_index`, otherwise the `.WRL` resource name.
pub(crate) fn planet_from_settings(settings: &LobbyGameSettings) -> Option<Planet> {
    if let Ok(index) = u8::try_from(settings.ini_world_index) {
        if let Ok(planet) = Planet::try_from(index) {
            return Some(planet);
        }
    }

    let name = settings.world_name.as_str();
    let name = name.trim();
    if name.is_empty() {
        return None;
    }

    WORLD_ASSETS
        .iter()
        .position(|candidate| candidate.eq_ignore_ascii_case(name))
        .and_then(|index| Planet::try_from(index as u8).ok())
}

/// `ini_play_mode` of the lobby settings (`PLAY_MODE_TURN_BASED`/`SIMULTANEOUS_MOVES`).
///
/// It decides whether the 00 barrier is needed every turn (`TurnBarrierFsm`).
pub(crate) fn play_mode_from_settings(settings: &LobbyGameSettings) -> PlayMode {
    PlayMode::try_from(u8::try_from(settings.ini_play_mode).unwrap_or(0))
        .unwrap_or(PlayMode::TurnBased)
}

/// Default starting cell of a team (until packet 12 with the exact position).
pub(crate) fn default_team_start(team: usize) -> Point {
    const STARTS: [(i16, i16); 4] = [(20, 20), (90, 20), (20, 90), (90, 90)];
    let (x, y) = STARTS[team % STARTS.len()];
    Point::new(x, y)
}

/// The local team of a lobby: the slot whose node is our own `player_node`
/// (`Remote_SetupPlayers`), otherwise the requested slot.
///
/// Shared by the guest ([`run_network_with_sink`]) and the host
/// ([`crate::host::run_host`]): both are ordinary players of the same match.
pub(crate) fn local_team_of(lobby: &LobbyInfo, requested_slot: u8) -> TeamId {
    lobby
        .team_nodes
        .iter()
        .position(|&node| node > 4 && node == lobby.player_node)
        .map(|slot| TeamId(slot as u8))
        .unwrap_or(TeamId(requested_slot.min(3)))
}
