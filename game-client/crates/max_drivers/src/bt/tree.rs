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

use max_core::enums::{unit_flags, UnitOrder, UnitOrderState, UnitType};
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

/// A leaf that inspects the blackboard without writing orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// Always succeeds (a structural `Succeed` marker).
    Always,
    /// A compile-time-as-data switch: succeeds only when `enabled`.
    ///
    /// The tree is built per strategy profile, so a branch that belongs to one profile
    /// can be kept in the shared branch list and disabled here instead of splitting the
    /// builder into several arrays (the cycle-5 defensive-Engineer branch).
    Feature {
        /// Whether the branch is part of this profile.
        enabled: bool,
    },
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
    /// The slot owns **fewer** than `count` armed mobile units.
    ArmedUnitsBelow {
        /// Threshold of the practice (`3` tanks before the economy rolls a builder).
        count: u32,
    },
    /// Some own mobile unit stands on a cell the threat rings mark lethal
    /// (`T(c) ≥ hits`, analyst's §3.3).
    ThreatenedOwnUnit,
    /// Cycle 6: an armed unit carries a `MoveToAttack` whose target is gone or out of
    /// reach with no route — a dead order that would park it for the rest of the match.
    StaleAttackOrder,
    /// A visible enemy can be engaged by the group with the oracle's demand rule
    /// (`projected ≥ hits × demand/4`, `combat.rs:305-356`).
    CanEngage {
        /// Chebyshev range of the engagement (the approach bound).
        max_range: i16,
        /// Required damage in quarters of the target's hits (`5` — the oracle's 5/4).
        demand_quarters: i32,
        /// Cycle 6: the weapon-reach test is Euclidean (`Access_IsWithinAttackRange`).
        euclidean: bool,
    },
    /// No visible enemy can be shot yet and the group can march to one: the approach
    /// phase of the oracle's `TaskAttack` (`GATHER_FORCES → ADVANCE`,
    /// `combat.rs:1490-1654`).
    CanAdvance {
        /// Chebyshev range of the engagement (the bound that caps the march's reach).
        max_range: i16,
        /// Required damage in quarters of the target's hits (the same demand as
        /// [Self::CanEngage]).
        demand_quarters: i32,
        /// Cycle 4: with no visible enemy, march to the cell the group **last saw** one
        /// (the blackboard's fog memory). Without it the group stops at the edge of the
        /// fog; with it the approach continues where the sighting ended.
        remember: bool,
        /// Cycle 4: with nothing seen at all, **sweep** the map waypoints so the units
        /// scan. A defensive profile turns this off and holds its base.
        search: bool,
        /// Cycle 4: armed units the group must have before the sweep starts — the
        /// strategy's `army_target`, so a cheap horde gathers instead of arriving
        /// piecemeal.
        gather: u32,
        /// Cycle 6: spend a reached sighting — once the whole group stands within the
        /// engagement reach of the last-seen cell and still sees no enemy, the sweep may
        /// take over instead of holding at the memory.
        release: bool,
    },
    /// Cycle 4: the finish-off condition — the own army's military value is at least
    /// `ratio` times the visible enemy's (or the enemy shows no armed unit at all) and a
    /// target is known: a visible complex, a remembered complex, or a visible unit. The
    /// tree then stops trading and concentrates on the enemy's base (§3.5 `P(t)`).
    FinishOff {
        /// How many times the enemy's visible military value the own army must be worth.
        ratio: i32,
        /// Cycle 6: the weapon-reach test is Euclidean.
        euclidean: bool,
    },
    /// Cycle 5: an attribute upgrade is affordable with the team's **earned** gold and
    /// one was not bought from this snapshot yet. The branch is only built for profiles
    /// with a non-empty [`StrategyProfile::upgrades`] list; the action picks the actual
    /// type/attribute (the cheapest order of the list, `ChooseUpgrade`).
    UpgradeAvailable,
    /// A visible gold deposit exists — the slot can earn credits with a `GoldRefinery`
    /// (`COMMTWR`: gold ore in, credits out, `game.rs:3301-3307`).
    GoldOreKnown,
    /// A finished construction waits for its exit order: a factory holding a produced
    /// unit, or a mobile builder waiting on a completed site.
    FinishedWorkReady,
    /// A factory has an empty queue and its complex can pay for a unit
    /// (`raw > 10 && fuel > 10`, `build.rs:1101-1108`).
    FactoryNeedsUnit,
    /// An own mine's extraction split differs from the tree's allocation policy.
    MineNeedsAllocation {
        /// Cycle 4: allocate a mine whose window carries no visible deposit (a fog
        /// slot may not know the ore under its own mine yet — the mine still mines).
        fallback: bool,
    },
    /// A team complex runs a power deficit (`Complex::power ≤ 0`).
    PowerShortage,
    /// The slot owns no factory at all.
    FactoryMissing,
    /// A visible resource cell is outside every own mine's 4×4 window and the slot has
    /// fewer than `target` mines (the strategy's expansion depth, [`StrategyProfile`]).
    MinesBelow {
        /// Mines the strategy wants (`StrategyProfile::mines`).
        target: usize,
    },
    /// The slot owns fewer than `count` units of `unit_type` — the strategy's build
    /// order for a plant or a defensive structure.
    BuildingCountBelow {
        /// Structure type the strategy wants.
        unit_type: UnitType,
        /// How many of them the slot should own at least.
        count: usize,
    },
    /// An own surveyor can still be ordered and a resource cell is not mined yet.
    SurveyorIdle {
        /// Cycle 4: when the slot knows **no** resource cell at all, walk the surveyor
        /// toward the map centre (the honest replacement for the full-observation
        /// assumption that the map's deposits are simply known).
        explore: bool,
    },
    /// An own **scout** can still be ordered and a resource cell is not mined yet — the
    /// reconnaissance of a scout strategy (`TaskExplore`, §1.3).
    ScoutsIdle,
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
    /// Pulls every unit standing on a lethal cell to the ring cell with the lowest
    /// threat sum and the largest Chebyshev distance from the nearest enemy (§3.3).
    RetreatByRings {
        /// Chebyshev radius of the "close enemy" condition.
        radius: i16,
        /// Chebyshev ring the withdrawal steps onto.
        steps: i16,
    },
    /// Cycle 6: cancels the dead `MoveToAttack` of an armed unit (`ORDER_SENTRY`), so the
    /// next tick's combat branches can order it again. Without the branch the unit keeps
    /// the dead order and never acts again (the long soak's parked army).
    ReleaseStaleAttacks,
    /// Engages the best-scored visible enemy (analyst's `P(t)`, §3.5) with every armed
    /// unit that can reach the approach bound.
    EngagePriorityTarget {
        /// Chebyshev range of the engagement.
        max_range: i16,
        /// Required damage in quarters of the target's hits (`5` — the oracle's 5/4).
        demand_quarters: i32,
        /// Cycle 6: the weapon-reach test is Euclidean.
        euclidean: bool,
    },
    /// Marches the armed group onto the firing ring of the nearest visible enemy it
    /// cannot shoot yet — the tree's approach phase, so that a battle starts even when
    /// the opponent does not walk into the slot.
    AdvanceOnEnemy {
        /// Chebyshev range of the engagement (the bound that caps the march's reach).
        max_range: i16,
        /// Cycle 4: with no visible enemy, keep marching to the last sighting.
        remember: bool,
        /// Cycle 4: with nothing seen at all, sweep the map waypoints.
        search: bool,
        /// Cycle 4: armed units the group must have before the sweep starts.
        gather: u32,
        /// Cycle 6: spend a reached sighting and let the sweep take over.
        release: bool,
    },
    /// Cycle 4: concentrate the whole army on the enemy complex and finish the match —
    /// the base and its key units first (§3.5 `P(t)` order). A unit already in weapon
    /// reach fires; every other armed unit marches to the standoff ring of the target,
    /// so the army arrives together instead of trickling in.
    FinishOff {
        /// How many times the enemy's visible military value the own army must be worth.
        ratio: i32,
        /// Cycle 6: the weapon-reach test is Euclidean.
        euclidean: bool,
    },
    /// Cycle 5: buy the cheapest affordable attribute upgrade of the strategy's
    /// [`StrategyProfile::upgrades`] list — packet 10 (the type's 13 new attributes) and
    /// packet 09 (the new team gold and `stats_gold_spent_on_upgrades`), exactly the two
    /// packets the upgrade screen commits. The tree pays the **displayed** (human menu)
    /// price; the built-in AI's difficulty discount is not visible in `PlayerView`.
    BuyUpgrade {
        /// The strategy whose list is the purchase plan.
        profile: StrategyProfile,
    },
    /// Releases a finished construction (`ORDER_ACTIVATE`): a produced unit leaves its
    /// factory, a constructor leaves a completed site.
    ReleaseFinishedWork {
        /// Cycle-3 fix 2: pick the exit cell on the surface the released unit travels
        /// (`false` — the cycle-2 land-only picker).
        surface_exit: bool,
    },
    /// `ORDER_BUILD` (`08/P4`) on an idle factory: queues one unit of the role the
    /// strategy's weights prefer among the factory's `BUILDABLE` list.
    ProduceUnit {
        /// Role of the unit the factory queues (the type follows the factory's
        /// `BUILDABLE` list and the profile's multipliers).
        role: UnitRole,
        /// The strategy the factory works for (production weights, §2.1).
        profile: StrategyProfile,
    },
    /// `ORDER_NEW_ALLOCATE` (`08/P5`) for every own mine — the raw/fuel/gold split.
    AllocateMining {
        /// Cycle 4: allocate a mine whose window carries no visible deposit.
        fallback: bool,
    },
    /// `ORDER_BUILD` (`08/P4`) of a building on the best Chebyshev site: the mine site
    /// score `E_mine` for a mining station, `E_build` for everything else.
    BuildBuilding {
        /// Building type to place.
        unit_type: UnitType,
    },
    /// Sends the lowest-id idle surveyor to the nearest resource cell that no own mine
    /// covers yet (§3.4/§3.6: only visible cells, only Chebyshev rings).
    SurveyResource {
        /// Cycle 4: walk toward the map centre when the slot knows no resource cell.
        explore: bool,
    },
    /// Sends every idle **scout** to the nearest resource cell no own mine covers, one
    /// scout per cell in Chebyshev order (§1.3: the horde's reconnaissance).
    ScoutResources,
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
        Condition::Feature { enabled } => enabled,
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
        Condition::ArmedUnitsBelow { count } => (armed_units(blackboard).len() as u32) < count,
        Condition::ThreatenedOwnUnit => {
            let threat = blackboard.threat_map();

            blackboard
                .own_mobile_units()
                .iter()
                .any(|unit| threat.is_lethal_for(unit))
        }
        Condition::StaleAttackOrder => blackboard
            .own_mobile_units()
            .iter()
            .any(|unit| attack_order_is_stale(blackboard, unit)),
        Condition::CanEngage {
            max_range,
            demand_quarters,
            euclidean,
        } => pick_engagement(blackboard, max_range, demand_quarters, euclidean).is_some(),
        Condition::CanAdvance {
            max_range,
            demand_quarters,
            remember,
            search,
            gather,
            release,
        } => pick_advance(
            blackboard,
            max_range,
            demand_quarters,
            remember,
            search,
            gather,
            release,
        )
        .is_some(),
        Condition::FinishOff { ratio, .. } => finish_target(blackboard, ratio).is_some(),
        Condition::UpgradeAvailable => {
            !blackboard.upgrade_issued()
                && blackboard.view().is_some_and(|view| view.economy.gold > 0)
        }
        Condition::GoldOreKnown => blackboard.view().is_some_and(|view| {
            view.map.resources.iter().any(|resource| {
                resource.kind == max_core::map::ResourceKind::Gold && resource.amount > 0
            })
        }),
        Condition::FinishedWorkReady => !finished_work(blackboard).is_empty(),
        Condition::FactoryNeedsUnit => !factories_needing_units(blackboard).is_empty(),
        Condition::MineNeedsAllocation { fallback } => mine_allocations(blackboard, fallback)
            .iter()
            .any(|(mine, split)| allocation_differs(mine, split)),
        Condition::PowerShortage => {
            let has_producer = blackboard.own_units().iter().any(|unit| {
                matches!(
                    unit.unit_type,
                    UnitType::PowerGenerator | UnitType::PowerStation
                )
            });

            !has_producer
                && blackboard
                    .view()
                    .map(|view| {
                        view.economy
                            .complexes
                            .iter()
                            .any(|complex| complex.power <= 0)
                    })
                    .unwrap_or(false)
        }
        Condition::FactoryMissing => blackboard.own_producers().is_empty(),
        Condition::MinesBelow { target } => {
            blackboard.own_mines().len() < target && !unmined_resources(blackboard).is_empty()
        }
        Condition::BuildingCountBelow { unit_type, count } => {
            blackboard
                .own_units()
                .iter()
                .filter(|unit| unit.unit_type == unit_type)
                .count()
                < count
        }
        Condition::SurveyorIdle { explore } => {
            blackboard
                .own_surveyors()
                .into_iter()
                .any(heuristics::can_be_ordered)
                && (!unmined_resources(blackboard).is_empty() || explore)
        }
        Condition::ScoutsIdle => {
            blackboard
                .own_units()
                .iter()
                .any(|unit| unit.unit_type == UnitType::Scout && heuristics::can_be_ordered(unit))
                && !unmined_resources(blackboard).is_empty()
        }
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
        Action::RetreatByRings { radius, steps } => retreat_by_rings(blackboard, radius, steps),
        Action::ReleaseStaleAttacks => release_stale_attacks(blackboard),
        Action::EngagePriorityTarget {
            max_range,
            demand_quarters,
            euclidean,
        } => engage_priority_target(blackboard, max_range, demand_quarters, euclidean),
        Action::AdvanceOnEnemy {
            max_range,
            remember,
            search,
            gather,
            release,
        } => advance_on_enemy(blackboard, max_range, remember, search, gather, release),
        Action::FinishOff { ratio, euclidean } => finish_off(blackboard, ratio, euclidean),
        Action::BuyUpgrade { profile } => buy_upgrade(blackboard, &profile),
        Action::ReleaseFinishedWork { surface_exit } => {
            release_finished_work(blackboard, surface_exit)
        }
        Action::ProduceUnit { role, profile } => produce_unit(blackboard, role, &profile),
        Action::AllocateMining { fallback } => allocate_mining(blackboard, fallback),
        Action::BuildBuilding { unit_type } => build_building(blackboard, unit_type),
        Action::SurveyResource { explore } => survey_resource(blackboard, explore),
        Action::ScoutResources => scout_resources(blackboard),
    }
}

