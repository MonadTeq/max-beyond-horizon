//! `UnitType` — the 93 `ResourceID` variants and their resource tokens.
//!
//! Split from `enums` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Unit type: 93 ResourceID / UnitType variants
// ---------------------------------------------------------------------------

enum_u16! {
    /// Unit type — C++ `ResourceID` (range `UNIT_START..UNIT_END`), save.md
    /// `UnitType`.
    ///
    /// 93 game types, `#[repr(u16)]`, values 0x00–0x5C; 0x5D (`UNIT_END`) is
    /// a counter, not a variant. The names are semantic (the C++ token / save.md name is given in
    /// the comments); the resource token of a type is returned by [`UnitType::tag`].
    UnitType {
        /// `COMMTWR` / `UNIT_TYPE_GOLD_REFINERY`.
        GoldRefinery = 0x00,
        /// `POWERSTN` / `POWER_STATION`.
        PowerStation = 0x01,
        /// `POWGEN` / `POWER_GENERATOR`.
        PowerGenerator = 0x02,
        /// `BARRACKS` / `BARRACKS`.
        Barracks = 0x03,
        /// `SHIELDGN` / `ALIEN_BUILDING_1`.
        MonopoleMine = 0x04,
        /// `RADAR` / `RADAR`.
        Radar = 0x05,
        /// `ADUMP` / `STORAGE_UNIT`.
        MaterialStorage = 0x06,
        /// `FDUMP` / `FUEL_TANK`.
        FuelStorage = 0x07,
        /// `GOLDSM` / `GOLD_VAULT`.
        GoldVault = 0x08,
        /// `DEPOT` / `DEPOT`.
        Depot = 0x09,
        /// `HANGAR` / `HANGAR`.
        Hangar = 0x0A,
        /// `DOCK` / `DOCK`.
        Dock = 0x0B,
        /// `CNCT_4W` / `CONNECTOR`.
        Connector = 0x0C,
        /// `LRGRUBLE` / `LARGE_RUBBLE_1`.
        LargeRubble = 0x0D,
        /// `SMLRUBLE` / `SMALL_RUBBLE_1`.
        SmallRubble = 0x0E,
        /// `LRGTAPE` / `LARGE_TAPE`.
        LargeTape = 0x0F,
        /// `SMLTAPE` / `SMALL_TAPE`.
        SmallTape = 0x10,
        /// `LRGSLAB` / `LARGE_SLAB`.
        LargeSlab = 0x11,
        /// `SMLSLAB` / `SMALL_SLAB`.
        SmallSlab = 0x12,
        /// `LRGCONES` / `LARGE_CONES`.
        LargeCones = 0x13,
        /// `SMLCONES` / `SMALL_CONES`.
        SmallCones = 0x14,
        /// `ROAD` / `ROAD`.
        Road = 0x15,
        /// `LANDPAD` / `LANDING_PAD`.
        LandingPad = 0x16,
        /// `SHIPYARD` / `SHIPYARD`.
        Shipyard = 0x17,
        /// `LIGHTPLT` / `LIGHT_VEHICLE_PLANT`.
        LightVehiclePlant = 0x18,
        /// `LANDPLT` / `HEAVY_VEHICLE_PLANT`.
        HeavyVehiclePlant = 0x19,
        /// `SUPRTPLT` / `ALIEN_BUILDING_2`.
        SupportPlant = 0x1A,
        /// `AIRPLT` / `AIR_UNITS_PLANT`.
        AirUnitsPlant = 0x1B,
        /// `HABITAT` / `HABITAT`.
        Habitat = 0x1C,
        /// `RESEARCH` / `RESEARCH_CENTER`.
        ResearchCentre = 0x1D,
        /// `GREENHSE` / `ECOSPHERE`.
        EcoSphere = 0x1E,
        /// `RECCENTR` / `ALIEN_BUILDING_3`.
        RecreationCenter = 0x1F,
        /// `TRAINHAL` / `TRAINING_HALL`.
        TrainingHall = 0x20,
        /// `WTRPLTFM` / `WATER_PLATFORM`.
        WaterPlatform = 0x21,
        /// `GUNTURRT` / `GUN_TURRET`.
        GunTurret = 0x22,
        /// `ANTIAIR` / `ANTI_AIRCRAFT`.
        AntiAir = 0x23,
        /// `ARTYTRRT` / `ARTILLERY`.
        Artillery = 0x24,
        /// `ANTIMSSL` / `MISSILE_LAUNCHER`.
        MissileLauncher = 0x25,
        /// `BLOCK` / `CONCRETE_BLOCK`.
        ConcreteBlock = 0x26,
        /// `BRIDGE` / `BRIDGE`.
        Bridge = 0x27,
        /// `MININGST` / `MINING_STATION`.
        MiningStation = 0x28,
        /// `LANDMINE` / `LAND_MINE`.
        LandMine = 0x29,
        /// `SEAMINE` / `SEA_MINE`.
        SeaMine = 0x2A,
        /// `LNDEXPLD` / `LAND_EXPLOSION`.
        LandExplosion = 0x2B,
        /// `AIREXPLD` / `AIR_EXPLOSION`.
        AirExplosion = 0x2C,
        /// `SEAEXPLD` / `SEA_EXPLOSION`.
        SeaExplosion = 0x2D,
        /// `BLDEXPLD` / `BUILDING_EXPLOSION`.
        BuildingExplosion = 0x2E,
        /// `HITEXPLD` / `HIT_EXPLOSION`.
        HitExplosion = 0x2F,
        /// `MASTER` / `MASTER_BUILDER`.
        MasterBuilder = 0x30,
        /// `CONSTRCT` / `CONSTRUCTOR`.
        Constructor = 0x31,
        /// `SCOUT` / `SCOUT`.
        Scout = 0x32,
        /// `TANK` / `TANK`.
        Tank = 0x33,
        /// `ARTILLRY` / `ASSAULT_GUN`.
        AssaultGun = 0x34,
        /// `ROCKTLCH` / `ROCKET_LAUNCHER`.
        RocketLauncher = 0x35,
        /// `MISSLLCH` / `MISSILE_CRAWLER`.
        MissileCrawler = 0x36,
        /// `SP_FLAK` / `MOBILE_ANTI_AIRCRAFT`.
        MobileAntiAir = 0x37,
        /// `MINELAYR` / `MINE_LAYER`.
        MineLayer = 0x38,
        /// `SURVEYOR` / `SURVEYOR`.
        Surveyor = 0x39,
        /// `SCANNER` / `SCANNER`.
        Scanner = 0x3A,
        /// `SPLYTRCK` / `SUPPLY_TRUCK`.
        SupplyTruck = 0x3B,
        /// `GOLDTRCK` / `GOLD_TRUCK`.
        GoldTruck = 0x3C,
        /// `ENGINEER` / `ENGINEER`.
        Engineer = 0x3D,
        /// `BULLDOZR` / `BULLDOZER`.
        Bulldozer = 0x3E,
        /// `REPAIR` / `REPAIR_UNIT`.
        RepairUnit = 0x3F,
        /// `FUELTRCK` / `FUEL_TRUCK`.
        FuelTruck = 0x40,
        /// `CLNTRANS` / `PERSONNEL_CARRIER`.
        ArmouredPersonnelCarrier = 0x41,
        /// `COMMANDO` / `INFILTRATOR`.
        Infiltrator = 0x42,
        /// `INFANTRY` / `INFANTRY`.
        Infantry = 0x43,
        /// `FASTBOAT` / `ESCORT`.
        Escort = 0x44,
        /// `CORVETTE` / `CORVETTE`.
        Corvette = 0x45,
        /// `BATTLSHP` / `GUNBOAT`.
        Gunboat = 0x46,
        /// `SUBMARNE` / `SUBMARINE`.
        Submarine = 0x47,
        /// `SEATRANS` / `SEA_TRANSPORT`.
        SeaTransport = 0x48,
        /// `MSSLBOAT` / `MISSILE_CRUISER`.
        MissileCruiser = 0x49,
        /// `SEAMNLYR` / `SEA_MINE_LAYER`.
        SeaMineLayer = 0x4A,
        /// `CARGOSHP` / `CARGO_SHIP`.
        CargoShip = 0x4B,
        /// `FIGHTER` / `FIGHTER`.
        Fighter = 0x4C,
        /// `BOMBER` / `GROUND_ATTACK_PLANE`.
        Bomber = 0x4D,
        /// `AIRTRANS` / `AIR_TRANSPORT`.
        AirTransport = 0x4E,
        /// `AWAC` / `AWAC`.
        Awac = 0x4F,
        /// `JUGGRNT` / `ALIEN_GUNBOAT`.
        Juggernaut = 0x50,
        /// `ALNTANK` / `ALIEN_TANK`.
        AlienTank = 0x51,
        /// `ALNASGUN` / `ALIEN_ASSAULT_GUN`.
        AlienAssaultGun = 0x52,
        /// `ALNPLANE` / `ALIEN_ATTACK_PLANE`.
        AlienPlane = 0x53,
        /// `ROCKET` / `MISSILE`.
        Rocket = 0x54,
        /// `TORPEDO` / `TORPEDO`.
        Torpedo = 0x55,
        /// `ALNMISSL` / `ALIEN_MISSILE`.
        AlienMissile = 0x56,
        /// `ALNTBALL` / `TANK_PLASMA_BALL`.
        AlienTankBall = 0x57,
        /// `ALNABALL` / `ARTILLERY_PLASMA_BALL`.
        AlienArtilleryBall = 0x58,
        /// `RKTSMOKE` / `SMOKE_TRAIL`.
        RocketSmoke = 0x59,
        /// `TRPBUBLE` / `BUBBLE_TRAIL`.
        TorpedoBubble = 0x5A,
        /// `HARVSTER` / `HARVESTER`.
        Harvester = 0x5B,
        /// `WALDO` / `DEAD_WALDO`.
        DeadWaldo = 0x5C,
    }
}

