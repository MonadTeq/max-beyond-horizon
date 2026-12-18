//! The strategic layer's state on the blackboard
//! (`docs/ai/strategic-layer-design.md` §3.3, D3).
//!
//! Split from `blackboard.rs` under HR-2.2; behaviour-neutral. The directive, the last
//! decision, the age/cooldown anchors and the bounded HUD log ring live here; only
//! [`crate::strategy::apply_directive`] writes them (`commit_strategy`).

use std::collections::VecDeque;

use crate::strategy::{Directive, StrategyDecision, StrategyTrigger};

use super::{AiBlackboard, AiBlackboardState};

/// How many canonical HUD log lines the strategic layer keeps for the report/HUD
/// (`docs/ai/strategic-layer-risks.md` §4: bounded, one line per switch).
pub const STRATEGY_LOG_CAPACITY: usize = 32;

/// The strategic layer's state on the blackboard (`strategic-layer-design.md` §3.3).
///
/// Owned driver data, outside the snapshot (N2): the current [`Directive`] the trees
/// read, the last [`StrategyDecision`] (the determinism anchor and the diagnostics
/// record), the turn the incumbent started (the `strategy_age_ticks` of the hysteresis)
/// and the bounded HUD log ring. Only [`crate::strategy::apply_directive`] writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StrategyState {
    /// `current_strategy` — `None` before the first evaluation or with the layer off.
    pub(crate) current: Option<Directive>,
    /// The scores, trigger and turn of the last evaluation.
    pub(crate) last: Option<StrategyDecision>,
    /// The turn the incumbent strategy began (the age/cooldown anchor).
    pub(crate) started_turn: i32,
    /// The turn of the last real switch (the anchor that primes the playact `Cooldown`
    /// gate of the pure entry points); `None` — the incumbent is still the `MatchStart`
    /// baseline, whose first switch is exempt from the cooldown
    /// (`strategy-triggers.md` §2: "the initial pick is exempt").
    pub(crate) last_switch_turn: Option<i32>,
    /// The turn of the last R3 override (S1 divergence) — the override's own rate limit:
    /// it fires at most once per evaluation window, so a divergent incumbent that cannot
    /// be replaced does not force an evaluation every turn.
    pub(crate) override_turn: Option<i32>,
    /// The canonical HUD log lines of the layer, oldest first (bounded).
    pub(crate) log: VecDeque<String>,
    /// The number of log lines ever pushed (the HUD/report drain anchor).
    pub(crate) log_serial: u64,
}

impl AiBlackboard {
    /// The directive the trees read (`blackboard.current_strategy`,
    /// `strategic-layer-design.md` §3.3); `None` before the first evaluation or with the
    /// layer off — the trees then keep their existing `StrategyProfile::default()`.
    pub fn current_strategy(&self) -> Option<&Directive> {
        self.state(&AiBlackboardState::STRATEGY).current.as_ref()
    }

    /// The record of the last strategy evaluation (scores, trigger, turn, `seq`).
    pub fn last_evaluation(&self) -> Option<&StrategyDecision> {
        self.state(&AiBlackboardState::STRATEGY).last.as_ref()
    }

    /// The turn the incumbent strategy began (`strategy_age_ticks` is the difference).
    pub fn strategy_started_turn(&self) -> i32 {
        self.state(&AiBlackboardState::STRATEGY).started_turn
    }

    /// `strategy_age_ticks` — how long the incumbent has held, in turns
    /// (`docs/ai/glossary.md`): the hysteresis `min_stable_turns` reads it.
    pub fn strategy_age_ticks(&self) -> i32 {
        let strategy = self.state(&AiBlackboardState::STRATEGY);

        if strategy.current.is_none() {
            return 0;
        }

        self.state(&AiBlackboardState::TURN_COUNTER)
            .saturating_sub(strategy.started_turn)
    }

    /// The turn of the last real switch, if any (the cooldown anchor).
    pub fn last_strategy_switch_turn(&self) -> Option<i32> {
        self.state(&AiBlackboardState::STRATEGY).last_switch_turn
    }

    /// The turn of the last R3 override, if any (the override rate limit).
    pub fn last_strategy_override_turn(&self) -> Option<i32> {
        self.state(&AiBlackboardState::STRATEGY).override_turn
    }

    /// The canonical HUD log lines of the layer, oldest first (bounded ring).
    pub fn strategy_log(&self) -> &VecDeque<String> {
        &self.state(&AiBlackboardState::STRATEGY).log
    }

    /// The number of canonical log lines ever pushed (the HUD/report drain anchor).
    pub fn strategy_log_serial(&self) -> u64 {
        self.state(&AiBlackboardState::STRATEGY).log_serial
    }

    /// The number of events ever pushed into the journal (the layer's window anchor).
    pub fn journal_serial(&self) -> u64 {
        *self.state(&AiBlackboardState::JOURNAL_SERIAL)
    }

    /// The strategic layer's only write path: the directive, the decision and the turn
    /// the incumbent began (`strategic-layer-design.md` §3.3, D3).
    pub(crate) fn commit_strategy(
        &mut self,
        directive: Directive,
        decision: StrategyDecision,
        started_turn: i32,
        switched: bool,
    ) {
        let strategy = self.state_mut(&AiBlackboardState::STRATEGY);

        strategy.current = Some(directive);
        strategy.last = Some(decision);
        strategy.started_turn = started_turn;

        if switched {
            strategy.last_switch_turn = Some(decision.turn);
        }

        // The R3 override and the conjuncture alarm never share a counter: the alarm
        // records its own rate limit on the posture (`ThreatConjuncture.alarm`).
        if decision.overridden && !matches!(decision.trigger, StrategyTrigger::Alarm { .. }) {
            strategy.override_turn = Some(decision.turn);
        }
    }

    /// Appends one canonical HUD log line (bounded, drop-oldest).
    pub(crate) fn push_strategy_log(&mut self, line: String) {
        let strategy = self.state_mut(&AiBlackboardState::STRATEGY);

        if strategy.log.len() >= STRATEGY_LOG_CAPACITY {
            strategy.log.pop_front();
        }

        strategy.log.push_back(line);
        strategy.log_serial = strategy.log_serial.saturating_add(1);
    }
}
