//! Dialogs and panels: help, self-destruct, pause/exit and panel animation.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Open help window over the game.
    pub fn help_screen(&self) -> Option<&helpmenu::HelpScreen> {
        self.help.as_ref()
    }
    /// Open help window for input.
    pub fn help_screen_mut(&mut self) -> Option<&mut helpmenu::HelpScreen> {
        self.help.as_mut()
    }
    /// Enables help mode — C++ `HelpMenu_Menu(section, WINDOW_MAIN_MAP)`
    /// (`helpmenu.cpp:315`): cursor `CURSOR_HELP`, the window opens on a click on
    /// an element with a `help.json` entry under the point.
    pub fn open_help(&mut self, section: helpmenu::HelpSection) -> bool {
        self.open_help_with(section, helpmenu::HelpPlacement::Game)
    }
    /// Help mode with an explicit window position.
    pub fn open_help_with(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
    ) -> bool {
        self.help = None;
        self.help_mode = Some(helpmenu::HelpMode::new(section, placement));
        true
    }
    /// Opens the help window directly on entry `name` (QA/tests; in C++ the window
    /// opens only on a click on an element).
    pub fn open_help_entry(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
        name: &str,
    ) -> bool {
        let Some(index) = helpmenu::entry_by_name(section, name) else {
            return false;
        };

        self.help = Some(
            helpmenu::HelpScreen::for_entry(section, placement, index).with_area(self.map_rect()),
        );
        true
    }
    /// Window for the first section entry (without the mode; a safeguard for tests).
    pub fn open_help_first(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
    ) -> bool {
        self.help = Some(helpmenu::HelpScreen::new(section, placement).with_area(self.map_rect()));
        true
    }
    /// Active help mode.
    pub fn help_mode(&self) -> Option<helpmenu::HelpMode> {
        self.help_mode
    }
    /// A click in help mode: `true` — the entry was found and the window opened.
    ///
    /// C++ `HelpMenu_Menu`: a click on an empty place does not open the window and does not
    /// disable the mode; `Esc`/right button/`Shift-/` disable the mode.
    pub fn help_mode_click(&mut self, x: i32, y: i32) -> bool {
        let Some(mode) = self.help_mode else {
            return false;
        };
        let Some(screen) = mode.click(x, y) else {
            return false;
        };

        self.help = Some(screen.with_area(self.map_rect()));
        true
    }
    /// Exit from help mode (`Esc`/RMB/`Shift-/`).
    pub fn exit_help_mode(&mut self) {
        self.help = None;
        self.help_mode = None;
    }
    /// Closes the help window (like `Done`/`Enter`/`Esc`); the mode remains
    /// active — C++ `HelpMenu::Run` returns control to `HelpMenu_Menu`.
    pub fn close_help(&mut self) {
        self.help = None;
    }
    /// Input in the help window; returns the action (close/no).
    pub fn help_input(&mut self, event: InputEvent) -> Option<helpmenu::HelpAction> {
        let mut help = self.help.take()?;
        let action = help.input(event);
        self.help = Some(help);
        Some(action)
    }
    /// Open self-destruct dialog; `None` — closed.
    pub fn self_destruct(&self) -> Option<&selfdestruct::SelfDestructMenu> {
        self.self_destruct.as_ref()
    }
    /// Opens the dialog for a building — `UnitsManager_Popup_OnClick_Remove`
    /// (`units_manager.cpp:506`): only for a stationary own unit.
    pub fn open_self_destruct(&mut self, unit_id: UnitId) -> bool {
        let Some(unit) = self.state_ref().unit(unit_id) else {
            return false;
        };

        if unit.team != self.state_ref().player_team() || unit.is_mobile() {
            return false;
        }

        self.unit_menu = None;
        self.self_destruct =
            Some(selfdestruct::SelfDestructMenu::new(unit_id).with_area(self.map_rect()));
        true
    }
    /// Input in the dialog (`SelfDestructMenu`).
    ///
    /// `Explode` — `ORDER_EXPLODE`/`ORDER_STATE_EXPLODE` into the order queue,
    /// like `UnitsManager_SetNewOrder(unit, ORDER_EXPLODE, ORDER_STATE_EXPLODE)`.
    pub fn self_destruct_input(
        &mut self,
        event: InputEvent,
    ) -> Option<selfdestruct::SelfDestructAction> {
        let mut menu = self.self_destruct.take()?;
        let action = menu.input(event);

        match action {
            selfdestruct::SelfDestructAction::None => {
                self.self_destruct = Some(menu);
            }
            selfdestruct::SelfDestructAction::Cancel => {}
            selfdestruct::SelfDestructAction::Explode => {
                if let Some(command) = unitmenu::explode_order(self.state_ref(), menu.unit) {
                    self.hud.pending.push(command);
                }
            }
        }

        Some(action)
    }
    /// Advances the `SLFDOPN1..6` frames by the visual clock.
    pub fn advance_self_destruct(&mut self, dt: f32) {
        if let Some(menu) = self.self_destruct.as_mut() {
            menu.advance(dt);
        }
    }
    /// `MenuLandingSequence::OpenPanel` (`menulandingsequence.cpp:112-139`):
    /// starts the 12-frame uncovering of the panel and plays `IOPEN0` (`:114`).
    ///
    /// Called by the interactive driver when a match's first frame is about to be
    /// drawn; the animation itself ([`panel_anim`]) is presentation only, so a
    /// headless run or a QA `shot` frame (`dt = 0`) never sees it.
    ///
    /// `false` — the animation is already running (a repeated trigger is ignored).
    pub fn open_panel(&mut self) -> bool {
        if !self.presentation.panel_anim.open() {
            return false;
        }

        self.play_sfx(sfx::Sfx::PanelOpen);

        true
    }
    /// `MenuLandingSequence::ClosePanel` (`menulandingsequence.cpp:141-157`):
    /// starts the reverse 12-frame covering of the panel and plays `ICLOS0`
    /// (`:148`).
    ///
    /// The oracle runs it only for a match whose display controls were
    /// initialized (`GameManager_DisplayControlsInitialized`, `:142`), i.e. only
    /// when the panel is really open — the same condition as `false` here.
    pub fn close_panel(&mut self) -> bool {
        if !self.presentation.panel_anim.close() {
            return false;
        }

        self.play_sfx(sfx::Sfx::PanelClose);

        true
    }
    /// Advances the panel animation by the real frame time; `true` when the phase
    /// ended. `dt = 0` (QA/golden/headless frames) keeps the current frame.
    pub fn advance_panel_animation(&mut self, dt: f32) -> bool {
        self.presentation.panel_anim.advance(dt)
    }
    /// The landing sequence of a match start — `GameManager_GameSetup`
    /// (`game_manager.cpp:1907-1927`): `GameManager_LandingSequence.OpenPanel()`
    /// (the `IOPEN0` cover slide) and the arrival zoom 4 → 8 → 16 → 32 → 64.
    ///
    /// The deploy (`GAME_STATE_12_DEPLOYING_UNITS`) precedes it in the same
    /// `GameSetup`: the network install lands the armies and the first in-game
    /// frame starts this sequence, exactly as the oracle runs it after
    /// `GameManager_ProcessTeamMissionSupplyUnits`.
    ///
    /// `false` — the sequence already ran for this match (a repeated trigger is
    /// ignored).
    pub fn begin_match_landing_sequence(&mut self) -> bool {
        if self.presentation.panel_anim.phase() != panel_anim::PanelPhase::Rest {
            return false;
        }

        self.open_panel();
        self.presentation.landing_anim.start();
        // `GameManager_InitGame` (`game_manager.cpp:2510-2511`): the advisor opens
        // the match with `PlayVoice(V_M053, V_F053)`. The landing sequence is the
        // first frame of every match entry (local, network and loaded mission).
        self.play_sfx(crate::sfx::Sfx::TurnStart);

        true
    }
    /// Advances the arrival zoom by the real frame time; `Some(level)` — the zoom
    /// level applied this frame. `dt = 0` (QA/golden/headless frames) never moves
    /// the camera.
    ///
    /// `Viewport::MIN_ZOOM` is 8 (the original's 4 is below the port's scale
    /// range), so the first step of the oracle's series shows 8; `8 → 64` is exact.
    pub fn advance_landing_animation(&mut self, dt: f32) -> Option<u32> {
        let level = self.presentation.landing_anim.advance(dt)?;
        self.viewport.set_zoom(level);

        Some(self.viewport.zoom())
    }
    /// `true` while the arrival zoom runs.
    pub fn landing_animation_running(&self) -> bool {
        self.presentation.landing_anim.is_running()
    }
    /// Offset of the panel cover halves in pixels, `None` — the plates are not on
    /// screen and the panel shows the interface.
    pub fn panel_cover_offset(&self) -> Option<i32> {
        self.presentation.panel_anim.cover_offset()
    }
    /// `true` while `OpenPanel` runs.
    ///
    /// The original draws the live panel controls only after the animation
    /// (`GameManager_MenuAnimateDisplayControls` is called after
    /// `GameManager_LandingSequence.OpenPanel()`, `game_manager.cpp:1907/1970`), so
    /// the revealed strip shows the static `FRAMEPIC` chrome until the plates are
    /// gone.
    pub fn panel_opening(&self) -> bool {
        self.presentation.panel_anim.phase() == panel_anim::PanelPhase::Opening
    }
    /// `true` while `ClosePanel` runs — the driver defers leaving the match until
    /// the cover is back.
    pub fn panel_closing(&self) -> bool {
        self.presentation.panel_anim.phase() == panel_anim::PanelPhase::Closing
    }
    /// Whether the local player observes a peer's open turn in a **Turn Based**
    /// network match — `GameManager_IsActiveTurn` (`game_manager.cpp:8296`) is
    /// false for the local team then, so the map gives no orders and the End Turn
    /// button does not queue a turn close. A simultaneous round keeps the local
    /// interface (the active team stays the local one).
    pub fn network_foreign_turn(&self) -> bool {
        let state = self.state_ref();

        state.network_game()
            && state.play_mode() == max_core::enums::PlayMode::TurnBased
            && state.active_turn_team() != state.player_team()
    }
    /// Whether the pause dialog is open.
    pub fn pause_dialog(&self) -> Option<&dialog::DialogMenu> {
        self.pause_dialog.as_ref()
    }
    /// Opens the pause — `PauseMenu_Menu` (`menu.cpp:1747`): only in a match,
    /// ticks and the turn timer stop (C++ adjusts
    /// `menu_turn_timer_value` for the duration of the dialog).
    pub fn open_pause_dialog(&mut self) -> bool {
        if self.local.is_none() || self.pause_dialog.is_some() {
            return false;
        }

        self.pause_was_paused = self.local.as_ref().is_some_and(|local| local.paused);

        if let Some(local) = self.local.as_mut() {
            local.paused = true;
        }

        self.pause_dialog = Some(dialog::DialogMenu::pause().with_area(self.map_rect()));
        self.play_sfx(sfx::Sfx::Button);
        true
    }
    /// Input in the pause dialog; `OK`/`Enter`/`Esc` close it.
    pub fn pause_dialog_input(&mut self, event: InputEvent) -> Option<dialog::DialogAction> {
        let mut dialog = self.pause_dialog.take()?;
        let action = dialog.input(event);

        match action {
            dialog::DialogAction::None => {
                self.pause_dialog = Some(dialog);
            }
            dialog::DialogAction::Close => {
                if let Some(local) = self.local.as_mut() {
                    local.paused = self.pause_was_paused;
                }
                self.play_sfx(if matches!(event, InputEvent::Key(ui::Key::Escape)) {
                    sfx::Sfx::Cancel
                } else {
                    sfx::Sfx::Done
                });
            }
        }

        Some(action)
    }
    /// Whether the mission-goal modal is open (`GameManager_MenuClickChatGoalButton`
    /// → `MessageManager_DrawMessage(..., MESSAGE_BOX_MODAL)`).
    pub fn goal_dialog(&self) -> Option<&dialog::DialogMenu> {
        self.goal_dialog.as_ref()
    }
    /// Opens the mission-goal modal with `"{title}\n\n{description}"`
    /// (`game_manager.cpp:3907-3913`) in a `DialogMenu`.
    ///
    /// `false` — a modal is already open, the match is a network game, or the
    /// mission has no description (the oracle shows nothing in those cases). The
    /// modal does not pause the match: the oracle's `DialogMenu::Run` keeps
    /// processing the game while it is open (`dialogmenu.cpp:198-217`).
    pub fn open_goal_dialog(&mut self) -> bool {
        if self.goal_dialog.is_some() || self.state_ref().network_game() {
            return false;
        }
        let Some(text) = self
            .mission_goal
            .as_ref()
            .filter(|goal| !goal.description().is_empty())
            .map(mission::MissionGoal::text)
        else {
            return false;
        };
        let area = self.map_rect();

        self.goal_dialog = Some(
            dialog::DialogMenu::new(&text, helpmenu::HelpPlacement::Game, false).with_area(area),
        );
        true
    }
    /// Input in the mission-goal modal; `OK`/`Enter`/`Esc` close it.
    pub fn goal_dialog_input(&mut self, event: InputEvent) -> Option<dialog::DialogAction> {
        let mut dialog = self.goal_dialog.take()?;
        let action = dialog.input(event);

        match action {
            dialog::DialogAction::None => {
                self.goal_dialog = Some(dialog);
            }
            dialog::DialogAction::Close => {
                self.play_sfx(if matches!(event, InputEvent::Key(ui::Key::Escape)) {
                    sfx::Sfx::Cancel
                } else {
                    sfx::Sfx::Done
                });
            }
        }

        Some(action)
    }
    /// The open exit confirmation, if any.
    pub fn exit_dialog(&self) -> Option<&crate::exit_dialog::ExitDialog> {
        self.exit_dialog.as_ref()
    }
    /// Opens the match-exit confirmation. The local match is paused while the
    /// window is open (`OKCancelMenu` blocks `GameManager_ProcessState` in C++).
    ///
    /// Returns `false` when the dialog is already open or no match is running.
    pub fn open_exit_dialog(&mut self) -> bool {
        if self.exit_dialog.is_some() || self.local.is_none() {
            return false;
        }

        self.exit_was_paused = self.local.as_ref().is_some_and(|local| local.paused);

        if let Some(local) = self.local.as_mut() {
            local.paused = true;
        }

        self.exit_dialog = Some(crate::exit_dialog::ExitDialog::new().with_area(self.map_rect()));
        self.play_sfx(sfx::Sfx::Button);
        true
    }
    /// Input in the exit confirmation.
    ///
    /// `Ok` leaves the dialog open decision to the caller (it then leaves the
    /// match); `Cancel`/`Esc`/`Enter` (the default button) close it and restore
    /// the pause state. Returns the choice; `None` — the dialog was not open.
    pub fn exit_dialog_input(
        &mut self,
        event: InputEvent,
    ) -> Option<crate::exit_dialog::ExitChoice> {
        use crate::exit_dialog::ExitChoice;

        let dialog = self.exit_dialog.clone()?;
        let choice = dialog.input(event);

        match choice {
            ExitChoice::None => {}
            ExitChoice::Ok => {
                // The caller leaves the match; the window must not stay open.
                self.exit_dialog = None;
                self.play_sfx(sfx::Sfx::Done);
            }
            ExitChoice::Cancel => {
                self.close_exit_dialog();
            }
        }

        Some(choice)
    }
    /// Closes the exit confirmation without leaving the match, restoring the
    /// pause state the match had before (`Cancel`).
    pub fn close_exit_dialog(&mut self) {
        if self.exit_dialog.take().is_none() {
            return;
        }

        if let Some(local) = self.local.as_mut() {
            local.paused = self.exit_was_paused;
        }

        self.play_sfx(sfx::Sfx::Cancel);
    }
}
