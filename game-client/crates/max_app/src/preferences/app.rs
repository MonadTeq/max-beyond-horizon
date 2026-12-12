//! The preferences dialog bridge into the application session (`App<D>`).
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

// Preferences are carried by every application type: the session input path is
// generic over the dispatcher (stage C §4.2), and the network application must
// accept a settings change from the `Preferences` dialog too.
impl<D: Dispatcher> crate::App<D> {
    /// Replaces the settings (effects/sound are applied by rendering/the audio layer).
    pub fn set_preferences(&mut self, preferences: Preferences) {
        self.preferences = preferences;
        self.sync_preferences_to_game();
    }

    /// Applies the settings that live in a match to the current session.
    ///
    /// * `timer`/`endturn` — `GameManager_UpdateGui` reads them from `settings` at
    ///   the start of each turn (`game_manager.cpp:2416-2471`), so a new
    ///   match gets them at start, and a change in game takes effect from the next
    ///   turn;
    /// * `enemy_halt` — `Access_UpdateMapStatus` reads the setting on every
    ///   unit step (`access.cpp:830`), so the state field is updated
    ///   immediately.
    ///
    /// B2 audit — `set_enemy_halt` is a **preference install**, not a UI
    /// simulation mutation: the flag is not part of `GameState::snapshot_bytes`
    /// (the snapshot carries `network_game`/`settings_effects`/`disable_fire`/
    /// `real_time` only), it is a local rules switch read by `Access_UpdateMapStatus`
    /// on every step, and C++ has no packet for it. `Preferences` is outside the
    /// snapshot by design (`sdl-ui-integration.md` §4, "debug-Preferences — чисто
    /// UI-настройки, вне снапшота").
    ///
    /// The debug section (`debug`, `disable_fire`, `real_time`, team slots) is **not**
    /// applied here: C++ re-reads it only after the dialog closes, so it goes through
    /// [`Self::install_debug_preferences`] from the dialog path.
    fn sync_preferences_to_game(&mut self) {
        let enemy_halt = self.preferences.enemy_halt;
        self.universe.set_enemy_halt(enemy_halt);

        // "Double Unit Steps" (`GameManager_FastMovement`, `game_manager.cpp:3027`):
        // the turn-close drain walks the closing routes twice as fast. Not part of
        // the snapshot — it only spaces passes of the same simulation, so the
        // archive digest does not move.
        self.universe
            .set_fast_movement(self.preferences.fast_movement);

        if let Some(local) = self.local.as_mut() {
            local.setup.timer = self.preferences.turn_timer.max(0) as u32;
            local.setup.endturn = self.preferences.endturn.max(0) as u32;
        }
    }

    /// Installs the debug section (`invalid`) into the live match.
    ///
    /// Oracle: `GameManager_MenuClickPreferencesButton` (`game_manager.cpp:3925-3943`)
    /// runs right after `menu_preferences_window` returns and copies the settings the
    /// window can change into the running game — `GameManager_RealTime` (`real_time`)
    /// and `UnitsManager_TeamInfo[team].team_type` for the four playing teams. The
    /// port does the same here, and `disable_fire` too (C++ reads it live at every
    /// use; the dialog is modal, so installing it at close is indistinguishable).
    ///
    /// This is the **install** channel, not a UI mutation (rule C3, SDL/UI Stage B2
    /// item 7 "install/preferences"): the switches travel through the narrow facade
    /// API (`set_disable_fire`, `set_real_time`, `set_team_type`) exactly like
    /// `enemy_halt` does, never as a `GameState` write from the dialog.
    ///
    /// `disable_fire`, `real_time` and the team types are canonical digest fields
    /// ([`max_core::game::GameState::snapshot_bytes`]), so changing one moves
    /// `snapshot_bytes` by design: C++ carries `real_time`/`disable_fire` in the match
    /// setup packet (`remote.cpp:2469-2471`) and the team slots are part of
    /// `UnitsManager_TeamInfo`. With the gate off nothing is installed, so the digest
    /// does not move. In a network match a switch therefore desyncs the peers — a
    /// deliberate property of the developer tool, and C++ behaves the same way (no
    /// packet synchronizes the team slots after the dialog).
    fn install_debug_preferences(&mut self) {
        let (disable_fire, real_time, team_players) = (
            self.preferences.disable_fire,
            self.preferences.real_time,
            self.preferences.team_players,
        );

        self.universe.set_disable_fire(disable_fire);
        self.universe.set_real_time(real_time);

        for (slot, kind) in team_players.iter().enumerate() {
            self.universe.set_team_type(TeamId(slot as u8), *kind);
        }
    }

