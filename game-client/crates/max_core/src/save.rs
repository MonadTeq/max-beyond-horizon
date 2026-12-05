//! V70 save format: `&[u8]` ⇄ [`SaveFile`].
//!
//! Oracle: `origins/max-cpp-port/src/saveload.cpp` (`SaveLoad_LoadFormatV70`,
//! `SaveLoad_Save`), `smartfile.cpp/.hpp` (class serializer: u16 object
//! indices, `ReadObject`/`WriteObject`/`ReadObjectCount`),
//! `unitinfo.cpp` (`UnitInfo::FileLoad`/`FileSave`, the `V70` branch),
//! `unitvalues.cpp`, `complex.cpp`, `groundpath.cpp`, `airpath.cpp`,
//! `builderpath.cpp`, `hash.cpp`, `heatmap.cpp` (`LoadV70`),
//! `message_manager.cpp` (logs), `aiplayer.cpp` (`AiPlayer::FileLoad`),
//! plus `docs/state-model.md` §3 and `origins/max-cpp-port-docs/save.md`.
//!
//! ## File object model
//!
//! V70 is an object graph numbered by order of first appearance:
//! `u16 index`; `0` — null; `index <= already_read` — a reference to an already read
//! object; `index == already_read + 1` — a new object: then `u16 type_index`
//! and the body. `type_index` is the **alphabetical** class order
//! (`RegisterArray` sorts by name): `AirPath=1`, `BuilderPath=2`,
//! `Complex=3`, `GroundPath=4`, `UnitInfo=5`, `UnitValues=6`.
//!
//! Therefore a unit may be first serialized inside the `parent_unit` /
//! `enemy_unit` field of another unit (recursively, as a whole body), and later appear
//! as a reference in a list/hash. The [`SaveUnit`] model stores the `object_index` of each
//! object, which allows reproducing the bytes 1:1.
//!
//! ## What is covered
//!
//! The **whole** file is read and written: header, `IniOptions`, `IniPreferences`,
//! maps (`SurfaceMap`, `ResourceMap`), `TeamInfo`×4 (+ UI fields), game
//! state, `TeamUnits`×4 (93 base + 93 current `UnitValues` + complexes),
//! five `UnitInfo` lists, `UnitHash`, `MapHash`, heat maps ×4, message
//! logs ×4, `AiPlayer` of computer teams.
//!
//! ## What the save layer deliberately does **not** do
//!
//! On load the port normalizes some fields (`build_rate == 0 -> 1`,
//! `state` from `NEW_ORDER`/`MOVE_GETTING_PATH`/`ISSUING_PATH`/`IN_TRANSITION`/
//! `IN_PROGRESS` -> `EXECUTING_ORDER`, clearing `AI_STATE_*_REMINDER` in
//! `ai_state_bits`, clamping negative heat-map values). Here these
//! values are preserved as in the file: otherwise a byte-exact round-trip is impossible.
//! The normalizations are performed by the state loader (`GameState`, phase P4).

use std::fmt;

use crate::enums::{
    FileType, GameStateType, Opponent, Planet, PlayMode, TeamClan, UnitOrder, UnitType,
    VictoryType, UNIT_END,
};
use crate::geo::{Point, MAP_TILES};
use crate::hash::{MapHash, MapHashObject, UnitHash};
use crate::team::{
    Complex, ComplexId, ResearchTopicInfo, ScreenLocation, TeamId, TeamInfo, TeamInfoUi, TeamKind,
    TeamUnits,
};
use crate::unit::{
    AirPath, BuilderPath, GroundPath, Rect, UnitId, UnitInfo, UnitListKind, UnitPath,
    UnitPresentation,
};
use crate::unit_values::{UnitValues, UNIT_COUNT};
mod reader_objects;
mod reader_primitives;
mod reader_state;
mod reader_units;
mod writer_objects;
mod writer_primitives;
mod writer_state;
mod writer_units;

pub(crate) use self::reader_primitives::fixed_bytes_to_string;

