//! The network lobby: info, commands, team slots and the lobby loop.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

/// In-game lobby (§8.2): returns node identifiers and settings.
///
/// Stage C §4.3 (A4): the lobby is **local** setup data, not a network dispatcher
/// path. Packets `12` are collected per team here and read by
/// [`App::initialize_game`] directly; `13` is ignored (the world seed comes from
/// packet 30).
#[derive(Debug, Clone, Default)]
pub struct LobbyInfo {
    /// `TP 00` passed.
    pub handshake: bool,
    /// The id assigned to this client (`LobbyWelcome::player_node`, packet 30).
    pub player_node: u16,
    /// `Welcome.host_node` — the host's node id.
    pub host_node: u16,
    /// `Welcome.team_nodes` — which nodes took the team slots.
    pub team_nodes: [u16; 4],
    /// `Welcome.team_names` — the names the host advertises for the jars
    /// (`NetworkMenu::team_names`, drawn above the four team jars).
    pub team_names: [WireName; 4],
    /// Session settings (`LobbyGameSettings` of packet 30).
    pub settings: Option<LobbyGameSettings>,
    /// Packet `12` (`MissionSupply`) per team slot — the landing point and supply
    /// record the generated world reads (`game-universe-stage-c.md` §4.3).
    pub mission_supplies: [Option<Packet12MissionSupply>; TEAM_SLOTS],
}

impl LobbyInfo {
    /// One-line identity of the completed lobby.
    ///
    /// The host's roster and the guest's `Welcome` must produce the same line
    /// (`host_node`/`team_nodes`/settings incl. `rng_seed`): this is the
    /// `PLAN-host-mode.md` §5 H2 gate check, so both sides log it verbatim.
    pub fn summary(&self) -> String {
        let settings = self.settings.as_ref();
        format!(
            "lobby-identity: host_node={} team_nodes={:?} rng_seed={} settings={:?}",
            self.host_node,
            self.team_nodes,
            settings.map_or(0, |settings| settings.rng_seed),
            settings
        )
    }
}

/// Collects the setup data a lobby command carries (stage C §4.3, A4).
///
/// The lobby is a configuration boundary, not a lockstep match: `12` is stored for
/// [`App::initialize_game`], `13` is ignored because the world generation takes the
/// seed from packet 30 (`LobbyGameSettings::rng_seed`) — the same reason a mid-match
/// `13` is dropped (`NetworkDispatcher::route`). Nothing is submitted: there is no
/// `NetworkDispatcher` before the world exists (A4).
pub(crate) fn note_lobby_command(info: &mut LobbyInfo, command: Command) {
    match command {
        Command::MissionSupply(supply) => {
            let index = supply.team.0 as usize;
            if let Some(slot) = info.mission_supplies.get_mut(index) {
                *slot = Some(supply);
            }
        }
        Command::Seed(_) => {
            tracing::debug!("лобби: 13 seed игнорируется — сид мира приходит из пакета 30");
        }
        other => tracing::debug!("лобби: команда {other:?} (настройки берутся из 30)"),
    }
}

/// Team slot this client takes in the lobby (`NetworkMenu::NetSync`/`EventSetJar`).
///
/// The requested slot wins unless another node already holds it; then the first
/// free slot is taken, exactly as the C++ menu does when the preferred jar is
/// occupied. A slot is free when its node id is `0` or is our own node.
pub(crate) fn choose_team_slot(requested: u8, player_node: u16, team_nodes: &[u16; 4]) -> u8 {
    let requested = requested.min(3) as usize;
    let free = |slot: usize| team_nodes[slot] == 0 || team_nodes[slot] == player_node;

    if free(requested) {
        return requested as u8;
    }

    (0..team_nodes.len())
        .find(|&slot| free(slot))
        .map(|slot| slot as u8)
        .unwrap_or(requested as u8)
}

