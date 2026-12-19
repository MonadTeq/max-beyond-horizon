//! The value function of the driver (`ai-memory-architecture.md` §1.3/§3,
//! `playact-adoption.md` §5).
//!
//! `V(c) = Σ w_i · F_i(c)` over the integer features of a cell (threat, resource,
//! proximity, front and connectivity), the target action value `P(t)`, and the lazy
//! [`ValueField`] cache of `V(c)`. The weights are static profile data
//! ([`crate::bt::profile::StrategyProfile`] and [`crate::strategy::StrategySettings`]),
//! never a live learner; the cache lives on the driver's blackboard, outside the
//! simulation snapshot and the CRC.
//!
//! `ValueWeights` is one block because the same weight serves every purpose over the
//! same raw feature vector (`ai-memory-architecture.md` §3.1): the mine site evaluates
//! the resource/proximity/threat/flat terms (`E_mine`), the building site the
//! connectivity/proximity/threat terms (`E_build`), and the generic cell value all
//! five. The default block reproduces the former `scoring.rs` constants bit-for-bit.

use std::collections::BTreeMap;

use max_core::enums::UnitType;
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::observer::{PlayerView, ViewEnemyUnit, ViewUnit};
use max_core::unit::UnitId;

use crate::bt::heuristics;

use super::state::AiBlackboardState;
use super::{AiBlackboard, ThreatMap};

/// Raw integer features `F_i(c)` of one cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValueFeatures {
    /// `F_threat(c) = T(c)` — the accumulated threat field at the cell.
    pub threat: i32,
    /// `F_resource(c) = Ore(c)` — the resource sum of the 4×4 window.
    pub resource: i32,
    /// `F_proximity(c) = d∞(c, hub)` — the Chebyshev distance to the team hub.
    pub proximity: i32,
    /// `F_front(c) = d∞(c, nearest anchor)` — the distance to the nearest enemy cell
    /// (`0` when no enemy is visible).
    pub front: i32,
    /// `F_conn(c) = Connectivity(c)` — the ring-1 own-building share × 10.
    pub connectivity: i32,
    /// `Flat(c)` — the footprint is land and free of units (the mining-site
    /// feasibility term; not part of the five-feature cell value).
    pub flat: bool,
}

/// The raw features of the target action value `P(t)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetFeatures {
    /// The oracle priority term (armed/one-shot/key facility).
    pub priority: i32,
    /// `Worth(t)` of the target type.
    pub worth: i32,
    /// The normalized Chebyshev distance term, capped at `0x200`.
    pub distance_term: i32,
    /// The remaining-durability term `(hits − projected)·16 / hits`.
    pub damage_term: i32,
    /// The raw Chebyshev distance the score was computed at.
    pub distance: i16,
}

/// The score `P(t)` of one target for one attacker (`scoring.rs` §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetScore {
    /// `P(t)` — higher is better.
    pub score: i32,
    /// The Chebyshev distance the score was computed at.
    pub distance: i16,
}

/// The weights of the value function — static profile data.
///
/// The cell features carry their sign in the weight (`threat = -SITE_WEIGHT_THREAT`,
/// `proximity = -SITE_WEIGHT_HUB`, `flat = -MINE_WEIGHT_FLAT`); the target terms are
/// signed the same way (`target_distance = -TARGET_WEIGHT_DISTANCE`). The defaults
/// reproduce the former constants bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueWeights {
    /// `w` of `F_threat(c)`.
    pub threat: i32,
    /// `w` of `F_resource(c)`.
    pub resource: i32,
    /// `w` of `F_proximity(c)`.
    pub proximity: i32,
    /// `w` of `F_front(c)`.
    pub front: i32,
    /// `w` of `F_conn(c)`.
    pub connectivity: i32,
    /// `w` of the unusable-site term `(1 − Flat(c))`.
    pub flat: i32,
    /// `w` of the target priority term.
    pub target_priority: i32,
    /// `w` of `Worth(t)`.
    pub target_worth: i32,
    /// `w` of the normalized distance term.
    pub target_distance: i32,
    /// `w` of the remaining-durability term.
    pub target_damage: i32,
}

impl ValueWeights {
    /// The default block: the former `scoring.rs` constants
    /// (`MINE_WEIGHT_ORE`, `SITE_WEIGHT_HUB`, `SITE_WEIGHT_THREAT`,
    /// `MINE_WEIGHT_FLAT`, `BUILD_WEIGHT_CONNECTIVITY`, `TARGET_WEIGHT_*`).
    pub const DEFAULT: Self = Self {
        threat: -2,
        resource: 1,
        proximity: -4,
        front: 0,
        connectivity: 8,
        flat: -24,
        target_priority: 3,
        target_worth: 2,
        target_distance: -4,
        target_damage: -2,
    };

