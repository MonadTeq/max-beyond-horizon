//! `AiBlackboard` — the world (`W`) of the reference behavior tree
//! (`ai-plugin-design.md` §4.6.8).
//!
//! The blackboard is everything the driver knows, and it is **owned** data only:
//!
//! * the last accepted [`PlayerView`] (the snapshot, with the aggregated
//!   [`ViewHistory`] of the resync) — the only window into the simulation;
//! * the **journal** of events received since the snapshot ([`AiVisibleEvent`]);
//! * the driver's own [`ThreatMap`], built from the blackboard (never from the
//!   simulation's `AiState`, §4.2/§4.6.8);
//! * the driver's own [`DriverRng`] and its seed.
//!
//! Nothing here can be constructed from a `GameState`: the type does not have a way to
//! name one, which is the Fair Play invariant expressed as a data structure.

use std::collections::{BTreeMap, VecDeque};

use max_core::enums::UnitOrder;
use max_core::geo::Point;
use max_core::observer::{
    AiVisibleEvent, AiVisibleEventKind, PlayerView, ViewEnemyUnit, ViewHistory, ViewPhaseKind,
    ViewUnit,
};
use max_core::team::TeamId;
use max_core::unit::UnitId;

use crate::rng::DriverRng;

/// How many events the journal keeps (older ones fall out; the aggregates in the view's
/// history cover the long window, §4.6.4 item 3).
pub const JOURNAL_CAPACITY: usize = 256;

/// Cells around an enemy that the driver considers threatened.
pub const DEFAULT_THREAT_RADIUS: i16 = 3;

/// The driver's own threat map — a projection of the blackboard, not of the simulation.
///
/// One entry per visible enemy with the weight the driver assigns to it: close enemies
/// weigh more, a spotted enemy weighs more than a merely visible one. The weights are
/// the driver's **data**, not canon (§4.6.8): they tune the demo strategy and do not
/// pretend to be the oracle's `ThreatMap`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreatMap {
    /// `(cell, weight)` of the visible enemies, ascending by cell then weight.
    enemies: Vec<(Point, u16)>,
}

/// Weight of an enemy that is visible but not spotted.
pub const THREAT_WEIGHT_VISIBLE: u16 = 1;
/// Weight of a spotted enemy.
pub const THREAT_WEIGHT_SPOTTED: u16 = 2;

impl ThreatMap {
    /// Rebuilds the map from a view (pure, deterministic).
    pub fn from_view(view: &PlayerView) -> Self {
        let mut enemies: Vec<(Point, u16)> = view
            .visible_units
            .iter()
            .filter(|unit| !max_core::observer::events::is_mine(unit.unit_type))
            .map(|unit| {
                let weight = if unit.spotted {
                    THREAT_WEIGHT_SPOTTED
                } else {
                    THREAT_WEIGHT_VISIBLE
                };

                (unit.grid, weight)
            })
            .collect();

        enemies.sort_by_key(|(grid, weight)| (grid.x, grid.y, *weight));

        Self { enemies }
    }

    /// The enemy cells.
    pub fn enemies(&self) -> &[(Point, u16)] {
        &self.enemies
    }

    /// Whether any enemy stands within `radius` (Chebyshev) of `cell`.
    pub fn threat_at(&self, cell: Point, radius: i16) -> Option<(Point, u16)> {
        self.enemies
            .iter()
            .filter(|(grid, _)| chebyshev(*grid, cell) <= radius)
            .max_by_key(|(grid, weight)| (*weight, std::cmp::Reverse(chebyshev(*grid, cell))))
            .copied()
    }

    /// How many enemy cells are inside `radius` of `cell`.
    pub fn count_at(&self, cell: Point, radius: i16) -> u32 {
        self.enemies
            .iter()
            .filter(|(grid, _)| chebyshev(*grid, cell) <= radius)
            .count() as u32
    }
}

