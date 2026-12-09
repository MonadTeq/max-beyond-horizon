//! Server-side lobby authority and host player of the P2P host mode
//! (`PLAN-host-mode.md` §5 H2–H4).
//!
//! The host is the session authority of the star topology: guests connect to its
//! ENet server ([`max_net::host`], H1) and the server lobby below is ported from
//! the Klei oracle. The transport knows nothing about the lobby; every game
//! decision here (`entity_id` assignment, team slots, READY/start, settings) is
//! application policy and lives in `max_app`, not in `max_net`.
//!
//! # Sequence (`remote.cpp:2930-3014`, `:3528-3554`, `:996-1024`)
//!
//! 1. **28 → 44.** A guest entering the lobby is answered with the host
//!    announcement (`Remote_ReceiveNetPacket_28` → `Remote_SendNetPacket_44`):
//!    host node id, game version and host name, unicast to the newcomer.
//! 2. **29 → 47 + 30.** The guest registers at the host node; the host assigns
//!    the next free `entity_id` in entry order (`Remote_GenerateEntityId`, but
//!    deterministic instead of `Randomizer(31991)+10`), announces the node to
//!    everybody (47) and sends the full welcome (30): the guest's node id,
//!    `host_node`, `team_nodes`, `team_names`, the roster and the session
//!    settings (`Remote_WriteGameSettings`).
//! 3. **36/35/26.** Player name, team slot + READY flag and clan update the
//!    roster (`Remote_ReceiveNetPacket_35`: the source node leaves its previous
//!    jar, the new slot records `team_nodes`/`team_names`/`team_jar_in_use`).
//! 4. **READY ≥ `--min-players` → 32.** The C++ `IsAllowedToStartGame`
//!    (`networkmenu.cpp:875-887`) needs at least two players in jars and every
//!    occupied jar in use; the host then broadcasts `32` and waits for the
//!    setup acknowledgements (`Remote_SetupConnection`, `remote.cpp:996-1024`).
//! 5. **05 → 34.** One `05` per guest (the wait is `remote_player_count ==
//!    remote players` in C++, a pending-ack set here) and the host broadcasts
//!    `34`, which completes the lobby on both sides.
//!
//! # Boundaries
//!
//! * no `max_net::host` changes: the H1 transport exposes opaque peer ids and
//!   no UDP addresses, so the roster's [`NetNode`] entries carry a placeholder
//!   [`NetAddress`] — no current consumer reads it (the Rust guest ignores the
//!   node list; addressing uses the ENet peer id);
//! * the lobby is a pure state machine ([`HostLobby`], unit-tested without a
//!   socket) plus a thin async pump ([`run_host_lobby`]);
//! * [`SessionPolicy`] is parsed here and enforced by
//!   [`crate::net::p2p::P2pTransport`] (H4): `Pause` is the default,
//!   `EliminateAfter { ticks }` counts numbered heartbeat ticks and emits the
//!   deterministic `PlayerEliminated { team, sequence }` event. The heartbeat
//!   carries the policy to the guests, so no packet-30 field changes.
//!
//! # Gate H2
//!
//! Two headless processes (`--host` and `--connect <host:port>`) must both reach
//! packet 34 and log the same [`LobbyInfo::summary`] line
//! (`host_node`/`team_nodes`/`rng_seed`/settings).
//!
//! # Host as a player (H3, `PLAN-host-mode.md` §5 H3)
//!
//! After `34` the host does not stay a lobby-only authority: it builds its own
//! `App<NetworkDispatcher>` from the same [`LobbyInfo`] the guests received in
//! packet 30 and plays its team through the **generic** lockstep driver
//! (`App::run_game_loop`, `I: HostIo`), exactly like a guest. The
//! host's [`HostIo`] implementation broadcasts every driver packet to the
//! verified guests; an incoming `HostEventKind::Packet` has already been
//! copy-forwarded to the other guests by the H1 transport, so the driver only
//! submits it to its own simulation. The relay does not re-encode or reorder a
//! frame (`PLAN-host-mode.md` §2).
//!
//! # Gate H3
//!
//! * (a) host + guest, 10 turns: `0` desyncs, `0` barrier timeouts, the
//!   cross-client digest equal and the packet-45 CRC matching every turn;
//! * (b) host + 2 guests (teams 0/1/2), 10 turns: the barrier-packet histograms
//!   (`00`/`45`/`52`/`53`/`54`) are identical on all three clients.

