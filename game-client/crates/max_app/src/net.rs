//! Network mode: Horizon (gRPC) → ENet session → in-game lobby → game.
//!
//! The sequence matches `docs/protocol.md` §2/§7/§8:
//!
//! 1. [`connect_horizon`] — `Hello` + `JoinGame`; the [`GameJoined`] response carries
//!    the `host`/`port`/`ticket` of the UDP session (`docs/protocol-grpc.md` §4).
//!    In the P2P host mode (`--connect <host:port>` without `--join`) this step is
//!    skipped: [`DirectEndpoint`] gives the address of the host's ENet server and
//!    [`SessionConfig::new`] builds the session without a ticket.
//! 2. [`SessionConfig::from_joined`] + [`SessionHandle::start`] — ENet connection
//!    and `TP 00`/`TP 03` (channel 0).
//! 3. In-game lobby (channel 1): `28 → 44 → 29 → 30 → 36 → 35 → 32 → 05 → 34`
//!    (§8.2). [`run_lobby`] performs this part.
//! 4. Game loop ([`run_network_with_sink`]): world/seed/team types from
//!    `LobbyGameSettings` (packet 30), then the turn FSM
//!    `00 → 53 → ticks → 06 → 52 → 54 → 45 → finish_turn`
//!    (`docs/barrier-flow.md` §3) → [`max_core::game::GameState::finish_turn`].
//!
//! # Stage C: the network application
//!
//! The lobby runs on `App<LocalDispatcher>` and only collects setup data
//! ([`LobbyInfo`], §4.3/A4). After it, [`run_network_with_sink`] builds
//! `App<NetworkDispatcher>` (`App::new_network` + `App::initialize_game`) and the
//! whole driver below lives in that `impl` (§4.2): the mode switch is creating
//! another `App<D>`, never mutating an existing one (ADR §7.8).
//!
//! # Host mode (P2P, `PLAN-host-mode.md` §5 H2–H3)
//!
//! A guest of the host mode is the ordinary client with a direct endpoint
//! ([`DirectEndpoint`]): [`SessionConfig::new`] instead of [`SessionConfig::from_joined`],
//! no Horizon RPC. The in-game lobby is reused unchanged ([`run_lobby`]): the
//! host answers 28 with 44, assigns a node id on 29 (plus 47 and 30), collects
//! 35/36/26 and finishes with 32 → 05 → 34. The lobby authority itself lives in
//! [`crate::host`] (server side), not here.
//!
//! H3 makes the whole driver transport-agnostic ([`HostIo`]): the host (a player
//! of its own session) and its guests run the **same** `run_game_loop` over the
//! same barrier FSM; only the I/O differs — [`SessionIo`] for a guest, the
//! `max_net::HostHandle` for the host. The relay itself is the H1 transport's
//! copy-forward: a guest's frame is forwarded to the other guests before the
//! host driver sees it, and the host submits it to its own simulation.
//!
//! H4 adds [`p2p::P2pTransport`] on top of that surface: numbered heartbeats
//! (packet 55), `host_timeout` detection, deterministic `min(player_node)`
//! election, the packet-56 takeover with lockstep validation, resume-54 after a
//! migration, the quorum gate before a barrier closes, and host-authoritative
//! `TeamEliminated`/`PlayerEliminated` under [`crate::host::SessionPolicy`].
//! The barrier FSM and the packet counters stay untouched.
//!
//! H5 adds two diagnostics on the same surface: a **standalone guest reconnect**
//! (a lost ENet link while the authority is alive reconnects with `TP 00` and
//! re-publishes the last closed and the pending barrier, so the peers catch up
//! without waiting for the 3 s retransmit) and the **desync audit 23/24/49**
//! ([`audit`], ported from `remote.cpp:880-1428`): after a packet-45 divergence
//! the host compares every non-mining unit with its peers and writes
//! `desync-turn<turn>.txt`, while a guest answers each 23 with 24 and waits for
//! 49. The audit is diagnostic only and never changes the simulation bytes.
//!
//! # Barriers
//!
//! The arbiter server does not echo the client's barriers: a barrier is complete when **each
//! remote team** has sent a counter equal to its own (`Remote_Wait*`,
//! `remote.cpp`). Therefore:
//!
//! * [`dispatcher::NetworkDispatcher`] keeps separate counters 00/52/54/45, all
//!   pre-increment (the first report is **1**, like `++Remote_FrameSyncCounter` in C++);
//! * each barrier is actually awaited (`wait_barrier`) with a retry every 3 s and
//!   a 30 s timeout; after passing, the counters/tracker are cleared;
//! * retries go through [`SessionHandle::send_untracked`] so that the session
//!   tracker does not get a second record for each retransmission
//!   (`docs/barrier-flow.md` §6.8);
//! * a peer packet enters the facade as `GameUniverse::submit_remote`
//!   (A6: `Replay`/`ApplyBarrier`/`ApplyStateSync`), after the 45 barrier the
//!   team CRCs are compared with its own (`Remote_TeamDataCrc16`).
//!
//! The barrier FSM itself lives in [`dispatcher`] (stage B, `game-universe-stage-b.md`
//! §2): it steps the counters through the facade passthroughs
//! ([`max_core::universe::GameUniverse::step_begin_turn_barrier`] and friends) and
//! never mutates `GameState` directly. Stage C §4.4 (A1) splits each step into the
//! facade counter step + the FSM `record_*` half, so the driver never needs two
//! `&mut` borrows of the universe at once.
//!
//! # Reconnect
//!
//! `SessionEvent::Disconnected` starts [`ReconnectPolicy`]: the client again
//! does an ENet connect + `TP 00` with the same ticket (with the timeout and number of
//! attempts from `--reconnect-attempts`/`--reconnect-timeout`), without a second lobby.
//! The local lockstep state is not reset: while the client was offline,
//! the peers/server waited for its barrier. After `TP 00` [`dispatcher::NetworkDispatcher::resume_state_sync`]
//! publishes its team's 54 (units+economy, the last `sync_index`),
//! the peers' 54 correct the remote teams, then 52/54/45 and `finish_turn`
//! are replayed; `reconnect_pending_state=false`.
//!
//! Limits (`docs/protocol.md` §9): there is no SNAP packet, 54 covers only
//! one team's units/economy, missed orders of other teams are not
//! replayed, C++ peers exclude the team after 30 s. Lobby reconnect is not
//! supported (the server is already not in `Remote_GameState=1`).
//!
//! # First-connection retry and `data_hash` (M-NET follow-ups)
//!
//! After `Create game` the headless session takes 10–15 s to come up, and the first
//! `ENet connect` fails (`connect timed out after 10s`). [`open_network_session`]
//! repeats `SessionHandle::start` per [`JoinRetryPolicy`] (backoff
//! 1,2,3,5,8,11 s, window ~30 s), without returning the player to the game list; progress
//! goes to [`FrameSink::join_status`] ("Session warming up — attempt N/M").
//!
//! `data_hash` is negotiated without `--handshake-patches`: [`handshake_data_hashes`]
//! gives the full hash (`MAX.RES` + `PATCHES.RES`), then the `MAX.RES`-only hash;
//! after `TP 03 reason=GameData` the client reconnects once with the second
//! variant (same ticket — Horizon `JoinGame` is not repeated). Any other
//! `TP 03` (`Version`, `SessionTicket`) does not start the fallback.

