//! Condition catalogue of the tree and its evaluation against the blackboard.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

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
    /// The home defense is thinner than the threat quota of the reserve:
    /// `GoalPercent` of the build value of the armed enemies visible within `radius`
    /// (Chebyshev) of the hub exceeds the value of the own armed units standing there.
    ///
    /// This is the driver's fair-play form of `TaskDefenseReserve::EndTurn`
    /// (`taskdefensereserve.cpp:350-415`): the oracle sizes the reserve from the
    /// spotted enemies within `2 * reach` of its buildings and aims for `GoalPercent`
    /// of their value. The driver reads only the `PlayerView` (visible enemies + own
    /// units), never `AiState`, so a `FogOfWar` slot sizes its reserve from what it
    /// actually sees.
    ReserveBelowQuota {
        /// Chebyshev radius around the hub the threat and the home defense are read in.
        radius: i16,
        /// Share of the threat value the home defense must reach
        /// (`StrategyProfile::reserve_goal_percent`, the oracle's `GoalPercent`).
        goal_percent: i32,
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
    /// The slot's expansion demand for a plant: `floor(factory_count / divisor)`
    /// (`PlanNextBuildJob`, `taskmanagebuildings.cpp:1071` — `total_unit_count / 3`,
    /// halved for FastAttack). A factory count below the divisor creates no demand;
    /// the shared `LIGHTPLT`/`LANDPLT` bootstrap and the first-plant branch cover
    /// the opening factories.
    PlantExpansionBelow {
        /// Factory type the strategy expands.
        unit_type: UnitType,
        /// The oracle's divisor (`3`, or `6` for the halved FastAttack demand).
        divisor: usize,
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

/// [`Condition::ReserveBelowQuota`]: the value of the armed enemies visible within
/// `radius` of the hub, against `goal_percent` of it that the home defense is worth.
pub(super) fn reserve_below_quota(
    blackboard: &AiBlackboard,
    radius: i16,
    goal_percent: i32,
) -> bool {
    let hub = blackboard.hub();

    let mut threat = 0i32;

    for enemy in blackboard.visible_enemies() {
        let armed =
            max_core::base_unit_values(enemy.unit_type).get_attribute(max_core::ATTRIB_ATTACK) > 0;

        if !armed || blackboard::chebyshev(enemy.grid, hub) > radius {
            continue;
        }

        threat += heuristics::unit_value(enemy.unit_type);
    }

    if threat <= 0 {
        return false;
    }

    let quota = threat * goal_percent.max(0) / 100;

    let mut home = 0i32;

    for unit in blackboard.own_mobile_units() {
        if !heuristics::is_armed(unit) || blackboard::chebyshev(unit.grid, hub) > radius {
            continue;
        }

        home += heuristics::unit_value(unit.unit_type);
    }

    home < quota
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
        Condition::ReserveBelowQuota {
            radius,
            goal_percent,
        } => reserve_below_quota(blackboard, radius, goal_percent),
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
        Condition::PlantExpansionBelow { unit_type, divisor } => {
            let factory_count = blackboard.own_producers().len();

            if divisor == 0 {
                return false;
            }

            let demand = factory_count / divisor;
            let owned = blackboard
                .own_units()
                .iter()
                .filter(|unit| unit.unit_type == unit_type)
                .count();

            owned < demand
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