/// V70 format version (`SmartFileFormat::V70`).
pub const SAVE_VERSION_V70: u16 = 70;
/// How many teams V70 writes (red/green/blue/gray, without the "alien" slot).
pub const SAVE_TEAM_COUNT: usize = 4;
/// Number of unit lists.
pub const UNIT_LIST_COUNT: usize = 5;
/// Maximum depth of nested `UnitInfo`s (parent/enemy are serialized as bodies).
pub const MAX_UNIT_DEPTH: usize = 16;

/// Object type in the file (`RegisterArray` order by class name).
///
/// The name has a `Save` prefix to avoid confusion with the
/// [`classification::ObjectKind`](crate::classification::ObjectKind) —
/// semantic object kind (unit/effect/decoration/plot prop), with which
/// this V70 file type has nothing in common (rule 1.3: format is not a
/// classifier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaveObjectKind {
    AirPath,
    BuilderPath,
    Complex,
    GroundPath,
    UnitInfo,
    UnitValues,
}

impl SaveObjectKind {
    pub(crate) const fn type_index(self) -> u16 {
        match self {
            Self::AirPath => 1,
            Self::BuilderPath => 2,
            Self::Complex => 3,
            Self::GroundPath => 4,
            Self::UnitInfo => 5,
            Self::UnitValues => 6,
        }
    }

    pub(crate) fn from_type_index(value: u16) -> Option<Self> {
        match value {
            1 => Some(Self::AirPath),
            2 => Some(Self::BuilderPath),
            3 => Some(Self::Complex),
            4 => Some(Self::GroundPath),
            5 => Some(Self::UnitInfo),
            6 => Some(Self::UnitValues),
            _ => None,
        }
    }

    pub(crate) fn from_path(path: &UnitPath) -> Self {
        match path {
            UnitPath::Air(_) => Self::AirPath,
            UnitPath::Builder(_) => Self::BuilderPath,
            UnitPath::Ground(_) => Self::GroundPath,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AirPath => "AirPath",
            Self::BuilderPath => "BuilderPath",
            Self::Complex => "Complex",
            Self::GroundPath => "GroundPath",
            Self::UnitInfo => "UnitInfo",
            Self::UnitValues => "UnitValues",
        }
    }
}

const PATH_KINDS: [SaveObjectKind; 3] = [
    SaveObjectKind::AirPath,
    SaveObjectKind::BuilderPath,
    SaveObjectKind::GroundPath,
];

