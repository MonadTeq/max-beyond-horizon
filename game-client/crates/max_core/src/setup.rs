//! Deterministic map generation at game start (phase P2).
//!
//! # What exactly is ported (and from where)
//!
//! The `origins/max-cpp-port/src` oracle has **no** `setup.cpp` file: map generation
//! is spread across three places, and this is stated explicitly here.
//!
//! | `GameManager_InitGame()` step | Oracle file | What it does | Port |
//! |---|---|---|---|
//! | `ResourceManager_InitInGameAssets(world)` | `world.cpp` (LoadTilesAndMetadata) | builds `SurfaceMap` from the planet's `.wrl` file: `surface[i] = PassData[pass_table[tile_ids[i]]]` | [`derive_surface_map`] — a pure function of `tile_ids`/`pass_table` |
//! | `Ai_SetupStrategy(team)` (for computers) | `aiplayer.cpp` | spends RNG, but **before** reseeding | [`crate::ai::ai_setup_strategy`] (P6: strategy and landing point selection, without map generation) |
//! | `GameManager_PopulateMapWithResources()` | `game_manager.cpp:4730` + `resource_allocator.cpp` | `Randomizer_SetSeed(Remote_RngSeed)`, 3×`PopulateCargoMap`, `Optimize` at team start positions, `SeparateResources`, 3×`ConcentrateResources`, `SettleMinimumResourceLevels` | [`populate_map_with_resources`] |
//! | `GameManager_PopulateMapWithAlienUnits(...)` | `game_manager.cpp:4942` | point grid (RNG), `SpawnAlienDerelicts` (RNG: building, bridges, units) | [`populate_map_with_alien_units`] |
//! | `GameManager_InitMap()` | `game_manager.cpp:1531` | UI only (zoom/render) | not ported |
//! | `GameManager_ProcessTeamMissionSupplyUnits(team)` | `game_manager.cpp:4967` | unit landing, `Survey_GetTotalResourcesInArea` | outside P2 (unit tables are needed, P3) |
//!
//! Separately on "surfaces by planet type": **there is no procedural surface
//! generation in the port**. The planet number (`settings["world"]`) selects the `.wrl`
//! resource file from which `World::LoadTilesAndMetadata()` reads the tile-id map and pass table and
//! converts it into `SurfaceMap` bytes. Accordingly, in Rust the surface is an input
//! [`SurfaceMap`], and only its derivation from tile data ([`derive_surface_map`]) is ported,
//! which is verified by vectors. `World::ApplyBugFixes()` (patches of specific
//! `.wrl`s by SHA-256) is also asset data, not generation logic.
//!
//! About `menu_update_resource_levels()` (`menu.cpp:866`): the menu settings `raw_resource`,
//! `fuel_resource`, `gold_resource`, `alien_derelicts` (0–2) are expanded
//! into numeric generation parameters (`raw_normal_low`…, `max_resources`,
//! `min_resources`, `alien_seperation`, `alien_unit_value`). This is ported as
//! [`GenerationSettings::from_menu_levels`] — otherwise the "resource levels 0–2" in
//! `resource_allocator.cpp` could not be reproduced.
//!
//! # Determinism
//!
//! All loops and all [`Randomizer`] accesses follow C++ order 1:1:
//! `resource_allocator.cpp` (`GetValue` — two calls per tile; `SeparateResources` —
//! two `Generate(5)` etc.), `GameManager_PopulateMapWithAlienUnits` and
//! `GameManager_SpawnAlienDerelicts` (`Randomizer_Generate(std::size(...))` — the
//! `size_t` branch, i.e. [`Randomizer::generate_u64`]). The `matches_cpp_reference_vectors` test
//! compares not only the maps but also the **final RNG state** — this catches any
//! discrepancy in the number/order of calls.
//!
//! # Limitations (intentional)
//!
//! * Unit cost (`ATTRIB_TURNS`) for alien derelicts is not yet ported in P2
//!   (attribute tables — P3): it comes in as [`AlienUnitCosts`] input and is taken from
//!   the vectors. Branching and RNG order are nevertheless fully ported.
//! * `Access_GetModifiedSurfaceType()` sees no units during generation: the map
//!   is still empty, so for start positions it equals `SurfaceMap`. For
//!   alien derelicts the port accounts for the only unit type that changes
//!   passability — bridges (`BRIDGE` → a water/coast cell becomes `LAND`),
//!   as in `access.cpp:950`.
//! * `UnitsManager_DeployUnit()` does not write to `CargoMap`/`SurfaceMap` (verified by
//!   `units_manager.cpp:2354` and `unitinfo.cpp:1301`), so derelict placement
//!   is ported as writing [`AlienPlacement`] without the rest of the unit state.