    /// Settings file: an explicit save directory, otherwise the player-data root
    /// (`<user_dir>/preferences.ini`; C++ `settings.json` in `FilePathGamePref`).
    ///
    /// An explicit `AppConfig::save_dir` (the library/QA path) keeps the file next
    /// to the saves (the historical behavior and the tests); in the portable
    /// catalog it lives at the install folder root next to `settings.jsonc`
    /// (`distro-installers.md` §B), so a player can copy the catalog as a whole and
    /// never writes into the original game folder.
    pub fn preferences_path(&self) -> PathBuf {
        let config = self.config();

        config
            .save_dir
            .clone()
            .or_else(|| config.user_dir.clone())
            .or_else(|| config.game_root.clone())
            .unwrap_or_else(|| self.save_dir())
            .join("preferences.ini")
    }

    /// Saves the settings to disk; an error goes to the HUD log (no crash).
    pub fn persist_preferences(&mut self) {
        let path = self.preferences_path();

        if let Err(error) = self.preferences.save_file(&path) {
            self.hud.push_log(format!(
                "Preferences: не удалось сохранить {}: {error}",
                path.display()
            ));
        }
    }
}

impl<D: Dispatcher> crate::App<D> {
    /// Current user settings.
    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    /// Debug observation mode: the fog of war is not drawn (`--no-fow` /
    /// `no_fow=1`). Presentation only — the simulation state and the digest do
    /// not see it.
    pub fn no_fow(&self) -> bool {
        self.preferences.no_fow
    }

    /// Switches the debug observation mode (see [`Self::no_fow`]).
    pub fn set_no_fow(&mut self, enabled: bool) {
        self.preferences.no_fow = enabled;
    }

    /// Whether visual effects are enabled (`settings["effects"]`).
    pub fn effects_enabled(&self) -> bool {
        self.preferences.effects
    }

    /// Whether SFX sound is enabled (`!disable_fx`).
    pub fn sound_enabled(&self) -> bool {
        self.preferences.sound_enabled()
    }

    /// Loads `preferences.ini`, if present (interactive launch only).
    pub fn load_preferences_from_disk(&mut self) -> bool {
        let path = self.preferences_path();
        let Some(preferences) = Preferences::load_file(&path) else {
            return false;
        };

        self.preferences = preferences;
        true
    }

    /// Open `Preferences` dialog; `None` — closed.
    pub fn preferences_dialog(&self) -> Option<&PreferencesDialog> {
        self.preferences_dialog.as_ref()
    }

    /// Open dialog for input/QA.
    pub fn preferences_dialog_mut(&mut self) -> Option<&mut PreferencesDialog> {
        self.preferences_dialog.as_mut()
    }

    /// Values of the read-only labels (`Play Mode`, `Computer Player(s)`, …).
    pub fn preferences_info(&self) -> PreferencesInfo {
        match self.local() {
            Some(local) => PreferencesInfo {
                play_mode: local.setup.play_mode,
                opponent: Opponent::try_from(local.setup.opponent).unwrap_or(Opponent::Average),
                victory_limit: local.setup.victory_limit,
                victory_type: local.setup.victory_type,
            },
            None => PreferencesInfo::default(),
        }
    }

    /// Opens `Preferences` (panel button, `PREFSPIC`).
    ///
    /// Returns `false` if the dialog is already open or another modal
    /// screen is open (in C++ the main menu is disabled at that time
    /// `GameManager_DisableMainMenu`).
    pub fn open_preferences(&mut self) -> bool {
        if self.preferences_dialog.is_some()
            || self.help.is_some()
            || self.build_menu.is_some()
            || self.save_load.is_some()
            || self.upgrade_menu.is_some()
            || self.research_menu.is_some()
            || self.unit_menu.is_some()
            || self.alloc_menu.is_some()
        {
            return false;
        }

        let info = self.preferences_info();
        // C++ `PREFSPIC`: the `Player Name:` field is bound to
        // `menu_team_name_setting[team]` — the name of the team the dialog
        // opener plays (`optionsmenu.cpp:172-181`), not to the global
        // `player_name` from the main menu.
        let mut draft = self.preferences.clone();

        if let Some(local) = self.local.as_ref() {
            draft.player_name = local.display_name(self.state_ref().player_team());
        }

        // The debug section: C++ reads these six values from `settings`, which the
        // `ChoosePlayerMenu` and the previous dialog wrote, so the window always shows
        // what is installed. The port keeps the authoritative copy in the live match
        // (`GameManager_RealTime`, `UnitsManager_TeamInfo`), therefore the draft starts
        // from the installed values. Reading the state is allowed for the UI; writing
        // happens only when the dialog closes, through the narrow install API
        // (`GameManager_MenuClickPreferencesButton`, `game_manager.cpp:3925-3943`).
        let debug_installed = debug_section_enabled(&draft);

        if debug_installed {
            let state = self.state_ref();
            draft.disable_fire = state.disable_fire();
            draft.real_time = state.real_time();

            for (slot, kind) in draft.team_players.iter_mut().enumerate() {
                if let Some(info) = state.team(TeamId(slot as u8)) {
                    *kind = info.team_type;
                }
            }
        }

        let mut dialog = PreferencesDialog::new(PreferencesVariant::InGame, draft, info);
        // `Cancel` restores the application values at the moment of opening: the name
        // field shows the team name, but the global `player_name` changes
        // only on `Done` (like `SetStringValue` in `OptionsMenu::Run`). The debug
        // section restores the values that are installed right now, so `Cancel`
        // leaves the match untouched.
        dialog.initial = self.preferences.clone();

        if dialog.has_debug_section() {
            dialog.initial.disable_fire = dialog.draft.disable_fire;
            dialog.initial.real_time = dialog.draft.real_time;
            dialog.initial.team_players = dialog.draft.team_players;
        }

        self.preferences_dialog = Some(dialog);
        true
    }

