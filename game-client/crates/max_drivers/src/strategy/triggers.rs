//! The triggers and the hysteresis of the strategic layer
//! (`docs/ai/strategy-triggers.md`, `docs/ai/strategic-layer-design.md` §4).
//!
//! The layer is called from the driver's tick **before** the tree tick, and only when
//! [`evaluation_request`] asks for it (`strategic-layer-design.md` §4.1). Every fact the
//! predicate reads is on the blackboard — the snapshot, the journal and the driver's own
//! memory — so there is no timer thread, no wakeup and no wall-clock (N9 discipline on
//! the driver side).
//!
//! # The regular triggers (§4.2, owner decisions 2026-12-06)
//!
//! * `MatchStart` — the first evaluation writes the slot's **starting** strategy: the
//!   difficulty-gated analysis of the map ([`super::rules::starting_strategy`],
//!   `aiplayer.cpp:3765-3955`). The match difficulty owns the start; neither
//!   `settings.jsonc` nor the team clan selects it. The starting choice has priority
//!   until the first re-evaluation. The tick path uses the goal-aware
//!   [`super::rules::starting_strategy_for_goal`], so the victory goal's strategy bias
//!   joins the baseline (`ai-goal-weight-architecture.md` §7.1).
//! * `TurnStart` every `N` turns (`turn_counter % N == 0`), inside the evaluation window
//!   turns 10…40 of a 50-turn match (`strategy-triggers.md` §2–3, N = 10).
//!
//! # The event queue (§4.3, `strategy-triggers.md` §2)
//!
//! A trigger event never runs the evaluator itself: it **queues one pass at the slot's
//! nearest `TurnStart`**. The pass consumes the journal window (the events pushed after
//! the last decision), and its `StrategyDecision` records the latest significant kind —
//! so several events between two turns collapse into one evaluation (coalescing).
//!
//! # Hysteresis (§4.3, owner decision: X = +2 / Y = 3 / cooldown 10)
//!
//! The incumbent keeps a flat bonus `X` ([`StrategySettings::min_score_margin`]); a
//! switch needs a **net lead of `Y = X + 1`** and the incumbent to have held for the
//! cooldown ([`StrategySettings::min_stable_turns`]). The cooldown check is playact's
//! `Cooldown` gate ([`super::SwitchCooldown`]); the blackboard's switch anchor
//! primes the pure entry points. The initial pick is exempt.
//!
//! # The R3 override (§2 of the triggers document, owner decision)
//!
//! An **S1 divergence** — the incumbent's signature production never appeared within one
//! window — forces an evaluation **inside** the cooldown, only when the incumbent is not
//! `Defensive`, and the override resets the cooldown (the new strategy's age starts at
//! zero). It is logged as the canonical `Strategy override: S1 divergence, forcing
//! re-evaluation` line.
//!
//! # The conjuncture alarm (§7 of `defense-conjuncture-strategy.md`)
//!
//! A sharp jump in the folded threat arms an evaluation inside the cooldown at the
//! slot's own `TurnStart` within the window: the pass bypasses and restarts the switch
//! cooldown, drops the incumbent hysteresis bonus `X` to 0 and biases `Defensive` by
//! [`super::StrategySettings::conjuncture`]'s `defense_bias`. The level-2 alarm
//! (`Force`) writes `Defensive` directly and logs `Alarm: forced Defensive (total
//! <n>)`. The alarm's rate limit is its own (`ALARM_COOLDOWN_TURNS`, recorded on the
//! posture) and never consumes the R3 counter.

use max_core::observer::{AiVisibleEventKind, ViewPhaseKind};

use crate::bt::AiBlackboard;
use crate::conjuncture::{AlarmLevel, AlarmTrigger};

use super::cooldown::SwitchCooldown;
use super::rules::{
    apply_directive_scored, evaluate_strategy_for_goal, score_strategies_for_goal,
    starting_strategy_for_goal,
};
use super::types::{
    is_significant, Directive, Strategy, StrategyDecision, StrategyScores, StrategySettings,
    StrategyTrigger, DEFAULT_CADENCE,
};