use crate::enums::{Planet, Surface, UnitType, CARGO_GOLD, CARGO_MATERIALS};
use crate::geo::{Point, DIRECTION_OFFSETS, MAP_HEIGHT, MAP_TILES, MAP_WIDTH};
use crate::map::{Map, ResourceKind, ResourceMap, SurfaceMap};
use crate::rng::Randomizer;
use crate::team::TeamId;
mod aliens;
mod bridges;
mod generation;
mod placement;
mod resources;

pub use self::aliens::populate_map_with_alien_units;
pub use self::aliens::CARGO_GOLD_BITS;
pub(crate) use self::bridges::find_spot;
pub(crate) use self::bridges::is_inside_bounds;
pub(crate) use self::bridges::BridgeCells;
pub use self::generation::derive_surface_map;
pub use self::generation::generate_map;
pub use self::placement::ai_choose_starting_position;
pub use self::placement::ai_is_safe_starting_position;
pub use self::placement::find_valid_starting_position;
pub use self::placement::is_valid_starting_position;
pub use self::placement::populate_map_with_resources;
pub use self::resources::approximate_distance;
pub(crate) use self::resources::ResourceAllocator;
pub(crate) use self::resources::ResourceRange;

/// `PassData[]` from `world.cpp:382` — pass-table index → `SurfaceType` bit.
pub const PASS_TABLE_SURFACES: [Surface; 4] =
    [Surface::LAND, Surface::WATER, Surface::COAST, Surface::AIR];

/// `GameManager_AlienBuildings[]` (`game_manager.cpp:136`).
pub const ALIEN_BUILDINGS: [UnitType; 3] = [
    UnitType::MonopoleMine,
    UnitType::SupportPlant,
    UnitType::RecreationCenter,
];

/// `GameManager_AlienUnits[]` (`game_manager.cpp:138`).
pub const ALIEN_UNITS: [UnitType; 3] = [
    UnitType::AlienTank,
    UnitType::AlienAssaultGun,
    UnitType::AlienPlane,
];

/// Resource/derelict level from the menu — C++ `settings["raw_resource"]` etc.
///
/// Only 0, 1, 2 are allowed (`menu_update_resource_levels` has a `switch` without
/// `default`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceLevel(u8);

impl ResourceLevel {
    /// Level 0 (`case 0` in `menu_update_resource_levels`).
    pub const LOW: Self = Self(0);
    /// Level 1 (`case 1`).
    pub const NORMAL: Self = Self(1);
    /// Level 2 (`case 2`).
    pub const HIGH: Self = Self(2);

    /// Creates a level; `None` outside 0..=2.
    #[inline]
    pub const fn new(value: u8) -> Option<Self> {
        if value <= 2 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Level value (0..=2).
    #[inline]
    pub const fn value(self) -> u8 {
        self.0
    }
}

/// Generation parameters of one resource type — `settings["raw_normal_low"]` etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceKindSettings {
    /// `*_normal_low`.
    pub normal_low: i32,
    /// `*_normal_high`.
    pub normal_high: i32,
    /// `*_concentrate_low`.
    pub concentrate_low: i32,
    /// `*_concentrate_high`.
    pub concentrate_high: i32,
    /// `*_concentrate_seperation` (spelled this way in C++, with the typo).
    pub concentrate_seperation: i32,
    /// `*_concentrate_diffusion`.
    pub concentrate_diffusion: i32,
}

