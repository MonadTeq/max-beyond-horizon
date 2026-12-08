//! The scoring rules of the strategic layer and the single mutation point.
//!
//! Canon: `docs/ai/strategic-layer-design.md` §3.2–§3.4 (D3) — the pure functions take
//! `&AiBlackboard` and are RNG-free (the shared borrow cannot reach `rng_mut()`);
//! `docs/ai/strategies-oracle.md` §2 for the score formulas and §3.3–§3.6 for the
//! composition data; `docs/ai/strategy-triggers.md` §3 for the per-strategy pressure.
//!
//! # The score table
//!
//! The oracle's geographic scores are transcribed as is (`aiplayer.cpp:3845-3880`):
//!
//! | Strategy | Score | Oracle |
//! |---|---|---|
//! | Missiles | `count` | `:3845` |
//! | Defensive | `count` | `:3847-3849` |
//! | ScoutHorde | `1` when isolated > 0, else `count` | `:3854-3859` |
//! | Air | `2 × close` | `:3870` |
//! | Sea | `2 × isolated` | `:3876` |
//! | FastAttack | `count − close` | `:3878` |
//! | CombinedArms | `2 × (count − close)` | `:3880` |
//! | TankHorde | own Tank count | CG-4 degradation, below |
//! | Espionage | own Infiltrator count | CG-4 degradation, below |
//!
//! `count` is the number of **viable** continents, `close` the number of small ones
//! (the bounding-box test) — both recomputed from the public surface
//! ([`super::geography`], CG-5).
//!
//! **The map-aware rules (`docs/ai/map-aware-strategy.md` §3.2).** The raw table above is
//! the oracle's; [`apply_map_rules`] then applies the signal → strategy rules the oracle
//! lacks:
//!
//! * a map with less than [`WATER_MIN_PER_MILLE`] water blocks `Sea` and a wetter map
//!   boosts it on isolated continents;
//! * many small continents add one point of `Air` (real cell size, not only the bbox);
//! * a single large continent sets `TankHorde` to [`TANK_SINGLE_LARGE_SCORE`] (the CG-4
//!   substitution) and a huge one reinforces TankHorde/FastAttack/CombinedArms.
//!
//! The tuners are `StrategySettings` fields with the §3.2 defaults; a mission can change
//! them without a rebuild.
//!
//! **CG-4 degradation.** The oracle gates TankHorde on the difficulty class
//! (`opponent`, `aiplayer.cpp:3765-3804`, the 1/6/12/24 force) and Espionage on
//! `Expert+` (`:3872-3874`). The difficulty is not part of `DriverConfig`
//! (`strategic-layer-gaps.md` §2 CG-4, a configuration gap), so the driver substitutes
//! the own-composition proxy of the same identity (A1 §3.4: Tank ×10, Infiltrator ×4):
//! a slot that already fields tanks/infiltrators is the one for which the posture is
//! the natural continuation. Until CG-4 closes, the layer cannot reproduce the
//! difficulty scaling — recorded, not faked.
//!
//! **The pressure inputs (A3 §3, `enemy_pressure`).** Two bounded nudges are added to
//! the base table before selection:
//!
//! * the **census nudge** — the CG-2 visible enemy composition, time-decayed by
//!   [`CENSUS_FRESH_TURNS`]: enemy air pushes Air/CombinedArms up and Missiles down
//!   (A3 §3 Air/Missiles rows), enemy armor pushes TankHorde up, enemy hulls push Sea
//!   down (A3 §3 Sea row: the enemy contests the water), enemy infiltrators push
//!   Espionage up;
//! * the **event pressure** — the journal facts of the current window (the events since
//!   the last evaluation): own losses push the incumbent's posture down and the counter
//!   up, own production of a signature type confirms its posture, a spotted enemy
//!   composition biases the counter, `Research` confirms range play, `MinefieldSpotted`
//!   confirms the turtle.
//!
//! Both are capped at ±[`PRESSURE_CAP`] per strategy (A3 §3: "capped at ±4"), so a
//! single event class cannot flip the table.

