//! `NetworkMenu` state: the party settings, the four team jars and the host list.
//!
//! Split from `networkmenu` under HR-2.2; behaviour-neutral.

use max_core::enums::{Planet, TeamClan};
use max_net::{CreateGameParams, LobbyGameSettings};

use super::NO_NAME;
use super::*;
use crate::net::LobbyInfo;
use crate::ui::SessionRequest;

mod slots;

pub use self::slots::{slot_kind, LobbyHost, TeamSlot, TeamSlotKind};

/// Four team jars in the original (`TRANSPORT_MAX_TEAM_COUNT`).
pub const TEAM_SLOTS: usize = 4;
/// Host rows per page (`NETWORK_MAX_HOSTS_PER_PAGE`, `networkmenu.hpp:36`).
pub const MAX_HOSTS_PER_PAGE: usize = 8;
/// Clan emblems `CLN0LOGO…CLN8LOGO` (0 — random).
pub const CLAN_COUNT: usize = 9;
/// Worlds of the original (`NETWORK_MENU_PLANET_ITEM_COUNT`).
pub const WORLD_COUNT: usize = 24;
/// Longest player name the field accepts (`TextEdit(..., 30)`).
pub const MAX_NAME_CHARS: usize = 29;
/// Longest chat line (`TextEdit(..., 120)` for control 18).
pub const MAX_CHAT_CHARS: usize = 120;

/// Which way the screen drives the lobby (`NetworkMenu::is_host_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkMenuMode {
    /// `Host Network Game` — the party settings, the jars and `Start`.
    Host,
    /// `Join Network Game` — the host list, then the joined party and `Ready`.
    Join,
}

/// Where the lobby state on the screen came from.
///
/// The screen itself is transport-agnostic; the attachment only selects the `Start`
/// gate (`NetworkMenu::is_allowed_to_start_game` vs "create the party now").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LobbyAttachment {
    /// The offline party form (the QA/golden driver): no live lobby exists, so
    /// `Start` reports that the lobby is not running. The real host screen opens
    /// as [`Self::Live`] — the lobby binds on entry, like `Remote_Lobby`.
    Party,
    /// The state is a live lobby (`HostLobby`/`LobbyInfo`, packets 28…36).
    Live,
}

/// The text field being edited (`NetworkMenu::text_edit3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkField {
    /// The player name field (control 0).
    Name,
    /// The chat input bar (control 18, entered from control 17).
    Chat,
}

/// A control of the screen under the pointer (`network_menu_controls`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkMenuAction {
    /// Control 0 — the player name field (opens the editor).
    Name,
    /// Control 1 — the clan button (`EventSelectClan`).
    Clan,
    /// Controls 2…9 — a host row of the join list (`EventTextWindow`).
    TextRow(usize),
    /// Control 10 — `Map` (`EventMapButton`).
    Map,
    /// Control 11 — `Load` (`EventLoadButton`).
    Load,
    /// Control 12 — `Scenarios` (`EventScenarioButton`).
    Scenario,
    /// Controls 13…16 — a team jar (`EventSetJar`).
    Jar(usize),
    /// Controls 17/18 — the chat button/the chat bar (`EventChat`).
    Chat,
    /// Control 19 — `Options` (`EventOptions`).
    Options,
    /// Control 20 — `Cancel` (`EventCancel`).
    Cancel,
    /// Control 21 — `?` (`EventHelp`).
    Help,
    /// Control 22 — `Ready`, join mode only (`EventReady`).
    Ready,
    /// Control 23 — `Start`, host mode only (`EventStart`).
    Start,
}

