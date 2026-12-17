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

use max_core::enums::{UnitOrder, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::observer::{
    AiVisibleEvent, AiVisibleEventKind, PlayerView, ViewEnemyUnit, ViewHistory, ViewPhaseKind,
    ViewUnit,
};
use max_core::team::TeamId;
use max_core::unit::UnitId;
use playact::{CommandBuffer, Key};

use crate::rng::DriverRng;

/// How many events the journal keeps (older ones fall out; the aggregates in the view's
/// history cover the long window, §4.6.4 item 3).
pub const JOURNAL_CAPACITY: usize = 256;

/// The typed playact blackboard slot the action leaves write commands into
/// (`playact-adoption.md` §1.1/§1.3): the decision/execution separation of the driver.
/// The driver drains it after the tree tick; driver state never enters the simulation.
pub static COMMAND_OUTBOX: Key<CommandBuffer<max_core::input::Command>> =
    playact::key!("command_outbox");

// CG-2 (the visible enemy census) and the strategic layer's state are split into child
// modules under HR-2.2; their items are re-exported below, so the
// `crate::bt::blackboard::*` paths are unchanged.
mod census;
mod strategy_state;

pub use self::census::EnemyCensusEntry;
pub use self::strategy_state::STRATEGY_LOG_CAPACITY;

use self::strategy_state::StrategyState;

/// Cells around an enemy that the driver considers threatened.
pub const DEFAULT_THREAT_RADIUS: i16 = 3;

/// One weighted enemy of the driver's threat map (analyst's §3.3).
///
/// `weight` is the ring weight `w(e) = base_weight · attack(e) · shots(e)`, `reach`
/// is `R(e) = range(e) + attack_radius(e)` — the radius the built-in AI paints its
/// threat rings with (`strategy.rs:2278-2279`). Both come from the static type table
/// (`SC_ATTRI`) and the visible enemy's type, never from the simulation's `AiState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreatEntry {
    /// The enemy cell.
    pub cell: Point,
    /// `w(e)` — the ring weight of the enemy.
    pub weight: u32,
    /// `R(e)` — the Chebyshev radius of its threat.
    pub reach: i16,
}

/// The driver's own threat map — a projection of the blackboard, not of the simulation.
///
/// One entry per visible enemy with the weight the driver assigns to it: close enemies
/// weigh more, a spotted enemy weighs more than a merely visible one. The weights are
/// the driver's **data**, not canon (§4.6.8): they tune the demo strategy and do not
/// pretend to be the oracle's `ThreatMap`.
///
/// The **ring evaluation** `T(c) = Σ w(e)·(R(e) − d∞(e, c))/R(e)` of the analyst's
/// §3.3 is [`Self::damage_at`]: the same sum the built-in AI paints into its
/// `damage_potential_map`, computed from the observation only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreatMap {
    /// `(cell, weight)` of the visible enemies, ascending by cell then weight.
    enemies: Vec<(Point, u16)>,
    /// The ring entries the Chebyshev threat sum is built from.
    entries: Vec<ThreatEntry>,
}

/// Weight of an enemy that is visible but not spotted.
pub const THREAT_WEIGHT_VISIBLE: u16 = 1;
/// Weight of a spotted enemy.
pub const THREAT_WEIGHT_SPOTTED: u16 = 2;

impl ThreatMap {
    /// Rebuilds the map from a view (pure, deterministic).
    pub fn from_view(view: &PlayerView) -> Self {
        let mut enemies: Vec<(Point, u16)> = Vec::new();
        let mut entries: Vec<ThreatEntry> = Vec::new();

        for unit in view
            .visible_units
            .iter()
            .filter(|unit| !max_core::observer::events::is_mine(unit.unit_type))
        {
            let base = if unit.spotted {
                THREAT_WEIGHT_SPOTTED
            } else {
                THREAT_WEIGHT_VISIBLE
            };

            enemies.push((unit.grid, base));

            // §3.3: the ring weight is the oracle's `attack × shots`, scaled by the
            // visible/spotted distinction of the reference driver. An unarmed type
            // carries the floor weight of 1: it is still an object worth noting.
            let damage =
                u32::try_from(super::heuristics::damage(unit.unit_type).max(1)).unwrap_or(1);

            entries.push(ThreatEntry {
                cell: unit.grid,
                weight: u32::from(base).saturating_mul(damage),
                reach: super::heuristics::reach(unit.unit_type),
            });
        }

        enemies.sort_by_key(|(grid, weight)| (grid.x, grid.y, *weight));
        entries.sort_by_key(|entry| (entry.cell.x, entry.cell.y, entry.reach, entry.weight));

        Self { enemies, entries }
    }

