//! `AiVisibleEvent` — the per-slot **event delta** of the observation.
//!
//! Design: `max-brh-docs/architecture/ai-plugin-design.md` §4.6.2–§4.6.4 and the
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
    let ticks = (millis as u64 * 60 + 999) / 1000;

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

/// One fact the slot is allowed to know, with the `seq` of the state it came from.
///
/// The twelve variants of `ai-plugin-design.md` §4.6.2 plus two **aggregates** that
/// carry the aggregated history of the resync (owner decision 2026-12-02). Every
/// variant carries `seq: u64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AiVisibleEvent {
    /// A phase/turn boundary of the slot.
    Phase {
        /// State version of the observation.
        seq: u64,
        /// The phase the slot is in.
        phase: ViewPhaseKind,
        /// `GameManager_TurnCounter`.
        turn_counter: i32,
        /// `GameManager_ActiveTurnTeam`.
        active_turn_team: TeamId,
    },
    /// An enemy unit became visible to the slot (§4.6.2 `EnemySpotted`).
    EnemySpotted {
        /// State version.
        seq: u64,
        /// The enemy unit.
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Its team.
        team: TeamId,
        /// Where the slot sees it.
        grid: Point,
        /// Hits — only once the unit is **spotted** (`spotted_by_team`), like the HUD.
        hits: Option<u16>,
        /// Current order — only once the unit is spotted.
        order: Option<UnitOrder>,
    },
    /// An enemy unit left the slot's visibility (§4.6.2 `EnemyLost`).
    EnemyLost {
        /// State version.
        seq: u64,
        /// The unit.
        unit: UnitId,
        /// Its type (as last seen).
        unit_type: UnitType,
        /// Where it was last seen.
        grid: Point,
    },
    /// One of the slot's own units was hit (§4.6.2 `UnitAttacked`).
    ///
    /// Only own units: the attacker is not part of the event — the slot infers it from
    /// its blackboard and the next snapshot, exactly as the design says. The other
    /// direction (attacks **on** a visible enemy) is covered by
    /// [`Self::AttackAggregate`].
    UnitAttacked {
        /// State version.
        seq: u64,
        /// The victim (own unit).
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Where it was hit.
        grid: Point,
        /// Hits left after the hit (matches the view at `seq`).
        hits: u16,
        /// Hits lost since the previous observation.
        damage: u16,
    },
    /// One of the slot's own units was destroyed (§4.6.2 `UnitDestroyed`).
    ///
    /// An enemy that leaves the visibility is reported as [`Self::EnemyLost`], never as
    /// a destruction: its death is not visible to the slot unless the next snapshot
    /// shows the aftermath — the §4.6.2 rule "чужой — только если был видим слоту в
    /// `seq` гибели".
    UnitDestroyed {
        /// State version.
        seq: u64,
        /// The unit.
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Where it was destroyed.
        grid: Point,
    },
    /// A sabotage action against the slot (§4.6.2 `Sabotage`).
    ///
    /// Both outcomes are derivable from the visible delta: a **capture** shows up as
    /// the same unit (its id, or its type and cell) now standing on the enemy side, a
    /// **disable** as `disabled_turns_remaining` going up on an own unit.
    Sabotage {
        /// State version.
        seq: u64,
        /// The affected own unit (for a capture — the id it had while it was ours).
        unit: UnitId,
        /// The affected type.
        unit_type: UnitType,
        /// `true` — captured, `false` — disabled for `turns` turns.
        captured: bool,
        /// `disabled_turns_remaining` of a disable (0 for a capture).
        turns: u8,
    },
    /// The slot's own production spawned a unit (§4.6.2 `Production`).
    Production {
        /// State version.
        seq: u64,
        /// The unit that appeared.
        spawned: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// The parent (factory/mobile builder) when the simulation records one.
        builder: Option<UnitId>,
        /// The step the projection can observe — a spawn.
        kind: ProductionEventKind,
    },
    /// The slot's research level of a topic advanced (§4.6.2 `Research`).
    Research {
        /// State version.
        seq: u64,
        /// The topic.
        topic: ResearchTopic,
        /// The new level.
        level: u32,
    },
    /// A complex of the slot entered or left a shortage (§4.6.2 `Industry`).
    ///
    /// The wording of the HUD message is a presentation concern; the projection
    /// synthesizes a stable line from the visible complex fields, so the event stays
    /// derivable from the view (N12).
    Industry {
        /// State version.
        seq: u64,
        /// The complex id within the team.
        complex: i16,
        /// Synthesized line: `power`/`workers` of the complex at `seq`.
        message: String,
    },
    /// An own or enemy minefield became visible to the slot (§4.6.2 `MinefieldSpotted`).
    MinefieldSpotted {
        /// State version.
        seq: u64,
        /// The mine cell.
        grid: Point,
        /// `LandMine`/`SeaMine`.
        mine_type: UnitType,
    },
    /// A chat line the host delivered to the slot (§4.6.2 `Chat`).
    Chat {
        /// State version.
        seq: u64,
        /// The sender.
        team: TeamId,
        /// Sanitized text (the host enforces §4.4 item 4).
        text: String,
    },
    /// The host dropped one of the driver's commands (§4.6.2 `OrderRejected`).
    ///
    /// Feedback, not state: it tells the driver that its own order did not go through.
    OrderRejected {
        /// State version.
        seq: u64,
        /// The packet the driver tried to send.
        kind: crate::input::PacketKind,
        /// The unit the packet named, when it named one.
        unit: Option<UnitId>,
        /// Why it was dropped.
        reason: OrderRejectReason,
    },
    /// Aggregate: a visible enemy was attacked N times inside the aggregation window.
    ///
    /// An **aggregate** (owner decision 2026-12-02, §4.6.4 item 3): the counter is
    /// accumulated from the visible hit-bar decreases of a spotted enemy, so it is
    /// derivable from the visible history (N12) and survives event loss.
    AttackAggregate {
        /// State version.
        seq: u64,
        /// The attacked enemy.
        enemy: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Attacks counted inside the window.
        attacks: u16,
        /// Length of the window, in ticks.
        window_ticks: u32,
        /// `seq` of the first attack of the window.
        first_seq: u64,
        /// `seq` of the last attack of the window.
        last_seq: u64,
    },
    /// Aggregate: a resource cell was opened (became visible) at `opened_seq`.
    ///
    /// Resource knowledge is cumulative (a surveyor's `Survey_SurveyArea` marks cells
    /// for the team), so the aggregate is the "what resources exist for me and since
    /// when" summary of the resync.
    ResourceOpenAggregate {
        /// State version.
        seq: u64,
        /// The cell.
        grid: Point,
        /// `Raw`/`Fuel`/`Gold`.
        kind: ResourceKind,
        /// Amount level (`ResourceMapEntry::amount`, 0..=31).
        amount: u8,
        /// `seq` the cell became visible to the slot.
        opened_seq: u64,
    },
}