/// V70 parse/write error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The file is truncated: `needed` bytes are required at offset `offset`.
    UnexpectedEof {
        /// The offset at which data was required.
        offset: usize,
        /// How many bytes are needed.
        needed: usize,
    },
    /// Unknown format version ([`SAVE_VERSION_V70`] is expected).
    UnknownVersion(u16),
    /// The object index does not match the serialization order.
    InvalidObject {
        /// The read/written index.
        index: u16,
        /// The expected next index.
        expected: u16,
        /// File offset (0 when writing).
        offset: usize,
    },
    /// Unknown/invalid object `type_index`.
    InvalidObjectKind {
        /// Type index.
        type_index: u16,
        /// File offset.
        offset: usize,
    },
    /// A reference to an object of another type.
    ObjectKindMismatch {
        /// Object index.
        index: u16,
        /// Expected type.
        expected: &'static str,
        /// Actual type.
        actual: &'static str,
    },
    /// A reference to an object not yet written (write-order violation).
    ForwardReference {
        /// Object index.
        index: u16,
        /// The next free index.
        next: u16,
    },
    /// The value does not fit the format enumeration.
    InvalidEnum {
        /// What exactly failed to parse.
        what: &'static str,
        /// Raw value.
        value: u32,
        /// File offset (0 when writing).
        offset: usize,
    },
    /// Unread bytes remain after parsing.
    TrailingBytes(usize),
    /// Invalid string/array length.
    InvalidLength {
        /// What was being read.
        what: &'static str,
        /// Length value.
        length: usize,
    },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof { offset, needed } => {
                write!(f, "unexpected end of save file at {offset}, needed {needed} bytes")
            }
            Self::UnknownVersion(version) => write!(f, "unsupported save version {version}"),
            Self::InvalidObject {
                index,
                expected,
                offset,
            } => write!(
                f,
                "object index {index} at {offset} does not follow the object table (expected {expected})"
            ),
            Self::InvalidObjectKind {
                type_index,
                offset,
            } => write!(f, "unknown object type index {type_index} at {offset}"),
            Self::ObjectKindMismatch {
                index,
                expected,
                actual,
            } => write!(f, "object {index} is {actual}, expected {expected}"),
            Self::ForwardReference { index, next } => {
                write!(f, "reference to object {index} before it is written (next {next})")
            }
            Self::InvalidEnum {
                what,
                value,
                offset,
            } => write!(f, "invalid value {value} for {what} at {offset}"),
            Self::TrailingBytes(count) => write!(f, "{count} trailing bytes after the save data"),
            Self::InvalidLength { what, length } => write!(f, "invalid length {length} for {what}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// V70 parse/write result.
pub type Result<T> = std::result::Result<T, SaveError>;

// ---------------------------------------------------------------------------
// Header and options
// ---------------------------------------------------------------------------

/// Save header — save.md `SaveFormatHeader`, `saveload.cpp`
/// (`SaveLoad_LoadFormatV70`).
///
/// Fixed-length string fields are stored as raw bytes (30 bytes) so that
/// the byte-exact round-trip does not depend on encoding/padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFormatHeader {
    /// Format version (`version`, V70 = 70).
    pub version: u16,
    /// Game category (`save_game_type`).
    pub save_game_type: FileType,
    /// Save name (`save_name[30]`, raw bytes).
    pub save_name: [u8; 30],
    /// Planet index (`world_index`).
    pub world: Planet,
    /// Mission index (`mission_index`, 1-based; 0 — generic).
    pub mission_index: u16,
    /// Team names (`team_name[4][30]`, raw bytes).
    pub team_names: [[u8; 30]; 4],
    /// Types of the 4 teams + the "alien" slot.
    pub team_type: [TeamKind; 5],
    /// Clans of the 4 teams + the "alien" slot.
    pub team_clan: [TeamClan; 5],
    /// RNG seed (`rng_seed`).
    pub rng_seed: u32,
    /// AI difficulty (`opponent`, int8).
    pub opponent: Opponent,
    /// Turn timer, seconds (`turn_timer_time`).
    pub turn_timer_time: u16,
    /// End-of-turn timer, seconds (`endturn_time`).
    pub endturn_time: u16,
    /// Game mode (`play_mode`, int8).
    pub play_mode: PlayMode,
}

impl SaveFormatHeader {
    /// Save name without trailing zeros (invalid bytes are lost).
    pub fn save_name(&self) -> String {
        fixed_bytes_to_string(&self.save_name)
    }

    /// Team name without trailing zeros.
    pub fn team_name(&self, team: usize) -> String {
        self.team_names
            .get(team)
            .map(|name| fixed_bytes_to_string(name))
            .unwrap_or_default()
    }
}

/// Game settings from INI — save.md `IniOptions` (12 × `signed int`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IniOptions {
    /// Planet (`world`), duplicates the header.
    pub world: i32,
    /// Turn timer, seconds.
    pub turn_timer: i32,
    /// End-of-turn timer, seconds.
    pub endturn: i32,
    /// Starting credits 0–250.
    pub start_gold: i32,
    /// Game mode (`PlayMode`).
    pub play_mode: PlayMode,
    /// Victory type (`VictoryType`).
    pub victory_type: VictoryType,
    /// Victory limit (turns or points).
    pub victory_limit: i32,
    /// AI difficulty.
    pub opponent: Opponent,
    /// Materials level 0–2.
    pub raw_resource: i32,
    /// Fuel level 0–2.
    pub fuel_resource: i32,
    /// Gold level 0–2.
    pub gold_resource: i32,
    /// Alien derelicts 0–2.
    pub alien_derelicts: i32,
}

impl Default for IniOptions {
    fn default() -> Self {
        Self {
            world: 0,
            turn_timer: 0,
            endturn: 0,
            start_gold: 0,
            play_mode: PlayMode::TurnBased,
            victory_type: VictoryType::Duration,
            victory_limit: 0,
            opponent: Opponent::Average,
            raw_resource: 0,
            fuel_resource: 0,
            gold_resource: 0,
            alien_derelicts: 0,
        }
    }
}

