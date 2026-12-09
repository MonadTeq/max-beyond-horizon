//! Host entry points: lobby run, game run and event dispatch.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// Binds the H1 ENet server, runs the server lobby until packet `34`, then
/// plays the host's own team through the generic lockstep driver (H3).
///
/// The host is a full player of its session: after the lobby it builds the same
/// `App<NetworkDispatcher>` a guest does ([`run_host_game`]) and drives it over
/// [`HostHandle`]. Every packet the driver produces is broadcast to the verified
/// guests; every guest packet the transport delivers has already been relayed to
/// the other guests (H1 copy-forward) and is submitted to the host's own
/// simulation.
pub async fn run_host(config: &AppConfig, options: &HostRunOptions) -> Result<HostRunReport> {
    max_net::validate_host_timeout(options.host_timeout)
        .context("host: host_timeout должен быть в диапазоне 5..=300 с")?;
    if options.heartbeat.is_zero() {
        bail!("host: период heartbeat должен быть больше нуля");
    }

    let hashes = handshake_data_hashes(config).context("host: data_hash для TP 00")?;
    let data_hash = *hashes
        .first()
        .context("host: нет ни одного варианта data_hash")?;

    let host_config = HostConfig {
        bind_ip: options.bind_ip,
        port: options.port,
        game_version: DEFAULT_GAME_VERSION,
        data_hash,
        max_peers: DEFAULT_MAX_PEERS,
        // H4 numbers every heartbeat itself (session_tick), so the ENet
        // transport must not repeat a stale frame.
        heartbeat: Duration::ZERO,
        host_timeout: options.host_timeout,
    };
    let mut host = HostHandle::bind(host_config).with_context(|| {
        format!(
            "host: не удалось занять UDP {}:{}",
            options.bind_ip, options.port
        )
    })?;

    tracing::info!(
        "host: ENet-сервер слушает {}:{} (min_players={}, policy={})",
        options.bind_ip,
        options.port,
        options.min_players,
        options.policy
    );

    let lobby_config = HostLobbyConfig {
        host_name: options.host_name.clone(),
        host_team: options.host_team,
        min_players: options.min_players,
        policy: options.policy,
        settings: options.session.lobby_settings(),
    };

    let result = run_host_lobby(&mut host, &lobby_config, options.lobby_timeout).await;
    let report = match result {
        Ok(report) => report,
        Err(error) => {
            host.shutdown().await;
            return Err(error);
        }
    };

    tracing::info!("{}", report.lobby.summary());

    // H3/H4: the host is a player too — the same world, the same barrier FSM,
    // the same packets as a guest; the transport is the H4 authority wrapper
    // (heartbeat 55, quorum gate, `TeamEliminated`).
    let game = run_host_game(host, config, &report.lobby, options).await?;

    Ok(HostRunReport {
        lobby: report.lobby,
        bind_ip: options.bind_ip,
        port: options.port,
        policy: options.policy,
        status: report.status,
        game,
    })
}

/// Plays the host's own team through the generic lockstep driver (H3/H4).
///
/// The world is initialized from the same [`LobbyInfo`] the guests receive in
/// packet 30 ([`App::initialize_game`]), so the host's simulation starts from
/// the identical seed/map/team set. The host's team is the slot it holds in
/// `team_nodes`; every other occupied slot is a `Remote` team the barrier FSM
/// waits for.
pub(crate) async fn run_host_game(
    host: HostHandle,
    config: &AppConfig,
    lobby: &LobbyInfo,
    options: &HostRunOptions,
) -> Result<HostGameReport> {
    run_host_game_with_sink(host, config, lobby, options, None).await
}

