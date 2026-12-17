//! `AiVisibleEvent` — the per-slot **event delta** of the observation.
//!
//! Design: `docs/architecture/ai-plugin-design.md` §4.6.2–§4.6.4 and the
//! owner decisions of 2026-12-02 (§9.6): the AI accepts a snapshot (`PlayerView`,
//! §4.2) **and** a stream of discrete facts "what changed since the previous tick".
//! The blackboard of a driver is "the last accepted [`PlayerView`] + the journal of
//! events".
//!
//! # Where the events come from (and what they may not contain)
//!
//! The stream is a **pure projection of consecutive [`PlayerView`]s**: [`AiEventStream`]
//! keeps the previous observation of one slot and diffs it against the current one.
//! That is the strongest possible form of the fairness invariant **N12**:
//!
//! > every event is derivable from `PlayerView(FogOfWar)` in the same `seq`
//!
//! — because the events are literally a function of two such views and of nothing
//! else. The stream never touches the simulation, never reads the UI `GameEvent` bus
//! (§4.6.3 explains why the bus is not usable as a driver channel: it is local to
//! `player_team`, it is trimmed without notice, and it is a QA/UI report), and it
//! cannot be handed a `GameState` by accident: [`AiEventStream::observe`] takes a
//! `&PlayerView`.
//!
//! [`filter_for_ai`] is the same invariant expressed as a **pure filter**: it drops
//! every event whose fact contradicts the view at the same `seq`. The host runs it as
//! a safety net and the tests use it as the gate "event ⊆ observation" (the F2
//! Fair Play gate).
//!
//! # Aggregates for the resync (§4.6.4 item 3, owner decision 2026-12-02)
//!
//! A lost event must not blind the driver: after an overflow the host resends the
//! full [`PlayerView`], whose [`ViewHistory`] carries the **aggregated history** of a
//! window at least as long as the watchdog: "enemy X was attacked N times in the
//! last M ticks", "resource r/f/g at cell (x, y) was opened at `seq`". The counters
//! are accumulated from the same visible stream ([`AiVisibleEvent::AttackAggregate`],
//! [`AiVisibleEvent::ResourceOpenAggregate`]), so N12 holds for the aggregates too.
//!
//! # Determinism
//!
//! `seq` is supplied by the caller (the application's facade version or a monotonic
//! observation counter — a deterministic integer, never wall-clock time, N9). Two
//! runs of the same match produce the same event stream with the same `seq` values,
//! which is what the F2 gate "determinism of the driver RNG" relies on.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::enums::{GameStateType, ResearchTopic, UnitOrder, UnitType};
use crate::geo::Point;
use crate::map::ResourceKind;
use crate::observer::{PlayerView, ViewEnemyUnit, ViewUnit};
use crate::production::ProductionEventKind;
use crate::team::TeamId;
use crate::unit::UnitId;
use crate::universe::StateRef;

mod event_model;
mod event_stream;

pub use self::event_model::AiVisibleEvent;
pub use self::event_model::AiVisibleEventKind;
pub use self::event_stream::is_mine;
pub use self::event_stream::AiEventStream;

/// Version of the event schema (`DriverApiVersion` companion, N10).
///
/// Bumped when a variant or a field is removed or its meaning changes; additive
/// variants/fields do not bump it (N10, §4.6.2).
pub const AI_EVENT_SCHEMA_VERSION: u16 = 1;

/// Default aggregation window of [`ViewHistory`], in ticks.
///
/// The owner decision of 2026-12-02 requires the window to be **at least** the
/// watchdog timeout of the driver adapter (§4.6.4 item 3). The default watchdog is
/// [`DEFAULT_WATCHDOG_MILLIS`] (`250 ms`), which at the simulation step of 60 Hz is
/// 15 ticks; 32 leaves a factor of two of margin.
pub const DEFAULT_HISTORY_WINDOW_TICKS: u32 = 32;

/// Default watchdog timeout of one driver tick, in milliseconds (§4.6.7).
pub const DEFAULT_WATCHDOG_MILLIS: u32 = 250;

/// Simulation ticks (60 Hz) that cover `millis` milliseconds, at least one.
pub const fn ticks_for_millis(millis: u32) -> u32 {
    let ticks = (millis as u64 * 60).div_ceil(1000);

    if ticks == 0 {
        1
    } else {
        ticks as u32
    }
}

/// The phase as the **projection** sees it (§4.6.2 `Phase`).
///
/// The driver-facing `DriverPhase` lives in `max_drivers` (§4.1) because it carries
/// the match result (`MatchEnd`), which is a host fact and not a simulation fact.
/// `max_core` cannot depend on `max_drivers`, so the projection has its own six-value
/// phase and the adapter maps it 1:1; `MatchEnd` is delivered by the host as a phase
/// boundary, not as an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewPhaseKind {
    /// Match setup (`GameStateType::GameSetup`/`MainMenu`/`LoadGame`).
    MatchStart,
    /// Landing-site selection (`SiteSelect`/`SiteSelected`/`ExitSiteSelect`).
    SiteSelect,
    /// Deployment of the starting army (`DeployingUnits`).
    Deploy,
    /// The slot's turn starts (`InGame` with this slot as the active team).
    TurnStart,
    /// The simulation is inside the slot's turn (`TurnActive`).
    TurnTick,
    /// The slot's turn is over (`EndTurn`, or another team's turn is running).
    TurnEnd,
}

