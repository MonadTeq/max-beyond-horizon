//! The per-type threat profiles (`docs/ai/defense-conjuncture-strategy.md` §4,
//! §5).
//!
//! The table is static driver data: for every [`ThreatType`] it names the own
//! searchers and the search domain of the proactive probe, the own countermeasure
//! units of the defense task and the type's defense weight slot. It is a data
//! table, not behavior: the phase-3 projection builds the live
//! [`super::ReconProbe`] and [`super::DefenseCountermeasure`] records (with their
//! computed weights) from it.
//!
//! **The hard rule.** The Infiltration searchers are own `Infiltrator` and own
//! `Infantry` only: a stealthed infiltrator is invisible to ordinary scan, so a
//! radar (`Radar`), `Scanner` or `Awac` is never a legal infiltration probe (§4).

use max_core::enums::UnitType;

use super::ThreatType;

/// The search surface a proactive probe sweeps (§4 table).
///
/// The type's surface is the "even if nothing is visible" target family; the
/// concrete target class of one probe is a [`super::ReconDomain`] (anchor,
/// suspicion or frontier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDomain {
    /// The sea/coast and the enemy fleet.
    Sea,
    /// The sky — any unscouted cell (air crosses terrain) and the enemy air bases.
    Air,
    /// The land frontier and the enemy army.
    Land,
    /// The own perimeter ring (the hub's ring around the base).
    Perimeter,
}

/// One threat type's static profile: what to search with and where, and what to
/// counter it with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreatProfile {
    /// The threat type this profile describes.
    pub threat_type: ThreatType,
    /// The own searcher types of the proactive probe, primary first.
    pub searchers: &'static [UnitType],
    /// The search domain the probe sweeps (§4).
    pub search_domain: SearchDomain,
    /// The own countermeasure units of the defense task (§5).
    pub countermeasure: &'static [UnitType],
    /// The static defense weight floor of the type. The structure phase starts
    /// every type at `0`; the §5 projection adds the threat fold, the per-tick
    /// pressure and the counter-absence term to it.
    pub weight: i32,
}

/// The static per-type profile table, in [`ThreatType::ALL`] order.
pub const THREAT_PROFILES: [ThreatProfile; ThreatType::COUNT] = [
    ThreatProfile {
        threat_type: ThreatType::Naval,
        searchers: &[UnitType::Escort, UnitType::Awac, UnitType::Corvette],
        search_domain: SearchDomain::Sea,
        countermeasure: &[
            UnitType::GunTurret,
            UnitType::AntiAir,
            UnitType::MissileLauncher,
            UnitType::Escort,
            UnitType::Corvette,
            UnitType::Gunboat,
            UnitType::Submarine,
            UnitType::MissileCruiser,
        ],
        weight: 0,
    },
    ThreatProfile {
        threat_type: ThreatType::Air,
        searchers: &[UnitType::Awac, UnitType::Scanner],
        search_domain: SearchDomain::Air,
        countermeasure: &[
            UnitType::AntiAir,
            UnitType::MobileAntiAir,
            UnitType::Fighter,
        ],
        weight: 0,
    },
    ThreatProfile {
        threat_type: ThreatType::Ground,
        searchers: &[UnitType::Scout, UnitType::Scanner],
        search_domain: SearchDomain::Land,
        countermeasure: &[
            UnitType::GunTurret,
            UnitType::Artillery,
            UnitType::MissileLauncher,
            UnitType::Tank,
            UnitType::AssaultGun,
            UnitType::RocketLauncher,
        ],
        weight: 0,
    },
    ThreatProfile {
        threat_type: ThreatType::Infiltration,
        searchers: &[UnitType::Infiltrator, UnitType::Infantry],
        search_domain: SearchDomain::Perimeter,
        countermeasure: &[UnitType::Infiltrator, UnitType::Infantry],
        weight: 0,
    },
];
