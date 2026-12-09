//! The `Options` sub-screen of the Multiplayer Setup Menu (`NetworkMenu`).
//!
//! Oracle: `NetworkMenu::EventOptions` (`networkmenu.cpp:561-567`) calls
//! `menu_options_menu_loop(GameManager_GameState == GAME_STATE_6_GAME_SETUP ? 3 : 4)`,
//! then `ReadIniSettings(GameManager_GameState)`, `Remote_SendNetPacket_37()` and
//! `Reinit(false)`. `menu_options_menu_loop` (`menu.cpp:1812-1873`) is the
//! single-player `GameConfigMenu` (`gameconfigmenu.cpp`), so the network `Options`
//! button opens the same `OPTNFRM` screen — the party settings, not the map or the
//! mission list.
//!
//! The game mode selects the panels (`gameconfigmenu.cpp:84-89`, `:328-343`):
//!
//! * mode 3 — the host's custom multiplayer party (`GAME_STATE_6_GAME_SETUP`): the
//!   `Computer Opponent` panel is hidden (an AI seat is not part of a network
//!   party), while the turn timers, the play mode, the starting credit, the
//!   resource levels and the victory condition stay editable. The oracle hides the
//!   panel by not drawing it (`DrawPanels`), which leaves the empty `OPTNFRM`
//!   placeholder strip; the port fills that freed block with the lobby roster
//!   ([`NetworkOptionsForm::party_lines`]), so the screen never shows a blank
//!   panel and the player can check names, the local clan and READY before
//!   `Start`;
//! * mode 4 — the host's loaded multiplayer scenario (`GAME_STATE_10_LOAD_GAME`):
//!   the credit/resource/victory values belong to the scenario file, so only the
//!   turn timers and the play mode are offered. `EventDone` also keeps the victory
//!   block in `ini_setting_*` for the scenario (`gameconfigmenu.cpp:531-539`).
//!
//! `Done` writes the block back to the lobby through
//! [`crate::networkmenu::NetworkMenuForm::settings`]; a live host also broadcasts
//! packet 37 (`remote.cpp:3287-3303`), which is the `LobbyGameSettings` block the
//! guests read before `Start`. `Cancel` keeps the current block
//! (`GameConfigMenu::EventCancel`, `gameconfigmenu.cpp:269-289`).

use max_core::enums::{PlayMode, TeamClan, VictoryType};
use max_net::LobbyGameSettings;

use super::{TeamSlot, NO_NAME, TEAM_SLOTS};
use crate::setup::{
    self, OptionsView, CREDIT_VALUES, ENDTURN_VALUES, TIMER_VALUES, VICTORY_DURATION_VALUES,
    VICTORY_SCORE_VALUES,
};

/// Which `GameConfigMenu` mode the network `Options` sub-screen uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkOptionsMode {
    /// `GAME_CONFIG_MENU_GAME_MODE_3` — the host's custom multiplayer party.
    Custom,
    /// `GAME_CONFIG_MENU_GAME_MODE_4` — the host's loaded multiplayer scenario.
    Scenario,
}

/// Control activated on the `Options` screen (`GameConfigMenu` event handlers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkOptionsAction {
    /// Nothing.
    None,
    /// `EventCancel`: the draft is discarded and the lobby screen returns.
    Cancel,
    /// `EventHelp`: the `OPTIONS_SETUP` help window over the screen.
    Help,
    /// `EventDone`: the draft is applied to the lobby (packet 37).
    Done,
}

/// The draft of the party settings the `Options` sub-screen edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkOptionsForm {
    /// The `LobbyGameSettings` block of packets 30/37.
    pub settings: LobbyGameSettings,
    /// Mode 3 or mode 4 of `GameConfigMenu`.
    pub mode: NetworkOptionsMode,
    /// The victory limit field being edited (`active_text_edit_index`).
    pub editing_victory: Option<VictoryType>,
    /// The victory limit editor buffer.
    pub victory_text: String,
    /// Status line of the form (drawn only with `--debug-text`).
    pub status: String,
    /// The lobby roster shown in the freed `Computer Opponent` panel.
    pub party: [TeamSlot; TEAM_SLOTS],
    /// The local player's jar (`NetworkMenu::player_team`).
    pub player_team: Option<usize>,
    /// The local player's clan (`NetworkMenu::SetClans`), `0` — Random.
    pub clan: u8,
}

