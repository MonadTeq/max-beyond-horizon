//! Passability, cell occupancy and group orders.
//!
//! Oracle: `origins/max-cpp-port/src/access.cpp` (`Access_IsAccessible`,
//! `Access_GetModifiedSurfaceType`, `Access_GetAttackTarget`,
//! `Access_GetAttackTarget2`, `Access_GetTeamUnit`,
//! `Access_GetActiveUnitWithFlags`, `Access_GetReceiverUnit`, `Access_GetUnit2`,
//! `Access_CanReceiveUnits`, `Access_GetStoredUnitCount`,
//! `Access_IsWithinAttackRange`, `Access_GetSquaredDistance`,
//! `Access_GetApproximateDistance`, `Access_GetValidAttackTargetTypes`,
//! `Access_IsValidAttackTarget*`, `Access_GetAttackPosition` — the latter lives in
//! `units_manager.cpp`, but by meaning belongs to access), `Access_SetUnitDestination`,
//! `Access_TriggerEnemyMine`, `Access_ProcessNewGroupOrder`,
//! `Access_ProcessGroupAirPath`; `paths.cpp` (`Paths_IsOccupied`); `unitinfo.cpp`
//! (`UnitInfo::AttemptSideStep`, `UnitInfo::AreTherePins`,
//! `UnitsManager_IsEngaged`/`IsEngagedByInfiltrator` from `units_manager.cpp`),
//! `units.cpp` (`SC_UNITS`: flags and `land_type` of 93 types), DESIGN.md §2.
//!
//! # Type table
//!
//! The C++ port reads unit flags and `land_type` from the `SC_UNITS` resource
//! (`Units::LoadResource`, `assets/PATCHES.RES`). `max_core` has no file I/O,
//! so the [`UNIT_TYPE_PROPERTIES`] table is generated from the same resource and
//! committed (values are C++ `UNIT_FLAGS`/`SURFACE_TYPE_*`). Row order —
//! `UnitType` order (0x00–0x5C), which is also `ResourceID` order.
//!
//! # Occupancy and groups
//!
//! `GameState` keeps a `MapHash` (`hash.rs`) — an exact analog of C++ `Hash_MapHash`
//! (cell → units in insertion order; for buildings — 2×2 cells). C++ `UnitInfoGroup`
//! group lists are modeled by parallel `GameState` tables
//! (`unit_group`/`groups`): the lists are not serialized in V70, so there is no
//! separate field in [`crate::unit::UnitInfo`].

use crate::classification::{Environment, Footprint, UnitTypeClassify};
use crate::enums::unit_flags::{
    GROUND_COVER, HOVERING, MOBILE_AIR_UNIT, MOBILE_LAND_UNIT, MOBILE_SEA_UNIT, SELECTABLE,
    STATIONARY,
};
use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::{Point, DIRECTION_OFFSETS};
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo};
use crate::unit_order;
use crate::unit_values::{ATTRIB_RANGE, ATTRIB_SPEED, ATTRIB_STORAGE, ATTRIB_TURNS};
mod attack_targets;
mod groups;
mod helpers;
mod movement_transport;
mod passability;
mod unit_types;

