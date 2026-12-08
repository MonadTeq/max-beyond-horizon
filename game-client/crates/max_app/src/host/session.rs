//! Lobby start: slot readiness, setup, start and node assignment.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

impl HostLobby {
    /// `IsAllowedToStartGame` (`networkmenu.cpp:875-887`): every occupied jar is
    /// in use and `--min-players` READY players are present.
    pub(crate) fn is_allowed_to_start(&self) -> bool {
        if self.ready_players() < self.min_players {
            return false;
        }

        for &node in &self.team_nodes {
            if node == 0 || node == self.host_node {
                continue;
            }

            match self.peers.iter().find(|peer| peer.node == node) {
                Some(peer) if peer.ready => {}
                _ => return false,
            }
        }

        true
    }
    /// READY players including the host.
    pub(crate) fn ready_players(&self) -> usize {
        1 + self
            .peers
            .iter()
            .filter(|peer| peer.node != 0 && peer.ready)
            .count()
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
    pub fn request_start(&mut self) -> Vec<LobbyOutgoing> {
        self.start_requested = true;
        self.maybe_setup().into_iter().collect()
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
