//! The task arbiter of the goal layer
//! (`docs/ai/ai-goal-weight-architecture.md` §5, §6).
//!
//! The arbiter is the pure ranking layer between the event-mutated weights and the
//! behavior tree: every [`NeedKind`] receives an integer score
//! `weight + urgency`, and the deterministic maximum wins, ties by declaration order.
//! The three base-strategy needs are folded into that urgency:
//!
//! * [`NeedKind::Utilization`] — the raw-material stock above the 30 % reserve
//!   ([`MATERIAL_RESERVE_PERCENT`]) forces spending (§6.1);
//! * [`NeedKind::Scouting`] — only unscouted **land** frontier cells count, water and
//!   coast are excluded (§6.2);
//! * [`NeedKind::Integrity`] — the audit runs at both turn boundaries and reports the
//!   repair/connect/accelerate/clear findings (§6.3).
//!
//! Everything here is pure on `&AiBlackboard` and `&WeightState`, uses integer
//! arithmetic only and consumes no RNG. The optional weighted roll ([`roll_task`]) is
//! the only RNG consumer and is not used by the deterministic selection. The driver
//! wires the goal layer into its tick path (`tick_goal`); no function in this module
//! mutates the blackboard or emits a command. The `Defense` urgency is the sum of the
//! conjuncture layer's per-type defense weights plus the damaged own units
//! (`defense-conjuncture-strategy.md` §8.1), and its reason records the dominant
//! threat type.

use max_core::enums::{unit_flags, Surface, UnitType, VictoryType};
use max_core::geo::Point;
use max_core::observer::PlayerView;
use max_core::{base_unit_values, cargo_type_of, CargoType, ATTRIB_STORAGE};

use crate::bt::blackboard::chebyshev;
use crate::bt::tree::conditions;
use crate::bt::{heuristics, AiBlackboard, ThreatEntry};
use crate::conjuncture::{classify, defense_weights, dominant, ThreatType};
use crate::rng::DriverRng;
use crate::strategy::Geography;

use super::fold::event_delta;
use super::types::{
    Goal, NeedKind, NeedScores, NeedTask, TaskDecision, TaskReason, ThreatKind, ThreatTask,
    WeightState,
};

/// The reserve share of the raw-material capacity (§6.1). Above this share the
/// unspent stock raises the utilization urgency and the trees force spending.
pub const MATERIAL_RESERVE_PERCENT: i32 = 30;

/// How often the integrity audit runs (turns). Every turn at both boundaries (§6.3):
/// a destroyed pipeline must not wait for a cadence window to be repaired.
pub const INTEGRITY_AUDIT_CADENCE: i32 = 1;

/// The two turn boundaries at which the integrity audit runs (§6.3).
pub const INTEGRITY_AUDIT_PHASES: [AuditPhase; 2] = [AuditPhase::Begin, AuditPhase::End];

/// A turn boundary of the integrity audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditPhase {
    /// Start of the turn (before the tree tick).
    Begin,
    /// End of the turn (after the tree tick).
    End,
}

/// The urgency of one actionable integrity finding. A repair is the highest urgency,
/// then the connection, then the power acceleration, then the exit clear.
const INTEGRITY_REPAIR_URGENCY: i32 = 4;
const INTEGRITY_CONNECT_URGENCY: i32 = 3;
const INTEGRITY_ACCELERATE_URGENCY: i32 = 2;
const INTEGRITY_CLEAR_URGENCY: i32 = 1;

/// The urgency of an idle factory (the economy need wants it working).
const ECONOMY_IDLE_FACTORY_URGENCY: i32 = 1;
/// The urgency of a power shortage for the economy need.
const ECONOMY_POWER_SHORTAGE_URGENCY: i32 = 2;