mod audit;
pub mod dispatcher;
pub(crate) mod p2p;

pub use self::audit::{AuditMismatch, DesyncAudit};

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use max_core::enums::{GameStateType, Planet, PlayMode, UnitType, VictoryType};
use max_core::game::{PLAYER_TEAM_COUNT, TEAM_SLOTS};
use max_core::geo::Point;
use max_core::input::{Command, Packet01FrameBarrier, Packet06FinishedTurn, Packet12MissionSupply};
use max_core::setup::{ResourceLevel, TeamStart};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::RemoteCommand;
use max_net::handshake::{DataHash, HandshakeError, RejectReason};
use max_net::{
    complex_summary_for, state_sync_for, GameJoined, HorizonClient, LobbyGameSettings, LobbyPacket,
    Packet, SessionConfig, SessionError, SessionEvent, SessionHandle, UnitState, WireError,
    WireName, CLIENT_NAME, HORIZON_PROTOCOL_VERSION,
};
use tokio::time::Instant;

pub use self::dispatcher::NetworkDispatcher;
use self::dispatcher::{BarrierPending, BarrierPhase, BarrierPoll, WaitOutcome, BARRIER_TIMEOUT};
use crate::{App, AppConfig, AppDigest, NewGameConfig, WORLD_ASSETS};