#![forbid(unsafe_code)]

use std::fmt;
use std::net::Ipv4Addr;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use max_core::enums::{Planet, PlayMode, TeamClan, VictoryType};
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::team::TeamId;
use max_core::victory::MissionCategory;
use max_net::{
    HostConfig, HostError, HostEvent, HostEventKind, HostHandle, LobbyGameSettings, LobbyPacket,
    LobbyWelcome, NetAddress, NetNode, Packet, Recipient, WireName, DEFAULT_GAME_VERSION,
    DEFAULT_HEARTBEAT_PERIOD, DEFAULT_HOST_PORT, DEFAULT_MAX_PEERS,
};

use crate::assets::world_asset_name;
use crate::net::{
    handshake_data_hashes, local_team_of, play_mode_from_settings, DisconnectOutcome, FrameSink,
    HostIo, IoEvent, LobbyInfo, NetworkDispatcher, NetworkOptions, PacketHistogram, SharedDigest,
};
use crate::{App, AppConfig, AppDigest};

// The `host` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::host::*` paths are unchanged.
mod handlers;
mod live;
mod run;
mod session;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::live::{LiveHostGame, LiveHostLobby, LIVE_HOST_START_TIMEOUT};
pub use self::run::run_host;
pub use self::run::run_host_game_with_sink;
pub use self::run::run_host_lobby;
pub use self::session::{is_computer_node, COMPUTER_NAME, COMPUTER_NODE_RANGE};

/// Node id of the host (`NetworkMenu::player_node`, `Randomizer(31991)+10` in C++).
///
/// The deterministic base keeps the H2 gate reproducible; the C++ range starts at
/// 10 as well, and node ids `<= 4` are "no client" (`Remote_SetupPlayers`).
pub const HOST_NODE_ID: u16 = 10;
/// First node id assigned to a guest; ids follow the acceptance/registration order.
pub const FIRST_CLIENT_NODE: u16 = 11;
/// Players needed for `32` by default (the host plus one guest).
///
/// C++ `IsAllowedToStartGame` rejects fewer than two human selections
/// (`remote_player_count < 2`, `networkmenu.cpp:876`).
pub const DEFAULT_MIN_PLAYERS: usize = 2;
/// Maximum number of human players (the four team slots of the original).
pub const MAX_PLAYERS: usize = PLAYER_TEAM_COUNT;
/// How long [`run_host_lobby`] waits for the `28 → … → 34` sequence.
pub const DEFAULT_HOST_LOBBY_TIMEOUT: Duration = Duration::from_secs(30);
/// Event wait per pump iteration (the ENet service task runs at 10 ms).
pub const HOST_LOBBY_EVENT_WAIT: Duration = Duration::from_millis(50);
/// Time the host keeps the session alive after `34`, so the reliable frame
/// reaches every guest before the ENet server closes.
pub const HOST_START_LINGER: Duration = Duration::from_millis(500);
/// `EliminateAfter` tick count used by the `--host-policy eliminate` shorthand.
///
/// The plan makes elimination tick-based (never seconds); the timer is enforced
/// by [`crate::net::p2p::P2pTransport`] on numbered heartbeat ticks.
pub const DEFAULT_ELIMINATION_TICKS: u32 = 30;

/// Session policy of a host game (`PLAN-host-mode.md` §4, §6.1).
///
/// `Pause` (default) freezes the match while a guest is silent; `EliminateAfter`
/// removes the team after a deterministic number of **session ticks**
/// (`ticks_without_heartbeat`, carried by the numbered host heartbeat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionPolicy {
    /// Wait for the silent guest (deterministic default, like a dedicated server).
    #[default]
    Pause,
    /// Eliminate the team after `ticks` ticks without a heartbeat.
    EliminateAfter {
        /// Tick budget before elimination.
        ticks: u32,
    },
}