/// The raw-material stock and capacity of the own economy (§6.1).
///
/// `stock` is the sum of the complex raw cargo and the own-unit raw storage; `capacity`
/// is the sum of the stationary raw-cargo buildings' `ATTRIB_STORAGE`. A zero capacity
/// (no storage building) is the CG-class gap of §6.1 and degrades the need to `0`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialAudit {
    /// Raw material held by the complexes plus the own-unit raw storage.
    pub stock: i32,
    /// Raw-material storage capacity of the stationary raw-cargo buildings.
    pub capacity: i32,
    /// `capacity * MATERIAL_RESERVE_PERCENT / 100` (integer, truncated).
    pub reserve: i32,
    /// `stock - reserve`, saturating at `0` (the utilization urgency).
    pub pressure: i32,
}

/// The findings of one integrity audit (§6.3).
///
/// `clear_rubble` stays `false` while `ViewMap` does not expose rubble cells: the
/// architecture records that as a CG-class gap and degrades the sub-finding to `0`
/// until an additive extension lands. `clear_exit` is the visible `factory_exit_blocked`
/// condition (a parked own unit closing a factory exit ring).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IntegrityFindings {
    /// An own unit was damaged this turn (the highest urgency).
    pub repair: bool,
    /// A detached station needs a connector/pipeline.
    pub connect: bool,
    /// A power shortage throttles production.
    pub accelerate: bool,
    /// A factory exit ring is blocked.
    pub clear_exit: bool,
    /// Rubble blocks a factory exit / build site (not exposed by `ViewMap` yet).
    pub clear_rubble: bool,
}

impl IntegrityFindings {
    /// The integer urgency of the findings, repair first.
    pub fn urgency(&self) -> i32 {
        let mut urgency: i32 = 0;

        if self.repair {
            urgency = urgency.saturating_add(INTEGRITY_REPAIR_URGENCY);
        }
        if self.connect {
            urgency = urgency.saturating_add(INTEGRITY_CONNECT_URGENCY);
        }
        if self.accelerate {
            urgency = urgency.saturating_add(INTEGRITY_ACCELERATE_URGENCY);
        }
        if self.clear_exit {
            urgency = urgency.saturating_add(INTEGRITY_CLEAR_URGENCY);
        }
        if self.clear_rubble {
            urgency = urgency.saturating_add(INTEGRITY_CLEAR_URGENCY);
        }

        urgency
    }

    /// Whether the audit found anything actionable.
    pub fn is_empty(&self) -> bool {
        !self.repair && !self.connect && !self.accelerate && !self.clear_exit && !self.clear_rubble
    }
}

/// The storage attribute of a type from the visible economy, with the static table as
/// the fallback (the `ViewEconomy::current_values`/`base_values` read).
fn storage_attribute(view: &PlayerView, unit_type: max_core::enums::UnitType) -> i32 {
    view.economy
        .current_values
        .get(unit_type as usize)
        .or_else(|| view.economy.base_values.get(unit_type as usize))
        .map_or_else(
            || base_unit_values(unit_type).get_attribute(ATTRIB_STORAGE),
            |values| values.get_attribute(ATTRIB_STORAGE),
        )
}

/// The material audit of the view (§6.1): `stock = complexes.raw + own-unit raw
/// storage`, `capacity = stationary raw-cargo ATTRIB_STORAGE`, and the reserve share.
pub fn material_audit(view: &PlayerView) -> MaterialAudit {
    let mut stock = 0i32;
    let mut capacity = 0i32;

    for complex in &view.economy.complexes {
        stock = stock.saturating_add(i32::from(complex.raw));
    }

    for unit in &view.own_units {
        if cargo_type_of(unit.unit_type) != CargoType::Raw {
            continue;
        }

        stock = stock.saturating_add(i32::from(unit.storage));

        if unit.flags & unit_flags::STATIONARY != 0 {
            capacity = capacity.saturating_add(storage_attribute(view, unit.unit_type));
        }
    }

    let stock = stock.max(0);
    let capacity = capacity.max(0);

    // Without a storage building the 30 % threshold is unknown: degrade to zero
    // instead of inventing a pressure (§6.1, the CG-class gap rule).
    if capacity == 0 {
        return MaterialAudit {
            stock,
            capacity,
            reserve: 0,
            pressure: 0,
        };
    }

    let reserve = capacity.saturating_mul(MATERIAL_RESERVE_PERCENT) / 100;
    let pressure = stock.saturating_sub(reserve).max(0);

    MaterialAudit {
        stock,
        capacity,
        reserve,
        pressure,
    }
}