/// Why the layer wants to evaluate now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvaluationRequest {
    /// The trigger the decision will record.
    pub trigger: StrategyTrigger,
    /// `true` when the R3 override forced the pass (S1 divergence).
    pub overridden: bool,
}

/// Whether the layer is due to evaluate (the pure predicate of §4.1).
pub fn due(blackboard: &AiBlackboard, settings: &StrategySettings) -> bool {
    evaluation_request(blackboard, settings).is_some()
}

/// The evaluation request of the current tick, if any (§4.1–§4.3).
///
/// Pure: it reads the blackboard and the settings, mutates nothing and consumes no RNG.
pub fn evaluation_request(
    blackboard: &AiBlackboard,
    settings: &StrategySettings,
) -> Option<EvaluationRequest> {
    if !settings.enabled {
        return None;
    }

    let view = blackboard.view()?;
    let turn = view.phase.turn_counter;

    // MatchStart: the first evaluation always runs and writes the configured baseline.
    if blackboard.last_evaluation().is_none() {
        return Some(EvaluationRequest {
            trigger: StrategyTrigger::MatchStart,
            overridden: false,
        });
    }

    // One evaluation per turn: a host polls a driver several times per turn, and the
    // coalescing rule of §4.3 is "at most one pass per tick".
    if blackboard
        .last_evaluation()
        .is_some_and(|decision| decision.turn == turn)
    {
        return None;
    }

    // The evaluator runs only at the slot's own `TurnStart` (the event-queueing rule).
    if ViewPhaseKind::of_view(view) != ViewPhaseKind::TurnStart {
        return None;
    }

    // The evaluation window: a switch earlier has no history, a switch later cannot pay
    // off (the finish-off branch owns the last ten turns).
    if turn < settings.window_min || turn > settings.window_max {
        return None;
    }

    // The conjuncture alarm (§7 of `defense-conjuncture-strategy.md`): a sharp jump in
    // the folded threat arms a forced pass at the slot's own `TurnStart` inside the
    // window. Its rate limit lives on the posture (`ThreatConjuncture.alarm`), separate
    // from the R3 counter; the pass bypasses the switch cooldown.
    if let Some(signal) = crate::conjuncture::alarm_signal_with(
        blackboard.threat_conjuncture(),
        turn,
        &settings.conjuncture,
    ) {
        return Some(EvaluationRequest {
            trigger: StrategyTrigger::Alarm {
                level: signal.level,
            },
            overridden: true,
        });
    }

    // R3: the strong "the strategy failed" signal fires inside the cooldown. The
    // override is itself rate-limited to one window: a divergent incumbent that cannot
    // be replaced must not force an evaluation every turn.
    let cadence_turns = i32::try_from(settings.n.max(1)).unwrap_or(1);
    let override_allowed = blackboard
        .last_strategy_override_turn()
        .is_none_or(|last| turn - last >= cadence_turns);

    if override_allowed && s1_divergence(blackboard, settings) {
        return Some(EvaluationRequest {
            trigger: pending_trigger_n(blackboard, settings.n),
            overridden: true,
        });
    }

    let cadence = settings.n > 0 && turn % i32::try_from(settings.n).unwrap_or(1) == 0;

    if cadence || latest_significant(blackboard).is_some() {
        Some(EvaluationRequest {
            trigger: pending_trigger_n(blackboard, settings.n),
            overridden: false,
        })
    } else {
        None
    }
}