impl NetworkOptionsForm {
    /// A form over the current lobby block.
    pub fn new(settings: LobbyGameSettings) -> Self {
        let mode = if settings.is_multi_scenario {
            NetworkOptionsMode::Scenario
        } else {
            NetworkOptionsMode::Custom
        };

        Self {
            settings,
            mode,
            editing_victory: None,
            victory_text: String::new(),
            status: String::new(),
            party: std::array::from_fn(|_| TeamSlot::closed()),
            player_team: None,
            clan: 0,
        }
    }

    /// A form over the current lobby block and the lobby roster.
    ///
    /// The roster is a snapshot: `Options` is a modal `GameConfigMenu`, so the
    /// party cannot change while it is open (`NetworkMenu::EventOptions` blocks
    /// the lobby loop until `Done`/`Cancel`).
    pub fn new_with_party(
        settings: LobbyGameSettings,
        party: [TeamSlot; TEAM_SLOTS],
        player_team: Option<usize>,
        clan: u8,
    ) -> Self {
        let mut form = Self::new(settings);

        form.party = party;
        form.player_team = player_team;
        form.clan = clan;

        form
    }

    /// The roster lines of the freed `Computer Opponent` panel.
    ///
    /// One pair per occupied jar: `"1. sovey"` in yellow, then the local player's
    /// clan (`TeamClan`) with the packet-35 READY state in green (waiting —
    /// brown). A peer's clan is not part of packets 30/35, so only the local seat
    /// prints it.
    pub fn party_lines(&self) -> Vec<(String, (u8, u8, u8))> {
        let mut lines = Vec::new();

        for (slot, seat) in self.party.iter().enumerate() {
            if !seat.occupied() {
                continue;
            }

            let name = if seat.name.is_empty() {
                NO_NAME
            } else {
                seat.name.as_str()
            };

            lines.push((format!("{}. {name}", slot + 1), setup::YELLOW));

            let status = if seat.ready { "READY" } else { "WAITING" };
            let (text, color) = if self.player_team == Some(slot) {
                let clan = TeamClan::try_from(self.clan).unwrap_or(TeamClan::Random);

                (
                    format!("{} - {status}", setup::clan_name(clan)),
                    ready_color(seat.ready),
                )
            } else {
                (status.to_string(), ready_color(seat.ready))
            };

            lines.push((text, color));
        }

        lines
    }

    /// The `GameConfigMenu` projection of the draft.
    pub(crate) fn view(&self) -> OptionsView<'_> {
        let victory_type = self.victory_type();