impl NetworkMenuAction {
    /// Control index of the oracle (`MENU_CONTROL_*`, `networkmenu.cpp:47-63`).
    ///
    /// The screen machine uses it as the GNW release token: a press and the release
    /// over the same control produce the same value, so the action runs on the release
    /// (`button.c:670-760`) like every other menu button of the port.
    pub const fn index(self) -> u32 {
        match self {
            Self::Name => 0,
            Self::Clan => 1,
            Self::TextRow(row) => 2 + row as u32,
            Self::Map => 10,
            Self::Load => 11,
            Self::Scenario => 12,
            Self::Jar(slot) => 13 + slot as u32,
            Self::Chat => 17,
            Self::Options => 19,
            Self::Cancel => 20,
            Self::Help => 21,
            Self::Ready => 22,
            Self::Start => 23,
        }
    }
}

/// The `NetworkMenu` screen state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkMenuForm {
    /// Host or join mode (`is_host_mode`).
    pub mode: NetworkMenuMode,
    /// Where the lobby state came from (a live lobby or the offline party form).
    pub attachment: LobbyAttachment,
    /// The player name (`player_name`, persisted in the settings by the driver).
    pub player_name: String,
    /// The clan emblem `0..CLAN_COUNT` (`player_clan`).
    pub clan: u8,
    /// The party settings — the `ini_*` block of packets 30/37.
    pub settings: LobbyGameSettings,
    /// The four jars.
    pub slots: [TeamSlot; TEAM_SLOTS],
    /// The jar of the local player (`player_team`, `-1` in the oracle — `None` here).
    pub player_team: Option<usize>,
    /// Players needed for `Start` (`--min-players`; the oracle minimum is 2).
    pub min_players: usize,
    /// The host list of the join mode (`Remote_Hosts`, up to [`MAX_HOSTS_PER_PAGE`] rows
    /// per page).
    pub hosts: Vec<LobbyHost>,
    /// The highlighted host row.
    pub selected_host: usize,
    /// The chat input bar (control 18).
    pub chat_input: String,
    /// The last received chat line (the message bar).
    pub chat_message: String,
    /// The field being edited; `None` — no editor open.
    pub field: Option<NetworkField>,
    /// The editor buffer (`text_buffer` of the C++ `TextEdit`).
    pub edit_buffer: String,
    /// The session to enter on `Ready` (join mode).
    pub request: Option<SessionRequest>,
    /// A host was joined, so the party settings and the jars are shown (`host_node`).
    pub joined: bool,
    /// `Ready` was already sent (`client_state = 2`).
    pub ready_sent: bool,
    /// The last action's message for the status line.
    pub status: String,
}

impl NetworkMenuForm {
    /// The host mode as the party definition: the player takes the first jar and the
    /// party settings are the ones the lobby advertises.
    pub fn host(name: impl Into<String>, clan: u8, settings: LobbyGameSettings) -> Self {
        let mut form = Self::empty(
            NetworkMenuMode::Host,
            LobbyAttachment::Party,
            name,
            clan,
            settings,
        );

        form.seat(0);

        form
    }

    /// The join mode: the host list, no seat until a host is joined.
    pub fn join(name: impl Into<String>, clan: u8, settings: LobbyGameSettings) -> Self {
        Self::empty(
            NetworkMenuMode::Join,
            LobbyAttachment::Party,
            name,
            clan,
            settings,
        )
    }

    fn empty(
        mode: NetworkMenuMode,
        attachment: LobbyAttachment,
        name: impl Into<String>,
        clan: u8,
        settings: LobbyGameSettings,
    ) -> Self {
        let name = name.into();

        Self {
            mode,
            attachment,
            player_name: if name.trim().is_empty() {
                NO_NAME.to_string()
            } else {
                name
            },
            clan: clan.min((CLAN_COUNT - 1) as u8),
            settings,
            slots: std::array::from_fn(|_| TeamSlot::closed()),
            player_team: None,
            min_players: 2,
            hosts: Vec::new(),
            selected_host: 0,
            chat_input: String::new(),
            chat_message: String::new(),
            field: None,
            edit_buffer: String::new(),
            request: None,
            joined: false,
            ready_sent: false,
            status: String::new(),
        }
    }

