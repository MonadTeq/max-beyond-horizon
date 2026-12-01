//! A small behavior-tree engine — the reference driver's decision machine
//! (`ai-plugin-design.md` §4.6.8).
//!
//! The design fixes the **contract** (`PlayerDriver`: synchronous poll, observation in,
//! commands out) and leaves the engine to the adapter (`N3`). The reference driver uses
//! a minimal hand-written tree instead of `bonsai-bt`/`bevy_behavior`/`ai_behavior`
//! (§4.6.8: those bring dependencies and hidden runtimes):
//!
//! * no background executor, no scheduler, no clock — a tick is a pure function of the
//!   blackboard;
//! * every node swallows one operation from [`OperationBudget`]; a tree that exceeds
//!   `max_operations` aborts the tick instead of spinning (§4.6.7 self-protection);
//! * the tree is **data**: the demo strategy is a value built by
//!   [`crate::bt::reference_tree`], and a different strategy is a different value, not
//!   different code.
//!
//! `W` = [`AiBlackboard`], `C` = [`max_core::input::Command`], exactly the playact
//! shape the design recommends: a tick reacts to the events/phases of the blackboard and
//! writes commands into its outbox.

use max_core::enums::{unit_flags, UnitOrder, UnitOrderState};
use max_core::geo::Point;
use max_core::observer::{AiVisibleEventKind, ViewEnemyUnit, ViewPhaseKind, ViewUnit};
use max_core::order_build::{move_order_from_source, order_from_source, OrderSource};
use max_core::unit::UnitId;
use max_core::{MAP_HEIGHT, MAP_WIDTH};

use super::blackboard::AiBlackboard;

/// Result of ticking one node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtStatus {
    /// The node accomplished its goal.
    Success,
    /// The node cannot act on the current blackboard.
    Failure,
    /// The node is still working (used by composite nodes to stop a selector).
    Running,
}

/// The per-tick operation budget (§4.6.7: the tree's own limit, not the API's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationBudget {
    remaining: u32,
    peak: u32,
}

impl OperationBudget {
    /// A budget of `operations` node visits.
    pub fn new(operations: u32) -> Self {
        let operations = operations.max(1);

        Self {
            remaining: operations,
            peak: operations,
        }
    }

    /// Spends one operation; `false` when the budget is exhausted.
    pub fn spend(&mut self) -> bool {
        if self.remaining == 0 {
            return false;
        }

        self.remaining -= 1;

        true
    }

    /// Operations left.
    pub const fn remaining(&self) -> u32 {
        self.remaining
    }

    /// Operations the budget started with.
    pub const fn peak(&self) -> u32 {
        self.peak
    }

    /// How many operations the tick actually spent.
    pub const fn spent(&self) -> u32 {
        self.peak - self.remaining
    }
}

/// A leaf that inspects the blackboard without writing orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// Always succeeds (a structural `Succeed` marker).
    Always,
    /// The announced phase is `phase`.
    PhaseIs(ViewPhaseKind),
    /// At least one enemy unit is visible.
    EnemyVisible,
    /// No enemy unit is visible.
    NoEnemyVisible,
    /// A visible enemy stands within `radius` (Chebyshev) of an own mobile unit.
    ThreatNearOwnUnit {
        /// Chebyshev radius in cells.
        radius: i16,
    },
    /// The journal holds an event of `kind`.
    EventInJournal(AiVisibleEventKind),
    /// An own unit is damaged and can still move.
    DamagedOwnUnit,
    /// The slot owns at least one military unit (an armed mobile unit, `ammo > 0`).
    OwnArmyAtLeastOne,
}

/// A leaf that writes commands into the blackboard's outbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Pulls own mobile units out of the reach of a close enemy (§4.6.8 "отход при угрозе").
    RetreatFromThreat {
        /// Chebyshev radius that counts as "close".
        radius: i16,
        /// Cells to step away.
        steps: i16,
    },
    /// Attacks the nearest visible enemy with every armed unit in range.
    AttackNearestEnemy {
        /// Chebyshev range of the engagement.
        max_range: i16,
    },
    /// Sends the nearest idle mobile unit to the nearest visible resource
    /// (§4.6.8 "scout к ближайшему видимому ресурсу").
    ScoutNearestResource,
    /// Keeps the current orders (nothing to do).
    HoldPosition,
    /// Requests the end of the turn.
    EndTurn,
}

/// One node of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Ticks the children in order; the first `Success`/`Running` wins.
    Selector(Vec<Node>),
    /// Ticks the children in order; the first `Failure`/`Running` wins.
    Sequence(Vec<Node>),
    /// Succeeds when the child fails and vice versa.
    Invert(Box<Node>),
    /// Ticks the child and succeeds regardless of its result.
    AlwaysSucceed(Box<Node>),
    /// A blackboard condition.
    Condition(Condition),
    /// A blackboard action.
    Action(Action),
}

