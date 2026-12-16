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

use std::collections::BTreeSet;

use max_core::enums::{unit_flags, AiStrategy, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, Packet09TeamState, Packet10UpgradeUnitType};
use max_core::observer::{AiVisibleEventKind, ViewEnemyUnit, ViewPhaseKind, ViewUnit};
use max_core::order_build::{move_order_from_source, order_from_source, OrderSource};
use max_core::unit::UnitId;
use max_core::{UnitValues, MAP_HEIGHT, MAP_WIDTH};

use super::blackboard::{self, AiBlackboard};
use super::heuristics;
use super::profile::StrategyProfile;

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

// ---------------------------------------------------------------------------
// Shared helper predicates of the leaves
// ---------------------------------------------------------------------------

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

/// Cycle 6: a running attack whose target is gone.
///
/// [`is_moving`] deliberately keeps a `MoveToAttack` unit from being re-ordered (a new
/// packet would reset a live attack). The long soak showed the other case: the target
/// died or left the scan, the unit stays in `MoveToAttack` with no route and is never
/// ordered again — seven armed units parked for ninety rounds while the enemy rebuilt
/// out of sight. A `MoveToAttack` whose `enemy_unit` is no longer visible (or absent) is
/// stale: it cannot fire, so the advance/search branches may re-order it.
fn attack_order_is_stale(blackboard: &AiBlackboard, unit: &ViewUnit) -> bool {
    if unit.orders != UnitOrder::MoveToAttack || unit.in_transit {
        return false;
    }

    let Some(target) = unit.enemy_unit else {
        return true;
    };

    let Some(view) = blackboard.view() else {
        return false;
    };

    let Some(enemy) = view.visible_units.iter().find(|enemy| enemy.id == target) else {
        // The target died or left the scan: the order can never fire again.
        return true;
    };

    // A visible target that is out of weapon reach and has no route: the order machine
    // is not advancing (a live attack is in range and fires, or has a path). The engine
    // tests reach with a Euclidean circle, so this test does too.
    let reach = heuristics::reach(unit.unit_type).max(1);
    let dx = i32::from(enemy.grid.x) - i32::from(unit.grid.x);
    let dy = i32::from(enemy.grid.y) - i32::from(unit.grid.y);

    unit.path_end.is_none() && dx * dx + dy * dy > i32::from(reach) * i32::from(reach)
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

/// Cycle 6: the unit already received a `Move` **this turn**.
///
/// The per-destination [`already_issued`] idempotence is not enough for a standoff
/// ring: as neighbours fill the ring, the best cell changes every tick and the group
/// re-issues a one-cell `Move` forever instead of closing the turn (the soak's
/// full-window turns). A route already issued is kept for the turn; the next turn sees
/// the new positions.
fn move_issued_this_turn(blackboard: &AiBlackboard, unit: &ViewUnit) -> bool {
    matches!(
        blackboard.issued(UnitId(unit.id)),
        Some((UnitOrder::Move, _))
    )
}

/// Own armed mobile units, ascending id (the view order).
///
/// A unit **held in a container** (a produced unit still inside its factory, a passenger)
/// is not on the map: it must be released first, so the combat branches never order it —
/// the fog search would otherwise march a stored unit out of its factory instead of
/// letting `FinishedWorkReady` release it.
fn armed_units(blackboard: &AiBlackboard) -> Vec<ViewUnit> {
    blackboard
        .own_mobile_units()
        .into_iter()
        .filter(|unit| heuristics::is_armed(unit))
        .filter(|unit| unit.parent_unit.is_none() && unit.state != UnitOrderState::Store)
        .cloned()
        .collect()
}

/// Constructions waiting for their exit order: a factory holding a produced unit, or a
/// mobile builder standing on a completed site.
fn finished_work(blackboard: &AiBlackboard) -> Vec<ViewUnit> {
    blackboard
        .own_units()
        .iter()
        .filter(|unit| heuristics::is_builder(unit) || heuristics::is_producer(unit))
        .filter(|unit| unit.orders == UnitOrder::Build && unit.state == UnitOrderState::UnitReady)
        .cloned()
        .collect()
}

/// Factories with an empty queue whose complex can pay for a unit.
fn factories_needing_units(blackboard: &AiBlackboard) -> Vec<ViewUnit> {
    blackboard
        .own_producers()
        .into_iter()
        .filter(|factory| {
            factory.build_list.is_empty()
                && factory.parent_unit.is_none()
                && factory.orders != UnitOrder::Build
        })
        .filter(|factory| {
            blackboard.complex_of(factory).is_some_and(|complex| {
                complex.raw > FACTORY_MATERIAL_FLOOR && complex.fuel > FACTORY_MATERIAL_FLOOR
            })
        })
        .cloned()
        .collect()
}

/// Resource cells no own mine covers yet, in cell order (deterministic).
fn unmined_resources(blackboard: &AiBlackboard) -> Vec<Point> {
    let Some(view) = blackboard.view() else {
        return Vec::new();
    };

    let mines: Vec<ViewUnit> = blackboard.own_mines().into_iter().cloned().collect();
    let mut cells: Vec<Point> = view
        .map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .map(|resource| Point::new(resource.x, resource.y))
        .filter(|cell| {
            !mines
                .iter()
                .any(|mine| heuristics::mine_covers(mine, *cell))
        })
        .collect();

    cells.sort_by_key(|cell| (cell.x, cell.y));
    cells.dedup();

    cells
}

/// The factory branches of one profile: the shared `LIGHTPLT` → `LANDPLT`
/// bootstrap (`taskmanagebuildings.cpp:1015-1021`) followed by the strategy's
/// plant expansion (`:1071-1142`).
///
/// The first `AIRPLT`/`SHIPYARD`/`TRAINHAL` is unconditional; the expansion
/// demand is `floor(factory_count / 3)`, halved for `FastAttack` (divisor `6`),
/// and `Missiles` has no strategy plant arm. See
/// `docs/ai/build-strategy-oracle.md` §4 G1/G2.
pub(crate) fn factory_branches(profile: &StrategyProfile) -> Vec<Node> {
    let mut branches = Vec::new();

    for plant in [UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant] {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::BuildingCountBelow {
                unit_type: plant,
                count: 1,
            }),
            Node::Action(Action::BuildBuilding { unit_type: plant }),
        ]));
    }

    for plant in profile.plants {
        if matches!(
            plant,
            UnitType::AirUnitsPlant | UnitType::Shipyard | UnitType::TrainingHall
        ) {
            branches.push(Node::Sequence(vec![
                Node::Condition(Condition::BuildingCountBelow {
                    unit_type: *plant,
                    count: 1,
                }),
                Node::Action(Action::BuildBuilding { unit_type: *plant }),
            ]));
        }
    }

    let expansion_divisor = match profile.strategy {
        AiStrategy::Missiles | AiStrategy::Random => 0,
        AiStrategy::FastAttack => 6,
        _ => 3,
    };

    if expansion_divisor > 0 {
        for plant in profile.plants {
            branches.push(Node::Sequence(vec![
                Node::Condition(Condition::PlantExpansionBelow {
                    unit_type: *plant,
                    divisor: expansion_divisor,
                }),
                Node::Action(Action::BuildBuilding { unit_type: *plant }),
            ]));
        }
    }

    branches
}