    /// `V(c)` — all five cell features.
    pub const fn value(&self, features: &ValueFeatures) -> i32 {
        self.threat * features.threat
            + self.resource * features.resource
            + self.proximity * features.proximity
            + self.front * features.front
            + self.connectivity * features.connectivity
    }

    /// `E_mine(c)` — the mining-site weighting (threat, resource, proximity, flat).
    pub const fn mine_value(&self, features: &ValueFeatures) -> i32 {
        let unusable = if features.flat { 0 } else { 1 };

        self.threat * features.threat
            + self.resource * features.resource
            + self.proximity * features.proximity
            + self.flat * unusable
    }

    /// `E_build(c)` — the building-site weighting (threat, proximity, connectivity).
    pub const fn build_value(&self, features: &ValueFeatures) -> i32 {
        self.threat * features.threat
            + self.proximity * features.proximity
            + self.connectivity * features.connectivity
    }

    /// `P(t)` — the target action value.
    pub const fn action_value(&self, features: &TargetFeatures) -> TargetScore {
        TargetScore {
            score: self.target_priority * features.priority
                + self.target_worth * features.worth
                + self.target_distance * features.distance_term
                + self.target_damage * features.damage_term,
            distance: features.distance,
        }
    }
}

impl Default for ValueWeights {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One cached feature component set of a cell; each component is filled lazily so
/// the site scans pay only for the features they read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CachedFeatures {
    threat: Option<i32>,
    resource: Option<i32>,
    proximity: Option<i32>,
    front: Option<i32>,
    connectivity: Option<i32>,
    flat: Option<bool>,
}

/// The lazy cache of `V(c)` and of the raw features per cell.
///
/// A cell is evaluated on first use; a repeated lookup in the same observation is a
/// table read. The cache is invalidated when the observation changes (`serial`) and
/// the cached values when the weights change; the features survive a weight change
/// because they do not depend on the weights. All arithmetic is integer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueField {
    /// The cached `V(c)` per evaluated cell, keyed by the map index
    /// (`y * MAP_WIDTH + x`).
    pub cells: BTreeMap<usize, i32>,
    /// The raw feature components per evaluated cell (weights-independent).
    features: BTreeMap<usize, CachedFeatures>,
    /// The weights that produced [`Self::cells`].
    pub weights: ValueWeights,
    /// The observation sequence of the cache (diagnostics; `0` before the first
    /// observation).
    pub serial: u64,
    /// The team hub of the cached observation (weights-independent).
    hub: Option<Point>,
}

/// The map index of an in-bounds cell.
fn cell_index(cell: Point) -> Option<usize> {
    if cell.x < 0 || cell.y < 0 || cell.x >= MAP_WIDTH || cell.y >= MAP_HEIGHT {
        None
    } else {
        Some(cell.index())
    }
}

impl ValueField {
    /// A fresh cache for `weights` at observation `serial`.
    pub fn new(weights: ValueWeights, serial: u64) -> Self {
        Self {
            cells: BTreeMap::new(),
            features: BTreeMap::new(),
            weights,
            serial,
            hub: None,
        }
    }

    /// Drops every cached value and feature (a new observation).
    pub fn invalidate(&mut self, serial: u64) {
        self.cells.clear();
        self.features.clear();
        self.hub = None;
        self.serial = serial;
    }

    /// Replaces the weights; the cached `V(c)` values are recomputed on demand, the
    /// raw features stay valid.
    pub fn set_weights(&mut self, weights: ValueWeights, serial: u64) {
        if self.weights != weights {
            self.cells.clear();
            self.weights = weights;
        }

        self.serial = serial;
    }

    /// The cached `V(c)` of a previously evaluated cell, if any.
    pub fn cached_value(&self, cell: Point) -> Option<i32> {
        cell_index(cell).and_then(|index| self.cells.get(&index).copied())
    }

    fn cached(&mut self, cell: Point) -> Option<&mut CachedFeatures> {
        let index = cell_index(cell)?;

        Some(self.features.entry(index).or_default())
    }

    fn hub_of(&mut self, view: &PlayerView) -> Point {
        if let Some(hub) = self.hub {
            return hub;
        }

        let hub = heuristics::hub(view);

        self.hub = Some(hub);

        hub
    }

