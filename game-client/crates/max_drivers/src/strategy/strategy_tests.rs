//! Unit tests of the strategic layer's pure pieces: settings parsing, the weighted roll,
//! the log formats and the enum conversions.
//!
//! The scenario tests (utility scores over a mock `PlayerView`, the cadence, the
//! hysteresis, the event queue, the R3 override and the determinism/CRC gates) live in
//! the integration category `tests/ai/` (`PR-A-007`–`PR-A-016`,
//! `docs/qa/property-registry.md` §5.1).

use max_core::enums::{AiStrategy, Opponent, VictoryType};
use max_core::observer::AiVisibleEventKind;

use super::*;
use crate::bt::blackboard::ValueWeights;
use crate::goal::{Goal, GoalProfile, NeedWeights};
use crate::rng::DriverRng;

/// Every strategy converts to the engine enum and back without loss (`D2`).
#[test]
fn the_strategy_enum_round_trips_through_ai_strategy() {
    for strategy in Strategy::ALL {
        let engine: AiStrategy = strategy.into();

        assert_eq!(Strategy::from(engine), strategy);
    }

    assert_eq!(Strategy::ALL.len(), AiStrategy::COUNT);
    assert_eq!(
        Strategy::COUNT,
        usize::from(max_core::enums::AI_STRATEGY_MAX)
    );
}

/// The scores are the oracle's `u16` table: the total and the positive iterator.
#[test]
fn strategy_scores_total_and_positive_follow_the_declaration_order() {
    let mut scores = StrategyScores::ZERO;

    scores.set(Strategy::Air, 3);
    scores.set(Strategy::Espionage, 2);

    assert_eq!(scores.total(), 5);
    assert_eq!(
        scores.positive().collect::<Vec<_>>(),
        vec![Strategy::Air, Strategy::Espionage]
    );
    assert_eq!(scores.score(Strategy::Sea), 0);
}

/// The weighted roll consumes the driver RNG and stays inside the positive set.
#[test]
fn the_weighted_roll_only_returns_positive_scores_and_is_replayable() {
    let mut scores = StrategyScores::ZERO;

    scores.set(Strategy::Missiles, 1);
    scores.set(Strategy::TankHorde, 3);

    let mut first = DriverRng::from_seed(0x1234_5678);
    let mut second = DriverRng::from_seed(0x1234_5678);
    let mut seen = std::collections::BTreeSet::new();

    for _ in 0..64 {
        let rolled = roll_strategy(&mut first, &scores);

        assert!(matches!(rolled, Strategy::Missiles | Strategy::TankHorde));
        assert_eq!(Some(rolled), Some(roll_strategy(&mut second, &scores)));

        seen.insert(rolled);
    }

    assert_eq!(seen.len(), 2, "both positive scores are reachable");
    assert_eq!(first.draws(), 64);
}

/// A zero table is the oracle's unresolved `Random`.
#[test]
fn a_zero_table_rolls_random_and_selects_random() {
    let mut rng = DriverRng::from_seed(1);
    let scores = StrategyScores::ZERO;

    assert_eq!(roll_strategy(&mut rng, &scores), Strategy::Random);
    assert_eq!(select_strategy(&scores), Strategy::Random);
    assert_eq!(rng.draws(), 0, "no draw is consumed for an empty table");
}

/// The selection is the maximum; ties keep the declaration order.
#[test]
fn select_strategy_breaks_ties_by_declaration_order() {
    let mut scores = StrategyScores::ZERO;

    scores.set(Strategy::Air, 4);
    scores.set(Strategy::Missiles, 4);

    assert_eq!(select_strategy(&scores), Strategy::Missiles);
}

