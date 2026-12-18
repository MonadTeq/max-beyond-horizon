//! Unit tests of the conjuncture layer (phase 1: structures, tables and the
//! pure threat-type classification).
//!
//! They pin the declaration order (the tie-break order), the classification
//! roster, the static per-type profile table, the radar-blind infiltration probe
//! and the settings defaults. The fold, the projection and the alarm are not
//! implemented yet by design.

use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::{UnitType as U, UnitTypeClassify};

use super::*;

/// The threat declaration order is the tie-break order, and `index` is its slot.
#[test]
fn threat_types_keep_the_declaration_order() {
    assert_eq!(
        ThreatType::ALL,
        [
            ThreatType::Naval,
            ThreatType::Air,
            ThreatType::Ground,
            ThreatType::Infiltration,
        ]
    );
    assert_eq!(ThreatType::COUNT, ThreatType::ALL.len());

    for (index, threat_type) in ThreatType::ALL.into_iter().enumerate() {
        assert_eq!(threat_type.index(), index);
    }
}

/// The report names are stable.
#[test]
fn threat_type_names_are_stable() {
    let names: Vec<&str> = ThreatType::ALL.into_iter().map(ThreatType::name).collect();

    assert_eq!(names, vec!["Naval", "Air", "Ground", "Infiltration"]);
}

/// The empty threat posture is the zeroed fold with no alarm.
#[test]
fn threat_conjuncture_defaults_to_zero() {
    let state = ThreatConjuncture::default();

    assert_eq!(state.threat, [0; ThreatType::COUNT]);
    assert_eq!(state.suspicion, [0; ThreatType::COUNT]);
    assert_eq!(state.turn_delta, [0; ThreatType::COUNT]);
    assert_eq!(state.serial, 0);
    assert_eq!(state.last_decay_turn, 0);
    assert_eq!(state.alarm, None);
}

/// The stealth land pair is the Infiltration threat, ahead of the ground check.
#[test]
fn the_stealth_pair_classifies_as_infiltration() {
    assert_eq!(classify(U::Infiltrator), Some(ThreatType::Infiltration));
    assert_eq!(classify(U::Infantry), Some(ThreatType::Infiltration));
}

/// Enemy aircraft are the Air threat.
#[test]
fn the_air_roster_classifies_as_air() {
    for unit in [
        U::Fighter,
        U::Bomber,
        U::AirTransport,
        U::Awac,
        U::AlienPlane,
    ] {
        assert_eq!(classify(unit), Some(ThreatType::Air), "{unit:?}");
    }
}

/// Enemy ships are the Naval threat; the submarine stays Naval (stealth-sea).
#[test]
fn the_naval_roster_classifies_as_naval() {
    for unit in [
        U::Escort,
        U::Corvette,
        U::Gunboat,
        U::Submarine,
        U::SeaTransport,
        U::MissileCruiser,
        U::SeaMineLayer,
        U::CargoShip,
        U::Juggernaut,
    ] {
        assert_eq!(classify(unit), Some(ThreatType::Naval), "{unit:?}");
    }
}

/// The ground army, the amphibious pair and the turrets are Ground threats.
#[test]
fn the_ground_roster_classifies_as_ground() {
    for unit in [
        U::Scout,
        U::Tank,
        U::AssaultGun,
        U::RocketLauncher,
        U::MissileCrawler,
        U::MobileAntiAir,
        U::MineLayer,
        U::Surveyor,
        U::Scanner,
        U::SupplyTruck,
        U::Engineer,
        U::Bulldozer,
        U::RepairUnit,
        U::FuelTruck,
        U::ArmouredPersonnelCarrier,
        U::AlienTank,
        U::AlienAssaultGun,
        U::GunTurret,
        U::Artillery,
        U::AntiAir,
        U::MissileLauncher,
        U::LandMine,
    ] {
        assert_eq!(classify(unit), Some(ThreatType::Ground), "{unit:?}");
    }
}

/// The mines follow the §3 roster: LandMine is Ground, SeaMine is Naval.
#[test]
fn the_mines_classify_by_surface() {
    assert_eq!(classify(U::LandMine), Some(ThreatType::Ground));
    assert_eq!(classify(U::SeaMine), Some(ThreatType::Naval));
}

