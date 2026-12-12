//! The save/load bridge into the application session (`App<D>`).
//!
//! Split from `saveload` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// Match category for file/slot names.
    pub fn save_category(&self) -> MissionCategory {
        if self.local().is_some_and(|local| local.is_hot_seat()) {
            MissionCategory::HotSeat
        } else {
            self.state_ref().mission_category()
        }
    }

    /// Open save/load window.
    pub fn save_load(&self) -> Option<&SaveLoadMenu> {
        self.save_load.as_ref()
    }

    /// The editable window.
    pub fn save_load_mut(&mut self) -> Option<&mut SaveLoadMenu> {
        self.save_load.as_mut()
    }

    /// Closes the window.
    pub fn close_save_load(&mut self) {
        self.save_load = None;
    }

    /// Opens the save window (`File` button, `Alt+F` in C++).
    ///
    /// The window opens in a lockstep session too: the oracle's `FILES` button
    /// always calls `GameManager_MenuClickFileButton(true)` (`game_manager.cpp:3957-3965`),
    /// i.e. the `Save/Load Menu` with saving allowed, and saving in a network game
    /// writes the local file after broadcasting packet 16 (`saveloadmenu.cpp:415-435`).
    /// The port has no packet 16, so the file is written from the local state only
    /// (saving does not mutate the simulation, so the peers cannot diverge); the
    /// oracle forbids **loading** in a network game and the Load action below keeps
    /// that refusal. The channel is the session capability (SDL/UI Stage C2).
    pub fn open_save_menu(&mut self, channel: SessionChannel) -> bool {
        if !channel.is_lockstep() && !self.local_active() {
            self.hud
                .push_log("Save requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let dir = self.save_root(category);
        let default = self
            .local()
            .map(|local| local.setup.player_name.clone())
            .unwrap_or_else(|| "Save".to_string());
        let mut menu = SaveLoadMenu::new(SaveLoadMode::Save, category, dir);
        menu.name = default.chars().take(29).collect();
        // The keyboard scenario "S → Enter" writes into the first free slot.
        if let Some(index) = menu.slots.iter().position(|slot| !slot.in_use) {
            menu.selected = Some(index);
        }
        self.save_load = Some(menu);
        true
    }

    /// Opens the load window (C++ `Alt+L`).
    ///
    /// In the network loading is forbidden in the original too (`saveloadmenu.cpp:461`);
    /// the warning is `_(1fc6)`/`_(5504)` "Unable to load a saved game while remote
    /// play in progress." (`game_manager.cpp:5533-5535`, `saveloadmenu.cpp:459-467`).
    pub fn open_load_menu(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud
                .push_log("Unable to load a saved game while remote play in progress.");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Load requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let dir = self.save_root(category);
        self.save_load = Some(SaveLoadMenu::new(SaveLoadMode::Load, category, dir));
        true
    }

    /// Saves the match into a slot (`save<slot>.<ext>`).
    ///
    /// The directory follows the category ([`Self::save_root`], S1.4); the write
    /// goes through [`Self::save_v70_to`], so the quick save (S1.3) and the window
    /// share one format.
    pub fn save_game_to_slot(&mut self, slot: i32, save_name: &str) -> Result<PathBuf, String> {
        let category = self.save_category();
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        self.save_v70_to(&path, save_name)?;
        Ok(path)
    }

    /// Writes the V70 save of the current match to the path (no backup — C++
    /// `SaveLoadMenu_Save(..., backup = false)`).
    pub fn save_v70_to(
        &mut self,
        path: impl AsRef<Path>,
        save_name: &str,
    ) -> Result<usize, String> {
        self.save_v70_to_backup(path.as_ref(), save_name, false)
    }

    /// Writes the V70 save and, when `backup`, moves the previous file to `.bak`
    /// first (C++ `SaveLoadMenu_Save(..., backup)`, `saveloadmenu.cpp:593-603`).
    ///
    /// `backup = true` is used by the autosave only (`game_manager.cpp:2507`);
    /// the menu and the quick save pass `false` exactly like the oracle.
    pub fn save_v70_to_backup(
        &mut self,
        path: &Path,
        save_name: &str,
        backup: bool,
    ) -> Result<usize, String> {
        // The player-data root is created by the game: an installed build starts
        // with an empty install folder, so `saves/`/`missions/` do not exist yet
        // (`distro-installers.md` §B, the `--user-dir` root).
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("не удалось создать {}: {error}", parent.display()))?;
        }
        // C++: `CreateBackup` runs before `SaveLoad_Save`, so the previous file is
        // already the `.bak` when the new one is written.
        if backup {
            SaveLoadMenu::create_backup(path);
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = self.save_v70_bytes_for(save_name, &file_name)?;
        std::fs::write(path, &bytes)
            .map_err(|error| format!("не удалось записать {}: {error}", path.display()))?;
        Ok(bytes.len())
    }

    /// V70 save bytes of the current match (with [`SaveMeta`] updated).
    ///
    /// No slot file name is known here, so the seed addition of
    /// [`save_seed`] gets an empty name; a real write path uses
    /// [`Self::save_v70_bytes_for`].
    pub fn save_v70_bytes(&mut self, save_name: &str) -> Result<Vec<u8>, String> {
        self.save_v70_bytes_for(save_name, "")
    }

    /// V70 save bytes with the slot's file name for the seed
    /// (C++ `SaveLoadMenu_Save` adds every byte of `file_name`).
    pub fn save_v70_bytes_for(
        &mut self,
        save_name: &str,
        file_name: &str,
    ) -> Result<Vec<u8>, String> {
        self.sync_save_meta(save_name, file_name);
        self.state_ref()
            .to_save_bytes()
            .map_err(|error| format!("V70-запись: {error}"))
    }

    /// Updates the "external" fields of the save before writing: name, RNG seed,
    /// turn timer, the player's UI fields and the team message log.
    fn sync_save_meta(&mut self, save_name: &str, file_name: &str) {
        let team = usize::from(self.state_ref().player_team().0).min(3);
        let rng_word = self.state_ref().rng().state()[0];
        let seed = save_seed(file_name, rng_word);
        let timer_left = self
            .local()
            .map(|local| local.timer_left.ceil().max(0.0) as u16)
            .unwrap_or(0);
        let (center_x, center_y) = self.viewport().center();
        let zoom = self.viewport().zoom();
        let messages: Vec<String> = self.hud().log.lines().to_vec();
        let camera_x = (center_x / 64).clamp(0, 111) as i16;
        let camera_y = (center_y / 64).clamp(0, 111) as i16;
        let existing = self.state_ref().save_meta().message_logs[team].len();
        let zoom_level = zoom.min(u32::from(u16::MAX)) as u16;

        let preferences = self.preferences().to_ini();
        // `SaveLoad_Save` (`saveload.cpp:426,502-511`): the team name —
        // `menu_team_name_setting` (edited by the in-game `OptionsMenu`), the timers —
        // the current `settings["timer"]`/`["endturn"]` (they could have been changed by
        // `Preferences` after the match started).
        let live_names: Vec<(usize, String)> = self
            .local()
            .map(|local| {
                (0..4)
                    .filter(|team| local.setup.team_types[*team] != TeamKind::None)
                    .map(|team| (team, local.display_name(max_core::TeamId(team as u8))))
                    .collect()
            })
            .unwrap_or_default();
        let (turn_timer, endturn) = (
            self.preferences().turn_timer.max(0),
            self.preferences().endturn.max(0),
        );
        // B2 audit — save/meta install, not a simulation mutation: `save_meta`
        // holds the V70 header/preferences/camera data written by `SaveLoad_Save`
        // and is not part of `GameState::snapshot_bytes`; no `Command` exists for
        // it, and it is written only while assembling a save file.
        let meta = self.universe.save_meta_mut();
        SaveMeta::set_name(&mut meta.save_name, save_name);
        // S1.1: the fresh save-time seed (deterministic replacement of C++ `time()`).
        meta.rng_seed = seed;
        meta.turn_timer = timer_left;
        meta.turn_timer_time = turn_timer.clamp(0, i32::from(u16::MAX)) as u16;
        meta.endturn_time = endturn.clamp(0, i32::from(u16::MAX)) as u16;
        meta.ini_options.turn_timer = turn_timer;
        meta.ini_options.endturn = endturn;
        for (team, name) in live_names {
            SaveMeta::set_name(&mut meta.team_names[team], &name);
        }
        // `IniPreferences` (7 × `signed int`): the current player settings, as
        // `SaveLoad_Save` (`saveload.cpp:547` — `settings->GetNumericValue`).
        meta.ini_preferences = preferences;
        // Camera/zoom of the player — like `GameManager_GuiSwitchTeam` + `CTInfo`.
        meta.team_ui[team].camera_position = max_core::geo::Point::new(camera_x, camera_y);
        meta.team_ui[team].zoom_level = zoom_level;
        // UI log → the team's `MessageLogList` (V70): only new lines.
        for line in messages.iter().skip(existing.min(messages.len())) {
            let mut text = line.chars().take(120).collect::<String>().into_bytes();
            text.push(0);
            meta.message_logs[team].push(max_core::save::MessageLogEntry {
                text,
                unit_object_index: 0,
                unit: None,
                point: max_core::geo::Point::new(camera_x, camera_y),
                is_alert_message: false,
                id: 0xFFFF,
            });
        }
    }

    /// End-of-turn autosave (C++ `SETUP.auto_save`, slot 10).
    ///
    /// C++ writes it on entering `GameManager_UpdateGui` of the round's first team
    /// (`game_manager.cpp:2500`) — see `local::local_finish_round`. The call passes
    /// `backup = true` (`game_manager.cpp:2507`), so an overwritten autosave keeps
    /// the previous file as `save10.bak` (S1.2).
    pub fn autosave(&mut self) -> Option<PathBuf> {
        if !self.config().autosave || !self.preferences().auto_save || !self.local_active() {
            return None;
        }
        let name = format!("(Turn {})", self.state_ref().turn_counter());
        let category = self.save_category();
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, AUTOSAVE_SLOT);
        if let Err(error) = self.save_v70_to_backup(&path, &name, true) {
            self.hud.push_log(format!("Autosave failed: {error}"));
            return None;
        }
        self.hud.push_log(format!("Autosave: {}", path.display()));
        Some(path)
    }

    // -----------------------------------------------------------------------
    // S1.3 — quick save/load into the last slot (`GameManager_SaveLoadGame`)
    // -----------------------------------------------------------------------

    /// The slot written or loaded last — C++ `SaveLoadMenu_SaveSlot`.
    pub const fn last_save_slot(&self) -> i32 {
        self.last_save_slot
    }

    /// Sets the quick save/load target (the window save handler does this after a
    /// successful write, `saveloadmenu.cpp:440`).
    pub fn set_last_save_slot(&mut self, slot: i32) {
        self.last_save_slot = slot;
    }

    /// Open `OKCancelMenu` of the quick save/load, if any.
    pub fn save_confirm(&self) -> Option<&SaveConfirm> {
        self.save_confirm.as_ref()
    }

    /// Forwards an input event to the open confirmation.
    pub fn save_confirm_input(&mut self, event: InputEvent) -> ConfirmChoice {
        self.save_confirm
            .as_ref()
            .map(|confirm| confirm.input(event))
            .unwrap_or(ConfirmChoice::None)
    }

    /// Closes the confirmation without an action (cancel/escape).
    pub fn close_save_confirm(&mut self) {
        self.save_confirm = None;
    }

    /// Takes the action of the confirmation and closes it.
    pub fn take_save_confirm_action(&mut self) -> Option<SaveConfirmAction> {
        self.save_confirm
            .take()
            .map(|confirm| confirm.action().clone())
    }

    /// `Alt+S` — C++ `GameManager_SaveLoadGame(true)` (`game_manager.cpp:4032`).
    ///
    /// If the last slot holds a valid save, opens the `OKCancelMenu` with the
    /// slot's existing name (`save_file_info.save_name`); otherwise falls back to
    /// the full save window (`GameManager_MenuClickFileButton`). A network game is
    /// not refused: the oracle broadcasts packet 16 and writes the file
    /// (`saveloadmenu.cpp:415-435`), and the port writes the local file (no
    /// simulation mutation, so the peers cannot diverge) — see
    /// [`Self::open_save_menu`].
    pub fn quick_save(&mut self, channel: SessionChannel) -> bool {
        if !channel.is_lockstep() && !self.local_active() {
            self.hud
                .push_log("Save requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let slot = self.last_save_slot;
        let file_name = SaveLoadMenu::file_name(category, slot);
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        let Some(save_name) = slot_save_name(&path) else {
            // `SaveLoad_GetSaveFileInfo` failed: C++ opens the full window.
            return self.open_save_menu(channel);
        };
        let caption = confirm_caption(CONFIRM_SAVE_CAPTION, &file_name, &save_name);
        self.save_confirm = Some(SaveConfirm::new(
            SaveConfirmAction::Save {
                slot,
                name: save_name,
            },
            &caption,
        ));
        true
    }

    /// `Alt+L` — C++ `GameManager_SaveLoadGame(false)` (`game_manager.cpp:4032`).
    ///
    /// The network refusal mirrors `saveloadmenu.cpp:461` («Save/Load is not
    /// available in a network game»); the fallback to the full window matches C++.
    pub fn quick_load(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud
                .push_log("Unable to load a saved game while remote play in progress.");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Load requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let slot = self.last_save_slot;
        let file_name = SaveLoadMenu::file_name(category, slot);
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        let Some(save_name) = slot_save_name(&path) else {
            return self.open_load_menu(channel);
        };
        self.save_confirm = Some(SaveConfirm::new(
            SaveConfirmAction::Load { slot },
            &confirm_caption(CONFIRM_LOAD_CAPTION, &file_name, &save_name),
        ));
        true
    }
}