    /// `F_threat(c)` — the threat field at the cell (cached).
    pub fn threat_at(&mut self, threat: &ThreatMap, cell: Point) -> i32 {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.threat {
                return value;
            }

            let value = threat.damage_at(cell);

            cached.threat = Some(value);

            return value;
        }

        threat.damage_at(cell)
    }

    /// `F_resource(c)` — the 4×4 window resource sum (cached).
    pub fn resource_at(&mut self, view: &PlayerView, cell: Point) -> i32 {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.resource {
                return value;
            }
        }

        let value = heuristics::ore_window(view, cell);

        if let Some(cached) = self.cached(cell) {
            cached.resource = Some(value);
        }

        value
    }

    /// `F_proximity(c)` — the Chebyshev distance to the team hub (cached).
    pub fn proximity_at(&mut self, view: &PlayerView, cell: Point) -> i32 {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.proximity {
                return value;
            }
        }

        let hub = self.hub_of(view);
        let value = i32::from(super::chebyshev(cell, hub));

        if let Some(cached) = self.cached(cell) {
            cached.proximity = Some(value);
        }

        value
    }

    /// `F_front(c)` — the Chebyshev distance to the nearest enemy cell (cached).
    pub fn front_at(&mut self, threat: &ThreatMap, cell: Point) -> i32 {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.front {
                return value;
            }
        }

        let value = threat
            .nearest_enemy(cell)
            .map_or(0, |enemy| i32::from(super::chebyshev(cell, enemy)));

        if let Some(cached) = self.cached(cell) {
            cached.front = Some(value);
        }

        value
    }

    /// `F_conn(c)` — the ring-1 own-building connectivity (cached).
    pub fn connectivity_at(&mut self, view: &PlayerView, cell: Point) -> i32 {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.connectivity {
                return value;
            }
        }

        let value = heuristics::connectivity(view, cell);

        if let Some(cached) = self.cached(cell) {
            cached.connectivity = Some(value);
        }

        value
    }

    /// `Flat(c)` — the 1×1 footprint is land and free of units (cached).
    pub fn flat_at(&mut self, view: &PlayerView, cell: Point) -> bool {
        if let Some(cached) = self.cached(cell) {
            if let Some(value) = cached.flat {
                return value;
            }
        }

        let value = heuristics::flat_site(view, cell, 1, None);

        if let Some(cached) = self.cached(cell) {
            cached.flat = Some(value);
        }

        value
    }

    /// The full feature vector of `cell`, filling the missing components lazily.
    pub fn features_at(
        &mut self,
        view: &PlayerView,
        threat: &ThreatMap,
        cell: Point,
    ) -> ValueFeatures {
        ValueFeatures {
            threat: self.threat_at(threat, cell),
            resource: self.resource_at(view, cell),
            proximity: self.proximity_at(view, cell),
            front: self.front_at(threat, cell),
            connectivity: self.connectivity_at(view, cell),
            flat: self.flat_at(view, cell),
        }
    }

    /// `V(c)` under the active weights, evaluated and cached on first use.
    pub fn value_at(&mut self, view: &PlayerView, threat: &ThreatMap, cell: Point) -> i32 {
        if let Some(value) = self.cached_value(cell) {
            return value;
        }

        let features = self.features_at(view, threat, cell);
        let value = self.weights.value(&features);

        if let Some(index) = cell_index(cell) {
            self.cells.insert(index, value);
        }

        value
    }
}

impl AiBlackboard {
    /// The static value-function weights of the active profile
    /// (`ai-memory-architecture.md` §3.2). The tree's scoring reads these, never a
    /// hard-coded constant.
    pub fn value_weights(&self) -> ValueWeights {
        *self.state(&AiBlackboardState::VALUE_WEIGHTS)
    }

    /// Replaces the active value weights (a strategy switch, a settings override).
    /// The cached `V(c)` values are dropped when the block actually changes.
    pub fn set_value_weights(&mut self, weights: ValueWeights) {
        if self.value_weights() == weights {
            return;
        }

        self.board.set(&AiBlackboardState::VALUE_WEIGHTS, weights);

        let seq = self.seq();
        self.state_mut(&AiBlackboardState::VALUE_FIELD)
            .set_weights(weights, seq);
    }

    /// The lazy value-field cache of the current observation (diagnostics/tests).
    pub fn value_field(&self) -> &ValueField {
        self.state(&AiBlackboardState::VALUE_FIELD)
    }