// The `net` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::net::*` paths are unchanged.
mod barrier;
mod desync;
mod digest;
mod discovery;
mod frame;
mod game;
mod game_loop;
mod io;
mod join;
mod landing;
mod lobby;
pub mod perf;
mod reconnect;
mod run;
mod turn_loop;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::digest::PacketHistogram;
pub use self::digest::SharedDigest;
pub use self::discovery::probe_p2p_host;
pub(crate) use self::frame::FrameClock;
pub(crate) use self::frame::FRAME_INTERVAL;
pub(crate) use self::io::DisconnectOutcome;
pub(crate) use self::io::GameLoopStats;
pub(crate) use self::io::HostIo;
pub(crate) use self::io::IoEvent;
pub(crate) use self::io::PumpOutcome;
pub(crate) use self::io::PumpStep;
pub(crate) use self::io::SessionIo;
pub(crate) use self::io::TicketKindShort;
pub use self::join::handshake_data_hashes;
pub(crate) use self::join::open_direct_session;
pub(crate) use self::join::open_network_session;
#[cfg(test)]
pub(crate) use self::join::retry_join;
#[cfg(test)]
pub(crate) use self::join::start_with_hash_fallback;
#[cfg(test)]
pub(crate) use self::join::JoinRetryOutcome;
pub(crate) use self::landing::run_client_session;
#[cfg(test)]
pub(crate) use self::lobby::note_lobby_command;
pub(crate) use self::lobby::run_lobby;
pub use self::lobby::LobbyInfo;
pub(crate) use self::reconnect::reconnect_session;
#[cfg(test)]
pub(crate) use self::reconnect::reconnect_with;
pub use self::reconnect::ReconnectOutcome;
pub use self::reconnect::ReconnectTracker;
pub(crate) use self::run::default_team_start;
pub(crate) use self::run::local_team_of;
pub(crate) use self::run::planet_from_settings;
pub(crate) use self::run::play_mode_from_settings;
pub use self::run::run_network;
pub use self::run::run_network_with_sink;
pub(crate) use self::run::team_kinds_from_nodes;

/// How long to wait for one session event before ticking the simulation.
pub const DEFAULT_EVENT_WAIT: Duration = Duration::from_millis(2);
/// Pause between network loop ticks (the client must not spin the CPU at 100%).
pub const DEFAULT_TICK_INTERVAL: Duration = Duration::from_millis(20);
/// How long to wait for a complete lobby (28 → 34).
pub const DEFAULT_LOBBY_TIMEOUT: Duration = Duration::from_secs(30);
/// Lobby budget of a **windowed** session: a human host needs time to look at the
/// party screen and press `Start`, and the guest sees the remaining time in the
/// status line of the Multiplayer Setup Menu. The headless default stays
/// [`DEFAULT_LOBBY_TIMEOUT`].
pub const UI_LOBBY_TIMEOUT: Duration = Duration::from_secs(300);
/// `turn_wait` of a windowed session: the turn stays open until the player presses
/// **End Turn** (no deadline). `Instant::checked_add` reports the overflow, so the
/// game loop reads it as "no deadline" instead of panicking.
pub const TURN_WAIT_UNTIL_END_TURN: Duration = Duration::MAX;

