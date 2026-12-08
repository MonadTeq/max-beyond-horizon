//! The `GameConfigMenu` projection shared by the setup and network forms.
//!
//! The single-player setup (`GameSetupForm`) and the Multiplayer Setup Menu's
//! `Options` sub-screen (`NetworkMenu::EventOptions`) draw the same
//! `OPTNFRM` screen (`gameconfigmenu.cpp`), so both project their state into
//! [`OptionsView`] and the shared [`super::draw_options`] renders it.

use super::*;

/// The values `GameConfigMenu` (`OPTNFRM`, `gameconfigmenu.cpp`) prints.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OptionsView<'a> {
    /// `ini_opponent` / `setup.opponent`: the `Computer Opponent` difficulty.
    pub opponent: u8,
    /// Selected `Turn Limit:` row (`TIMER_VALUES`).
    pub timer_index: usize,
    /// Selected `End Turn:` row (`ENDTURN_VALUES`).
    pub endturn_index: usize,
    /// `ini_play_mode` / `setup.play_mode`.
    pub play_mode: PlayMode,
    /// Selected `Starting Credit` row (`CREDIT_VALUES`).
    pub credit_index: usize,
    /// Raw-material level 0..=2.
    pub raw: u8,
    /// Fuel level 0..=2.
    pub fuel: u8,
    /// Gold level 0..=2.
    pub gold: u8,
    /// Alien-derelict level 0..=2.
    pub derelicts: u8,
    /// Victory condition type.
    pub victory_type: VictoryType,
    /// Selected `Duration:` row (`VICTORY_DURATION_VALUES`).
    pub duration_index: usize,
    /// Selected `Score:` row (`VICTORY_SCORE_VALUES`).
    pub score_index: usize,
    /// Victory limit (`victory_limit`).
    pub victory_limit: i32,
    /// The limit being edited (shown instead of `victory_limit`), if any.
    pub victory_text: Option<&'a str>,
    /// The player name field of the single-player screen (`None` — no field).
    pub name: Option<&'a str>,
    /// The name field is being edited (the editor cursor is drawn).
    pub name_editing: bool,
    /// Draw the `Computer Opponent` panel (`GAME_CONFIG_MENU_GAME_MODE_1/2`).
    pub show_opponent: bool,
    /// Draw the starting credit, resource levels and victory panels
    /// (`GAME_CONFIG_MENU_GAME_MODE_1/3`).
    pub show_economy: bool,
}

impl GameSetupForm {
    /// The `GameConfigMenu` projection of the single-player setup form.
    pub(crate) fn options_view(&self) -> OptionsView<'_> {
        OptionsView {
            opponent: self.setup.opponent,
            timer_index: self.timer_index(),
            endturn_index: self.endturn_index(),
            play_mode: self.setup.play_mode,
            credit_index: self.credit_index(),
            raw: self.setup.raw,
            fuel: self.setup.fuel,
            gold: self.setup.gold,
            derelicts: self.setup.derelicts,
            victory_type: self.setup.victory_type,
            duration_index: self.duration_index(),
            score_index: self.score_index(),
            victory_limit: self.setup.victory_limit,
            victory_text: self
                .editing_victory
                .is_some()
                .then_some(self.victory_text.as_str()),
            name: Some(self.setup.player_name.as_str()),
            name_editing: self.editing_name,
            show_opponent: true,
            show_economy: true,
        }
    }
}