/// The discriminator of [`AiVisibleEvent`] (journals, tests, blackboard queries).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiVisibleEventKind {
    /// [`AiVisibleEvent::Phase`].
    Phase,
    /// [`AiVisibleEvent::EnemySpotted`].
    EnemySpotted,
    /// [`AiVisibleEvent::EnemyLost`].
    EnemyLost,
    /// [`AiVisibleEvent::UnitAttacked`].
    UnitAttacked,
    /// [`AiVisibleEvent::UnitDestroyed`].
    UnitDestroyed,
    /// [`AiVisibleEvent::Sabotage`].
    Sabotage,
    /// [`AiVisibleEvent::Production`].
    Production,
    /// [`AiVisibleEvent::Research`].
    Research,
    /// [`AiVisibleEvent::Industry`].
    Industry,
    /// [`AiVisibleEvent::MinefieldSpotted`].
    MinefieldSpotted,
    /// [`AiVisibleEvent::Chat`].
    Chat,
    /// [`AiVisibleEvent::OrderRejected`].
    OrderRejected,
    /// [`AiVisibleEvent::AttackAggregate`].
    AttackAggregate,
    /// [`AiVisibleEvent::ResourceOpenAggregate`].
    ResourceOpenAggregate,
}

impl AiVisibleEvent {
    /// The state version the fact belongs to.
    pub const fn seq(&self) -> u64 {
        match self {
            Self::Phase { seq, .. }
            | Self::EnemySpotted { seq, .. }
            | Self::EnemyLost { seq, .. }
            | Self::UnitAttacked { seq, .. }
            | Self::UnitDestroyed { seq, .. }
            | Self::Sabotage { seq, .. }
            | Self::Production { seq, .. }
            | Self::Research { seq, .. }
            | Self::Industry { seq, .. }
            | Self::MinefieldSpotted { seq, .. }
            | Self::Chat { seq, .. }
            | Self::OrderRejected { seq, .. }
            | Self::AttackAggregate { seq, .. }
            | Self::ResourceOpenAggregate { seq, .. } => *seq,
        }
    }

