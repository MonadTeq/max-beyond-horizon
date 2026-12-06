//! The per-slot event extractor `AiEventStream` and its diff helpers.
//! Split from `observer::events` under HR-2.2; behaviour-neutral.

use super::*;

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
    /// CG-2: the enemy unit ids already counted in the census, so a unit that leaves the
    /// fog and returns is not counted twice (the census counts units, not sightings).
    census_ids: BTreeSet<u16>,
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
            census_ids: BTreeSet::new(),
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
        self.census_ids.clear();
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
        self.enemy_composition(view, seq, &mut events);

        self.history.own_units_disabled = self.history.own_units_disabled.saturating_add(disabled);
        self.history.trim(seq);
        self.history.last_seq = seq;
        self.previous = Some(view.clone());

        events
    }
    /// The `Phase` event, if the phase block changed (or on the first observation).
    pub(crate) fn phase_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    pub(crate) fn own_unit_events(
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
    pub(crate) fn resolution_events(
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
    pub(crate) fn production_events(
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
    pub(crate) fn enemy_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    pub(crate) fn research_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    pub(crate) fn industry_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    pub(crate) fn resource_events(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    pub(crate) fn attack_aggregates(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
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
    /// CG-2: accumulates the visible enemy census per `(team, unit type)`.
    ///
    /// The census counts **units, not sightings**: a unit is counted on the observation
    /// that first shows it (the id set of the stream remembers it), and the type's
    /// freshness stamp moves with every observation that shows any of its units. The
    /// running totals are written into [`ViewHistory::enemy_composition`] on **every**
    /// observation, including the first (a resync view therefore carries the census of
    /// the whole match); an [`AiVisibleEvent::EnemyCompositionAggregate`] is emitted only
    /// when the census grows and only from the second observation — the first
    /// observation's composition is the baseline the history already carries, so a
    /// consumer is not flooded with "everything is new" facts.
    pub(crate) fn enemy_composition(
        &mut self,
        view: &PlayerView,
        seq: u64,
        out: &mut Vec<AiVisibleEvent>,
    ) {
        // The visible keys, sorted by (team, type): the history order is deterministic.
        let mut keys: BTreeMap<(u8, u8), (TeamId, UnitType)> = BTreeMap::new();
        for unit in &view.visible_units {
            if is_mine(unit.unit_type) {
                continue;
            }

            keys.insert(
                (unit.team.0, unit.unit_type as u8),
                (unit.team, unit.unit_type),
            );
        }

        let mut grown: Vec<ViewEnemyComposition> = Vec::new();

        for (team, unit_type) in keys.into_values() {
            let mut added = 0u16;

            for unit in view.visible_units.iter().filter(|unit| {
                unit.team == team && unit.unit_type == unit_type && !is_mine(unit.unit_type)
            }) {
                if self.census_ids.insert(unit.id) {
                    added = added.saturating_add(1);
                }
            }

            let record = match self
                .history
                .enemy_composition
                .iter_mut()
                .find(|record| record.team == team && record.unit_type == unit_type)
            {
                Some(record) => record,
                None => {
                    self.history.enemy_composition.push(ViewEnemyComposition {
                        unit_type,
                        team,
                        seen: 0,
                        last_seen_seq: seq,
                    });

                    self.history
                        .enemy_composition
                        .sort_by_key(|record| (record.team.0, record.unit_type as u8));

                    self.history
                        .enemy_composition
                        .iter_mut()
                        .find(|record| record.team == team && record.unit_type == unit_type)
                        .expect("the record was just inserted")
                }
            };

            record.seen = record.seen.saturating_add(added);
            record.last_seen_seq = seq;

            if added > 0 && self.previous.is_some() {
                grown.push(*record);
            }
        }

        // Deterministic order: the keys were iterated sorted.
        for record in grown {
            out.push(AiVisibleEvent::EnemyCompositionAggregate {
                seq,
                unit_type: record.unit_type,
                team: record.team,
                seen: record.seen,
                last_seen_seq: record.last_seen_seq,
            });
        }
    }
}

/// One own unit of the previous observation (the fields the diff needs).
#[derive(Debug, Clone, Copy)]
pub(crate) struct OwnUnitSample {
    unit: u16,
    unit_type: UnitType,
    grid: Point,
    hits: u16,
    disabled_turns: u8,
}

pub(crate) fn own_sample(unit: &ViewUnit) -> (u16, OwnUnitSample) {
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
