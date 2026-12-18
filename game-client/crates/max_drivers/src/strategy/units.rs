//! The unit-class identity predicates of the strategic pressure inputs
//! (`docs/ai/strategies-oracle.md` §3.3–§3.6, `docs/ai/strategy-triggers.md` §3).
//!
//! Split from `rules.rs` under HR-2.2 (behaviour-neutral): the census and event
//! pressure rows match the A1 strategy identities — air-frame, armored, hull.

use max_core::enums::UnitType;

/// Whether the type is an air-frame type (the A1 §3.4 Air identity).
pub(crate) fn is_air(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Fighter | UnitType::Bomber | UnitType::Awac
    )
}

/// Whether the type is an armored ground type (the A1 §3.4 TankHorde identity).
pub(crate) fn is_armor(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Tank | UnitType::AssaultGun | UnitType::RocketLauncher | UnitType::MissileCrawler
    )
}

/// Whether the type is a hull (the A1 §3.4 Sea identity).
pub(crate) fn is_hull(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Escort
            | UnitType::Corvette
            | UnitType::Gunboat
            | UnitType::Submarine
            | UnitType::MissileCruiser
            | UnitType::SeaTransport
            | UnitType::CargoShip
    )
}
