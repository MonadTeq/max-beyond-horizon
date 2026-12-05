//! Scanning heat maps, threat maps and zone walking.
//!
//! Oracle: `origins/max-cpp-port/src/heatmap.cpp/.hpp` (`class HeatMap`,
//! `HeatMapCell`, `Add`/`Remove`/`GetComplete`/`GetStealthSea`/
//! `GetStealthLand`/`IsVisible`/`Clear`), `threatmap.cpp/.hpp`
//! (`class ThreatMap`, `GetRiskLevel`, `Update`), `zonewalker.cpp/.hpp`
//! (`class ZoneWalker`), and `access.cpp` (`Access_UpdateMapStatus`,
//! `Access_UpdateMapStatusAddUnit`/`RemoveUnit`, `Access_OnCellRevealed`/
//! `Hidden`/`OnSeaStealthRevealed`/`OnLandStealthRevealed`,
//! `Access_IsVisibleOnHeatMap`, `Access_GetAttackTargetGroup`,
//! `Access_IsWithinScanRange`) and `unitinfo.cpp` (`DrawStealth`).
//!
//! # Model
//!
//! `HeatMap` stores three counter layers per cell (DESIGN §3.4):
//! `complete` (scanning by all units), `stealth_sea` (corvettes) and
//! `stealth_land` (commandos/infantry). Values are `u32` (in the C++ port also
//! `uint32_t`), so there is no overflow on reasonable maps.
//!
//! Unlike C++, where heat maps hang off `TeamInfo` as
//! `std::unique_ptr<HeatMap>`, in max_core they live in [`crate::ai::AiState`]
//! (`heat_maps[team]`): thus they enter the state digest and do not require
//! changing `TeamInfo` (a P3 structure). The semantics are the same: the map exists for
//! every playing team.
//!
//! # Determinism
//!
//! All traversals are by ascending `y`, then `x` (like the C++ `rect_init` loops);
//! traversal of units in a cell — the bucket order of [`crate::hash::MapHash`] (insertion
//! order). RNG is not used.

use crate::access::{self, TARGET_CLASS_AIR, TARGET_CLASS_LAND, TARGET_CLASS_LAND_STEALTH};
use crate::classification::UnitTypeClassify;
use crate::enums::{unit_flags, UnitOrder, UnitType};
use crate::game::GameState;
use crate::geo::{Point, DIRECTION_OFFSETS, MAP_HEIGHT, MAP_TILES, MAP_WIDTH};
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo};
mod heat_map;
mod heat_map_access;
mod map_status;
mod threat_map;
mod visibility;
mod zone_walker;

pub(crate) use self::heat_map::heat_map_index;
pub use self::heat_map::HeatMap;
pub use self::heat_map::HeatMapCell;
pub use self::threat_map::ThreatMap;
pub use self::threat_map::THREAT_MAP_CACHE_ENTRIES;
pub use self::zone_walker::ZoneWalker;

/// `SURFACE_TYPE_WATER` (see `access.rs`).
const SURFACE_TYPE_WATER: u8 = 0x2;
/// `SURFACE_TYPE_COAST`.
const SURFACE_TYPE_COAST: u8 = 0x4;

/// `Access_GetApproximateDistance` (see `access::approximate_distance_points`).
pub fn approximate_distance_points(first: Point, second: Point) -> i32 {
    access::approximate_distance_points(first, second)
}

/// "Around the circle" directions for attack-site search (C++ `DIRECTION_OFFSETS`
/// with step 2 — the four cardinal sides).
pub const CARDINAL_DIRECTIONS: [Point; 4] = [
    DIRECTION_OFFSETS[0],
    DIRECTION_OFFSETS[2],
    DIRECTION_OFFSETS[4],
    DIRECTION_OFFSETS[6],
];

/// `SURFACE_TYPE_WATER | SURFACE_TYPE_COAST`.
pub const SURFACE_WATER_OR_COAST: u8 = SURFACE_TYPE_WATER | SURFACE_TYPE_COAST;

/// Whether the cell is on the map (`in bounds`).
pub fn in_bounds(grid: Point) -> bool {
    grid.x >= 0 && grid.y >= 0 && grid.x < MAP_WIDTH && grid.y < MAP_HEIGHT
}
