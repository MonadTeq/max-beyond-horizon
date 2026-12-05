//! ENet **server** transport for the P2P host mode (`PLAN-host-mode.md` §5 H1).
//!
//! The host is the session authority of the star topology: every guest
//! connects to it and every application frame a guest produces is relayed to
//! the other guests. This module is **transport only** — it treats an APPL
//! payload as an opaque [`Packet`] envelope for [`HostEventKind::Packet`] and
//! never interprets a command. All game policy (lobby authority, barriers,
//! quorum, takeover) lives in `max_app::host` (H2–H4).
//!
//! # Responsibilities (H1)
//!
//! 1. **Accept loop.** [`HostSession`] binds the ENet server host
//!    ([`Host::server`], `enet.rs:292`) and services it every 10 ms, the same
//!    cadence as the C++ `TransportUdpDefault_ServerFunction`
//!    (`transport_udp_default.cpp:972-1042`) and the client loop in
//!    [`crate::session`] (`session.rs:529-545`).
//! 2. **Per-peer `TP 00`/`TP 03`.** On `ENET_EVENT_TYPE_CONNECT` the host
//!    immediately sends its `TP 00` (`protocol.md` §7); the guest's copy is
//!    validated against [`HostConfig::game_version`] and
//!    [`HostConfig::data_hash`]. A mismatch is answered with `TP 03` and the
//!    link is dropped; an incoming `TP 03` drops the link as well. APPL frames
//!    from a peer that has not passed `TP 00` are dropped (`protocol.md` §7).
//! 3. **Relay (multicast-except-source).** A verified guest's APPL frame is
//!    decoded for [`HostEventKind::Packet`] and the **original bytes** are
//!    forwarded to every other verified peer in receive order — the C++
//!    `REMOTE_MULTICAST` of `remote.cpp:826-862` minus the sender. The relay
//!    is copy-forward: no re-encoding, no reordering, no dropping of valid
//!    frames, so the host's receive order is the session's global order.
//! 4. **Heartbeat (packet 55).** [`HostHeartbeat`] is a transport frame of its
//!    own, *not* a [`Packet`] variant: the host driver publishes it through
//!    [`HostHandle::publish_heartbeat`], and the transport repeats it every
//!    [`HostConfig::heartbeat`] until a new one is published. Guests receive
//!    it as an unknown APPL kind 55 (the H3 driver decodes it).
//!
//! # Boundaries
//!
//! * no `max_core` / `GameState` / `Dispatcher` imports — only `max_types`
//!   DTOs (through [`crate::wire`]) and the wire types of this module;
//! * [`crate::session`] (the guest) is untouched: a guest is an ordinary
//!   client of this server, which is why the host reuses `Host::server` and
//!   the existing `TP 00`/`TP 03` codecs;
//! * no `unsafe` in this module (the `forbid` below); ENet stays in
//!   [`crate::enet`].
//!
//! # Event stream
//!
//! [`HostEvent`] carries the peer id and one of four kinds: `Connected` (ENet
//! handshake done), `Verified` (`TP 00` accepted), `Packet` (a decoded APPL
//! frame from that peer, already relayed) and `Disconnected` (the peer left
//! the roster for any reason — ENet disconnect, bad handshake or incoming
//! `TP 03`). The id is assigned in accept order and is stable for the life of
//! the connection; the host driver keeps its own `PeerId -> player` mapping
//! (H2).

#![forbid(unsafe_code)]

use std::fmt;
use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::enet::{
    EnetError, EventKind, Host, Peer, CHANNEL_APPL, CHANNEL_COUNT, CHANNEL_TP, PEER_COUNT,
};
use crate::handshake::{
    DataHash, Handshake, HandshakeError, Reject, TransportPacket, DEFAULT_GAME_VERSION,
};
use crate::wire::{Packet, Reader, WireError, Writer, TRANSPORT_APPL_PACKET_ID};

