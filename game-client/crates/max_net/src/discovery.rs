//! Packet-28 UDP beacon discovery of P2P host lobbies
//! (`PLAN-host-mode.md` §5 H5, the UI task).
//!
//! # Why a second socket
//!
//! The original transport is its own UDP protocol, so the join screen broadcasts
//! `Remote_SendNetPacket_28` over the session socket and every host that is in
//! `Remote_GameState == 1 && Remote_NetworkMenu->is_host_mode` answers with
//! `Remote_SendNetPacket_44` (`remote.cpp:1062, 2921-2942, 3514-3526`). The port
//! builds the session on **ENet** (`host::HostSession`), and ENet owns its UDP
//! port: a raw packet-28 datagram sent there is not an ENet event and would never
//! reach the host lobby.
//!
//! This module therefore mirrors the oracle exchange on a **discovery port**
//! ([`DEFAULT_DISCOVERY_PORT`] = host port + 1):
//!
//! * the guest broadcasts a packet-28 frame ([`encode_query`]) to the discovery
//!   port;
//! * the host lobby answers with a packet-44 frame ([`encode_reply`]) carrying the
//!   host node, the game version and the host name — the exact fields of
//!   `Remote_SendNetPacket_44`;
//! * a BRH extension after the packet-44 body carries the values the join screen
//!   shows and the transport needs: the ENet port, the player counts, the lock
//!   flag and the party's world/seed. The oracle's row draws only the host name
//!   (`DrawJoinScreen`, `networkmenu.cpp:1179-1213`), so the extension is
//!   presentation/diagnostic data, not a change of the session protocol.
//!
//! The wire bodies are the ordinary `` [`Packet::Lobby`] `` frames, so the
//! packet-28/44 encoders are the single source of truth for both transports.
//!
//! # Boundaries
//!
//! Transport only: no game state, no `max_core` (the CI boundary lock applies),
//! no sockets in the game loop. [`DiscoveryServer`] is pumped by the host UI
//! (or by tests); [`discover`] is a bounded blocking probe of the join screen.

#![forbid(unsafe_code)]

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::handshake::DEFAULT_GAME_VERSION;
use crate::wire::{LobbyPacket, Packet};

/// Default UDP port of the packet-28 discovery beacon: one above the ENet server
/// port ([`crate::DEFAULT_HOST_PORT`]), because ENet already owns that socket.
pub const DEFAULT_DISCOVERY_PORT: u16 = crate::DEFAULT_HOST_PORT + 1;
/// How long the join screen listens for packet-44 answers.
pub const DEFAULT_DISCOVERY_TIMEOUT: Duration = Duration::from_millis(250);
/// Maximum size of a discovery datagram (a query is 3 bytes, a reply ~80).
pub const MAX_DISCOVERY_DATAGRAM: usize = 512;
/// Extension marker after the packet-44 body (`BRH1`).
pub const DISCOVERY_EXTENSION_MAGIC: [u8; 4] = *b"BRH1";
/// `min_players` reported by a plain packet-44 answer without the extension.
const DEFAULT_MIN_PLAYERS: u16 = 2;

/// Values a host advertises in its packet-44 answers.
///
/// The first four fields are the packet-44 body (`Remote_SendNetPacket_44`); the
/// rest is the BRH extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryStatus {
    /// Host node id (`NetworkMenu::player_node`).
    pub host_node: u16,
    /// Host player name.
    pub host_name: String,
    /// Server build's `GAME_VERSION` (a mismatching host is not listed).
    pub game_version: u32,
    /// UDP port of the host's ENet server.
    pub port: u16,
    /// Players in the party (the host included).
    pub players: u16,
    /// Players needed to start.
    pub min_players: u16,
    /// The party needs a password.
    pub locked: bool,
    /// `ini_world_index` of the party (`-1` — unset).
    pub world_index: i32,
    /// `LobbyGameSettings::rng_seed` of the party.
    pub rng_seed: u32,
}

impl DiscoveryStatus {
    /// Status of a host that is alone in its lobby.
    pub fn alone(host_node: u16, host_name: impl Into<String>, port: u16) -> Self {
        Self {
            host_node,
            host_name: host_name.into(),
            game_version: DEFAULT_GAME_VERSION,
            port,
            players: 1,
            min_players: DEFAULT_MIN_PLAYERS,
            locked: false,
            world_index: -1,
            rng_seed: 0,
        }
    }
}

/// A host the join screen found by its packet-44 answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHost {
    /// Source address of the datagram (the machine that answered).
    pub address: Ipv4Addr,
    /// Host node id from packet 44.
    pub host_node: u16,
    /// Host player name from packet 44.
    pub host_name: String,
    /// Game version from packet 44.
    pub game_version: u32,
    /// ENet server port (the extension; [`crate::DEFAULT_HOST_PORT`] if absent).
    pub port: u16,
    /// Players in the party.
    pub players: u16,
    /// Players needed to start.
    pub min_players: u16,
    /// The party needs a password.
    pub locked: bool,
    /// `ini_world_index` of the party (`-1` if absent).
    pub world_index: i32,
    /// `LobbyGameSettings::rng_seed` of the party.
    pub rng_seed: u32,
}

