//! Lobby start: slot readiness, setup, start and node assignment.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// Reserved computer node ids: `Remote_SetupPlayers` gives the clientless range
/// `1..=4` (`remote.cpp:571`), and the Multiplayer Setup Menu draws those jars as
/// `CH_CMP_D` (`networkmenu.cpp:1150-1154`).
pub const COMPUTER_NODE_RANGE: std::ops::RangeInclusive<u16> = 1..=4;
/// Name of a computer jar (`team_names[i]` of a `CH_CMP_D` seat).
pub const COMPUTER_NAME: &str = "Computer";

/// Whether `node` is a computer seat rather than a client (`1..=4`).
pub const fn is_computer_node(node: u16) -> bool {
    node >= *COMPUTER_NODE_RANGE.start() && node <= *COMPUTER_NODE_RANGE.end()
}

impl HostLobby {
    /// `IsAllowedToStartGame` (`networkmenu.cpp:875-887`): every occupied jar is
    /// in use and `--min-players` READY players are present.
    ///
    /// A computer jar is always in use: it has no client to send packet 35, so the
    /// host drives the AI team itself. It also counts as a player for the
    /// `remote_player_count < 2` rule, exactly like
    /// [`NetworkMenuForm::is_allowed_to_start_game`].
    pub(crate) fn is_allowed_to_start(&self) -> bool {
        if self.ready_players() < self.min_players {
            return false;
        }

        for &node in &self.team_nodes {
            if node == 0 || node == self.host_node || is_computer_node(node) {
                continue;
            }

            match self.peers.iter().find(|peer| peer.node == node) {
                Some(peer) if peer.ready => {}
                _ => return false,
            }
        }

        true
    }
    /// READY players including the host and the computer jars.
    pub(crate) fn ready_players(&self) -> usize {
        1 + self
            .peers
            .iter()
            .filter(|peer| peer.node != 0 && peer.ready)
            .count()
            + self
                .team_nodes
                .iter()
                .filter(|&&node| is_computer_node(node))
                .count()
    }
    /// Number of computer jars (`CH_CMP_D` seats) in the party.
    pub fn computer_seats(&self) -> usize {
        self.team_nodes
            .iter()
            .filter(|&&node| is_computer_node(node))
            .count()
    }
    /// Adds or removes a computer in `slot` — the port extension that makes the
    /// network party reachable as "one human plus computer opponents".
    ///
    /// The oracle only offers the host's own jar (`EventSetJar`) and never fills
    /// another jar from the screen, while `Remote_SetupPlayers` maps the reserved
    /// nodes `1..=4` to `TEAM_TYPE_NONE` (`remote.cpp:582-585`). The port keeps
    /// the reserved nodes for the computer seats (the `CH_CMP_D` art already
    /// exists) and lets the host fill the free jars with them before `Start`:
    /// `1..=4` then map to [`TeamKind::Computer`](max_core::team::TeamKind) in the
    /// match (`crate::net::team_kinds_from_nodes`).
    ///
    /// Returns `false` for the host's own jar or a jar held by a human guest.
    pub fn toggle_computer(&mut self, slot: usize) -> bool {
        if slot >= MAX_PLAYERS || slot == self.host_team {
            return false;
        }

        let node = self.team_nodes[slot];

        if is_computer_node(node) {
            self.team_nodes[slot] = 0;
            self.team_names[slot] = WireName::EMPTY;
            self.team_clans[slot] = None;
            tracing::info!("host-lobby: computer seat {slot} removed");

            return true;
        }

        if node != 0 {
            return false;
        }

        let node = u16::try_from(slot + 1).unwrap_or(*COMPUTER_NODE_RANGE.end());

        self.team_nodes[slot] = node;
        self.team_names[slot] = WireName::from(COMPUTER_NAME);
        tracing::info!("host-lobby: computer seat in slot {slot} (node {node})");

        true
    }
    /// Broadcasts `32` once the READY condition holds.
    ///
    /// A manual-start lobby (the Multiplayer Setup Menu) stays quiet until the host
    /// presses `Start` ([`HostLobby::request_start`]); the automatic headless path
    /// broadcasts `32` as soon as [`HostLobby::is_allowed_to_start`] holds.
    pub(crate) fn maybe_setup(&mut self) -> Option<LobbyOutgoing> {
        if self.manual_start && !self.start_requested {
            return None;
        }
        if self.setup_sent || self.start_sent || !self.is_allowed_to_start() {
            return None;
        }

        self.setup_sent = true;
        // Only registered guests (29) are expected to acknowledge `32`: a peer
        // that is still at packet 28 has no `host_node` yet and would ignore the
        // broadcast, which must not block the lobby (C++ counts remote teams).
        self.pending_acks = self
            .peers
            .iter()
            .filter(|peer| peer.node != 0)
            .map(|peer| peer.id)
            .collect();

        tracing::info!(
            "host-lobby: READY {}/{}, игроков {} → 32 setup",
            self.ready_players(),
            self.min_players,
            self.peers.len() + 1
        );

        Some(LobbyOutgoing {
            target: LobbyTarget::Broadcast,
            packet: LobbyPacket::Setup {
                host_node: self.host_node,
            },
        })
    }
    /// `EventStart` (`networkmenu.cpp:986-990`) → `Remote_SetupConnection`:
    /// the host starts the party and the lobby broadcasts `32`.
    ///
    /// A party of the host and computer jars has no guest to acknowledge `32`
    /// (`Remote_SetupConnection` waits for `remote_player_count` packets 05, which
    /// is zero here), so `34` follows at once. The live lobby then completes in the
    /// same `Start` call instead of waiting for the 15 s guest timeout.
    pub fn request_start(&mut self) -> Vec<LobbyOutgoing> {
        self.start_requested = true;

        let mut outgoing: Vec<LobbyOutgoing> = self.maybe_setup().into_iter().collect();

        if self.setup_sent && !self.start_sent && self.pending_acks.is_empty() {
            outgoing.extend(self.start());
        }

        outgoing
    }
    /// Broadcasts `34` after every guest acknowledged `32`.
    pub(crate) fn start(&mut self) -> Vec<LobbyOutgoing> {
        if self.start_sent {
            return Vec::new();
        }
        self.start_sent = true;

        tracing::info!("host-lobby: 34 start (host_node={})", self.host_node);

        vec![LobbyOutgoing {
            target: LobbyTarget::Broadcast,
            packet: LobbyPacket::Start {
                host_node: self.host_node,
            },
        }]
    }
    pub(crate) fn peer_index(&self, peer: u32) -> Option<usize> {
        self.peers.iter().position(|entry| entry.id == peer)
    }
    /// Assigns the next node id to a peer (idempotent).
    pub(crate) fn assign_node(&mut self, peer: u32) -> Option<u16> {
        let index = self.peer_index(peer)?;
        if self.peers[index].node != 0 {
            return Some(self.peers[index].node);
        }

        let node = self.next_node;
        self.next_node = self.next_node.wrapping_add(1);
        self.peers[index].node = node;

        Some(node)
    }
    /// Frees every team slot held by `node`.
    pub(crate) fn clear_slot(&mut self, node: u16) {
        for slot in 0..MAX_PLAYERS {
            if self.team_nodes[slot] == node {
                self.team_nodes[slot] = 0;
                self.team_names[slot] = WireName::EMPTY;
                self.team_clans[slot] = None;
            }
        }
    }
    /// `NetworkMenu::EventOptions` → `Remote_SendNetPacket_37`
    /// (`remote.cpp:3287-3303`): stores the new party block and returns the
    /// broadcast the lobby must send to its guests.
    pub fn set_settings(&mut self, settings: LobbyGameSettings) -> LobbyOutgoing {
        self.settings = settings.clone();

        LobbyOutgoing {
            target: LobbyTarget::Broadcast,
            packet: LobbyPacket::HostSettings {
                player_node: self.host_node,
                settings,
            },
        }
    }

    /// Packet 30 body (`Remote_SendNetPacket_30`).
    pub(crate) fn welcome(&self, player_node: u16) -> LobbyWelcome {
        let mut nodes = Vec::with_capacity(self.peers.len() + 1);
        nodes.push(NetNode {
            entity_id: self.host_node,
            address: NetAddress::default(),
            name: WireName::from(self.host_name.as_str()),
            is_host: true,
        });
        for peer in &self.peers {
            if peer.node == 0 {
                continue;
            }
            nodes.push(NetNode {
                entity_id: peer.node,
                address: NetAddress::default(),
                name: peer.name,
                is_host: false,
            });
        }

        LobbyWelcome {
            player_node,
            host_node: self.host_node,
            team_nodes: self.team_nodes,
            team_names: self.team_names,
            nodes,
            settings: self.settings.clone(),
        }
    }
}