/// Whether the unit already walks somewhere (a repeated order would reset its route).
fn is_moving(unit: &ViewUnit) -> bool {
    matches!(
        unit.orders,
        UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
    ) || unit.path_end.is_some()
}

/// `true` when `cell` is inside the **weapon** reach of `unit`.
///
/// The attack radius is a Euclidean circle (`Access_IsWithinAttackRange`,
/// `access.cpp:409+`; analyst's §3.1 warning: the scan/attack radii are Euclidean, not
/// Chebyshev). The tree used the Chebyshev distance for this test, which is **larger**
/// on the diagonal: it ordered `MoveToAttack` from cells the engine refuses, and the
/// order then sat on the unit for the rest of the match (the long soak's parked army).
/// `max_range` caps the reach with the engagement bound of the profile.
fn within_weapon_reach(unit: &ViewUnit, cell: Point, max_range: i16, euclidean: bool) -> bool {
    let reach = heuristics::reach(unit.unit_type)
        .max(1)
        .min(max_range.max(1));

    if !euclidean {
        // The cycle-5 test: Chebyshev (the cycle-6 before cut).
        return blackboard::chebyshev(unit.grid, cell) <= reach;
    }

    let dx = i32::from(cell.x) - i32::from(unit.grid.x);
    let dy = i32::from(cell.y) - i32::from(unit.grid.y);

    dx * dx + dy * dy <= i32::from(reach) * i32::from(reach)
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

/// [`Action::ReleaseStaleAttacks`]: order every armed unit with a dead attack back to
/// `ORDER_SENTRY`.
///
/// A plain `Sentry` clears the dead `MoveToAttack` without moving the unit; the next
/// tick's engagement/advance branches (`can_be_ordered` is true for a sentry) can give
/// it a real order. The oracle's own `TaskAttackReserve::EndTurn` recycles idle units the
/// same way (`taskattackreserve.cpp:234`).
fn release_stale_attacks(blackboard: &mut AiBlackboard) -> BtStatus {
    let units: Vec<ViewUnit> = armed_units(blackboard)
        .into_iter()
        .filter(|unit| attack_order_is_stale(blackboard, unit))
        .collect();
    let mut produced = 0;

    for unit in units {
        if already_issued(blackboard, &unit, UnitOrder::Sentry, unit.grid) {
            continue;
        }

        let source = OrderSource::from_view(&unit);
        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::Sentry,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Sentry, unit.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// `true` when the unit may receive a **combat** order even while it walks.
///
/// Cycle 4: a plain `ORDER_MOVE` march (the approach, or the fog search) is preempted the
/// moment the tree sees a target it can shoot — a search route has no value once an enemy
/// is in reach, and the order machine keeps the old route until a new packet arrives.
/// A unit that is already `MoveToAttack`/`MoveToUnit` keeps its order (re-packetting a
/// running attack would reset it every tick).
fn can_be_redirected(unit: &ViewUnit) -> bool {
    unit.hits > 0
        && unit.flags & unit_flags::STATIONARY == 0
        && !unit.in_transit
        && !matches!(unit.orders, UnitOrder::MoveToAttack | UnitOrder::MoveToUnit)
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

    if already_issued(blackboard, &unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, &unit)
    {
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

// ---------------------------------------------------------------------------
// Training baseline (cycles 1–2): the basic practices of `scripted-ai-training.md`
// ---------------------------------------------------------------------------

/// Planned mining capacity of one station (`UpdateMiningNeeds`, `build.rs:863-1016`).
pub const MINE_CAPACITY: u8 = 16;
/// Fuel the allocation reserves per own power generator (2 fuel per turn, §1.1).
pub const MINE_FUEL_PER_GENERATOR: u8 = 2;
/// Fuel headroom on top of the running generators: the generators only start on a
/// **positive** fuel balance (`power.rs`, `settle_producers`), so an allocation that
/// exactly matches their consumption leaves the base without power.
pub const MINE_FUEL_HEADROOM: u8 = 2;
/// Generators whose fuel the allocation covers at most.
pub const MINE_FUEL_GENERATOR_CAP: u8 = 3;
/// Gold share the allocation keeps for the treasury (`COMMTWR` credit, §1.1).
pub const MINE_GOLD_SHARE: u8 = 3;
/// Gold share the allocation keeps when the slot owns a **GoldRefinery** (`COMMTWR`).
///
/// The refinery spends `Cargo_GetGoldConsumptionRate` gold per turn and adds the same
/// amount to the team's credit balance (`game.rs:3301-3307`); a mine that feeds it must
/// therefore allocate that much gold ore, otherwise the complex runs a gold deficit and
/// the power optimizer switches the refinery off (cycle 5).
pub const MINE_GOLD_REFINERY_SHARE: u8 = 5;
/// Materials a factory must see in its complex before it starts a unit
/// (`raw > 10 && fuel > 10`, `build.rs:1101-1108`).
pub const FACTORY_MATERIAL_FLOOR: i16 = 10;

/// The extraction split the tree keeps on every own mine (§1.1/§1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiningSplit {
    /// `total_mining`.
    pub total: u8,
    /// `raw_mining`.
    pub raw: u8,
    /// `fuel_mining`.
    pub fuel: u8,
    /// `gold_mining`.
    pub gold: u8,
}

/// The role of a unit the factory should queue (the practice "factory → units").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRole {
    /// A unit with a weapon — the army the reserve needs.
    Combat,
    /// A mobile builder — the economy the next mine needs.
    Economy,
}

impl UnitRole {
    /// The type the factory should queue for this role, if it can build one.
    ///
    /// The pick walks the canonical `BUILDABLE` list of the factory and keeps the type
    /// that matches the role from the static tables (a unit with `attack > 0` for
    /// [`UnitRole::Combat`], a mobile builder for [`UnitRole::Economy`]) with the highest
    /// [`StrategyProfile::production_weight`]. Ties stay in `BUILDABLE` order, so a
    /// profile without multipliers behaves exactly like cycle 1 (the first matching
    /// type). No invented statistics and no built-in weight table — the same list the
    /// build menu shows.
    pub fn unit_for(self, factory: UnitType, profile: &StrategyProfile) -> Option<UnitType> {
        self.unit_for_with(factory, profile, |_| 0)
    }

    /// [`Self::unit_for`] with the slot's **own count** of each candidate type.
    ///
    /// Cycle 5: when two candidates share the highest production weight, the factory
    /// queues the type the slot owns **fewer** of, so a strategy whose top weights tie
    /// fields a portfolio instead of a monoculture — `Air` then builds both the Fighter
    /// and the Bomber (both §2.1 ×5), `CombinedArms` both the Tank and the Missile
    /// Crawler (both ×5). The count is the slot's own observation (no simulation data);
    /// a tie in the count falls back to the `BUILDABLE` order, so the first unit of each
    /// type is the one the cycle-1 tree picks.
    pub fn unit_for_with(
        self,
        factory: UnitType,
        profile: &StrategyProfile,
        owned: impl Fn(UnitType) -> usize,
    ) -> Option<UnitType> {
        let mut best: Option<(i32, usize, UnitType)> = None;

        for unit_type in max_core::buildable_units(factory).iter().copied() {
            let fits = match self {
                Self::Combat => heuristics::damage(unit_type) > 0,
                Self::Economy => max_core::is_mobile_builder(unit_type),
            };

            if !fits {
                continue;
            }

            let weight = profile.production_weight(unit_type);
            let count = owned(unit_type);
            let better = best.map_or(true, |(current_weight, current_count, _)| {
                weight > current_weight || (weight == current_weight && count < current_count)
            });

            if better {
                best = Some((weight, count, unit_type));
            }
        }

        best.map(|(_, _, unit_type)| unit_type)
    }
}

/// Own units of one type (the production portfolio tie-break of cycle 5).
fn own_type_count(blackboard: &AiBlackboard, unit_type: UnitType) -> usize {
    blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == unit_type)
        .count()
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

/// The extraction split the tree keeps on every own mine.
///
/// The policy follows the practice "fuel first (the generators), then raw materials,
/// then the treasury" of `UnitsManager_SetInitialMining` (`deploy.rs:311-332`), with
/// the generator demand counted from the own units instead of the built-in AI's needs.
///
/// Cycle 4: a mine whose 4×4 window shows **no visible deposit** still gets the default
/// split when `fallback` is on. Under `FogOfWar` a slot may not have surveyed its own
/// base yet, while the full-observation tree always saw the ore; without the fallback
/// such a mine stayed at `total_mining = 0` for the whole match and the M2 metric
/// collapsed. The fallback is the policy's default (generator fuel, the rest raw), not
/// knowledge: it mines nothing where the cell is empty.
fn mine_allocations(blackboard: &AiBlackboard, fallback: bool) -> Vec<(ViewUnit, MiningSplit)> {
    let Some(view) = blackboard.view() else {
        return Vec::new();
    };

    let generators = blackboard
        .own_units()
        .iter()
        .filter(|unit| {
            matches!(
                unit.unit_type,
                max_core::UnitType::PowerGenerator | max_core::UnitType::PowerStation
            )
        })
        .count() as u8;
    // Cycle 5: a mine that feeds a gold refinery must allocate the refinery's demand;
    // otherwise the complex gold balance is negative and the refinery is switched off.
    let refineries = blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == max_core::UnitType::GoldRefinery)
        .count() as u8;
    let gold_share = if refineries > 0 {
        MINE_GOLD_REFINERY_SHARE.saturating_mul(refineries.max(1))
    } else {
        MINE_GOLD_SHARE
    };

    blackboard
        .own_mines()
        .into_iter()
        .map(|mine| {
            let fuel_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Fuel) > 0;
            let raw_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Raw) > 0;
            let gold_available =
                heuristics::ore_of_kind(view, mine.grid, max_core::map::ResourceKind::Gold) > 0;

            if fallback && !fuel_available && !raw_available && !gold_available {
                let fuel = generators
                    .max(1)
                    .saturating_mul(MINE_FUEL_PER_GENERATOR)
                    .saturating_add(MINE_FUEL_HEADROOM)
                    .min(MINE_FUEL_GENERATOR_CAP * MINE_FUEL_PER_GENERATOR)
                    .min(MINE_CAPACITY);
                let raw = MINE_CAPACITY.saturating_sub(fuel);

                return (
                    mine.clone(),
                    MiningSplit {
                        total: fuel + raw,
                        raw,
                        fuel,
                        gold: 0,
                    },
                );
            }

            let fuel = if fuel_available {
                generators
                    .max(1)
                    .saturating_mul(MINE_FUEL_PER_GENERATOR)
                    .saturating_add(MINE_FUEL_HEADROOM)
                    .min(MINE_FUEL_GENERATOR_CAP * MINE_FUEL_PER_GENERATOR)
                    .min(MINE_CAPACITY)
            } else {
                0
            };
            let gold = if gold_available {
                gold_share.min(MINE_CAPACITY.saturating_sub(fuel))
            } else {
                0
            };
            let mut raw = if raw_available {
                MINE_CAPACITY.saturating_sub(fuel).saturating_sub(gold)
            } else {
                0
            };

            // Cycle 4: the split is a **policy**, not knowledge. An unsurveyed window
            // shows neither raw nor gold, and the full-observation tree read that as "no
            // raw here" — the fog slot then mined fuel only (`total_mining = 6` instead of
            // the policy's 16). With the fallback an unknown raw share is filled as if the
            // deposit were there; mining a cell that turns out to be empty costs nothing.
            if fallback && !raw_available && !gold_available {
                raw = MINE_CAPACITY.saturating_sub(fuel).saturating_sub(gold);
            }

            (
                mine.clone(),
                MiningSplit {
                    total: fuel + gold + raw,
                    raw,
                    fuel,
                    gold,
                },
            )
        })
        .collect()
}