use max_core::enums::UnitType;
use max_core::observer::AiVisibleEvent;

use crate::bt::profile::StrategyProfile;
use crate::bt::AiBlackboard;
use crate::rng::DriverRng;

use super::geography::{Geography, DEFAULT_PROXIMITY_RANGE};
use super::triggers::{override_line, pending_trigger, switch_line};
use super::types::{Directive, Strategy, StrategyDecision, StrategyScores, StrategySettings};

/// Turns an enemy census record stays "fresh" for the composition nudge — one
/// evaluation window (`strategy-triggers.md` §3, the N = 10 cadence).
pub const CENSUS_FRESH_TURNS: i32 = 10;

/// Cap of one strategy's census + event pressure (A3 §3: "capped at ±4").
pub const PRESSURE_CAP: i32 = 4;

// — The map-aware tuners (`docs/ai/map-aware-strategy.md` §3.2) —
//
// Initial values, to be measured by the training harness before the layer ships as the
// default (`map-aware-strategy.md` §4 item 1). They are the defaults of the matching
// `StrategySettings` fields, so a mission can tune them without a rebuild.

/// Rule 1: below this water share (per-mille) `Sea` is blocked — a waterless map has no
/// use for the `SHIPYARD` chain (`strategies-oracle.md` §3.6).
pub const WATER_MIN_PER_MILLE: u32 = 100;

/// Rule 2: one point of `Sea` bonus per this many extra per-mille above
/// [`WATER_MIN_PER_MILLE`].
pub const SEA_WATER_BONUS_DIVISOR: u32 = 100;

/// Rule 2: the `Sea` water bonus never exceeds this (`map-aware-strategy.md` §3.2).
pub const SEA_WATER_BONUS_CAP: i32 = 4;

/// Rule 4: an average continent at or below this cell count counts as small.
pub const AIR_MEAN_SMALL_CELLS: u32 = 64;

/// Rule 4: at least this many viable continents counts as "many small continents".
pub const AIR_MANY_CONTINENTS: u32 = 4;

/// Rule 5: the single-continent size gate (cells) of the armor substitution.
pub const TANK_SINGLE_LARGE_CELLS: u32 = 80;

/// Rule 8: one continent at least this large reinforces the land postures (cells).
pub const HUGE_LAND_CELLS: u32 = 160;

/// Rule 5: the `TankHorde` score on a single large continent — the CG-4 substitution for
/// the oracle's 1/6/12/24 difficulty force (`aiplayer.cpp:3786-3804`).
pub const TANK_SINGLE_LARGE_SCORE: i32 = 4;

/// The oracle's weighted roll (`Randomizer_Generate(total_score) + 1`,
/// `aiplayer.cpp:3943-3953`), deliberately outside the pure functions.
///
/// The walk is the oracle's: the roll lands in `1..=total`, each positive score consumes
/// its own share, and a zero score never wins. A zero total is the unresolved
/// [`Strategy::Random`] (the oracle leaves `strategy = AI_STRATEGY_RANDOM`).
pub fn roll_strategy(rng: &mut DriverRng, scores: &StrategyScores) -> Strategy {
    let total = scores.total();

    if total == 0 {
        return Strategy::Random;
    }

    let mut roll = i64::from(rng.below(total)) + 1;

    for strategy in Strategy::ALL {
        let score = i64::from(scores.score(strategy));

        if score == 0 {
            continue;
        }
        if roll <= score {
            return strategy;
        }

        roll -= score;
    }

    // Unreachable while `total` is the sum of the positive scores; the deterministic
    // maximum is the safe repair (a rolled strategy is never Random by accident).
    select_strategy(scores)
}

/// The deterministic selection: the maximum score, ties by the fixed declaration order.
///
/// `StrategyScores::ZERO` selects [`Strategy::Random`] — the oracle's unresolved state
/// (`aiplayer.cpp:3882`); the driver resolves it to the configured profile, as today.
pub fn select_strategy(scores: &StrategyScores) -> Strategy {
    if scores.total() == 0 {
        return Strategy::Random;
    }

    let mut best = Strategy::Random;
    let mut best_score = 0u16;

    for strategy in Strategy::ALL {
        let score = scores.score(strategy);

        if score > best_score {
            best = strategy;
            best_score = score;
        }
    }

    best
}

