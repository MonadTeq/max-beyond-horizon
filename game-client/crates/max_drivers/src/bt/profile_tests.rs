//! Unit tests of the strategy profiles (`scripted-ai-training.md` §2.1).
//!
//! These pin the **table** of the ten strategies — clan, multipliers, upgrade list,
//! plant, mine target, aggression — and the settings resolution that selects a profile
//! from the driver configuration. The tuned values of the cycle are data: a test that
//! only restated them would not catch a regression, so the tests below pin the
//! **invariants** (ten profiles, one per `AiStrategy`, unique names, default
//! CombinedArms) and the §2.1 exemplars the training document names.

use max_core::enums::{AiStrategy, TeamClan, UnitType};

use super::{StrategyProfile, UPGRADE_TARGET_BONUS};
use crate::bt::blackboard::ValueWeights;

/// The ten strategies of the oracle: one profile each, in `AiStrategy` order.
#[test]
fn every_strategy_has_exactly_one_profile() {
    let profiles: Vec<StrategyProfile> = StrategyProfile::all().collect();

    assert_eq!(profiles.len(), AiStrategy::COUNT);

    for (index, profile) in profiles.iter().enumerate() {
        assert_eq!(
            profile.strategy,
            AiStrategy::ALL[index],
            "profile order follows AI_STRATEGY_MAX"
        );
    }

    let mut names: Vec<&str> = profiles.iter().map(StrategyProfile::name).collect();
    names.sort_unstable();

    names.dedup();

    assert_eq!(names.len(), AiStrategy::COUNT, "strategy names are unique");

    let mut slugs: Vec<&str> = profiles.iter().map(StrategyProfile::slug).collect();
    slugs.sort_unstable();
    slugs.dedup();

    assert_eq!(slugs.len(), AiStrategy::COUNT, "settings slugs are unique");
}

/// The owner-decided default of the tree: CombinedArms, also for an absent setting.
#[test]
fn the_default_profile_is_combined_arms() {
    let default = StrategyProfile::default();

    assert_eq!(default.strategy, AiStrategy::CombinedArms);
    assert_eq!(
        StrategyProfile::from_settings("").strategy,
        AiStrategy::CombinedArms
    );
    assert_eq!(
        StrategyProfile::from_settings("{\"strategy\":\"unknown\"}").strategy,
        AiStrategy::CombinedArms,
        "an unknown strategy falls back to the default"
    );
    assert_eq!(
        StrategyProfile::from_settings("not json at all").strategy,
        AiStrategy::CombinedArms
    );
}

/// Every strategy is selectable by its settings token, in every accepted spelling.
#[test]
fn every_strategy_is_selectable_from_the_settings() {
    for strategy in AiStrategy::ALL.iter().copied() {
        let profile = StrategyProfile::for_strategy(strategy);

        for spelling in [
            profile.slug().to_string(),
            profile.slug().to_uppercase(),
            profile.name().to_string(),
            profile.name().to_lowercase(),
            profile.name().to_uppercase(),
        ] {
            let settings = format!("{{\"strategy\":\"{spelling}\"}}");
            let parsed = StrategyProfile::from_settings(&settings);

            assert_eq!(
                parsed.strategy, strategy,
                "the settings token {spelling:?} must select {strategy:?}"
            );
        }

        let settings = format!("{{\"other\":1,\"strategy\":\"{}\"}}", profile.slug());

        assert_eq!(
            StrategyProfile::from_settings(&settings).strategy,
            strategy,
            "the key is found among other settings"
        );
    }
}

/// §2.1: the clans of the strategies (the strategy pins one of the allowed clans).
#[test]
fn the_clans_follow_the_strategy_table() {
    let expected = [
        (AiStrategy::Random, TeamClan::Random),
        (AiStrategy::Defensive, TeamClan::SevenKnights),
        (AiStrategy::Missiles, TeamClan::AyersHand),
        (AiStrategy::Air, TeamClan::TheChosen),
        (AiStrategy::Sea, TeamClan::CrimsonPath),
        (AiStrategy::ScoutHorde, TeamClan::SacredEight),
        (AiStrategy::TankHorde, TeamClan::Musashi),
        (AiStrategy::FastAttack, TeamClan::SacredEight),
        (AiStrategy::CombinedArms, TeamClan::VonGriffin),
        (AiStrategy::Espionage, TeamClan::CrimsonPath),
    ];

    for (strategy, clan) in expected {
        assert_eq!(
            StrategyProfile::for_strategy(strategy).clan,
            clan,
            "clan of {strategy:?} (select_team_clan, strategy.rs:1183-1241)"
        );
    }
}