/// Default UDP port of a manually started host (`host_port` in the C++
/// settings, `transport_udp_default.cpp:63`).
pub const DEFAULT_HOST_PORT: u16 = 31554;
/// Default logical peer limit (ENet still allocates [`PEER_COUNT`] slots).
pub const DEFAULT_MAX_PEERS: usize = PEER_COUNT;
/// Default heartbeat repeat period.
///
/// It must stay well below the H4 `host_timeout` (5–300 s, default 90 s) so a
/// guest sees several heartbeats per timeout window.
pub const DEFAULT_HEARTBEAT_PERIOD: Duration = Duration::from_secs(1);
/// APPL number of the host heartbeat (`0x50 + 55` on the wire).
pub const HOST_HEARTBEAT_PACKET_NUMBER: u8 = 55;
/// Wire type byte of the host heartbeat (`0x87`).
pub const HOST_HEARTBEAT_TYPE: u8 = TRANSPORT_APPL_PACKET_ID + HOST_HEARTBEAT_PACKET_NUMBER;
/// APPL number of the takeover negotiation (`0x50 + 56` on the wire).
pub const HOST_TAKEOVER_PACKET_NUMBER: u8 = 56;
/// Wire type byte of the takeover negotiation (`0x88`).
pub const HOST_TAKEOVER_TYPE: u8 = TRANSPORT_APPL_PACKET_ID + HOST_TAKEOVER_PACKET_NUMBER;
/// Default `host_timeout` (`PLAN-host-mode.md` §6.2): a guest that hears no
/// heartbeat for this long considers the host failed.
pub const DEFAULT_HOST_TIMEOUT: Duration = Duration::from_secs(90);
/// Minimum accepted `host_timeout`.
pub const HOST_TIMEOUT_MIN: Duration = Duration::from_secs(5);
/// Maximum accepted `host_timeout`.
pub const HOST_TIMEOUT_MAX: Duration = Duration::from_secs(300);
/// Maximum roster entries a takeover frame may carry (the four team slots).
pub const TAKEOVER_MAX_ROSTER: usize = 4;

/// Rejects a `host_timeout` outside [`HOST_TIMEOUT_MIN`]..=[`HOST_TIMEOUT_MAX`].
///
/// `host_timeout` is deliberately **not** the `elimination_timeout`
/// (`PLAN-host-mode.md` §6.2): losing the host means a pause/migration, losing a
/// guest means a `SessionPolicy` decision.
pub fn validate_host_timeout(timeout: Duration) -> Result<(), HostError> {
    if (HOST_TIMEOUT_MIN..=HOST_TIMEOUT_MAX).contains(&timeout) {
        Ok(())
    } else {
        Err(HostError::Config(
            "host_timeout must be within 5..=300 seconds",
        ))
    }
}
/// ENet service cadence of the accept loop (C++ `ServiceTickPeriod`, 10 ms).
const HOST_SERVICE_TICK: Duration = Duration::from_millis(10);
/// Depth of the command channel ([`HostHandle`] → session task).
const HOST_COMMAND_QUEUE: usize = 64;
/// Depth of the event channel (session task → [`HostHandle`]).
const HOST_EVENT_QUEUE: usize = 256;
/// How long [`HostHandle::shutdown`] waits for the session task to end.
const HOST_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
/// Wire size of an encoded [`HostHeartbeat`] (type + body): 64 bytes.
const HOST_HEARTBEAT_WIRE_LEN: usize = 64;

/// Identity of a connected peer inside one [`HostSession`].
///
/// Ids are allocated in accept order and are stable until the peer
/// disconnects. The numeric value is deliberately opaque: the host driver maps
/// it to its own player/node bookkeeping (H2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PeerId(u32);

impl PeerId {
    /// Numeric value (accept order, starting at 0).
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "peer#{}", self.0)
    }
}

/// Destination of [`HostHandle::send`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Recipient {
    /// One verified peer.
    Peer(PeerId),
    /// Every verified peer (the host itself is not a peer).
    Broadcast,
}

impl From<PeerId> for Recipient {
    fn from(peer: PeerId) -> Self {
        Self::Peer(peer)
    }
}

