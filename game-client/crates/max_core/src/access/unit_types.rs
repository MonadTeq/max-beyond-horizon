//! C++ access constants, the SC_UNITS property table and scan-range geometry.
//! Split from `access` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// C++ constants (access.cpp / enums.hpp)
// ---------------------------------------------------------------------------

/// `AccessModifier_NoModifiers`.
pub const ACCESS_MODIFIER_NONE: u32 = 0x00;

/// `AccessModifier_EnemySameClassBlocks`.
pub const ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS: u32 = 0x01;

/// `AccessModifier_SameClassBlocks`.
pub const ACCESS_MODIFIER_SAME_CLASS_BLOCKS: u32 = 0x02;

/// `AccessModifier_Unused`.
pub const ACCESS_MODIFIER_UNUSED: u32 = 0x04;

/// `AccessModifier_MovesUnderBridge`.
pub const ACCESS_MODIFIER_MOVES_UNDER_BRIDGE: u32 = 0x08;

/// `AccessModifier_IgnoreVisibility`.
pub const ACCESS_MODIFIER_IGNORE_VISIBILITY: u32 = 0x10;

/// `AccessModifier_IgnoreSurfaceClass`.
pub const ACCESS_MODIFIER_IGNORE_SURFACE_CLASS: u32 = 0x20;

/// `TARGET_CLASS_NONE` (`access.cpp`).
pub const TARGET_CLASS_NONE: u32 = 0x0;

/// `TARGET_CLASS_LAND_STEALTH`.
pub const TARGET_CLASS_LAND_STEALTH: u32 = 0x1;

/// `TARGET_CLASS_SEA_STEALTH`.
pub const TARGET_CLASS_SEA_STEALTH: u32 = 0x2;

/// `TARGET_CLASS_LAND`.
pub const TARGET_CLASS_LAND: u32 = 0x4;

/// `TARGET_CLASS_WATER`.
pub const TARGET_CLASS_WATER: u32 = 0x8;

/// `TARGET_CLASS_AIR`.
pub const TARGET_CLASS_AIR: u32 = 0x10;

/// `SURFACE_TYPE_LAND`.
pub const SURFACE_TYPE_LAND: u8 = 0x1;

/// `SURFACE_TYPE_WATER`.
pub const SURFACE_TYPE_WATER: u8 = 0x2;

/// `SURFACE_TYPE_COAST`.
pub const SURFACE_TYPE_COAST: u8 = 0x4;

/// `SURFACE_TYPE_AIR`.
pub const SURFACE_TYPE_AIR: u8 = 0x8;

/// `SURFACE_TYPE_ALL`.
pub const SURFACE_TYPE_ALL: u8 = 0x0F;

/// `Access_IsWithinScanRange` (`access.cpp:353`) for an **explicit** anchor cell.
///
/// The simulation passes the unit's `grid` (`GameState::is_within_scan_range`);
/// the frame passes the cell the sprite stands in (`max_app::vision`), because
/// `UnitInfo::Move` (`unitinfo.cpp:1787-1816`) moves `grid_x/grid_y` — and with
/// them the scan — only when the sprite crosses into the next cell.
pub fn is_within_scan_range_at(anchor: Point, grid_x: i32, grid_y: i32, scan_range: i32) -> bool {
    let scan_area = (scan_range * 64) * (scan_range * 64);
    let radius_x = (grid_x - i32::from(anchor.x)) * 64;
    let radius_y = (grid_y - i32::from(anchor.y)) * 64;

    radius_x * radius_x + radius_y * radius_y <= scan_area
}

// ---------------------------------------------------------------------------
// Unit-type property table (SC_UNITS)
// ---------------------------------------------------------------------------

/// Unit-type flags and passability — C++ `Unit` fields (`units.json`/`SC_UNITS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitTypeProperties {
    /// `Unit::m_flags` (`crate::enums::unit_flags::*`).
    pub flags: u32,
    /// `Unit::m_land_type` (`SURFACE_TYPE_*`).
    pub land_type: u8,
}

impl UnitTypeProperties {
    pub(crate) const fn new(flags: u32, land_type: u8) -> Self {
        Self { flags, land_type }
    }
}