    /// Projection of a live P2P host lobby (`HostLobby::status`/`roster`) over the screen.
    ///
    /// The roster is the one the host advertises in packet 30 (`team_nodes`/
    /// `team_names`), and the settings are the packet-30 `LobbyGameSettings` block, so the
    /// host screen and the guest screen of the same session show identical party values.
    pub fn from_host_lobby(
        lobby: &crate::host::HostLobby,
        name: impl Into<String>,
        clan: u8,
    ) -> Self {
        let roster = lobby.roster();
        let host_node = lobby.host_node();
        let mut form = Self::empty(
            NetworkMenuMode::Host,
            LobbyAttachment::Live,
            name,
            clan,
            lobby.settings().clone(),
        );
        let clan = form.clan;
        let ready = lobby.roster_ready();

        for (slot, (node, team_name)) in roster.iter().enumerate() {
            form.slots[slot] = TeamSlot {
                kind: slot_kind(*node, host_node),
                name: team_name.as_str().into_owned(),
                clan: Some(clan),
                ready: ready[slot],
            };
        }
        form.player_team = Some(lobby.host_team());
        form.min_players = lobby.min_players();

        form
    }

    /// Projection of the guest's [`LobbyInfo`] (packet 30) over the screen.
    pub fn from_lobby_info(info: &LobbyInfo, name: impl Into<String>, clan: u8) -> Self {
        let settings = info.settings.clone().unwrap_or_else(default_party_settings);
        let mut form = Self::empty(
            NetworkMenuMode::Join,
            LobbyAttachment::Live,
            name,
            clan,
            settings,
        );
        let clan = form.clan;

        for (slot, node) in info.team_nodes.iter().enumerate() {
            form.slots[slot] = TeamSlot {
                kind: slot_kind(*node, info.player_node),
                name: info.team_names[slot].as_str().into_owned(),
                clan: Some(clan),
                // The guest received the party roster in packet 30: every occupied
                // jar of it is in use (the READY flags travel with packet 35).
                ready: *node != 0,
            };

            if *node != 0 && *node == info.player_node {
                form.player_team = Some(slot);
            }
        }
        // A guest is already in the party: the lobby state replaced the host list.
        form.joined = true;
        if let Some(slot) = form.player_team {
            if form.slots[slot].name.is_empty() {
                form.slots[slot].name = form.player_name.clone();
            }
        }

        form
    }

    /// `true` when the party view (settings window + jars) replaces the host list —
    /// `DrawScreen`'s `is_host_mode || host_node`.
    pub fn shows_party(&self) -> bool {
        self.mode == NetworkMenuMode::Host || self.joined
    }

    /// Occupied jars (`remote_player_count`).
    pub fn seats(&self) -> usize {
        self.slots.iter().filter(|slot| slot.occupied()).count()
    }

    /// The oracle `IsAllowedToStartGame` (`networkmenu.cpp:875-887`): a seat of our
    /// own, at least two players and every occupied jar in use.
    ///
    /// The original rejects an occupied jar whose node is not "in use"
    /// (`team_nodes[i] && !team_jar_in_use[i]`, `networkmenu.cpp:880-884`); the
    /// local menu seats set both flags together ([`Self::seat`]), a live P2P lobby
    /// takes the flag from the guest's packet-35 READY. A computer jar has no
    /// client to send READY and is always "in use" (`CH_CMP_D` the host drives),
    /// so it counts as a second player too.
    pub fn is_allowed_to_start_game(&self) -> bool {
        self.player_team.is_some()
            && self.seats() >= self.min_players.max(2)
            && self
                .slots
                .iter()
                .all(|slot| !slot.occupied() || slot.ready || slot.kind == TeamSlotKind::Computer)
    }

