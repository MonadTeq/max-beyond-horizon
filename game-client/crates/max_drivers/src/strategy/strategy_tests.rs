//! Unit tests of the strategic layer's pure pieces: settings parsing, the weighted roll,
//! the log formats and the enum conversions.
//!
//! The scenario tests (utility scores over a mock `PlayerView`, the cadence, the
//! hysteresis, the event queue, the R3 override and the determinism/CRC gates) live in
//! the integration category `tests/ai/` (`PR-A-007`–`PR-A-016`,
//! `docs/qa/property-registry.md` §5.1).

use max_core::enums::AiStrategy;
use max_core::observer::AiVisibleEventKind;

use super::*;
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
