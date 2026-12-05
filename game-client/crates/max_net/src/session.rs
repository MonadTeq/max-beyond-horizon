//! UDP session with the headless server (ENet channel 0 handshake + channel 1
//! game protocol).
//!
//! # Flow
//!
//! 1. [`Session::connect`] resolves the host, creates a client ENet host with
//!    two channels, calls `enet_host_connect` and waits for
//!    `ENET_EVENT_TYPE_CONNECT` (up to [`SessionConfig::connect_timeout`]).
//! 2. Both sides send `TP 00` on channel 0; the client validates the server's
//!    copy (`docs/protocol.md` §7). A mismatch sends `TP 03` and drops the
//!    link; a server `TP 03` becomes [`SessionError::Handshake`].
//! 3. [`SessionHandle::start`] moves the session into a tokio task with a
//!    command/event channel pair. Incoming APPL frames are decoded into
//!    [`Packet`]s, malformed frames are reported and ignored (the C++ server
//!    does the same), and barrier packets (00/45/52) are retransmitted every
//!    3 s with a 30 s timeout.
//!
//! The ENet host is serviced with a non-blocking `enet_host_service(..., 0)`
//! every [`SessionConfig::service_tick`] (10 ms, matching the C++ client),
//! so the async runtime is never blocked inside the C library.
//!
//! The dependency on max_core is intentional (read-only projection of the
//! simulation onto the wire, packets 23/45/53/54) — see
//! docs/development/PLAN-refactor.md §5.3 /
//! architect-rules.md. Do NOT add new max_core calls without revisiting the
//! decision. Calling apply_* or mutating GameState from max_net voids it.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use max_types::enums::TeamClan;
use max_types::input::Command;
use max_types::team::TeamId;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::enet::{
    self, EnetError, EventKind, Host, Peer, CHANNEL_APPL, CHANNEL_COUNT, CHANNEL_TP,
};
use crate::handshake::{
    DataHash, Handshake, HandshakeError, Reject, RejectReason, TransportPacket,
    DEFAULT_GAME_VERSION,
};
use crate::horizon::GameJoined;
use crate::wire::{Packet, WireError, MAX_PACKET_SIZE};

/// Default time allowed for the ENet connect handshake.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default time allowed for the TP 00/TP 03 exchange.
pub const DEFAULT_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Default ENet service cadence (C++ client: 10 ms).
pub const DEFAULT_SERVICE_TICK: Duration = Duration::from_millis(10);
/// Default barrier retransmit period (`docs/protocol.md` §8.6).
pub const DEFAULT_BARRIER_REPEAT: Duration = Duration::from_secs(3);
/// Default barrier timeout (`docs/protocol.md` §8.6).
pub const DEFAULT_BARRIER_TIMEOUT: Duration = Duration::from_secs(30);

/// Configuration of one UDP session.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Host from `game_joined.host`.
    pub host: String,
    /// UDP port from `game_joined.port`.
    pub port: u16,
    /// Ticket from `game_joined.ticket`.
    pub ticket: String,
    /// Server build's `GAME_VERSION` (`(major<<16)|(minor<<8)|patch`).
    pub game_version: u32,
    /// `SHA256(MAX.RES) ‖ SHA256(PATCHES.RES)` of the local data files.
    pub data_hash: DataHash,
    /// Player name sent in the lobby (packet 36).
    pub player_name: String,
    /// Preferred team slot 0..=3 (packet 35).
    pub team_slot: u8,
    /// Preferred clan (packet 26).
    pub clan: TeamClan,
    /// ENet connect timeout.
    pub connect_timeout: Duration,
    /// TP 00/TP 03 timeout.
    pub handshake_timeout: Duration,
    /// ENet service cadence.
    pub service_tick: Duration,
    /// Barrier retransmit period.
    pub barrier_repeat: Duration,
    /// Barrier timeout.
    pub barrier_timeout: Duration,
}