    /// `Start` is enabled only when the oracle gate holds, in both lobby phases.
    ///
    /// A solo host is rejected: `IsAllowedToStartGame` needs at least two players
    /// (`remote_player_count < 2` is the failure, `networkmenu.cpp:876`), i.e. a
    /// ready human or a computer seat next to the host. The live lobby is created
    /// when the host screen opens, so the gate no longer doubles as "create the
    /// party".
    pub fn start_enabled(&self) -> bool {
        self.mode == NetworkMenuMode::Host && self.is_allowed_to_start_game()
    }

    /// `Ready` is enabled while the client joined a host and has not sent readiness yet
    /// (`client_state == 1`, `networkmenu.cpp:871`).
    pub fn ready_enabled(&self) -> bool {
        self.mode == NetworkMenuMode::Join && self.joined && !self.ready_sent
    }

    /// The jar of the local player takes the player's name as it is edited.
    pub fn player_team(&self) -> Option<usize> {
        self.player_team
    }

    /// [`TeamSlotKind`] of slot `slot`.
    pub fn slot_kind(&self, slot: usize) -> TeamSlotKind {
        self.slots
            .get(slot)
            .map(|slot| slot.kind)
            .unwrap_or(TeamSlotKind::Closed)
    }

    /// `EventSetJar` (`networkmenu.cpp:511-544`): the player leaves the previous jar and
    /// takes this one. A jar held by another node cannot be taken in the menu.
    pub fn seat(&mut self, slot: usize) -> bool {
        if slot >= TEAM_SLOTS {
            return false;
        }

        if let Some(current) = self.player_team {
            if current == slot {
                return true;
            }
        }

        if self.slots[slot].occupied() {
            self.status = format!("Team {} is taken", slot + 1);

            return false;
        }

        // `EventSetJar` leaves the previous jar before taking the new one.
        self.leave_seat();

        self.slots[slot] = TeamSlot {
            kind: TeamSlotKind::Player,
            name: self.player_name.clone(),
            clan: Some(self.clan),
            ready: true,
        };
        self.player_team = Some(slot);

        true
    }

    /// The lobby roster block appended to the party settings window.
    ///
    /// The `MULTGAME` jar captions carry the name only (`team_names[i]`,
    /// `networkmenu.cpp:1142-1144`); the clan (`team_clans[i]`) and the packet-35
    /// READY flag have no oracle row. The original `DrawTextWindow` ends its list
    /// at `Victory:` and leaves the lower rows of the 160 px window unused, so the
    /// port appends one line per occupied jar there: slot, name, the local
    /// player's clan and `READY`. A peer's clan is not part of packets 30/35, so
    /// only the local seat prints it.
    pub fn roster_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();

        for (slot, seat) in self.slots.iter().enumerate() {
            if !seat.occupied() {
                continue;
            }

            let name = if seat.name.is_empty() {
                NO_NAME
            } else {
                seat.name.as_str()
            };
            let mut line = format!("{} {name}", slot + 1);

            if self.player_team == Some(slot) {
                line.push_str(" - ");
                line.push_str(crate::setup::clan_name(self.clan()));
            }
            if seat.ready {
                line.push_str(" READY");
            }

            lines.push(line);
        }