impl SessionPolicy {
    /// Parses the `--host-policy` value: `pause` or `eliminate`.
    ///
    /// `eliminate` maps to [`DEFAULT_ELIMINATION_TICKS`]; H4 adds an explicit
    /// tick-count flag if needed.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "pause" => Some(Self::Pause),
            "eliminate" => Some(Self::EliminateAfter {
                ticks: DEFAULT_ELIMINATION_TICKS,
            }),
            _ => None,
        }
    }

    /// CLI name (`pause`/`eliminate`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::EliminateAfter { .. } => "eliminate",
        }
    }
}

impl fmt::Display for SessionPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Session settings the host advertises in packet 30 (a subset of the C++ INI).
///
/// H2 has no host settings UI: the values come from the CLI (`--world`, `--seed`,
/// `--raw`/`--fuel`/`--gold`/`--derelicts`). The `ini_*` wire block is the same
/// one the guest's `initialize_game` reads (`remote.cpp:247-292`).
#[derive(Debug, Clone)]
pub struct HostSessionSettings {
    /// Planet (`ini_world_index`/`world_name`).
    pub planet: Planet,
    /// World RNG seed (`rng_seed`).
    ///
    /// A live host draws a fresh value at session creation unless `--seed` pins one
    /// (`run::run_host`; C++ `networkmenu.cpp:188`). The `Default` keeps `0` for
    /// deterministic tests and for callers that already chose a seed.
    pub seed: u32,
    /// Raw material level 0..=2.
    pub raw: u8,
    /// Fuel level 0..=2.
    pub fuel: u8,
    /// Gold level 0..=2.
    pub gold: u8,
    /// Alien derelict level 0..=2.
    pub derelicts: u8,
    /// Starting gold (`ini_start_gold`).
    pub start_gold: u32,
    /// Victory condition (`ini_victory_type`).
    pub victory_type: VictoryType,
    /// Victory limit (`ini_victory_limit`).
    ///
    /// Must be positive: the `VICTORY_TYPE_DURATION` check is
    /// `limit <= turn_counter` (`menu.cpp:582`) and the first turn is `1`, so a
    /// zero limit ends the match before the second turn. The oracle default is
    /// `50` (`settings.cpp:122`; the single-player setup uses the same value).
    pub victory_limit: i32,
}

impl Default for HostSessionSettings {
    fn default() -> Self {
        let reference = max_core::setup::ResourceLevel::NORMAL;

        Self {
            planet: Planet::Snowcrab,
            seed: 0,
            raw: reference.value(),
            fuel: reference.value(),
            gold: reference.value(),
            derelicts: max_core::setup::ResourceLevel::LOW.value(),
            start_gold: max_core::deploy::DEFAULT_START_GOLD,
            victory_type: VictoryType::Duration,
            victory_limit: 50,
        }
    }
}

impl HostSessionSettings {
    /// Builds the `LobbyGameSettings` block of packet 30/37.
    ///
    /// Multiplayer custom game (`MISSION_CATEGORY_MULTI`), turn-based, no map
    /// modification: exactly the fields `Remote_WriteGameSettings` writes.
    pub fn lobby_settings(&self) -> LobbyGameSettings {
        LobbyGameSettings {
            mission_category: MissionCategory::Multiplayer,
            multi_scenario_id: Some(1),
            mission_hashes: Vec::new(),
            world_name: WireName::from(world_asset_name(self.planet)),
            ini_world_index: i32::from(self.planet as u8),
            ini_play_mode: 0,
            // The turn timer is seconds, not minutes: the `GameConfigMenu` rows are
            // 60…360 s and the original `MAX.INI` default is `timer=180` (three
            // minutes). The old `3` matched no row (`Turn Limit: No Limit`) and
            // never started the match timer.
            ini_timer: 180,
            ini_endturn: 0,
            ini_opponent: 1,
            ini_start_gold: self.start_gold.min(i32::MAX as u32) as i32,
            ini_raw_resource: i32::from(self.raw),
            ini_fuel_resource: i32::from(self.fuel),
            ini_gold_resource: i32::from(self.gold),
            ini_alien_derelicts: i32::from(self.derelicts),
            ini_victory_type: self.victory_type as i32,
            ini_victory_limit: self.victory_limit,
            is_map_changed: false,
            is_multi_scenario: false,
            default_team_names: [WireName::EMPTY; 4],
            rng_seed: self.seed,
        }
    }
}