/// Scoring + selection in one call — the owner's contract (`strategic-layer-design.md`
/// §3.2).
///
/// The `ai.evaluate_strategy` span of the telemetry catalog (`docs/qa/telemetry-catalog.md`
/// §4) wraps the call and records the chosen posture, so a headless run can see which
/// strategy a slot was evaluated in without reading the blackboard.
pub fn evaluate_strategy(blackboard: &AiBlackboard) -> Strategy {
    evaluate_strategy_with(blackboard, &StrategySettings::default())
}

/// [`evaluate_strategy`] with the slot's settings — the map tuners of
/// `map-aware-strategy.md` §3.2 reach the scoring without changing the pinned
/// `fn(&AiBlackboard) -> Strategy` contract.
#[tracing::instrument(
    name = "ai.evaluate_strategy",
    level = "debug",
    skip_all,
    fields(
        team = max_core::telemetry::team_label(blackboard.slot()),
        chosen_strategy = tracing::field::Empty
    )
)]
pub fn evaluate_strategy_with(blackboard: &AiBlackboard, settings: &StrategySettings) -> Strategy {
    let scores = score_strategies_with(blackboard, settings);
    let strategy = select_strategy(&scores);

    tracing::Span::current().record("chosen_strategy", strategy.name());

    strategy
}

/// The slot's configured strategy — the settings token, then the clan mapping
/// (`strategies-oracle.md` §4 item 2: `Random` resolves from the team clan).
///
/// This is the `MatchStart` baseline of `strategic-layer-design.md` §4.2: it has
/// priority until the first re-evaluation, and the scoring branch never runs at
/// `MatchStart`, so enabling the layer does not change the initial choice.
pub fn configured_strategy(blackboard: &AiBlackboard, settings: &str) -> Strategy {
    if let Some(profile) = StrategyProfile::requested(settings) {
        return Strategy::from(profile.strategy);
    }

    if let Some(clan) = blackboard.view().map(|view| view.economy.team_clan) {
        return Strategy::from(StrategyProfile::for_clan(clan).strategy);
    }

    // The owner-decided default (`bt/profile/strategy.rs:7-12`).
    Strategy::CombinedArms
}

/// Pure: per-strategy utility scores (`strategic-layer-design.md` §3.4, A1 §2).
///
/// The map-aware rules of `docs/ai/map-aware-strategy.md` §3.2 run on the default
/// [`StrategySettings`]; the driver's tick calls [`score_strategies_with`] with the slot's
/// tuned settings.
pub fn score_strategies(blackboard: &AiBlackboard) -> StrategyScores {
    score_strategies_with(blackboard, &StrategySettings::default())
}