impl Node {
    /// Ticks the node: writes at most one command batch into the blackboard.
    pub fn tick(&self, blackboard: &mut AiBlackboard, budget: &mut OperationBudget) -> BtStatus {
        if !budget.spend() {
            blackboard.mark_budget_exhausted();

            return BtStatus::Failure;
        }

        match self {
            Self::Selector(children) => {
                for child in children {
                    match child.tick(blackboard, budget) {
                        BtStatus::Failure => {}
                        status => return status,
                    }
                }

                BtStatus::Failure
            }
            Self::Sequence(children) => {
                for child in children {
                    match child.tick(blackboard, budget) {
                        BtStatus::Success => {}
                        status => return status,
                    }
                }

                BtStatus::Success
            }
            Self::Invert(child) => match child.tick(blackboard, budget) {
                BtStatus::Success => BtStatus::Failure,
                BtStatus::Failure => BtStatus::Success,
                BtStatus::Running => BtStatus::Running,
            },
            Self::AlwaysSucceed(child) => {
                let _ = child.tick(blackboard, budget);

                BtStatus::Success
            }
            Self::Condition(condition) => {
                if evaluate(*condition, blackboard) {
                    BtStatus::Success
                } else {
                    BtStatus::Failure
                }
            }
            Self::Action(action) => execute(*action, blackboard),
        }
    }
}

/// Evaluates a condition against the blackboard.
pub fn evaluate(condition: Condition, blackboard: &AiBlackboard) -> bool {
    match condition {
        Condition::Always => true,
        Condition::PhaseIs(phase) => blackboard.phase() == phase,
        Condition::EnemyVisible => !blackboard.visible_enemies().is_empty(),
        Condition::NoEnemyVisible => blackboard.visible_enemies().is_empty(),
        Condition::ThreatNearOwnUnit { radius } => {
            let threat = blackboard.threat_map();

            blackboard
                .own_mobile_units()
                .iter()
                .any(|unit| threat.threat_at(unit.grid, radius).is_some())
        }
        Condition::EventInJournal(kind) => blackboard.has_event(kind),
        Condition::DamagedOwnUnit => blackboard
            .view()
            .map(|view| view.own_units.iter().any(|unit| unit.damaged_this_turn))
            .unwrap_or(false),
        Condition::OwnArmyAtLeastOne => blackboard
            .own_mobile_units()
            .iter()
            .any(|unit| unit.ammo > 0),
    }
}

/// Runs an action; `Success` means "orders were produced" (except [`Action::HoldPosition`]
/// and [`Action::EndTurn`], which succeed without orders by design).
pub fn execute(action: Action, blackboard: &mut AiBlackboard) -> BtStatus {
    match action {
        Action::RetreatFromThreat { radius, steps } => retreat(blackboard, radius, steps),
        Action::AttackNearestEnemy { max_range } => attack(blackboard, max_range),
        Action::ScoutNearestResource => scout(blackboard),
        Action::HoldPosition => BtStatus::Success,
        Action::EndTurn => {
            blackboard.request_end_turn();

            BtStatus::Success
        }
    }
}

/// Whether the unit already walks somewhere (a repeated order would reset its route).
fn is_moving(unit: &ViewUnit) -> bool {
    matches!(
        unit.orders,
        UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
    ) || unit.path_end.is_some()
}

/// `true` when the unit can receive a new movement/attack order this turn.
fn can_be_ordered(unit: &ViewUnit) -> bool {
    unit.hits > 0
        && unit.flags & unit_flags::STATIONARY == 0
        && !unit.in_transit
        && !is_moving(unit)
}

/// `true` when the tree already gave `unit` this exact intent in this turn.
///
/// The blackboard remembers the intents (`W` of the tree): a host that re-observes the
/// same snapshot on the next frame must not receive the same batch again, and in a real
/// match the unit answers with `ORDER_MOVE` only after the packet is applied.
fn already_issued(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    order: UnitOrder,
    destination: Point,
) -> bool {
    blackboard.issued(UnitId(unit.id)) == Some((order, destination))
}