/// Configuration of the lobby state machine.
#[derive(Debug, Clone)]
pub struct HostLobbyConfig {
    /// Host player name (packet 44 `player_name`, roster `NetNode.name`).
    pub host_name: String,
    /// Host team slot 0..=3 (`NetworkMenu::player_team`; clamped).
    pub host_team: u8,
    /// READY threshold including the host (`--min-players`).
    pub min_players: usize,
    /// Session policy (recorded by the lobby; enforced by the H4 transport).
    pub policy: SessionPolicy,
    /// Settings block advertised in packet 30.
    pub settings: LobbyGameSettings,
}

/// Where a lobby packet produced by [`HostLobby`] must go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LobbyTarget {
    /// Unicast to the peer whose packet triggered the action (44/30 replies).
    Source,
    /// Multicast to every verified peer (47/32/34).
    Broadcast,
}

/// One packet the host must send as a reaction to an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbyOutgoing {
    /// Destination.
    pub target: LobbyTarget,
    /// Lobby packet (wrapped into `Packet::Lobby` by the pump).
    pub packet: LobbyPacket,
}

/// One registered lobby client (`NetNode` plus the READY state).
#[derive(Debug, Clone)]
struct LobbyPeer {
    /// H1 transport peer id (stable per connection).
    id: u32,
    /// Assigned `entity_id` (`0` — not registered yet via packet 29).
    node: u16,
    /// Player name from packet 36.
    name: WireName,
    /// Team slot from packet 35.
    team_slot: Option<u8>,
    /// READY flag from packet 35 (`team_jar_in_use`).
    ready: bool,
}

/// Read-only snapshot of the roster for logs and the final report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostLobbyStatus {
    /// Verified peers (H1 `Verified`).
    pub peers: usize,
    /// Peers that registered and got a node id (29).
    pub remote_players: usize,
    /// READY players including the host.
    pub ready_players: usize,
    /// `32` has been broadcast.
    pub setup_sent: bool,
    /// `34` has been broadcast.
    pub start_sent: bool,
    /// Guests that received `32` but have not sent `05` yet.
    pub pending_acks: usize,
}

/// Server-side lobby authority (`PLAN-host-mode.md` §5 H2).
///
/// The state machine is transport-free: [`HostLobby::on_verified`],
/// [`HostLobby::on_packet`] and [`HostLobby::on_disconnect`] return the packets to
/// send (or nothing), which [`run_host_lobby`] forwards through
/// [`HostHandle::send`]. This keeps the port of the Klei lobby unit-testable.
#[derive(Debug, Clone)]
pub struct HostLobby {
    host_node: u16,
    host_name: String,
    host_team: usize,
    min_players: usize,
    policy: SessionPolicy,
    settings: LobbyGameSettings,
    team_nodes: [u16; MAX_PLAYERS],
    team_names: [WireName; MAX_PLAYERS],
    team_clans: [Option<TeamClan>; MAX_PLAYERS],
    peers: Vec<LobbyPeer>,
    next_node: u16,
    setup_sent: bool,
    pending_acks: Vec<u32>,
    start_sent: bool,
    /// `Start` must be pressed by the host (`NetworkMenu::EventStart`); the
    /// headless `--host` run requests it as soon as `IsAllowedToStartGame` holds.
    manual_start: bool,
    /// The host pressed `Start` in a [`Self::manual_start`] lobby.
    start_requested: bool,
}