/// Encodes the packet-28 discovery query (the oracle's broadcast body).
pub fn encode_query() -> Vec<u8> {
    // `EnterLobby { node: 0 }` cannot fail to encode: the frame is 3 bytes.
    Packet::Lobby(LobbyPacket::EnterLobby { node: 0 })
        .encode()
        .unwrap_or_default()
}

/// Whether `bytes` is a packet-28 discovery query.
pub fn is_query(bytes: &[u8]) -> bool {
    matches!(
        Packet::decode(bytes),
        Ok(Packet::Lobby(LobbyPacket::EnterLobby { .. }))
    )
}

/// Encodes the packet-44 answer plus the BRH extension.
pub fn encode_reply(status: &DiscoveryStatus) -> Vec<u8> {
    let announce = LobbyPacket::HostAnnounce {
        player_node: status.host_node,
        game_version: status.game_version,
        player_name: status.host_name.clone(),
    };
    let mut bytes = match Packet::Lobby(announce).encode() {
        Ok(bytes) => bytes,
        // The frame is a node id, a version and a bounded string: unreachable.
        Err(_) => return Vec::new(),
    };
    bytes.extend_from_slice(&DISCOVERY_EXTENSION_MAGIC);
    bytes.extend_from_slice(&status.port.to_le_bytes());
    bytes.extend_from_slice(&status.players.to_le_bytes());
    bytes.extend_from_slice(&status.min_players.to_le_bytes());
    bytes.push(u8::from(status.locked));
    bytes.extend_from_slice(&status.world_index.to_le_bytes());
    bytes.extend_from_slice(&status.rng_seed.to_le_bytes());
    bytes
}

/// Decodes a packet-44 answer received from `address`.
///
/// A host of a different `GAME_VERSION` is rejected, exactly like
/// `Remote_ReceiveNetPacket_44` (`remote.cpp:3529-3540`). A datagram without the
/// BRH extension is accepted with defaults (the fields of a plain packet 44).
pub fn decode_reply(bytes: &[u8], address: Ipv4Addr) -> Option<DiscoveredHost> {
    let mut reader = ReplyReader::new(bytes);
    let (host_node, game_version, host_name) = reader.announce()?;
    if game_version != DEFAULT_GAME_VERSION || host_name.is_empty() {
        return None;
    }
    let extension = reader.extension();

    Some(DiscoveredHost {
        address,
        host_node,
        host_name,
        game_version,
        port: extension.map_or(crate::DEFAULT_HOST_PORT, |ext| ext.port),
        players: extension.map_or(1, |ext| ext.players),
        min_players: extension.map_or(DEFAULT_MIN_PLAYERS, |ext| ext.min_players),
        locked: extension.is_some_and(|ext| ext.locked),
        world_index: extension.map_or(-1, |ext| ext.world_index),
        rng_seed: extension.map_or(0, |ext| ext.rng_seed),
    })
}

/// Extension fields of a packet-44 answer.
#[derive(Debug, Clone, Copy)]
struct ReplyExtension {
    port: u16,
    players: u16,
    min_players: u16,
    locked: bool,
    world_index: i32,
    rng_seed: u32,
}

/// Bounds-checking decoder of the packet-44 body and the BRH extension.
struct ReplyReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ReplyReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(count)?;
        let slice = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(slice)
    }

    fn announce(&mut self) -> Option<(u16, u32, String)> {
        // Type byte of packet 44 (`TRANSPORT_APPL_PACKET_ID + 44`).
        let expected = crate::wire::TRANSPORT_APPL_PACKET_ID
            + LobbyPacket::HostAnnounce {
                player_node: 0,
                game_version: 0,
                player_name: String::new(),
            }
            .kind();
        let kind = self.take(1)?[0];
        if kind != expected {
            return None;
        }
        let host_node = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
        let game_version = u32::from_le_bytes(self.take(4)?.try_into().ok()?);
        let length = usize::try_from(u32::from_le_bytes(self.take(4)?.try_into().ok()?)).ok()?;
        if length > MAX_DISCOVERY_DATAGRAM {
            return None;
        }
        let name = self.take(length)?;
        let name = std::str::from_utf8(name).ok()?;
        // The oracle copies a C string into a `char[30]`: keep the name printable
        // and BOM-free, and refuse control bytes instead of drawing them.
        if name.chars().any(|ch| ch.is_control()) {
            return None;
        }
        Some((host_node, game_version, name.to_string()))
    }

    fn extension(&mut self) -> Option<ReplyExtension> {
        if self.bytes.get(self.offset..self.offset + 4)? != DISCOVERY_EXTENSION_MAGIC {
            return None;
        }
        self.offset += 4;
        let port = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
        let players = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
        let min_players = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
        let locked = self.take(1)?[0] != 0;
        let world_index = i32::from_le_bytes(self.take(4)?.try_into().ok()?);
        let rng_seed = u32::from_le_bytes(self.take(4)?.try_into().ok()?);
        Some(ReplyExtension {
            port,
            players,
            min_players,
            locked,
            world_index,
            rng_seed,
        })
    }
}

