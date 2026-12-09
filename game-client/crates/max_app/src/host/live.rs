//! Live P2P host lobby of the Multiplayer Setup Menu (`NetworkMenu`, host mode).
//!
//! # Why a live object
//!
//! `--host` is a headless run: [`crate::host::run_host`] owns the ENet server, the
//! server lobby `28 → … → 34` and the host's own match, and it returns when the
//! match ends. The Multiplayer Setup Menu needs the same lobby **inside the menu**:
//! the host keeps editing the party screen, sees guests join the jars and presses
//! `Start` when `IsAllowedToStartGame` holds (`networkmenu.cpp:986-990`). This
//! module is that live object.
//!
//! # Threading
//!
//! The object owns a current-thread Tokio runtime and the [`HostHandle`] bound on
//! it: the ENet session task, the server lobby state machine and the packet-28
//! discovery beacon all run on that one runtime, pumped by the UI loop between
//! frames ([`LiveHostLobby::pump`]). Nothing runs on a background thread, so the
//! UI keeps its single-threaded SDL model and the host's `HostHandle` is handed to
//! the match loop on the same runtime ([`LiveHostGame::run`]).
//!
//! # Start gate
//!
//! The server lobby is created in **manual start** mode
//! ([`HostLobby::set_manual_start`]): the READY condition of packet 35 does not
//! broadcast `32` by itself, the host's `Start` does
//! ([`LiveHostLobby::begin_start`] → [`HostLobby::request_start`]), exactly like
//! `EventStart` → `Remote_SetupConnection` (`remote.cpp:996-1024`).
//!
//! # Discovery
//!
//! While the lobby is live, [`max_net::discovery`] answers packet-28 queries with
//! the packet-44 announce, so the join screen lists this host. The beacon status
//! (players, port, world, seed) is refreshed on every pump; a bind failure of the
//! discovery port is reported but does not stop the lobby (the ENet session still
//! works for a guest that knows the address).

#![forbid(unsafe_code)]

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use max_net::discovery::{DiscoveryServer, DiscoveryStatus};
use max_net::{
    HostConfig, HostHandle, LobbyGameSettings, Packet, Recipient, DEFAULT_GAME_VERSION,
    DEFAULT_MAX_PEERS,
};

use super::run::dispatch_host_event;
use super::{
    run_host_game_with_sink, HostGameReport, HostLobby, HostLobbyConfig, HostLobbyStatus,
    HostRunOptions, HostSessionSettings, LobbyTarget, SessionPolicy, DEFAULT_HOST_LOBBY_TIMEOUT,
    DEFAULT_MIN_PLAYERS,
};
use crate::net::{handshake_data_hashes, DirectEndpoint, FrameSink, LobbyInfo};
use crate::networkmenu::{
    slot_kind, LobbyAttachment, NetworkMenuForm, NetworkMenuMode, TeamSlot, TEAM_SLOTS,
};
use crate::AppConfig;

/// How long one UI pump yields to the host runtime.
///
/// The ENet accept loop services the socket every 10 ms on that runtime, so a
/// short real wait per frame both drains the socket and lets the interval fire.
pub const LIVE_HOST_PUMP_WAIT: Duration = Duration::from_millis(1);
/// Upper bound of events drained per pump (a frame must stay responsive).
const LIVE_HOST_MAX_EVENTS: usize = 16;
/// How long `Start` waits for the guests' `05` acknowledgements.
pub const LIVE_HOST_START_TIMEOUT: Duration = Duration::from_secs(15);

/// A bound P2P host lobby, driven by the UI loop.
///
/// The field order matters: the [`HostHandle`] (which aborts its ENet task on
/// drop) is dropped before the runtime it was spawned on.
pub struct LiveHostLobby {
    host: HostHandle,
    lobby: HostLobby,
    runtime: tokio::runtime::Runtime,
    discovery: Option<DiscoveryServer>,
    discovery_error: Option<String>,
    status: String,
    endpoint: DirectEndpoint,
    config: AppConfig,
    options: HostRunOptions,
}