/// Chebyshev distance (the grid metric of the port: eight-way movement).
pub fn chebyshev(left: Point, right: Point) -> i16 {
    (left.x - right.x).abs().max((left.y - right.y).abs())
}

/// The driver's blackboard (`W` of the tree).
#[derive(Debug, Clone)]
pub struct AiBlackboard {
    slot: TeamId,
    view: Option<PlayerView>,
    journal: VecDeque<AiVisibleEvent>,
    history: ViewHistory,
    /// `true` for the first snapshot after a resync: the journal was repaired.
    resynced: bool,
    /// Events lost before the last resync (diagnostics, §4.6.4 item 3).
    lost_events: u64,
    /// Commands the tree produced in the current tick, in production order (§4.6.5).
    outbox: Vec<max_core::input::Command>,
    /// The end-of-turn request of the current tick.
    signal: Option<crate::DriverSignal>,
    /// The tree's operation budget of the current tick was exhausted (§4.6.7).
    budget_exhausted: bool,
    /// The state version of the last applied input.
    seq: u64,
    /// The phase the host last announced.
    phase: ViewPhaseKind,
    /// What the tree last ordered per own unit this turn (`order`, destination).
    ///
    /// The blackboard is the driver's memory (`W`), so idempotence lives here: a tick
    /// that re-observes the same snapshot must not re-issue the batch it already produced
    /// (each repeated packet would reset the unit's route in the simulation). The map is
    /// cleared when the phase changes — a new turn is a new set of intents.
    issued: BTreeMap<u16, (UnitOrder, Point)>,
    rng: DriverRng,
}

impl AiBlackboard {
    /// A blackboard of `slot` with the driver's own generator.
    pub fn new(slot: TeamId, rng: DriverRng, history_window_ticks: u32) -> Self {
        Self {
            slot,
            view: None,
            journal: VecDeque::with_capacity(JOURNAL_CAPACITY),
            history: ViewHistory::new(history_window_ticks),
            resynced: false,
            lost_events: 0,
            outbox: Vec::new(),
            signal: None,
            budget_exhausted: false,
            seq: 0,
            phase: ViewPhaseKind::MatchStart,
            issued: BTreeMap::new(),
            rng,
        }
    }

    /// The slot the driver leads.
    pub const fn slot(&self) -> TeamId {
        self.slot
    }

    /// The last accepted snapshot.
    pub const fn view(&self) -> Option<&PlayerView> {
        self.view.as_ref()
    }

    /// The journal of events received after the last snapshot.
    pub fn journal(&self) -> &VecDeque<AiVisibleEvent> {
        &self.journal
    }

    /// The aggregated history carried by the last snapshot.
    pub const fn history(&self) -> &ViewHistory {
        &self.history
    }

    /// Whether the last snapshot was a resync (the journal was repaired, not restored).
    pub const fn resynced(&self) -> bool {
        self.resynced
    }

    /// How many events were lost before the last resync.
    pub const fn lost_events(&self) -> u64 {
        self.lost_events
    }

    /// The state version of the last applied input.
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// The phase the host last announced.
    pub const fn phase(&self) -> ViewPhaseKind {
        self.phase
    }

    /// The driver's own generator.
    pub fn rng_mut(&mut self) -> &mut DriverRng {
        &mut self.rng
    }

    /// The driver's own generator (read-only, for tests/diagnostics).
    pub const fn rng(&self) -> &DriverRng {
        &self.rng
    }

    /// The commands produced by the current tick, in production order.
    pub fn outbox(&self) -> &[max_core::input::Command] {
        &self.outbox
    }

    /// The end-of-turn request of the current tick.
    pub const fn signal(&self) -> Option<crate::DriverSignal> {
        self.signal
    }

    /// Whether the tree ran out of operations in the current tick (§4.6.7).
    pub const fn budget_exhausted(&self) -> bool {
        self.budget_exhausted
    }