    /// Takes the value-field cache out of the state, runs `run` against the current
    /// view/threat, and puts the cache back. Borrowing the cache as a local value lets
    /// the tree mutate it while the view is borrowed immutably.
    fn with_value<R>(
        &mut self,
        run: impl FnOnce(&PlayerView, &ThreatMap, &mut ValueField) -> R,
    ) -> Option<R> {
        let mut field = std::mem::take(self.state_mut(&AiBlackboardState::VALUE_FIELD));
        let result = self.view().map(|view| {
            let threat = self.state(&AiBlackboardState::THREAT_MAP);

            run(view, threat, &mut field)
        });
        *self.state_mut(&AiBlackboardState::VALUE_FIELD) = field;

        result
    }

    /// `V(c)` — the cached cell value under the active weights
    /// (`ai-memory-architecture.md` §1.3).
    pub fn value_at(&mut self, cell: Point) -> i32 {
        self.with_value(|view, threat, field| field.value_at(view, threat, cell))
            .unwrap_or(0)
    }

    /// The raw feature vector `F(c)` of a cell (lazy cache).
    pub fn cell_features(&mut self, cell: Point) -> Option<ValueFeatures> {
        self.with_value(|view, threat, field| field.features_at(view, threat, cell))
    }

    /// `P(t)` — the action value of `attacker` against a visible enemy, with the
    /// attacker's own burst as the projected damage.
    pub fn action_value(&self, attacker: &ViewUnit, target: &ViewEnemyUnit) -> TargetScore {
        self.action_value_with_damage(attacker, target, heuristics::damage(attacker.unit_type))
    }

    /// `P(t)` — the action value of `attacker` against a visible enemy with an
    /// explicit projected group damage (`TaskKillUnit::UpdateDemand`).
    pub fn action_value_with_damage(
        &self,
        attacker: &ViewUnit,
        target: &ViewEnemyUnit,
        projected_damage: i32,
    ) -> TargetScore {
        let target_hits = target
            .hits
            .map(i32::from)
            .unwrap_or_else(|| heuristics::hits(target.unit_type));

        self.target_value(
            attacker,
            target.unit_type,
            target.grid,
            target_hits,
            projected_damage,
        )
    }

    /// `P(t)` — the action value for one attacker and one target description
    /// (a remembered target has no [`ViewEnemyUnit`]).
    pub fn target_value(
        &self,
        attacker: &ViewUnit,
        target_type: UnitType,
        target_cell: Point,
        target_hits: i32,
        projected_damage: i32,
    ) -> TargetScore {
        let features = heuristics::target_features(
            attacker,
            target_type,
            target_cell,
            target_hits,
            projected_damage,
        );

        self.value_weights().action_value(&features)
    }

    /// The best mine site under the active weights (a lazy value-field scan).
    pub fn best_mine_site_for(
        &mut self,
        keep: impl Fn(&Point) -> bool,
        ignore: Option<UnitId>,
    ) -> Option<Point> {
        self.with_value(|view, threat, field| {
            heuristics::best_mine_site_for_with(view, threat, keep, ignore, field)
        })
        .flatten()
    }

    /// The best building site under the active weights (a lazy value-field scan).
    pub fn best_build_site(
        &mut self,
        unit_type: UnitType,
        ignore: Option<UnitId>,
    ) -> Option<Point> {
        self.with_value(|view, threat, field| {
            heuristics::best_build_site_with(view, threat, unit_type, ignore, field)
        })
        .flatten()
    }

    /// `E_mine(c)` under the active weights for a site covering the builder (the
    /// covering-site comparison of `build_building`).
    pub fn mine_site_score_at(&mut self, corner: Point, ignore: Option<UnitId>) -> i32 {
        let weights = self.value_weights();

        self.with_value(|view, threat, field| {
            let features = ValueFeatures {
                threat: field.threat_at(threat, corner),
                resource: heuristics::footprint_ore(view, corner),
                proximity: field.proximity_at(view, corner),
                front: 0,
                connectivity: 0,
                flat: heuristics::flat_site(view, corner, 2, ignore),
            };

            weights.mine_value(&features)
        })
        .unwrap_or(0)
    }

    /// `E_build(c)` under the active weights (`build_building`'s covering site).
    pub fn build_site_score_at(&mut self, corner: Point) -> i32 {
        let weights = self.value_weights();

        self.with_value(|view, threat, field| {
            let features = ValueFeatures {
                threat: field.threat_at(threat, corner),
                resource: 0,
                proximity: field.proximity_at(view, corner),
                front: 0,
                connectivity: field.connectivity_at(view, corner),
                flat: true,
            };

            weights.build_value(&features)
        })
        .unwrap_or(0)
    }