/// One evaluation pass: scores, selects and writes the directive.
///
/// Returns the decision the layer recorded, or `None` when no trigger fired. This is the
/// pure entry point of the strategic layer: it reconstructs the cooldown gate from the
/// blackboard's switch anchor as [`super::SwitchCooldown::from_anchor`]. The driver uses
/// [`tick_with_gate`] with its persistent playact gate instead.
pub fn tick(
    blackboard: &mut AiBlackboard,
    settings: &StrategySettings,
) -> Option<StrategyDecision> {
    let mut cooldown = SwitchCooldown::from_anchor(blackboard, settings.min_stable_turns);

    tick_with_gate(blackboard, settings, &mut cooldown)
}

/// [`tick`] with the driver's persistent playact cooldown gate.
///
/// The gate is ticked only when a real switch is due: an admitted tick starts the
/// cooldown at the current turn, a blocked tick keeps the incumbent. This is the
/// driver's call site; [`apply_directive`](super::apply_directive) remains the only
/// mutation of the blackboard. The pass scores, starts and challenges through the
/// goal-aware entry points, so the goal's strategy bias reaches the selection while
/// the trigger, hysteresis and cooldown contracts stay unchanged.
pub fn tick_with_gate(
    blackboard: &mut AiBlackboard,
    settings: &StrategySettings,
    cooldown: &mut SwitchCooldown,
) -> Option<StrategyDecision> {
    let request = evaluation_request(blackboard, settings)?;
    let first = blackboard.last_evaluation().is_none();
    let turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);

    // The signal of an alarm pass: the trigger records the level, the signal carries
    // the total and the firing types for the record and the canonical log line. The
    // predicate is pure and the posture has not been stamped yet, so it returns the
    // same signal the request was built from.
    let alarm = match request.trigger {
        StrategyTrigger::Alarm { .. } => crate::conjuncture::alarm_signal_with(
            blackboard.threat_conjuncture(),
            turn,
            &settings.conjuncture,
        ),
        _ => None,
    };

    let scores = if first {
        // At MatchStart no scoring is consulted (§4.2): the configured baseline wins.
        StrategyScores::ZERO
    } else {
        // The tick path scores with the goal bias (`ai-goal-weight-architecture.md`
        // §7.1); the goal-less entry points stay for the pre-match/contract paths.
        score_strategies_for_goal(blackboard, settings)
    };

    let chosen = if first {
        resolve_random(starting_strategy_for_goal(blackboard, settings))
    } else if let Some(signal) = alarm.filter(|signal| signal.level == AlarmLevel::Force) {
        // The conjuncture alarm, level 2: the sustained siege hard-overrides the score
        // comparison. A real switch restarts the cooldown gate and is logged as the
        // canonical alarm line (`defense-conjuncture-strategy.md` §7).
        if blackboard
            .current_strategy()
            .is_some_and(|current| current.strategy != Strategy::Defensive)
        {
            cooldown.restart(turn);
        }

        let total = match signal.trigger {
            AlarmTrigger::Accumulated { total } => total,
            _ => 0,
        };
        let line = format!("Alarm: forced Defensive (total {total})");

        blackboard.push_strategy_log(line.clone());
        tracing::info!("{line}");

        Strategy::Defensive
    } else if alarm.is_some() {
        // The conjuncture alarm, level 1: the biased deterministic selection still
        // decides. The pass bypasses the cooldown and drops the incumbent hysteresis X
        // to 0, so a challenger needs one point of lead instead of `X + 1` (§7).
        let challenger = evaluate_strategy_for_goal(blackboard, settings);

        choose_with_gate(blackboard, &scores, challenger, true, 0, cooldown)
    } else if settings.allow_roll {
        let rolled = resolve_random(super::rules::roll_strategy(blackboard.rng_mut(), &scores));

        // The roll bypasses the hysteresis/cooldown (the settings keep the roll and the
        // deterministic selection exclusive), but a switch still arms the gate so the
        // gate and the switch anchor agree.
        let incumbent = blackboard
            .current_strategy()
            .map(|directive| directive.strategy);

        if incumbent.is_some_and(|previous| previous != rolled) {
            cooldown.restart(turn);
        }

        rolled
    } else {
        // The `ai.evaluate_strategy` span wraps the pure scoring + selection
        // (telemetry catalog §4); the hysteresis then decides whether the selected
        // challenger may replace the incumbent.
        let challenger = evaluate_strategy_for_goal(blackboard, settings);

        choose_with_gate(
            blackboard,
            &scores,
            challenger,
            request.overridden,
            settings.min_score_margin,
            cooldown,
        )
    };

    // The pass consumes the alarm: the record is the posture's alarm field (the
    // log/report anchor and the alarm's own rate limit, separate from R3).
    if let Some(signal) = alarm {
        blackboard.record_alarm(signal);
    }

    apply_directive_scored(
        blackboard,
        chosen,
        scores,
        request.trigger,
        request.overridden,
        settings,
    );

    blackboard.last_evaluation().copied()
}