/// Economy buildings, effects, decorations and projectiles are not threats.
#[test]
fn non_threats_classify_as_none() {
    for unit in [
        U::GoldRefinery,
        U::PowerStation,
        U::Barracks,
        U::Radar,
        U::MaterialStorage,
        U::Shipyard,
        U::AirUnitsPlant,
        U::TrainingHall,
        U::Rocket,
        U::Torpedo,
        U::LandExplosion,
        U::LargeRubble,
        U::SmallTape,
        U::DeadWaldo,
    ] {
        assert_eq!(classify(unit), None, "{unit:?}");
    }
}

/// The mapping is total: every mobile unit, turret and mine has a class, and no
/// building, effect, decoration or projectile does.
#[test]
fn classification_covers_the_whole_type_table() {
    for &unit in UnitType::ALL {
        let mobile = unit.is_air() || unit.is_sea() || unit.is_ground() || unit.is_amphibious();
        let threat = matches!(
            unit,
            U::Infiltrator
                | U::Infantry
                | U::GunTurret
                | U::Artillery
                | U::AntiAir
                | U::MissileLauncher
                | U::LandMine
                | U::SeaMine
        );

        assert_eq!(
            classify(unit).is_some(),
            mobile || threat,
            "{unit:?}: a threat must be mobile, a turret or a mine"
        );
    }
}

/// A probe carries the searcher, the candidate class and its integer weight.
#[test]
fn a_recon_probe_carries_the_target_class() {
    let cell = Point::new(3, 4);
    let anchor = ReconProbe {
        threat_type: ThreatType::Naval,
        searcher: U::Escort,
        domain: ReconDomain::Anchor { cell },
        weight: 5,
    };
    let suspicion = ReconProbe {
        threat_type: ThreatType::Infiltration,
        searcher: U::Infiltrator,
        domain: ReconDomain::Suspicion { cell },
        weight: 2,
    };
    let frontier = ReconProbe {
        threat_type: ThreatType::Ground,
        searcher: U::Scout,
        domain: ReconDomain::Frontier,
        weight: 1,
    };

    assert_eq!(anchor.domain, ReconDomain::Anchor { cell });
    assert_eq!(suspicion.domain, ReconDomain::Suspicion { cell });
    assert_eq!(frontier.domain, ReconDomain::Frontier);
    assert_eq!(anchor.weight, 5);
}

/// A countermeasure carries its units and its integer weight.
#[test]
fn a_countermeasure_carries_units_and_weight() {
    let countermeasure = DefenseCountermeasure {
        threat_type: ThreatType::Air,
        units: &[U::AntiAir, U::MobileAntiAir, U::Fighter],
        weight: 7,
    };

    assert_eq!(countermeasure.threat_type, ThreatType::Air);
    assert_eq!(countermeasure.units.len(), 3);
    assert_eq!(countermeasure.weight, 7);
}

/// An alarm signal carries its level, trigger and firing types.
#[test]
fn an_alarm_signal_carries_the_triggering_types() {
    let signal = AlarmSignal {
        level: AlarmLevel::Evaluate,
        trigger: AlarmTrigger::MultiType,
        types: [Some(ThreatType::Naval), Some(ThreatType::Air), None, None],
        types_len: 2,
        turn: 12,
    };

    assert_eq!(signal.level, AlarmLevel::Evaluate);
    assert_eq!(signal.trigger, AlarmTrigger::MultiType);
    assert_eq!(signal.types_len, 2);
    assert_eq!(signal.turn, 12);

    let delta = AlarmTrigger::TurnDelta { delta: 13 };
    let accumulated = AlarmTrigger::Accumulated { total: 24 };

    assert_ne!(delta, accumulated);
}