    /// The discriminator of this event.
    pub const fn kind(&self) -> AiVisibleEventKind {
        match self {
            Self::Phase { .. } => AiVisibleEventKind::Phase,
            Self::EnemySpotted { .. } => AiVisibleEventKind::EnemySpotted,
            Self::EnemyLost { .. } => AiVisibleEventKind::EnemyLost,
            Self::UnitAttacked { .. } => AiVisibleEventKind::UnitAttacked,
            Self::UnitDestroyed { .. } => AiVisibleEventKind::UnitDestroyed,
            Self::Sabotage { .. } => AiVisibleEventKind::Sabotage,
            Self::Production { .. } => AiVisibleEventKind::Production,
            Self::Research { .. } => AiVisibleEventKind::Research,
            Self::Industry { .. } => AiVisibleEventKind::Industry,
            Self::MinefieldSpotted { .. } => AiVisibleEventKind::MinefieldSpotted,
            Self::Chat { .. } => AiVisibleEventKind::Chat,
            Self::OrderRejected { .. } => AiVisibleEventKind::OrderRejected,
            Self::AttackAggregate { .. } => AiVisibleEventKind::AttackAggregate,
            Self::ResourceOpenAggregate { .. } => AiVisibleEventKind::ResourceOpenAggregate,
        }
    }

    /// Whether the fact is a **host** fact rather than a projection fact.
    ///
    /// [`Self::Chat`] (a packet 18 the host delivered) and [`Self::OrderRejected`] (the
    /// host's own feedback about the driver's commands) do not describe the world, so
    /// N12 — "derivable from the view" — does not constrain them; everything else must
    /// be derivable from the view at the same `seq`.
    pub const fn is_host_fact(&self) -> bool {
        matches!(self, Self::Chat { .. } | Self::OrderRejected { .. })
    }

    /// Whether `self` is derivable from `view` (N12) — `Ok` or the violated clause.
    ///
    /// This is the single implementation behind [`filter_for_ai`]; it is deliberately
    /// strict: an event that claims something the view does not show is an N12
    /// violation, not a warning.
    pub fn derivable_from(&self, view: &PlayerView) -> Result<(), &'static str> {
        // Host facts (chat/rejections) are not world facts: nothing to verify.
        if self.is_host_fact() {
            return Ok(());
        }

        if self.seq() > 0 && view.phase.turn_counter < 0 {
            return Err("the view's turn counter is invalid");
        }