/// The host side of the beacon: answers packet-28 queries with its
/// [`DiscoveryStatus`].
///
/// The socket is non-blocking; the owner pumps [`Self::poll`] (the live host UI
/// does it once per frame). A bind failure is reported to the caller, which can
/// degrade to a lobby without discovery.
#[derive(Debug)]
pub struct DiscoveryServer {
    socket: UdpSocket,
    reply: Vec<u8>,
}

impl DiscoveryServer {
    /// Binds the beacon on `bind_ip:port`.
    pub fn bind(bind_ip: Ipv4Addr, port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind(SocketAddr::from((bind_ip, port)))?;
        socket.set_nonblocking(true)?;
        let status = DiscoveryStatus::alone(0, String::new(), crate::DEFAULT_HOST_PORT);
        Ok(Self {
            socket,
            reply: encode_reply(&status),
        })
    }

    /// Replaces the values the next answers carry.
    pub fn set_status(&mut self, status: &DiscoveryStatus) {
        self.reply = encode_reply(status);
    }

    /// The bound port (`0` requested — the OS choice).
    pub fn local_port(&self) -> io::Result<u16> {
        Ok(self.socket.local_addr()?.port())
    }

    /// Answers every queued query; returns how many were answered.
    pub fn poll(&mut self) -> usize {
        let mut answered = 0;
        let mut buffer = [0u8; MAX_DISCOVERY_DATAGRAM];
        loop {
            match self.socket.recv_from(&mut buffer) {
                Ok((length, from)) => {
                    if is_query(&buffer[..length]) && !self.reply.is_empty() {
                        // A lost answer is retried by the next periodic query.
                        let _ = self.socket.send_to(&self.reply, from);
                        answered += 1;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        answered
    }
}

/// Broadcasts a packet-28 query and collects packet-44 answers for `timeout`.
///
/// Targets: loopback and the broadcast address of the discovery port. A machine
/// that cannot route a broadcast simply contributes no answers; the loopback
/// probe keeps same-machine sessions (the UI integration gate) working.
pub fn discover(port: u16, timeout: Duration) -> io::Result<Vec<DiscoveredHost>> {
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)))?;
    socket.set_broadcast(true)?;
    let query = encode_query();
    let targets = [
        SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        SocketAddr::from((Ipv4Addr::BROADCAST, port)),
    ];
    let mut hosts = collect(&socket, &query, &targets, timeout)?;
    hosts.sort_by(|left, right| {
        (left.host_node, left.address, left.port).cmp(&(right.host_node, right.address, right.port))
    });
    // `Remote_ReceiveNetPacket_44` keeps one `Remote_Hosts` entry per `entity_id`:
    // a host that answers through several interfaces is still one row.
    hosts.dedup_by(|left, right| left.host_node == right.host_node);
    Ok(hosts)
}

/// Like [`discover`], but sends the query only to the given addresses (tests).
pub fn discover_on(
    port: u16,
    targets: &[Ipv4Addr],
    timeout: Duration,
) -> io::Result<Vec<DiscoveredHost>> {
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)))?;
    let query = encode_query();
    let targets: Vec<SocketAddr> = targets
        .iter()
        .map(|address| SocketAddr::from((*address, port)))
        .collect();
    collect(&socket, &query, &targets, timeout)
}

/// Sends the query to `targets` and listens for answers until the deadline.
fn collect(
    socket: &UdpSocket,
    query: &[u8],
    targets: &[SocketAddr],
    timeout: Duration,
) -> io::Result<Vec<DiscoveredHost>> {
    for target in targets {
        // A refused broadcast is not an error: the loopback probe still works.
        let _ = socket.send_to(query, target);
    }
    socket.set_read_timeout(Some(Duration::from_millis(20)))?;

    let deadline = Instant::now() + timeout;
    let mut hosts: Vec<DiscoveredHost> = Vec::new();
    let mut buffer = [0u8; MAX_DISCOVERY_DATAGRAM];
    while Instant::now() < deadline {
        match socket.recv_from(&mut buffer) {
            Ok((length, SocketAddr::V4(from))) => {
                if let Some(host) = decode_reply(&buffer[..length], *from.ip()) {
                    // One host answers once, however many interfaces the broadcast
                    // reached it through (`Remote_Hosts.Find(entity_id)`).
                    let duplicate = hosts.iter().any(|known| known.host_node == host.host_node);
                    if !duplicate {
                        hosts.push(host);
                    }
                }
            }
            Ok((_, SocketAddr::V6(_))) => {}
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(hosts)
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