// The `tree` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::bt::tree::*` paths are unchanged.
mod actions;
mod combat;
mod conditions;
mod construction;
mod economy;
mod endgame;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::actions::execute;
pub use self::actions::Action;
use self::combat::advance_on_enemy;
use self::combat::can_be_redirected;
use self::combat::engage_priority_target;
use self::combat::pick_advance;
use self::combat::pick_engagement;
use self::combat::standoff_cell;
use self::combat::within_weapon_reach;
pub use self::conditions::evaluate;
pub use self::conditions::Condition;
use self::construction::build_building;
use self::construction::release_finished_work;
use self::economy::allocate_mining;
use self::economy::allocation_differs;
use self::economy::buy_upgrade;
use self::economy::mine_allocations;
use self::economy::produce_unit;
use self::economy::scout_resources;
use self::economy::survey_resource;
pub use self::economy::MiningSplit;
pub use self::economy::UnitRole;
pub use self::economy::FACTORY_MATERIAL_FLOOR;
pub use self::economy::MINE_CAPACITY;
pub use self::economy::MINE_FUEL_GENERATOR_CAP;
pub use self::economy::MINE_FUEL_HEADROOM;
pub use self::economy::MINE_FUEL_PER_GENERATOR;
pub use self::economy::MINE_GOLD_REFINERY_SHARE;
pub use self::economy::MINE_GOLD_SHARE;
use self::endgame::finish_off;
use self::endgame::finish_target;
pub(crate) use self::factory_branches as profile_factory_branches;