/// Whether the tree's policy asks for a new allocation on `mine`.
///
/// The branch is conservative on purpose: re-issuing the whole split every turn would
/// fight the economy pass (which converts raw/gold mining into fuel for the running
/// generators, `power.rs:463-490`). The tree reacts only to an unallocated mine and to
/// a mine whose allocation lost the generator fuel.
fn allocation_differs(mine: &ViewUnit, split: &MiningSplit) -> bool {
    (mine.total_mining == 0 && split.total > 0)
        || (split.fuel > 0 && mine.fuel_mining == 0)
        // Cycle 5: a gold refinery with no gold share on the mine would starve (the
        // refinery is then switched off by the power optimizer and never credits gold).
        || (split.gold > 0 && mine.gold_mining == 0)
}

/// [`Action::EngagePriorityTarget`] and [`Condition::CanEngage`]: the engagement the
/// group accepts, or `None`.
///
/// "Can reach the target" is the **weapon** reach of the attacker
/// ([`heuristics::reach`], `ATTRIB_RANGE + ATTRIB_ATTACK_RADIUS`), clamped to the
/// strategy's engagement bound: the order machine only fires from its own range, and a
/// `ORDER_MOVE_TO_ATTACK` far outside it is cancelled by the pursuit phase. The demand
/// rule is the oracle's `TaskKillUnit::UpdateDemand`: the projected damage of every
/// attacker that can reach the target must cover `hits × demand_quarters/4`
/// (`combat.rs:305-356`). A group that only stands on lethal cells is refused — this is
/// the practice "a lone unit does not charge into a threat" ([`ThreatMap::is_lethal_for`]).
fn pick_engagement(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> Option<Engagement> {
    let enemies = blackboard.visible_enemies();

    if enemies.is_empty() {
        return None;
    }

    let attackers = armed_units(blackboard);

    if attackers.is_empty() {
        return None;
    }

    let demand = demand_quarters.max(1);
    let threat = blackboard.threat_map();
    let mut best: Option<(i32, Engagement)> = None;

    for enemy in enemies {
        let target_hits = enemy
            .hits
            .map(i32::from)
            .unwrap_or_else(|| heuristics::hits(enemy.unit_type));
        let in_range: Vec<ViewUnit> = attackers
            .iter()
            .filter(|unit| within_weapon_reach(unit, enemy.grid, max_range, euclidean))
            .filter(|unit| heuristics::reaches_surface(unit.unit_type, enemy.unit_type))
            .cloned()
            .collect();

        if in_range.is_empty() {
            continue;
        }

        let projected: i32 = in_range
            .iter()
            .map(|unit| heuristics::damage(unit.unit_type))
            .sum();

        // `required_damage` of the oracle, integer form: projected ≥ hits × demand/4.
        if projected * 4 < target_hits * demand {
            continue;
        }

        // Every attacker in a lethal cell: the group is not ready, hold and withdraw.
        if in_range.iter().all(|unit| threat.is_lethal_for(unit)) {
            continue;
        }

        let anchor = in_range
            .iter()
            .min_by_key(|unit| (blackboard::chebyshev(unit.grid, enemy.grid), unit.id))?;
        let score =
            heuristics::target_score(anchor, enemy.unit_type, enemy.grid, target_hits, projected)
                .score;

        if best.as_ref().map_or(true, |(current, _)| score > *current) {
            best = Some((
                score,
                Engagement {
                    target: enemy.clone(),
                    attackers: in_range,
                },
            ));
        }
    }

    best.map(|(_, engagement)| engagement)
}

/// One engagement the group accepts.
#[derive(Debug, Clone)]
struct Engagement {
    /// The visible enemy the group attacks.
    target: ViewEnemyUnit,
    /// The armed units that can reach the target.
    attackers: Vec<ViewUnit>,
}

/// One march the group accepts: the cell to close on and the units that walk there.
#[derive(Debug, Clone)]
struct Advance {
    /// The cell the group marches to (a visible enemy, the last sighting, or the search
    /// point when nothing has been seen at all).
    cell: Point,
    /// The armed units that can still receive the order.
    units: Vec<ViewUnit>,
    /// Cycle 4: the march is a **search** — nothing is known, so the group walks onto the
    /// search point itself instead of the firing ring of a known enemy.
    search: bool,
}

/// [`Condition::CanAdvance`]/[`Action::AdvanceOnEnemy`]: the cell the group marches to,
/// or `None` when there is nothing to approach.
///
/// The approach is the oracle's `ADVANCE` phase of `TaskAttack` (`combat.rs:1490-1654`):
/// the tree had no such branch, so a slot whose enemy stayed out of its weapon range
/// never fought at all — the passivity measured on the `Defensive` and the long scenario
/// of cycle 3.
///
/// The march is accepted only when the group has **no accepted engagement**
/// ([`pick_engagement`]): an enemy the group already refuses (the demand rule) makes the
/// group hold instead of charging. If some candidate already has the enemy in weapon
/// reach but the group declined it, the march is refused too — that would be the same
/// suicide the demand rule just avoided. Enemies are filtered by the surface the unit can
/// reach ([`heuristics::reaches_surface`]), so a land group does not march into the sea
/// after a hull.
///
/// Cycle 4 (`remember`): with nothing visible the group keeps marching to the cell where
/// it **last saw** an enemy ([`AiBlackboard::nearest_sighting`]). This is the fog-safe
/// continuation of the approach: the full-observation run always had a visible target to
/// follow, the `FogOfWar` run stopped dead the moment the enemy left the scan coverage.
fn pick_advance(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> Option<Advance> {
    if pick_engagement(blackboard, max_range, demand_quarters, release).is_some() {
        return None;
    }

    let candidates: Vec<ViewUnit> = armed_units(blackboard)
        .into_iter()
        .filter(|unit| {
            heuristics::can_be_ordered(unit) || (release && attack_order_is_stale(blackboard, unit))
        })
        .filter(|unit| unit.ammo > 0)
        .filter(|unit| !blackboard.threat_map().is_lethal_for(unit))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let enemies = blackboard.visible_enemies();

    if enemies.is_empty() {
        // Cycle 4: nothing visible — follow the last sighting when the profile allows it.
        if !remember {
            return None;
        }

        let mut best: Option<(i16, i16, i16, u16, Point)> = None;

        for (id, seen) in blackboard.seen_enemies() {
            let Some(distance) = candidates
                .iter()
                .map(|unit| blackboard::chebyshev(unit.grid, seen.cell))
                .min()
            else {
                continue;
            };

            let key = (distance, seen.cell.x, seen.cell.y, *id);
            let current = best.map(|(d, x, y, i, _)| (d, x, y, i));

            if current.is_none_or(|current| key < current) {
                best = Some((key.0, key.1, key.2, key.3, seen.cell));
            }
        }

        if let Some((_, _, _, _, cell)) = best {
            // Cycle 6: a sighting is a lead, not a destination. Once the whole group
            // stands within its engagement reach of the last-seen cell and still sees
            // nothing, the lead is spent — fall through to the waypoint sweep instead of
            // holding at the memory for the rest of the match. Without `release` the
            // cycle-5 tree keeps the group at the cell forever (the long-soak
            // before-cut).
            let reached = release
                && candidates
                    .iter()
                    .all(|unit| blackboard::chebyshev(unit.grid, cell) <= max_range.max(1));

            if !reached {
                return Some(Advance {
                    cell,
                    units: candidates,
                    search: false,
                });
            }
        }

        // Nothing has ever been seen: the group **searches** the waypoints of the fog.
        // Under `FogOfWar` a unit only scans while it has a movement order
        // (`GameState::scan_radius`), so an army that waits at the base never sees
        // anything — the full-observation tree never faced this because the enemy was
        // always in the view. Marching the formed army over the map turns the passive fog
        // tree into a searching one; the march stops as soon as a real enemy is seen and
        // the endgame takes over once the army has the advantage. A defensive profile
        // keeps the turtle: it holds its base and lets the enemy come to it.
        if !search || (armed_units(blackboard).len() as u32) < gather {
            return None;
        }

        let search = search_point(blackboard, &candidates, max_range.max(1))?;

        return Some(Advance {
            cell: search,
            units: candidates,
            search: true,
        });
    }

    // The nearest enemy any of the candidates can actually reach, ties by id.
    let mut best: Option<(i16, u16, &ViewEnemyUnit)> = None;

    for enemy in enemies {
        let Some(distance) = candidates
            .iter()
            .filter(|unit| heuristics::reaches_surface(unit.unit_type, enemy.unit_type))
            .map(|unit| blackboard::chebyshev(unit.grid, enemy.grid))
            .min()
        else {
            continue;
        };

        if best
            .as_ref()
            .is_none_or(|(current, id, _)| (distance, enemy.id) < (*current, *id))
        {
            best = Some((distance, enemy.id, enemy));
        }
    }

    let (_, _, target) = best?;

    // One of the candidates already has the target in weapon reach: the group saw it and
    // refused it, so it holds.
    let in_reach = candidates.iter().any(|unit| {
        heuristics::reaches_surface(unit.unit_type, target.unit_type)
            && within_weapon_reach(unit, target.grid, max_range, release)
    });

    if in_reach {
        return None;
    }

    Some(Advance {
        cell: target.grid,
        units: candidates,
        search: false,
    })
}

/// A free cell on the firing ring of `enemy`: `standoff..=reach` away (Chebyshev) and on
/// the surface `unit` travels. Nearest to the unit first, then the cell order.
///
/// The ring is inside the weapon reach on purpose: the order machine fires from
/// `ATTRIB_RANGE`, and a `Move` to a cell outside it would only walk the unit into the
/// enemy's own reach without a shot. Ties are stable (no RNG), so an approach is
/// reproducible.
fn standoff_cell(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    enemy: Point,
    standoff: i16,
    reach: i16,
    euclidean: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let surface = heuristics::surface_of(unit.unit_type);
    let mut cells: Vec<(i16, i16, i16, Point)> = Vec::new();

    for radius in standoff.max(1)..=reach.max(standoff) {
        for cell in heuristics::ring(enemy, radius) {
            if cell == unit.grid {
                continue;
            }

            // The firing position must be inside the **Euclidean** weapon circle: a
            // diagonal cell of the Chebyshev ring at `reach` is `reach·√2` away and the
            // engine refuses to fire from it (the same warning as `within_weapon_reach`).
            // The cycle-6 before cut keeps the cycle-5 Chebyshev ring.
            if euclidean {
                let dx = i32::from(cell.x) - i32::from(enemy.x);
                let dy = i32::from(cell.y) - i32::from(enemy.y);

                if dx * dx + dy * dy > i32::from(reach.max(1)) * i32::from(reach.max(1)) {
                    continue;
                }
            }

            let fits = match surface {
                1 => heuristics::is_water(view, cell),
                2 => heuristics::is_land(view, cell) || heuristics::is_water(view, cell),
                _ => heuristics::is_land(view, cell),
            };

            if !fits || heuristics::unit_on_cell(view, cell) {
                continue;
            }

            cells.push((blackboard::chebyshev(unit.grid, cell), cell.x, cell.y, cell));
        }
    }

    cells.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));
    cells.first().map(|(_, _, _, cell)| *cell)
}