impl LiveHostLobby {
    /// Binds the ENet host server and the discovery beacon, and creates the
    /// server lobby (manual start).
    ///
    /// `team` is the host's jar (`NetworkMenu::player_team`); `settings` is the
    /// party block the host screen shows (the packet-30 block). A fresh seed is the
    /// caller's job ([`crate::fresh_match_seed`]): the UI sets it when the lobby is
    /// created.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        config: &AppConfig,
        bind_ip: Ipv4Addr,
        port: u16,
        discovery_port: u16,
        name: &str,
        team: u8,
        settings: LobbyGameSettings,
        no_fow: bool,
    ) -> Result<Self> {
        let hashes = handshake_data_hashes(config).context("host: data_hash для TP 00")?;
        let data_hash = *hashes
            .first()
            .context("host: нет ни одного варианта data_hash")?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("host: tokio runtime")?;

        let host_config = HostConfig {
            bind_ip,
            port,
            game_version: DEFAULT_GAME_VERSION,
            data_hash,
            max_peers: DEFAULT_MAX_PEERS,
            // The match transport numbers its own heartbeats (H4).
            heartbeat: Duration::ZERO,
            host_timeout: max_net::DEFAULT_HOST_TIMEOUT,
        };
        let host = runtime
            .block_on(async { HostHandle::bind(host_config) })
            .with_context(|| format!("host: не удалось занять UDP {bind_ip}:{port}"))?;

        let lobby_config = HostLobbyConfig {
            host_name: name.to_string(),
            host_team: team,
            min_players: DEFAULT_MIN_PLAYERS,
            policy: SessionPolicy::Pause,
            settings: settings.clone(),
        };
        let mut lobby = HostLobby::new(lobby_config);
        lobby.set_manual_start(true);

        let (discovery, discovery_error) =
            match DiscoveryServer::bind(Ipv4Addr::UNSPECIFIED, discovery_port) {
                Ok(mut server) => {
                    server.set_status(&beacon_status(&lobby, port));
                    (Some(server), None)
                }
                Err(error) => (
                    None,
                    Some(format!(
                        "discovery UDP {discovery_port}: {error} (гости — по адресу)"
                    )),
                ),
            };

        let endpoint = DirectEndpoint {
            host: if bind_ip.is_unspecified() {
                Ipv4Addr::LOCALHOST.to_string()
            } else {
                bind_ip.to_string()
            },
            port,
        };
        let options = HostRunOptions {
            bind_ip,
            port,
            host_name: name.to_string(),
            host_team: team,
            min_players: DEFAULT_MIN_PLAYERS,
            policy: SessionPolicy::Pause,
            session: HostSessionSettings::default(),
            lobby_timeout: DEFAULT_HOST_LOBBY_TIMEOUT,
            // The UI match runs until the victory condition/disconnect, like a
            // menu-started match; `--turns` is a headless CLI option.
            max_turns: 0,
            // F2: a windowed host waits for End Turn, like its guests.
            turn_wait: crate::net::TURN_WAIT_UNTIL_END_TURN,
            host_timeout: max_net::DEFAULT_HOST_TIMEOUT,
            heartbeat: max_net::DEFAULT_HEARTBEAT_PERIOD,
            no_fow,
        };

        Ok(Self {
            host,
            lobby,
            runtime,
            discovery,
            discovery_error,
            status: format!("Hosting on {endpoint} (waiting for players)"),
            endpoint,
            config: config.clone(),
            options,
        })
    }

    /// Endpoint the guests connect to.
    pub const fn endpoint(&self) -> &DirectEndpoint {
        &self.endpoint
    }

    /// Server lobby counters (players/ready).
    pub fn lobby_status(&self) -> HostLobbyStatus {
        self.lobby.status()
    }

    /// The party block the live lobby advertises in packet 30.
    pub fn settings(&self) -> &LobbyGameSettings {
        self.lobby.settings()
    }

    /// `NetworkMenu::EventOptions` → `Remote_SendNetPacket_37`
    /// (`networkmenu.cpp:561-567`): the host applied the party settings, so the
    /// lobby stores the block and broadcasts it to the guests. A guest that has not
    /// registered yet simply does not receive it (the oracle multicasts to the
    /// lobby peers too).
    pub fn update_settings(&mut self, settings: LobbyGameSettings) -> Result<()> {
        let action = self.lobby.set_settings(settings);
        let sent = self.runtime.block_on(
            self.host
                .send(Recipient::Broadcast, Packet::Lobby(action.packet)),
        );

        self.publish_discovery();

        sent.context("host: settings broadcast (37)")
    }

    /// The last transport/start message for the screen status line.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// The discovery bind failure, if the beacon could not start.
    pub fn discovery_error(&self) -> Option<&str> {
        self.discovery_error.as_deref()
    }

    /// Drives the host runtime for one UI frame: services ENet, applies lobby
    /// packets, sends their reactions and refreshes the discovery answer.
    pub fn pump(&mut self) {
        // The ENet service task is a Tokio task on this runtime: yield to it
        // before draining the event channel, or its 10 ms accept/relay loop
        // never runs while the menu waits for a packet.
        self.runtime.block_on(async {
            tokio::time::sleep(LIVE_HOST_PUMP_WAIT).await;
        });

        for _ in 0..LIVE_HOST_MAX_EVENTS {
            let event = match self.host.try_next_event() {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(error) => {
                    self.status = format!("host: сессия закрыта ({error})");
                    break;
                }
            };
            let peer = event.peer;
            let actions = dispatch_host_event(&mut self.lobby, &event);
            let mut failed = false;

            for action in actions {
                let recipient = match action.target {
                    LobbyTarget::Source => Recipient::Peer(peer),
                    LobbyTarget::Broadcast => Recipient::Broadcast,
                };
                let sent = self
                    .runtime
                    .block_on(self.host.send(recipient, Packet::Lobby(action.packet)));

                if let Err(error) = sent {
                    self.status = format!("host: отправка: {error}");
                    failed = true;
                    break;
                }
            }
            if failed {
                break;
            }
        }

        self.publish_discovery();
    }

    /// Projects the live lobby onto the Multiplayer Setup Menu form.
    ///
    /// The party settings and the jars are the values the lobby advertises in
    /// packet 30, so the host sees exactly what a guest receives; the local name,
    /// clan and chat of the screen stay untouched.
    pub fn sync_form(&self, form: &mut NetworkMenuForm) {
        form.mode = NetworkMenuMode::Host;
        form.attachment = LobbyAttachment::Live;
        form.settings = self.lobby.settings().clone();
        form.min_players = self.lobby.min_players();
        form.player_team = Some(self.lobby.host_team());
        form.joined = true;

        let roster = self.lobby.roster();
        let ready = self.lobby.roster_ready();
        let host_node = self.lobby.host_node();

        for slot in 0..TEAM_SLOTS {
            let (node, name) = roster[slot];

            form.slots[slot] = TeamSlot {
                kind: slot_kind(node, host_node),
                name: name.as_str().into_owned(),
                clan: Some(form.clan),
                ready: ready[slot],
            };
        }
    }

    /// `EventStart` → `Remote_SetupConnection`: broadcasts `32`, pumps until every
    /// guest acknowledges with `05` and the lobby broadcasts `34`, then hands the
    /// bound server to the match.
    ///
    /// On failure the lobby is returned to the caller: a `Start` that a guest did
    /// not acknowledge must not tear the session down. The pair is boxed because
    /// the lobby owns the runtime and the ENet server.
    pub fn begin_start(
        mut self,
        timeout: Duration,
    ) -> std::result::Result<LiveHostGame, Box<(Self, String)>> {
        let requested = self.lobby.request_start();

        if requested.is_empty() && !self.lobby.status().setup_sent {
            return Err(Box::new((
                self,
                "Start: нужен второй готовый игрок (IsAllowedToStartGame)".to_string(),
            )));
        }
        for action in requested {
            let sent = self.runtime.block_on(
                self.host
                    .send(Recipient::Broadcast, Packet::Lobby(action.packet)),
            );

            if let Err(error) = sent {
                return Err(Box::new((self, format!("Start: {error}"))));
            }
        }

        let deadline = Instant::now() + timeout;
        while !self.lobby.is_complete() {
            if Instant::now() >= deadline {
                return Err(Box::new((
                    self,
                    "Start: гость не прислал 05 (setup ack)".to_string(),
                )));
            }
            self.pump();
        }

        let lobby = self.lobby.lobby_info();

        Ok(LiveHostGame {
            config: self.config,
            options: self.options,
            host: self.host,
            runtime: self.runtime,
            lobby,
        })
    }

    /// The host's `Start` gate: `IsAllowedToStartGame` of the server lobby.
    pub fn is_allowed_to_start(&self) -> bool {
        self.lobby.is_allowed_to_start()
    }

    /// Adds or removes a computer seat in `slot` (`HostLobby::toggle_computer`).
    ///
    /// The roster lives in the host lobby, so the packet-30 welcome of a guest
    /// that registers later already carries the computer jars; a guest that is
    /// already registered keeps the roster of its welcome, so the seats are fixed
    /// while people are joining. The discovery beacon is refreshed so the join
    /// list shows the new player count.
    pub fn toggle_computer(&mut self, slot: usize) -> bool {
        let changed = self.lobby.toggle_computer(slot);

        if changed {
            self.publish_discovery();
            self.status = format!(
                "Hosting on {} ({} computer seat(s))",
                self.endpoint,
                self.lobby.computer_seats()
            );
        }

        changed
    }

    fn publish_discovery(&mut self) {
        let Some(server) = self.discovery.as_mut() else {
            return;
        };
        server.set_status(&beacon_status(&self.lobby, self.endpoint.port));
        server.poll();
    }
}

