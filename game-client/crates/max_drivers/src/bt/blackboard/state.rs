//! The typed playact key schema of the driver state
//! (`docs/architecture/client/playact-adoption.md` §1.3, phase 2).
//!
//! `AiBlackboard` stays the world (`W`) of the tree, but its owned state lives in
//! typed playact slots: the derive generates one `Key<T>` per field and the
//! `write_to`/`read_from` round trip. The keys are namespaced under `ai.` so they
//! cannot collide with the driver's outbox slot on the tree blackboard
//! (`command_outbox`, phase 1). Every value is an owned DTO over `PlayerView`/
//! `Point`/`UnitType`, so the `Send + Sync + 'static` bound of a playact slot holds.

use std::collections::{BTreeMap, VecDeque};

use max_core::enums::{UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::observer::{AiVisibleEvent, PlayerView, ViewHistory, ViewPhaseKind};
use max_core::team::TeamId;

use crate::conjuncture::ThreatConjuncture;
use crate::goal::WeightState;
use crate::rng::DriverRng;
use crate::DriverSignal;

use super::goal::GoalState;
use super::strategy_state::StrategyState;
use super::{
    AiBlackboard, EnemyCensusEntry, SeenEnemy, ThreatMap, ValueField, ValueWeights,
    JOURNAL_CAPACITY,
};

/// Every field of the driver state as a typed playact slot.
///
/// The field order is the field order of the former `AiBlackboard` struct; the
/// derive generates the `Key<T>` constants (`AiBlackboardState::VIEW`,
/// `AiBlackboardState::RNG`, …) and the round-trip helpers. The schema stays private
/// to the blackboard module: the public API is the accessor surface of
/// [`super::AiBlackboard`].
#[derive(Debug, Clone, PartialEq, Eq, playact::BlackboardState)]
#[blackboard(prefix = "ai")]
pub(super) struct AiBlackboardState {
    /// The slot the driver leads.
    pub(super) slot: TeamId,
    /// The match difficulty class (`Opponent`), written by the driver from its
    /// configuration; it gates AI construction acceleration like the built-in AI
    /// (`opponent >= Average`).
    pub(super) opponent: u8,
    /// The last accepted snapshot (the only window into the simulation).
    pub(super) view: Option<PlayerView>,
    /// The events received since the last snapshot.
    pub(super) journal: VecDeque<AiVisibleEvent>,
    /// The aggregated history carried by the last snapshot.
    pub(super) history: ViewHistory,
    /// `true` for the first snapshot after a resync: the journal was repaired.
    pub(super) resynced: bool,
    /// How many resyncs the blackboard has adopted (the event-queue drain anchor).
    pub(super) resync_generation: u64,
    /// Events lost before the last resync (diagnostics, §4.6.4 item 3).
    pub(super) lost_events: u64,
    /// Linked action-leaf visits of the current tick (diagnostics, §4.6.7). Commands
    /// live in the tree's playact typed slot (`COMMAND_OUTBOX`).
    pub(super) operations: u32,
    /// The end-of-turn request of the current tick.
    pub(super) signal: Option<DriverSignal>,
    /// The tree's operation budget of the current tick was exhausted (§4.6.7).
    pub(super) budget_exhausted: bool,
    /// The state version of the last applied input.
    pub(super) seq: u64,
    /// The phase the host last announced.
    pub(super) phase: ViewPhaseKind,
    /// The game turn of the last snapshot (`ViewPhase::turn_counter`).
    ///
    /// A new turn is a new set of intents: the `issued` memory below lives exactly one
    /// turn. The phase alone is not enough — a turn-based host polls a driver only
    /// while its own slot is active, so the driver always sees `TurnStart` and would
    /// otherwise never forget the previous turn's orders.
    pub(super) turn_counter: i32,
    /// What the tree last ordered per own unit this turn (`order`, destination).
    ///
    /// The blackboard is the driver's memory (`W`), so idempotence lives here: a tick
    /// that re-observes the same snapshot must not re-issue the batch it already produced
    /// (each repeated packet would reset the unit's route in the simulation). The map is
    /// cleared when the phase changes — a new turn is a new set of intents.
    pub(super) issued: BTreeMap<u16, (UnitOrder, Point)>,
    /// The construction site every builder is walking to (cycle 7).
    ///
    /// The site search scores a corner by the ore/threat and by the distance to the
    /// team hub (`heuristics::mine_site_score*`), and the hub is the centroid of all
    /// own units: a walking builder drags it along, so the best corner can flip
    /// between two adjacent cells and the builder would oscillate instead of
    /// arriving. The oracle's `TaskCreateBuilding` owns its `site` for the whole walk
    /// (`taskcreatebuilding.cpp`: `site` is a task field until `Finish`/`Abort`); this
    /// intent is the same commitment. Unlike `issued`, it is **not** cleared per turn:
    /// it lives until the builder reaches the site (the build is issued there) or the
    /// site stops being usable.
    pub(super) construction_sites: BTreeMap<u16, (UnitType, Point)>,
    /// Cycle 5: the tree already bought an attribute upgrade from **this** snapshot.
    ///
    /// An upgrade purchase is two packets (10 attributes + 09 team state) and the
    /// simulation only applies them on the next tick; a host that re-polls the unchanged
    /// snapshot must not buy the same step twice (the cost would be paid twice and the
    /// second packet would overwrite the first values with a stale copy). The flag is
    /// cleared by `begin_tick`, so the next tick with the updated gold can buy
    /// the next step — the oracle's `while (upgrade_cost <= team_gold)` loop spread over
    /// the ticks of a turn.
    pub(super) upgrade_issued: bool,
    /// Cycle 4: every enemy the slot has seen, by unit id (the fog memory).
    pub(super) seen: BTreeMap<u16, SeenEnemy>,
    /// CG-2: the visible enemy census per `(team, unit type)`, ascending by the pair.
    pub(super) enemy_census: Vec<EnemyCensusEntry>,
    /// CG-2: the number of events ever pushed (the strategic layer's window anchor).
    pub(super) journal_serial: u64,
    /// The strategic layer's state (`strategic-layer-design.md` §3.3).
    pub(super) strategy: StrategyState,
    /// The cells the slot has scanned through its own units' `ATTRIB_SCAN`
    /// squares (`AiPlayer::info_map` explored memory, `aiplayer.cpp:2309`).
    ///
    /// The observation does not carry `info_map`; the driver remembers the union
    /// of its own units' scan squares, which is the area the slot has actually
    /// seen. The reconnaissance search (`TaskExplore`/`TaskSearchDestination`)
    /// walks the nearest cell outside this memory.
    pub(super) scouted: Vec<bool>,
    /// The cells a survey-capable own unit has surveyed (`Survey_SurveyArea`,
    /// `survey.cpp:84`): the 3×3 square around every `SURVEYOR`, `MINELAYR`,
    /// `SEAMNLYR` and `COMMANDO` after a move/cargo refresh. Used to finish the
    /// unsurveyed edge of a known deposit (`TaskSurvey::Execute`,
    /// `tasksurvey.cpp:78-99`).
    pub(super) surveyed: Vec<bool>,
    /// The threat map of the current snapshot, refreshed on every observation.
    pub(super) threat_map: ThreatMap,
    /// The driver's own generator.
    pub(super) rng: DriverRng,
    /// The static value-function weights of the active strategy profile
    /// (`ai-memory-architecture.md` §3.2, `playact-adoption.md` §5).
    pub(super) value_weights: ValueWeights,
    /// The lazy value-field cache `V(c)` of the current observation.
    pub(super) value_field: ValueField,
    /// The goal layer's event-mutated weight block
    /// (`ai-goal-weight-architecture.md` §7.3).
    pub(super) weight_state: WeightState,
    /// The goal layer's current/last task decision (the `StrategyState` analog).
    pub(super) goal: GoalState,
    /// The conjuncture layer's momentary threat posture
    /// (`docs/ai/defense-conjuncture-strategy.md` §2.2).
    pub(super) conjuncture: ThreatConjuncture,
    /// The resync generation whose conjuncture history repair is already folded
    /// into the posture (the `GoalState::resync_generation` analog, §6).
    pub(super) conjuncture_repair: u64,
}

impl AiBlackboardState {
    /// Builds the complete schema with the initial driver state.
    pub(super) fn new(slot: TeamId, rng: DriverRng, history_window_ticks: u32) -> Self {
        Self {
            slot,
            opponent: max_core::enums::Opponent::Average as u8,
            view: None,
            journal: VecDeque::with_capacity(JOURNAL_CAPACITY),
            history: ViewHistory::new(history_window_ticks),
            resynced: false,
            resync_generation: 0,
            lost_events: 0,
            operations: 0,
            signal: None,
            budget_exhausted: false,
            seq: 0,
            phase: ViewPhaseKind::MatchStart,
            turn_counter: 0,
            issued: BTreeMap::new(),
            construction_sites: BTreeMap::new(),
            upgrade_issued: false,
            seen: BTreeMap::new(),
            enemy_census: Vec::new(),
            journal_serial: 0,
            strategy: StrategyState::default(),
            scouted: vec![false; max_core::MAP_TILES],
            surveyed: vec![false; max_core::MAP_TILES],
            threat_map: ThreatMap::default(),
            rng,
            value_weights: ValueWeights::default(),
            value_field: ValueField::default(),
            weight_state: WeightState::default(),
            goal: GoalState::default(),
            conjuncture: Default::default(),
            conjuncture_repair: 0,
        }
    }
}

impl PartialEq for AiBlackboard {
    fn eq(&self, other: &Self) -> bool {
        match (
            AiBlackboardState::read_from(&self.board),
            AiBlackboardState::read_from(&other.board),
        ) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for AiBlackboard {}