/// [`run_host_game`] with a presentation sink: the UI host lobby enters the match
/// through this entry point, the headless `--host` run passes `None`.
pub async fn run_host_game_with_sink(
    host: HostHandle,
    config: &AppConfig,
    lobby: &LobbyInfo,
    options: &HostRunOptions,
    mut sink: Option<&mut dyn FrameSink>,
) -> Result<HostGameReport> {
    let local_team = local_team_of(lobby, options.host_team);
    let play_mode = lobby
        .settings
        .as_ref()
        .map(play_mode_from_settings)
        .unwrap_or(PlayMode::TurnBased);

    let mut game = App::<NetworkDispatcher>::new_network(config.clone(), local_team, play_mode);
    // Debug observation (`--no-fow`): the host match is a separate App from the
    // menu, so the presentation flag travels with the host options.
    game.set_no_fow(options.no_fow);

    let network = NetworkOptions {
        max_turns: options.max_turns,
        // F2: the host is a player too; the UI session passes "until End Turn".
        turn_wait: options.turn_wait,
        host_timeout: options.host_timeout,
        // H5: `--host` writes `desync-turn<turn>.txt` next to the process.
        audit_dir: Some(std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))),
        ..NetworkOptions::default()
    };

    let roster =
        crate::net::p2p::P2pRoster::new(lobby.player_node, lobby.host_node, lobby.team_nodes);
    let mut io = crate::net::p2p::P2pTransport::host(
        host,
        roster,
        local_team,
        options.policy,
        options.host_timeout,
        options.heartbeat,
    );

    let peers = lobby
        .team_nodes
        .iter()
        .filter(|&&node| node > 4)
        .count()
        .saturating_sub(1);
    tracing::info!(
        "host: игровой цикл за команду {} (turns={}, пиров={}, host_timeout={:?}, policy={:?})",
        local_team.0,
        options.max_turns,
        peers,
        options.host_timeout,
        options.policy
    );

    // The start phases (mobilization + landing site, packet 12) run before the
    // world is generated; the same entry point a guest uses.
    let stats =
        crate::net::run_client_session(&mut game, &mut io, lobby, config, &network, &mut sink)
            .await?;
    io.shutdown().await;
    let digest = game.digest();

    Ok(HostGameReport {
        local_team,
        ticks: game.ticks(),
        commands_applied: game.applied_commands(),
        turns_finished: stats.turns_finished,
        barrier_timeouts: stats.barrier_timeouts,
        desyncs: stats.desyncs,
        host_timeouts: stats.host_timeouts,
        migrations: stats.migrations,
        eliminations: stats.eliminations,
        sent: stats.sent,
        received: stats.received,
        audits: stats.audits,
        digest,
        shared: SharedDigest::capture(digest),
    })
}

/// Pumps H1 host events through [`HostLobby`] until `34` is broadcast.
pub async fn run_host_lobby(
    host: &mut HostHandle,
    config: &HostLobbyConfig,
    timeout: Duration,
) -> Result<HostLobbyReport> {
    let mut lobby = HostLobby::new(config.clone());
    let deadline = tokio::time::Instant::now() + timeout;

    while !lobby.is_complete() {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            let status = lobby.status();
            bail!(
                "лобби хоста не завершилось за {timeout:?}: пиров={}, игроков={}, \
                 готовы={}, 32={}, ожидающих 05={}",
                status.peers,
                status.remote_players,
                status.ready_players,
                status.setup_sent,
                status.pending_acks
            );
        }

        let wait = remaining.min(HOST_LOBBY_EVENT_WAIT);
        let event = match host.next_event_timeout(wait).await {
            Ok(Some(event)) => event,
            Ok(None) => bail!("ENet-сессия хоста закрылась во время лобби"),
            Err(HostError::Timeout { .. }) => continue,
            Err(error) => return Err(error).context("host-lobby: ожидание события хоста"),
        };

        for action in dispatch_host_event(&mut lobby, &event) {
            let recipient = match action.target {
                LobbyTarget::Source => Recipient::Peer(event.peer),
                LobbyTarget::Broadcast => Recipient::Broadcast,
            };
            host.send(recipient, Packet::Lobby(action.packet))
                .await
                .context("host-lobby: отправка пакета")?;
        }
    }

    let status = lobby.status();
    tracing::info!("host-lobby: 34 отправлен, держим сессию {HOST_START_LINGER:?} для доставки");
    tokio::time::sleep(HOST_START_LINGER).await;

    Ok(HostLobbyReport {
        lobby: lobby.lobby_info(),
        status,
    })
}

/// Feeds one H1 event into the state machine and returns the reaction packets.
pub(crate) fn dispatch_host_event(lobby: &mut HostLobby, event: &HostEvent) -> Vec<LobbyOutgoing> {
    match &event.kind {
        HostEventKind::Connected => {
            tracing::debug!("host-lobby: ENet-соединение {} (ждём TP 00)", event.peer);
            Vec::new()
        }
        HostEventKind::Verified => {
            lobby.on_verified(event.peer.value());
            Vec::new()
        }
        HostEventKind::Packet(packet) => lobby.on_packet(event.peer.value(), packet),
        HostEventKind::Disconnected => lobby.on_disconnect(event.peer.value()),
    }
}