/// `analysis/glow-clan-landing.md` §2.1/§2.4: the clan → strategy table of the
/// oracle's `RANDOM` branch (`aiplayer.cpp:2249-2275`, `AiPlayer::BeginTurn`).
///
/// The training tree has no `RANDOM` roll: a slot without an explicit strategy
/// plays the profile its clan implies, and the profile keeps the **actual** clan
/// of the slot (the oracle's `SelectTeamClan` runs only for the builtin AI).
#[test]
fn the_clan_selects_the_profile_when_the_strategy_is_random() {
    let expected = [
        (TeamClan::TheChosen, AiStrategy::Air),
        (TeamClan::CrimsonPath, AiStrategy::Sea),
        (TeamClan::AyersHand, AiStrategy::Missiles),
        (TeamClan::SacredEight, AiStrategy::FastAttack),
        (TeamClan::SevenKnights, AiStrategy::Defensive),
        (TeamClan::VonGriffin, AiStrategy::CombinedArms),
        (TeamClan::Musashi, AiStrategy::CombinedArms),
        (TeamClan::AxisInc, AiStrategy::CombinedArms),
        (TeamClan::Random, AiStrategy::CombinedArms),
    ];

    for (clan, strategy) in expected {
        let profile = StrategyProfile::for_clan(clan);

        assert_eq!(
            profile.strategy, strategy,
            "the clan {clan:?} must play the oracle's strategy"
        );
        assert_eq!(
            profile.clan, clan,
            "a clan-derived profile keeps the actual clan of the slot"
        );
    }

    // The builtin table and the tree table are the same rule.
    assert_eq!(
        StrategyProfile::for_clan(TeamClan::TheChosen),
        StrategyProfile::for_strategy(AiStrategy::Air),
        "The Chosen is the Air clan of the builtin table"
    );

    // The air profile is what makes the slot build an air force: `AIRPLT` and
    // avionics weights, not the CombinedArms tanks.
    let air = StrategyProfile::for_clan(TeamClan::TheChosen);

    assert_eq!(air.plants, &[UnitType::AirUnitsPlant]);
    assert_eq!(air.production_weight(UnitType::Fighter), 10);
    assert_eq!(air.production_weight(UnitType::Bomber), 10);
    assert_eq!(air.production_weight(UnitType::Tank), 1);
}

/// §2.1: the multipliers the strategy names — and only those — are applied.
#[test]
fn the_multipliers_follow_the_strategy_table() {
    let defensive = StrategyProfile::for_strategy(AiStrategy::Defensive);

    assert_eq!(defensive.multiplier(UnitType::GunTurret), 3);
    assert_eq!(defensive.multiplier(UnitType::MissileLauncher), 3);
    assert_eq!(defensive.multiplier(UnitType::AntiAir), 3);
    assert_eq!(
        defensive.multiplier(UnitType::Tank),
        1,
        "defensive adds no tank weight"
    );

    let missiles = StrategyProfile::for_strategy(AiStrategy::Missiles);

    assert_eq!(missiles.multiplier(UnitType::MissileCrawler), 5);
    assert_eq!(missiles.multiplier(UnitType::MissileCruiser), 5);

    let air = StrategyProfile::for_strategy(AiStrategy::Air);

    assert_eq!(air.multiplier(UnitType::Fighter), 5);
    assert_eq!(air.multiplier(UnitType::Bomber), 5);

    let sea = StrategyProfile::for_strategy(AiStrategy::Sea);

    for unit_type in [
        UnitType::Escort,
        UnitType::Corvette,
        UnitType::Submarine,
        UnitType::Gunboat,
        UnitType::MissileCruiser,
    ] {
        assert_eq!(sea.multiplier(unit_type), 2, "sea doubles its navy");
    }

    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::ScoutHorde).multiplier(UnitType::Scout),
        10
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::TankHorde).multiplier(UnitType::Tank),
        10
    );

    let fast = StrategyProfile::for_strategy(AiStrategy::FastAttack);

    assert_eq!(fast.multiplier(UnitType::AssaultGun), 3);
    assert_eq!(fast.multiplier(UnitType::Bomber), 2);
    assert_eq!(fast.multiplier(UnitType::MobileAntiAir), 2);

    let combined = StrategyProfile::for_strategy(AiStrategy::CombinedArms);

    assert_eq!(combined.multiplier(UnitType::Tank), 5);
    assert_eq!(combined.multiplier(UnitType::MissileCrawler), 5);

    let espionage = StrategyProfile::for_strategy(AiStrategy::Espionage);

    assert_eq!(espionage.multiplier(UnitType::Submarine), 4);
    assert_eq!(espionage.multiplier(UnitType::Infiltrator), 4);

    let random = StrategyProfile::for_strategy(AiStrategy::Random);

    assert!(
        random.weights.is_empty(),
        "Random keeps the tables unmultiplied (§2.1)"
    );
}