/// [`score_strategies`] with the slot's settings — the §3.2 tuners as data.
pub fn score_strategies_with(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> StrategyScores {
    let geography = Geography::from_view(blackboard.view());
    let count = i32::try_from(geography.viable_count()).unwrap_or(i32::MAX);
    let close = i32::try_from(geography.close_count(DEFAULT_PROXIMITY_RANGE)).unwrap_or(0);
    let isolated = i32::try_from(geography.isolated_count()).unwrap_or(0);
    let large = (count - close).max(0);

    let mut raw = [0i32; Strategy::COUNT];

    raw[Strategy::Missiles.index()] = count;
    raw[Strategy::Defensive.index()] = count;
    raw[Strategy::Air.index()] = close.saturating_mul(2);
    raw[Strategy::Sea.index()] = isolated.saturating_mul(2);
    raw[Strategy::FastAttack.index()] = large;
    raw[Strategy::CombinedArms.index()] = large.saturating_mul(2);
    raw[Strategy::ScoutHorde.index()] = if isolated > 0 { 1 } else { count };
    raw[Strategy::TankHorde.index()] = own_count(blackboard, UnitType::Tank);
    raw[Strategy::Espionage.index()] = own_count(blackboard, UnitType::Infiltrator);

    apply_map_rules(&mut raw, &geography, settings);

    let census = census_pressure(blackboard);
    let events = event_pressure(blackboard);

    let mut scores = StrategyScores::ZERO;

    for strategy in Strategy::ALL {
        let index = strategy.index();
        let value = raw[index].saturating_add(clamp_pressure(census[index] + events[index]));

        scores.set(strategy, u16::try_from(value.max(0)).unwrap_or(u16::MAX));
    }

    scores
}

/// The map-aware rules of `map-aware-strategy.md` §3.2 over the raw oracle table.
///
/// Rules 3, 6 and 7 are the oracle's existing formulas (the raw table above) and are not
/// re-applied here; this function owns the additions:
///
/// | # | Signal | Strategy | Rule |
/// |---|---|---|---|
/// | 1 | `W < WATER_MIN_PER_MILLE` | Sea | `0` — block the posture on a waterless map |
/// | 2 | `W ≥ WATER_MIN_PER_MILLE && I > 0` | Sea | `+= min((W − min) / divisor, cap)` |
/// | 4 | `S̄ ≤ AIR_MEAN_SMALL_CELLS` or `N ≥ AIR_MANY_CONTINENTS` | Air | `+= 1` |
/// | 5 | `N == 1 && Smax ≥ TANK_SINGLE_LARGE_CELLS` | TankHorde | `= TANK_SINGLE_LARGE_SCORE` |
/// | 8 | `Smax ≥ HUGE_LAND_CELLS` | TankHorde/FastAttack/CombinedArms | `+= 1` |
fn apply_map_rules(
    raw: &mut [i32; Strategy::COUNT],
    geography: &Geography,
    settings: &StrategySettings,
) {
    let water = geography.water_per_mille();
    let count = geography.viable_count();
    let isolated = i32::try_from(geography.isolated_count()).unwrap_or(i32::MAX);

    // Rule 1: a waterless map cannot use the `SHIPYARD` chain, so `Sea` is gated to zero
    // even when `2 × isolated` would fire on separated land patches.
    if water < settings.water_min_per_mille {
        raw[Strategy::Sea.index()] = 0;
    } else if isolated > 0 {
        // Rule 2: the water bonus on top of the oracle's `2 × I`.
        let divisor = settings.sea_water_bonus_divisor.max(1);
        let headroom = water.saturating_sub(settings.water_min_per_mille);
        let cap = u32::try_from(settings.sea_water_bonus_cap.max(0)).unwrap_or(0);
        let bonus = (headroom / divisor).min(cap);

        raw[Strategy::Sea.index()] =
            raw[Strategy::Sea.index()].saturating_add(i32::try_from(bonus).unwrap_or(i32::MAX));
    }

    // Rule 4: real cell size refines the oracle's `2 × close` — many small continents
    // favour the air force, which crosses the gaps. An empty geography gets no bonus.
    let small = count > 0 && geography.average_continent_size() <= settings.air_mean_small_cells;
    let many = count >= settings.air_many_continents;

    if small || many {
        raw[Strategy::Air.index()] = raw[Strategy::Air.index()].saturating_add(1);
    }

    // Rule 5: one big land mass — the CG-4 substitution for the oracle's difficulty
    // force. Until CG-4 closes it is a fixed score, not the oracle's 1/6/12/24 scaling
    // (`map-aware-strategy.md` §3.3 item 4).
    if count == 1 && geography.max_continent_size() >= settings.tank_single_large_cells {
        raw[Strategy::TankHorde.index()] = settings.tank_single_large_score.max(0);
    }

    // Rule 8: one huge land mass reinforces land play on top of the force above.
    if geography.max_continent_size() >= settings.huge_land_cells {
        for strategy in [
            Strategy::TankHorde,
            Strategy::FastAttack,
            Strategy::CombinedArms,
        ] {
            let slot = &mut raw[strategy.index()];
            *slot = slot.saturating_add(1);
        }
    }
}

/// The layer's ONLY mutation (`strategic-layer-design.md` §3.2, D3): computes the
/// [`Directive`] and writes the decision into the blackboard.
///
/// The orchestrated form is [`super::tick`], which computes the scores and the trigger
/// once per evaluation; this direct form is the contract that a test or a future
/// scripting host calls. A switch also writes the canonical HUD log line and the
/// `ai_strategy_switches_total` counter (the same recorder the built-in selection uses,
/// so the metric has one implementation).
pub fn apply_directive(blackboard: &mut AiBlackboard, strategy: Strategy) {
    let first = blackboard.last_evaluation().is_none();
    let scores = if first {
        StrategyScores::ZERO
    } else {
        score_strategies(blackboard)
    };
    let trigger = pending_trigger(blackboard);

    apply_directive_scored(blackboard, strategy, scores, trigger, false);
}

/// [`apply_directive`] with the scores and the trigger already computed by
/// [`super::tick`] — the single write path behind both forms.
pub(crate) fn apply_directive_scored(
    blackboard: &mut AiBlackboard,
    strategy: Strategy,
    scores: StrategyScores,
    trigger: super::types::StrategyTrigger,
    overridden: bool,
) {
    let incumbent = blackboard
        .current_strategy()
        .map(|directive| directive.strategy);
    let turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);
    let seq = blackboard.seq();
    let journal_seq = blackboard.journal_serial();
    let age = blackboard.strategy_age_ticks();

    let decision = StrategyDecision {
        scores,
        strategy,
        trigger,
        turn,
        seq,
        journal_seq,
        overridden,
    };

    let switched = incumbent.is_some_and(|previous| previous != strategy);
    let started_turn = if switched || incumbent.is_none() {
        turn
    } else {
        blackboard.strategy_started_turn()
    };

    blackboard.commit_strategy(
        Directive::for_strategy(strategy),
        decision,
        started_turn,
        switched,
    );

    if overridden {
        let line = override_line();

        blackboard.push_strategy_log(line.clone());
        tracing::info!("{line}");
    }

    if switched {
        let (from, to) = (incumbent.unwrap_or(strategy), strategy);
        let line = switch_line(from, to, scores.score(to), scores.score(from), age);

        blackboard.push_strategy_log(line.clone());
        tracing::info!("{line}");

        #[cfg(feature = "telemetry")]
        max_core::telemetry::record_strategy_switch(blackboard.slot(), from.into(), to.into());
    }
}

