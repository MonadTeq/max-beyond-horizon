//! Byte constants: unit flags, cargo, connectors, AI state and info-map values.
//!
//! Split from `enums` under HR-2.2; behaviour-neutral.

// ---------------------------------------------------------------------------
// Byte constants (flags, cargo, connectors)
// ---------------------------------------------------------------------------

/// Unit flags — C++ anonymous enum `GROUND_COVER` … `REGENERATING_UNIT`.
///
/// In C++ these are `uint32_t` bits; here they are constants without an external `bitflags`.
pub mod unit_flags {
    /// Ground cover.
    pub const GROUND_COVER: u32 = 0x1;
    /// An explosion is in progress.
    pub const EXPLODING: u32 = 0x2;
    /// Animated unit.
    pub const ANIMATED: u32 = 0x4;
    /// Connector unit.
    pub const CONNECTOR_UNIT: u32 = 0x8;
    /// Building.
    pub const BUILDING: u32 = 0x10;
    /// Missile unit.
    pub const MISSILE_UNIT: u32 = 0x20;
    /// Air mobile unit.
    pub const MOBILE_AIR_UNIT: u32 = 0x40;
    /// Sea mobile unit.
    pub const MOBILE_SEA_UNIT: u32 = 0x80;
    /// Land mobile unit.
    pub const MOBILE_LAND_UNIT: u32 = 0x100;
    /// Stationary unit.
    pub const STATIONARY: u32 = 0x200;
    /// GRAY team hash bit.
    pub const HASH_TEAM_GRAY: u32 = 0x400;
    /// BLUE team hash bit.
    pub const HASH_TEAM_BLUE: u32 = 0x800;
    /// GREEN team hash bit.
    pub const HASH_TEAM_GREEN: u32 = 0x1000;
    /// RED team hash bit.
    pub const HASH_TEAM_RED: u32 = 0x2000;
    /// The unit can be upgraded.
    pub const UPGRADABLE: u32 = 0x4000;
    /// Hash bit of derelict/neutral units.
    pub const HASH_TEAM_DERELICT: u32 = 0x8000;
    /// Hovering unit.
    pub const HOVERING: u32 = 0x10000;
    /// Has a fire sprite.
    pub const HAS_FIRING_SPRITE: u32 = 0x20000;
    /// Fires rockets.
    pub const FIRES_MISSILES: u32 = 0x40000;
    /// Builder unit.
    pub const CONSTRUCTOR_UNIT: u32 = 0x80000;
    /// Electronic unit.
    pub const ELECTRONIC_UNIT: u32 = 0x200000;
    /// Selectable.
    pub const SELECTABLE: u32 = 0x400000;
    /// Autonomous.
    pub const STANDALONE: u32 = 0x800000;
    /// Requires a plate.
    pub const REQUIRES_SLAB: u32 = 0x1000000;
    /// Turret sprite.
    pub const TURRET_SPRITE: u32 = 0x2000000;
    /// Sentinel unit.
    pub const SENTRY_UNIT: u32 = 0x4000000;
    /// Rotating turret.
    pub const SPINNING_TURRET: u32 = 0x8000000;
    /// Regenerating unit.
    pub const REGENERATING_UNIT: u32 = 0x10000000;
}

/// Cargo flags — C++ `CARGO_*` (cargo type is the low 5 bits).
pub const CARGO_FUEL: u8 = 0x20;
/// Cargo flag "gold".
pub const CARGO_GOLD: u8 = 0x40;
/// Cargo flag "materials".
pub const CARGO_MATERIALS: u8 = 0x80;
/// Cargo amount mask (low 5 bits).
pub const CARGO_MASK: u8 = 0x1F;

/// Connector directions — C++ `ConnectorDirectionType` (8 bits).
pub const CONNECTOR_NORTH_LEFT: u16 = 0x1;
/// North-right.
pub const CONNECTOR_NORTH_RIGHT: u16 = 0x2;
/// East-top.
pub const CONNECTOR_EAST_TOP: u16 = 0x4;
/// East-bottom.
pub const CONNECTOR_EAST_BOTTOM: u16 = 0x8;
/// South-left.
pub const CONNECTOR_SOUTH_LEFT: u16 = 0x10;
/// South-right.
pub const CONNECTOR_SOUTH_RIGHT: u16 = 0x20;
/// West-top.
pub const CONNECTOR_WEST_TOP: u16 = 0x40;
/// West-bottom.
pub const CONNECTOR_WEST_BOTTOM: u16 = 0x80;
/// Connection under test (not a direction).
pub const CONNECTION_BEING_TESTED: u16 = 0x400;

/// `NO_RETREAT` bit in `UnitInfo::ai_state_bits`.
pub const AI_STATE_NO_RETREAT: u32 = 1;
/// Target cooldown mask in `ai_state_bits`.
pub const AI_STATE_TARGET_COOLDOWN_MASK: u32 = 0xFE;
/// "Movement finished" reminder.
pub const AI_STATE_MOVE_FINISHED_REMINDER: u32 = 0x100;
/// "Retreat" reminder.
pub const AI_STATE_RETREAT_REMINDER: u32 = 0x200;

/// Team visibility mask in `ResourceMap` (the actual one, see DESIGN risk 5).
pub const RESOURCE_MAP_VISIBILITY_MASK: u16 = 0x3C00;

/// `InfoMapType` values (AI): no information.
pub const INFO_MAP_NO_INFO: u8 = 0x00;
/// Surveyed.
pub const INFO_MAP_EXPLORED: u8 = 0x01;
/// Minefield.
pub const INFO_MAP_MINE_FIELD: u8 = 0x02;
/// Frontier.
pub const INFO_MAP_FRONTIER: u8 = 0x04;
/// Clearing zone.
pub const INFO_MAP_CLEAR_OUT_ZONE: u8 = 0x08;
