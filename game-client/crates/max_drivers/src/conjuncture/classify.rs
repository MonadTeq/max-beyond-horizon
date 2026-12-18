//! Threat-type classification (`docs/ai/defense-conjuncture-strategy.md` §3).
//!
//! The unit's **domain** decides, not what it shoots: an enemy `AntiAir` is a
//! ground-placed turret, so it is a Ground threat even though it counters my air.
//! `Infiltrator`/`Infantry` are special-cased before the environment checks
//! because radar does not see them — the infiltrator channel is scanned only by
//! own infantry and own infiltrators (§4).
//!
//! The mapping is total over the mobile units, the turrets and the two mines;
//! economy buildings, effects, decorations and projectiles return `None` (they
//! are attack or recon *targets*, never a defense *threat*).

use max_core::enums::UnitType;

use super::ThreatType;

/// Maps an enemy unit type to its threat type; `None` for a non-threat.
///
/// The function is pure and integer-only: the same type always yields the same
/// class, so the declaration order of [`ThreatType`] is the only tie-break the
/// layer needs (§9).
pub fn classify(unit_type: UnitType) -> Option<ThreatType> {
    use max_core::UnitTypeClassify;
    use UnitType as U;

    match unit_type {
        // The stealth land pair is special-cased before Ground: radar does not see
        // it, only own infantry/infiltrators do.
        U::Infiltrator | U::Infantry => Some(ThreatType::Infiltration),
        _ if unit_type.is_air() => Some(ThreatType::Air),
        _ if unit_type.is_sea() => Some(ThreatType::Naval),
        _ if unit_type.is_ground() || unit_type.is_amphibious() => Some(ThreatType::Ground),
        // Stationary shooters (turrets) are ground threats; every other building is
        // an attack target, not a defense threat.
        U::GunTurret | U::Artillery | U::AntiAir | U::MissileLauncher => Some(ThreatType::Ground),
        // Mines are hazards, not mobile units, and the event fold reaches them
        // through `MinefieldSpotted`; the §3 roster still maps them to a threat type.
        U::LandMine => Some(ThreatType::Ground),
        U::SeaMine => Some(ThreatType::Naval),
        _ => None,
    }
}
