//! `max_net` — networking of the Rust M.A.X. client.
//!
//! # Channels
//!
//! **Game session — ENet 1.3.18 over UDP** ([`session`], [`handshake`],
//! [`wire`], [`enet`]): channel 0 carries the `TP 00`/`TP 03` handshake,
//! channel 1 carries the lockstep game packets (`0x50 + n`, packets 00…56).
//! Both channels use `ENET_PACKET_FLAG_RELIABLE`, packets stay within 1440
//! bytes. The native host mode ([`host`]) is an ENet server that accepts the
//! guests directly; discovery ([`discovery`]) is the packet-28/44 LAN beacon.
//!
//! # Layout
//!
//! * [`wire`] — byte-accurate codecs for the game protocol
//!   (`docs/architecture/client/protocol.md`). Command packets reuse
//!   [`max_types::input`] types and convert to/from [`max_types::input::Command`];
//!   lobby/audit packets have their own DTOs.
//! * [`handshake`] — `TP 00`/`TP 03`, `SHA256(MAX.RES)‖SHA256(PATCHES.RES)`.
//! * [`session`] — ENet connect, handshake, async command/event loop, barriers.
//! * [`host`] — ENet **server** for the P2P host mode (`PLAN-host-mode.md` §5
//!   H1): accept loop, per-peer `TP 00`/`TP 03`, multicast-except-source relay,
//!   host heartbeat (packet 55). Transport only — no game policy.
//! * [`discovery`] — the packet-28/44 host discovery beacon.
//! * [`enet`] — the only `unsafe` module: a minimal wrapper over the vendored
//!   C library (see its module docs for the safety argument).
//!
//! # Safety
//!
//! ENet is a C library, so exactly one module — [`enet`] — is allowed to use
//! `unsafe` (it opts back in with `#![allow(unsafe_code)]`). Every other module,
//! including the host transport, is covered by the crate-level `deny` below and
//! by its own `#![forbid(unsafe_code)]`.

#![deny(unsafe_code)]

pub mod discovery;
pub mod enet;
pub mod handshake;
pub mod host;
pub mod net_stats;
pub mod session;
pub mod wire;

pub use discovery::{
    discover, encode_query, encode_reply, DiscoveredHost, DiscoveryServer, DiscoveryStatus,
    DEFAULT_DISCOVERY_PORT, DEFAULT_DISCOVERY_TIMEOUT,
};
pub use handshake::{
    DataHash, Handshake, HandshakeError, Reject, RejectReason, TransportPacket,
    DEFAULT_GAME_VERSION, ENET_VERSION as PROTOCOL_ENET_VERSION, PROTOCOL_VERSION,
};
pub use host::{
    validate_host_timeout, HostConfig, HostError, HostEvent, HostEventKind, HostHandle,
    HostHeartbeat, HostSession, HostSessionPolicy, PeerId, Recipient, Takeover, TakeoverCounters,
    TakeoverKind, TakeoverRosterEntry, DEFAULT_HEARTBEAT_PERIOD, DEFAULT_HOST_PORT,
    DEFAULT_HOST_TIMEOUT, DEFAULT_MAX_PEERS, HOST_HEARTBEAT_PACKET_NUMBER, HOST_HEARTBEAT_TYPE,
    HOST_TAKEOVER_PACKET_NUMBER, HOST_TAKEOVER_TYPE, HOST_TIMEOUT_MAX, HOST_TIMEOUT_MIN,
    TAKEOVER_MAX_ROSTER,
};
pub use session::{
    complex_summary_for, crc_barrier_for, payload_team, BarrierAction, BarrierTiming,
    BarrierTracker, Session, SessionCommand, SessionConfig, SessionError, SessionEvent,
    SessionHandle,
};
pub use wire::{
    decode_network_command, decode_remote_command, encode_network_command, encode_remote_command,
    state_sync_for, GameOptions, LobbyGameSettings, LobbyPacket, LobbyWelcome, NetAddress, NetNode,
    Packet, Reader, ResearchTopicWire, SaveRequest, StateSync, StateSyncTail, UnitState, WireError,
    WireName, WireResult, Writer, STATE_SYNC_UNITS_PER_PACKET,
};