/// `UNIT_END` from `resourcetable.hpp`: number of unit types (0x5D = 93).
pub const UNIT_END: u16 = 0x5D;
/// Number of unit types.
pub const UNIT_TYPE_COUNT: usize = UnitType::COUNT;

/// Resource token of a unit type — C++ `ResourceID` / the `SC_UNITS` resource.
///
/// The token (`COMMTWR`, `MININGST`, …) is **data** (compatibility with the file
/// resources), not the type name: rule 6.4 of `rust-programming-rules.md`. It is also
/// the first part of the doc comment of each variant (`/// TOKEN / C++_NAME`) and
/// the key of the User-Friendly Name table in the presentation layer (`max_app`,
/// `data/unit_names.json`).
///
/// C++ correspondence: `resourcetable.hpp` / `UNIT_TYPE_*`, `ResourceManager_GetUnit`.
impl UnitType {
    /// Resource token of the type (`COMMTWR` for [`UnitType::GoldRefinery`], etc.).
    ///
    /// For all 93 variants: the value is exactly the first part of the doc comment of
    /// the variant. The order and discriminants of the enum are not affected.
    #[inline]
    pub fn tag(&self) -> &'static str {
        match self {
            UnitType::GoldRefinery => "COMMTWR",
            UnitType::PowerStation => "POWERSTN",
            UnitType::PowerGenerator => "POWGEN",
            UnitType::Barracks => "BARRACKS",
            UnitType::MonopoleMine => "SHIELDGN",
            UnitType::Radar => "RADAR",
            UnitType::MaterialStorage => "ADUMP",
            UnitType::FuelStorage => "FDUMP",
            UnitType::GoldVault => "GOLDSM",
            UnitType::Depot => "DEPOT",
            UnitType::Hangar => "HANGAR",
            UnitType::Dock => "DOCK",
            UnitType::Connector => "CNCT_4W",
            // 0x0D–0x14: decorations — debris, tracks, plates, cones.
            UnitType::LargeRubble => "LRGRUBLE",
            UnitType::SmallRubble => "SMLRUBLE",
            UnitType::LargeTape => "LRGTAPE",
            UnitType::SmallTape => "SMLTAPE",
            UnitType::LargeSlab => "LRGSLAB",
            UnitType::SmallSlab => "SMLSLAB",
            UnitType::LargeCones => "LRGCONES",
            UnitType::SmallCones => "SMLCONES",
            // 0x15–0x2A: buildings, roads, mines.
            UnitType::Road => "ROAD",
            UnitType::LandingPad => "LANDPAD",
            UnitType::Shipyard => "SHIPYARD",
            UnitType::LightVehiclePlant => "LIGHTPLT",
            UnitType::HeavyVehiclePlant => "LANDPLT",
            UnitType::SupportPlant => "SUPRTPLT",
            UnitType::AirUnitsPlant => "AIRPLT",
            UnitType::Habitat => "HABITAT",
            UnitType::ResearchCentre => "RESEARCH",
            UnitType::EcoSphere => "GREENHSE",
            UnitType::RecreationCenter => "RECCENTR",
            UnitType::TrainingHall => "TRAINHAL",
            UnitType::WaterPlatform => "WTRPLTFM",
            UnitType::GunTurret => "GUNTURRT",
            UnitType::AntiAir => "ANTIAIR",
            UnitType::Artillery => "ARTYTRRT",
            UnitType::MissileLauncher => "ANTIMSSL",
            UnitType::ConcreteBlock => "BLOCK",
            UnitType::Bridge => "BRIDGE",
            UnitType::MiningStation => "MININGST",
            UnitType::LandMine => "LANDMINE",
            UnitType::SeaMine => "SEAMINE",
            // 0x2B–0x2F: explosion effects.
            UnitType::LandExplosion => "LNDEXPLD",
            UnitType::AirExplosion => "AIREXPLD",
            UnitType::SeaExplosion => "SEAEXPLD",
            UnitType::BuildingExplosion => "BLDEXPLD",
            UnitType::HitExplosion => "HITEXPLD",
            // 0x30–0x53: unit types (builder, combat, transport, alien).
            UnitType::MasterBuilder => "MASTER",
            UnitType::Constructor => "CONSTRCT",
            UnitType::Scout => "SCOUT",
            UnitType::Tank => "TANK",
            UnitType::AssaultGun => "ARTILLRY",
            UnitType::RocketLauncher => "ROCKTLCH",
            UnitType::MissileCrawler => "MISSLLCH",
            UnitType::MobileAntiAir => "SP_FLAK",
            UnitType::MineLayer => "MINELAYR",
            UnitType::Surveyor => "SURVEYOR",
            UnitType::Scanner => "SCANNER",
            UnitType::SupplyTruck => "SPLYTRCK",
            UnitType::GoldTruck => "GOLDTRCK",
            UnitType::Engineer => "ENGINEER",
            UnitType::Bulldozer => "BULLDOZR",
            UnitType::RepairUnit => "REPAIR",
            UnitType::FuelTruck => "FUELTRCK",
            UnitType::ArmouredPersonnelCarrier => "CLNTRANS",
            UnitType::Infiltrator => "COMMANDO",
            UnitType::Infantry => "INFANTRY",
            UnitType::Escort => "FASTBOAT",
            UnitType::Corvette => "CORVETTE",
            UnitType::Gunboat => "BATTLSHP",
            UnitType::Submarine => "SUBMARNE",
            UnitType::SeaTransport => "SEATRANS",
            UnitType::MissileCruiser => "MSSLBOAT",
            UnitType::SeaMineLayer => "SEAMNLYR",
            UnitType::CargoShip => "CARGOSHP",
            UnitType::Fighter => "FIGHTER",
            UnitType::Bomber => "BOMBER",
            UnitType::AirTransport => "AIRTRANS",
            UnitType::Awac => "AWAC",
            UnitType::Juggernaut => "JUGGRNT",
            UnitType::AlienTank => "ALNTANK",
            UnitType::AlienAssaultGun => "ALNASGUN",
            UnitType::AlienPlane => "ALNPLANE",
            // 0x54–0x5A: projectiles and trails (effects).
            UnitType::Rocket => "ROCKET",
            UnitType::Torpedo => "TORPEDO",
            UnitType::AlienMissile => "ALNMISSL",
            UnitType::AlienTankBall => "ALNTBALL",
            UnitType::AlienArtilleryBall => "ALNABALL",
            UnitType::RocketSmoke => "RKTSMOKE",
            UnitType::TorpedoBubble => "TRPBUBLE",
            // 0x5B–0x5C: harvester and the "dead WALDO".
            UnitType::Harvester => "HARVSTER",
            UnitType::DeadWaldo => "WALDO",
        }
    }
}