/// How far the fog sweep looks for a cell of the unit's own surface around its
/// waypoint (Chebyshev cells).
///
/// The waypoints are geometric guesses (the map centre and the far corners), so a
/// waypoint may fall on water or under a unit. Before this spread the land group
/// only looked at the firing ring of the waypoint; on a lake the whole ring was
/// water, every tank got no destination and the army stood at its base while the
/// missiles walked — the live defect "the combat units never move". The cap keeps
/// the scan bounded on a fully water map; the nearest land cell is normally a few
/// rings away.
const SEARCH_SURFACE_SPREAD: i16 = 64;

/// Cycle 4: the destination of a **search** march — the search cell itself when the unit
/// can stand there (matching surface, no unit), else its firing ring.
///
/// The ordinary approach stops on the ring around a known enemy; a search walks onto the
/// point, so the group actually sweeps the map instead of stopping five cells short of it
/// (`GameState::scan_radius`: a unit only scans while it has a movement order).
///
/// A waypoint on water (or under a unit) is not standable: the sweep then walks to the
/// nearest cell of the unit's **own surface** around the waypoint. The first ring with a
/// valid cell wins, so the unit heads for the shore closest to the waypoint; ties inside
/// the ring go to the cell nearest to the unit. Without this fallback a land army whose
/// waypoint was a lake got no destination at all and never moved (nor scanned).
fn search_destination(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    cell: Point,
    reach: i16,
    euclidean: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let surface = heuristics::surface_of(unit.unit_type);
    let fits = |cell: Point| match surface {
        1 => heuristics::is_water(view, cell),
        2 => heuristics::is_land(view, cell) || heuristics::is_water(view, cell),
        _ => heuristics::is_land(view, cell),
    };

    if fits(cell) && !heuristics::unit_on_cell(view, cell) {
        return Some(cell);
    }

    let mut best: Option<(i16, i16, i16, Point)> = None;

    for radius in 1..=SEARCH_SURFACE_SPREAD {
        for candidate in heuristics::ring(cell, radius) {
            if !fits(candidate) || heuristics::unit_on_cell(view, candidate) {
                continue;
            }

            let key = (
                blackboard::chebyshev(unit.grid, candidate),
                candidate.x,
                candidate.y,
            );

            if best
                .as_ref()
                .is_none_or(|(distance, x, y, _)| (key.0, key.1, key.2) < (*distance, *x, *y))
            {
                best = Some((key.0, key.1, key.2, candidate));
            }
        }

        if best.is_some() {
            break;
        }
    }

    if let Some((_, _, _, destination)) = best {
        return Some(destination);
    }

    let standoff = (reach - 1).max(1);

    standoff_cell(blackboard, unit, cell, standoff, reach, euclidean)
}