impl ViewPhaseKind {
    /// The phase of `view` from the slot's point of view.
    pub fn of_view(view: &PlayerView) -> Self {
        Self::of_state(
            view.phase.game_state,
            view.phase.active_turn_team,
            view.observer,
        )
    }

    /// [`Self::of_view`] from the phase fields alone.
    ///
    /// The table is the projection of `GameStateType` (`state-model.md` §3.1) onto the
    /// turn machine of §4.3: a slot sees `TurnStart` only while it is the active team,
    /// so a slot that is waiting observes `TurnEnd` and never confuses "not my turn"
    /// with "my turn is running".
    pub fn of_state(game_state: GameStateType, active_turn_team: TeamId, slot: TeamId) -> Self {
        match game_state {
            GameStateType::GameSetup | GameStateType::MainMenu | GameStateType::LoadGame => {
                Self::MatchStart
            }
            GameStateType::SiteSelect
            | GameStateType::SiteSelected
            | GameStateType::ExitSiteSelect => Self::SiteSelect,
            GameStateType::DeployingUnits => Self::Deploy,
            GameStateType::TurnActive => Self::TurnTick,
            GameStateType::InGame => {
                if active_turn_team == slot {
                    Self::TurnStart
                } else {
                    Self::TurnEnd
                }
            }
            _ => Self::TurnEnd,
        }
    }
}

/// Why a command of a driver was dropped (§4.4/§4.6.2 `OrderRejected`).
///
/// Mirrors `max_drivers::ownership::RejectReason` (the host maps one to the other):
/// the DTO lives here so that the event enum does not depend on the adapter crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderRejectReason {
    /// The command targets a unit of another team.
    ForeignUnit,
    /// The command names an id the state does not know.
    UnknownUnit,
    /// The command targets another team (complex/team/upgrade/rename packets).
    ForeignTeam,
    /// A lockstep barrier, the seed or a UI-only packet — never a driver's to send.
    ForbiddenCommand,
    /// The per-turn order budget is exhausted.
    OrderBudgetExceeded,
    /// The per-turn chat budget is exhausted.
    ChatBudgetExceeded,
    /// The engine itself refused the command (`events::apply_command`).
    EngineRejected,
}

impl OrderRejectReason {
    /// Log/HUD wording.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForeignUnit => "foreign unit",
            Self::UnknownUnit => "unknown unit",
            Self::ForeignTeam => "foreign team",
            Self::ForbiddenCommand => "forbidden command",
            Self::OrderBudgetExceeded => "order budget exceeded",
            Self::ChatBudgetExceeded => "chat budget exceeded",
            Self::EngineRejected => "engine rejected",
        }
    }
}

/// The aggregated history a resynced [`PlayerView`] carries (§4.6.4 item 3).
///
/// A function of the visible history only: the totals of
/// [`AiVisibleEvent::AttackAggregate`], [`AiVisibleEvent::ResourceOpenAggregate`] and
/// [`AiVisibleEvent::EnemyCompositionAggregate`] plus the loss counters of the slot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewHistory {
    /// Length of the window, in ticks (≥ the watchdog window).
    pub window_ticks: u32,
    /// Attacks on visible enemies inside the window, ascending by enemy id.
    pub attacks_on_visible_enemy: Vec<ViewAttackHistory>,
    /// Resources opened by the slot, ascending by `(x, y)`.
    pub resources_opened: Vec<ViewResourceHistory>,
    /// Own units lost since the stream started (a running total; the individual losses are
    /// the `UnitDestroyed` events).
    pub own_units_lost: u32,
    /// Own units disabled by sabotage since the stream started (a running total; the
    /// individual actions are the `Sabotage` events).
    pub own_units_disabled: u32,
    /// CG-2: the **visible enemy census** per `(team, unit type)` — how many units of the
    /// type the slot has ever seen and when one was last visible.
    ///
    /// The census is the hard dependency of the strategic layer's `enemy_pressure`
    /// (`docs/ai/strategic-layer-gaps.md` §2 CG-2, `docs/ai/glossary.md`): the
    /// "the enemy went air" trigger cannot be derived from a per-id fog memory alone,
    /// because that memory dies with the driver state. `seen` is cumulative and
    /// `last_seen_seq` is the freshness stamp the evaluator time-decays by; the census
    /// is **not** trimmed with the attack/resource window (the composition history is
    /// the point), it is reset only by a new stream. Additive (N10): a consumer that
    /// does not need it reads an empty list.
    #[serde(default)]
    pub enemy_composition: Vec<ViewEnemyComposition>,
    /// `seq` of the last observation the history was updated from.
    pub last_seq: u64,
}