/// The own units of `unit_type` in the last snapshot.
fn own_count(blackboard: &AiBlackboard, unit_type: UnitType) -> i32 {
    i32::try_from(
        blackboard
            .own_units()
            .iter()
            .filter(|unit| unit.unit_type == unit_type)
            .count(),
    )
    .unwrap_or(i32::MAX)
}

/// The census nudge of `score_strategies` (A3 §3, the CG-2 hard dependency).
fn census_pressure(blackboard: &AiBlackboard) -> [i32; Strategy::COUNT] {
    let mut pressure = [0i32; Strategy::COUNT];
    let turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);

    for entry in blackboard.enemy_census() {
        if turn - entry.last_seen_turn > CENSUS_FRESH_TURNS {
            continue;
        }

        let weight = i32::from(entry.seen).min(2);

        if is_air(entry.unit_type) {
            pressure[Strategy::Air.index()] += weight;
            pressure[Strategy::CombinedArms.index()] += 1;
            pressure[Strategy::Missiles.index()] -= weight;
        } else if is_armor(entry.unit_type) {
            pressure[Strategy::TankHorde.index()] += weight;
            pressure[Strategy::FastAttack.index()] -= 1;
        } else if is_hull(entry.unit_type) {
            pressure[Strategy::Sea.index()] -= weight;
            pressure[Strategy::Missiles.index()] += 1;
        } else if entry.unit_type == UnitType::Infiltrator {
            pressure[Strategy::Espionage.index()] += weight;
            pressure[Strategy::CombinedArms.index()] += 1;
        }
    }

    pressure
}