impl HostLobby {
    /// Creates an empty host lobby with the host already in its team slot.
    pub fn new(config: HostLobbyConfig) -> Self {
        let host_team = usize::from(config.host_team.min((MAX_PLAYERS - 1) as u8));
        let mut team_nodes = [0u16; MAX_PLAYERS];
        let mut team_names = [WireName::EMPTY; MAX_PLAYERS];
        team_nodes[host_team] = HOST_NODE_ID;
        team_names[host_team] = WireName::from(config.host_name.as_str());

        Self {
            host_node: HOST_NODE_ID,
            host_name: config.host_name,
            host_team,
            min_players: config.min_players.clamp(1, MAX_PLAYERS),
            policy: config.policy,
            settings: config.settings,
            team_nodes,
            team_names,
            team_clans: [None; MAX_PLAYERS],
            peers: Vec::new(),
            next_node: FIRST_CLIENT_NODE,
            setup_sent: false,
            pending_acks: Vec::new(),
            start_sent: false,
            manual_start: false,
            start_requested: false,
        }
    }

    /// Host node id (`Remote_NetworkMenu->player_node`).
    pub const fn host_node(&self) -> u16 {
        self.host_node
    }

    /// Host player name (the packet-44 announce and the roster `NetNode.name`).
    pub fn host_name(&self) -> &str {
        &self.host_name
    }

    /// Host team slot.
    pub const fn host_team(&self) -> usize {
        self.host_team
    }

    /// Session policy the lobby was created with.
    pub const fn policy(&self) -> SessionPolicy {
        self.policy
    }

    /// Settings block the host advertises.
    pub const fn settings(&self) -> &LobbyGameSettings {
        &self.settings
    }

    /// READY threshold.
    pub const fn min_players(&self) -> usize {
        self.min_players
    }

    /// Current team slot of a clan selection (packet 26), if one arrived.
    pub fn team_clan(&self, slot: usize) -> Option<TeamClan> {
        self.team_clans.get(slot).copied().flatten()
    }

    /// The team jars as the lobby advertises them in packet 30: the node id and the
    /// name of every slot (`NetworkMenu::team_nodes`/`team_names`, drawn above the
    /// four jars of the Multiplayer Setup Menu).
    pub fn roster(&self) -> [(u16, WireName); MAX_PLAYERS] {
        std::array::from_fn(|slot| (self.team_nodes[slot], self.team_names[slot]))
    }

    /// The READY flag of every jar (`NetworkMenu::team_jar_in_use`, packet 35).
    ///
    /// The host's own jar is always in use; a guest jar is in use once the guest
    /// sent `TeamSelect { ready: true }`. `IsAllowedToStartGame` rejects an
    /// occupied jar that is not in use (`networkmenu.cpp:875-887`).
    pub fn roster_ready(&self) -> [bool; MAX_PLAYERS] {
        std::array::from_fn(|slot| {
            let node = self.team_nodes[slot];
            if node == 0 {
                false
            } else if node == self.host_node {
                true
            } else {
                self.peers
                    .iter()
                    .any(|peer| peer.node == node && peer.ready)
            }
        })
    }

    /// Whether `Start` waits for the host (`NetworkMenu::EventStart`).
    pub const fn is_manual_start(&self) -> bool {
        self.manual_start
    }

    /// Makes the lobby wait for [`Self::request_start`] instead of broadcasting
    /// packet 32 as soon as the READY condition holds.
    ///
    /// The headless `--host` run keeps the automatic behaviour (it has no Start
    /// button); the Multiplayer Setup Menu of the port sets the manual mode, so the
    /// host presses `Start` exactly like `EventStart` in the oracle.
    pub fn set_manual_start(&mut self, manual: bool) {
        self.manual_start = manual;
    }

    /// Snapshot for logs and the final report.
    pub fn status(&self) -> HostLobbyStatus {
        HostLobbyStatus {
            peers: self.peers.len(),
            remote_players: self.peers.iter().filter(|peer| peer.node != 0).count(),
            ready_players: self.ready_players(),
            setup_sent: self.setup_sent,
            start_sent: self.start_sent,
            pending_acks: self.pending_acks.len(),
        }
    }

    /// `true` after `34` (`connection_state = 1` in C++).
    pub const fn is_complete(&self) -> bool {
        self.start_sent
    }

    /// `LobbyInfo` of this session: the same type the guest's [`crate::net`]
    /// lobby returns, so the host can initialize its own world in H3.
    pub fn lobby_info(&self) -> LobbyInfo {
        LobbyInfo {
            handshake: true,
            player_node: self.host_node,
            host_node: self.host_node,
            team_nodes: self.team_nodes,
            team_names: self.team_names,
            settings: Some(self.settings.clone()),
            ..LobbyInfo::default()
        }
    }