    /// The best defense site under the active observation
    /// (`TaskManageBuildings::FindDefenseSite`). The committed construction plans
    /// of the current turn join the standing buildings and turrets, so the next
    /// turret spreads away from the one still being raised.
    pub fn best_defense_site(
        &mut self,
        unit_type: UnitType,
        ignore: Option<UnitId>,
    ) -> Option<Point> {
        let planned: Vec<(UnitType, Point)> = self
            .state(&AiBlackboardState::CONSTRUCTION_SITES)
            .values()
            .copied()
            .collect();

        self.with_value(|view, _threat, _field| {
            heuristics::best_defense_site_with(view, unit_type, ignore, &planned)
        })
        .flatten()
    }

    /// The value score of one site — the mining weighting for a `MiningStation`,
    /// the building weighting otherwise.
    pub fn site_score(&mut self, unit_type: UnitType, site: Point) -> i32 {
        if unit_type == UnitType::MiningStation {
            self.mine_site_score_at(site, None)
        } else {
            self.build_site_score_at(site)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features() -> ValueFeatures {
        ValueFeatures {
            threat: 7,
            resource: 19,
            proximity: 11,
            front: 5,
            connectivity: 3,
            flat: false,
        }
    }

    /// The default block reproduces the former `scoring.rs` formulas bit-for-bit.
    #[test]
    fn the_default_weights_reproduce_the_legacy_scores() {
        let weights = ValueWeights::DEFAULT;
        let f = features();

        assert_eq!(
            weights.value(&f),
            f.threat * weights.threat
                + f.resource * weights.resource
                + f.proximity * weights.proximity
                + f.front * weights.front
                + f.connectivity * weights.connectivity
        );
        assert_eq!(
            weights.mine_value(&f),
            super::super::super::heuristics::MINE_WEIGHT_ORE * f.resource
                - super::super::super::heuristics::SITE_WEIGHT_HUB * f.proximity
                - super::super::super::heuristics::SITE_WEIGHT_THREAT * f.threat
                - super::super::super::heuristics::MINE_WEIGHT_FLAT
        );
        assert_eq!(
            weights.build_value(&f),
            super::super::super::heuristics::BUILD_WEIGHT_CONNECTIVITY * f.connectivity
                - super::super::super::heuristics::SITE_WEIGHT_HUB * f.proximity
                - super::super::super::heuristics::SITE_WEIGHT_THREAT * f.threat
        );
    }

    /// A usable site carries no flat penalty; an unusable one pays the flat weight.
    #[test]
    fn the_flat_weight_only_penalizes_an_unusable_site() {
        let weights = ValueWeights::DEFAULT;
        let usable = ValueFeatures {
            flat: true,
            ..features()
        };
        let unusable = ValueFeatures {
            flat: false,
            ..features()
        };

        assert_eq!(
            weights.mine_value(&unusable) - weights.mine_value(&usable),
            -super::super::super::heuristics::MINE_WEIGHT_FLAT
        );
    }

    /// The target score is the former `P(t)` formula.
    #[test]
    fn the_default_target_weights_reproduce_the_legacy_score() {
        let weights = ValueWeights::DEFAULT;
        let target = TargetFeatures {
            priority: 96,
            worth: 5,
            distance_term: 37,
            damage_term: 9,
            distance: 6,
        };
        let score = weights.action_value(&target);

        assert_eq!(
            score.score,
            super::super::super::heuristics::TARGET_WEIGHT_PRIORITY * target.priority
                + super::super::super::heuristics::TARGET_WEIGHT_WORTH * target.worth
                - super::super::super::heuristics::TARGET_WEIGHT_DISTANCE * target.distance_term
                - super::super::super::heuristics::TARGET_WEIGHT_DAMAGE * target.damage_term
        );
        assert_eq!(score.distance, target.distance);
    }

    /// A weight change clears the cached values but keeps the raw features, and the
    /// next `V(c)` is computed under the new block.
    #[test]
    fn a_weight_change_invalidates_the_cached_values() {
        let mut field = ValueField::new(ValueWeights::DEFAULT, 1);
        let features = features();

        field.cells.insert(0, field.weights.value(&features));

        let changed = ValueWeights {
            threat: -9,
            ..ValueWeights::DEFAULT
        };

        field.set_weights(changed, 1);

        assert!(field.cells.is_empty(), "changed weights clear V(c)");
        assert_eq!(field.weights, changed);

        field.invalidate(2);

        assert_eq!(field.serial, 2);
        assert!(field.cells.is_empty());
    }
}
