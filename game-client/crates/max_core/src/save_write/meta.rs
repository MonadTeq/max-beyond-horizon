//! Save metadata, team name fields and the default hash-table size.
//! Split from `save_write` under HR-2.2; behaviour-neutral.

use super::*;

/// `Hash_UnitHash` size in the V70 file (`hash.cpp`: 512 buckets in SAVE1/SAVE2).
pub const SAVE_UNIT_HASH_SIZE: u16 = 512;

/// V70 data that the simulation does not use but that is needed to write
/// a 1:1 save (P3).
///
/// Lives in [`GameState::save_meta`]. On load it is filled from the file
/// ([`SaveMeta::from_save`]), when creating a game — from settings
/// ([`SaveMeta::default`] + `max_app` fields). It does **not** enter the canonical
/// state digest (`GameState::snapshot_bytes`): it is not game state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveMeta {
    /// Header `save_game_type` (`FileType`).
    pub save_game_type: FileType,
    /// `save_name[30]` — the save name as raw bytes.
    pub save_name: [u8; 30],
    /// `header.world` — the game's planet.
    pub world: Planet,
    /// `team_name[4][30]` — team names.
    pub team_names: [[u8; 30]; 4],
    /// `rng_seed` — the game's RNG seed (V70 does not store the `Randomizer` state).
    pub rng_seed: u32,
    /// `header.opponent` — AI difficulty.
    pub opponent: Opponent,
    /// `turn_timer_time` — turn timer, seconds.
    pub turn_timer_time: u16,
    /// `endturn_time` — end-of-turn timer, seconds.
    pub endturn_time: u16,
    /// `IniOptions` (12 × `signed int`).
    pub ini_options: IniOptions,
    /// `IniPreferences` (7 × `signed int`).
    pub ini_preferences: IniPreferences,
    /// `TeamInfo` UI fields × 4 (`markers`/`screen_locations`/camera/zoom/buttons).
    pub team_ui: [TeamInfoUi; 4],
    /// Raw `stats_gold_spent_on_upgrades` × 4 (V70 `int16_t`).
    pub team_gold_spent_raw: [i16; 4],
    /// Header `team_type[PLAYER_TEAM_ALIEN]` (V70 writes the 5th slot, `CTInfo`
    /// does not store it).
    pub alien_team_type: TeamKind,
    /// Header `team_clan[PLAYER_TEAM_ALIEN]`.
    pub alien_team_clan: TeamClan,
    /// `AiPlayer::unused_v70` × 4 — C++ reads and discards it.
    pub ai_unused_v70: [i16; 4],
    /// `AiPlayer::target_team` × 4 (V70) — C++ reads and discards it.
    pub ai_target_team_v70: [i16; 4],
    /// Whether the team AI's `info_map` block was in the file (`ReadObjectCount != 0`).
    ///
    /// Reference V70 saves have no AI maps (C++ writes `item_count = 0`), while
    /// the `max_core` runtime always keeps a 112×112 map — without this flag writing
    /// would add 12,544 bytes per computer team.
    pub ai_has_info_map: [bool; 4],
    /// Whether the `mine_map` block was in the file.
    pub ai_has_mine_map: [bool; 4],
    /// `UnitHash` order as in the file: buckets → `UnitId`.
    ///
    /// C++ inserts units into a bucket on creation (`UnitsManager_DeployUnit`),
    /// so the order within a bucket is creation order, which at runtime cannot
    /// be derived from ids or lists. We transfer it from the loaded save,
    /// and append new units to the end of the bucket.
    pub unit_hash_order: Vec<Vec<UnitId>>,
    /// Message logs × 4 (`MessageLogList`).
    pub message_logs: [Vec<MessageLogEntry>; 4],
    /// Remaining turn timer in `GameManagerState` (seconds).
    pub turn_timer: u16,
    /// `Hash_UnitHash` size in the file (C++ 512; in the `max_core` runtime — 8192).
    pub unit_hash_size: u16,
    /// `Hash_MapHash` size in the file (original V70 saves — 512).
    pub map_hash_size: u16,
    /// `x_shift` from the `MapHash` header (2 for 512 buckets).
    pub map_hash_x_shift: u16,
    /// `MapHash` cells in file order: `(x, y, units)`.
    ///
    /// On load C++ **rehashes** the table to the current map size
    /// (`hash.cpp:240`), so the original bucket order cannot
    /// be derived from runtime; it is transferred here for byte-exact writing. On save
    /// the order is preserved for unchanged cells, new ones are appended to
    /// the end ([`build_save_file`]).
    pub map_hash_cells: Vec<(u16, u16, Vec<UnitId>)>,
}