/// The utilization urgency: how far the raw stock exceeds the 30 % reserve (§6.1).
pub fn material_pressure(view: &PlayerView) -> i32 {
    material_audit(view).pressure
}

/// Whether `cell` is a land frontier candidate: the `Surface::LAND` bit is set and
/// neither water nor coast is (the same land predicate the continent projection uses).
fn is_land_cell(surface: u8) -> bool {
    let sea = Surface::WATER.bits() | Surface::COAST.bits();

    surface & Surface::LAND.bits() != 0 && surface & sea == 0
}

/// Whether any 8-neighbour of `cell` is scouted.
fn has_scouted_neighbor(
    cell: Point,
    width: i32,
    height: i32,
    scouted: &impl Fn(Point) -> bool,
) -> bool {
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }

            let x = i32::from(cell.x) + dx;
            let y = i32::from(cell.y) + dy;

            if x < 0 || y < 0 || x >= width || y >= height {
                continue;
            }

            if scouted(Point::new(x as i16, y as i16)) {
                return true;
            }
        }
    }

    false
}

/// The number of unscouted land frontier cells of the view (§6.2): an unscouted land
/// cell (8-way) adjacent to a scouted cell. Water and coast cells are excluded from
/// the candidate set, not merely down-weighted.
pub fn land_frontier_count(view: &PlayerView, scouted: impl Fn(Point) -> bool) -> i32 {
    let width = i32::from(view.map.width);
    let height = i32::from(view.map.height);

    if width <= 0 || height <= 0 {
        return 0;
    }

    let cols = usize::try_from(width).unwrap_or(0);
    let rows = usize::try_from(height).unwrap_or(0);

    if view.map.surface.len() < rows.saturating_mul(cols) {
        return 0;
    }

    let mut count = 0i32;

    for y in 0..height {
        for x in 0..width {
            let cell = Point::new(x as i16, y as i16);
            let surface = view.map.surface[y as usize * cols + x as usize];

            if !is_land_cell(surface) || scouted(cell) {
                continue;
            }

            if has_scouted_neighbor(cell, width, height, &scouted) {
                count = count.saturating_add(1);
            }
        }
    }

    count
}

/// The scouting urgency of the blackboard: the count of unscouted land frontier cells
/// from the slot's own scan memory (`scouted`). Sea and coast cells never count.
///
/// The map-level gate is the [`Geography`] projection: a map without a viable
/// continent has no landmass a base could stand on, so its frontier is not worth a
/// reconnaissance task (§6.2).
pub fn scouting_urgency(blackboard: &AiBlackboard) -> i32 {
    let Some(view) = blackboard.view() else {
        return 0;
    };

    if Geography::from_view(Some(view)).viable_count() == 0 {
        return 0;
    }

    land_frontier_count(view, |cell| blackboard.is_scouted(cell))
}

/// The integrity audit at one turn boundary (§6.3).
///
/// The check reads the existing conditions (`damaged_own_unit`, `station_detached`,
/// `connector_needed`, `factory_exit_blocked`) and `ViewEconomy` (the power shortage),
/// not the map. The two boundaries run the same pure check; the phase is threaded so
/// the caller runs it at both (phase 5). `clear_rubble` stays `0` until `ViewMap`
/// exposes rubble cells (CG-class gap).
pub fn audit_integrity(blackboard: &AiBlackboard, _phase: AuditPhase) -> IntegrityFindings {
    if blackboard.view().is_none() {
        return IntegrityFindings::default();
    }

    IntegrityFindings {
        repair: conditions::damaged_own_unit(blackboard),
        connect: conditions::station_detached(blackboard)
            || conditions::connector_needed(blackboard),
        accelerate: conditions::power_shortage(blackboard),
        clear_exit: conditions::factory_exit_blocked(blackboard),
        clear_rubble: false,
    }
}