        lines
    }

    /// `NetworkMenu::ResetJar` (`networkmenu.cpp:699-710`): the jar becomes free again.
    pub fn leave_seat(&mut self) {
        if let Some(slot) = self.player_team.take() {
            self.slots[slot] = TeamSlot::closed();
        }
    }

    /// Replaces the join list (`Remote_Hosts` after a packet-28 round).
    pub fn replace_hosts(&mut self, hosts: Vec<LobbyHost>) {
        self.hosts = hosts;
        self.selected_host = self.selected_host.min(self.hosts.len().saturating_sub(1));
    }

    /// `EventTextWindow` (`networkmenu.cpp:395-421`): the row's host answers, the client
    /// registers and the lobby state replaces the list.
    ///
    /// A Horizon row carries the session id the transport enters; a P2P row carries
    /// the host's direct endpoint (the UI probes its packet-30 lobby before showing
    /// the party).
    pub fn join_host(&mut self, row: usize) -> bool {
        let Some(host) = self.hosts.get(row).cloned() else {
            return false;
        };
        let name = host.name.clone();
        let game_id = host
            .game_id
            .clone()
            .or_else(|| host.endpoint.as_ref().map(ToString::to_string));

        self.selected_host = row;
        self.request = game_id.map(|game_id| SessionRequest {
            game_id,
            password: None,
            endpoint: host.endpoint.clone(),
        });
        self.joined = true;
        self.ready_sent = false;
        self.status = format!("Joined {name}");

        if self.player_team.is_none() {
            self.seat(0);
        }

        true
    }

    /// The host row under a click in the settings window, if any.
    pub fn host_row_at(&self, y: i32) -> Option<usize> {
        if self.shows_party() || self.hosts.is_empty() {
            return None;
        }

        let top = TEXT_WINDOW.uly;
        let row = (y - top) / HOST_ROW_HEIGHT;

        if !(0..HOST_ROW_HEIGHT * MAX_HOSTS_PER_PAGE as i32).contains(&(y - top)) {
            return None;
        }

        let row = usize::try_from(row).ok()?;

        (row < self.hosts.len() && row < MAX_HOSTS_PER_PAGE).then_some(row)
    }

    /// The control under the point; `None` for a disabled/absent control (a press there
    /// must not arm the button).
    pub fn action_at(&self, x: i32, y: i32) -> Option<NetworkMenuAction> {
        if NAME_FIELD.contains(x, y) {
            return Some(NetworkMenuAction::Name);
        }
        if CLAN_BUTTON.contains(x, y) {
            return Some(NetworkMenuAction::Clan);
        }
        if !self.shows_party() {
            if let Some(row) = self.host_row_at(y) {
                if TEXT_WINDOW.contains(x, y) {
                    return Some(NetworkMenuAction::TextRow(row));
                }
            }
        }
        if self.shows_party() {
            if MAP_BUTTON.contains(x, y) && self.mode == NetworkMenuMode::Host {
                return Some(NetworkMenuAction::Map);
            }
            if LOAD_BUTTON.contains(x, y) && self.mode == NetworkMenuMode::Host {
                return Some(NetworkMenuAction::Load);
            }
            if SCENARIO_BUTTON.contains(x, y) && self.mode == NetworkMenuMode::Host {
                return Some(NetworkMenuAction::Scenario);
            }
            if let Some(slot) = JARS.iter().position(|jar| jar.contains(x, y)) {
                return Some(NetworkMenuAction::Jar(slot));
            }
            if CHAT_BUTTON.contains(x, y) {
                return Some(NetworkMenuAction::Chat);
            }
        }
        if CHAT_INPUT.contains(x, y) && self.shows_party() {
            return Some(NetworkMenuAction::Chat);
        }
        // `DrawTextWindow` enables `Options` only for the host
        // (`networkmenu.cpp:1096-1101`); the join screen has no such control.
        if OPTIONS_BUTTON.contains(x, y) && self.mode == NetworkMenuMode::Host {
            return Some(NetworkMenuAction::Options);
        }
        if CANCEL_BUTTON.contains(x, y) {
            return Some(NetworkMenuAction::Cancel);
        }
        if HELP_BUTTON.contains(x, y) {
            return Some(NetworkMenuAction::Help);
        }
        if READY_OR_START.contains(x, y) {
            if self.start_enabled() {
                return Some(NetworkMenuAction::Start);
            }
            if self.ready_enabled() {
                return Some(NetworkMenuAction::Ready);
            }
        }

        None
    }

    /// The world of the party (`ini_world_index`).
    pub fn planet(&self) -> Planet {
        crate::menu::planet_for_world(i64::from(self.settings.ini_world_index))
    }

    /// The `Map:` value of the settings window: the planet name of the original
    /// (`menu_planet_names[ini_world_index]`), falling back to the wire name.
    pub fn world_name(&self) -> String {
        if self.settings.ini_world_index < 0 {
            return self.settings.world_name.as_str().into_owned();
        }

        crate::ui::planet_name(self.planet()).to_string()
    }

    /// The `File:` value: the host's world name for a scenario party (blank otherwise).
    pub fn file_name(&self) -> String {
        if self.settings.is_multi_scenario {
            self.settings.world_name.as_str().into_owned()
        } else {
            String::new()
        }
    }

    /// `EventMapButton`: the next world of the 24 (`menu_planet_select_menu_loop`).
    pub fn cycle_world(&mut self) {
        let next = (self.settings.ini_world_index.max(0) + 1) % WORLD_COUNT as i32;

        self.settings.ini_world_index = next;
        self.settings.world_name = self.world_name().as_str().into();
        self.settings.is_map_changed = true;
        self.status = format!("Map: {}", self.world_name());
    }

    /// `EventSelectClan` → `NetworkMenu::SetClans` (`networkmenu.cpp:388-393`,
    /// `:741-749`): the pick applies to the player and, for a custom party, to
    /// every team jar (the oracle assigns `team_clans[0..4]`).
    pub fn apply_clan(&mut self, clan: TeamClan) {
        self.clan = u8::from(clan);

        for slot in &mut self.slots {
            if slot.occupied() {
                slot.clan = Some(self.clan);
            }
        }
        self.status = format!("Clan: {}", crate::setup::clan_name(clan));
    }

    /// The current clan as the `TeamClan` value of the cell (`CLN0LOGO` — `Random`).
    pub fn clan(&self) -> TeamClan {
        TeamClan::try_from(self.clan).unwrap_or(TeamClan::Random)
    }

    /// The lines of the party settings window — `NetworkMenu::DrawTextWindow`
    /// (`networkmenu.cpp:1026-1106`) verbatim.
    pub fn settings_lines(&self) -> Vec<String> {
        let settings = &self.settings;
        let mut lines = Vec::with_capacity(11);

        lines.push("Game Setup:".to_string());
        lines.push(format!("Map: {}", self.world_name()));
        lines.push(format!("File: {}", self.file_name()));
        lines.push(format!(
            "Play Mode: {}",
            if settings.ini_play_mode == 0 {
                "Turn Based"
            } else {
                "Simultaneous"
            }
        ));
        lines.push(format!(
            "Turn Time: {} - End Turn: {}",
            settings.ini_timer, settings.ini_endturn
        ));
        lines.push(format!("Starting Credit: {}", settings.ini_start_gold));
        lines.push(format!(
            "Raw Resources: {}",
            resource_level(settings.ini_raw_resource)
        ));
        lines.push(format!(
            "Fuel Resources: {}",
            resource_level(settings.ini_fuel_resource)
        ));
        lines.push(format!(
            "Gold Resources: {}",
            resource_level(settings.ini_gold_resource)
        ));
        lines.push(format!(
            "Alien Derelicts: {}",
            derelict_level(settings.ini_alien_derelicts)
        ));
        lines.push(format!(
            "Victory: {} {}",
            settings.ini_victory_limit,
            if settings.ini_victory_type != 0 {
                "points"
            } else {
                "turns"
            }
        ));

        // The roster block (name, local clan, READY) in the free lower rows of
        // the window — see [`Self::roster_lines`].
        let roster = self.roster_lines();

        if !roster.is_empty() {
            lines.push("Players:".to_string());
            lines.extend(roster);
        }

        lines
    }

    /// `CreateGame` parameters of the party (the Horizon transport of the host mode).
    pub fn create_params(&self) -> CreateGameParams {
        let settings = &self.settings;
        let min_players = u32::try_from(self.seats().clamp(2, TEAM_SLOTS)).unwrap_or(2);

        CreateGameParams {
            name: Some(format!("{}'s game", self.player_name)),
            world: Some(i64::from(settings.ini_world_index.clamp(0, 23))),
            timer: Some(i64::from(settings.ini_timer)),
            endturn: Some(i64::from(settings.ini_endturn)),
            play_mode: Some(i64::from(settings.ini_play_mode)),
            start_gold: Some(i64::from(settings.ini_start_gold)),
            victory_type: Some(i64::from(settings.ini_victory_type)),
            victory_limit: Some(i64::from(settings.ini_victory_limit)),
            min_players: Some(min_players),
            password: None,
        }
    }

    /// The player name shown in the field (the editor buffer while it is open).
    pub fn name_text(&self) -> &str {
        match self.field {
            Some(NetworkField::Name) => &self.edit_buffer,
            _ => &self.player_name,
        }
    }

    /// The chat input shown in the first bar (the editor buffer while it is open).
    pub fn chat_text(&self) -> &str {
        match self.field {
            Some(NetworkField::Chat) => &self.edit_buffer,
            _ => &self.chat_input,
        }
    }

    /// Opens the editor of `field` (`EventEditPlayerName`/`EventChat`).
    pub fn begin_edit(&mut self, field: NetworkField) {
        self.field = Some(field);
        self.edit_buffer = match field {
            NetworkField::Name => self.player_name.clone(),
            NetworkField::Chat => self.chat_input.clone(),
        };
    }

    /// A printable character in the open editor.
    pub fn push_char(&mut self, ch: char) {
        let limit = match self.field {
            Some(NetworkField::Name) => MAX_NAME_CHARS,
            Some(NetworkField::Chat) => MAX_CHAT_CHARS,
            None => return,
        };

        if self.edit_buffer.chars().count() >= limit {
            return;
        }

        if ch.is_ascii_graphic() || ch == ' ' {
            self.edit_buffer.push(ch);
        }
    }

    /// `Backspace` in the open editor.
    pub fn backspace(&mut self) {
        if self.field.is_some() {
            self.edit_buffer.pop();
        }
    }

    /// `NetworkMenu::LeaveEditField` with `Enter`/`Done`: the buffer is accepted.
    pub fn commit_edit(&mut self) {
        match self.field.take() {
            Some(NetworkField::Name) => {
                let name = self.edit_buffer.trim();

                self.player_name = if name.is_empty() {
                    NO_NAME.to_string()
                } else {
                    name.to_string()
                };

                if let Some(slot) = self.player_team {
                    self.slots[slot].name = self.player_name.clone();
                }
            }
            Some(NetworkField::Chat) => {
                self.chat_input = self.edit_buffer.clone();
            }
            None => {}
        }
    }

    /// `NetworkMenu::LeaveEditField` with `Esc`: the chat line is dropped, the name is
    /// kept as it was.
    pub fn cancel_edit(&mut self) {
        match self.field.take() {
            Some(NetworkField::Chat) => self.chat_input.clear(),
            Some(NetworkField::Name) | None => {}
        }
    }

    /// `Enter` in the chat editor: the line moves to the message bar.
    pub fn send_chat(&mut self) {
        let line = self.edit_buffer.trim().to_string();

        if line.is_empty() {
            self.cancel_edit();

            return;
        }

        self.chat_input = self.edit_buffer.clone();
        self.chat_message = line;
        self.field = None;
    }
}

/// Resource levels `0..=2` of the party options (`GameConfigMenu` labels).
pub fn resource_level(value: i32) -> &'static str {
    match value {
        0 => "Poor",
        1 => "Medium",
        _ => "Rich",
    }
}

/// Alien derelict levels `0..=2` of the party options.
pub fn derelict_level(value: i32) -> &'static str {
    match value {
        0 => "None",
        1 => "Rare",
        _ => "Common",
    }
}