/// Configuration of one [`HostSession`].
///
/// The [`bind_ip`](Self::bind_ip)/[`port`](Self::port) pair is the ENet server
/// address; [`max_peers`](Self::max_peers) is the logical acceptance limit
/// (ENet always allocates [`PEER_COUNT`] slots); [`heartbeat`](Self::heartbeat)
/// is the repeat period of the last published [`HostHeartbeat`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// Local IPv4 address to bind (`ENET_HOST_ANY`/`0.0.0.0` for all
    /// interfaces, like the C++ server that must not bind one interface).
    pub bind_ip: Ipv4Addr,
    /// UDP port ([`DEFAULT_HOST_PORT`] unless configured).
    pub port: u16,
    /// `GAME_VERSION` advertised in `TP 00` (`(major<<16)|(minor<<8)|patch`).
    pub game_version: u32,
    /// `SHA256(MAX.RES) ‖ SHA256(PATCHES.RES)` of the local data files.
    pub data_hash: DataHash,
    /// Maximum number of simultaneously accepted peers (`1..=PEER_COUNT`).
    pub max_peers: usize,
    /// Heartbeat repeat period; [`Duration::ZERO`] disables the repeat (a
    /// published heartbeat is then broadcast once).
    pub heartbeat: Duration,
    /// How long a guest may hear nothing from the host before it declares the
    /// host failed (H4 migration, `PLAN-host-mode.md` §4).
    pub host_timeout: Duration,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            bind_ip: Ipv4Addr::UNSPECIFIED,
            port: DEFAULT_HOST_PORT,
            game_version: DEFAULT_GAME_VERSION,
            data_hash: DataHash {
                max_res: None,
                patches_res: None,
            },
            max_peers: DEFAULT_MAX_PEERS,
            heartbeat: DEFAULT_HEARTBEAT_PERIOD,
            host_timeout: DEFAULT_HOST_TIMEOUT,
        }
    }
}

impl HostConfig {
    /// Config bound to `bind_ip:port` with default game version, peer limit
    /// and heartbeat period.
    pub fn new(bind_ip: Ipv4Addr, port: u16, data_hash: DataHash) -> Self {
        Self {
            bind_ip,
            port,
            game_version: DEFAULT_GAME_VERSION,
            data_hash,
            max_peers: DEFAULT_MAX_PEERS,
            heartbeat: DEFAULT_HEARTBEAT_PERIOD,
            host_timeout: DEFAULT_HOST_TIMEOUT,
        }
    }

    /// Rejects values ENet or the transport cannot honour.
    fn validate(&self) -> Result<(), HostError> {
        if self.max_peers == 0 || self.max_peers > PEER_COUNT {
            return Err(HostError::Config(
                "max_peers must be within 1..=PEER_COUNT (32)",
            ));
        }
        validate_host_timeout(self.host_timeout)?;
        Ok(())
    }
}

/// Event delivered to the host driver by [`HostHandle`].
#[derive(Debug)]
pub struct HostEvent {
    /// Peer the event belongs to.
    pub peer: PeerId,
    /// What happened.
    pub kind: HostEventKind,
}

/// Kind of a [`HostEvent`].
///
/// `Packet` is not boxed on purpose: it mirrors
/// [`SessionEvent::Packet`](crate::session::SessionEvent::Packet) for the
/// unchanged guest client and the driver matches it per frame, so boxing would
/// add an allocation to every relayed packet (same trade-off the client event
/// already makes).
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum HostEventKind {
    /// The peer completed the ENet handshake (no `TP 00` yet).
    Connected,
    /// The peer's `TP 00` matched; APPL frames from it are accepted now.
    Verified,
    /// A decoded APPL frame from that peer; it has already been relayed to the
    /// other verified peers.
    Packet(Packet),
    /// The peer left the roster (ENet disconnect, rejected handshake or a
    /// `TP 03` from the peer).
    Disconnected,
}

/// Host transport failures.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// ENet-level failure (bind, service).
    #[error(transparent)]
    Enet(#[from] EnetError),
    /// The local `TP 00` could not be encoded.
    #[error(transparent)]
    Handshake(#[from] HandshakeError),
    /// A packet could not be encoded for sending.
    #[error(transparent)]
    Wire(#[from] WireError),
    /// [`HostConfig::validate`] rejected the configuration.
    #[error("invalid host config: {0}")]
    Config(&'static str),
    /// A stage exceeded its timeout.
    #[error("{stage} timed out after {timeout:?}")]
    Timeout {
        /// Stage name (`"event"`, ...).
        stage: &'static str,
        /// Configured timeout.
        timeout: Duration,
    },
    /// The session task/handle channel was closed.
    #[error("host channel is closed")]
    Closed,
}

// The `host` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::host::*` paths are
// unchanged.
mod handle;
mod heartbeat;
mod session;
mod takeover;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::handle::HostHandle;
pub use self::heartbeat::{HostHeartbeat, HostSessionPolicy};
pub(crate) use self::session::HostCommand;
pub use self::session::HostSession;
pub use self::takeover::{Takeover, TakeoverCounters, TakeoverKind, TakeoverRosterEntry};

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
