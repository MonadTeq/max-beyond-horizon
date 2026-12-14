//! Scenario setup: the options and player screens of a mission chosen in
//! `GameSetupMenu` (`GameSetupMenu_Menu`, `menu.cpp:2074-2093`).
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

impl GameSetupForm {
    /// The setup screens of a mission chosen in `GameSetupMenu`
    /// (`GameSetupMenu_Menu`, `menu.cpp:2074-2093`).
    ///
    /// The mode comes from the list (`is_single_player`): a single game starts
    /// RED human / GREEN computer, a hot-seat scenario RED and GREEN humans —
    /// the same initial values `menu_choose_player_menu_loop` writes
    /// (`menu.cpp:1880-1889`). The `Planet` screen is skipped: the mission file
    /// carries its own map, so only the turn timers and the team screen matter.
    pub fn scenario(mission: crate::mission::MissionStartRequest) -> Self {
        let single_player = mission.single_player;
        let mut form = Self {
            mission: Some(mission),
            hot_seat: !single_player,
            ..Self::default()
        };

        if !single_player {
            form.setup.hot_seat = true;
            form.setup.team_types = hot_seat_default_teams();
            form.sync_ai_drivers();
        }

        form
    }

    /// The form configures an already chosen mission.
    pub fn scenario_active(&self) -> bool {
        self.mission.is_some()
    }

    /// Which mode's screens are configured (`ChoosePlayerMenu::is_single_player`).
    pub fn is_single_player(&self) -> bool {
        !self.hot_seat
    }
}