        OptionsView {
            // The network `Options` screen never draws the computer-opponent panel,
            // but the field must still describe the block (`ini_opponent`).
            opponent: self.settings.ini_opponent.clamp(0, 5) as u8,
            timer_index: self.timer_index(),
            endturn_index: self.endturn_index(),
            play_mode: self.play_mode(),
            credit_index: self.credit_index(),
            raw: self.settings.ini_raw_resource.clamp(0, 2) as u8,
            fuel: self.settings.ini_fuel_resource.clamp(0, 2) as u8,
            gold: self.settings.ini_gold_resource.clamp(0, 2) as u8,
            derelicts: self.settings.ini_alien_derelicts.clamp(0, 2) as u8,
            victory_type,
            duration_index: self.duration_index(),
            score_index: self.score_index(),
            victory_limit: self.settings.ini_victory_limit,
            victory_text: self
                .editing_victory
                .is_some()
                .then_some(self.victory_text.as_str()),
            name: None,
            name_editing: false,
            show_opponent: false,
            show_economy: self.mode == NetworkOptionsMode::Custom,
        }
    }

    /// A click on the screen (`GameConfigMenu::ButtonInit` handlers).
    ///
    /// `x`/`y` are the original 640×480 coordinates.
    pub fn click(&mut self, x: i32, y: i32) -> NetworkOptionsAction {
        // A click away from the active text field accepts the typed value, exactly
        // like `GameConfigMenu::UpdateTextEdit` on the next input.
        if self.editing_victory.is_some() {
            self.apply_victory_text();
        }

        if setup::OPTIONS_CANCEL.contains(x, y) {
            return NetworkOptionsAction::Cancel;
        }
        if setup::OPTIONS_HELP.contains(x, y) {
            return NetworkOptionsAction::Help;
        }
        if setup::OPTIONS_DONE.contains(x, y) {
            return NetworkOptionsAction::Done;
        }

        for (index, value) in TIMER_VALUES.iter().enumerate() {
            if setup::CONFIG_ITEMS[15 + index].rect.contains(x, y) {
                self.settings.ini_timer = *value as i32;
                self.status = format!("Turn Time: {value}");
                return NetworkOptionsAction::None;
            }
        }
        for (index, value) in ENDTURN_VALUES.iter().enumerate() {
            if setup::CONFIG_ITEMS[22 + index].rect.contains(x, y) {
                self.settings.ini_endturn = *value as i32;
                self.status = format!("End Turn: {value}");
                return NetworkOptionsAction::None;
            }
        }

        if setup::CONFIG_ITEMS[29].rect.contains(x, y) {
            self.settings.ini_play_mode = 0;
            self.status = "Play Mode: Turn Based".to_string();
            return NetworkOptionsAction::None;
        }
        if setup::CONFIG_ITEMS[30].rect.contains(x, y) {
            self.settings.ini_play_mode = 1;
            self.status = "Play Mode: Simultaneous".to_string();
            return NetworkOptionsAction::None;
        }

        if self.mode != NetworkOptionsMode::Custom {
            return NetworkOptionsAction::None;
        }

        for (index, value) in CREDIT_VALUES.iter().enumerate() {
            if setup::CONFIG_ITEMS[37 + index].rect.contains(x, y) {
                self.settings.ini_start_gold = *value as i32;
                self.status = format!("Starting Credit: {value}");
                return NetworkOptionsAction::None;
            }
        }

        for (start, kind) in [(47usize, 0usize), (50, 1), (53, 2), (56, 3)] {
            for column in 0..3 {
                if setup::CONFIG_ITEMS[start + column].rect.contains(x, y) {
                    let level = column as i32;
                    match kind {
                        0 => self.settings.ini_raw_resource = level,
                        1 => self.settings.ini_fuel_resource = level,
                        2 => self.settings.ini_gold_resource = level,
                        _ => self.settings.ini_alien_derelicts = level,
                    }
                    return NetworkOptionsAction::None;
                }
            }
        }

        for (index, (kind, limit)) in VICTORY_DURATION_VALUES.iter().enumerate() {
            if setup::CONFIG_ITEMS[61 + index].rect.contains(x, y) {
                self.settings.ini_victory_type = *kind as i32;
                self.settings.ini_victory_limit = *limit;
                return NetworkOptionsAction::None;
            }
        }
        for (index, (kind, limit)) in VICTORY_SCORE_VALUES.iter().enumerate() {
            if setup::CONFIG_ITEMS[64 + index].rect.contains(x, y) {
                self.settings.ini_victory_type = *kind as i32;
                self.settings.ini_victory_limit = *limit;
                return NetworkOptionsAction::None;
            }
        }

        // Limit input fields (rows 67/68, `EventVictoryConditionPrefs`): a click
        // activates the condition type as well (`active_text_edit_index` 46/47).
        if setup::CONFIG_ITEMS[67].rect.contains(x, y) {
            self.editing_victory = Some(VictoryType::Duration);
            self.victory_text = self.settings.ini_victory_limit.to_string();
            self.status = "Enter turn limit, Enter to apply".to_string();
            return NetworkOptionsAction::None;
        }
        if setup::CONFIG_ITEMS[68].rect.contains(x, y) {
            self.editing_victory = Some(VictoryType::Score);
            self.victory_text = self.settings.ini_victory_limit.to_string();
            self.status = "Enter score limit, Enter to apply".to_string();
            return NetworkOptionsAction::None;
        }

        NetworkOptionsAction::None
    }

    /// `TextEdit::ProcessKeyPress` on the victory limit field: digits only, at
    /// most five characters (`TextEdit(..., 5, ...)`, `gameconfigmenu.cpp:257-260`).
    pub fn push_char(&mut self, character: char) {
        if self.editing_victory.is_none() || !character.is_ascii_digit() {
            return;
        }
        if self.victory_text.len() < 5 {
            self.victory_text.push(character);
        }
    }

    /// `Backspace` on the victory limit field.
    pub fn backspace(&mut self) {
        if self.editing_victory.is_some() {
            self.victory_text.pop();
        }
    }

    /// `GameConfigMenu::UpdateTextEdit`: accepts the typed limit.
    pub fn apply_victory_text(&mut self) {
        let Some(kind) = self.editing_victory.take() else {
            return;
        };

        if let Ok(value) = self.victory_text.trim().parse::<i32>() {
            self.settings.ini_victory_limit = value.clamp(0, 99_999);
        }
        self.settings.ini_victory_type = kind as i32;
    }

    /// `EventDone`: the block the lobby receives (the editor is accepted first).
    pub fn done(&mut self) -> LobbyGameSettings {
        self.apply_victory_text();
        self.settings.clone()
    }

    fn timer_index(&self) -> usize {
        TIMER_VALUES
            .iter()
            .rposition(|value| self.settings.ini_timer >= *value as i32)
            .unwrap_or(0)
    }

    fn endturn_index(&self) -> usize {
        ENDTURN_VALUES
            .iter()
            .rposition(|value| self.settings.ini_endturn >= *value as i32)
            .unwrap_or(0)
    }

    fn play_mode(&self) -> PlayMode {
        if self.settings.ini_play_mode == 0 {
            PlayMode::TurnBased
        } else {
            PlayMode::SimultaneousMoves
        }
    }

    fn credit_index(&self) -> usize {
        CREDIT_VALUES
            .iter()
            .rposition(|value| self.settings.ini_start_gold >= *value as i32)
            .unwrap_or(0)
    }

    fn victory_type(&self) -> VictoryType {
        if self.settings.ini_victory_type == 0 {
            VictoryType::Duration
        } else {
            VictoryType::Score
        }
    }

    fn duration_index(&self) -> usize {
        VICTORY_DURATION_VALUES
            .iter()
            .rposition(|(kind, limit)| {
                *kind == VictoryType::Duration
                    && self.victory_type() == VictoryType::Duration
                    && self.settings.ini_victory_limit >= *limit
            })
            .unwrap_or(0)
    }

    fn score_index(&self) -> usize {
        VICTORY_SCORE_VALUES
            .iter()
            .rposition(|(kind, limit)| {
                *kind == VictoryType::Score
                    && self.victory_type() == VictoryType::Score
                    && self.settings.ini_victory_limit >= *limit
            })
            .unwrap_or(0)
    }
}

/// Draws the `Options` sub-screen (`GameConfigMenu`, `OPTNFRM`).
pub fn draw_network_options(
    frame: &mut max_render::buffer::RgbaBuffer,
    menu: &crate::menu::MenuAssets,
    form: &NetworkOptionsForm,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let status = if form.status.is_empty() {
        status
    } else {
        form.status.as_str()
    };
    let view = form.view();
    let mut painted = setup::draw_options(frame, menu, &view, status, mouse);

    // The oracle hides the `Computer Opponent` panel in a network party
    // (`gameconfigmenu.cpp:328-343`); the freed block carries the roster instead.
    if !view.show_opponent {
        let lines = form.party_lines();

        painted += setup::draw_party_panel(frame, &menu.palette, &lines);
    }

    painted
}

/// Palette color of a READY/WAITING roster line: green for a ready jar, brown
/// while the packet-35 flag is still off.
fn ready_color(ready: bool) -> (u8, u8, u8) {
    if ready {
        (setup::GREEN, 0xA7, 0xE6)
    } else {
        setup::BROWN
    }
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod tests;