/// The settings defaults are the §2.4 constants.
#[test]
fn settings_defaults_match_the_alarm_constants() {
    let settings = ConjunctureSettings::default();

    assert_eq!(settings.alarm_min_types, ALARM_MIN_TYPES);
    assert_eq!(settings.alarm_type_weight, ALARM_TYPE_WEIGHT);
    assert_eq!(settings.alarm_turn_delta, ALARM_TURN_DELTA);
    assert_eq!(settings.alarm_total, ALARM_TOTAL);
    assert_eq!(settings.alarm_force, ALARM_FORCE);
    assert_eq!(settings.alarm_cooldown_turns, ALARM_COOLDOWN_TURNS);
    assert_eq!(settings.defense_bias, CONJUNCTURE_DEFENSE_BIAS);
    assert_eq!(settings.alarm_min_types, 2);
    assert_eq!(settings.alarm_type_weight, 8);
    assert_eq!(settings.alarm_turn_delta, 12);
    assert_eq!(settings.alarm_total, 24);
    assert_eq!(settings.alarm_force, 40);
    assert_eq!(settings.alarm_cooldown_turns, 5);
    assert_eq!(settings.defense_bias, 2);
}

/// The profile table is indexed by the threat declaration order and is complete.
#[test]
fn the_profile_table_is_in_threat_order() {
    assert_eq!(THREAT_PROFILES.len(), ThreatType::COUNT);

    for (index, profile) in THREAT_PROFILES.iter().enumerate() {
        assert_eq!(profile.threat_type, ThreatType::ALL[index]);
        assert_eq!(profile.threat_type.index(), index);
        assert!(!profile.searchers.is_empty());
        assert!(!profile.countermeasure.is_empty());
        assert_eq!(profile.weight, 0);
    }
}

/// The Infiltration profile is infantry-only: radar does not see infiltrators.
#[test]
fn the_infiltration_profile_is_infantry_only() {
    let profile = &THREAT_PROFILES[ThreatType::Infiltration.index()];

    assert_eq!(profile.searchers, &[U::Infiltrator, U::Infantry]);
    assert_eq!(profile.search_domain, SearchDomain::Perimeter);
    assert_eq!(profile.countermeasure, &[U::Infiltrator, U::Infantry]);

    for radar in [U::Radar, U::Scanner, U::Awac] {
        assert!(
            !profile.searchers.contains(&radar),
            "{radar:?} must never be an infiltration searcher: radar does not see infiltrators"
        );
    }
}

/// Each type's probe surface and searcher roster match the §4 table.
#[test]
fn each_type_has_its_own_probe_surface_and_searchers() {
    let profile = |threat_type: ThreatType| &THREAT_PROFILES[threat_type.index()];

    assert_eq!(profile(ThreatType::Naval).search_domain, SearchDomain::Sea);
    assert_eq!(
        profile(ThreatType::Naval).searchers,
        &[U::Escort, U::Awac, U::Corvette]
    );
    assert_eq!(profile(ThreatType::Air).search_domain, SearchDomain::Air);
    assert_eq!(profile(ThreatType::Air).searchers, &[U::Awac, U::Scanner]);
    assert_eq!(
        profile(ThreatType::Ground).search_domain,
        SearchDomain::Land
    );
    assert_eq!(
        profile(ThreatType::Ground).searchers,
        &[U::Scout, U::Scanner]
    );
    assert_eq!(
        profile(ThreatType::Infiltration).search_domain,
        SearchDomain::Perimeter
    );
}

/// Each type's countermeasure roster matches the §5 table.
#[test]
fn each_type_has_its_countermeasure_roster() {
    let profile = |threat_type: ThreatType| &THREAT_PROFILES[threat_type.index()];

    assert_eq!(
        profile(ThreatType::Naval).countermeasure,
        &[
            U::GunTurret,
            U::AntiAir,
            U::MissileLauncher,
            U::Escort,
            U::Corvette,
            U::Gunboat,
            U::Submarine,
            U::MissileCruiser,
        ]
    );
    assert_eq!(
        profile(ThreatType::Air).countermeasure,
        &[U::AntiAir, U::MobileAntiAir, U::Fighter]
    );
    assert_eq!(
        profile(ThreatType::Ground).countermeasure,
        &[
            U::GunTurret,
            U::Artillery,
            U::MissileLauncher,
            U::Tank,
            U::AssaultGun,
            U::RocketLauncher,
        ]
    );
    assert_eq!(
        profile(ThreatType::Infiltration).countermeasure,
        &[U::Infiltrator, U::Infantry]
    );
}