/// A type the strategy plans to upgrade outweighs an equally weighted unlisted type.
#[test]
fn the_upgrade_list_doubles_the_production_weight() {
    let combined = StrategyProfile::for_strategy(AiStrategy::CombinedArms);

    assert!(combined.is_upgrade_target(UnitType::Tank));
    assert!(!combined.is_upgrade_target(UnitType::Scout));
    assert_eq!(
        combined.production_weight(UnitType::Tank),
        5 * UPGRADE_TARGET_BONUS
    );
    assert_eq!(combined.production_weight(UnitType::Scout), 1);
}

/// §2.1: the strategic upgrade orders are the oracle's list, type by type.
#[test]
fn the_upgrade_orders_follow_the_strategy_table() {
    let cases = [
        (AiStrategy::Defensive, UnitType::MissileLauncher),
        (AiStrategy::Missiles, UnitType::MissileCrawler),
        (AiStrategy::Air, UnitType::Fighter),
        (AiStrategy::Sea, UnitType::Gunboat),
        (AiStrategy::ScoutHorde, UnitType::Scout),
        (AiStrategy::TankHorde, UnitType::Tank),
        (AiStrategy::FastAttack, UnitType::AssaultGun),
        (AiStrategy::CombinedArms, UnitType::Tank),
        (AiStrategy::Espionage, UnitType::Infiltrator),
    ];

    for (strategy, unit_type) in cases {
        let profile = StrategyProfile::for_strategy(strategy);

        assert!(
            profile.upgrade_types().contains(&unit_type),
            "{strategy:?} must order an upgrade of {unit_type:?} (build_orders.rs:505-687)"
        );
        assert!(
            profile
                .upgrades
                .iter()
                .any(|order| order.unit_type == unit_type
                    && order.attribute < max_core::ATTRIB_COUNT),
            "the attribute of the order is an ATTRIB_* index"
        );
    }

    assert!(
        StrategyProfile::for_strategy(AiStrategy::Random)
            .upgrades
            .is_empty(),
        "Random has no strategic upgrade list"
    );
}

/// §2.1: the plant of the strategy — and the mine target of the expansion.
#[test]
fn the_plants_and_mine_targets_follow_the_strategy_table() {
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Air).plants,
        &[UnitType::AirUnitsPlant]
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Sea).plants,
        &[UnitType::Shipyard]
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::TankHorde).plants,
        &[UnitType::HeavyVehiclePlant]
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Espionage).plants,
        &[UnitType::TrainingHall]
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::FastAttack).plants,
        &[UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant],
        "FastAttack expands both vehicle plants (§2.1)"
    );
    assert!(StrategyProfile::for_strategy(AiStrategy::Random)
        .plants
        .is_empty());

    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Defensive).mines,
        3
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::ScoutHorde).mines,
        1
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::CombinedArms).mines,
        2
    );
}