/// Numeric generation parameters — exactly the `Settings->GetNumericValue(...)`
/// that `resource_allocator.cpp` and `game_manager.cpp` read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationSettings {
    /// `max_resources`.
    pub max_resources: i32,
    /// `min_resources`.
    pub min_resources: i32,
    /// `mixed_resource_seperation`.
    pub mixed_resource_seperation: i32,
    /// Materials parameters (`CARGO_MATERIALS`).
    pub raw: ResourceKindSettings,
    /// Fuel parameters (`CARGO_FUEL`).
    pub fuel: ResourceKindSettings,
    /// Gold parameters (`CARGO_GOLD`).
    pub gold: ResourceKindSettings,
    /// `alien_seperation`.
    pub alien_seperation: i32,
    /// `alien_unit_value`.
    pub alien_unit_value: i32,
}

impl GenerationSettings {
    /// Port of `menu_update_resource_levels()` (`menu.cpp:866`).
    ///
    /// Expands the four menu settings (0–2) into numeric generation parameters,
    /// including the cross `mixed_resource_seperation` (depends on `raw + fuel`)
    /// and the final `min_resources`/`max_resources`.
    ///
    /// For the default levels 1/1/1/0 the values are
    /// `min_resources = 9`, `max_resources = 20` — as in `settings.cpp`.
    pub fn from_menu_levels(
        raw: ResourceLevel,
        fuel: ResourceLevel,
        gold: ResourceLevel,
        derelicts: ResourceLevel,
    ) -> Self {
        // `resource_min = 1`, `resource_max = 15` from `menu.cpp`, then the case branches
        // overwrite them (raw) or increment them (fuel, gold).
        let (raw_settings, mut resource_min, mut resource_max) = match raw.value() {
            0 => (
                ResourceKindSettings {
                    normal_low: 0,
                    normal_high: 3,
                    concentrate_low: 8,
                    concentrate_high: 12,
                    concentrate_seperation: 28,
                    concentrate_diffusion: 6,
                },
                4,
                16,
            ),
            1 => (
                ResourceKindSettings {
                    normal_low: 0,
                    normal_high: 5,
                    concentrate_low: 13,
                    concentrate_high: 16,
                    concentrate_seperation: 23,
                    concentrate_diffusion: 5,
                },
                6,
                17,
            ),
            _ => (
                ResourceKindSettings {
                    normal_low: 1,
                    normal_high: 5,
                    concentrate_low: 16,
                    concentrate_high: 16,
                    concentrate_seperation: 19,
                    concentrate_diffusion: 4,
                },
                7,
                18,
            ),
        };

        let fuel_settings = match fuel.value() {
            0 => {
                resource_min += 2;
                resource_max += 1;

                ResourceKindSettings {
                    normal_low: 1,
                    normal_high: 2,
                    concentrate_low: 8,
                    concentrate_high: 12,
                    concentrate_seperation: 29,
                    concentrate_diffusion: 6,
                }
            }
            1 => {
                resource_min += 3;
                resource_max += 2;

                ResourceKindSettings {
                    normal_low: 2,
                    normal_high: 3,
                    concentrate_low: 12,
                    concentrate_high: 16,
                    concentrate_seperation: 24,
                    concentrate_diffusion: 5,
                }
            }
            _ => {
                resource_min += 4;
                resource_max += 3;

                ResourceKindSettings {
                    normal_low: 2,
                    normal_high: 4,
                    concentrate_low: 16,
                    concentrate_high: 16,
                    concentrate_seperation: 20,
                    concentrate_diffusion: 4,
                }
            }
        };

        let mixed_resource_seperation = match raw.value() + fuel.value() {
            0 => 49,
            1 => 44,
            2 => 40,
            3 => 36,
            _ => 33,
        };

        let gold_settings = match gold.value() {
            0 => ResourceKindSettings {
                normal_low: 0,
                normal_high: 0,
                concentrate_low: 5,
                concentrate_high: 9,
                concentrate_seperation: 39,
                concentrate_diffusion: 6,
            },
            1 => {
                resource_max += 1;

                ResourceKindSettings {
                    normal_low: 0,
                    normal_high: 0,
                    concentrate_low: 8,
                    concentrate_high: 12,
                    concentrate_seperation: 32,
                    concentrate_diffusion: 5,
                }
            }
            _ => {
                resource_min += 1;
                resource_max += 2;

                ResourceKindSettings {
                    normal_low: 0,
                    normal_high: 1,
                    concentrate_low: 12,
                    concentrate_high: 16,
                    concentrate_seperation: 26,
                    concentrate_diffusion: 4,
                }
            }
        };

        let (alien_seperation, alien_unit_value) = match derelicts.value() {
            0 => (0, 0),
            1 => (65, 20),
            _ => (50, 30),
        };

        Self {
            max_resources: resource_max,
            min_resources: resource_min,
            mixed_resource_seperation,
            raw: raw_settings,
            fuel: fuel_settings,
            gold: gold_settings,
            alien_seperation,
            alien_unit_value,
        }
    }

