//! Per-turn UAT autosaves (`--uat`, `--autosave-every-turn`).
//!
//! A UAT run keeps **every** completed turn on disk as `save<turn>.dta` in
//! [`crate::App::uat_saves_dir`]. The ordinary autosave (C++ `SETUP.auto_save`)
//! overwrites [`AUTOSAVE_SLOT`] = 10 at every round, so a crash keeps only the
//! last one; the UAT files are additive, one per turn, and never touch slot 10.
//!
//! The hook is the end of the turn — the same instant the oracle autosaves
//! (`GameManager_UpdateGui` of the round's first team, `game_manager.cpp:2500`,
//! see `local_finish_round`). The file is a regular V70 save
//! ([`crate::App::save_v70_to`]); it can be loaded back with
//! `App::load_v70_path`/the save window. The per-turn write adds no state: the
//! snapshot/CRC of the match are unchanged by the diagnostic ([`App::tick`]
//! stays byte-for-byte the same).

use super::*;

/// Directory name of the UAT artifacts inside the game catalog.
pub const UAT_DIR: &str = "qa-uat";
/// Directory name of the per-turn saves inside [`UAT_DIR`].
pub const UAT_SAVES_DIR: &str = "saves";
/// Extension of the per-turn saves (a custom-category V70 save).
pub const UAT_SAVE_EXTENSION: &str = "dta";

impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// Whether the per-turn UAT autosave is enabled.
    pub fn autosave_every_turn(&self) -> bool {
        self.config().autosave_every_turn
    }

    /// Directory of the per-turn UAT autosaves.
    ///
    /// Resolution: the explicit `--uat-save-dir`/[`crate::AppConfig::uat_saves_dir`],
    /// otherwise `<user_dir>/qa-uat/saves` of the player-data root. The launch
    /// code resolves the directory once, so a run never writes next to the
    /// read-only oracle data; a library caller without all path fields gets the
    /// working-directory default `qa-uat/saves` (tests set the directory
    /// explicitly).
    pub fn uat_saves_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .uat_saves_dir
            .clone()
            .or_else(|| {
                config
                    .user_dir
                    .clone()
                    .or_else(|| config.game_root.clone())
                    .map(|root| root.join(UAT_DIR).join(UAT_SAVES_DIR))
            })
            .unwrap_or_else(|| PathBuf::from(UAT_DIR).join(UAT_SAVES_DIR))
    }

    /// Writes `save<turn>.dta` of the current turn into [`Self::uat_saves_dir`].
    ///
    /// Called at the end of the round from `local_finish_round`, after
    /// [`Self::autosave`]. `None` — the feature is off, no local match is running
    /// or the write failed (the failure is reported through the HUD log; a UAT
    /// artifact must never break the match).
    ///
    /// The turn number is the one the state has **after** `finish_turn`: the save
    /// holds the state the next turn starts from, i.e. the completed turn is on
    /// disk. A crash during turn `N` therefore leaves at most `save<N>.dta`
    /// written at the end of turn `N - 1` — the last save before the crash.
    pub fn uat_autosave(&mut self) -> Option<PathBuf> {
        if !self.autosave_every_turn() || !self.local_active() {
            return None;
        }

        let turn = self.state_ref().turn_counter();
        let dir = self.uat_saves_dir();

        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.hud.push_log(format!(
                "UAT autosave failed: cannot create {}: {error}",
                dir.display()
            ));
            return None;
        }

        let path = dir.join(uat_file_name(turn));
        // No `.bak`: every turn has its own file, so a previous slot cannot be
        // overwritten and the autosave rotation of slot 10 does not apply.
        if let Err(error) = self.save_v70_to(&path, &uat_save_name(turn)) {
            self.hud.push_log(format!("UAT autosave failed: {error}"));
            return None;
        }

        self.hud
            .push_log(format!("UAT autosave: {}", path.display()));
        Some(path)
    }
}

/// `save<turn>.dta` — the per-turn UAT artifact.
fn uat_file_name(turn: i32) -> String {
    format!("save{turn}.{UAT_SAVE_EXTENSION}")
}

/// Save name of a per-turn UAT artifact (≤ 29 characters, like V70).
fn uat_save_name(turn: i32) -> String {
    format!("(UAT turn {turn})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_artifact_name_follows_the_slot_convention() {
        assert_eq!(uat_file_name(3), "save3.dta");
        assert_eq!(uat_save_name(3), "(UAT turn 3)");
        assert!(
            uat_save_name(i32::MAX).len() <= 29,
            "the V70 save name fits the 30-byte field"
        );
    }
}