/// The ring pressure one threat entry exerts on `cell`: the entry's share of
/// `ThreatMap::damage_at(cell)`.
fn ring_pressure(entry: &ThreatEntry, cell: Point) -> i32 {
    let reach = i32::from(entry.reach);

    if reach <= 0 {
        return 0;
    }

    let distance = i32::from(chebyshev(entry.cell, cell));

    if distance > reach {
        return 0;
    }

    let weight = i32::try_from(entry.weight).unwrap_or(i32::MAX);

    weight.saturating_mul(reach - distance) / reach
}

/// The threat tasks of the visible enemies: `weight` is the ring weight `w(e)` and
/// `score` is its pressure on the team hub (the defense pressure).
pub fn collect_threat_tasks(blackboard: &AiBlackboard) -> Vec<ThreatTask> {
    if blackboard.view().is_none() {
        return Vec::new();
    }

    let hub = blackboard.hub();
    let threat = blackboard.threat_map();

    threat
        .entries()
        .iter()
        .map(|entry| ThreatTask {
            kind: ThreatKind::EnemySpotted,
            weight: i32::try_from(entry.weight).unwrap_or(i32::MAX),
            score: ring_pressure(entry, hub),
            cell: entry.cell,
        })
        .collect()
}

/// How many own units were damaged this turn (the defense and repair feature).
fn damaged_unit_count(blackboard: &AiBlackboard) -> i32 {
    blackboard.view().map_or(0, |view| {
        i32::try_from(
            view.own_units
                .iter()
                .filter(|unit| unit.damaged_this_turn)
                .count(),
        )
        .unwrap_or(i32::MAX)
    })
}

/// `P(t)` of the best visible target for the armed own units, and its anchor.
fn best_attack(blackboard: &AiBlackboard) -> (i32, Option<(Point, UnitType)>) {
    let Some(view) = blackboard.view() else {
        return (0, None);
    };

    let mut best = (0, None);

    for enemy in &view.visible_units {
        for unit in &view.own_units {
            if !heuristics::is_armed(unit) {
                continue;
            }

            let score = blackboard.action_value(unit, enemy).score;

            if score > best.0 {
                best = (score, Some((enemy.grid, enemy.unit_type)));
            }
        }
    }

    best
}

/// The economy urgency: idle factories and the power shortage.
fn economy_urgency(blackboard: &AiBlackboard) -> i32 {
    let idle = blackboard
        .own_producers()
        .iter()
        .filter(|producer| producer.build_list.is_empty())
        .count();
    let idle = i32::try_from(idle).unwrap_or(i32::MAX);

    if conditions::power_shortage(blackboard) {
        idle.saturating_add(ECONOMY_POWER_SHORTAGE_URGENCY)
    } else {
        idle.saturating_mul(ECONOMY_IDLE_FACTORY_URGENCY)
    }
}

/// The score urgency: the growth shortfall toward the `Score` goal's limit. A
/// `Duration` goal does not target the points, so its score urgency stays `0`.
fn score_urgency(blackboard: &AiBlackboard) -> i32 {
    let Some(view) = blackboard.view() else {
        return 0;
    };

    let goal = Goal::of_view(view);

    if goal.victory != VictoryType::Score {
        return 0;
    }

    let points = i32::try_from(view.economy.team_points).unwrap_or(i32::MAX);

    goal.limit.saturating_sub(points).max(0)
}

/// The per-kind urgency from the view features and the integrity audit.
struct ViewFeatures {
    urgencies: [i32; NeedKind::COUNT],
    reasons: [TaskReason; NeedKind::COUNT],
}

/// The latest journal event that raised `kind` above its base weight, if any.
fn event_reason(
    blackboard: &AiBlackboard,
    weight_state: &WeightState,
    kind: NeedKind,
) -> Option<TaskReason> {
    if weight_state.current.weight(kind) <= weight_state.base.weight(kind) {
        return None;
    }

    blackboard
        .journal()
        .iter()
        .rev()
        .find(|event| event_delta(event).weight(kind) > 0)
        .map(|event| TaskReason::Event { kind: event.kind() })
}

