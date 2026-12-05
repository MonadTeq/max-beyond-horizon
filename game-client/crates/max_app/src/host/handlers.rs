//! Lobby packet and peer handling: verification, join, leave and team notes.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

impl HostLobby {
    /// Registers a verified transport peer (H1 `HostEventKind::Verified`).
    ///
    /// No packet is produced: the guest starts the sequence with packet 28.
    pub fn on_verified(&mut self, peer: u32) {
        if self.peers.iter().any(|entry| entry.id == peer) {
            return;
        }

        self.peers.push(LobbyPeer {
            id: peer,
            node: 0,
            name: WireName::EMPTY,
            team_slot: None,
            ready: false,
        });

        tracing::info!("host-lobby: #{peer} подтвердил TP 00 (верифицирован)");
    }
    /// Processes an APPL packet of one verified peer.
    pub fn on_packet(&mut self, peer: u32, packet: &Packet) -> Vec<LobbyOutgoing> {
        let Packet::Lobby(lobby) = packet else {
            tracing::trace!("host-lobby: APPL #{peer} — не лобби-пакет");
            return Vec::new();
        };

        if self.peer_index(peer).is_none() {
            tracing::warn!("host-lobby: лобби-пакет от неверифицированного #{peer} проигнорирован");
            return Vec::new();
        }

        match lobby {
            LobbyPacket::EnterLobby { .. } => self.answer_entry(peer),
            LobbyPacket::Register { host_node } => self.register(peer, *host_node),
            LobbyPacket::PlayerName {
                player_node,
                player_name,
            } => {
                self.note_player_name(*player_node, player_name);
                Vec::new()
            }
            LobbyPacket::TeamSelect {
                host_node,
                player_node,
                team_slot,
                ready,
                team_name,
            } => self.note_team_select(
                peer,
                *host_node,
                *player_node,
                *team_slot,
                *ready,
                team_name,
            ),
            LobbyPacket::Clan { team, clan } => {
                self.note_clan(*team, *clan);
                Vec::new()
            }
            LobbyPacket::SetupAck { host_node } => self.note_setup_ack(peer, *host_node),
            LobbyPacket::HostLeft { node } => self.note_host_left(peer, *node),
            LobbyPacket::Chat { text, .. } => {
                tracing::info!("host-lobby: чат: {text}");
                Vec::new()
            }
            other => {
                tracing::debug!("host-lobby: пакет {other:?} проигнорирован");
                Vec::new()
            }
        }
    }
    /// Removes a peer that left, clearing its team slot and pending ack.
    pub fn on_disconnect(&mut self, peer: u32) -> Vec<LobbyOutgoing> {
        let Some(index) = self.peer_index(peer) else {
            return Vec::new();
        };
        let entry = self.peers.remove(index);

        if entry.node != 0 {
            self.clear_slot(entry.node);
            tracing::warn!("host-lobby: #{peer} (node {}) покинул лобби", entry.node);
        }

        self.pending_acks.retain(|id| *id != peer);

        if self.setup_sent && !self.start_sent && self.pending_acks.is_empty() {
            return self.start();
        }

        if !self.setup_sent {
            return self.maybe_setup().into_iter().collect();
        }

        Vec::new()
    }
    /// 28 → 44 (`Remote_ReceiveNetPacket_28`): announce the host to the newcomer.
    pub(crate) fn answer_entry(&mut self, peer: u32) -> Vec<LobbyOutgoing> {
        let Some(node) = self.assign_node(peer) else {
            return Vec::new();
        };
        let announce = LobbyPacket::HostAnnounce {
            player_node: self.host_node,
            game_version: DEFAULT_GAME_VERSION,
            player_name: self.host_name.clone(),
        };

        tracing::info!(
            "host-lobby: 28 от #{peer} (node {node}) → 44 (host_node={})",
            self.host_node
        );

        vec![LobbyOutgoing {
            target: LobbyTarget::Source,
            packet: announce,
        }]
    }
    /// 29 → 47 + 30 (`Remote_ReceiveNetPacket_29`): assign the node id and send
    /// the roster/settings snapshot.
    pub(crate) fn register(&mut self, peer: u32, host_node: u16) -> Vec<LobbyOutgoing> {
        if host_node != self.host_node {
            tracing::warn!(
                "host-lobby: 29 с чужим host_node={host_node} (свой {})",
                self.host_node
            );
            return Vec::new();
        }

        let Some(node) = self.assign_node(peer) else {
            return Vec::new();
        };
        let name = self
            .peers
            .iter()
            .find(|entry| entry.id == peer)
            .map_or(WireName::EMPTY, |entry| entry.name);
        let registered = LobbyPacket::NodeRegistered {
            player_node: self.host_node,
            node: NetNode {
                entity_id: node,
                address: NetAddress::default(),
                name,
                is_host: false,
            },
        };
        let welcome = LobbyPacket::Welcome(Box::new(self.welcome(node)));

        tracing::info!("host-lobby: 29 #{peer} → node {node}; 47 (multicast) + 30 (unicast)");

        vec![
            LobbyOutgoing {
                target: LobbyTarget::Broadcast,
                packet: registered,
            },
            LobbyOutgoing {
                target: LobbyTarget::Source,
                packet: welcome,
            },
        ]
    }
    /// 36: a player name (the roster and any already assigned team name).
    pub(crate) fn note_player_name(&mut self, player_node: u16, player_name: &str) {
        let name = WireName::from(player_name);
        let mut matched = false;

        for peer in &mut self.peers {
            if peer.node == player_node {
                peer.name = name;
                matched = true;
            }
        }

        for slot in 0..MAX_PLAYERS {
            if self.team_nodes[slot] == player_node {
                self.team_names[slot] = name;
            }
        }

        if matched {
            tracing::info!("host-lobby: 36 node={player_node} имя={player_name}");
        }
    }
    /// 35: the source node leaves its previous jar and takes `team_slot`.
    pub(crate) fn note_team_select(
        &mut self,
        peer: u32,
        host_node: u16,
        player_node: u16,
        team_slot: u8,
        ready: bool,
        team_name: &str,
    ) -> Vec<LobbyOutgoing> {
        if host_node != self.host_node {
            tracing::warn!(
                "host-lobby: 35 с чужим host_node={host_node} (свой {})",
                self.host_node
            );
            return Vec::new();
        }

        let slot = usize::from(team_slot);
        if slot >= MAX_PLAYERS {
            tracing::warn!("host-lobby: 35 с недопустимым слотом {team_slot}");
            return Vec::new();
        }

        let Some(index) = self.peer_index(peer) else {
            return Vec::new();
        };
        let node = self.peers[index].node;
        if node == 0 || player_node != node {
            tracing::warn!(
                "host-lobby: 35 #{peer} node={player_node} не совпадает с назначенным {node}"
            );
            return Vec::new();
        }

        if self.setup_sent {
            tracing::warn!("host-lobby: 35 node={node} после 32 проигнорирован");
            return Vec::new();
        }

        // A slot held by another node is not stolen: C++ keeps `team_nodes`
        // consistent because clients pick a free jar (`NetworkMenu::NetSync`).
        if self.team_nodes[slot] != 0 && self.team_nodes[slot] != node {
            tracing::warn!(
                "host-lobby: 35 node={node} слот {slot} занят node {} — отклонено",
                self.team_nodes[slot]
            );
            return Vec::new();
        }

        if let Some(previous) = self.peers[index].team_slot {
            if usize::from(previous) != slot {
                self.clear_slot(node);
            }
        }

        self.team_nodes[slot] = node;
        self.team_names[slot] = WireName::from(team_name);
        self.peers[index].team_slot = Some(team_slot);
        self.peers[index].ready = ready;

        tracing::info!("host-lobby: 35 node={node} → слот {slot} ready={ready} имя={team_name}");

        self.maybe_setup().into_iter().collect()
    }
    /// 26: `Remote_ReceiveNetPacket_26` stores the clan of a team slot.
    pub(crate) fn note_clan(&mut self, team: TeamId, clan: TeamClan) {
        let slot = usize::from(team.0);
        if slot >= MAX_PLAYERS {
            tracing::warn!("host-lobby: 26 с недопустимым слотом {slot}");
            return;
        }

        self.team_clans[slot] = Some(clan);
        tracing::info!("host-lobby: 26 слот {slot} клан {clan:?}");
    }
    /// 05: a guest acknowledged `32`; the last one completes the lobby with `34`.
    pub(crate) fn note_setup_ack(&mut self, peer: u32, host_node: u16) -> Vec<LobbyOutgoing> {
        if !self.setup_sent || host_node != self.host_node {
            return Vec::new();
        }

        let Some(index) = self.pending_acks.iter().position(|id| *id == peer) else {
            tracing::debug!("host-lobby: повторный 05 от #{peer}");
            return Vec::new();
        };
        self.pending_acks.remove(index);

        tracing::info!(
            "host-lobby: 05 #{peer}; ожидающих подтверждений {}",
            self.pending_acks.len()
        );

        if self.pending_acks.is_empty() {
            self.start()
        } else {
            Vec::new()
        }
    }
    /// 31: the human host left (C++ `Remote_SendNetPacket_31`); a guest sending
    /// it is treated as a leave request for its own slot.
    pub(crate) fn note_host_left(&mut self, peer: u32, node: u16) -> Vec<LobbyOutgoing> {
        let Some(index) = self.peer_index(peer) else {
            return Vec::new();
        };

        if self.peers[index].node != node {
            tracing::warn!("host-lobby: 31 node={node} от #{peer} не совпадает");
            return Vec::new();
        }

        self.on_disconnect(peer)
    }
}
