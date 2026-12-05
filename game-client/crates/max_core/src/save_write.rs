//! Writing V70 from live state — `GameState -> SaveFile` (P3).
//!
//! Oracle: `origins/max-cpp-port/src/saveload.cpp` (`SaveLoad_Save`), `teamunits.cpp`
//! (`TeamUnits::FileSave`), `unitinfo.cpp` (`UnitInfo::FileSave`),
//! `aiplayer.cpp` (`AiPlayer::FileSave`), `hash.cpp`/`heatmap.cpp`
//! (`FileSave`), plus the [`crate::save`] parser — it reads exactly these fields.
//!
//! # How the object number is built
//!
//! V70 is an object graph numbered by order of **first appearance** during traversal
//! (see [`crate::save`]). The numbers are not stored in `GameState`, so
//! [`build_save_file`] assigns them anew, repeating the traversal order of
//! the C++ writer:
//!
//! 1. `TeamUnits` of teams 0..3: 93 base `UnitValues`, 93 current (if
//!    current equals base — the object is shared) and complexes;
//! 2. the five `UnitInfo` lists in file order; the unit body — path,
//!    `base_values`, complex, `parent_unit`, `enemy_unit` (nested units
//!    first appear here);
//! 3. the remaining units (outside lists) — at the end, so nothing is lost.
//!
//! For a reference file loaded by [`GameState::from_save`], such a traversal
//! repeats the original numbers **byte for byte** — this is checked by
//! `tests/save_write.rs::save1_load_to_save_is_byte_identical`.
//!
//! # What is not recovered from runtime (honest defaults)
//!
//! * `markers[10]`, `screen_locations[6]`, `selected_unit`, `zoom_level`,
//!   `camera_position`, `display_button_*` — `TeamInfo` UI fields (state-model
//!   §6.3); C++ keeps them in `CTInfo`, our `GameState` — in
//!   [`SaveMeta::team_ui`] (transferred from the loaded save; when creating
//!   a game — `CTInfo::Reset` defaults).
//! * `AiPlayer::unused_v70`/`target_team_v70` — V70 fields that C++
//!   **reads and discards** (`aiplayer.cpp`); the values are transferred via
//!   [`SaveMeta`] so that the round-trip is byte-exact.
//! * `stats_gold_spent_on_upgrades` — C++ clamps ≥ 0 on load; the raw
//!   `int16_t` is in [`SaveMeta::team_gold_spent_raw`].
//! * Heat maps: C++ `HeatMap::LoadV70` clamps negatives to 0, and in
//!   memory a cell is `uint32_t`; back it is written as `min(127, value)` as `i8`.
//! * `MessageLog` — the UI log; transferred from [`SaveMeta::message_logs`].
//! * `movement_wait_count` (not part of V70), `experience` (for
//!   `COMMANDO`/`REGENERATING_UNIT` packed into `storage`), `transfer_cargo` and
//!   `stealth_dice_roll` (V70 stores them in `move_to_grid`) — not written, as
//!   in C++.

use std::collections::BTreeMap;

use crate::enums::{FileType, Opponent, Planet, TeamClan};
use crate::game::GameState;
use crate::geo::{Point, MAP_TILES};
use crate::hash::{MapHash, MapHashObject, UnitHash};
use crate::save::{
    AiPlayerState, GameManagerState, HeatMap, IniOptions, IniPreferences, MessageLogEntry,
    SaveFile, SaveFormatHeader, SaveTeamUnits, SaveUnit, SavedComplex, SavedUnitValues,
    SpottedUnit, SAVE_TEAM_COUNT,
};
use crate::team::{Complex, TeamInfoUi, TeamKind};
use crate::unit::{UnitId, UnitInfo, UnitListKind};
use crate::unit_values::{UnitValues, UNIT_COUNT};
mod layout;
mod meta;
mod write;

pub(crate) use self::layout::walk_unit;
pub(crate) use self::layout::Layout;
pub(crate) use self::layout::ObjectKey;
pub use self::meta::SaveMeta;
pub use self::meta::SAVE_UNIT_HASH_SIZE;
pub(crate) use self::write::build_save_file;
#[cfg(test)]
pub(crate) use self::write::heat_value;

impl GameState {
    /// V70 representation of the state (P3): object numbering is reassembled
    /// in the C++ writer's order, see [`build_save_file`].
    pub fn to_save(&self) -> SaveFile {
        build_save_file(self)
    }

    /// V70 save bytes of the current game.
    pub fn to_save_bytes(&self) -> Result<Vec<u8>, crate::save::SaveError> {
        self.to_save().to_bytes()
    }

    /// Replaces the save settings/service fields (used when creating
    /// a game and when saving from the UI).
    pub(crate) fn set_save_meta(&mut self, meta: SaveMeta) {
        self.save_meta = meta;
    }

    /// Appends a message to the team log (`MessageLogList`): it enters
    /// the V70 save, not the state digest.
    pub fn push_message(&mut self, team: u8, text: &str, point: Point, unit: Option<UnitId>) {
        let index = usize::from(team).min(SAVE_TEAM_COUNT - 1);
        let mut bytes = text.as_bytes().to_vec();
        // V70 writes `strlen + 1` — text with a terminating NUL.
        bytes.push(0);
        self.save_meta.message_logs[index].push(MessageLogEntry {
            text: bytes,
            unit_object_index: 0,
            unit,
            point,
            is_alert_message: false,
            id: 0xFFFF,
        });
    }
}

#[cfg(test)]
#[path = "save_write_tests.rs"]
mod tests;