    /// The enemy cells.
    pub fn enemies(&self) -> &[(Point, u16)] {
        &self.enemies
    }

    /// The weighted ring entries (`w(e)` and `R(e)` per visible enemy).
    pub fn entries(&self) -> &[ThreatEntry] {
        &self.entries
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

    /// `T(c)` of §3.3 — the ring sum of the threat at `cell`.
    ///
    /// `Σ w(e)·(R(e) − k)/R(e)` for `k = d∞(e, c) ≤ R(e)`, `0` outside the ring.
    /// All arithmetic is integral: the division truncates, exactly like the
    /// `i16` maps of the built-in AI.
    pub fn damage_at(&self, cell: Point) -> i32 {
        let mut total = 0i32;

        for entry in &self.entries {
            let reach = i32::from(entry.reach);

            if reach <= 0 {
                continue;
            }

            let distance = i32::from(chebyshev(entry.cell, cell));

            if distance > reach {
                continue;
            }

            total += i32::try_from(entry.weight).unwrap_or(i32::MAX) * (reach - distance) / reach;
        }

        total
    }

    /// Whether the cell is lethal for `unit` — `T(c) ≥ hits(u)`, the oracle's
    /// `Ai_IsDangerousLocation` (`ai/mod.rs:672-691`).
    pub fn is_lethal_for(&self, unit: &ViewUnit) -> bool {
        self.damage_at(unit.grid) >= i32::from(unit.hits)
    }

    /// The nearest enemy cell to `cell` (ties: the lower cell, stable order).
    pub fn nearest_enemy(&self, cell: Point) -> Option<Point> {
        self.enemies
            .iter()
            .map(|(grid, _)| (chebyshev(*grid, cell), grid.x, grid.y, *grid))
            .min_by_key(|(distance, x, y, _)| (*distance, *x, *y))
            .map(|(_, _, _, grid)| grid)
    }
}

/// One enemy the driver has seen (cycle 4: the fog memory of the tree).
///
/// Under `Visibility::FogOfWar` a unit leaves `PlayerView::visible_units` as soon as
/// it steps out of the team's scan coverage, and with it every decision that needs a
/// target. The built-in AI keeps its own cell memory; a driver can only keep the
/// player-visible facts, so the blackboard remembers **where** every enemy was last
/// seen (and what it was) and nothing else. The memory is fed exclusively by the view;
/// it never reads the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenEnemy {
    /// The cell the enemy stood on when it was last seen.
    pub cell: Point,
    /// The type of the enemy.
    pub unit_type: UnitType,
    /// Whether the type is a building (`STATIONARY`) — the endgame's complex targets.
    pub building: bool,
    /// The turn (`ViewPhase::turn_counter`) of the sighting.
    pub turn: i32,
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
    /// Linked action-leaf visits of the current tick (diagnostics, §4.6.7). Commands
    /// live in the playact typed blackboard slot [`COMMAND_OUTBOX`].
    operations: u32,
    /// The end-of-turn request of the current tick.
    signal: Option<crate::DriverSignal>,
    /// The tree's operation budget of the current tick was exhausted (§4.6.7).
    budget_exhausted: bool,
    /// The state version of the last applied input.
    seq: u64,
    /// The phase the host last announced.
    phase: ViewPhaseKind,
    /// The game turn of the last snapshot (`ViewPhase::turn_counter`).
    ///
    /// A new turn is a new set of intents: the `issued` memory below lives exactly one
    /// turn. The phase alone is not enough — a turn-based host polls a driver only
    /// while its own slot is active, so the driver always sees `TurnStart` and would
    /// otherwise never forget the previous turn's orders.
    turn_counter: i32,
    /// What the tree last ordered per own unit this turn (`order`, destination).
    ///
    /// The blackboard is the driver's memory (`W`), so idempotence lives here: a tick
    /// that re-observes the same snapshot must not re-issue the batch it already produced
    /// (each repeated packet would reset the unit's route in the simulation). The map is
    /// cleared when the phase changes — a new turn is a new set of intents.
    issued: BTreeMap<u16, (UnitOrder, Point)>,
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
    construction_sites: BTreeMap<u16, Point>,
    /// Cycle 5: the tree already bought an attribute upgrade from **this** snapshot.
    ///
    /// An upgrade purchase is two packets (10 attributes + 09 team state) and the
    /// simulation only applies them on the next tick; a host that re-polls the unchanged
    /// snapshot must not buy the same step twice (the cost would be paid twice and the
    /// second packet would overwrite the first values with a stale copy). The flag is
    /// cleared by [`Self::begin_tick`], so the next tick with the updated gold can buy
    /// the next step — the oracle's `while (upgrade_cost <= team_gold)` loop spread over
    /// the ticks of a turn.
    upgrade_issued: bool,
    /// Cycle 4: every enemy the slot has seen, by unit id (the fog memory).
    seen: BTreeMap<u16, SeenEnemy>,
    /// CG-2: the visible enemy census per `(team, unit type)`, ascending by the pair.
    enemy_census: Vec<EnemyCensusEntry>,
    /// CG-2: the number of events ever pushed (the strategic layer's window anchor).
    journal_serial: u64,
    /// The strategic layer's state (`strategic-layer-design.md` §3.3).
    strategy: StrategyState,
    /// The cells the slot has scanned through its own units' `ATTRIB_SCAN`
    /// squares (`AiPlayer::info_map` explored memory, `aiplayer.cpp:2309`).
    ///
    /// The observation does not carry `info_map`; the driver remembers the union
    /// of its own units' scan squares, which is the area the slot has actually
    /// seen. The reconnaissance search (`TaskExplore`/`TaskSearchDestination`)
    /// walks the nearest cell outside this memory.
    scouted: Vec<bool>,
    /// The cells a survey-capable own unit has surveyed (`Survey_SurveyArea`,
    /// `survey.cpp:84`): the 3×3 square around every `SURVEYOR`, `MINELAYR`,
    /// `SEAMNLYR` and `COMMANDO` after a move/cargo refresh. Used to finish the
    /// unsurveyed edge of a known deposit (`TaskSurvey::Execute`,
    /// `tasksurvey.cpp:78-99`).
    surveyed: Vec<bool>,
    rng: DriverRng,
}