/// Direct P2P endpoint of the host mode (`--connect <host:port>` without `--join`).
///
/// `Some` switches [`run_network_with_sink`] from the Horizon path to a direct
/// ENet connect: the guest performs `TP 00` against the host's `max_net::host`
/// server and enters its lobby with packet 28. No Horizon `Hello`/`JoinGame`
/// and no session ticket are involved (`PLAN-host-mode.md` §5 H2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectEndpoint {
    /// Host name or IPv4 literal.
    pub host: String,
    /// UDP port of the host's ENet server (`--host-port`, default 31554).
    pub port: u16,
}

impl std::fmt::Display for DirectEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

/// Network mode parameters (`--connect`).
#[derive(Debug, Clone)]
pub struct NetworkOptions {
    /// `game_id` from the Horizon lobby (`--join`).
    pub game_id: String,
    /// Game password (optional).
    pub password: Option<String>,
    /// Direct P2P endpoint (`--connect <host:port>` without `--join`): the guest
    /// skips Horizon and connects to the host's ENet server (H2).
    pub endpoint: Option<DirectEndpoint>,
    /// Player name the lobby advertises in packets 35/36.
    ///
    /// `None` — [`AppConfig::player_name`]; a windowed session passes the name of
    /// the Multiplayer Setup Menu field, so the host's roster shows the same name
    /// the guest sees in its own `Player Name:` field.
    pub player_name: Option<String>,

    /// How many turns to play; `0` — until a disconnect/stop.
    pub max_turns: u32,
    /// Lobby timeout.
    pub lobby_timeout: Duration,
    /// Pause between ticks.
    pub tick_interval: Duration,
    /// Session event wait per iteration.
    pub event_wait: Duration,
    /// Reconnect policy on ENet session disconnect.
    pub reconnect: ReconnectPolicy,
    /// Retry policy of the **first** connection (Create game → Join → start):
    /// the headless session warms up for 10–15 s, and the ENet connect fails in this window.
    pub join_retry: JoinRetryPolicy,
    /// How long to wait for player input in the PLAY phase before closing the turn.
    ///
    /// `Duration::ZERO` (default) — headless behavior: tick, frame and immediately
    /// `06 + 52`, the turn does not wait for a human (this is how `--connect`, live smoke and
    /// tests work). `--turn-wait N` enables the interactive window: with an SDL window the loop
    /// runs ticks/frames and keeps the turn open until **End Turn** is pressed or
    /// `N` seconds expire. [`TURN_WAIT_UNTIL_END_TURN`] keeps the turn open until
    /// **End Turn** with no deadline — the mode of every windowed menu session.
    pub turn_wait: Duration,
    /// How long a guest may hear nothing from the host before it declares the
    /// host failed and starts the H4 migration (`PLAN-host-mode.md` §4, §6.2).
    ///
    /// The value is validated in `5..=300 s`; the host advertises its own value
    /// in every heartbeat and the guest adopts it.
    pub host_timeout: Duration,
    /// Directory for the host's `desync-turn<turn>.txt` audit reports (H5).
    ///
    /// `None` — no files (the audit still runs and is reported in
    /// [`NetworkReport::audits`]); `--host` passes the process directory.
    pub audit_dir: Option<PathBuf>,
}

impl Default for NetworkOptions {
    fn default() -> Self {
        Self {
            game_id: String::new(),
            password: None,
            endpoint: None,
            player_name: None,
            max_turns: 0,
            lobby_timeout: DEFAULT_LOBBY_TIMEOUT,
            tick_interval: DEFAULT_TICK_INTERVAL,
            event_wait: DEFAULT_EVENT_WAIT,
            reconnect: ReconnectPolicy::default(),
            join_retry: JoinRetryPolicy::default(),
            turn_wait: Duration::ZERO,
            host_timeout: max_net::DEFAULT_HOST_TIMEOUT,
            audit_dir: None,
        }
    }
}

impl NetworkOptions {
    /// Parameters for the game `game_id` with default timeouts.
    pub fn new(game_id: impl Into<String>) -> Self {
        Self {
            game_id: game_id.into(),
            ..Self::default()
        }
    }
}