/// The hysteresis decision (§4.3): the incumbent unless the selected challenger clears
/// `Y = X + 1` and the cooldown.
///
/// The cooldown check uses a gate reconstructed from the blackboard's switch anchor; the
/// runtime path in [`tick_with_gate`] uses the persistent gate of the driver and shares
/// [`choose_with_gate`].
pub fn choose(
    blackboard: &AiBlackboard,
    scores: &StrategyScores,
    challenger: Strategy,
    settings: &StrategySettings,
    overridden: bool,
) -> Strategy {
    let mut cooldown = SwitchCooldown::from_anchor(blackboard, settings.min_stable_turns);

    choose_with_gate(
        blackboard,
        scores,
        challenger,
        overridden,
        settings.min_score_margin,
        &mut cooldown,
    )
}

/// The score-margin and cooldown decision over an explicit playact gate.
///
/// `margin` is the incumbent hysteresis bonus `X`: the regular pass and the R3
/// override use `settings.min_score_margin`; the conjuncture alarm drops it to `0`
/// (`defense-conjuncture-strategy.md` §7).
fn choose_with_gate(
    blackboard: &AiBlackboard,
    scores: &StrategyScores,
    challenger: Strategy,
    overridden: bool,
    margin: i32,
    cooldown: &mut SwitchCooldown,
) -> Strategy {
    let Some(current) = blackboard.current_strategy() else {
        // The first pick is the MatchStart baseline: no switch and no cooldown yet.
        return resolve_random(challenger);
    };

    let incumbent = current.strategy;

    if challenger == Strategy::Random || challenger == incumbent {
        return incumbent;
    }

    let incumbent_score = i32::from(scores.score(incumbent));
    let challenger_score = i32::from(scores.score(challenger));
    let needed = incumbent_score
        .saturating_add(margin.max(0))
        .saturating_add(1);

    if challenger_score < needed {
        return incumbent;
    }

    let turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);

    // The R3 override bypasses the cooldown and restarts it at the override switch; a
    // regular switch needs the playact `Cooldown` gate to admit it.
    if overridden {
        cooldown.restart(turn);

        return challenger;
    }

    if cooldown.admit(turn) {
        challenger
    } else {
        incumbent
    }
}

/// The wrong-choice signal of R3 (`docs/ai/strategic-layer-risks.md` §1 S1,
/// `strategy-triggers.md` §2).
///
/// The incumbent strategy's **signature production** — the types of its weight table
/// (A1 §3.3–§3.6) — has not appeared within one window. The rule is deliberately narrow,
/// per the owner decision: only when the incumbent is not `Defensive` (the turtle does
/// not promise fast production), and only for a profile that declares a signature.
pub fn s1_divergence(blackboard: &AiBlackboard, settings: &StrategySettings) -> bool {
    let Some(current) = blackboard.current_strategy() else {
        return false;
    };

    if current.strategy == Strategy::Defensive {
        return false;
    }

    let window = i32::try_from(settings.n.max(1)).unwrap_or(1);

    if blackboard.strategy_age_ticks() < window {
        return false;
    }

    let signature: Vec<max_core::enums::UnitType> = current
        .profile
        .weights
        .iter()
        .map(|weight| weight.unit_type)
        .collect();

    if signature.is_empty() {
        return false;
    }

    !blackboard
        .own_units()
        .iter()
        .any(|unit| signature.contains(&unit.unit_type))
}