impl SessionConfig {
    /// Builds a config with default timings and team slot 0 / random clan.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        ticket: impl Into<String>,
        data_hash: DataHash,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            ticket: ticket.into(),
            game_version: DEFAULT_GAME_VERSION,
            data_hash,
            player_name: "max_net".to_string(),
            team_slot: 0,
            clan: TeamClan::Random,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            service_tick: DEFAULT_SERVICE_TICK,
            barrier_repeat: DEFAULT_BARRIER_REPEAT,
            barrier_timeout: DEFAULT_BARRIER_TIMEOUT,
        }
    }

    /// Builds a config from a Horizon [`GameJoined`] response.
    pub fn from_joined(joined: &GameJoined, data_hash: DataHash) -> Self {
        Self::new(
            joined.host.clone(),
            joined.port,
            joined.ticket.value.clone(),
            data_hash,
        )
    }

    /// Sets the server's `GAME_VERSION`.
    pub fn with_game_version(mut self, game_version: u32) -> Self {
        self.game_version = game_version;
        self
    }

    /// Sets the player name / team slot / clan used by the lobby phase.
    pub fn with_player(mut self, name: impl Into<String>, team_slot: u8, clan: TeamClan) -> Self {
        self.player_name = name.into();
        self.team_slot = team_slot;
        self.clan = clan;
        self
    }
}