/// The strategy's own factory is profile data for the starting-plant stand-in
/// (`docs/ai/build-strategy-oracle.md` §2 B3): `AIRPLT` for Air, `SHIPYARD` for Sea,
/// the missile/tank `LANDPLT` for Missiles/TankHorde, `TRAINHAL` for Espionage. The
/// live first factory is the shared `LIGHTPLT` → `LANDPLT` bootstrap (§4 G1).
#[test]
fn the_main_plant_is_the_strategys_own_factory() {
    let expected = [
        (AiStrategy::Air, UnitType::AirUnitsPlant),
        (AiStrategy::Sea, UnitType::Shipyard),
        (AiStrategy::Missiles, UnitType::HeavyVehiclePlant),
        (AiStrategy::TankHorde, UnitType::HeavyVehiclePlant),
        (AiStrategy::Espionage, UnitType::TrainingHall),
        (AiStrategy::CombinedArms, UnitType::LightVehiclePlant),
        (AiStrategy::Defensive, UnitType::LightVehiclePlant),
        (AiStrategy::ScoutHorde, UnitType::LightVehiclePlant),
        (AiStrategy::FastAttack, UnitType::LightVehiclePlant),
        (AiStrategy::Random, UnitType::LightVehiclePlant),
    ];

    for (strategy, plant) in expected {
        let profile = StrategyProfile::for_strategy(strategy);

        assert_eq!(
            profile.main_plant, plant,
            "{strategy:?} must field {plant:?} as its own factory"
        );
        assert!(
            max_core::is_factory(profile.main_plant),
            "{strategy:?} must start a producer, not {:?}",
            profile.main_plant
        );
    }

    // The profile data still records the strategy's own factory even though the live
    // tree now raises the shared `LIGHTPLT` → `LANDPLT` bootstrap for every profile
    // (§4 G1). CombinedArms expands into `LANDPLT`; Air's expansion entry is `AIRPLT`.
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::CombinedArms).plants,
        &[UnitType::HeavyVehiclePlant],
        "CombinedArms expands into LANDPLT after the light-plant bootstrap"
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Air).main_plant,
        UnitType::AirUnitsPlant
    );
    assert_eq!(
        StrategyProfile::for_strategy(AiStrategy::Air).plants,
        &[UnitType::AirUnitsPlant]
    );
}

/// §2.1: the aggression numbers of the strategy, as the tree consumes them.
#[test]
fn the_aggression_follows_the_strategy_table() {
    let defensive = StrategyProfile::for_strategy(AiStrategy::Defensive);

    assert_eq!(
        defensive.aggression.threat_radius, 6,
        "defensive sees threats further"
    );
    assert_eq!(
        defensive.aggression.army_target, 5,
        "defensive wants a larger army"
    );
    assert!(!defensive.defense.is_empty(), "defensive raises turrets");

    let scout_horde = StrategyProfile::for_strategy(AiStrategy::ScoutHorde);

    assert_eq!(
        scout_horde.aggression.army_target, 6,
        "the horde keeps the light plant on scouts (cycle-2 fix 1)"
    );
    assert_eq!(scout_horde.aggression.engagement_range, 6);
    assert!(scout_horde.defense.is_empty());

    let tank_horde = StrategyProfile::for_strategy(AiStrategy::TankHorde);

    assert_eq!(tank_horde.aggression.army_target, 4);

    for profile in StrategyProfile::all() {
        assert!(profile.aggression.threat_radius > 0);
        assert!(profile.aggression.engagement_range > 0);
        assert!(profile.aggression.army_target > 0);
        assert!(profile.mines > 0);
    }
}

/// The cycle-2 "before" snapshot of the iteration report is the pre-fix threshold cut.
#[test]
fn the_initial_cut_is_the_pre_fix_threshold() {
    let fixed = [
        (AiStrategy::ScoutHorde, 2, 6),
        (AiStrategy::Espionage, 2, 5),
        (AiStrategy::Air, 3, 6),
    ];

    for (strategy, before, after) in fixed {
        assert_eq!(
            StrategyProfile::cycle2_initial(strategy)
                .aggression
                .army_target,
            before,
            "the before cut of {strategy:?} is the measured first value"
        );
        assert_eq!(
            StrategyProfile::for_strategy(strategy)
                .aggression
                .army_target,
            after,
            "the tuned profile of {strategy:?} carries the cycle-2 fix"
        );
    }

    for strategy in AiStrategy::ALL.iter().copied() {
        let initial = StrategyProfile::cycle2_initial(strategy);
        let tuned = StrategyProfile::for_strategy(strategy);

        assert_eq!(initial.clan, tuned.clan, "a fix never changes the clan");
        assert_eq!(
            initial.plants, tuned.plants,
            "a fix never changes the plant"
        );
        assert_eq!(
            initial.weights, tuned.weights,
            "the cycle-2 fixes are thresholds, not multipliers"
        );
        assert!(
            !initial.scout_screen,
            "the before cut never kept the scouts on reconnaissance"
        );
    }

    assert!(
        StrategyProfile::for_strategy(AiStrategy::ScoutHorde).scout_screen,
        "the horde's fix turns the scout screen on (§1.3)"
    );

    let screening: Vec<AiStrategy> = StrategyProfile::all()
        .filter(|profile| profile.scout_screen)
        .map(|profile| profile.strategy)
        .collect();

    assert_eq!(
        screening,
        vec![AiStrategy::ScoutHorde],
        "only the scout horde keeps its scouts on reconnaissance"
    );
}