/// Properties of all 93 types — values from `assets/PATCHES.RES` (`SC_UNITS`),
/// the order matches [`UnitType`].
pub const UNIT_TYPE_PROPERTIES: [UnitTypeProperties; 93] = [
    // COMMTWR
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // POWERSTN
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // POWGEN
    UnitTypeProperties::new(0x01E0_4200, 0x1),
    // BARRACKS
    UnitTypeProperties::new(0x0140_4210, 0x1),
    // SHIELDGN
    UnitTypeProperties::new(0x0100_0210, 0x1),
    // RADAR
    UnitTypeProperties::new(0x01E0_4204, 0x1),
    // ADUMP
    UnitTypeProperties::new(0x01C0_4200, 0x1),
    // FDUMP
    UnitTypeProperties::new(0x01C0_4200, 0x1),
    // GOLDSM
    UnitTypeProperties::new(0x01C0_4200, 0x1),
    // DEPOT
    UnitTypeProperties::new(0x0140_4210, 0x1),
    // HANGAR
    UnitTypeProperties::new(0x0140_4210, 0x1),
    // DOCK
    UnitTypeProperties::new(0x0040_4210, 0x2),
    // CNCT_4W
    UnitTypeProperties::new(0x0040_4208, 0x7),
    // LRGRUBLE
    UnitTypeProperties::new(0x0000_0211, 0x1),
    // SMLRUBLE
    UnitTypeProperties::new(0x0000_0201, 0x1),
    // LRGTAPE
    UnitTypeProperties::new(0x0040_0211, 0x7),
    // SMLTAPE
    UnitTypeProperties::new(0x0040_0201, 0x7),
    // LRGSLAB
    UnitTypeProperties::new(0x0000_0211, 0x1),
    // SMLSLAB
    UnitTypeProperties::new(0x0000_0201, 0x1),
    // LRGCONES
    UnitTypeProperties::new(0x0000_0211, 0x1),
    // SMLCONES
    UnitTypeProperties::new(0x0000_0201, 0x1),
    // ROAD
    UnitTypeProperties::new(0x0040_0201, 0x1),
    // LANDPAD
    UnitTypeProperties::new(0x0040_4200, 0x1),
    // SHIPYARD
    UnitTypeProperties::new(0x0068_4210, 0x2),
    // LIGHTPLT
    UnitTypeProperties::new(0x0168_4210, 0x1),
    // LANDPLT
    UnitTypeProperties::new(0x0168_4210, 0x1),
    // SUPRTPLT
    UnitTypeProperties::new(0x0100_0210, 0x1),
    // AIRPLT
    UnitTypeProperties::new(0x0168_4210, 0x1),
    // HABITAT
    UnitTypeProperties::new(0x0140_4210, 0x1),
    // RESEARCH
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // GREENHSE
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // RECCENTR
    UnitTypeProperties::new(0x0100_0210, 0x1),
    // TRAINHAL
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // WTRPLTFM
    UnitTypeProperties::new(0x0040_4201, 0x6),
    // GUNTURRT
    UnitTypeProperties::new(0x07E2_4200, 0x1),
    // ANTIAIR
    UnitTypeProperties::new(0x07E2_4200, 0x1),
    // ARTYTRRT
    UnitTypeProperties::new(0x07E2_4200, 0x1),
    // ANTIMSSL
    UnitTypeProperties::new(0x07E6_4200, 0x1),
    // BLOCK
    UnitTypeProperties::new(0x00C0_4200, 0x1),
    // BRIDGE
    UnitTypeProperties::new(0x0040_4201, 0x6),
    // MININGST
    UnitTypeProperties::new(0x0160_4210, 0x1),
    // LANDMINE
    UnitTypeProperties::new(0x0440_4201, 0x1),
    // SEAMINE
    UnitTypeProperties::new(0x0440_4201, 0x2),
    // LNDEXPLD
    UnitTypeProperties::new(0x0000_0206, 0x0),
    // AIREXPLD
    UnitTypeProperties::new(0x0000_0206, 0x0),
    // SEAEXPLD
    UnitTypeProperties::new(0x0000_0206, 0x0),
    // BLDEXPLD
    UnitTypeProperties::new(0x0000_0206, 0x0),
    // HITEXPLD
    UnitTypeProperties::new(0x0000_0206, 0x0),
    // MASTER
    UnitTypeProperties::new(0x0460_0100, 0x1),
    // CONSTRCT
    UnitTypeProperties::new(0x0468_4180, 0x7),
    // SCOUT
    UnitTypeProperties::new(0x0462_4180, 0x7),
    // TANK
    UnitTypeProperties::new(0x0662_4100, 0x1),
    // ARTILLRY
    UnitTypeProperties::new(0x0462_4100, 0x1),
    // ROCKTLCH
    UnitTypeProperties::new(0x0466_4100, 0x1),
    // MISSLLCH
    UnitTypeProperties::new(0x0466_4100, 0x1),
    // SP_FLAK
    UnitTypeProperties::new(0x0662_4100, 0x1),
    // MINELAYR
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // SURVEYOR
    UnitTypeProperties::new(0x0460_4180, 0x7),
    // SCANNER
    UnitTypeProperties::new(0x0C60_4100, 0x1),
    // SPLYTRCK
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // GOLDTRCK
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // ENGINEER
    UnitTypeProperties::new(0x0468_4180, 0x7),
    // BULLDOZR
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // REPAIR
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // FUELTRCK
    UnitTypeProperties::new(0x0460_4100, 0x1),
    // CLNTRANS
    UnitTypeProperties::new(0x0460_4180, 0x7),
    // COMMANDO
    UnitTypeProperties::new(0x0442_4100, 0x5),
    // INFANTRY
    UnitTypeProperties::new(0x0442_4100, 0x5),
    // FASTBOAT
    UnitTypeProperties::new(0x0662_4080, 0x2),
    // CORVETTE
    UnitTypeProperties::new(0x0466_4080, 0x2),
    // BATTLSHP
    UnitTypeProperties::new(0x0662_4080, 0x2),
    // SUBMARNE
    UnitTypeProperties::new(0x0464_4080, 0x2),
    // SEATRANS
    UnitTypeProperties::new(0x0460_4080, 0x6),
    // MSSLBOAT
    UnitTypeProperties::new(0x0466_4080, 0x2),
    // SEAMNLYR
    UnitTypeProperties::new(0x0460_4080, 0x2),
    // CARGOSHP
    UnitTypeProperties::new(0x0460_4080, 0x6),
    // FIGHTER
    UnitTypeProperties::new(0x0466_4040, 0xF),
    // BOMBER
    UnitTypeProperties::new(0x0466_4040, 0xF),
    // AIRTRANS
    UnitTypeProperties::new(0x0460_4040, 0xF),
    // AWAC
    UnitTypeProperties::new(0x0C60_4040, 0xF),
    // JUGGRNT
    UnitTypeProperties::new(0x1466_0080, 0x2),
    // ALNTANK
    UnitTypeProperties::new(0x1666_0100, 0x1),
    // ALNASGUN
    UnitTypeProperties::new(0x1466_0100, 0x1),
    // ALNPLANE
    UnitTypeProperties::new(0x1466_0040, 0xF),
    // ROCKET
    UnitTypeProperties::new(0x0000_0020, 0x0),
    // TORPEDO
    UnitTypeProperties::new(0x0000_0021, 0x0),
    // ALNMISSL
    UnitTypeProperties::new(0x0000_0020, 0x0),
    // ALNTBALL
    UnitTypeProperties::new(0x0000_0020, 0x0),
    // ALNABALL
    UnitTypeProperties::new(0x0000_0020, 0x0),
    // RKTSMOKE
    UnitTypeProperties::new(0x0000_0026, 0x0),
    // TRPBUBLE
    UnitTypeProperties::new(0x0000_0027, 0x0),
    // HARVSTER
    UnitTypeProperties::new(0x0000_0200, 0x1),
    // WALDO
    UnitTypeProperties::new(0x0000_0201, 0x1),
];

/// Unit-type properties (`ResourceManager_GetUnit(type).GetFlags()/GetLandType()`).
#[inline]
pub fn unit_type_properties(unit_type: UnitType) -> UnitTypeProperties {
    UNIT_TYPE_PROPERTIES[unit_type as usize]
}

/// Unit-type flags (`ResourceManager_GetUnit(type).GetFlags()`).
#[inline]
pub fn unit_type_flags(unit_type: UnitType) -> u32 {
    unit_type_properties(unit_type).flags
}

/// Unit-type passability (`ResourceManager_GetUnit(type).GetLandType()`).
#[inline]
pub fn unit_type_land_type(unit_type: UnitType) -> u8 {
    unit_type_properties(unit_type).land_type
}
