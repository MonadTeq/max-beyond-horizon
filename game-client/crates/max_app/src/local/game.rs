//! Local game state: the phase, the running game and its updates.
//!
//! Split from `local` under HR-2.2; behaviour-neutral.

use super::*;

/// Local match phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalPhase {
    /// Human turn: waiting for input (or the timer).
    PlayerTurn,
    /// Computer turn of `team`.
    AiTurn(TeamId),
    /// The round is over, a transition is in progress (`finish_turn`/the next team).
    Advancing,
    /// The match is over (victory/defeat).
    Finished,
}

impl LocalPhase {
    /// Phase caption for the status line.
    pub fn caption(self) -> String {
        match self {
            Self::PlayerTurn => "Your turn".to_string(),
            Self::AiTurn(team) => format!("Computer turn: {}", team_name(team)),
            Self::Advancing => "Next turn".to_string(),
            Self::Finished => "Game over".to_string(),
        }
    }
}

/// Match result — data of the victory/defeat screen.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalOutcome {
    /// Whether the human team won (`menu_wrap_up_game`: `is_winner`).
    pub victory: bool,
    /// The team on whose turn the round closed (`GameManager_PlayerTeam`).
    ///
    /// In a single game this is the only human; in hot-seat — the one who moved
    /// last (C++ also passes `GameManager_PlayerTeam` to the screen).
    pub team: TeamId,
    /// `WinLoss_EvaluateStatus` at the moment the round is closed.
    pub status: WinLossStatus,
    /// The turn number at which the match ended.
    pub turn_counter: i32,
    /// Human team name (for the screen title).
    pub player_name: String,
}

/// Local match state.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalGame {
    /// Settings the match was started with.
    pub setup: LocalSetup,
    /// Phase.
    pub phase: LocalPhase,
    /// The team that is moving now.
    pub active_team: TeamId,
    /// Remaining turn timer, seconds (`GameManager_TurnTimerValue`).
    pub timer_left: f32,
    /// Pause (`PauseMenu`): ticks and the timer are stopped.
    pub paused: bool,
    /// Ticks in the current AI turn.
    pub ai_ticks: u32,
    /// Length of the current AI turn window, simulation ticks; `0` — no window.
    ///
    /// `settings["endturn"]` read at the AI turn start (the oracle reads it in
    /// `GameManager_HandleTurnTimer`/`GameManager_UpdateGui`, i.e. at the turn
    /// change) and converted at the fixed 60 Hz step. The window is the **main**
    /// end-of-turn trigger in real time; `0` means the setting is absent and the
    /// `end_turn_retry_counter` fallback closes the turn.
    pub ai_window_ticks: u32,
    /// Match result.
    pub outcome: Option<LocalOutcome>,
    /// M-HS: human teams in slot order (`GameManager_UpdateHumanPlayerCount`).
    pub human_teams: Vec<TeamId>,
    /// M-HS: the turn-transition window (`GameManager_UpdateGuiControl`); while it is
    /// open, the turn timer is stopped and input accepts only confirmation.
    pub notice: Option<TurnNotice>,
    /// Team names renamed by the player in game (`Preferences` →
    /// «Player Name»). C++ `OptionsMenu` in `PREFSPIC` edits
    /// `menu_team_name_setting[team]` (`optionsmenu.cpp:177,552`), not only
    /// the global `player_name`; `None` — the default name from
    /// [`LocalSetup::display_name`]. Not part of the simulation CRC: it is a UI
    /// name (like `Settings` in C++).
    pub team_names: [Option<String>; LOCAL_TEAM_COUNT],
    /// Camera kept for a team that has already played (`CTInfo::camera_position`).
    ///
    /// C++ stores the view of the team that is handing the turn over
    /// (`GameManager_GuiSwitchTeam`, `game_manager.cpp:5220-5240`) and restores it
    /// when that human takes the turn again
    /// (`GameManager_UpdatePanelButtons` → `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`,
    /// `:3750`). The world state of the port is a single viewport, so this is the
    /// only per-team presentation state; it is not part of the snapshot/CRC.
    /// A pixel center is kept (the port camera scrolls smoothly, C++ keeps a grid).
    pub camera_positions: [Option<(i32, i32)>; LOCAL_TEAM_COUNT],
    /// Selection kept for a team that has already played
    /// (`CTInfo::selected_unit`).
    ///
    /// C++ stores the selected unit of the team that is handing the turn over
    /// (`GameManager_GuiSwitchTeam`, `game_manager.cpp:5225`) and restores it when
    /// that human takes the turn again (`GameManager_UpdatePanelButtons`,
    /// `:3752-3753`). A single human keeps the selection across the AI turn. UI
    /// state: not part of the snapshot/CRC.
    pub selected_units: [Option<UnitId>; LOCAL_TEAM_COUNT],
}

impl LocalGame {
    /// A new match by the settings.
    pub fn new(setup: LocalSetup) -> Self {
        let human = setup.human_team().unwrap_or(TeamId::RED);
        let human_teams = setup.human_teams();

        Self {
            timer_left: setup.timer as f32,
            setup,
            phase: LocalPhase::PlayerTurn,
            active_team: human,
            paused: false,
            ai_ticks: 0,
            ai_window_ticks: 0,
            outcome: None,
            human_teams,
            notice: None,
            team_names: std::array::from_fn(|_| None),
            camera_positions: [None; LOCAL_TEAM_COUNT],
            selected_units: [None; LOCAL_TEAM_COUNT],
        }
    }