/// The canonical HUD log line of a switch (`docs/ai/glossary.md` notation rules,
/// `docs/ai/strategic-layer-risks.md` §4):
/// `Strategy changed: <from> -> <to> (score <challenger> vs <incumbent>, age <t>)`.
///
/// The score scale is the evaluator's 0…10; the oracle's `u16` scores are printed with
/// one decimal so the line reads like the owner's example (`4.1 vs 3.8`).
pub fn switch_line(
    from: Strategy,
    to: Strategy,
    challenger_score: u16,
    incumbent_score: u16,
    age: i32,
) -> String {
    format!(
        "Strategy changed: {} -> {} (score {:.1} vs {:.1}, age {})",
        from.name(),
        to.name(),
        f32::from(challenger_score),
        f32::from(incumbent_score),
        age
    )
}

/// The canonical HUD log line of the R3 override (`strategy-triggers.md` §2).
pub const OVERRIDE_LINE: &str = "Strategy override: S1 divergence, forcing re-evaluation";

/// [`OVERRIDE_LINE`] as an owned string (the blackboard ring stores owned lines).
pub fn override_line() -> String {
    OVERRIDE_LINE.to_string()
}

/// The latest significant event discussed in the window (the event queue's payload).
pub fn latest_significant(blackboard: &AiBlackboard) -> Option<AiVisibleEventKind> {
    let journal = blackboard.journal();
    let window = window_len(blackboard);

    journal
        .iter()
        .skip(journal.len() - window)
        .rfind(|event| is_significant(event.kind()))
        .map(|event| event.kind())
}

/// The trigger the next decision records: `MatchStart`, the latest queued event, or the
/// cadence boundary.
pub(crate) fn pending_trigger(blackboard: &AiBlackboard) -> StrategyTrigger {
    pending_trigger_n(blackboard, DEFAULT_CADENCE)
}

/// [`pending_trigger`] with the configured cadence `n`.
pub(crate) fn pending_trigger_n(blackboard: &AiBlackboard, n: u32) -> StrategyTrigger {
    if blackboard.last_evaluation().is_none() {
        return StrategyTrigger::MatchStart;
    }

    if let Some(kind) = latest_significant(blackboard) {
        return StrategyTrigger::Event { kind };
    }

    StrategyTrigger::TurnStart { n }
}

/// How many events of the journal belong to the window after the last evaluation.
///
/// The blackboard's serial counts every `push_event`; the journal drops the oldest, so
/// the window is the tail of the journal that the serial accounts for. A wrapped window
/// is repaired by the resync aggregates (the census), not by this count.
fn window_len(blackboard: &AiBlackboard) -> usize {
    let journal = blackboard.journal();
    let since = blackboard
        .last_evaluation()
        .map_or(0, |decision| decision.journal_seq);
    let delta = blackboard.journal_serial().saturating_sub(since);

    usize::try_from(delta)
        .unwrap_or(usize::MAX)
        .min(journal.len())
}

/// Resolves the oracle's unresolved `Random` to the owner-decided default, so a directive
/// never carries the `NO_WEIGHTS`/`NO_PLANTS` profile into the trees
/// (`strategies-oracle.md` §4 item 2: `Random` is not a playable strategy).
fn resolve_random(strategy: Strategy) -> Strategy {
    if strategy == Strategy::Random {
        Strategy::CombinedArms
    } else {
        strategy
    }
}

/// The directive of the current strategy, if the layer wrote one — the trees' read path
/// (`blackboard.current_strategy`).
pub fn current_directive(blackboard: &AiBlackboard) -> Option<Directive> {
    blackboard.current_strategy().copied()
}