pub(crate) use self::attack_targets::get_active_unit_with_flags;
pub(crate) use self::attack_targets::get_attack_target;
pub(crate) use self::attack_targets::get_attack_target2;
pub(crate) use self::attack_targets::get_bridge;
pub(crate) use self::attack_targets::get_enemy_mine_on_sentry;
pub(crate) use self::attack_targets::get_team_unit;
pub(crate) use self::attack_targets::get_team_unit_by_environments;
pub(crate) use self::attack_targets::is_unit_busy_at_location;
pub(crate) use self::attack_targets::is_valid_attack_target;
pub(crate) use self::attack_targets::is_valid_attack_target_ex;
pub(crate) use self::attack_targets::is_valid_attack_target_point;
pub use self::attack_targets::is_valid_attack_target_type;
pub use self::attack_targets::is_valid_attack_target_type_ex;
pub(crate) use self::attack_targets::trigger_enemy_mine;
pub use self::attack_targets::valid_attack_target_types;
#[cfg(test)]
pub(crate) use self::groups::assign_unit_group;
pub(crate) use self::groups::clear_unit_group;
pub(crate) use self::groups::dissolve_group;
pub(crate) use self::groups::group_attack_order;
pub(crate) use self::groups::group_members_of;
pub(crate) use self::groups::multi_select;
pub(crate) use self::groups::process_new_group_order;
pub(crate) use self::groups::toggle_group_member;
#[cfg(test)]
pub(crate) use self::groups::update_group_speed;
pub use self::groups::MOBILE_UNIT_MASK;
pub use self::groups::UNIT_GROUP_LIMIT;
pub(crate) use self::helpers::build_clearing;
pub(crate) use self::helpers::destroy_utilities;
pub use self::helpers::disable_turns;
pub use self::helpers::get_attack_range;
pub(crate) use self::helpers::get_repair_shop_client_count;
pub use self::helpers::is_adjacent_to_grid;
pub use self::helpers::is_transporter_full;
pub(crate) use self::helpers::is_unload_site_taken;
pub use self::movement_transport::are_there_pins;
pub use self::movement_transport::can_receive_units;
pub(crate) use self::movement_transport::get_attack_position;
pub(crate) use self::movement_transport::get_receiver_unit;
pub(crate) use self::movement_transport::get_stored_unit_count;
pub(crate) use self::movement_transport::get_unit2;
pub(crate) use self::movement_transport::is_engaged;
pub(crate) use self::movement_transport::is_engaged_by_infiltrator;
pub use self::movement_transport::is_stealth_action_in_progress;
pub(crate) use self::movement_transport::paths_is_occupied;
pub(crate) use self::movement_transport::set_unit_destination;
pub use self::passability::approximate_distance;
pub use self::passability::approximate_distance_points;
pub(crate) use self::passability::is_accessible;
pub(crate) use self::passability::is_accessible_ignoring;
pub(crate) use self::passability::is_accessible_unit;
pub use self::passability::is_bridge_elevated;
pub(crate) use self::passability::is_within_attack_range;
pub(crate) use self::passability::modified_surface_type;
pub use self::passability::squared_distance;
pub(crate) use self::passability::surface_type;
pub(crate) use self::passability::target_class;
pub use self::unit_types::is_within_scan_range_at;
pub use self::unit_types::unit_type_flags;
pub use self::unit_types::unit_type_land_type;
pub use self::unit_types::unit_type_properties;
pub use self::unit_types::UnitTypeProperties;
pub use self::unit_types::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS;
pub use self::unit_types::ACCESS_MODIFIER_IGNORE_SURFACE_CLASS;
pub use self::unit_types::ACCESS_MODIFIER_IGNORE_VISIBILITY;
pub use self::unit_types::ACCESS_MODIFIER_MOVES_UNDER_BRIDGE;
pub use self::unit_types::ACCESS_MODIFIER_NONE;
pub use self::unit_types::ACCESS_MODIFIER_SAME_CLASS_BLOCKS;
pub use self::unit_types::ACCESS_MODIFIER_UNUSED;
pub use self::unit_types::SURFACE_TYPE_AIR;
pub use self::unit_types::SURFACE_TYPE_ALL;
pub use self::unit_types::SURFACE_TYPE_COAST;
pub use self::unit_types::SURFACE_TYPE_LAND;
pub use self::unit_types::SURFACE_TYPE_WATER;
pub use self::unit_types::TARGET_CLASS_AIR;
pub use self::unit_types::TARGET_CLASS_LAND;
pub use self::unit_types::TARGET_CLASS_LAND_STEALTH;
pub use self::unit_types::TARGET_CLASS_NONE;
pub use self::unit_types::TARGET_CLASS_SEA_STEALTH;
pub use self::unit_types::TARGET_CLASS_WATER;
pub use self::unit_types::UNIT_TYPE_PROPERTIES;

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