impl Default for SaveMeta {
    fn default() -> Self {
        Self {
            save_game_type: FileType::Custom,
            save_name: [0; 30],
            world: Planet::Snowcrab,
            team_names: [[0; 30]; 4],
            rng_seed: 0,
            opponent: Opponent::Average,
            turn_timer_time: 0,
            endturn_time: 0,
            ini_options: IniOptions::default(),
            ini_preferences: IniPreferences::default(),
            team_ui: std::array::from_fn(|_| TeamInfoUi::default()),
            team_gold_spent_raw: [0; 4],
            alien_team_type: TeamKind::None,
            alien_team_clan: TeamClan::Random,
            ai_unused_v70: [0; 4],
            ai_target_team_v70: [0; 4],
            ai_has_info_map: [false; 4],
            ai_has_mine_map: [false; 4],
            unit_hash_order: Vec::new(),
            message_logs: std::array::from_fn(|_| Vec::new()),
            turn_timer: 0,
            unit_hash_size: SAVE_UNIT_HASH_SIZE,
            map_hash_size: SAVE_UNIT_HASH_SIZE,
            map_hash_x_shift: 2,
            map_hash_cells: Vec::new(),
        }
    }
}

impl SaveMeta {
    /// Extracts metadata from a parsed V70 file.
    pub fn from_save(save: &SaveFile) -> Self {
        let mut meta = Self::default();
        meta.save_game_type = save.header.save_game_type;
        meta.save_name = save.header.save_name;
        meta.world = save.header.world;
        meta.team_names = save.header.team_names;
        meta.rng_seed = save.header.rng_seed;
        meta.opponent = save.header.opponent;
        meta.turn_timer_time = save.header.turn_timer_time;
        meta.endturn_time = save.header.endturn_time;
        meta.ini_options = save.ini_options;
        meta.ini_preferences = save.ini_preferences;
        meta.team_ui = save.team_ui.clone();
        meta.team_gold_spent_raw = save.team_gold_spent_raw;
        meta.alien_team_type = save.header.team_type[SAVE_TEAM_COUNT];
        meta.alien_team_clan = save.header.team_clan[SAVE_TEAM_COUNT];
        for team in 0..SAVE_TEAM_COUNT {
            if let Some(ai) = save.ai_players[team].as_deref() {
                meta.ai_unused_v70[team] = ai.unused_v70;
                meta.ai_target_team_v70[team] = ai.target_team_v70;
                meta.ai_has_info_map[team] = ai.info_map.is_some();
                meta.ai_has_mine_map[team] = ai.mine_map.is_some();
            }
            meta.message_logs[team] = save.message_logs[team].clone();
        }
        // The file's `UnitHash` references objects → convert to `UnitId`.
        let ids: BTreeMap<u16, UnitId> = save
            .units
            .iter()
            .map(|unit| (unit.object_index, unit.info.id))
            .collect();
        meta.unit_hash_order = save
            .unit_hash
            .buckets()
            .iter()
            .map(|bucket| {
                bucket
                    .iter()
                    .filter_map(|object_index| ids.get(object_index).copied())
                    .collect()
            })
            .collect();
        meta.turn_timer = save.game.turn_timer;
        meta.unit_hash_size = save.unit_hash.size();
        meta.map_hash_size = save.map_hash.size();
        meta.map_hash_x_shift = save.map_hash.x_shift();
        meta.map_hash_cells = save
            .map_hash
            .iter_objects()
            .map(|object| {
                (
                    object.x,
                    object.y,
                    object
                        .units
                        .iter()
                        .filter_map(|object_index| ids.get(object_index).copied())
                        .collect(),
                )
            })
            .collect();
        meta
    }
    /// Save name as a string.
    pub fn save_name(&self) -> String {
        fixed_name(&self.save_name)
    }
    /// Team name as a string.
    pub fn team_name(&self, team: usize) -> String {
        self.team_names
            .get(team)
            .map(|name| fixed_name(name))
            .unwrap_or_default()
    }
    /// Writes a string into a 30-byte name field (NUL terminator, truncation).
    pub fn set_name(field: &mut [u8; 30], value: &str) {
        field.fill(0);
        for (slot, byte) in field.iter_mut().zip(value.as_bytes()) {
            *slot = *byte;
        }
    }
}

pub(crate) fn fixed_name(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