/// User preferences — save.md `IniPreferences` (7 × `signed int`).
///
/// They do not participate in the simulation (state-model §3.3); stored for the round-trip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IniPreferences {
    /// Sound effects.
    pub effects: i32,
    /// Click scrolling.
    pub click_scroll: i32,
    /// Quick scrolling.
    pub quick_scroll: i32,
    /// Fast movement.
    pub fast_movement: i32,
    /// Follow unit.
    pub follow_unit: i32,
    /// Auto select.
    pub auto_select: i32,
    /// Enemy halt.
    pub enemy_halt: i32,
}

/// Global game state — save.md `GameManagerState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameManagerState {
    /// Whose turn (`GameManager_ActiveTurnTeam`).
    pub active_turn_team: TeamId,
    /// Player team (`GameManager_PlayerTeam`).
    pub player_team: TeamId,
    /// Turn number (`GameManager_TurnCounter`).
    pub turn_counter: i32,
    /// Game phase (`game_state`, u16 → `GameStateType`).
    pub game_state: GameStateType,
    /// Remaining turn timer, seconds.
    pub turn_timer: u16,
}

impl Default for GameManagerState {
    fn default() -> Self {
        Self {
            active_turn_team: TeamId::RED,
            player_team: TeamId::RED,
            turn_counter: 0,
            game_state: GameStateType::InGame,
            turn_timer: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Object slots in the file
// ---------------------------------------------------------------------------

/// `UnitValues` slot in the file: value + object number (for reference identity).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedUnitValues {
    /// Object number in the file (`0` — null reference).
    pub object_index: u16,
    /// Attribute values.
    pub values: UnitValues,
}

/// `Complex` slot in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedComplex {
    /// Object number in the file.
    pub object_index: u16,
    /// Complex.
    pub complex: Complex,
}

/// `TeamUnits` in the file — C++ `TeamUnits::FileLoad`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveTeamUnits {
    /// Gold in V70 (`signed short`, C++ stores u32).
    pub gold: u16,
    /// 93 base `UnitValues`.
    pub base_values: [SavedUnitValues; UNIT_COUNT],
    /// 93 current `UnitValues` (may be references to the base ones).
    pub current_values: [SavedUnitValues; UNIT_COUNT],
    /// Team complexes in list order.
    pub complexes: Vec<SavedComplex>,
}

impl SaveTeamUnits {
    /// Domain team model (`TeamUnits`) from the save.
    pub fn to_team_units(&self) -> TeamUnits {
        let mut units = TeamUnits::new();
        units.gold = u32::from(self.gold);
        for (index, slot) in self.base_values.iter().enumerate() {
            units.base_values[index] = slot.values;
        }
        for (index, slot) in self.current_values.iter().enumerate() {
            units.current_values[index] = slot.values;
        }
        units.complexes = self.complexes.iter().map(|slot| slot.complex).collect();
        units
    }
}

/// A unit in the file: value + object numbers of all nested/reference fields.
///
/// V70 fields are split between the simulation part ([`SaveUnit::info`]) and
/// the presentation part ([`SaveUnit::presentation`]); they are read/written in one
/// original byte order (`read_unit_body`/`write_unit_body`) — F5.3/B.
/// There is no `Eq`: [`UnitPresentation`] intentionally implements only `PartialEq`.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveUnit {
    /// `UnitInfo` object number in the file.
    pub object_index: u16,
    /// Unit data.
    pub info: UnitInfo,
    /// Unit presentation fields (V70, they do not participate in the simulation).
    pub presentation: UnitPresentation,
    /// Path object number (`0` — no path).
    pub path_object_index: u16,
    /// Unit `base_values` object number.
    pub base_values_object_index: u16,
    /// `Complex` object number (`0` — the unit is outside a complex).
    pub complex_object_index: u16,
    /// Complex value if the object first appeared here (for writing the body).
    pub complex_value: Complex,
    /// Parent object number (`0` — none).
    pub parent_object_index: u16,
    /// Target object number (`0` — none).
    pub enemy_object_index: u16,
}

impl SaveUnit {
    pub(crate) fn placeholder(object_index: u16) -> Self {
        Self {
            object_index,
            info: UnitInfo::default(),
            presentation: UnitPresentation::default(),
            path_object_index: 0,
            base_values_object_index: 0,
            complex_object_index: 0,
            complex_value: Complex::new(0),
            parent_object_index: 0,
            enemy_object_index: 0,
        }
    }
}