/// The `y * width + x` index of an in-bounds cell.
fn map_index(cell: Point) -> Option<usize> {
    if cell.x < 0 || cell.y < 0 || cell.x >= MAP_WIDTH || cell.y >= MAP_HEIGHT {
        return None;
    }

    Some(cell.y as usize * MAP_WIDTH as usize + cell.x as usize)
}

/// Marks the square of `radius` around `center` (the scan / survey square).
fn mark_square(cells: &mut [bool], center: Point, radius: i32) {
    let radius = radius.max(0);

    for y in (i32::from(center.y) - radius).max(0)
        ..=(i32::from(center.y) + radius).min(i32::from(MAP_HEIGHT) - 1)
    {
        for x in (i32::from(center.x) - radius).max(0)
            ..=(i32::from(center.x) + radius).min(i32::from(MAP_WIDTH) - 1)
        {
            cells[y as usize * MAP_WIDTH as usize + x as usize] = true;
        }
    }
}

/// Whether a type surveys its 3×3 square (`SURVEYOR`/`MINELAYR`/`SEAMNLYR`/
/// `COMMANDO`, `access.cpp:762-768`).
pub(super) fn survey_type(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::Surveyor | UnitType::MineLayer | UnitType::SeaMineLayer | UnitType::Infiltrator
    )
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

    /// Whether the slot has scanned `cell` (`info_map` explored memory).
    pub fn is_scouted(&self, cell: Point) -> bool {
        map_index(cell).is_some_and(|index| self.scouted[index])
    }

    /// Whether a survey-capable own unit has surveyed `cell` (`CargoMap` team bit).
    pub fn is_surveyed(&self, cell: Point) -> bool {
        map_index(cell).is_some_and(|index| self.surveyed[index])
    }

    /// The driver's own generator.
    pub fn rng_mut(&mut self) -> &mut DriverRng {
        &mut self.rng
    }

    /// The driver's own generator (read-only, for tests/diagnostics).
    pub const fn rng(&self) -> &DriverRng {
        &self.rng
    }

    /// Action leaves visited in the current tick (diagnostics, §4.6.7).
    pub const fn operations(&self) -> u32 {
        self.operations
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
        let turn = view.phase.turn_counter;

        // A new turn is a new set of intents: the tree may order the same units again.
        // Both signals count — the phase for a host that also announces the turn end,
        // the turn counter for a turn-based host that polls a driver only on its own
        // turn (where the phase is `TurnStart` every time).
        if phase != self.phase || turn != self.turn_counter {
            self.issued.clear();
        }

        self.seq = seq;
        self.phase = phase;
        self.turn_counter = turn;
        self.history = view.history.clone();
        self.resynced = resync;
        self.lost_events = lost_events;

        // Cycle 4: remember every enemy this snapshot shows. The memory is a pure
        // function of the observations, so the same seed still produces the same
        // decisions; it holds no simulation data the view did not carry.
        //
        // CG-2: the same pass feeds the visible enemy census. A resync view first merges
        // the aggregated history (the repair of the events the driver missed while it
        // was suspended, `strategic-layer-design.md` §4.3), then the visible units count
        // as today: a unit is counted once, on the observation that first shows it.
        self.merge_enemy_census(&view, seq, turn);

        for enemy in &view.visible_units {
            let building = super::heuristics::unit_flags_for(enemy.unit_type)
                & max_core::enums::unit_flags::STATIONARY
                != 0;

            self.seen.insert(
                enemy.id,
                SeenEnemy {
                    cell: enemy.grid,
                    unit_type: enemy.unit_type,
                    building,
                    turn,
                },
            );
        }

        if resync {
            // The journal of a lost window cannot be replayed: the aggregates in the
            // history are the repair (§4.6.4 item 3).
            self.journal.clear();
        }

        // The reconnaissance memory: the own units' scan squares (`info_map`) and
        // the survey-capable units' 3×3 squares (`Survey_SurveyArea`). A unit held in
        // a container is not on the map and does not scan.
        for unit in &view.own_units {
            if unit.hits == 0 || unit.parent_unit.is_some() {
                continue;
            }

            let scan = view
                .economy
                .current_values
                .get(unit.unit_type as usize)
                .map_or_else(
                    || {
                        max_core::base_unit_values(unit.unit_type)
                            .get_attribute(max_core::ATTRIB_SCAN)
                    },
                    |values| values.get_attribute(max_core::ATTRIB_SCAN),
                );

            mark_square(&mut self.scouted, unit.grid, scan);

            if survey_type(unit.unit_type) {
                mark_square(&mut self.surveyed, unit.grid, 1);
            }
        }

        self.view = Some(view);
    }

    /// Appends one event to the journal (bounded, drop-oldest).
    pub fn push_event(&mut self, event: AiVisibleEvent) {
        self.journal_serial = self.journal_serial.saturating_add(1);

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

    /// Clears the per-tick output (the tree writes into [`COMMAND_OUTBOX`]).
    pub fn begin_tick(&mut self) {
        self.operations = 0;
        self.signal = None;
        self.budget_exhausted = false;
        self.upgrade_issued = false;
    }

    /// Records one action-leaf visit of the current tick (diagnostics).
    pub fn count_operation(&mut self) {
        self.operations = self.operations.saturating_add(1);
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

    /// The construction site `unit` is walking to, if the tree committed to one.
    pub fn construction_site(&self, unit: UnitId) -> Option<Point> {
        self.construction_sites.get(&unit.0).copied()
    }

    /// Commits a builder to `site` for the walk (see the field note).
    pub fn remember_construction_site(&mut self, unit: UnitId, site: Point) {
        self.construction_sites.insert(unit.0, site);
    }

    /// Releases a builder's construction intent (the site was reached or dropped).
    pub fn forget_construction_site(&mut self, unit: UnitId) {
        self.construction_sites.remove(&unit.0);
    }

    /// Cycle 5: whether an attribute upgrade was already purchased from this snapshot.
    pub const fn upgrade_issued(&self) -> bool {
        self.upgrade_issued
    }

    /// Cycle 5: records the upgrade purchase of the current tick.
    pub fn mark_upgrade_issued(&mut self) {
        self.upgrade_issued = true;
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

    /// Every own unit of the snapshot, stationary ones included (ascending id).
    pub fn own_units(&self) -> &[ViewUnit] {
        self.view
            .as_ref()
            .map(|view| view.own_units.as_slice())
            .unwrap_or(&[])
    }

    /// Own mobile construction units (constructors/engineers/bulldozers).
    pub fn own_builders(&self) -> Vec<&ViewUnit> {
        self.own_units()
            .iter()
            .filter(|unit| super::heuristics::is_builder(unit))
            .collect()
    }

    /// Own factories (unit producers).
    pub fn own_producers(&self) -> Vec<&ViewUnit> {
        self.own_units()
            .iter()
            .filter(|unit| super::heuristics::is_producer(unit))
            .collect()
    }

    /// Own mining stations.
    pub fn own_mines(&self) -> Vec<&ViewUnit> {
        self.own_units()
            .iter()
            .filter(|unit| unit.unit_type == max_core::UnitType::MiningStation)
            .collect()
    }

    /// Own surveyors (`SURVEYOR` — the only unit that marks resource cells,
    /// `threat.rs:747-784`).
    pub fn own_surveyors(&self) -> Vec<&ViewUnit> {
        self.own_units()
            .iter()
            .filter(|unit| unit.unit_type == max_core::UnitType::Surveyor)
            .collect()
    }

    /// The team's centre of mass (§3.4 `hub`).
    pub fn hub(&self) -> Point {
        self.view
            .as_ref()
            .map(super::heuristics::hub)
            .unwrap_or(Point::new(0, 0))
    }

    /// The complex an own unit belongs to, from the observed economy.
    pub fn complex_of(&self, unit: &ViewUnit) -> Option<&max_core::team::Complex> {
        let complex = unit.complex?;
        let view = self.view.as_ref()?;

        view.economy
            .complexes
            .iter()
            .find(|entry| entry.id == complex)
    }

    /// Cycle 4: every enemy the slot has ever seen, ascending id (the fog memory).
    pub const fn seen_enemies(&self) -> &BTreeMap<u16, SeenEnemy> {
        &self.seen
    }

    /// Cycle 4: the remembered enemy complexes (buildings), ascending id.
    pub fn remembered_buildings(&self) -> Vec<(u16, SeenEnemy)> {
        self.seen
            .iter()
            .filter(|(_, seen)| seen.building)
            .map(|(id, seen)| (*id, *seen))
            .collect()
    }

    /// Cycle 4: the remembered enemy cell nearest to `from` (ties: cell order, then id).
    ///
    /// `buildings_only` restricts the memory to enemy complexes — the endgame's
    /// "nearest enemy base" and the approach's "last place the enemy was seen" share
    /// the same memory, filtered differently.
    pub fn nearest_sighting(&self, from: Point, buildings_only: bool) -> Option<(u16, SeenEnemy)> {
        self.seen
            .iter()
            .filter(|(_, seen)| !buildings_only || seen.building)
            .min_by_key(|(id, seen)| (chebyshev(from, seen.cell), seen.cell.x, seen.cell.y, **id))
            .map(|(id, seen)| (*id, *seen))
    }
}

#[cfg(test)]
#[path = "blackboard_tests.rs"]
mod tests;