/// [`Action::RetreatFromThreat`]: steps own units away from the closest visible enemy.
fn retreat(blackboard: &mut AiBlackboard, radius: i16, steps: i16) -> BtStatus {
    let threat = blackboard.threat_map();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();

    let mut produced = 0;

    for unit in units {
        if !can_be_ordered(&unit) {
            continue;
        }

        let Some((enemy, _)) = threat.threat_at(unit.grid, radius) else {
            continue;
        };

        let Some(destination) = retreat_cell(blackboard, unit.grid, enemy, steps) else {
            continue;
        };

        if already_issued(blackboard, &unit, UnitOrder::Move, destination) {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        if let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) {
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            produced += 1;
        }
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// The cell `steps` away from `enemy`, starting at `from` (clamped to the map).
///
/// The direction is the dominant axis **away** from the enemy; an exact tie picks the
/// driver's die (the only randomness of the reference tree, and the reason the RNG gate
/// is meaningful).
fn retreat_cell(
    blackboard: &mut AiBlackboard,
    from: Point,
    enemy: Point,
    steps: i16,
) -> Option<Point> {
    let dx = i64::from(from.x) - i64::from(enemy.x);
    let dy = i64::from(from.y) - i64::from(enemy.y);

    let (mut step_x, mut step_y) = if dx.abs() == dy.abs() {
        // Exact diagonal: one axis is chosen by the driver's own dice.
        match blackboard.rng_mut().choose_index(2) {
            Some(0) => (dx.signum(), 0),
            Some(_) => (0, dy.signum()),
            None => (0, 0),
        }
    } else if dx.abs() > dy.abs() {
        (dx.signum(), 0)
    } else {
        (0, dy.signum())
    };

    if step_x == 0 && step_y == 0 {
        return None;
    }

    let mut cell = from;
    let steps = steps.max(1);

    for _ in 0..steps {
        let candidate = Point::new(cell.x + step_x as i16, cell.y + step_y as i16);

        if candidate.x < 0
            || candidate.y < 0
            || candidate.x >= MAP_WIDTH
            || candidate.y >= MAP_HEIGHT
        {
            break;
        }

        cell = candidate;

        // Once one axis reaches the map edge, keep sliding along the other one.
        if (step_x < 0 && cell.x == 0) || (step_x > 0 && cell.x == MAP_WIDTH - 1) {
            step_x = 0;
        }
        if (step_y < 0 && cell.y == 0) || (step_y > 0 && cell.y == MAP_HEIGHT - 1) {
            step_y = 0;
        }
    }

    if cell == from {
        None
    } else {
        Some(cell)
    }
}

/// [`Action::AttackNearestEnemy`]: each armed unit in range attacks its nearest enemy.
fn attack(blackboard: &mut AiBlackboard, max_range: i16) -> BtStatus {
    let enemies: Vec<ViewEnemyUnit> = blackboard.visible_enemies().to_vec();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();

    let mut produced = 0;

    for unit in units {
        if !can_be_ordered(&unit) || unit.ammo == 0 {
            continue;
        }

        let Some(enemy) = nearest_enemy(&unit, &enemies, max_range) else {
            continue;
        };

        if unit.enemy_unit == Some(enemy.id) {
            continue;
        }

        if already_issued(blackboard, &unit, UnitOrder::MoveToAttack, enemy.grid) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = enemy.grid;
        source.fire_on = enemy.grid;
        source.enemy_unit = Some(UnitId(enemy.id));

        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::MoveToAttack,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::MoveToAttack, enemy.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// The nearest visible enemy within `max_range` (ties: lower id — the view's order).
fn nearest_enemy<'a>(
    unit: &ViewUnit,
    enemies: &'a [ViewEnemyUnit],
    max_range: i16,
) -> Option<&'a ViewEnemyUnit> {
    enemies
        .iter()
        .filter(|enemy| super::blackboard::chebyshev(unit.grid, enemy.grid) <= max_range)
        .min_by_key(|enemy| {
            (
                super::blackboard::chebyshev(unit.grid, enemy.grid),
                enemy.id,
            )
        })
}

/// [`Action::ScoutNearestResource`]: one idle mobile unit walks to the nearest visible
/// resource cell.
///
/// The **nearest** resource wins; equally near cells are the driver's die (RNG), so the
/// reference strategy exercises the seeded generator without touching the simulation's
/// one (§4.6.6).
fn scout(blackboard: &mut AiBlackboard) -> BtStatus {
    let Some(view) = blackboard.view() else {
        return BtStatus::Failure;
    };

    let resources: Vec<Point> = view
        .map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .map(|resource| Point::new(resource.x, resource.y))
        .collect();

    if resources.is_empty() {
        return BtStatus::Failure;
    }

    let unit = blackboard
        .own_mobile_units()
        .into_iter()
        .filter(|unit| can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return BtStatus::Failure;
    };

    // The nearest ring of resource cells: distance first, cell order second, the die last.
    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (super::blackboard::chebyshev(unit.grid, *cell), *cell))
        .collect();

    best.sort_by_key(|(distance, cell)| (*distance, cell.x, cell.y));

    let Some(first) = best.first().copied() else {
        return BtStatus::Failure;
    };
    let ring: Vec<Point> = best
        .iter()
        .filter(|(distance, _)| *distance == first.0)
        .map(|(_, cell)| *cell)
        .collect();

    let index = blackboard.rng_mut().choose_index(ring.len()).unwrap_or(0);
    let destination = ring[index];

    if destination == unit.grid {
        return BtStatus::Failure;
    }

    if already_issued(blackboard, &unit, UnitOrder::Move, destination) {
        return BtStatus::Failure;
    }

    let source = OrderSource::from_view(&unit);

    match move_order_from_source(&source, UnitId(unit.id), destination) {
        Some(command) => {
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

            BtStatus::Success
        }
        None => BtStatus::Failure,
    }
}