/// A message log entry — `MessageLogEntry` (`message_manager.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageLogEntry {
    /// Message text: raw bytes as in the file (V70 writes `strlen + 1` with NUL).
    pub text: Vec<u8>,
    /// Unit object number (`0` — none).
    pub unit_object_index: u16,
    /// Resolved unit reference.
    pub unit: Option<UnitId>,
    /// Event coordinates.
    pub point: Point,
    /// Alert message (clickable).
    pub is_alert_message: bool,
    /// Icon/resource (`INVALID_ID` = 0xFFFF).
    pub id: u16,
}

/// Team heat map (V70: three `int8_t[112*112]` arrays).
///
/// Values are stored **as in the file** (without clamping negatives) so that
/// the round-trip is byte-exact; access is via [`HeatMap::complete`] etc.
/// C++ `HeatMap::LoadV70` clamps negatives to 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatMap {
    /// `heatmap_complete`.
    pub complete: [i8; MAP_TILES],
    /// `heatmap_stealth_sea`.
    pub stealth_sea: [i8; MAP_TILES],
    /// `heatmap_stealth_land`.
    pub stealth_land: [i8; MAP_TILES],
}

impl HeatMap {
    /// The "complete" map value with clamping as in C++ (`LoadV70`).
    pub fn complete_clamped(&self, index: usize) -> u8 {
        if self.complete[index] < 0 {
            0
        } else {
            self.complete[index] as u8
        }
    }
}

/// An AI spotted unit — `SpottedUnit` (`spottedunit.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpottedUnit {
    /// Unit object number in the file.
    pub unit_object_index: u16,
    /// Resolved unit reference.
    pub unit: Option<UnitId>,
    /// Observer team (`uint16_t`).
    pub team: u16,
    /// Whether it is currently visible.
    pub visible_to_team: bool,
    /// Last known position.
    pub last_position: Point,
}

/// Team AI state — `AiPlayer::FileLoad` (`aiplayer.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiPlayerState {
    /// Team (`uint16_t`).
    pub player_team: u16,
    /// Strategy (`uint8_t`, `AiStrategyType`).
    pub strategy: u8,
    /// Unused V70 field (`int16_t`).
    pub unused_v70: i16,
    /// Greenhouse ratio (`int16_t`).
    pub greenhouse_ratio: i16,
    /// Minefield density (`int16_t`).
    pub minefield_density: i16,
    /// V70 target team (`int16_t`).
    pub target_team_v70: i16,
    /// Spotted units.
    pub spotted_units: Vec<SpottedUnit>,
    /// Reconnaissance map (`info_map`, 112×112, may be absent).
    pub info_map: Option<Box<[u8; MAP_TILES]>>,
    /// Mine map (`mine_map`, 112×112, may be absent).
    pub mine_map: Option<Box<[i8; MAP_TILES]>>,
    /// Target point (`target_location`).
    pub target_location: Point,
}

// ---------------------------------------------------------------------------
// SaveFile
// ---------------------------------------------------------------------------