/// Cycle 3: the combat data of the tree — the approach branch, the oracle's demand and
/// the surface-aware exit picker — is the tuned value; the cycle-3 before-cut reverts it.
#[test]
fn the_cycle3_combat_data_is_the_tuned_cut() {
    for strategy in AiStrategy::ALL.iter().copied() {
        let tuned = StrategyProfile::for_strategy(strategy);

        assert!(
            tuned.aggression.advance,
            "{strategy:?} marches to an enemy it cannot shoot (cycle-3 fix 1)"
        );
        assert_eq!(
            tuned.aggression.demand_quarters, 5,
            "{strategy:?} runs the oracle's 5/4 engagement demand (cycle-3 fix 3 rejected \
             the ×2 cut)"
        );
        assert!(
            tuned.surface_exit,
            "{strategy:?} releases a unit onto its own surface (cycle-3 fix 2)"
        );

        let initial = StrategyProfile::cycle3_initial(strategy);

        assert!(
            !initial.aggression.advance && !initial.surface_exit,
            "the cycle-3 before-cut is the cycle-2 tree"
        );
        assert_eq!(
            initial.aggression.threat_radius,
            tuned.aggression.threat_radius
        );
        assert_eq!(
            initial.aggression.engagement_range,
            tuned.aggression.engagement_range
        );
    }
}

// ---------------------------------------------------------------------------
// Defense reserve (B5 of `build-strategy-oracle.md` §1)
// ---------------------------------------------------------------------------

/// The reserve weight of one type of the strategy (summed over the managers that
/// list it).
fn reserve_weight(profile: &StrategyProfile, unit_type: UnitType) -> i32 {
    profile.reserve_weight(unit_type)
}

/// `taskdefensereserve.cpp:184-264`: the `Missiles` profile keeps the missile line in
/// its reserve — the `MissileCrawler` ×10, the `RocketLauncher` ×5 and the stationary
/// `MissileLauncher` ×1 in both the land and the sea advanced pool — and it is the one
/// strategy the oracle drops the `AssaultGun` ×4 for.
#[test]
fn the_missiles_reserve_is_the_missile_line() {
    let profile = StrategyProfile::for_strategy(AiStrategy::Missiles);

    assert_eq!(reserve_weight(&profile, UnitType::MissileCrawler), 10);
    assert_eq!(reserve_weight(&profile, UnitType::RocketLauncher), 5);
    assert_eq!(reserve_weight(&profile, UnitType::MissileLauncher), 2);
    assert_eq!(reserve_weight(&profile, UnitType::AssaultGun), 0);
    assert_eq!(reserve_weight(&profile, UnitType::Tank), 12);
}