/// How many reconnect attempts to make by default.
pub const DEFAULT_RECONNECT_ATTEMPTS: u32 = 3;
/// Timeout of one attempt: ENet connect + `TP 00`.
pub const DEFAULT_RECONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Pause between failed attempts.
pub const DEFAULT_RECONNECT_BACKOFF: Duration = Duration::from_secs(1);

/// Reconnect policy after an ENet session disconnect.
///
/// `attempts = 0` disables automatic reconnect. The transport is
/// restored via an ENet connect + `TP 00`; the game state
/// continues from the local lockstep point and catches up via resume-54
/// (`docs/protocol.md` §9). There is still no SNAP/full snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Maximum number of attempts (`0` — do not reconnect).
    pub attempts: u32,
    /// Timeout of one attempt (ENet connect + `TP 00`).
    pub timeout: Duration,
    /// Pause between failed attempts.
    pub backoff: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            attempts: DEFAULT_RECONNECT_ATTEMPTS,
            timeout: DEFAULT_RECONNECT_TIMEOUT,
            backoff: DEFAULT_RECONNECT_BACKOFF,
        }
    }
}

/// How many first-connection attempts to make by default.
///
/// This is **not** a reconnect: after `Create game` the headless session comes up in
/// 10–15 s, and `ENet connect` simply does not answer before that
/// (`connect timed out after 10s`). The retry makes Create → InSession
/// self-sufficient, without "create → wait → Join from the list".
pub const DEFAULT_JOIN_RETRY_ATTEMPTS: u32 = 6;
/// Timeout of one first-connection attempt (ENet connect + `TP 00`).
pub const DEFAULT_JOIN_RETRY_TIMEOUT: Duration = Duration::from_secs(4);
/// Total retry window: new attempts do not start after it.
pub const DEFAULT_JOIN_RETRY_BUDGET: Duration = Duration::from_secs(30);

/// Delays before retries: 1, 2, 3, 5, 8, 11 s (sum 30 s).
pub const JOIN_RETRY_BACKOFF: [Duration; 6] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(8),
    Duration::from_secs(11),
];

/// Frame delta handed to the shared session step of a lockstep match.
///
/// The simulation does not depend on it (one tick per frame, as
/// `GameManager_ProcessTick`); the frame uses it for the visible unit movement and
/// the camera, exactly as before the step was extracted (SDL/UI Stage C1).
const SESSION_FRAME_DT: f32 = 1.0 / 60.0;

/// Retry policy of the first connection to the session (`Create game → Join → start`).
///
/// `attempts` — **total** attempts (`0` is treated as one attempt without
/// retries); `timeout` — the timeout of one attempt (`ENet connect + TP 00`);
/// `budget` — the window after which new attempts do not start (by default
/// 30 s). Delays between attempts — [`JOIN_RETRY_BACKOFF`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoinRetryPolicy {
    /// Total connection attempts (`0` — one, without retries).
    pub attempts: u32,
    /// Timeout of one attempt (ENet connect + `TP 00`).
    pub timeout: Duration,
    /// Total retry window; `Duration::ZERO` — no limit.
    pub budget: Duration,
}

impl Default for JoinRetryPolicy {
    fn default() -> Self {
        Self {
            attempts: DEFAULT_JOIN_RETRY_ATTEMPTS,
            timeout: DEFAULT_JOIN_RETRY_TIMEOUT,
            budget: DEFAULT_JOIN_RETRY_BUDGET,
        }
    }
}

impl JoinRetryPolicy {
    /// Delay before the next attempt after `failures` failures.
    pub fn backoff_after(failures: u32) -> Duration {
        if failures == 0 {
            return Duration::ZERO;
        }
        let index = (failures - 1) as usize;
        JOIN_RETRY_BACKOFF.get(index).copied().unwrap_or_else(|| {
            *JOIN_RETRY_BACKOFF
                .last()
                .expect("непустая таблица задержек")
        })
    }