/// Full contents of a V70 save.
///
/// There is no `Eq`: [`SaveUnit`] contains [`UnitPresentation`] without `Eq` (F5.3/B).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveFile {
    /// Header (game settings).
    pub header: SaveFormatHeader,
    /// Settings from INI.
    pub ini_options: IniOptions,
    /// User preferences.
    pub ini_preferences: IniPreferences,
    /// `SurfaceMap` — one byte per cell (`Surface`); raw bytes as in the file.
    pub surface_map: [u8; MAP_TILES],
    /// `ResourceMap` — u16 per cell (`ResourceMapEntry::from_bits`).
    pub cargo_map: [u16; MAP_TILES],
    /// `TeamInfo` × 4 (red, green, blue, gray).
    pub teams: [TeamInfo; SAVE_TEAM_COUNT],
    /// `TeamInfo` UI fields × 4 (needed only for the round-trip).
    pub team_ui: [TeamInfoUi; SAVE_TEAM_COUNT],
    /// Raw `stats_gold_spent_on_upgrades` field (V70 `int16_t`; C++ clamps
    /// negatives to 0 on load).
    pub team_gold_spent_raw: [i16; SAVE_TEAM_COUNT],
    /// Global game state.
    pub game: GameManagerState,
    /// `TeamUnits` × 4.
    pub team_units: [SaveTeamUnits; SAVE_TEAM_COUNT],
    /// Five unit lists: object numbers in list order.
    pub unit_lists: [Vec<u16>; UNIT_LIST_COUNT],
    /// All `UnitInfo` objects in file appearance order.
    pub units: Vec<SaveUnit>,
    /// `UnitHash` — buckets of object numbers.
    pub unit_hash: UnitHash<u16>,
    /// `MapHash` — cell buckets with object numbers.
    pub map_hash: MapHash<u16>,
    /// Heat maps (for teams with `team_type != NONE`).
    pub heat_maps: [Option<Box<HeatMap>>; SAVE_TEAM_COUNT],
    /// Message logs × 4.
    pub message_logs: [Vec<MessageLogEntry>; SAVE_TEAM_COUNT],
    /// AI state (for computer teams).
    pub ai_players: [Option<Box<AiPlayerState>>; SAVE_TEAM_COUNT],
}

impl SaveFile {
    /// Parses a V70 file completely.
    ///
    /// Guarantees that the **whole** buffer is read (otherwise [`SaveError::TrailingBytes`]),
    /// and that the object tree is consistent.
    pub fn parse(data: &[u8]) -> Result<Self> {
        Reader::new(data).parse()
    }

    /// Serializes the state back to V70.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Writer::write(self)
    }

    /// Domain `TeamUnits` of the four teams.
    pub fn team_units(&self) -> [TeamUnits; SAVE_TEAM_COUNT] {
        let mut result: [TeamUnits; SAVE_TEAM_COUNT] = Default::default();
        for (index, saved) in self.team_units.iter().enumerate() {
            result[index] = saved.to_team_units();
        }
        result
    }

    /// A unit by object number.
    pub fn unit_by_object_index(&self, object_index: u16) -> Option<&SaveUnit> {
        self.units
            .binary_search_by_key(&object_index, |unit| unit.object_index)
            .ok()
            .map(|index| &self.units[index])
    }

    /// A unit by `UnitId`.
    pub fn unit_by_id(&self, id: UnitId) -> Option<&SaveUnit> {
        self.units.iter().find(|unit| unit.info.id == id)
    }

    /// Unit list by kind (object numbers, list order).
    pub fn unit_list(&self, kind: UnitListKind) -> &[u16] {
        &self.unit_lists[kind.index()]
    }

    /// `ResourceMap` with type/amount/visibility (state-model §3.10).
    pub fn resource_map(&self) -> crate::map::ResourceMap {
        let mut tiles = [crate::map::ResourceMapEntry::NONE; MAP_TILES];
        for (index, bits) in self.cargo_map.iter().enumerate() {
            tiles[index] = crate::map::ResourceMapEntry::from_bits(*bits);
        }
        crate::map::ResourceMap::from_tiles(tiles)
    }

    /// `SurfaceMap` from raw bytes.
    pub fn surface(&self) -> crate::map::SurfaceMap {
        let mut tiles = [crate::enums::Surface::NONE; MAP_TILES];
        for (index, byte) in self.surface_map.iter().enumerate() {
            tiles[index] = crate::enums::Surface::from_bits_truncate(*byte);
        }
        crate::map::SurfaceMap::from_tiles(tiles)
    }
}

// ---------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    kinds: Vec<SaveObjectKind>,
    units: Vec<SaveUnit>,
    values_by_object: Vec<(u16, UnitValues)>,
    complexes_by_object: Vec<(u16, Complex)>,
    paths_by_object: Vec<(u16, UnitPath)>,
}

/// Result of reading an object reference.
enum ObjRef {
    /// `0` — no object.
    Null,
    /// A reference to an already read object.
    Existing(u16),
    /// A new object: the body follows the header immediately.
    New(u16),
}

impl<'a> Reader<'a> {
    // --- primitives ---

    // --- object table ---

    // --- object bodies ---
}

// ---------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------

struct Writer {
    out: Vec<u8>,
    objects: u16,
}

impl Writer {}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
