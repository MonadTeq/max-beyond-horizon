//! The team jars and the join-list rows of the Multiplayer Setup Menu.
//!
//! Split from `networkmenu/form` under HR-2.2; behaviour-neutral.

use max_net::GameInfo;

use crate::net::DirectEndpoint;

/// What occupies a team jar (`NetworkMenu::team_nodes`/`team_jar_in_use`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamSlotKind {
    /// No node, no name: the oracle's `CH_NON_U` free jar.
    Closed,
    /// The local player (`team_nodes[i] == player_node`).
    Player,
    /// Another human (`CH_HUM_D`, a remote node above the computer range).
    Remote,
    /// A computer seat — the oracle reserves nodes `1..=4` for computers
    /// (`CH_CMP_D`, `networkmenu.cpp:1150-1154`).
    Computer,
}

/// One team jar: the slot number, the name, the clan and the occupant type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamSlot {
    /// Occupant type.
    pub kind: TeamSlotKind,
    /// Player name drawn above the jar (`team_names[i]`).
    pub name: String,
    /// Clan of the seat (`team_clans[i]`, `None` — not chosen).
    pub clan: Option<u8>,
    /// The jar is in use — `team_jar_in_use[i]`, the READY flag of packet 35.
    ///
    /// `IsAllowedToStartGame` rejects an occupied jar that is not in use
    /// (`networkmenu.cpp:875-887`); the local menu seats are always in use, a P2P
    /// guest's jar becomes in use when it sends `TeamSelect { ready: true }`.
    pub ready: bool,
}

impl TeamSlot {
    /// A free jar (`CH_NON_U`).
    pub fn closed() -> Self {
        Self {
            kind: TeamSlotKind::Closed,
            name: String::new(),
            clan: None,
            ready: false,
        }
    }

    /// The jar holds a node (`team_nodes[i] != 0`).
    pub const fn occupied(&self) -> bool {
        !matches!(self.kind, TeamSlotKind::Closed)
    }
}

/// One row of the join list — the original `Remote_Hosts` entry (packet 28/44).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbyHost {
    /// Host name drawn in the row (`NetNode::name`).
    pub name: String,
    /// Players in the party.
    pub players: u32,
    /// Players needed to start.
    pub min_players: u32,
    /// The party needs a password.
    pub locked: bool,
    /// Session id to enter (`None` — a P2P host, entered by its transport).
    pub game_id: Option<String>,
    /// Direct P2P endpoint of the host (packet-44 discovery); `None` — Horizon.
    pub endpoint: Option<DirectEndpoint>,
}

impl LobbyHost {
    /// A host row from the Horizon `ListGames` entry (the port's discovery source for
    /// the Horizon transport; the P2P equivalent is packet 44).
    pub fn from_game(game: &GameInfo) -> Self {
        Self {
            name: game.name.clone(),
            players: game.players,
            min_players: game.min_players,
            locked: game.password_protected,
            game_id: Some(game.id.clone()),
            endpoint: None,
        }
    }

    /// A host row from a packet-44 discovery answer (P2P host mode).
    pub fn from_discovered(host: &max_net::DiscoveredHost) -> Self {
        Self {
            name: if host.host_name.is_empty() {
                host.address.to_string()
            } else {
                host.host_name.clone()
            },
            players: u32::from(host.players),
            min_players: u32::from(host.min_players.max(1)),
            locked: host.locked,
            game_id: None,
            endpoint: Some(DirectEndpoint {
                host: host.address.to_string(),
                port: host.port,
            }),
        }
    }
}

/// The jar type of a node id (`Remote_SetupPlayers`: `1..=4` are computers).
pub fn slot_kind(node: u16, player_node: u16) -> TeamSlotKind {
    match node {
        0 => TeamSlotKind::Closed,
        node if node == player_node => TeamSlotKind::Player,
        1..=4 => TeamSlotKind::Computer,
        _ => TeamSlotKind::Remote,
    }
}