    /// Closes the dialog (without saving).
    pub fn close_preferences(&mut self) {
        self.preferences_dialog = None;
    }

    /// Input in the open dialog; `None` — the dialog is closed.
    ///
    /// `Changed` applies the draft immediately (like `SetNumericValue`/`SetVolume` in
    /// C++), `Done` saves to the file, `Cancel` restores the opening snapshot.
    pub fn preferences_input(&mut self, event: InputEvent) -> Option<PreferencesAction> {
        let mut dialog = self.preferences_dialog.take()?;
        let action = dialog.input(event);

        match action {
            PreferencesAction::Changed => {
                // C++ `OptionsMenu`: checkboxes and sliders write `settings` immediately
                // (`SetVolume`/`SetNumericValue`), while EDIT_STR/EDIT_INT — only
                // on `Done` (`optionsmenu.cpp:533-560`). Therefore the draft is
                // applied entirely except for the input fields, which keep the value
                // the dialog opened with (`dialog.initial`; for the debug team slots
                // that is the installed one, see `open_preferences`).
                let mut applied = dialog.draft.clone();
                applied.player_name = dialog.initial.player_name.clone();
                applied.host_address = dialog.initial.host_address.clone();
                applied.host_port = dialog.initial.host_port;
                applied.turn_timer = dialog.initial.turn_timer;
                applied.endturn = dialog.initial.endturn;
                applied.team_players = dialog.initial.team_players;

                self.preferences = applied;
                self.sync_preferences_to_game();
                self.preferences_dialog = Some(dialog);
            }
            PreferencesAction::None | PreferencesAction::Help => {
                self.preferences_dialog = Some(dialog);
            }
            // No video rows exist in `PREFSPIC` (the free block of `SETUPPIC` is
            // filled by the `preferences` section here), so the choice can only be
            // a no-op; the dialog state is kept as it is.
            PreferencesAction::Video(_) | PreferencesAction::GpuAdapter(_) => {
                self.preferences_dialog = Some(dialog);
            }
            PreferencesAction::Done => {
                self.preferences = dialog.draft.clone();
                // C++ `OptionsMenu` `PREFSPIC` on `Done` writes the entered name
                // both to `player_name` and to `menu_team_name_setting[team]`
                // (`optionsmenu.cpp:548-560`): the team name changes immediately.
                let player_team = self.state_ref().player_team();
                if let Some(local) = self.local.as_mut() {
                    local.rename_team(player_team, dialog.draft.player_name.clone());
                }
                self.sync_preferences_to_game();

                // `GameManager_MenuClickPreferencesButton` (`game_manager.cpp:3925`)
                // re-reads the settings once `OptionsMenu::Run` returns; the debug
                // switches are installed there, through the narrow facade API.
                if dialog.has_debug_section() {
                    self.install_debug_preferences();
                }

                self.persist_preferences();
                self.hud.push_log("Preferences saved");
            }
            PreferencesAction::Cancel => {
                self.preferences = dialog.initial.clone();
                self.sync_preferences_to_game();

                // The restored snapshot holds the values the dialog opened with, so this
                // install puts back exactly what was running before the dialog.
                if dialog.has_debug_section() {
                    self.install_debug_preferences();
                }
            }
        }

        Some(action)
    }
}
