//! The §2.1 weight, upgrade, plant and defense tables of the ten strategies.
//!
//! Split from `profile` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// §2.1 tables of the ten strategies
// ---------------------------------------------------------------------------

pub(super) const NO_WEIGHTS: &[UnitWeight] = &[];
pub(super) const NO_UPGRADES: &[UpgradeOrder] = &[];
pub(super) const NO_PLANTS: &[UnitType] = &[];
pub(super) const NO_DEFENSE: &[UnitType] = &[];

pub(super) const DEFENSIVE_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::GunTurret,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::MissileLauncher,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::AntiAir,
        multiplier: 3,
    },
];

pub(super) const DEFENSIVE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileLauncher,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileLauncher,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Radar,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::GunTurret,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AntiAir,
        attribute: max_core::ATTRIB_ATTACK,
    },
];

pub(super) const MISSILES_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 5,
    },
];

pub(super) const MISSILES_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
];

pub(super) const AIR_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Fighter,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::Bomber,
        multiplier: 5,
    },
];

pub(super) const AIR_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Fighter,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Awac,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ARMOR,
    },
];

pub(super) const SEA_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Escort,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Corvette,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Submarine,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Gunboat,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 2,
    },
];

pub(super) const SEA_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Gunboat,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SCAN,
    },
];

pub(super) const SCOUT_HORDE_WEIGHTS: &[UnitWeight] = &[UnitWeight {
    unit_type: UnitType::Scout,
    multiplier: 10,
}];

pub(super) const SCOUT_HORDE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
];

pub(super) const TANK_HORDE_WEIGHTS: &[UnitWeight] = &[UnitWeight {
    unit_type: UnitType::Tank,
    multiplier: 10,
}];

pub(super) const TANK_HORDE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_RANGE,
    },
];

pub(super) const FAST_ATTACK_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::AssaultGun,
        multiplier: 3,
    },
    UnitWeight {
        unit_type: UnitType::Bomber,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MobileAntiAir,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Corvette,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::Escort,
        multiplier: 2,
    },
];

pub(super) const FAST_ATTACK_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::AssaultGun,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Scout,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::MobileAntiAir,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Bomber,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Escort,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Corvette,
        attribute: max_core::ATTRIB_SCAN,
    },
];

pub(super) const COMBINED_ARMS_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Tank,
        multiplier: 5,
    },
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 5,
    },
];

pub(super) const COMBINED_ARMS_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ARMOR,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_HITS,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_ROUNDS,
    },
    UpgradeOrder {
        unit_type: UnitType::Tank,
        attribute: max_core::ATTRIB_SPEED,
    },
];

pub(super) const ESPIONAGE_WEIGHTS: &[UnitWeight] = &[
    UnitWeight {
        unit_type: UnitType::Submarine,
        multiplier: 4,
    },
    UnitWeight {
        unit_type: UnitType::Infiltrator,
        multiplier: 4,
    },
    UnitWeight {
        unit_type: UnitType::MissileCrawler,
        multiplier: 2,
    },
    UnitWeight {
        unit_type: UnitType::MissileCruiser,
        multiplier: 2,
    },
];

pub(super) const ESPIONAGE_UPGRADES: &[UpgradeOrder] = &[
    UpgradeOrder {
        unit_type: UnitType::Infiltrator,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Infiltrator,
        attribute: max_core::ATTRIB_SPEED,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCrawler,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_ATTACK,
    },
    UpgradeOrder {
        unit_type: UnitType::Submarine,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Scanner,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::Awac,
        attribute: max_core::ATTRIB_SCAN,
    },
    UpgradeOrder {
        unit_type: UnitType::MissileCruiser,
        attribute: max_core::ATTRIB_RANGE,
    },
    UpgradeOrder {
        unit_type: UnitType::ArmouredPersonnelCarrier,
        attribute: max_core::ATTRIB_SPEED,
    },
];

pub(super) const DEFENSIVE_DEFENSE: &[UnitType] = &[
    UnitType::GunTurret,
    UnitType::MissileLauncher,
    UnitType::AntiAir,
];

pub(super) const LIGHT_PLANT: &[UnitType] = &[UnitType::LightVehiclePlant];
pub(super) const HEAVY_PLANT: &[UnitType] = &[UnitType::HeavyVehiclePlant];
pub(super) const AIR_PLANT: &[UnitType] = &[UnitType::AirUnitsPlant];
pub(super) const SEA_PLANT: &[UnitType] = &[UnitType::Shipyard];
pub(super) const TRAINING_PLANT: &[UnitType] = &[UnitType::TrainingHall];
pub(super) const FAST_ATTACK_PLANTS: &[UnitType] =
    &[UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant];