/// The settings parser: `"strategy":"auto"` enables the layer with the owner defaults
/// and the difficulty in the oracle's `opponent` slot.
#[test]
fn the_auto_token_enables_the_owner_defaults() {
    let settings = StrategySettings::from_settings("{\"strategy\":\"auto\",\"opponent\":4}");

    assert!(settings.enabled);
    assert_eq!(settings.opponent, max_core::enums::Opponent::Master);
    assert_eq!(settings.n, 10);
    assert_eq!(settings.min_score_margin, 2);
    assert_eq!(settings.min_stable_turns, 10);
    assert!(!settings.allow_roll);
    assert_eq!((settings.window_min, settings.window_max), (10, 40));
    // The map-aware tuners carry the `map-aware-strategy.md` §3.2 defaults.
    assert_eq!(settings.water_min_per_mille, WATER_MIN_PER_MILLE);
    assert_eq!(settings.sea_water_bonus_divisor, SEA_WATER_BONUS_DIVISOR);
    assert_eq!(settings.sea_water_bonus_cap, SEA_WATER_BONUS_CAP);
    assert_eq!(settings.air_mean_small_cells, AIR_MEAN_SMALL_CELLS);
    assert_eq!(settings.air_many_continents, AIR_MANY_CONTINENTS);
    assert_eq!(settings.huge_land_cells, HUGE_LAND_CELLS);

    // An absent difficulty is the game default (Average), not a zeroed score gate.
    let default = StrategySettings::from_settings("{\"strategy\":\"auto\"}");
    assert_eq!(default.opponent, max_core::enums::Opponent::Average);
}

/// The slot settings the host passes to a `bt-tree` driver: the layer is on and the
/// match difficulty is carried verbatim.
#[test]
fn the_slot_settings_carry_the_match_difficulty() {
    assert_eq!(
        StrategySettings::slot_settings(max_core::enums::Opponent::God),
        "{\"strategy\":\"auto\",\"opponent\":5}"
    );

    let parsed = StrategySettings::from_settings(&StrategySettings::slot_settings(
        max_core::enums::Opponent::Clueless,
    ));

    assert!(parsed.enabled);
    assert_eq!(parsed.opponent, max_core::enums::Opponent::Clueless);
}

/// A plain strategy token keeps the layer off; it does not become the starting
/// strategy (the difficulty analysis owns the start).
#[test]
fn an_explicit_strategy_keeps_the_layer_off() {
    let settings = StrategySettings::from_settings("{\"strategy\":\"air\"}");

    assert!(!settings.enabled);
    assert_eq!(settings.opponent, max_core::enums::Opponent::Average);
}

/// The strategic block tunes the cadence and the hysteresis without a token.
#[test]
fn the_strategic_block_overrides_the_numbers() {
    let settings = StrategySettings::from_settings(
        "{\"strategic\":{\"enabled\":true,\"n\":5,\"min_score_margin\":1,\
         \"min_stable_turns\":3,\"allow_roll\":true}}",
    );

    assert!(settings.enabled);
    assert_eq!(settings.n, 5);
    assert_eq!(settings.min_score_margin, 1);
    assert_eq!(settings.min_stable_turns, 3);
    assert!(settings.allow_roll);
}

/// The conjuncture alarm keys are additive; absent keys keep the §7 defaults, a
/// negative threshold keeps the default and a zero threshold stays zero.
#[test]
fn the_conjuncture_alarm_settings_override_parses_additively() {
    let settings = StrategySettings::from_settings(
        "{\"strategy\":\"auto\",\"alarm_min_types\":3,\"alarm_type_weight\":6,\
         \"alarm_turn_delta\":9,\"alarm_total\":18,\"alarm_force\":30,\
         \"alarm_cooldown_turns\":4,\"defense_bias\":5}",
    );

    assert_eq!(settings.conjuncture.alarm_min_types, 3);
    assert_eq!(settings.conjuncture.alarm_type_weight, 6);
    assert_eq!(settings.conjuncture.alarm_turn_delta, 9);
    assert_eq!(settings.conjuncture.alarm_total, 18);
    assert_eq!(settings.conjuncture.alarm_force, 30);
    assert_eq!(settings.conjuncture.alarm_cooldown_turns, 4);
    assert_eq!(settings.conjuncture.defense_bias, 5);

    let partial = StrategySettings::from_settings(
        "{\"alarm_force\":-1,\"alarm_cooldown_turns\":0,\"defense_bias\":-3}",
    );
    let defaults = crate::conjuncture::ConjunctureSettings::default();

    assert_eq!(
        partial.conjuncture.alarm_force, defaults.alarm_force,
        "a negative threshold keeps the default"
    );
    assert_eq!(
        partial.conjuncture.alarm_cooldown_turns, 0,
        "a zero cooldown is a valid tunable"
    );
    assert_eq!(
        partial.conjuncture.defense_bias, defaults.defense_bias,
        "a negative bias keeps the default"
    );
    assert_eq!(partial.conjuncture.alarm_total, defaults.alarm_total);
}