/// Computes every urgency and its explainability reason once.
fn view_features(
    blackboard: &AiBlackboard,
    phase: AuditPhase,
    weight_state: &WeightState,
) -> ViewFeatures {
    let mut urgencies = [0i32; NeedKind::COUNT];
    let mut reasons = [TaskReason::Goal; NeedKind::COUNT];

    // The Defense need is the sum of the four per-type countermeasure weights
    // (threat + pressure + counter-absence), plus the damaged own units
    // (`defense-conjuncture-strategy.md` §8.1). The 7-NeedKind table is unchanged.
    let weights = defense_weights(
        blackboard.threat_conjuncture(),
        &blackboard.per_type_pressure(),
        &blackboard.countermeasure_absent(),
    );
    let defense_pressure = weights
        .iter()
        .fold(0i32, |sum, weight| sum.saturating_add(*weight));
    let defense = defense_pressure.saturating_add(damaged_unit_count(blackboard));

    urgencies[NeedKind::Defense.index()] = defense;

    if defense_pressure > 0 {
        let cell = blackboard
            .threat_map()
            .nearest_enemy(blackboard.hub())
            .unwrap_or_else(|| blackboard.hub());

        reasons[NeedKind::Defense.index()] = TaskReason::Threat {
            cell,
            threat_type: dominant(&weights),
        };
    }

    let (attack, attack_target) = best_attack(blackboard);

    urgencies[NeedKind::Attack.index()] = attack;

    if let Some((cell, unit_type)) = attack_target {
        reasons[NeedKind::Attack.index()] = TaskReason::Threat {
            cell,
            // Structures are not a defense threat type; their attack anchor is a
            // ground target for the reason record.
            threat_type: classify(unit_type).unwrap_or(ThreatType::Ground),
        };
    }

    urgencies[NeedKind::Economy.index()] = economy_urgency(blackboard);
    urgencies[NeedKind::Scouting.index()] = scouting_urgency(blackboard);

    let pressure = blackboard.view().map_or(0, material_pressure);

    urgencies[NeedKind::Utilization.index()] = pressure;

    if pressure > 0 {
        reasons[NeedKind::Utilization.index()] = TaskReason::Audit;
    }

    let integrity = audit_integrity(blackboard, phase).urgency();

    urgencies[NeedKind::Integrity.index()] = integrity;

    if integrity > 0 {
        reasons[NeedKind::Integrity.index()] = TaskReason::Audit;
    }

    urgencies[NeedKind::Score.index()] = score_urgency(blackboard);

    // An event-raised weight explains a need whose urgency did not name a direct
    // anchor (audit or threat) itself.
    for kind in NeedKind::ALL {
        if reasons[kind.index()] == TaskReason::Goal {
            if let Some(reason) = event_reason(blackboard, weight_state, kind) {
                reasons[kind.index()] = reason;
            }
        }
    }

    ViewFeatures { urgencies, reasons }
}

/// The urgency of every need as a fixed array indexed by [`NeedKind::index`].
pub fn need_urgencies(blackboard: &AiBlackboard, phase: AuditPhase) -> [i32; NeedKind::COUNT] {
    view_features(blackboard, phase, blackboard.weight_state()).urgencies
}

/// The collected need tasks: weight from `WeightState.current`, urgency from the view
/// features, and the explainability reason (audit, threat, event or goal).
pub fn collect_need_tasks(
    weight_state: &WeightState,
    blackboard: &AiBlackboard,
    phase: AuditPhase,
) -> [NeedTask; NeedKind::COUNT] {
    let features = view_features(blackboard, phase, weight_state);

    std::array::from_fn(|index| {
        let kind = NeedKind::ALL[index];

        NeedTask {
            kind,
            weight: weight_state.current.weight(kind),
            score: features.urgencies[index],
            reason: features.reasons[index],
        }
    })
}