        match self {
            Self::Phase {
                phase,
                turn_counter,
                active_turn_team,
                ..
            } => {
                if *phase != ViewPhaseKind::of_view(view) {
                    return Err("the phase does not match the view");
                }
                if *turn_counter != view.phase.turn_counter {
                    return Err("the turn counter does not match the view");
                }
                if *active_turn_team != view.phase.active_turn_team {
                    return Err("the active team does not match the view");
                }

                Ok(())
            }
            Self::EnemySpotted {
                unit,
                unit_type,
                team,
                grid,
                hits,
                order,
                ..
            } => {
                let Some(seen) = view.visible_units.iter().find(|seen| seen.id == unit.0) else {
                    return Err("the spotted unit is not visible in the view");
                };

                if seen.unit_type != *unit_type || seen.team != *team || seen.grid != *grid {
                    return Err("the spotted unit does not match the view");
                }
                if seen.hits != *hits {
                    return Err("the carried hits are not what the view shows");
                }
                if seen.orders != *order {
                    return Err("the carried order is not what the view shows");
                }
                if hits.is_some() && !seen.spotted {
                    return Err("hits of a unit the view has not spotted");
                }

                Ok(())
            }
            Self::EnemyLost { unit, .. } => {
                if view.visible_units.iter().any(|seen| seen.id == unit.0) {
                    return Err("the lost unit is still visible in the view");
                }

                Ok(())
            }
            Self::UnitAttacked {
                unit, hits, grid, ..
            } => {
                let Some(own) = view.own_unit(*unit) else {
                    return Err("the attacked unit is not an own unit of the view");
                };

                if own.hits != *hits {
                    return Err("the carried hits are not what the view shows");
                }
                if own.grid != *grid {
                    return Err("the attacked unit is not on the reported cell");
                }

                Ok(())
            }
            Self::UnitDestroyed { unit, .. } | Self::Sabotage { unit, .. } => {
                if view.own_unit(*unit).is_some() {
                    return Err("the lost unit is still an own unit of the view");
                }

                Ok(())
            }
            Self::Production { spawned, .. } => {
                if view.own_unit(*spawned).is_none() {
                    return Err("the spawned unit is not an own unit of the view");
                }

                Ok(())
            }
            Self::Research { topic, level, .. } => {
                let Some(index) = ResearchTopic::ALL.iter().position(|entry| entry == topic) else {
                    return Err("unknown research topic");
                };
                let Some(current) = view.economy.research.get(index) else {
                    return Err("the view carries no such research topic");
                };

                if *level > current.research_level {
                    return Err("the research level exceeds what the view shows");
                }

                Ok(())
            }
            Self::Industry { complex, .. } => {
                if !view
                    .economy
                    .complexes
                    .iter()
                    .any(|entry| entry.id == *complex)
                {
                    return Err("the complex is not one of the view's complexes");
                }

                Ok(())
            }
            Self::MinefieldSpotted {
                grid, mine_type, ..
            } => {
                let visible = view
                    .visible_units
                    .iter()
                    .any(|seen| seen.grid == *grid && seen.unit_type == *mine_type);

                if !visible {
                    return Err("the minefield is not visible in the view");
                }

                Ok(())
            }
            Self::AttackAggregate {
                enemy, unit_type, ..
            } => {
                let Some(seen) = view.visible_units.iter().find(|seen| seen.id == enemy.0) else {
                    return Err("the attacked enemy is not visible in the view");
                };

                if seen.unit_type != *unit_type {
                    return Err("the attacked enemy type does not match the view");
                }
                if seen.hits.is_none() {
                    return Err("the attacked enemy is not spotted in the view");
                }

                Ok(())
            }
            Self::ResourceOpenAggregate { grid, kind, .. } => {
                let visible = view.map.resources.iter().any(|resource| {
                    resource.x == grid.x && resource.y == grid.y && resource.kind == *kind
                });

                if !visible {
                    return Err("the opened resource is not visible in the view");
                }

                Ok(())
            }
            Self::Chat { .. } | Self::OrderRejected { .. } => Ok(()),
        }
    }
}