    // -- packet handlers --------------------------------------------------

    // -- state transitions -------------------------------------------------

    // -- helpers -----------------------------------------------------------
}

/// Host side of [`HostIo`] (`PLAN-host-mode.md` §5 H3): the host is a player.
///
/// Every packet the driver sends is a broadcast to the verified guests. The
/// host's own copy is applied locally by the facade (a barrier step, `submit`
/// or `apply_immediate`), so it is never looped back through the relay.
///
/// An incoming [`HostEventKind::Packet`] arrives **after** the H1 transport has
/// copy-forwarded the original bytes to the other guests
/// (`max_net::host::HostSession::process_appl`), so the driver only feeds it
/// into its own simulation — the relay is byte-exact by construction.
///
/// A guest that disconnects is not fatal here: H3 keeps the match waiting for
/// it (`DisconnectOutcome::Ignored`); the H4 session policy owns the
/// pause/elimination decision.
#[allow(async_fn_in_trait)]
impl HostIo for HostHandle {
    async fn send_packet(&mut self, packet: Packet) -> Result<()> {
        HostHandle::send(self, Recipient::Broadcast, packet)
            .await
            .context("host: отправка пакета")
    }

    async fn send_packet_untracked(&mut self, packet: Packet) -> Result<()> {
        // The host transport has no barrier tracker (the driver retries the
        // barriers itself), so both send paths are the same broadcast.
        HostHandle::send(self, Recipient::Broadcast, packet)
            .await
            .context("host: отправка пакета")
    }

    async fn clear_barriers(&mut self) -> Result<()> {
        // The host's barrier retransmission lives in the FSM
        // (`BarrierPending`), not in the transport: nothing to clear.
        Ok(())
    }

    async fn next_io_event(&mut self, wait: Duration) -> Result<IoEvent> {
        match self.next_event_timeout(wait).await {
            Ok(Some(event)) => Ok(match event.kind {
                HostEventKind::Packet(packet) => IoEvent::Packet(packet),
                // Lobby-phase/roster bookkeeping: no game meaning for the driver.
                HostEventKind::Connected | HostEventKind::Verified => IoEvent::Control,
                HostEventKind::Disconnected => IoEvent::Disconnected,
            }),
            Ok(None) => Ok(IoEvent::Closed),
            Err(HostError::Timeout { .. }) => Ok(IoEvent::Idle),
            Err(error) => Err(anyhow::Error::from(error)),
        }
    }

    async fn on_disconnect(&mut self) -> Result<DisconnectOutcome> {
        Ok(DisconnectOutcome::Ignored)
    }

    fn is_authority(&self) -> bool {
        true
    }
}

/// Parameters of the host process (`--host` + the lobby-related flags).
#[derive(Debug, Clone)]
pub struct HostRunOptions {
    /// Address the ENet server binds (`--listen`, default `0.0.0.0`).
    pub bind_ip: Ipv4Addr,
    /// UDP port (`--host-port`, default [`DEFAULT_HOST_PORT`] = 31554).
    pub port: u16,
    /// Host player name (`--player`).
    pub host_name: String,
    /// Host team slot (`--team`, clamped to 0..=3).
    pub host_team: u8,
    /// READY threshold including the host (`--min-players`, default 2).
    pub min_players: usize,
    /// Session policy (`--host-policy`, default `Pause`).
    pub policy: SessionPolicy,
    /// Session settings advertised to guests (`--world`/`--seed`/resource levels).
    pub session: HostSessionSettings,
    /// How long the lobby may take before the run fails.
    pub lobby_timeout: Duration,
    /// How many turns the host plays; `0` — until the match ends (`--turns`).
    pub max_turns: u32,
    /// How long the host's own turn stays open for input before `06 + 52`.
    ///
    /// `Duration::ZERO` — the headless `--host` run closes the turn after one
    /// frame. A windowed host (the live lobby of the Multiplayer Setup Menu)
    /// passes [`crate::net::TURN_WAIT_UNTIL_END_TURN`]: the host waits for
    /// **End Turn** exactly like a guest (F2), instead of auto-passing every
    /// turn while the human cannot act.
    pub turn_wait: Duration,
    /// How long a guest may hear nothing from the host before it declares the
    /// host failed (H4 migration, `PLAN-host-mode.md` §4, §6.2).
    ///
    /// Validated in `5..=300 s` and advertised to every guest in the heartbeat.
    pub host_timeout: Duration,
    /// Host heartbeat publishing period (numbered transport heartbeats).
    pub heartbeat: Duration,
    /// Debug observation mode (`--no-fow`): the host's own match App draws
    /// every unit without the fog of war like the menu App does. Presentation
    /// only — the simulation and the CRC are unchanged.
    ///
    /// The host match is a separate `App<NetworkDispatcher>` from the menu App,
    /// so the menu-level `--no-fow` flag has to be carried here.
    pub no_fow: bool,
}