/// Cycle 4: the waypoints of the fog search, in a fixed order.
///
/// The map centre is the least-information first guess; then the three corners farthest
/// from the own hub — the side of the map a base is usually on. The group walks to the
/// first waypoint no candidate has reached yet (within the engagement bound), so a map
/// that hides its enemy is swept instead of abandoned. Everything is a pure function of
/// the own hub, so the search is deterministic and seed-independent.
fn search_point(blackboard: &AiBlackboard, candidates: &[ViewUnit], reach: i16) -> Option<Point> {
    let hub = blackboard.hub();
    let half_x = i32::from(MAP_WIDTH) / 2;
    let half_y = i32::from(MAP_HEIGHT) / 2;
    let far_x = if i32::from(hub.x) <= half_x {
        MAP_WIDTH - 4
    } else {
        3
    };
    let far_y = if i32::from(hub.y) <= half_y {
        MAP_HEIGHT - 4
    } else {
        3
    };
    let near_x = if far_x > MAP_WIDTH / 2 {
        3
    } else {
        MAP_WIDTH - 4
    };
    let near_y = if far_y > MAP_HEIGHT / 2 {
        3
    } else {
        MAP_HEIGHT - 4
    };
    let waypoints = [
        Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2),
        Point::new(far_x, far_y),
        Point::new(far_x, near_y),
        Point::new(near_x, far_y),
    ];

    waypoints.into_iter().find(|cell| {
        candidates
            .iter()
            .any(|unit| blackboard::chebyshev(unit.grid, *cell) > reach)
    })
}

/// A free cell of the surface the released unit travels, inside the activation zone
/// `grid−1 ..= grid+size` (`builder_exit_zone_contains`, `hud.rs:1321`).
/// `mover` is the type that leaves the container; with `surface_exit` the picker keeps
/// only cells of its own surface — a hull leaves onto water
/// (`unit_flags::MOBILE_SEA_UNIT`), a land unit onto land, an air unit onto either. The
/// cycle-2 picker was land-only, so a produced ship was released ashore and never sailed.
fn exit_cell(
    blackboard: &AiBlackboard,
    building: &ViewUnit,
    mover: UnitType,
    surface_exit: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let size = heuristics::unit_footprint(building.unit_type).max(1);
    let footprint = heuristics::footprint_cells(building.grid, size);
    let surface = heuristics::surface_of(mover);
    let sea = surface_exit && surface == 1;
    let air = surface_exit && surface == 2;

    let mut candidates: Vec<(i16, i16, i16, Point)> = Vec::new();

    for dy in -1..=size {
        for dx in -1..=size {
            let cell = Point::new(
                building.grid.x.saturating_add(dx),
                building.grid.y.saturating_add(dy),
            );

            if footprint.contains(&cell) {
                continue;
            }

            let fits = if sea {
                heuristics::is_water(view, cell)
            } else if air {
                heuristics::is_land(view, cell) || heuristics::is_water(view, cell)
            } else {
                heuristics::is_land(view, cell)
            };

            if !fits || heuristics::unit_on_cell(view, cell) {
                continue;
            }

            candidates.push((
                blackboard::chebyshev(cell, building.grid),
                cell.x,
                cell.y,
                cell,
            ));
        }
    }

    candidates.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));
    candidates.first().map(|(_, _, _, cell)| *cell)
}