    /// Total attempts, where `0` = "one, without retries".
    pub fn total_attempts(self) -> u32 {
        self.attempts.max(1)
    }
}

/// First-connection progress — for the UI status line and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinProgress {
    /// The next attempt `attempt` out of `total` (the session is warming up).
    Attempt {
        /// Attempt number (1-based).
        attempt: u32,
        /// Total attempts by the policy.
        total: u32,
    },
    /// The server rejected `data_hash` (`TP 03`, reason `GameData`) — the client
    /// reconnects with the fallback hash (`MAX.RES` only).
    FallbackDataHash {
        /// Hash variant number (1-based) currently being connected with.
        hash: u32,
        /// How many variants in total.
        hashes: u32,
    },
}

impl JoinProgress {
    /// Status line for the window/menu (English — like the whole original UI).
    pub fn status_text(self) -> String {
        match self {
            Self::Attempt { attempt, total } => {
                format!("Session warming up - attempt {attempt}/{total}")
            }
            Self::FallbackDataHash { hash, hashes } => format!(
                "Server expects the MAX.RES-only data_hash - reconnecting (hash {hash}/{hashes})"
            ),
        }
    }
}

/// Error of one connection attempt (Horizon JoinGame or ENet + `TP 00`).
#[derive(Debug, thiserror::Error)]
pub enum JoinAttemptError {
    /// Horizon `JoinGame` did not answer/answered with an error.
    #[error("Horizon JoinGame: {0}")]
    Horizon(String),
    /// ENet connect / `TP 00`.
    #[error(transparent)]
    Session(#[from] SessionError),
    /// External attempt timeout ([`JoinRetryPolicy::timeout`]).
    #[error("join timed out after {0:?}")]
    Timeout(Duration),
}

impl JoinAttemptError {
    /// Whether the attempt is worth retrying: timeout/transport — yes, `TP 03` — no.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Horizon(_) | Self::Timeout(_) => true,
            Self::Session(error) => match error {
                // Version/ticket/data and a broken TP 00 — a server response, retrying
                // will change nothing.
                SessionError::Handshake(_) | SessionError::Closed | SessionError::Wire(_) => false,
                // Connect/handshake timeout, disconnect, ENet, DNS — transport.
                SessionError::Timeout { .. }
                | SessionError::Disconnected { .. }
                | SessionError::Enet(_)
                | SessionError::Resolution { .. } => true,
            },
        }
    }

    /// `TP 03` with `reason = GameData` (the server expects a different `data_hash`).
    pub fn is_game_data_reject(&self) -> bool {
        matches!(
            self,
            Self::Session(SessionError::Handshake(HandshakeError::Rejected {
                reason: RejectReason::GameData,
                ..
            }))
        )
    }
}

/// Frame sink of the network loop.
///
/// The library knows nothing about SDL: the binary behind the `sdl` feature passes
/// a wrapper over [`max_render::SdlWindow`], tests — a frame counter. `false`
/// means "close the window" and finish the session correctly.
///
/// Stage C §4.2: after the lobby the match is an [`App<NetworkDispatcher>`], so the
/// frame receives the **network** application — the interactive client (`--ui`)
/// handles the mouse right here: unit selection and orders live in
/// [`crate::hud::HudState`] (outside `GameState`), and the assembled packets
/// `38`/`08`/`18` are taken and sent by [`App::flush_hud_orders`] /
/// [`App::broadcast_outgoing`].
///
/// SDL/UI Stage C1: the sink is split into the two hooks of the shared session step
/// ([`crate::session::SessionFrame`]): input polling and drawing. The step — and
/// therefore `poll input → order → tick → render` — is the same for a guest and for
/// the host; only the sink (a window, a QA frame, `None` for a headless host)
/// differs.
pub trait FrameSink {
    /// Phase 1 of the session step: polls this frame's input and feeds it to the
    /// session input (`ui::handle_session_input`). `false` — leave the session.
    fn poll_input(&mut self, app: &mut App<NetworkDispatcher>) -> bool;

    /// Phase 4 of the session step: draws the frame. `false` — the window is gone.
    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool;