/// The values the discovery beacon answers with.
fn beacon_status(lobby: &HostLobby, port: u16) -> DiscoveryStatus {
    let status = lobby.status();
    let settings = lobby.settings();

    DiscoveryStatus {
        host_node: lobby.host_node(),
        host_name: lobby.host_name().to_string(),
        game_version: DEFAULT_GAME_VERSION,
        port,
        players: u16::try_from(status.remote_players + 1).unwrap_or(4),
        min_players: u16::try_from(lobby.min_players()).unwrap_or(2),
        locked: false,
        world_index: settings.ini_world_index,
        rng_seed: settings.rng_seed,
    }
}

/// A lobby that reached packet 34: the host's match can start.
///
/// The object owns the Tokio runtime the ENet server runs on, so
/// [`LiveHostGame::run`] plays the match on the very runtime the UI pumped and no
/// transport state is lost in a runtime handover.
pub struct LiveHostGame {
    config: AppConfig,
    options: HostRunOptions,
    host: HostHandle,
    runtime: tokio::runtime::Runtime,
    lobby: LobbyInfo,
}

impl std::fmt::Debug for LiveHostGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveHostGame")
            .field("host_team", &self.options.host_team)
            .field("team_nodes", &self.lobby.team_nodes)
            .finish_non_exhaustive()
    }
}

impl LiveHostGame {
    /// The completed lobby (the same identity a guest received in packet 30).
    pub const fn lobby(&self) -> &LobbyInfo {
        &self.lobby
    }

    /// Plays the host's match with the given presentation sink.
    pub fn run(self, sink: Option<&mut dyn FrameSink>) -> Result<HostGameReport> {
        self.run_to_turn_limit(0, sink)
    }

    /// [`Self::run`] with an explicit turn limit: `0` keeps the UI behaviour
    /// (the match ends by its victory condition), a positive value is the headless
    /// smoke/tests budget (`--turns`).
    pub fn run_to_turn_limit(
        mut self,
        max_turns: u32,
        sink: Option<&mut dyn FrameSink>,
    ) -> Result<HostGameReport> {
        self.options.max_turns = max_turns;

        let Self {
            config,
            options,
            host,
            runtime,
            lobby,
        } = self;

        runtime.block_on(run_host_game_with_sink(
            host, &config, &lobby, &options, sink,
        ))
    }
}