/// The score of every need from an explicit weight state and task list.
///
/// The weight is always the authoritative `WeightState.current`; the first task of a
/// kind supplies its urgency and reason. A kind without a task has urgency `0`.
pub fn need_scores(weight_state: &WeightState, tasks: &[NeedTask]) -> NeedScores {
    let mut scores = NeedScores::default();

    for kind in NeedKind::ALL {
        let urgency = tasks
            .iter()
            .find(|task| task.kind == kind)
            .map_or(0, |task| task.score);

        scores.set(
            kind,
            weight_state.current.weight(kind).saturating_add(urgency),
        );
    }

    scores
}

/// The deterministic maximum of a score table, ties by declaration order.
///
/// An all-zero or all-negative table still selects the first need (`Economy`), so the
/// arbiter always names a task.
pub fn select_kind(scores: &NeedScores) -> NeedKind {
    let mut best = NeedKind::ALL[0];
    let mut best_score = scores.score(best);

    for kind in NeedKind::ALL.into_iter().skip(1) {
        let score = scores.score(kind);

        if score > best_score {
            best = kind;
            best_score = score;
        }
    }

    best
}

/// The deterministic task decision: `argmax(weight + urgency)`, ties by declaration
/// order.
///
/// The decision anchors (`turn`, `seq`, `journal_seq`) are zero in this pure form;
/// [`decide_task`] fills them from the blackboard.
pub fn select_task(weight_state: &WeightState, tasks: &[NeedTask]) -> TaskDecision {
    let scores = need_scores(weight_state, tasks);
    let task = select_kind(&scores);
    let reason = tasks
        .iter()
        .find(|need| need.kind == task)
        .map_or(TaskReason::Goal, |need| need.reason);

    TaskDecision {
        scores,
        task,
        reason,
        turn: 0,
        seq: 0,
        journal_seq: 0,
    }
}

/// The full pure arbitration from the current blackboard: collects the tasks, selects
/// the deterministic maximum and fills the decision anchors from the snapshot.
///
/// No mutation: the caller (phase 5) remains the only writer of `current_task`.
pub fn decide_task(blackboard: &AiBlackboard, phase: AuditPhase) -> TaskDecision {
    let weight_state = blackboard.weight_state();
    let tasks = collect_need_tasks(weight_state, blackboard, phase);
    let mut decision = select_task(weight_state, &tasks);

    decision.turn = blackboard.view().map_or(0, |view| view.phase.turn_counter);
    decision.seq = blackboard.seq();
    decision.journal_seq = blackboard.journal_serial();

    decision
}

/// The score table of the current blackboard (`weight + urgency`).
pub fn score_tasks(blackboard: &AiBlackboard) -> NeedScores {
    let features = view_features(blackboard, AuditPhase::Begin, blackboard.weight_state());
    let mut scores = NeedScores::default();

    for kind in NeedKind::ALL {
        scores.set(
            kind,
            blackboard
                .need_weight(kind)
                .saturating_add(features.urgencies[kind.index()]),
        );
    }

    scores
}

/// The optional weighted roll over the driver RNG (`roll_strategy` analog, off by
/// default; the deterministic selection never calls it).
///
/// A non-positive score never wins; with no positive score the deterministic maximum
/// is returned without consuming a draw.
pub fn roll_task(rng: &mut DriverRng, scores: &NeedScores) -> NeedKind {
    let mut total = 0i64;

    for kind in NeedKind::ALL {
        let score = i64::from(scores.score(kind));

        if score > 0 {
            total = total.saturating_add(score);
        }
    }

    if total <= 0 {
        return select_kind(scores);
    }

    let bound = u32::try_from(total).unwrap_or(u32::MAX);
    let mut roll = i64::from(rng.below(bound)) + 1;

    for kind in NeedKind::ALL {
        let score = i64::from(scores.score(kind));

        if score <= 0 {
            continue;
        }
        if roll <= score {
            return kind;
        }

        roll -= score;
    }

    // Unreachable while `total` is the sum of the positive scores; the deterministic
    // maximum is the safe repair.
    select_kind(scores)
}