impl Default for HostRunOptions {
    fn default() -> Self {
        Self {
            bind_ip: Ipv4Addr::UNSPECIFIED,
            port: DEFAULT_HOST_PORT,
            host_name: "host".to_string(),
            host_team: 0,
            min_players: DEFAULT_MIN_PLAYERS,
            policy: SessionPolicy::default(),
            session: HostSessionSettings::default(),
            lobby_timeout: DEFAULT_HOST_LOBBY_TIMEOUT,
            max_turns: 0,
            turn_wait: Duration::ZERO,
            host_timeout: max_net::DEFAULT_HOST_TIMEOUT,
            heartbeat: DEFAULT_HEARTBEAT_PERIOD,
            no_fow: false,
        }
    }
}

/// The host's own match (H3): the same generic lockstep driver as a guest.
#[derive(Debug, Clone)]
pub struct HostGameReport {
    /// The team the host plays.
    pub local_team: TeamId,
    /// Simulation ticks run by the host.
    pub ticks: u64,
    /// Commands the host applied.
    pub commands_applied: u64,
    /// Turns closed by barrier 52.
    pub turns_finished: u32,
    /// Times a barrier did not wait for the guests.
    pub barrier_timeouts: u32,
    /// Turns whose packet-45 CRC did not match every guest (`0` — no desync).
    pub desyncs: u32,
    /// H4 `host_timeout` detections (a guest fell silent for the whole window).
    pub host_timeouts: u32,
    /// H4 host migrations that completed a takeover (the host is normally the
    /// initial authority; a non-zero value means this client once took over).
    pub migrations: u32,
    /// Host-authoritative team eliminations applied (`TeamEliminated`).
    pub eliminations: u32,
    /// Barrier packets the host FSM emitted (gate (b)).
    pub sent: PacketHistogram,
    /// Barrier packets the transport delivered to the host (gate (b)).
    pub received: PacketHistogram,
    /// H5: desync audit rounds (23/24/49) of this run — empty when the match
    /// never diverged.
    pub audits: Vec<crate::net::DesyncAudit>,
    /// Final state digest (per view: it carries the host's `player_team`).
    pub digest: AppDigest,
    /// The same state projected onto the values every client shares.
    pub shared: SharedDigest,
}

/// Result of one host run: the lobby (`34` reached) plus the host's match.
#[derive(Debug, Clone)]
pub struct HostRunReport {
    /// Lobby data in the same shape the guest returns.
    pub lobby: LobbyInfo,
    /// Bound address.
    pub bind_ip: Ipv4Addr,
    /// Bound UDP port.
    pub port: u16,
    /// Configured session policy.
    pub policy: SessionPolicy,
    /// Final roster counters.
    pub status: HostLobbyStatus,
    /// The host's own match (H3).
    pub game: HostGameReport,
}

/// Result of [`run_host_lobby`] (state machine + final snapshot).
#[derive(Debug, Clone)]
pub struct HostLobbyReport {
    /// Lobby data in the same shape the guest returns.
    pub lobby: LobbyInfo,
    /// Final roster counters.
    pub status: HostLobbyStatus,
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