    /// Parameters of a concrete resource type.
    #[inline]
    pub fn kind(&self, kind: ResourceKind) -> &ResourceKindSettings {
        match kind {
            ResourceKind::Raw => &self.raw,
            ResourceKind::Fuel => &self.fuel,
            ResourceKind::Gold => &self.gold,
        }
    }
}

/// Team starting position — `UnitsManager_TeamMissionSupplies[team].starting_position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamStart {
    /// Team (`PLAYER_TEAM_RED..GRAY`).
    pub team: TeamId,
    /// Starting position (mutated by `find_valid_starting_position`).
    pub position: Point,
}

impl TeamStart {
    /// Creates a starting-position record.
    #[inline]
    pub const fn new(team: TeamId, position: Point) -> Self {
        Self { team, position }
    }
}

/// Alien unit cost in turns — `UnitValues::GetAttribute(ATTRIB_TURNS)`.
///
/// In P2 the attribute tables (93×14) are not yet ported, so the values come
/// as input. For the alien team `current_values == base_values`, so one
/// table covers both uses in `GameManager_SpawnAlienDerelicts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlienUnitCosts {
    /// `ALNTANK` — also the `cost` in `GameManager_SpawnAlienDerelicts`.
    pub alien_tank: i32,
    /// `JUGGRNT`.
    pub juggernaut: i32,
    /// `ALNASGUN`.
    pub alien_assault_gun: i32,
    /// `ALNPLANE`.
    pub alien_plane: i32,
}

impl AlienUnitCosts {
    /// `ATTRIB_TURNS` of the unit; panics for types the generation does not request
    /// (building/bridge/slab: their cost is not read in C++).
    #[inline]
    pub fn turns(&self, unit: UnitType) -> i32 {
        match unit {
            UnitType::AlienTank => self.alien_tank,
            UnitType::Juggernaut => self.juggernaut,
            UnitType::AlienAssaultGun => self.alien_assault_gun,
            UnitType::AlienPlane => self.alien_plane,
            other => panic!("AlienUnitCosts::turns: unrequested unit type {other:?}"),
        }
    }
}

/// One `UnitsManager_DeployUnit` call during alien derelict generation.
///
/// Entry order — C++ deployment order (slab → building → bridges →
/// units), hence also the RNG call order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlienPlacement {
    /// Unit/building type.
    pub unit_type: UnitType,
    /// Deployment cell.
    pub position: Point,
}

/// Game generation input: planet, settings, teams and derelict cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSetup {
    /// Planet (`settings["world"]`); the `.wrl` asset choice is outside the crate.
    pub planet: Planet,
    /// Numeric generation parameters (from menu levels).
    pub settings: GenerationSettings,
    /// Active teams **in `PLAYER_TEAM_RED..GRAY` order** with starting
    /// positions (as `GameManager_InitGame` iterates teams).
    pub teams: Vec<TeamStart>,
    /// Alien unit costs.
    pub alien_costs: AlienUnitCosts,
}

/// Generation result: the map and alien derelict placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupOutput {
    /// Map: surface + resources.
    pub map: Map,
    /// Deployed derelicts (in `UnitsManager_DeployUnit` order).
    pub aliens: Vec<AlienPlacement>,
}

impl ResourceRange {}

impl ResourceAllocator {}

impl BridgeCells {}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