/// One "enemy X was attacked N times" record of [`ViewHistory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewAttackHistory {
    /// The enemy.
    pub enemy: UnitId,
    /// Its type.
    pub unit_type: UnitType,
    /// Attacks inside the window.
    pub attacks: u16,
    /// `seq` of the first attack of the window.
    pub first_seq: u64,
    /// `seq` of the last attack of the window.
    pub last_seq: u64,
}

/// One per-type enemy census record of [`ViewHistory`] (CG-2).
///
/// The visible analog of the built-in AI's spotted-unit census: `seen` counts the units
/// of the type the slot has ever observed (a unit is counted once — on the observation
/// that first shows it), `last_seen_seq` is the `seq` of the last observation that showed
/// any unit of the type, and `team` keeps the census per opponent (a team never forgets
/// which team fields what).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewEnemyComposition {
    /// The unit type.
    pub unit_type: UnitType,
    /// The team that fields it.
    pub team: TeamId,
    /// How many units of this type the slot has ever seen.
    pub seen: u16,
    /// `seq` of the last observation that showed a unit of this type.
    pub last_seen_seq: u64,
}

/// One "resource opened at `opened_seq`" record of [`ViewHistory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewResourceHistory {
    /// The cell.
    pub grid: Point,
    /// `Raw`/`Fuel`/`Gold`.
    pub kind: ResourceKind,
    /// Amount level at discovery.
    pub amount: u8,
    /// `seq` the cell became visible to the slot.
    pub opened_seq: u64,
}

impl ViewHistory {
    /// A history with the given window and no facts yet.
    pub fn new(window_ticks: u32) -> Self {
        Self {
            window_ticks: window_ticks.max(1),
            ..Self::default()
        }
    }

    /// A window that covers `millis` milliseconds with a factor-of-two margin.
    pub fn window_for_watchdog(millis: u32) -> u32 {
        ticks_for_millis(millis).saturating_mul(2)
    }

    /// Drops the records that fell out of the window ending at `seq`.
    pub fn trim(&mut self, seq: u64) {
        let window = u64::from(self.window_ticks.max(1));

        self.attacks_on_visible_enemy
            .retain(|record| seq.saturating_sub(record.last_seq) < window);
        self.resources_opened
            .retain(|record| seq.saturating_sub(record.opened_seq) < window);
    }

    /// Attacks on `enemy`, if recorded.
    pub fn attack_of(&self, enemy: UnitId) -> Option<&ViewAttackHistory> {
        self.attacks_on_visible_enemy
            .iter()
            .find(|record| record.enemy == enemy)
    }

    /// The opened cells as `(x, y)` keys, for `O(log n)` membership tests.
    pub fn opened_cells(&self) -> BTreeSet<(i16, i16)> {
        self.resources_opened
            .iter()
            .map(|record| (record.grid.x, record.grid.y))
            .collect()
    }

    /// CG-2: the census record of `(team, unit_type)`, if the slot has seen one.
    pub fn enemy_composition_of(
        &self,
        team: TeamId,
        unit_type: UnitType,
    ) -> Option<&ViewEnemyComposition> {
        self.enemy_composition
            .iter()
            .find(|record| record.team == team && record.unit_type == unit_type)
    }

    /// CG-2: total units of every type the slot has seen on `team`.
    pub fn enemy_seen_of(&self, team: TeamId) -> u32 {
        self.enemy_composition
            .iter()
            .filter(|record| record.team == team)
            .map(|record| u32::from(record.seen))
            .sum()
    }
}

/// An event [`filter_for_ai`] dropped, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedAiEvent {
    /// The dropped event.
    pub event: AiVisibleEvent,
    /// Which consistency clause the event violated.
    pub reason: &'static str,
}

/// The result of one [`filter_for_ai`] pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AiEventFilterReport {
    /// Events that are consistent with the view at the same `seq`.
    pub kept: Vec<AiVisibleEvent>,
    /// Events that were not derivable from the view (N12 violation).
    pub dropped: Vec<DroppedAiEvent>,
}

impl AiEventFilterReport {
    /// Number of kept events.
    pub fn kept_count(&self) -> usize {
        self.kept.len()
    }

    /// Number of dropped events.
    pub fn dropped_count(&self) -> usize {
        self.dropped.len()
    }
}

/// Keeps only the events that are **derivable from `view`** at the same `seq` (N12).
///
/// The host runs this as a safety net between the projection and the driver channel:
/// a bug in a future event source cannot leak hidden state through the event stream.
/// The tests use it as the F2 gate "event ⊆ observation": over a whole match nothing
/// may be dropped, and a deliberately leaky event must be dropped.
pub fn filter_for_ai(
    view: &PlayerView,
    events: impl IntoIterator<Item = AiVisibleEvent>,
) -> AiEventFilterReport {
    let mut report = AiEventFilterReport::default();

    for event in events {
        match event.derivable_from(view) {
            Ok(()) => report.kept.push(event),
            Err(reason) => report.dropped.push(DroppedAiEvent { event, reason }),
        }
    }

    report
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "events_rubble_tests.rs"]
mod rubble_tests;