    /// Remembers the camera of `team` — `GameManager_GuiSwitchTeam`
    /// (`game_manager.cpp:5227-5228`): `team_info->camera_position = GameManager_MapViewCenter`.
    pub fn remember_camera(&mut self, team: TeamId, center: (i32, i32)) {
        if let Some(slot) = self.camera_positions.get_mut(usize::from(team.0)) {
            *slot = Some(center);
        }
    }

    /// Camera saved for `team`, if that team has already handed a turn over.
    pub fn camera_position(&self, team: TeamId) -> Option<(i32, i32)> {
        self.camera_positions
            .get(usize::from(team.0))
            .copied()
            .flatten()
    }

    /// Remembers the selected unit of `team` — `GameManager_GuiSwitchTeam`
    /// (`game_manager.cpp:5225`): `team_info->selected_unit = GameManager_SelectedUnit`.
    pub fn remember_selection(&mut self, team: TeamId, selected: Option<UnitId>) {
        if let Some(slot) = self.selected_units.get_mut(usize::from(team.0)) {
            *slot = selected;
        }
    }

    /// Selection saved for `team`, if that team has already handed a turn over.
    pub fn selection(&self, team: TeamId) -> Option<UnitId> {
        self.selected_units
            .get(usize::from(team.0))
            .copied()
            .flatten()
    }

    /// Team name in game: the rename from Preferences or
    /// [`LocalSetup::display_name`] (`menu_team_name_setting` C++).
    pub fn display_name(&self, team: TeamId) -> String {
        self.team_names
            .get(usize::from(team.0))
            .and_then(|name| name.clone())
            .unwrap_or_else(|| self.setup.display_name(team))
    }

    /// Renames a team (`OptionsMenu` `PREFSPIC` → `player_name`).
    ///
    /// In a single game the human team name coincides with `player_name`
    /// (`menu.cpp:1944`), so `setup.player_name` is updated too — otherwise
    /// the name would diverge between the victory screen and the V70 save.
    pub fn rename_team(&mut self, team: TeamId, name: impl Into<String>) {
        let name = name.into();

        if let Some(slot) = self.team_names.get_mut(usize::from(team.0)) {
            *slot = Some(name.clone());
        }

        if !self.is_hot_seat() && Some(team) == self.setup.human_team() {
            self.setup.player_name = name;
        }
    }

    /// The match is over.
    pub fn finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// Whether the human won (for the screen).
    pub fn victory(&self) -> bool {
        self.outcome.as_ref().is_some_and(|outcome| outcome.victory)
    }

    /// Hot-seat match (`GameManager_HumanPlayerCount > 1`).
    pub fn is_hot_seat(&self) -> bool {
        self.human_teams.len() > 1
    }

    /// The turn-transition window is open.
    pub fn notice(&self) -> Option<&TurnNotice> {
        self.notice.as_ref()
    }

    /// Confirmation of the turn-transition window (`DialogMenu`: a click on `OK`, Enter, Esc).
    ///
    /// Returns `true` if the window actually closed.
    pub fn dismiss_notice(&mut self) -> bool {
        self.notice.take().is_some()
    }

    /// The human turn is in progress (`LocalPhase::PlayerTurn`).
    pub fn is_human_turn(&self) -> bool {
        self.phase == LocalPhase::PlayerTurn
    }

    /// Order input is blocked: AI turn, transition or the open transition window.
    ///
    /// In C++ during the computer turn the map is not redrawn
    /// (`game_manager.cpp:1179`) and orders to foreign/inactive teams are
    /// discarded (`GameManager_ActiveTurnTeam`), and while `DialogMenu` is open,
    /// the loop sits in `Run()` at all.
    pub fn input_blocked(&self) -> bool {
        self.notice.is_some() || self.phase != LocalPhase::PlayerTurn
    }

    /// Phase caption taking the team into account (hot-seat: whose turn).
    pub fn phase_caption(&self) -> String {
        match self.phase {
            LocalPhase::PlayerTurn => {
                if self.is_hot_seat() {
                    format!(
                        "{}'s turn",
                        crate::hotseat::team_display_name(self.active_team)
                    )
                } else {
                    "Your turn".to_string()
                }
            }
            LocalPhase::AiTurn(team) => format!("Computer turn: {}", team_name(team)),
            LocalPhase::Advancing => "Next turn".to_string(),
            LocalPhase::Finished => "Game over".to_string(),
        }
    }

    /// Match status line (phase, turn, timer).
    pub fn status_line(&self, turn_counter: i32) -> String {
        let timer = if self.setup.timer == 0 {
            String::new()
        } else if self.phase == LocalPhase::PlayerTurn {
            format!(" · {}s", self.timer_left.ceil().max(0.0) as i32)
        } else {
            String::new()
        };

        let paused = if self.paused { " · PAUSED" } else { "" };
        let notice = match self.notice.as_ref() {
            Some(notice) => format!(" · {} begins turn", team_name(notice.team)),
            None => String::new(),
        };

        format!(
            "LOCAL · turn {} · {}{}{}{} · LMB select/move · RMB select/cancel · End Turn",
            turn_counter,
            self.phase_caption(),
            timer,
            notice,
            paused
        )
    }
}

/// What [`App::local_update`] did per call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalUpdate {
    /// The simulation tick ran.
    pub ticked: bool,
    /// A turn was closed (human or AI).
    pub turn_closed: bool,
    /// The computer turn started.
    pub ai_started: bool,
    /// The match ended in this call.
    pub finished: bool,
}