/// The aggregated history a resynced [`PlayerView`] carries (§4.6.4 item 3).
///
/// A function of the visible history only: the totals of
/// [`AiVisibleEvent::AttackAggregate`] and [`AiVisibleEvent::ResourceOpenAggregate`]
/// plus the loss counters of the slot.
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
}

/// The per-slot event extractor: the previous [`PlayerView`] + the aggregation history.
///
/// One instance per slot (`AiVisibleEvent` is a **per-slot** stream, §4.6.3). The host
/// feeds it the view it already builds for the driver, so the projection is built once
/// per observation.
#[derive(Debug, Clone)]
pub struct AiEventStream {
    slot: TeamId,
    window_ticks: u32,
    seq: u64,
    previous: Option<PlayerView>,
    history: ViewHistory,
}

impl AiEventStream {
    /// A stream of `slot` with the default aggregation window.
    pub fn new(slot: TeamId) -> Self {
        Self::with_window(slot, DEFAULT_HISTORY_WINDOW_TICKS)
    }

    /// A stream of `slot` with an explicit aggregation window (`window_ticks` ≥ 1).
    pub fn with_window(slot: TeamId, window_ticks: u32) -> Self {
        Self {
            slot,
            window_ticks: window_ticks.max(1),
            seq: 0,
            previous: None,
            history: ViewHistory::new(window_ticks),
        }
    }

    /// The slot this stream projects.
    pub const fn slot(&self) -> TeamId {
        self.slot
    }

    /// The aggregation window, in ticks.
    pub const fn window_ticks(&self) -> u32 {
        self.window_ticks
    }

    /// The `seq` of the last observation.
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// The aggregated history of the slot (the resync payload).
    pub const fn history(&self) -> &ViewHistory {
        &self.history
    }

    /// `view` with this stream's history attached — the **resync observation**
    /// (§4.6.4 item 3: after an event overflow the driver gets the full snapshot plus
    /// the aggregated history of the window, so lost events do not destroy its
    /// context).
    pub fn with_history(&self, mut view: PlayerView) -> PlayerView {
        view.history = self.history.clone();

        view
    }

    /// A fresh fog-of-war projection of `team`'s slot with the history attached.
    pub fn snapshot(&self, state: StateRef<'_>, team: TeamId) -> Option<PlayerView> {
        let view = PlayerView::fog_of_war(state, team).ok()?;

        Some(self.with_history(view))
    }

    /// Forgets the previous observation: the next [`Self::observe`] is a first
    /// observation (it emits the current `Phase` and the history, but no "everything
    /// is new" burst).
    pub fn reset(&mut self) {
        self.previous = None;
        self.history = ViewHistory::new(self.window_ticks);
        self.seq = 0;
    }

    /// The delta between the previous observation and `view` at state version `seq`.
    ///
    /// `seq` must not decrease across calls (it is the deterministic state version —
    /// the facade `seq` or the adapter's observation counter, never wall-clock time); the
    /// adapter calls it once per observation of the slot, so the requirement holds by
    /// construction.
    /// The events are returned in a deterministic order: the phase, own-unit facts,
    /// enemy facts, economy facts, aggregates.
    pub fn observe(&mut self, view: &PlayerView, seq: u64) -> Vec<AiVisibleEvent> {
        let mut events = Vec::new();

        self.seq = seq;

        self.phase_events(view, seq, &mut events);

        let (spawned, vanished, disabled) = self.own_unit_events(view, seq, &mut events);
        self.resolution_events(vanished, view, seq, &mut events);
        self.production_events(spawned, view, seq, &mut events);
        self.enemy_events(view, seq, &mut events);
        self.research_events(view, seq, &mut events);
        self.industry_events(view, seq, &mut events);
        self.resource_events(view, seq, &mut events);
        self.attack_aggregates(view, seq, &mut events);

        self.history.own_units_disabled = self
            .history
            .own_units_disabled
            .saturating_add(u32::try_from(disabled).unwrap_or(0));
        self.history.trim(seq);
        self.history.last_seq = seq;
        self.previous = Some(view.clone());

        events
    }