/// The strategy exclusions of the oracle ctor, strategy by strategy.
#[test]
fn the_reserve_composition_follows_the_strategy_table() {
    let weight = |strategy: AiStrategy, unit_type: UnitType| {
        StrategyProfile::for_strategy(strategy).reserve_weight(unit_type)
    };

    // Air: no tank, no mobile anti-air, no submarine/gunboat, no escort.
    assert_eq!(weight(AiStrategy::Air, UnitType::Tank), 0);
    assert_eq!(weight(AiStrategy::Air, UnitType::MobileAntiAir), 0);
    assert_eq!(weight(AiStrategy::Air, UnitType::Submarine), 0);
    assert_eq!(weight(AiStrategy::Air, UnitType::Gunboat), 0);
    assert_eq!(weight(AiStrategy::Air, UnitType::Escort), 0);
    assert_eq!(weight(AiStrategy::Air, UnitType::Bomber), 12);

    // FastAttack: no tank, no launcher line, no fighter, no submarine/gunboat.
    assert_eq!(weight(AiStrategy::FastAttack, UnitType::Tank), 0);
    assert_eq!(weight(AiStrategy::FastAttack, UnitType::RocketLauncher), 0);
    assert_eq!(weight(AiStrategy::FastAttack, UnitType::Fighter), 0);
    assert_eq!(weight(AiStrategy::FastAttack, UnitType::Submarine), 0);
    assert_eq!(weight(AiStrategy::FastAttack, UnitType::AssaultGun), 4);

    // ScoutHorde: the FastAttack exclusions minus the fighter rule; the bomber guards
    // both the land and the sea pool (`:201-203`, `:244-246`).
    assert_eq!(weight(AiStrategy::ScoutHorde, UnitType::Tank), 0);
    assert_eq!(weight(AiStrategy::ScoutHorde, UnitType::Fighter), 12);
    assert_eq!(weight(AiStrategy::ScoutHorde, UnitType::Bomber), 12);

    // TankHorde: no bomber at all, no submarine, the gunboat stays.
    assert_eq!(weight(AiStrategy::TankHorde, UnitType::Bomber), 0);
    assert_eq!(weight(AiStrategy::TankHorde, UnitType::Submarine), 0);
    assert_eq!(weight(AiStrategy::TankHorde, UnitType::Gunboat), 6);

    // Sea: the only bomber is the basic land one, and the sea anti-air pool has no
    // fighter.
    assert_eq!(weight(AiStrategy::Sea, UnitType::Bomber), 6);
    assert_eq!(weight(AiStrategy::Sea, UnitType::Fighter), 12);
    assert_eq!(weight(AiStrategy::Sea, UnitType::Escort), 6);

    // Espionage: the infiltrator ×4 joins the basic land pool.
    assert_eq!(weight(AiStrategy::Espionage, UnitType::Infiltrator), 4);

    // CombinedArms: the oracle's default, no exclusions at all.
    assert_eq!(weight(AiStrategy::CombinedArms, UnitType::Tank), 12);
    assert_eq!(weight(AiStrategy::CombinedArms, UnitType::AssaultGun), 4);
    assert_eq!(weight(AiStrategy::CombinedArms, UnitType::Fighter), 24);
    assert_eq!(weight(AiStrategy::CombinedArms, UnitType::Bomber), 12);
}

/// `Random` is the "not yet chosen" state (`aiplayer.cpp:2249-2275`): the reserve is
/// resolved from the clan before the first turn, so the profile carries no table.
#[test]
fn the_random_profile_has_no_reserve() {
    assert!(StrategyProfile::for_strategy(AiStrategy::Random)
        .reserve()
        .is_empty());
}

/// Only the buildable types reach the table — `WeightTable::Add`'s
/// `Builder_IsBuildable` test drops the alien types of the oracle ctor.
#[test]
fn the_reserve_has_no_unbuildable_types() {
    for profile in StrategyProfile::all() {
        for rule in profile.reserve() {
            assert!(
                max_core::production::builder_type(rule.unit_type).is_some(),
                "{:?} lists {:?}, which the build menu cannot build",
                profile.strategy,
                rule.unit_type
            );
            assert!(rule.weight > 0);
        }
    }
}

/// `TaskDefenseReserve::GoalPercent` (`taskdefensereserve.hpp:30`) — the quota share is
/// the oracle's 50 for every strategy, so a bigger threat sizes a bigger reserve.
#[test]
fn the_reserve_goal_is_the_oracle_percent() {
    for profile in StrategyProfile::all() {
        assert_eq!(profile.reserve_goal_percent(), 50);
    }

    let quota = |threat: i32| threat * 50 / 100;

    assert!(quota(300) > quota(100), "the quota grows with the threat");
    assert_eq!(quota(100), 50);
}

/// `playact-adoption.md` §5 / `ai-memory-architecture.md` §3.2: every profile carries
/// the static value weights, and the default block is the former scoring constants.
#[test]
fn every_profile_carries_the_default_value_weights() {
    for profile in StrategyProfile::all() {
        assert_eq!(
            profile.value,
            ValueWeights::DEFAULT,
            "{:?} must carry the default value weights",
            profile.strategy
        );
    }
}