    /// Presentation-only frame while a barrier waits for the peers.
    ///
    /// The lockstep driver is blocked at `wait_barrier` between two session steps;
    /// a windowed client must keep painting (and keep its panel-open animation
    /// running) instead of freezing on the last frame. The default renders the
    /// current state, which is enough for a sink without an animation; the UI sink
    /// overrides it to advance the presentation clock and pump the window queue.
    /// `false` — the window is gone.
    fn wait_frame(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        self.render(app)
    }

    /// One frame of a network start phase (mobilization / landing site), drawn by
    /// a windowed sink. `false` — the window was closed.
    ///
    /// The default confirms the default screens and returns: a headless run, a
    /// frame counter sink and the window-only sink have no start-phase UI and must
    /// not block the match on a screen nobody can see. The UI session sink
    /// overrides it with the real `CargoMenu`/landing screens and their input.
    fn mission_setup_frame(
        &mut self,
        _app: &mut App<NetworkDispatcher>,
        flow: &mut crate::pregame::PreGameFlow,
    ) -> bool {
        self::landing::auto_confirm(flow);
        true
    }

    /// One frame of a network start phase after the local screens are confirmed
    /// while the peers' packet 12 is still missing.
    ///
    /// The phase owns that wait (it polls the transport in the same loop), so the
    /// sink only has to keep the window alive: `poll_input` must keep the message
    /// queue running and the drawing must stay on screen. A client that stops here
    /// freezes on the landing map until the other player confirms, which reads as
    /// "the match hung at the landing site".
    ///
    /// The default — a headless run or a sink without a start-phase UI — has nothing
    /// to keep alive. `false` — the window is gone.
    fn mission_setup_wait_frame(
        &mut self,
        _app: &mut App<NetworkDispatcher>,
        _flow: &crate::pregame::PreGameFlow,
    ) -> bool {
        true
    }

    /// The match is over: shows the victory/defeat screen and lets the player close it.
    ///
    /// Called once by `net::landing::run_client_session` after the game loop returns,
    /// while the application still holds the final state (`WinLoss_EvaluateStatus` of
    /// the round that closed the match). A windowed client paints the same
    /// `menu_draw_game_over_screen` table a local match does, with its own team's
    /// place: 1st is a victory, the other places are a defeat.
    ///
    /// The default (a headless run, a frame-count sink) shows nothing — those drivers
    /// have no player to show it to. `false` — the window is gone; the caller returns
    /// the report anyway.
    fn session_over(&mut self, _app: &mut App<NetworkDispatcher>) -> bool {
        true
    }

    /// First-connection status (retry/fallback `data_hash`).
    ///
    /// Called before the first match frame, while `SessionHandle::start`
    /// is repeated. `false` means "close the window"; by default — no-op,
    /// so the headless smoke and test sinks change nothing.
    fn join_status(&mut self, _message: &str) -> bool {
        true
    }
}

/// Adapter from the public [`FrameSink`] to the dispatcher-generic session frame
/// ([`crate::session::SessionFrame`]).
///
/// A headless run (the host and a headless guest) has no sink: the adapter then
/// behaves like [`crate::session::HeadlessFrame`].
struct SinkFrame<'a, 'b> {
    sink: &'a mut Option<&'b mut dyn FrameSink>,
}

impl crate::session::SessionFrame<NetworkDispatcher> for SinkFrame<'_, '_> {
    fn poll_input(&mut self, app: &mut App<NetworkDispatcher>, _dt: f32) -> bool {
        match self.sink.as_deref_mut() {
            Some(sink) => sink.poll_input(app),
            None => true,
        }
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        match self.sink.as_deref_mut() {
            Some(sink) => sink.render(app),
            None => true,
        }
    }
}