    /// The `Phase` event, if the phase block changed (or on the first observation).
    fn phase_events(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let phase = ViewPhaseKind::of_view(view);
        let key = (phase, view.phase.turn_counter, view.phase.active_turn_team);

        let changed = match &self.previous {
            None => true,
            Some(previous) => {
                let previous_key = (
                    ViewPhaseKind::of_view(previous),
                    previous.phase.turn_counter,
                    previous.phase.active_turn_team,
                );

                previous_key != key
            }
        };

        if changed {
            out.push(AiVisibleEvent::Phase {
                seq,
                phase,
                turn_counter: view.phase.turn_counter,
                active_turn_team: view.phase.active_turn_team,
            });
        }
    }

    /// Own-unit facts: spawn (returned), hits lost, disappearance, disable.
    fn own_unit_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) -> (Vec<UnitId>, Vec<OwnUnitSample>, u32) {
        let mut spawned = Vec::new();
        let mut vanished = Vec::new();
        let mut disabled = 0;

        let now: BTreeMap<u16, OwnUnitSample> = view.own_units.iter().map(own_sample).collect();

        let Some(previous) = &self.previous else {
            return (spawned, vanished, disabled);
        };

        let before: BTreeMap<u16, OwnUnitSample> =
            previous.own_units.iter().map(own_sample).collect();

        for unit in &view.own_units {
            let Some(older) = before.get(&unit.id) else {
                continue;
            };

            if unit.hits < older.hits {
                out.push(AiVisibleEvent::UnitAttacked {
                    seq,
                    unit: UnitId(unit.id),
                    unit_type: unit.unit_type,
                    grid: unit.grid,
                    hits: unit.hits,
                    damage: older.hits - unit.hits,
                });
            }

            if unit.disabled_turns_remaining > older.disabled_turns {
                out.push(AiVisibleEvent::Sabotage {
                    seq,
                    unit: UnitId(unit.id),
                    unit_type: unit.unit_type,
                    captured: false,
                    turns: unit.disabled_turns_remaining,
                });
                disabled += 1;
            }
        }

        for (id, older) in &before {
            if !now.contains_key(id) {
                vanished.push(*older);
            }
        }

        for id in now.keys() {
            if !before.contains_key(id) {
                spawned.push(UnitId(*id));
            }
        }

        // Deterministic order: the map iteration above is sorted by id already.
        (spawned, vanished, disabled)
    }

    /// Resolves the vanished own units: capture (the same unit on the enemy side) or
    /// destruction.
    fn resolution_events(
        &mut self,
        vanished: Vec<OwnUnitSample>,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
        let Some(previous) = &self.previous else {
            return;
        };

        let before_visible: BTreeSet<u16> =
            previous.visible_units.iter().map(|unit| unit.id).collect();

        for sample in vanished {
            let captured = view.visible_units.iter().any(|enemy| {
                if is_mine(enemy.unit_type) {
                    return false;
                }

                let same_unit = enemy.id == sample.unit && enemy.unit_type == sample.unit_type;
                let same_place = enemy.unit_type == sample.unit_type
                    && enemy.grid == sample.grid
                    && !before_visible.contains(&enemy.id);

                same_unit || same_place
            });

            if captured {
                out.push(AiVisibleEvent::Sabotage {
                    seq,
                    unit: UnitId(sample.unit),
                    unit_type: sample.unit_type,
                    captured: true,
                    turns: 0,
                });
            } else {
                out.push(AiVisibleEvent::UnitDestroyed {
                    seq,
                    unit: UnitId(sample.unit),
                    unit_type: sample.unit_type,
                    grid: sample.grid,
                });
                self.history.own_units_lost = self.history.own_units_lost.saturating_add(1);
            }
        }
    }

    /// Production spawns of this observation (skipped during the deployment phases,
    /// where units are landed rather than built).
    fn production_events(
        &mut self,
        spawned: Vec<UnitId>,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
        if matches!(
            ViewPhaseKind::of_view(view),
            ViewPhaseKind::MatchStart | ViewPhaseKind::SiteSelect | ViewPhaseKind::Deploy
        ) {
            return;
        }

        for id in spawned {
            let Some(unit) = view.own_unit(id) else {
                continue;
            };

            // A mine is laid, not produced: the minelayer's `laying_state` creates it.
            if is_mine(unit.unit_type) {
                continue;
            }

            out.push(AiVisibleEvent::Production {
                seq,
                spawned: id,
                unit_type: unit.unit_type,
                builder: unit.parent_unit.map(UnitId),
                kind: ProductionEventKind::Spawned,
            });
        }
    }

    /// Enemy facts: spotted/lost units, the spotted transition and minefields.
    fn enemy_events(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let Some(previous) = &self.previous else {
            return;
        };

        let now: BTreeMap<u16, &ViewEnemyUnit> = view
            .visible_units
            .iter()
            .map(|unit| (unit.id, unit))
            .collect();
        let before: BTreeMap<u16, &ViewEnemyUnit> = previous
            .visible_units
            .iter()
            .map(|unit| (unit.id, unit))
            .collect();

        for (id, unit) in &now {
            if is_mine(unit.unit_type) {
                out.push(AiVisibleEvent::MinefieldSpotted {
                    seq,
                    grid: unit.grid,
                    mine_type: unit.unit_type,
                });
                continue;
            }

            let newly_visible = !before.contains_key(id);
            let newly_spotted = before.get(id).is_some_and(|older| !older.spotted) && unit.spotted;

            if newly_visible || newly_spotted {
                out.push(AiVisibleEvent::EnemySpotted {
                    seq,
                    unit: UnitId(*id),
                    unit_type: unit.unit_type,
                    team: unit.team,
                    grid: unit.grid,
                    hits: unit.hits,
                    order: unit.orders,
                });
            }
        }

        for (id, unit) in &before {
            if now.contains_key(id) || is_mine(unit.unit_type) {
                continue;
            }

            out.push(AiVisibleEvent::EnemyLost {
                seq,
                unit: UnitId(*id),
                unit_type: unit.unit_type,
                grid: unit.grid,
            });
        }
    }

    /// Research level advances of the slot's topics.
    fn research_events(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let Some(previous) = &self.previous else {
            return;
        };

        for (index, topic) in view.economy.research.iter().enumerate() {
            let Some(older) = previous.economy.research.get(index) else {
                continue;
            };

            if topic.research_level > older.research_level {
                let Some(kind) = ResearchTopic::ALL.get(index).copied() else {
                    continue;
                };

                out.push(AiVisibleEvent::Research {
                    seq,
                    topic: kind,
                    level: topic.research_level,
                });
            }
        }
    }

    /// Complex shortage transitions of the slot.
    fn industry_events(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let Some(previous) = &self.previous else {
            return;
        };

        for complex in &view.economy.complexes {
            let Some(older) = previous
                .economy
                .complexes
                .iter()
                .find(|older| older.id == complex.id)
            else {
                continue;
            };

            let shortage = |power: i16, workers: i16| (power < 0, workers < 0);

            if shortage(older.power, older.workers) != shortage(complex.power, complex.workers) {
                out.push(AiVisibleEvent::Industry {
                    seq,
                    complex: complex.id,
                    message: format!(
                        "complex {id}: power {power}, workers {workers}",
                        id = complex.id,
                        power = complex.power,
                        workers = complex.workers
                    ),
                });
            }
        }
    }

    /// Aggregate: resources that became visible to the slot.
    fn resource_events(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let Some(previous) = &self.previous else {
            return;
        };

        let known = self.history.opened_cells();
        let mut before: BTreeSet<(i16, i16)> = previous
            .map
            .resources
            .iter()
            .map(|resource| (resource.x, resource.y))
            .collect();

        for resource in &view.map.resources {
            let point = Point::new(resource.x, resource.y);

            if before.remove(&(resource.x, resource.y)) || known.contains(&(resource.x, resource.y))
            {
                continue;
            }

            out.push(AiVisibleEvent::ResourceOpenAggregate {
                seq,
                grid: point,
                kind: resource.kind,
                amount: resource.amount,
                opened_seq: seq,
            });
            self.history.resources_opened.push(ViewResourceHistory {
                grid: point,
                kind: resource.kind,
                amount: resource.amount,
                opened_seq: seq,
            });
        }

        self.history
            .resources_opened
            .sort_by_key(|record| (record.grid.x, record.grid.y));
    }

    /// Aggregate: hit-bar drops of **spotted** enemies (attacks on a visible enemy).
    fn attack_aggregates(&mut self, view: &PlayerView, seq: u64, out: &mut Vec<AiVisibleEvent>) {
        let Some(previous) = &self.previous else {
            return;
        };

        let before: BTreeMap<u16, &ViewEnemyUnit> = previous
            .visible_units
            .iter()
            .map(|unit| (unit.id, unit))
            .collect();

        for unit in &view.visible_units {
            if is_mine(unit.unit_type) {
                continue;
            }

            let (Some(hits), Some(older)) = (unit.hits, before.get(&unit.id)) else {
                continue;
            };
            let Some(older_hits) = older.hits else {
                continue;
            };

            if hits >= older_hits {
                continue;
            }

            let window = u64::from(self.window_ticks.max(1));
            let record = match self
                .history
                .attacks_on_visible_enemy
                .iter_mut()
                .find(|record| record.enemy == UnitId(unit.id))
            {
                Some(record) => {
                    if seq.saturating_sub(record.last_seq) >= window {
                        // The previous attack fell out of the window: restart the count.
                        record.attacks = 0;
                        record.first_seq = seq;
                    }

                    record.attacks = record.attacks.saturating_add(1);
                    record.last_seq = seq;
                    record.unit_type = unit.unit_type;
                    *record
                }
                None => {
                    let record = ViewAttackHistory {
                        enemy: UnitId(unit.id),
                        unit_type: unit.unit_type,
                        attacks: 1,
                        first_seq: seq,
                        last_seq: seq,
                    };

                    self.history.attacks_on_visible_enemy.push(record);
                    self.history
                        .attacks_on_visible_enemy
                        .sort_by_key(|record| record.enemy);

                    record
                }
            };

            out.push(AiVisibleEvent::AttackAggregate {
                seq,
                enemy: record.enemy,
                unit_type: record.unit_type,
                attacks: record.attacks,
                window_ticks: self.window_ticks,
                first_seq: record.first_seq,
                last_seq: record.last_seq,
            });
        }
    }
}

/// One own unit of the previous observation (the fields the diff needs).
#[derive(Debug, Clone, Copy)]
struct OwnUnitSample {
    unit: u16,
    unit_type: UnitType,
    grid: Point,
    hits: u16,
    disabled_turns: u8,
}

fn own_sample(unit: &ViewUnit) -> (u16, OwnUnitSample) {
    (
        unit.id,
        OwnUnitSample {
            unit: unit.id,
            unit_type: unit.unit_type,
            grid: unit.grid,
            hits: unit.hits,
            disabled_turns: unit.disabled_turns_remaining,
        },
    )
}

/// Whether a unit type is a minefield cell rather than a mobile unit.
pub fn is_mine(unit_type: UnitType) -> bool {
    matches!(unit_type, UnitType::LandMine | UnitType::SeaMine)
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