/// Session failures.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// ENet-level failure.
    #[error(transparent)]
    Enet(#[from] EnetError),
    /// Channel-0 handshake failure.
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    /// Malformed game packet (only fatal while sending).
    #[error(transparent)]
    Wire(#[from] WireError),
    /// Host name could not be resolved to an IPv4 address.
    #[error("cannot resolve {host}:{port} to IPv4: {reason}")]
    Resolution {
        /// Host that failed to resolve.
        host: String,
        /// Port that was queried.
        port: u16,
        /// OS/dialer message.
        reason: String,
    },
    /// A stage exceeded its timeout.
    #[error("{stage} timed out after {timeout:?}")]
    Timeout {
        /// Stage name (`"connect"`, `"handshake"`, ...).
        stage: &'static str,
        /// Configured timeout.
        timeout: Duration,
    },
    /// The peer disconnected during a stage.
    #[error("disconnected during {stage}")]
    Disconnected {
        /// Stage name.
        stage: &'static str,
    },
    /// The session task/handle was closed.
    #[error("session channel is closed")]
    Closed,
}

/// Event delivered to the application by [`SessionHandle`].
#[derive(Debug)]
pub enum SessionEvent {
    /// TP 00 exchange succeeded; APPL packets are now accepted.
    HandshakeOk,
    /// A decoded game/lobby packet.
    ///
    /// The ENet sender is deliberately not part of the event: in the star
    /// topology relayed copies arrive from the server, so a command's team can
    /// only come from its payload ([`payload_team`]).
    Packet(Packet),
    /// A tracked barrier is due for retransmission.
    BarrierDue {
        /// Packet to resend.
        packet: Box<Packet>,
        /// Retransmission number (1 = first repeat).
        attempt: u32,
    },
    /// A tracked barrier waited longer than the configured timeout.
    BarrierTimeout {
        /// Barrier packet that timed out.
        packet: Box<Packet>,
    },
    /// The server rejected the handshake (`TP 03`).
    HandshakeRejected {
        /// Reject reason.
        reason: RejectReason,
        /// Diagnostic text.
        reason_text: String,
    },
    /// The peer disconnected (ENet event).
    Disconnected,
    /// A channel-1 frame failed to decode; ignored like the C++ receiver.
    Malformed {
        /// Decode error.
        error: WireError,
    },
    /// Fatal session error; the task stops after this event.
    Error(SessionError),
}

/// Commands accepted by a running [`SessionHandle`].
#[derive(Debug)]
pub enum SessionCommand {
    /// Encode and send an APPL packet on channel 1.
    ///
    /// Barrier packets (00/45/52) are also registered for retransmission. A
    /// caller that repeats an already tracked barrier itself must use
    /// [`SessionCommand::SendUntracked`] instead, otherwise every repeat adds
    /// another tracker entry (`docs/barrier-flow.md` §6.8).
    Send(Packet),
    /// Encode and send an APPL packet **without** registering it for
    /// retransmission.
    ///
    /// Used for repeats of a barrier that is already tracked: the tracker keeps
    /// exactly one entry per barrier instead of one per retransmit.
    SendUntracked(Packet),
    /// Send an already encoded transport frame (packets 55/56) on channel 1.
    SendFrame(Vec<u8>),
    /// Stop retransmitting tracked barriers (e.g. the turn completed).
    ClearBarriers,
    /// Disconnect and stop the task.
    Disconnect,
}

/// Barrier packets retransmitted by the session (00 turn, 45 CRC, 52 end-turn).
///
/// The per-frame barrier 01 is sent by the game loop every tick and is
/// deliberately not tracked here.
fn is_tracked_barrier(packet: &Packet) -> bool {
    matches!(
        packet,
        Packet::Command(
            Command::TurnBarrier(_) | Command::CrcBarrier(_) | Command::EndTurnBarrier(_)
        )
    )
}

/// Team that owns a barrier/command packet — **always from the payload**.
///
/// In the star topology a relayed packet reaches the client from the server,
/// so the ENet source address of a packet says nothing about the team that
/// produced it: `Remote_GetSenderTeam` would report -1. Every barrier handler
/// (`apply_packet_00/52/45`, `Remote_ReceiveNetPacket_00/52/45`) therefore
/// reads the `team u16` field of the payload instead. This helper exposes the
/// same rule for diagnostics and tests.
///
/// Returns `None` for packets without a team field (lobby/audit frames,
/// chat carries a sender rather than an owner, …).
pub fn payload_team(packet: &Packet) -> Option<TeamId> {
    match packet {
        Packet::Command(Command::TurnBarrier(p)) => Some(p.team),
        Packet::Command(Command::EndTurnBarrier(p)) => Some(p.team),
        Packet::Command(Command::CrcBarrier(p)) => Some(p.team),
        Packet::Command(Command::FrameBarrier(p)) => Some(p.team),
        Packet::Command(Command::FinishedTurn(p)) => Some(p.team),
        Packet::Command(Command::ComplexSummary(p)) => Some(p.team),
        Packet::StateSync(p) => Some(p.team),
        Packet::Desync { team, .. } => Some(*team),
        _ => None,
    }
}

/// Should `Send`/`SendUntracked` register the packet in
/// [`BarrierTracker`]?
///
/// `SendUntracked` is `tracked = false`: repeating an already tracked barrier
/// does not create a second entry (otherwise every retransmit would add a new
/// one and the number of concurrent repeats would grow without bound).
fn records_barrier(tracked: bool, packet: &Packet) -> bool {
    tracked && is_tracked_barrier(packet)
}

/// Parses a host string that may already be an IPv4 literal.
pub fn parse_ipv4(value: &str) -> Option<Ipv4Addr> {
    value.parse::<Ipv4Addr>().ok()
}

/// Converts an IPv4 address into [`IpAddr`] (convenience for callers).
pub const fn ip_addr(ip: Ipv4Addr) -> IpAddr {
    IpAddr::V4(ip)
}

// The `session` body is split by concern into private child modules
// (HR-2.2); their items are re-exported below, so the
// `crate::session::*` paths are unchanged.
mod barrier;
mod handle;
mod projection;
mod transport;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::barrier::{BarrierAction, BarrierTiming, BarrierTracker};
pub use self::handle::SessionHandle;
pub use self::projection::{complex_summary_for, crc_barrier_for};
pub use self::transport::Session;

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