/// Result of the network run (`--connect`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkReport {
    /// Session `game_id`.
    pub game_id: String,
    /// `TP 00` passed.
    pub handshake: bool,
    /// The lobby reached packet 34.
    pub lobby_complete: bool,
    /// Local team (slot from [`AppConfig::team_slot`]).
    pub local_team: TeamId,
    /// How many simulation ticks were run.
    pub ticks: u64,
    /// How many commands were applied.
    pub commands_applied: u64,
    /// How many turns were closed by barrier 52.
    pub turns_finished: u32,
    /// How many times the barrier did not wait for the peers.
    pub barrier_timeouts: u32,
    /// Turns whose packet-45 CRC did not match every peer (`0` — no desync).
    pub desyncs: u32,
    /// How many times the transport was restored after a disconnect.
    pub reconnects: u32,
    /// H4 `host_timeout` detections (the host authority went silent).
    pub host_timeouts: u32,
    /// H4 host migrations that completed a takeover (epoch advanced).
    pub migrations: u32,
    /// Host-authoritative team eliminations applied in this run (H4).
    pub eliminations: u32,
    /// How many reconnect attempts were made in total.
    pub reconnect_attempts: u32,
    /// The transport was restored, but the match could not be continued (e.g.
    /// attempts exhausted/reconnect disabled). `false` after a successful
    /// resume-54 — the run continued.
    pub reconnect_pending_state: bool,
    /// `data_hash` the server accepted the client with (hex; 64 characters — a server
    /// without `PATCHES.RES`, 128 — full).
    pub data_hash: String,
    /// How many first-connection attempts (`Create game → Join → start`)
    /// were needed; `1` — the session was already ready.
    pub join_attempts: u32,
    /// Barrier packets the local FSM emitted (`PLAN-host-mode.md` §5 H3 gate (b)).
    pub sent: PacketHistogram,
    /// Barrier packets the transport delivered.
    pub received: PacketHistogram,
    /// H5: desync audit rounds (23/24/49) of this run.
    pub audits: Vec<DesyncAudit>,
    /// Digest of the final state (per client: it carries the local view fields).
    pub digest: AppDigest,
    /// The same state projected onto the values every client shares — the
    /// cross-client (host vs guest) gate digest.
    pub shared: SharedDigest,
}

/// Connects to Horizon and joins the game (`Hello` → `JoinGame`).
///
/// Returns [`GameJoined`]: the UDP session address, ticket and `game_id`.
pub async fn connect_horizon(
    config: &AppConfig,
    game_id: &str,
    password: Option<&str>,
) -> Result<GameJoined> {
    let mut client = HorizonClient::connect(&config.horizon_host, config.horizon_port)
        .await
        .with_context(|| {
            format!(
                "Horizon gRPC {}:{} недоступен",
                config.horizon_host, config.horizon_port
            )
        })?;

    client
        .hello(HORIZON_PROTOCOL_VERSION, CLIENT_NAME)
        .await
        .context("Horizon Hello")?;

    let joined = client
        .join_game(game_id, password)
        .await
        .with_context(|| format!("Horizon JoinGame({game_id})"))?;

    tracing::info!(
        "Horizon: игра {game_id} → UDP {}:{} (ticket {})",
        joined.host,
        joined.port,
        joined.ticket.kind_short()
    );

    Ok(joined)
}

// ---------------------------------------------------------------------------
// H3: the generic lockstep driver over a transport (`PLAN-host-mode.md` §5 H3)
// ---------------------------------------------------------------------------

// Network driver surface (stage C §4.2): the barrier FSM, the session pump and
// the lockstep loop live on `App<NetworkDispatcher>`, which owns the universe and
// the transport policy. The lobby stays on `App<LocalDispatcher>` (§4.3).
impl App<NetworkDispatcher> {
    // — the barrier FSM steps through the facade (stage C §4.4, A1) —
    //
    // A1: the counter step is the facade passthrough, the FSM record is a clean call
    // on the dispatcher (`record_*`). Splitting the two avoids the double `&mut`
    // borrow `universe.dispatcher_mut().begin(&mut universe)`; the packets, counters,
    // phases and timings are exactly the legacy `NetworkDispatcher::begin/end/crc`.
}

#[cfg(test)]
#[path = "net_tests.rs"]
mod tests;
