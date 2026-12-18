//! The scoring rules of the strategic layer and the single mutation point.
//!
//! Canon: `docs/ai/strategic-layer-design.md` §3.2–§3.4 (D3) — the pure functions take
//! `&AiBlackboard` and are RNG-free (the shared borrow cannot reach `rng_mut()`);
//! `docs/ai/strategies-oracle.md` §2 for the score formulas and §3.3–§3.6 for the
//! composition data; `docs/ai/strategy-triggers.md` §3 for the per-strategy pressure.
//!
//! # The score table
//!
//! The oracle's difficulty-gated scores are transcribed as is
//! (`aiplayer.cpp:3765-3880`). The match difficulty ([`StrategySettings::opponent`],
//! the oracle's `opponent_class`) gates which entries exist at all:
//!
//! | Strategy | Score | Oracle |
//! |---|---|---|
//! | Missiles | `count` | `:3845` |
//! | Defensive | `count` | `:3847-3849` (Apprentice+), `:3851-3852` (Average+, no TankHorde force) |
//! | ScoutHorde | `1` when isolated > 0, else `count`; ×2 Master, ×2 God | `:3854-3867` (Average+, no TankHorde force) |
//! | Air | `2 × close` | `:3870` |
//! | Sea | `2 × isolated` | `:3876` |
//! | FastAttack | `count − close` | `:3878` |
//! | CombinedArms | `2 × (count − close)` | `:3880` |
//! | TankHorde | force `1/6/12/24` Average/Expert/Master/God | `:3765-3804` |
//! | Espionage | `count` | `:3872-3874` (Expert+) |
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
//! * a huge continent reinforces the land postures (rule 8).
//!
//! The tuners are `StrategySettings` fields with the §3.2 defaults; a mission can change
//! them without a rebuild.
//!
//! **The TankHorde force.** The oracle gates TankHorde on the difficulty class and the
//! `continent_score` that ends at exactly 1 — one large landmass
//! (`aiplayer.cpp:3765-3804`). The driver projection exposes one viable continent as
//! `count == 1`, and the forced score is exactly `1/6/12/24` for
//! `Average/Expert/Master/God`: the layer reproduces the difficulty scaling instead of
//! the former own-composition proxy (CG-4 closed).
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

use max_core::enums::{Opponent, UnitType};
use max_core::observer::AiVisibleEvent;

use crate::bt::AiBlackboard;
use crate::goal::GoalProfile;
use crate::rng::DriverRng;

use super::geography::{Geography, DEFAULT_PROXIMITY_RANGE};
use super::triggers::{override_line, pending_trigger, switch_line};
use super::types::{
    Directive, Strategy, StrategyDecision, StrategyScores, StrategySettings, StrategyTrigger,
};
use super::units::{is_air, is_armor, is_hull};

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

/// Rule 8: one continent at least this large reinforces the land postures (cells).
pub const HUGE_LAND_CELLS: u32 = 160;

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