/// [`Action::ReleaseFinishedWork`]: `ORDER_ACTIVATE` for every finished construction.
fn release_finished_work(blackboard: &mut AiBlackboard, surface_exit: bool) -> BtStatus {
    let work = finished_work(blackboard);
    let mut produced = 0;

    for unit in work {
        let is_builder = heuristics::is_builder(&unit);

        // The exit zone belongs to the container: the building site for a mobile
        // builder, the factory itself for a produced unit.
        let anchor = match unit.parent_unit {
            Some(parent) => match blackboard.own_unit(UnitId(parent)) {
                Some(building) if is_builder => building.clone(),
                _ => unit.clone(),
            },
            None => unit.clone(),
        };

        // The released unit travels on its own surface: a hull leaves onto water. At a
        // factory the container holds the ready unit (`parent_unit` is the client,
        // `activate_unit`), at a site the builder itself leaves.
        let mover = if is_builder {
            unit.unit_type
        } else {
            unit.parent_unit
                .and_then(|held| blackboard.own_unit(UnitId(held)))
                .map_or(unit.unit_type, |held| held.unit_type)
        };

        let Some(destination) = exit_cell(blackboard, &anchor, mover, surface_exit) else {
            continue;
        };

        if already_issued(blackboard, &unit, UnitOrder::Activate, destination) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = destination;

        // The player's two exit paths: a builder leaves with `IN_TRANSITION`
        // (`hud.rs:1280-1310`), a factory releases the unit with `EXECUTING_ORDER`
        // (`hud.rs:1375-1435`).
        let state = if is_builder {
            UnitOrderState::InTransition
        } else {
            UnitOrderState::ExecutingOrder
        };

        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::Activate,
            state,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Activate, destination);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// [`Action::ProduceUnit`]: `ORDER_BUILD` (`08/P4`) on every factory that can pay.
///
/// The queued type is the one the strategy's weights prefer among the factory's
/// `BUILDABLE` list (`UnitRole::unit_for`, §2.1) — the strategy as **data** reaches
/// production here, not as a code path.
fn produce_unit(
    blackboard: &mut AiBlackboard,
    role: UnitRole,
    profile: &StrategyProfile,
) -> BtStatus {
    let factories = factories_needing_units(blackboard);
    let mut produced = 0;

    for factory in factories {
        let owned = |unit_type: UnitType| own_type_count(blackboard, unit_type);
        let queued = if profile.unit_variety {
            role.unit_for_with(factory.unit_type, profile, owned)
        } else {
            role.unit_for(factory.unit_type, profile)
        };
        let Some(unit_type) = queued else {
            continue;
        };

        if already_issued(blackboard, &factory, UnitOrder::Build, factory.grid) {
            continue;
        }

        // The factory pays from its complex; the head of the queue sets the timer.
        let mut source = OrderSource::from_view(&factory);
        source.build_list = vec![unit_type];
        source.build_time = heuristics::turns(unit_type).clamp(1, 255) as u8;
        source.build_rate = 1;
        source.repeat_build = false;
        source.move_to = factory.grid;

        let Some(command) = order_from_source(
            &source,
            UnitId(factory.id),
            UnitOrder::Build,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(factory.id), UnitOrder::Build, factory.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// Cycle 5: one affordable attribute upgrade of the strategy's list.
#[derive(Debug, Clone)]
struct UpgradePurchase {
    /// Unit type whose attributes the purchase changes.
    unit_type: UnitType,
    /// The type's current attributes with the purchased attribute advanced by one step
    /// (the `values` array of packet 10).
    values: UnitValues,
    /// Team gold after the purchase.
    gold_after: u32,
    /// `stats_gold_spent_on_upgrades` after the purchase.
    spent_after: u32,
}

/// Cycle 5: the cheapest affordable order of the strategy's upgrade list, or `None`.
///
/// This is `ChooseUpgrade` (`aiplayer.cpp:4194`) re-expressed over the observation: the
/// candidate list is the profile's §2.1 strategic orders, the price is the upgrade
/// screen's own quote ([`max_core::UpgradeQuote`], the displayed/human price — the
/// built-in AI's difficulty discount is not in the view), and the step is
/// `TeamUnits_UpgradeOffsetFactor` on the team **base** attribute. Ties keep the list
/// order. The purchase is refused when the attribute reached its ceiling
/// (`UpgradeQuote::can_increase`: the `UPGRADE_COST_LIMIT`, the gold and the
/// hits/speed overflow), exactly like the menu.
fn pick_upgrade(blackboard: &AiBlackboard, profile: &StrategyProfile) -> Option<UpgradePurchase> {
    let view = blackboard.view()?;
    let economy = &view.economy;
    let gold = economy.gold;
    let mut best: Option<(i32, UpgradePurchase)> = None;

    for order in profile.upgrades {
        let index = order.unit_type as usize;
        let base_values = economy.base_values.get(index)?;
        let current_values = economy.current_values.get(index)?;
        let attribute = order.attribute;
        let base = base_values.get_attribute(attribute);
        let current = current_values.get_attribute(attribute);

        if base <= 0 {
            continue;
        }

        let base = u16::try_from(base).unwrap_or(u16::MAX);
        let current = u16::try_from(current.max(0)).unwrap_or(0);
        // `team_upgrade_cost`: the `ATTRIB_TURNS` topic has no research contribution.
        let factor = if attribute == max_core::ATTRIB_TURNS {
            0
        } else {
            let level = economy
                .research
                .get(attribute as usize)
                .map_or(0, |topic| topic.research_level);

            max_core::research_factor(i32::from(base), level)
        };
        let factor = u16::try_from(factor.max(0)).unwrap_or(u16::MAX);
        let mut quote = max_core::UpgradeQuote::new(attribute, base, current, factor);

        quote.actual = current;

        if !quote.can_increase(gold) {
            continue;
        }

        let cost = quote.cost();

        if cost <= 0 {
            continue;
        }

        let mut gold_after = gold;

        if !quote.increase(&mut gold_after) {
            continue;
        }

        let mut values = *current_values;
        values.set_attribute(attribute, i32::from(quote.actual));
        let spent_after = economy
            .stats_gold_spent_on_upgrades
            .saturating_add(cost as u32);

        if best
            .as_ref()
            .is_none_or(|(current_cost, _)| cost < *current_cost)
        {
            best = Some((
                cost,
                UpgradePurchase {
                    unit_type: order.unit_type,
                    values,
                    gold_after,
                    spent_after,
                },
            ));
        }
    }

    best.map(|(_, purchase)| purchase)
}

/// [`Action::BuyUpgrade`]: commit one attribute upgrade — packet 10 (the type's 13 new
/// attribute values) and packet 09 (the new gold and upgrade spending).
///
/// The two packets are exactly the upgrade screen's commit (`UpgradeMenu::Commit` +
/// `Remote_SendNetPacket_09`); the tree cannot write `TeamUnits` (it only reads the
/// `PlayerView`), so the purchase travels the command channel like a human click. The
/// team-state packet repeats the view's research array unchanged, so
/// `apply_packet_09` skips the research-centre loop and applies only the economy fields.
/// The team **name** is a UI preference the view does not carry; the packet sends an
/// empty name and `max_core` ignores it (the application owns the team name), so the
/// upgrade never overwrites another slot's name.
fn buy_upgrade(blackboard: &mut AiBlackboard, profile: &StrategyProfile) -> BtStatus {
    let Some(purchase) = pick_upgrade(blackboard, profile) else {
        return BtStatus::Failure;
    };
    let Some(view) = blackboard.view() else {
        return BtStatus::Failure;
    };

    let Ok(research) =
        <[max_core::ResearchTopicInfo; max_core::enums::RESEARCH_TOPIC_COUNT]>::try_from(
            view.economy.research.clone(),
        )
    else {
        return BtStatus::Failure;
    };

    let team = blackboard.slot();

    blackboard.push_command(Command::UpgradeUnitType(Packet10UpgradeUnitType {
        team,
        unit_type: purchase.unit_type,
        values: max_core::upgrade_packet_values(&purchase.values),
    }));
    blackboard.push_command(Command::TeamState(Packet09TeamState {
        team,
        gold: purchase.gold_after,
        gold_spent_on_upgrades: purchase.spent_after,
        research,
        name: String::new(),
    }));
    blackboard.mark_upgrade_issued();

    BtStatus::Success
}

/// [`Action::BuildBuilding`]: `ORDER_BUILD` (`08/P4`) on an idle builder.
///
/// The site is the best Chebyshev corner: [`heuristics::best_mine_site_for`] for a
/// mining station (the `E_mine` score) and [`heuristics::best_build_site`] for the other
/// buildings (the `E_build` score).
fn build_building(blackboard: &mut AiBlackboard, unit_type: UnitType) -> BtStatus {
    let Some(view) = blackboard.view() else {
        return BtStatus::Failure;
    };

    // A builder places only the types its own build menu offers (`BUILDABLE`): a
    // constructor cannot raise a power generator, an engineer cannot raise a mine. The
    // filter runs before the pick, so a slot whose only constructor is a lower id still
    // lets its engineer raise the structure the strategy asks for.
    let builder = blackboard
        .own_builders()
        .into_iter()
        .filter(|unit| heuristics::can_be_ordered(unit) && !heuristics::is_building(unit))
        .filter(|unit| max_core::can_build(unit.unit_type, unit_type))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(builder) = builder else {
        return BtStatus::Failure;
    };

    let builder_id = UnitId(builder.id);
    let threat = blackboard.threat_map();
    let mines: Vec<ViewUnit> = blackboard.own_mines().into_iter().cloned().collect();
    let keep_cell = |cell: &Point| {
        !mines
            .iter()
            .any(|mine| heuristics::mine_covers(mine, *cell))
    };

    // A site that covers the builder can start at once (no walk): the player's
    // `GameManager_PathBuild` confirmation is exactly such an anchor. It is taken only
    // when it is also a good site — the building then still stands next to the base
    // (`near_own_building`) or, for a mine, over the ore (`site_still_usable`).
    let covering = heuristics::covering_sites(builder.grid, unit_type)
        .into_iter()
        .filter(|site| heuristics::site_still_usable(view, unit_type, *site, Some(builder_id)))
        .filter(|site| {
            unit_type == UnitType::MiningStation || heuristics::near_own_building(view, *site)
        })
        .filter(|site| unit_type != UnitType::MiningStation || keep_cell(site))
        .max_by_key(|site| match unit_type {
            UnitType::MiningStation => heuristics::mine_site_score(view, &threat, *site),
            _ => heuristics::build_site_score(view, &threat, *site),
        });

    // A builder already walking to a committed site keeps that target. The site
    // score carries the Chebyshev distance to the team hub (`E_mine`/`E_build`), and
    // the hub is the centroid of all own units: a walking builder drags it along, so
    // a fresh pick every turn flips between two adjacent corners and the builder
    // oscillates instead of arriving. The oracle's `TaskCreateBuilding` owns its
    // `site` for the whole walk (`taskcreatebuilding.cpp`: a task field until
    // `Finish`/`Abort`); the blackboard intent is that commitment.
    let walking = blackboard
        .construction_site(builder_id)
        .filter(|site| heuristics::site_still_usable(view, unit_type, *site, Some(builder_id)));

    let mut site = if walking.is_some() {
        // A committed walk is not abandoned for a covering corner on the way.
        walking
    } else {
        covering
    };

    if site.is_none() {
        let picked = if unit_type == UnitType::MiningStation {
            heuristics::best_mine_site_for(view, &threat, keep_cell, Some(builder_id))
        } else {
            heuristics::best_build_site(
                view,
                &threat,
                heuristics::unit_footprint(unit_type),
                Some(builder_id),
            )
        };

        site = picked;
    }

    let Some(site) = site else {
        return BtStatus::Failure;
    };

    if already_issued(blackboard, &builder, UnitOrder::Build, site) {
        return BtStatus::Failure;
    }

    let mut source = OrderSource::from_view(&builder);
    source.build_list = vec![unit_type];
    source.build_time = heuristics::turns(unit_type).clamp(1, 255) as u8;
    source.build_rate = 1;
    source.repeat_build = false;
    source.move_to = site;

    // A construction site can only be raised under its builder: `UnitInfo::StartBuilding`
    // deploys the tape at `move_to` and the constructor only slides **inside** it
    // (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3816-3827`), so an anchor away
    // from the builder leaves a tape nobody walks to. The oracle's AI therefore walks
    // the builder to the site first and issues `BuildOrder()` once `grid == site`
    // (`TaskCreateBuilding::Execute` appends a `TaskMove` to `site`,
    // `taskcreatebuilding.cpp:735-...`, and `BeginBuilding` sends the order at
    // `:227-236`). The tree picks the site by the map score, not by the builder's cell,
    // so a builder that does not stand on (or inside the 2×2 anchor of) the chosen
    // site walks there first; the build is re-issued on the next turn, when it stands
    // on the anchor.
    let size = heuristics::unit_footprint(unit_type);
    let covers = heuristics::footprint_cells(site, size).contains(&builder.grid);

    if !covers {
        if already_issued(blackboard, &builder, UnitOrder::Move, site) {
            return BtStatus::Failure;
        }

        let Some(command) = move_order_from_source(&source, builder_id, site) else {
            return BtStatus::Failure;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(builder_id, UnitOrder::Move, site);
        blackboard.remember_construction_site(builder_id, site);

        return BtStatus::Success;
    }

    // The builder stands on the anchor: the walk is over and the site is started.
    blackboard.forget_construction_site(builder_id);

    let Some(command) = order_from_source(
        &source,
        builder_id,
        UnitOrder::Build,
        UnitOrderState::Init,
        source.disabled_reaction_fire,
    ) else {
        return BtStatus::Failure;
    };

    blackboard.push_command(command);
    blackboard.mark_issued(builder_id, UnitOrder::Build, site);

    BtStatus::Success
}

/// [`Action::AllocateMining`]: `ORDER_NEW_ALLOCATE` (`08/P5`) for every own mine.
fn allocate_mining(blackboard: &mut AiBlackboard, fallback: bool) -> BtStatus {
    let allocations = mine_allocations(blackboard, fallback);
    let mut produced = 0;

    for (mine, split) in allocations {
        if !allocation_differs(&mine, &split) {
            continue;
        }

        if already_issued(blackboard, &mine, UnitOrder::NewAllocate, mine.grid) {
            continue;
        }

        let mut source = OrderSource::from_view(&mine);
        source.total_mining = split.total;
        source.raw_mining = split.raw;
        source.fuel_mining = split.fuel;
        source.gold_mining = split.gold;
        source.move_to = mine.grid;

        let Some(command) = order_from_source(
            &source,
            UnitId(mine.id),
            UnitOrder::NewAllocate,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(mine.id), UnitOrder::NewAllocate, mine.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// [`Action::RetreatByRings`]: pull lethal-cell units to the best Chebyshev ring cell.
///
/// The candidate ring is `steps` away; the choice is the minimal threat sum `T(c)`,
/// then the maximal Chebyshev distance from the nearest enemy, then the cell order
/// (§3.3). The RNG is not used: a withdrawal is reproducible.
fn retreat_by_rings(blackboard: &mut AiBlackboard, radius: i16, steps: i16) -> BtStatus {
    let threat = blackboard.threat_map();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();
    let mut produced = 0;

    for unit in units {
        if !heuristics::can_be_ordered(&unit) {
            continue;
        }

        if threat.threat_at(unit.grid, radius).is_none() {
            continue;
        }

        let current = threat.damage_at(unit.grid);

        if current < i32::from(unit.hits) {
            continue;
        }

        let mut candidates: Vec<(i32, std::cmp::Reverse<i16>, i16, i16, Point)> = Vec::new();

        for cell in heuristics::ring(unit.grid, steps) {
            let danger = threat.damage_at(cell);
            let distance = threat
                .nearest_enemy(cell)
                .map(|enemy| blackboard::chebyshev(cell, enemy))
                .unwrap_or(i16::MAX);

            candidates.push((danger, std::cmp::Reverse(distance), cell.x, cell.y, cell));
        }

        candidates.sort_by_key(|(danger, distance, x, y, _)| (*danger, *distance, *x, *y));

        let Some((danger, _, _, _, destination)) = candidates.first().copied() else {
            continue;
        };

        // No better cell on the ring: standing still beats stepping into the fire.
        if danger >= current || destination == unit.grid {
            continue;
        }

        if already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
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

/// [`Action::EngagePriorityTarget`]: approach and attack the best-scored enemy.
fn engage_priority_target(
    blackboard: &mut AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> BtStatus {
    let Some(engagement) = pick_engagement(blackboard, max_range, demand_quarters, euclidean)
    else {
        return BtStatus::Failure;
    };

    let threat = blackboard.threat_map();
    let mut produced = 0;

    for unit in engagement.attackers {
        // Cycle 4: a visible target preempts a plain march (the fog search); a unit that
        // is already running an attack keeps it.
        if !can_be_redirected(&unit) {
            continue;
        }

        // The practice of the cycle: a unit standing on a lethal cell withdraws
        // (`RetreatByRings`) instead of charging.
        if threat.is_lethal_for(&unit) {
            continue;
        }

        if unit.enemy_unit == Some(engagement.target.id) {
            continue;
        }

        if already_issued(
            blackboard,
            &unit,
            UnitOrder::MoveToAttack,
            engagement.target.grid,
        ) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = engagement.target.grid;
        source.fire_on = engagement.target.grid;
        source.enemy_unit = Some(UnitId(engagement.target.id));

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
        blackboard.mark_issued(
            UnitId(unit.id),
            UnitOrder::MoveToAttack,
            engagement.target.grid,
        );
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// [`Action::AdvanceOnEnemy`]: the armed group marches to the nearest enemy it cannot
/// shoot yet ([`pick_advance`]).
///
/// The order is `ORDER_MOVE` to a **firing position** on the standoff ring of the enemy:
/// one cell inside the unit's own weapon reach, so the next turn's engagement can fire
/// without another march. The order machine cancels a `ORDER_MOVE_TO_ATTACK` whose
/// target is outside the weapon range (`UnitsManager_PursueEnemy`), and that is exactly
/// the defect a "march to the enemy" branch would hit; the two-step approach (move to
/// the ring, then attack from it) is the shape the oracle's `ADVANCE → ATTACK` phases
/// have (`combat.rs:1490-1654`). A unit on a lethal cell is left to
/// [`Action::RetreatByRings`] — the group never charges through fire it cannot survive.
fn advance_on_enemy(
    blackboard: &mut AiBlackboard,
    max_range: i16,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> BtStatus {
    // The demand only feeds the "hold instead of charge" check of `pick_advance`; the
    // branch is entered only when the engage branch refused, so the oracle's demand is
    // the right filter here.
    let Some(advance) = pick_advance(blackboard, max_range, 5, remember, search, gather, release)
    else {
        return BtStatus::Failure;
    };

    let mut produced = 0;

    for unit in advance.units {
        if !heuristics::can_be_ordered(&unit)
            && !(release && attack_order_is_stale(blackboard, &unit))
        {
            continue;
        }

        let reach = heuristics::reach(unit.unit_type)
            .max(1)
            .min(max_range)
            .max(1);

        // Already in weapon reach of a **visible** enemy: the engagement branch owns it
        // (it refused, so hold). The remembered cell is not an enemy any more — the unit
        // has arrived where it last saw one and holds there. A search cell is not an
        // enemy either: every unit walks onto it.
        if !advance.search && within_weapon_reach(&unit, advance.cell, i16::MAX, release) {
            continue;
        }

        let destination = if advance.search {
            search_destination(blackboard, &unit, advance.cell, reach, release)
        } else {
            let standoff = (reach - 1).max(1);

            standoff_cell(blackboard, &unit, advance.cell, standoff, reach, release)
        };

        let Some(destination) = destination else {
            continue;
        };

        if destination == unit.grid
            || already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// Cycle 4: what the finish-off branch sends the army to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FinishTarget {
    /// Cell of the target (the corner cell of a building).
    cell: Point,
    /// Type of the target.
    unit_type: UnitType,
    /// Unit id, when the target is currently visible (the attack packet needs it).
    id: Option<u16>,
    /// Whether the target is visible in the current view.
    visible: bool,
    /// Hit points the demand is measured against (`hits` of a spotted unit, else the
    /// type's base hits).
    hits: i32,
}

/// Cycle 4: the own armed military value (Σ `unit_value` of the armed units).
fn army_value(units: &[ViewUnit]) -> i32 {
    units
        .iter()
        .map(|unit| heuristics::unit_value(unit.unit_type))
        .sum()
}

/// Cycle 4: the target of the finish-off branch, or `None` when the branch does not
/// apply — no clear military advantage and no enemy left with a weapon.
///
/// The rule is the owner's cycle-4 threshold: the own army must be worth at least
/// `ratio`× the **visible** enemy army, or the enemy must show no armed unit at all
/// (the second clause is what turns a won battle into a pursuit of the enemy's base and
/// its unarmed builders). The candidate order is `P(t)` (§3.5): an enemy building —
/// visible first, then the one remembered behind the fog — beats a mobile unit, and
/// among buildings the key facilities win. Only observations and the memory feed it.
fn finish_target(blackboard: &AiBlackboard, ratio: i32) -> Option<FinishTarget> {
    let attackers = armed_units(blackboard);

    if attackers.is_empty() {
        return None;
    }

    let own = army_value(&attackers);
    let enemy_value: i32 = blackboard
        .visible_enemies()
        .iter()
        .filter(|enemy| !max_core::observer::events::is_mine(enemy.unit_type))
        .filter(|enemy| heuristics::damage(enemy.unit_type) > 0)
        .map(|enemy| heuristics::unit_value(enemy.unit_type))
        .sum();

    if enemy_value > 0 && own < enemy_value.saturating_mul(ratio.max(2)) {
        return None;
    }

    let visible: BTreeSet<u16> = blackboard
        .visible_enemies()
        .iter()
        .map(|enemy| enemy.id)
        .collect();
    let mut best: Option<(i32, i16, i16, i16, FinishTarget)> = None;

    for enemy in blackboard.visible_enemies() {
        let building = heuristics::unit_flags_for(enemy.unit_type) & unit_flags::STATIONARY != 0;

        if !building {
            continue;
        }

        let hits = enemy
            .hits
            .map(i32::from)
            .unwrap_or_else(|| heuristics::hits(enemy.unit_type));

        consider_finish(
            &attackers,
            &mut best,
            enemy.grid,
            enemy.unit_type,
            Some(enemy.id),
            true,
            hits,
        );
    }

    for (id, seen) in blackboard.remembered_buildings() {
        if visible.contains(&id) {
            continue;
        }

        consider_finish(
            &attackers,
            &mut best,
            seen.cell,
            seen.unit_type,
            None,
            false,
            heuristics::hits(seen.unit_type),
        );
    }

    if best.is_none() {
        // No complex known: finish the units the slot can see (the enemy army is gone,
        // these are the spotters and the builders).
        for enemy in blackboard.visible_enemies() {
            let hits = enemy
                .hits
                .map(i32::from)
                .unwrap_or_else(|| heuristics::hits(enemy.unit_type));

            consider_finish(
                &attackers,
                &mut best,
                enemy.grid,
                enemy.unit_type,
                Some(enemy.id),
                true,
                hits,
            );
        }
    }

    best.map(|(_, _, _, _, target)| target)
}

/// Scores one endgame candidate by `P(t)` and keeps it when it beats the current best.
fn consider_finish(
    attackers: &[ViewUnit],
    best: &mut Option<(i32, i16, i16, i16, FinishTarget)>,
    cell: Point,
    unit_type: UnitType,
    id: Option<u16>,
    visible: bool,
    hits: i32,
) {
    let Some(anchor) = attackers
        .iter()
        .min_by_key(|unit| (blackboard::chebyshev(unit.grid, cell), unit.id))
    else {
        return;
    };
    let projected: i32 = attackers
        .iter()
        .filter(|unit| {
            heuristics::reaches_surface(unit.unit_type, unit_type)
                && blackboard::chebyshev(unit.grid, cell)
                    <= heuristics::reach(unit.unit_type).max(1)
        })
        .map(|unit| heuristics::damage(unit.unit_type))
        .sum();
    let score = heuristics::target_score(anchor, unit_type, cell, hits, projected).score;
    let key = (
        score,
        cell.x,
        cell.y,
        id.and_then(|id| i16::try_from(id).ok()).unwrap_or(i16::MAX),
    );
    let current = best.map(|(score, x, y, id, _)| (score, x, y, id));

    if current.is_none_or(|current| key > current) {
        *best = Some((
            key.0,
            key.1,
            key.2,
            key.3,
            FinishTarget {
                cell,
                unit_type,
                id,
                visible,
                hits,
            },
        ));
    }
}

/// [`Action::FinishOff`]: concentrate the army on the enemy complex, attack it.
///
/// A target in weapon reach is fired at (`ORDER_MOVE_TO_ATTACK`); every other armed unit
/// marches to the standoff ring around the target, so the group arrives together. A
/// remembered (not currently visible) complex is approached with a plain `ORDER_MOVE` —
/// the same two-step shape as the approach branch, because the order machine cancels an
/// attack at an enemy the slot cannot see. Units on a lethal cell are left to
/// [`Action::RetreatByRings`].
fn finish_off(blackboard: &mut AiBlackboard, ratio: i32, euclidean: bool) -> BtStatus {
    let Some(target) = finish_target(blackboard, ratio) else {
        return BtStatus::Failure;
    };

    let threat = blackboard.threat_map();
    let units = armed_units(blackboard);
    let mut produced = 0;

    for unit in units {
        // The endgame concentrates the army: a plain march is preempted, a running
        // attack is kept.
        if !can_be_redirected(&unit) {
            continue;
        }

        if threat.is_lethal_for(&unit) {
            continue;
        }

        let reach = heuristics::reach(unit.unit_type).max(1);

        if target.visible && within_weapon_reach(&unit, target.cell, i16::MAX, euclidean) {
            let Some(id) = target.id else {
                continue;
            };

            if unit.enemy_unit == Some(id) {
                continue;
            }

            if already_issued(blackboard, &unit, UnitOrder::MoveToAttack, target.cell) {
                continue;
            }

            let mut source = OrderSource::from_view(&unit);
            source.move_to = target.cell;
            source.fire_on = target.cell;
            source.enemy_unit = Some(UnitId(id));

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
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::MoveToAttack, target.cell);
            produced += 1;

            continue;
        }

        // Outside the reach (or the target is behind the fog): march to the standoff
        // ring of the target cell.
        let standoff = (reach - 1).max(1);
        let Some(destination) =
            standoff_cell(blackboard, &unit, target.cell, standoff, reach, euclidean)
        else {
            continue;
        };

        if destination == unit.grid
            || already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) else {
            continue;
        };

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// [`Action::SurveyResource`]: the lowest-id idle surveyor walks to the nearest resource
/// cell no mine covers yet.
///
/// The tie among equally near cells is the driver's own die (the reason the seeded
/// generator of the driver exists, §4.6.6) — the same rule the reference demo scout
/// uses.
///
/// Cycle 4 (`explore`): a slot that knows **no** resource cell at all walks the surveyor
/// toward the map centre. The full-observation tree always knew every deposit; under
/// `FogOfWar` a base that has not surveyed yet sees an empty resource list, and the
/// surveyor branch (`SurveyorIdle`) never fired — the tree never explored. The walk is a
/// deterministic march on the hub→centre line, not knowledge of the map.
fn survey_resource(blackboard: &mut AiBlackboard, explore: bool) -> BtStatus {
    let resources = unmined_resources(blackboard);

    let unit = blackboard
        .own_surveyors()
        .into_iter()
        .filter(|unit| heuristics::can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return BtStatus::Failure;
    };

    if resources.is_empty() {
        if !explore {
            return BtStatus::Failure;
        }

        let centre = Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2);
        let dx = centre.x - unit.grid.x;
        let dy = centre.y - unit.grid.y;
        let steps = i16::try_from(unit.speed.max(1)).unwrap_or(4).min(6);

        if dx == 0 && dy == 0 {
            return BtStatus::Failure;
        }

        let destination = Point::new(
            unit.grid.x + dx.signum() * dx.abs().min(steps),
            unit.grid.y + dy.signum() * dy.abs().min(steps),
        );

        if destination == unit.grid
            || already_issued(blackboard, &unit, UnitOrder::Move, destination)
        {
            return BtStatus::Failure;
        }

        let source = OrderSource::from_view(&unit);

        return match move_order_from_source(&source, UnitId(unit.id), destination) {
            Some(command) => {
                blackboard.push_command(command);
                blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

                BtStatus::Success
            }
            None => BtStatus::Failure,
        };
    }

    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (blackboard::chebyshev(unit.grid, *cell), *cell))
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

    if already_issued(blackboard, &unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, &unit)
    {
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

/// [`Action::ScoutResources`]: idle scouts walk to the resources no mine covers yet.
///
/// The horde's reconnaissance (`TaskExplore`/`TaskSurvey`, §1.3). Each scout takes the
/// nearest resource cell no mine covers, and the cells are handed out one per scout in
/// Chebyshev order, so a group spreads instead of stacking on one deposit. A withdrawal
/// or an engagement ordered earlier in the same turn has already taken the unit, and
/// `can_be_ordered` keeps the tree from resetting a route. No RNG is used: the walk is
/// reproducible, and two scouts at equal distance resolve by their id order.
fn scout_resources(blackboard: &mut AiBlackboard) -> BtStatus {
    let resources = unmined_resources(blackboard);

    if resources.is_empty() {
        return BtStatus::Failure;
    }

    let scouts: Vec<ViewUnit> = blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == UnitType::Scout && heuristics::can_be_ordered(unit))
        .cloned()
        .collect();

    let mut taken: Vec<Point> = Vec::new();
    let mut produced = 0;

    for scout in scouts {
        let mut best: Vec<(i16, i16, i16, Point)> = resources
            .iter()
            .filter(|cell| !taken.contains(*cell))
            .map(|cell| {
                (
                    blackboard::chebyshev(scout.grid, *cell),
                    cell.x,
                    cell.y,
                    *cell,
                )
            })
            .collect();

        best.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));

        let Some((_, _, _, destination)) = best.first().copied() else {
            break;
        };

        if destination == scout.grid {
            taken.push(destination);
            continue;
        }

        if already_issued(blackboard, &scout, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &scout)
        {
            taken.push(destination);
            continue;
        }

        let source = OrderSource::from_view(&scout);

        if let Some(command) = move_order_from_source(&source, UnitId(scout.id), destination) {
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(scout.id), UnitOrder::Move, destination);
            taken.push(destination);
            produced += 1;
        }
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}