/// The event pressure of `score_strategies` — the A3 §3 significance rows over the
/// journal facts of the current window.
///
/// The window is "the events pushed after the last evaluation": the blackboard's
/// journal serial of the decision is the anchor, and the journal keeps the last events
/// (drop-oldest), so only its tail belongs to the window. An overflow that dropped part
/// of the window is repaired by the resync aggregates (`strategic-layer-design.md`
/// §4.3), which the census carries.
fn event_pressure(blackboard: &AiBlackboard) -> [i32; Strategy::COUNT] {
    let mut pressure = [0i32; Strategy::COUNT];
    let journal = blackboard.journal();
    let since = blackboard
        .last_evaluation()
        .map_or(0, |decision| decision.journal_seq);
    let delta = blackboard.journal_serial().saturating_sub(since);
    let window = usize::try_from(delta)
        .unwrap_or(usize::MAX)
        .min(journal.len());

    for event in journal.iter().skip(journal.len() - window) {
        match event {
            AiVisibleEvent::UnitAttacked { .. } => {
                pressure[Strategy::Defensive.index()] -= 2;
                pressure[Strategy::FastAttack.index()] += 2;
            }
            AiVisibleEvent::UnitDestroyed { unit_type, .. } => {
                if *unit_type == UnitType::Tank {
                    pressure[Strategy::TankHorde.index()] -= 2;
                }
                if *unit_type == UnitType::Scout {
                    pressure[Strategy::ScoutHorde.index()] -= 2;
                }
            }
            AiVisibleEvent::AttackAggregate { .. } => {
                pressure[Strategy::FastAttack.index()] += 2;
                pressure[Strategy::Defensive.index()] += 2;
            }
            AiVisibleEvent::EnemySpotted { unit_type, .. } => {
                if is_air(*unit_type) {
                    pressure[Strategy::Air.index()] += 2;
                    pressure[Strategy::CombinedArms.index()] += 2;
                    pressure[Strategy::Missiles.index()] -= 2;
                }
                if is_armor(*unit_type) {
                    pressure[Strategy::TankHorde.index()] += 2;
                    pressure[Strategy::FastAttack.index()] -= 1;
                }
                if is_hull(*unit_type) {
                    pressure[Strategy::Sea.index()] -= 2;
                    pressure[Strategy::Missiles.index()] += 1;
                }
            }
            AiVisibleEvent::Production { unit_type, .. } => {
                if is_air(*unit_type) {
                    pressure[Strategy::Air.index()] += 2;
                }
                if is_hull(*unit_type) {
                    pressure[Strategy::Sea.index()] += 2;
                }
                if *unit_type == UnitType::Tank {
                    pressure[Strategy::TankHorde.index()] += 2;
                }
                if *unit_type == UnitType::Scout {
                    pressure[Strategy::ScoutHorde.index()] += 2;
                }
                if *unit_type == UnitType::Infiltrator {
                    pressure[Strategy::Espionage.index()] += 2;
                }
            }
            AiVisibleEvent::Research { .. } => {
                pressure[Strategy::Missiles.index()] += 2;
                pressure[Strategy::CombinedArms.index()] += 1;
            }
            AiVisibleEvent::Sabotage { .. } => {
                pressure[Strategy::Defensive.index()] += 1;
                pressure[Strategy::Espionage.index()] += 2;
            }
            AiVisibleEvent::MinefieldSpotted { .. } => {
                pressure[Strategy::Defensive.index()] += 2;
            }
            AiVisibleEvent::ResourceOpenAggregate { .. } => {
                pressure[Strategy::CombinedArms.index()] += 1;
            }
            AiVisibleEvent::Phase { .. }
            | AiVisibleEvent::EnemyLost { .. }
            | AiVisibleEvent::Industry { .. }
            | AiVisibleEvent::Chat { .. }
            | AiVisibleEvent::OrderRejected { .. }
            | AiVisibleEvent::EnemyCompositionAggregate { .. } => {}
        }
    }

    pressure
}

/// A pressure component clamped to ±[`PRESSURE_CAP`] (A3 §3).
fn clamp_pressure(value: i32) -> i32 {
    value.clamp(-PRESSURE_CAP, PRESSURE_CAP)
}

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