/// Malformed or empty settings are the disabled default.
#[test]
fn malformed_settings_are_the_disabled_default() {
    let settings = StrategySettings::from_settings("not json at all");
    let default = StrategySettings::disabled();

    assert!(!settings.enabled);
    assert_eq!(settings.n, default.n);
    assert_eq!(settings.min_score_margin, default.min_score_margin);
    assert_eq!(settings.min_stable_turns, default.min_stable_turns);
    assert_eq!(settings.allow_roll, default.allow_roll);
    assert_eq!(
        (settings.window_min, settings.window_max),
        (default.window_min, default.window_max)
    );
}

/// `playact-adoption.md` §5: the value weights are parsed from the additive keys, the
/// absent keys keep their defaults, and a tuned block is a slot override.
#[test]
fn the_value_weights_override_parses_additively() {
    let settings = StrategySettings::from_settings(
        "{\"strategy\":\"auto\",\"value_threat\":-5,\"value_resource\":2,\
         \"value_proximity\":-7,\"value_front\":1,\"value_connectivity\":9,\
         \"value_flat\":-12,\"target_priority\":4,\"target_worth\":3,\
         \"target_distance\":-6,\"target_damage\":-1}",
    );

    assert!(settings.value_overridden);
    assert_eq!(
        settings.value,
        ValueWeights {
            threat: -5,
            resource: 2,
            proximity: -7,
            front: 1,
            connectivity: 9,
            flat: -12,
            target_priority: 4,
            target_worth: 3,
            target_distance: -6,
            target_damage: -1,
        }
    );
    assert_eq!(settings.value_override(), Some(settings.value));

    let partial = StrategySettings::from_settings("{\"value_threat\":-5}");
    let mut expected = ValueWeights::DEFAULT;
    expected.threat = -5;

    assert!(partial.value_overridden);
    assert_eq!(partial.value, expected);
    assert_eq!(partial.value.proximity, ValueWeights::DEFAULT.proximity);

    let plain = StrategySettings::from_settings("{\"strategy\":\"auto\"}");

    assert!(!plain.value_overridden);
    assert_eq!(plain.value_override(), None);
}

/// The directive carries a value override into the profile; without one the strategy's
/// own default block reaches the tree.
#[test]
fn the_directive_carries_the_value_override() {
    let settings = StrategySettings::from_settings("{\"value_threat\":-5}");
    let tuned = Directive::for_strategy_with_settings(Strategy::Air, &settings);

    assert_eq!(tuned.profile.value.threat, -5);
    assert_eq!(tuned.profile.value.resource, ValueWeights::DEFAULT.resource);

    let default = Directive::for_strategy(Strategy::Air);

    assert_eq!(default.profile.value, ValueWeights::DEFAULT);
}

/// The canonical HUD lines (owner decision 2026-12-06, `strategic-layer-risks.md` §4).
#[test]
fn the_hud_lines_use_the_canonical_format() {
    assert_eq!(
        switch_line(Strategy::Defensive, Strategy::TankHorde, 4, 3, 12),
        "Strategy changed: Defensive -> TankHorde (score 4.0 vs 3.0, age 12)"
    );
    assert_eq!(
        override_line(),
        "Strategy override: S1 divergence, forcing re-evaluation"
    );
}