/// [`evaluate_strategy_with`] with the goal profile selected from the observation —
/// the driver tick's scored pass (`ai-goal-weight-architecture.md` §7.1). The goal-less
/// [`evaluate_strategy_with`] and [`evaluate_strategy`] contracts stay unchanged.
#[tracing::instrument(
    name = "ai.evaluate_strategy",
    level = "debug",
    skip_all,
    fields(
        team = max_core::telemetry::team_label(blackboard.slot()),
        chosen_strategy = tracing::field::Empty
    )
)]
pub fn evaluate_strategy_for_goal(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> Strategy {
    let scores = score_strategies_for_goal(blackboard, settings);
    let strategy = select_strategy(&scores);

    tracing::Span::current().record("chosen_strategy", strategy.name());

    strategy
}

/// The slot's starting strategy — the difficulty-gated analysis of the map.
///
/// This is the `MatchStart` baseline of `strategic-layer-design.md` §4.2. It is **not**
/// a settings token or the team clan: the oracle's `SelectStrategy` gates the score
/// table by the match difficulty (`Opponent`) and then picks a posture
/// (`aiplayer.cpp:3765-3955`); the layer keeps that shape and uses the deterministic
/// maximum ([`select_strategy`]) as its reference selection. A zero table (an empty or
/// malformed view) resolves to [`Strategy::CombinedArms`], the owner default.
///
/// Once the match runs, the trigger layer re-evaluates the same scores and may switch
/// the incumbent within the hysteresis/cooldown of `strategy-triggers.md`; the start is
/// only the first decision.
pub fn starting_strategy(blackboard: &AiBlackboard, settings: &StrategySettings) -> Strategy {
    let scores = score_strategies_with(blackboard, settings);
    let strategy = select_strategy(&scores);

    if strategy == Strategy::Random {
        Strategy::CombinedArms
    } else {
        strategy
    }
}

/// [`starting_strategy`] with the goal bias — the tick's `MatchStart` baseline
/// (`ai-goal-weight-architecture.md` §7.1).
///
/// The goal is read from the observation, so the first posture follows the victory type
/// as well as the difficulty and the map; the goal-less [`starting_strategy`] stays the
/// pre-match `G3` surface contract.
pub fn starting_strategy_for_goal(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> Strategy {
    let strategy = select_strategy(&score_strategies_for_goal(blackboard, settings));

    if strategy == Strategy::Random {
        Strategy::CombinedArms
    } else {
        strategy
    }
}

/// Pure: per-strategy utility scores (`strategic-layer-design.md` §3.4, A1 §2).
///
/// The map-aware rules of `docs/ai/map-aware-strategy.md` §3.2 run on the default
/// [`StrategySettings`]. The driver's tick uses the goal-aware
/// [`score_strategies_for_goal`] with the slot's tuned settings; this goal-less entry
/// point keeps the oracle table for the pre-match and contract paths.
pub fn score_strategies(blackboard: &AiBlackboard) -> StrategyScores {
    score_strategies_with(blackboard, &StrategySettings::default())
}

/// [`score_strategies`] with the slot's settings — the §3.2 tuners as data.
///
/// The goal bias stays off on this path: the goal-less contract keeps the oracle table
/// for the pre-match and scoring gates. The goal-aware paths are
/// [`score_strategies_with_profile`] and its lazy form [`score_strategies_for_goal`],
/// which the driver tick uses (`ai-goal-weight-architecture.md` §7.1).
pub fn score_strategies_with(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> StrategyScores {
    let geography = Geography::from_view(blackboard.view());
    let census = census_pressure(blackboard);
    let events = event_pressure(blackboard);

    score_from_geography(&geography, settings, &census, &events, None)
}

/// [`score_strategies_with`] with the goal's strategy bias added (§3, §7.1).
///
/// The bias is a signed, capped additive term on the geography table, applied before the
/// census/event pressure. The selection, the trigger and the hysteresis are untouched:
/// the goal changes what is scored, never when the evaluator runs.
pub fn score_strategies_with_profile(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
    profile: &GoalProfile,
) -> StrategyScores {
    let geography = Geography::from_view(blackboard.view());
    let census = census_pressure(blackboard);
    let events = event_pressure(blackboard);

    score_from_geography(&geography, settings, &census, &events, Some(profile))
}

/// [`score_strategies_with_profile`] with the profile selected lazily from the current
/// observation ([`Goal::of_view`](crate::goal::Goal::of_view) and
/// [`GoalProfile::for_goal`]).
///
/// A slot without an observation falls back to [`score_strategies_with`], so a missing
/// view never invents a goal. This is the driver tick's goal-aware scoring entry point
/// (`ai-goal-weight-architecture.md` §7.1, phase 6). A pending conjuncture alarm adds
/// its `Defensive` bias on top, the `defense-conjuncture-strategy.md` §7 pass bias.
pub fn score_strategies_for_goal(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> StrategyScores {
    let mut scores = match blackboard.view() {
        Some(view) => {
            let goal = crate::goal::Goal::of_view(view);
            let profile = GoalProfile::for_goal(goal, settings.opponent);

            score_strategies_with_profile(blackboard, settings, &profile)
        }
        None => score_strategies_with(blackboard, settings),
    };
    let turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);

    // The conjuncture alarm adds its `Defensive` bias before the selection while a
    // signal is pending (`defense-conjuncture-strategy.md` §7, §8.4).
    if crate::conjuncture::alarm_signal_with(
        blackboard.threat_conjuncture(),
        turn,
        &settings.conjuncture,
    )
    .is_some()
    {
        let bonus = u16::try_from(settings.conjuncture.defense_bias.max(0)).unwrap_or(u16::MAX);
        let defensive = scores.score(Strategy::Defensive).saturating_add(bonus);

        scores.set(Strategy::Defensive, defensive);
    }

    scores
}

/// The strategy table from a bare geography — the pre-observation form used by
/// [`starting_strategy_for_geography`] at match setup. No census/event pressure
/// exists before the first turn, so both arrays are zero.
pub fn score_geography(geography: &Geography, settings: &StrategySettings) -> StrategyScores {
    score_from_geography(
        geography,
        settings,
        &[0i32; Strategy::COUNT],
        &[0i32; Strategy::COUNT],
        None,
    )
}

/// [`score_geography`] with the goal's strategy bias added (§3, §7.1).
pub fn score_geography_with_profile(
    geography: &Geography,
    settings: &StrategySettings,
    profile: &GoalProfile,
) -> StrategyScores {
    score_from_geography(
        geography,
        settings,
        &[0i32; Strategy::COUNT],
        &[0i32; Strategy::COUNT],
        Some(profile),
    )
}

/// The starting posture from the planet surface — the match-setup form of the
/// `MatchStart` decision, before the first `PlayerView` exists. The app uses it to
/// give a driver slot the strategy whose `RollTeamMissionSupplies` loadout/upgrade
/// budget the oracle spends before landing (`build-strategy-oracle.md` §4 G3).
pub fn starting_strategy_for_surface(
    surface: &max_core::map::SurfaceMap,
    settings: &StrategySettings,
) -> Strategy {
    starting_strategy_for_geography(&Geography::from_surface(surface), settings)
}

/// The starting posture from a bare geography — the map-derived `MatchStart` decision
/// of [`starting_strategy`] before a `PlayerView` exists. The app uses it to give a
/// driver slot the strategy whose `RollTeamMissionSupplies` loadout/upgrade budget
/// the oracle spends before landing (`build-strategy-oracle.md` §4 G3).
pub fn starting_strategy_for_geography(
    geography: &Geography,
    settings: &StrategySettings,
) -> Strategy {
    let strategy = select_strategy(&score_geography(geography, settings));

    if strategy == Strategy::Random {
        Strategy::CombinedArms
    } else {
        strategy
    }
}

/// The shared table over a ready geography: the oracle's difficulty gates, the
/// map-aware rules and the bounded census/event pressure.
fn score_from_geography(
    geography: &Geography,
    settings: &StrategySettings,
    census: &[i32; Strategy::COUNT],
    events: &[i32; Strategy::COUNT],
    profile: Option<&GoalProfile>,
) -> StrategyScores {
    let count = i32::try_from(geography.viable_count()).unwrap_or(i32::MAX);
    let close = i32::try_from(geography.close_count(DEFAULT_PROXIMITY_RANGE)).unwrap_or(0);
    let isolated = i32::try_from(geography.isolated_count()).unwrap_or(0);
    let large = (count - close).max(0);

    let mut raw = [0i32; Strategy::COUNT];

    // The oracle's difficulty gates (`aiplayer.cpp:3765-3880`). `count` is the number
    // of viable continents, `close` the number of small ones, `isolated` the isolated
    // ones; every assignment is `=`, exactly like the C++ table.
    let at_least_apprentice = opponent_at_least(settings.opponent, Opponent::Apprentice);
    let at_least_average = opponent_at_least(settings.opponent, Opponent::Average);
    let at_least_expert = opponent_at_least(settings.opponent, Opponent::Expert);
    let tank_force = if at_least_average && count == 1 {
        tank_force_score(settings.opponent)
    } else {
        0
    };

    raw[Strategy::Missiles.index()] = count;

    if at_least_apprentice {
        raw[Strategy::Defensive.index()] = count;
    }

    // The oracle re-asserts Defensive and scores ScoutHorde only when the difficulty is
    // Average+ and the TankHorde force did not fire (`:3851-3867`).
    if at_least_average && tank_force == 0 {
        raw[Strategy::Defensive.index()] = count;
        raw[Strategy::ScoutHorde.index()] = if isolated > 0 { 1 } else { count };

        if opponent_at_least(settings.opponent, Opponent::Master) {
            raw[Strategy::ScoutHorde.index()] *= 2;
        }
        if opponent_at_least(settings.opponent, Opponent::God) {
            raw[Strategy::ScoutHorde.index()] *= 2;
        }
    }

    raw[Strategy::Air.index()] = close.saturating_mul(2);

    if at_least_expert {
        raw[Strategy::Espionage.index()] = count;
    }

    raw[Strategy::Sea.index()] = isolated.saturating_mul(2);
    raw[Strategy::FastAttack.index()] = large;
    raw[Strategy::CombinedArms.index()] = large.saturating_mul(2);
    raw[Strategy::TankHorde.index()] = tank_force;

    apply_map_rules(&mut raw, geography, settings);

    // The map rules may reinforce TankHorde, but the oracle's force is an exact score:
    // the difficulty scaling wins over the driver-only rule 8 (`:3786-3804`).
    if tank_force > 0 {
        raw[Strategy::TankHorde.index()] = tank_force;
    }

    let mut scores = StrategyScores::ZERO;

    for strategy in Strategy::ALL {
        let index = strategy.index();
        let bias = profile.map_or(0, |profile| {
            profile.strategy_bias[index].clamp(-PRESSURE_CAP, PRESSURE_CAP)
        });
        let value = raw[index]
            .saturating_add(bias)
            .saturating_add(clamp_pressure(census[index] + events[index]));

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
/// | 8 | `Smax ≥ HUGE_LAND_CELLS` | TankHorde/FastAttack/CombinedArms | `+= 1` |
///
/// TankHorde is only reinforced when the difficulty force made it reachable: below
/// Average the oracle has no TankHorde entry at all (`aiplayer.cpp:3765-3804`), so the
/// map rule must not create one.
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

    // Rule 8: one huge land mass reinforces land play. TankHorde has no oracle entry
    // outside the difficulty force, so only an already-forced posture is reinforced (the
    // force re-sets its exact score afterwards).
    if geography.max_continent_size() >= settings.huge_land_cells {
        for strategy in [Strategy::FastAttack, Strategy::CombinedArms] {
            let slot = &mut raw[strategy.index()];
            *slot = slot.saturating_add(1);
        }
        if raw[Strategy::TankHorde.index()] > 0 {
            raw[Strategy::TankHorde.index()] = raw[Strategy::TankHorde.index()].saturating_add(1);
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

    apply_directive_scored(
        blackboard,
        strategy,
        scores,
        trigger,
        false,
        &StrategySettings::default(),
    );
}

/// [`apply_directive`] with the scores and the trigger already computed by
/// [`super::tick`] — the single write path behind both forms. `settings` carries the
/// slot's value-weight override into the directive's profile (`playact-adoption.md` §5).
pub(crate) fn apply_directive_scored(
    blackboard: &mut AiBlackboard,
    strategy: Strategy,
    scores: StrategyScores,
    trigger: super::types::StrategyTrigger,
    overridden: bool,
    settings: &StrategySettings,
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
        Directive::for_strategy_with_settings(strategy, settings),
        decision,
        started_turn,
        switched,
    );

    // The R3 override logs the S1 line; the conjuncture alarm has its own canonical
    // line and never masquerades as R3.
    if overridden && !matches!(trigger, StrategyTrigger::Alarm { .. }) {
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

/// Whether the match difficulty is at least `level` (the oracle compares the enum
/// values, `aiplayer.cpp:3847-3880`).
fn opponent_at_least(opponent: Opponent, level: Opponent) -> bool {
    u8::from(opponent) >= u8::from(level)
}

/// The oracle's TankHorde force for a single viable continent
/// (`aiplayer.cpp:3786-3804`): `1/6/12/24` for `Average/Expert/Master/God`, `0` below
/// Average.
fn tank_force_score(opponent: Opponent) -> i32 {
    match opponent {
        Opponent::Average => 1,
        Opponent::Expert => 6,
        Opponent::Master => 12,
        Opponent::God => 24,
        Opponent::Clueless | Opponent::Apprentice => 0,
    }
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