    /// Adopts a snapshot: resets the per-tick output and, for a resync, restores the
    /// aggregated history.
    pub fn observe(&mut self, view: PlayerView, resync: bool, lost_events: u64, seq: u64) {
        let phase = ViewPhaseKind::of_view(&view);

        // A new turn is a new set of intents: the tree may order the same units again.
        if phase != self.phase {
            self.issued.clear();
        }

        self.seq = seq;
        self.phase = phase;
        self.history = view.history.clone();
        self.resynced = resync;
        self.lost_events = lost_events;

        if resync {
            // The journal of a lost window cannot be replayed: the aggregates in the
            // history are the repair (§4.6.4 item 3).
            self.journal.clear();
        }

        self.view = Some(view);
    }

    /// Appends one event to the journal (bounded, drop-oldest).
    pub fn push_event(&mut self, event: AiVisibleEvent) {
        if self.journal.len() >= JOURNAL_CAPACITY {
            self.journal.pop_front();
        }

        self.journal.push_back(event);
    }

    /// Whether the journal holds an event of `kind`.
    pub fn has_event(&self, kind: AiVisibleEventKind) -> bool {
        self.journal.iter().any(|event| event.kind() == kind)
    }

    /// The first event of `kind` in the journal.
    pub fn event_of(&self, kind: AiVisibleEventKind) -> Option<&AiVisibleEvent> {
        self.journal.iter().find(|event| event.kind() == kind)
    }

    /// How many events of `kind` the journal holds.
    pub fn count_events(&self, kind: AiVisibleEventKind) -> usize {
        self.journal
            .iter()
            .filter(|event| event.kind() == kind)
            .count()
    }

    /// Clears the per-tick output (the tree writes into the outbox).
    pub fn begin_tick(&mut self) {
        self.outbox.clear();
        self.signal = None;
        self.budget_exhausted = false;
    }

    /// Records one command of the current tick (§4.6.5: production order).
    pub fn push_command(&mut self, command: max_core::input::Command) {
        self.outbox.push(command);
    }

    /// What the tree last ordered this unit to do this turn, if anything.
    pub fn issued(&self, unit: UnitId) -> Option<(UnitOrder, Point)> {
        self.issued.get(&unit.0).copied()
    }

    /// Remembers the intent of `unit` for the rest of the turn (idempotence).
    pub fn mark_issued(&mut self, unit: UnitId, order: UnitOrder, destination: Point) {
        self.issued.insert(unit.0, (order, destination));
    }

    /// Forgets all intents (a new turn is a new set of orders).
    pub fn clear_issued(&mut self) {
        self.issued.clear();
    }

    /// Marks the current tick as done (`DriverSignal::EndTurn`).
    pub fn request_end_turn(&mut self) {
        self.signal = Some(crate::DriverSignal::EndTurn);
    }

    /// Marks the operation budget as exhausted (self-protection, §4.6.7).
    pub fn mark_budget_exhausted(&mut self) {
        self.budget_exhausted = true;
    }

    /// The threat map of the current snapshot.
    pub fn threat_map(&self) -> ThreatMap {
        self.view
            .as_ref()
            .map(ThreatMap::from_view)
            .unwrap_or_default()
    }

    /// Own units that are alive and can still act this turn.
    pub fn own_mobile_units(&self) -> Vec<&ViewUnit> {
        let Some(view) = &self.view else {
            return Vec::new();
        };

        view.own_units
            .iter()
            .filter(|unit| {
                unit.hits > 0 && unit.flags & max_core::enums::unit_flags::STATIONARY == 0
            })
            .collect()
    }

    /// The visible enemies, ascending id (the canonical order of the view).
    pub fn visible_enemies(&self) -> &[ViewEnemyUnit] {
        self.view
            .as_ref()
            .map(|view| view.visible_units.as_slice())
            .unwrap_or(&[])
    }

    /// Own unit by id.
    pub fn own_unit(&self, id: UnitId) -> Option<&ViewUnit> {
        self.view.as_ref()?.own_unit(id)
    }
}