/// One large continent: Missiles, Defensive, ScoutHorde, Air, FastAttack and CombinedArms
/// get a non-zero raw score, so the goal bias is checked against a real table.
fn one_large_continent() -> Geography {
    Geography {
        continents: vec![ContinentShape {
            size: 200,
            bounds: (0, 0, 14, 14),
            isolated: false,
        }],
        water_per_mille: 0,
        average_continent_size: 200,
        max_continent_size: 200,
    }
}

/// The goal bias is strictly additive on the geography table: a zero profile is the
/// identity, a real profile adds its per-strategy bias.
#[test]
fn the_goal_bias_is_additive_on_the_geography_table() {
    let geography = one_large_continent();
    let settings = StrategySettings {
        opponent: Opponent::Average,
        ..StrategySettings::default()
    };
    let base = score_geography(&geography, &settings);
    let zero = GoalProfile {
        goal: Goal::from_parts(VictoryType::Duration, 50),
        base: NeedWeights::default(),
        strategy_bias: [0; Strategy::COUNT],
    };

    assert_eq!(
        score_geography_with_profile(&geography, &settings, &zero),
        base,
        "a zero goal profile keeps the scoring table"
    );

    let profile = GoalProfile::for_goal(
        Goal::from_parts(VictoryType::Duration, 50),
        Opponent::Average,
    );
    let biased = score_geography_with_profile(&geography, &settings, &profile);

    for strategy in Strategy::ALL {
        let expected = i32::from(base.score(strategy))
            .saturating_add(profile.strategy_bias[strategy.index()])
            .max(0);

        assert_eq!(
            i32::from(biased.score(strategy)),
            expected,
            "the goal bias of {strategy} is additive"
        );
    }
}

/// The applied bias is clamped to the pressure cap even if the profile carries a larger
/// value: one term cannot flip the table on its own (`ai-goal-weight-architecture.md` §3).
#[test]
fn the_goal_bias_is_clamped_to_the_pressure_cap() {
    let geography = one_large_continent();
    let settings = StrategySettings {
        opponent: Opponent::Average,
        ..StrategySettings::default()
    };
    let base = score_geography(&geography, &settings);
    let mut profile = GoalProfile {
        goal: Goal::from_parts(VictoryType::Duration, 50),
        base: NeedWeights::default(),
        strategy_bias: [0; Strategy::COUNT],
    };

    profile.strategy_bias[Strategy::Air.index()] = 100;

    let positive = score_geography_with_profile(&geography, &settings, &profile);

    assert_eq!(
        i32::from(positive.score(Strategy::Air)),
        i32::from(base.score(Strategy::Air)) + PRESSURE_CAP
    );

    profile.strategy_bias[Strategy::Air.index()] = -100;

    let negative = score_geography_with_profile(&geography, &settings, &profile);

    assert_eq!(
        i32::from(negative.score(Strategy::Air)),
        (i32::from(base.score(Strategy::Air)) - PRESSURE_CAP).max(0)
    );
}

/// The significance table is the §4.3 subset, not the whole vocabulary.
#[test]
fn the_significance_table_matches_the_design() {
    for kind in [
        AiVisibleEventKind::EnemySpotted,
        AiVisibleEventKind::EnemyLost,
        AiVisibleEventKind::UnitDestroyed,
        AiVisibleEventKind::Production,
        AiVisibleEventKind::Research,
        AiVisibleEventKind::Sabotage,
        AiVisibleEventKind::MinefieldSpotted,
        AiVisibleEventKind::ResourceOpenAggregate,
    ] {
        assert!(is_significant(kind), "{kind:?} must trigger an evaluation");
    }

    for kind in [
        AiVisibleEventKind::Phase,
        AiVisibleEventKind::UnitAttacked,
        AiVisibleEventKind::Industry,
        AiVisibleEventKind::Chat,
        AiVisibleEventKind::OrderRejected,
        AiVisibleEventKind::AttackAggregate,
        AiVisibleEventKind::EnemyCompositionAggregate,
    ] {
        assert!(
            !is_significant(kind),
            "{kind:?} must not trigger an evaluation on its own"
        );
    }
}