/// Runs the lobby `28 → 44 → 29 → 30 → 36 → 35 → 32 → 05 → 34`.
///
/// While the lobby is not finished, incoming game commands (e.g. 12 mission
/// supplies, which the server sends right after the start) are collected into
/// [`LobbyInfo`] in receive order; `13` seed is ignored (§4.3, A4).
///
/// A windowed session keeps drawing the Multiplayer Setup Menu with a "waiting for
/// the host" status while `Ready` blocks on packet 34: `sink` is the same frame
/// sink the match loop uses, so the window never freezes on the host's Start.
pub(crate) async fn run_lobby(
    handle: &mut SessionHandle,
    session_config: &SessionConfig,
    config: &AppConfig,
    options: &NetworkOptions,
    sink: &mut Option<&mut dyn FrameSink>,
) -> Result<LobbyInfo> {
    let deadline = Instant::now() + options.lobby_timeout;
    let mut info = LobbyInfo::default();
    let mut status = String::new();
    // The windowed session passes the name of the Multiplayer Setup Menu field;
    // a headless run keeps `AppConfig::player_name` (packets 35/36).
    let player_name = options
        .player_name
        .clone()
        .unwrap_or_else(|| config.player_name.clone());

    handle
        .send(Packet::Lobby(LobbyPacket::EnterLobby { node: 0 }))
        .await
        .context("отправка пакета 28")?;

    loop {
        if Instant::now() >= deadline {
            // Not a silent stderr-only timeout: the last window/frame carries the
            // reason and the menu status keeps it after the session returns (F5).
            let message = format!(
                "Lobby timed out after {}s - host did not start",
                options.lobby_timeout.as_secs()
            );
            report_lobby_status(sink, &message)?;
            bail!("{message}");
        }

        let event = match handle.next_event_timeout(Duration::from_millis(100)).await {
            Ok(event) => event,
            Err(SessionError::Timeout { .. }) => {
                // The guest sees the deadline: the party screen stays visible
                // with the phase and the remaining seconds (F4/F5).
                report_lobby_wait(sink, &status, deadline)?;
                continue;
            }
            Err(error) => return Err(error).context("ожидание события лобби"),
        };

        match event {
            None => bail!("сессия закрылась в лобби"),
            Some(SessionEvent::HandshakeOk) => {
                info.handshake = true;
            }
            Some(SessionEvent::Packet(Packet::Lobby(lobby))) => match lobby {
                LobbyPacket::HostAnnounce {
                    player_node,
                    game_version,
                    ..
                } => {
                    info.host_node = player_node;
                    status = "Lobby: host found, registering (packet 29)".to_string();
                    report_lobby_status(sink, &status)?;
                    tracing::info!(
                        "лобби: 44 host_node={player_node} game_version=0x{game_version:08X}"
                    );
                    handle
                        .send(Packet::Lobby(LobbyPacket::Register {
                            host_node: player_node,
                        }))
                        .await
                        .context("отправка пакета 29")?;
                }
                LobbyPacket::Welcome(welcome) => {
                    info.player_node = welcome.player_node;
                    info.host_node = welcome.host_node;
                    info.team_nodes = welcome.team_nodes;
                    info.team_names = welcome.team_names;
                    info.settings = Some(welcome.settings.clone());

                    let requested_slot = config.team_slot.min(3);
                    let team_slot =
                        choose_team_slot(requested_slot, info.player_node, &info.team_nodes);
                    if team_slot != requested_slot {
                        tracing::info!(
                            "лобби: слот {requested_slot} занят — беру свободный {team_slot} \
                             (NetworkMenu::NetSync)"
                        );
                    }
                    // `NetworkMenu::SetClans`/`NetSync` send the plain player name as the
                    // team name (`networkmenu.cpp:1267`): the jar of every client shows
                    // the same name the player entered in the lobby, without a slot
                    // suffix, so the host and the guest rosters agree.
                    let team_name = player_name.clone();
                    // The own slot is known locally: `Welcome` arrives before our 35.
                    if info.player_node > 4 {
                        info.team_nodes[team_slot as usize] = info.player_node;
                    }

                    handle
                        .send(Packet::Lobby(LobbyPacket::PlayerName {
                            player_node: info.player_node,
                            player_name: player_name.clone(),
                        }))
                        .await
                        .context("отправка пакета 36")?;
                    handle
                        .send(Packet::Lobby(LobbyPacket::TeamSelect {
                            host_node: info.host_node,
                            player_node: info.player_node,
                            team_slot,
                            ready: true,
                            team_name,
                        }))
                        .await
                        .context("отправка пакета 35")?;

                    status = format!(
                        "Lobby: joined {} (READY) - waiting for host",
                        welcome.settings.world_name
                    );
                    report_lobby_status(sink, &status)?;

                    tracing::info!(
                        "лобби: 30 player_node={} host_node={} world={} seed={} team_nodes={:?} → 36/35 (слот {team_slot}, READY)",
                        info.player_node,
                        info.host_node,
                        welcome.settings.world_name,
                        welcome.settings.rng_seed,
                        info.team_nodes
                    );
                }
                LobbyPacket::TeamSelect {
                    player_node,
                    team_slot,
                    ..
                } => {
                    // If the server relays foreign 35s — we update the slot map.
                    let slot = team_slot as usize;
                    if slot < info.team_nodes.len() {
                        info.team_nodes[slot] = player_node;
                        tracing::info!("лобби: 35 слот {slot} → node {player_node}");
                    }
                }
                LobbyPacket::HostSettings {
                    player_node,
                    settings,
                } => {
                    // `Remote_ReceiveNetPacket_37` (`remote.cpp:3305-3315`): the
                    // host's party block replaces the packet-30 one before `34`.
                    if info.host_node == 0 || player_node == info.host_node {
                        info.settings = Some(settings.clone());
                        status = format!(
                            "Lobby: the host updated the party ({})",
                            settings.world_name
                        );
                        report_lobby_status(sink, &status)?;
                        tracing::info!(
                            "lobby: 37 settings from host node {player_node} (world={}, timer={})",
                            settings.world_name,
                            settings.ini_timer
                        );
                    }
                }
                LobbyPacket::Setup { host_node } => {
                    info.host_node = host_node;
                    handle
                        .send(Packet::Lobby(LobbyPacket::SetupAck { host_node }))
                        .await
                        .context("отправка пакета 05")?;
                    tracing::info!("лобби: 32 setup → 05 ack");
                }
                LobbyPacket::Start { host_node } => {
                    info.host_node = host_node;
                    tracing::info!("лобби: 34 start (host_node={host_node})");
                    return Ok(info);
                }
                other => tracing::debug!("лобби: пакет {other:?}"),
            },
            Some(SessionEvent::Packet(Packet::Command(command))) => {
                // Stage C §4.3 (A4): the lobby only collects the setup data the
                // world generator needs; no command is submitted before the world
                // exists and no `NetworkDispatcher` is involved.
                note_lobby_command(&mut info, command);
            }
            Some(SessionEvent::Packet(packet)) => {
                tracing::debug!("лобби: пакет {packet:?}");
            }
            Some(SessionEvent::HandshakeRejected {
                reason,
                reason_text,
            }) => bail!("хендшейк отклонён: {:?} ({reason_text})", reason),
            Some(SessionEvent::Disconnected) => {
                tracing::warn!("reconnect: сервер разорвал ENet-сессию в лобби");
                match reconnect_session(handle, session_config, options.reconnect).await {
                    ReconnectOutcome::Restored { attempts, .. } => bail!(
                        "reconnect: транспорт восстановлен (ENet+TP00, попыток {attempts}), \
                         но повторный вход в лобби невозможен: сервер уже не в Remote_GameState=1 \
                         (docs/protocol.md §9)"
                    ),
                    ReconnectOutcome::Exhausted { attempts } => bail!(
                        "reconnect: не удалось переподключиться за {attempts} попыт(ок) в лобби"
                    ),
                    ReconnectOutcome::Disabled => {
                        bail!("сервер отключил клиента в лобби (reconnect выключен)")
                    }
                }
            }
            Some(SessionEvent::Error(error)) => {
                return Err(error).context("ошибка сессии в лобби");
            }
            Some(SessionEvent::Malformed { error }) => {
                tracing::warn!("лобби: битый пакет: {error}");
            }
            Some(SessionEvent::BarrierDue { .. }) | Some(SessionEvent::BarrierTimeout { .. }) => {}
        }
    }
}

/// Draws the lobby wait frame with the remaining time of `deadline`.
///
/// The status line is the current lobby phase (`status`) followed by the
/// countdown, so a guest waiting for the host sees that the wait is finite (F5).
fn report_lobby_wait(
    sink: &mut Option<&mut dyn FrameSink>,
    status: &str,
    deadline: Instant,
) -> Result<()> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let seconds = remaining.as_secs();
    let text = if status.is_empty() {
        format!("Lobby: waiting for the host ({seconds}s)")
    } else {
        format!("{status} ({seconds}s)")
    };

    report_lobby_status(sink, &text)
}

/// Draws the lobby status frame over the window sink (no-op for a headless run).
fn report_lobby_status(sink: &mut Option<&mut dyn FrameSink>, status: &str) -> Result<()> {
    let Some(sink) = sink.as_deref_mut() else {
        return Ok(());
    };
    if status.is_empty() {
        return Ok(());
    }
    if !sink.join_status(status) {
        bail!("лобби: окно закрыто");
    }

    Ok(())
}
