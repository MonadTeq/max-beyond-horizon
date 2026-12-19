//! The playact trees of the reference and training drivers
//! (`playact-adoption.md` §1.2).
//!
//! The trees are **data**: [`reference_tree`] is the demo strategy and
//! [`training_tree_for`] builds one of the ten training strategies from its
//! [`StrategyProfile`]. Both are a `ReactiveSelector` over branches of playact leaves;
//! every condition→action branch is a nested playact `Guard` around its action leaf.
//! The strategy-conditional branches are folded at construction time where the old
//! `Feature` condition was constant for the profile.
//!
//! `W` = [`AiBlackboard`], `C` = `Command`; the leaf wrappers live in
//! [`super::tree`].

use max_core::enums::UnitType;
use max_core::observer::ViewPhaseKind;
use playact::{BehaviorTree, BoxedNode, ReactiveSelector};

use super::blackboard::{AiBlackboard, ValueWeights};
use super::driver::{
    BT_MAX_OPERATIONS, DEFAULT_ENGAGEMENT_RANGE, DEFAULT_RETREAT_STEPS, DEFAULT_THREAT_RADIUS,
};
use super::events::{
    ENEMY_SPOTTED_EVENTS, PRODUCTION_EVENTS, UNIT_ATTACKED_EVENTS, UNIT_DESTROYED_EVENTS,
};
use super::profile::StrategyProfile;
use super::tree::{
    active_builder_needs_materials, advance_connection_branch, advance_on_enemy_leaf,
    allocate_mining_leaf, attack_nearest_enemy_leaf, base_connection_branch, build_building_leaf,
    builder_pool_branches, buy_upgrade_leaf, clear_factory_exits_leaf, conditions,
    conjuncture_defense_branch, conjuncture_recon_branches, dispatch_idle_builders_leaf,
    end_turn_leaf, engage_priority_target_leaf, event_reaction_leaf, finish_off_leaf, guard_leaf,
    produce_unit_leaf, profile_factory_branches, release_finished_work_leaf,
    release_stale_attacks_leaf, retreat_by_rings_leaf, retreat_from_threat_leaf,
    scout_nearest_resource_leaf, scout_resources_leaf, storage_branches,
    supply_active_builders_leaf, survey_resource_leaf, UnitRole,
};

/// The demo strategy: threat response, engagement, scouting, hold (§4.6.8).
pub fn reference_tree() -> BehaviorTree<AiBlackboard> {
    let root = ReactiveSelector::new(vec![
        // 1. Threat: pull the units out of a close enemy's reach.
        guard_leaf(
            "ThreatNearOwnUnit",
            move |blackboard| conditions::threat_near_own_unit(blackboard, DEFAULT_THREAT_RADIUS),
            retreat_from_threat_leaf(DEFAULT_THREAT_RADIUS, DEFAULT_RETREAT_STEPS),
        ),
        // 2. Reaction to a spotted/visible enemy: engage the nearest one. The event
        //    branch is the fast path of the same facts (`EnemySpotted` switches the
        //    reactive selector to the branch); the condition branch below is its
        //    steady-state fallback, so the event never changes the decision itself.
        event_reaction_leaf(
            ENEMY_SPOTTED_EVENTS,
            guard_leaf(
                "EnemyVisible",
                conditions::enemy_visible,
                guard_leaf(
                    "OwnArmyAtLeastOne",
                    conditions::own_army_at_least_one,
                    attack_nearest_enemy_leaf(DEFAULT_ENGAGEMENT_RANGE),
                ),
            ),
        ),
        guard_leaf(
            "EnemyVisible",
            conditions::enemy_visible,
            guard_leaf(
                "OwnArmyAtLeastOne",
                conditions::own_army_at_least_one,
                attack_nearest_enemy_leaf(DEFAULT_ENGAGEMENT_RANGE),
            ),
        ),
        // 3. Scouting: on the slot's turn, walk an idle unit to the nearest resource.
        guard_leaf(
            "PhaseIs",
            move |blackboard| conditions::phase_is(blackboard, ViewPhaseKind::TurnStart),
            scout_nearest_resource_leaf(),
        ),
        // 4. Nothing to do: close the turn.
        end_turn_leaf(),
    ]);

    BehaviorTree::new(with_goal_task_readonly(Box::new(root)))
        .with_name("ReferenceStrategy")
        .with_step_budget(BT_MAX_OPERATIONS as usize)
}

/// The **training baseline** tree (cycles 1–2 of `scripted-ai-training.md`): the basic
/// practices of the game as subtrees ordered by priority, parameterised by the
/// [strategy profile](StrategyProfile) of the slot.
///
/// [`training_tree_for`] builds the same value for one of the ten strategies;
/// [`training_tree`] is the default (CombinedArms, the owner-decided default).
///
/// ```text
/// ReactiveSelector
/// ├─ guard(ThreatenedOwnUnit)      → RetreatByRings(profile)
/// ├─ guard(CanEngage(profile))     → EngagePriorityTarget(profile)
/// ├─ guard(StaleAttackOrder)       → ReleaseStaleAttacks            (cycle 6)
/// ├─ guard(FinishOff(profile.ratio)) → FinishOff(profile)           (cycle 4)
/// ├─ guard(ConjunctureThreat) → UtilitySelector(Defend<Type> × 4)  (conjuncture)
/// ├─ guard(CanAdvance(profile))    → AdvanceOnEnemy(profile)
/// ├─ guard(UpgradeAvailable)       → BuyUpgrade(profile)
/// ├─ guard(FinishedWorkReady)      → ReleaseFinishedWork(profile.surface_exit)
/// ├─ guard(FactoryExitBlocked)     → ClearFactoryExits
/// ├─ guard(MineNeedsAllocation)    → AllocateMining(profile)
/// ├─ guard(MinesBelow)             → BuildBuilding(MiningStation)
/// ├─ guard(GoldOreKnown) → guard(BuildingCountBelow(GoldRefinery, 1)) → BuildBuilding  (if upgrades)
/// ├─ guard(BuildingCountBelow(Engineer, 1)) → guard(FactoryNeedsUnit) → ProduceUnit  (if defense_builder)
/// ├─ guard(FactoryNeedsUnit) → guard(ArmedUnitsBelow(profile.army)) → ProduceUnit(Combat)
/// ├─ guard(FactoryNeedsUnit) → guard(ArmedUnitsNotBelow) → guard(ReserveBelowQuota) → ProduceUnit
/// ├─ guard(FactoryNeedsUnit)       → ProduceUnit(Economy)
/// ├─ profile factory branches      (bootstrap + plant expansion)
/// ├─ guard(PowerShortage)          → BuildBuilding(PowerGenerator)
/// ├─ guard(PowerShortage)          → BuildBuilding(PowerStation)
/// ├─ guard(BuildingCountBelow)     → BuildBuilding(structure) × profile.defense
/// ├─ guard(SurveyorIdle)           → SurveyResource
/// ├─ guard(ScoutsIdle)             → ScoutResources              (if scout_screen)
/// ├─ guard(Recon<T>Ready) × 4      → ConjunctureReconProbe          (conjuncture)
/// └─ EndTurn
/// ```
///
/// The priority is the analyst's §1.1–§1.5 cut: survival first (a unit on a lethal cell
/// withdraws, a group engages only when the oracle's `hits × 5/4` demand is met), then the
/// approach to an enemy that stays out of range (cycle-3 fix 1, the oracle's `ADVANCE`
/// phase), then the construction that blocks the base (a finished site/factory is
/// released), then the income (mining allocation before new mines), then expansion,
/// production, the first factory, the strategy's own plant, power, defence, and finally
/// reconnaissance. The conjuncture defense branch sits ahead of the attack approach and
/// the economy (the per-type countermeasure is a posture, not an afterthought); the
/// per-type proactive probes sit with reconnaissance. Every branch is a pure function of
/// the blackboard, the strategy profile carried by the leaf, and the driver's own seeded
/// die.
pub fn training_tree() -> BehaviorTree<AiBlackboard> {
    training_tree_for(StrategyProfile::default())
}

/// Reads the goal layer's `current_task` before the root runs (phase 5).
///
/// Read-only indicator: it spends no operation budget, changes no status and issues
/// no command, so the existing branches and their command assembly are unchanged. The
/// arbiter's output becomes a tree input here; a later phase turns this leaf into the
/// data-driven branch switch.
fn with_goal_task_readonly(root: BoxedNode<AiBlackboard>) -> BoxedNode<AiBlackboard> {
    let indicator = Box::new(playact::Action::new(
        "GoalTaskReadOnly",
        |context: &mut playact::Context<'_, AiBlackboard>| {
            let _observed = context.world_ref().current_task();

            playact::Status::Success
        },
    ));

    Box::new(playact::ReactiveSequence::new(vec![indicator, root]))
}

/// Installs the profile's value weights into the world slot before every root tick.
///
/// The weights are **profile data** (`playact-adoption.md` §5): a tree built from a
/// [`StrategyProfile`] is self-contained, so ticking [`training_tree_for`] directly
/// honours its weight block, not only the `BtDriver` adapter. The node spends no
/// operation budget and never changes the status of the root.
fn with_value_weights(
    root: BoxedNode<AiBlackboard>,
    weights: ValueWeights,
) -> BoxedNode<AiBlackboard> {
    let install = Box::new(playact::Action::new(
        "SetValueWeights",
        move |context: &mut playact::Context<'_, AiBlackboard>| {
            context.world().set_value_weights(weights);

            playact::Status::Success
        },
    ));

    Box::new(playact::ReactiveSequence::new(vec![install, root]))
}

/// The training tree of one strategy profile (strategies as data, §2.1/§4.6.8).
pub fn training_tree_for(profile: StrategyProfile) -> BehaviorTree<AiBlackboard> {
    let aggression = profile.aggression;

    let mut branches: Vec<BoxedNode<AiBlackboard>> = Vec::new();

    // 1. Combat, safety: a unit standing on a lethal cell withdraws to the best
    //    Chebyshev ring cell (analyst §3.3). The `UnitAttacked` event is the fast path
    //    of the same branch; the condition branch is the steady-state fallback.
    branches.push(event_reaction_leaf(
        UNIT_ATTACKED_EVENTS,
        guard_leaf(
            "ThreatenedOwnUnit",
            conditions::threatened_own_unit,
            retreat_by_rings_leaf(aggression.threat_radius, aggression.retreat_steps),
        ),
    ));
    branches.push(guard_leaf(
        "ThreatenedOwnUnit",
        conditions::threatened_own_unit,
        retreat_by_rings_leaf(aggression.threat_radius, aggression.retreat_steps),
    ));

    // 1b. Cycle 6: a dead `MoveToAttack` (target gone, or out of reach with no route)
    //     parks the unit for the rest of the match. Clear it with `ORDER_SENTRY` before
    //     the combat branches, so this tick's or the next tick's engagement/advance can
    //     order the unit again. The branch is data: the cycle-6 before-cut turns it off.
    if profile.release_stale_targets {
        branches.push(event_reaction_leaf(
            UNIT_DESTROYED_EVENTS,
            guard_leaf(
                "StaleAttackOrder",
                conditions::stale_attack_order,
                release_stale_attacks_leaf(),
            ),
        ));
        branches.push(guard_leaf(
            "StaleAttackOrder",
            conditions::stale_attack_order,
            release_stale_attacks_leaf(),
        ));
    }

    // 2. Combat, offence: the group engages only a target its projected damage can
    //    kill within the oracle's demand margin (§3.5). The `EnemySpotted` event is the
    //    fast path of the same branch.
    branches.push(event_reaction_leaf(
        ENEMY_SPOTTED_EVENTS,
        guard_leaf(
            "CanEngage",
            move |blackboard| {
                conditions::can_engage(
                    blackboard,
                    aggression.engagement_range,
                    aggression.demand_quarters,
                    profile.release_stale_targets,
                )
            },
            engage_priority_target_leaf(
                aggression.engagement_range,
                aggression.demand_quarters,
                profile.release_stale_targets,
            ),
        ),
    ));
    branches.push(guard_leaf(
        "CanEngage",
        move |blackboard| {
            conditions::can_engage(
                blackboard,
                aggression.engagement_range,
                aggression.demand_quarters,
                profile.release_stale_targets,
            )
        },
        engage_priority_target_leaf(
            aggression.engagement_range,
            aggression.demand_quarters,
            profile.release_stale_targets,
        ),
    ));

    // 2b. Combat, the endgame (cycle 4): with the army clearly stronger, stop trading and
    //     concentrate on the enemy complex — buildings and key units by `P(t)` (§3.5).
    if aggression.finish_off {
        branches.push(guard_leaf(
            "FinishOff",
            move |blackboard| conditions::finish_off(blackboard, aggression.finish_off_ratio),
            finish_off_leaf(aggression.finish_off_ratio, profile.release_stale_targets),
        ));
    }

    // 2c. Conjuncture defense: the per-type countermeasure branch dispatches by the
    //     `defense_weight(T)` UtilitySelector (Air → AntiAir/MobileAntiAir/Fighter,
    //     Naval → coastal GunTurret/Shipyard + sea reserve, Ground → turrets + ground
    //     reserve, Infiltration → TrainingHall/Infiltrator/Infantry + perimeter guard).
    //     It precedes the attack approach and the economy so a threatened type gets its
    //     countermeasure while the threat is still a posture, not an afterthought; a
    //     quiet conjuncture makes the branch inert.
    branches.push(conjuncture_defense_branch(&profile));

    // 3. Combat, approach: with nothing inside the engagement bound the group marches to
    //    the nearest visible enemy (cycle-3 fix 1; the oracle's `TaskAttack` `ADVANCE`
    //    phase, `combat.rs:1490-1654`). The branch is data: the cycle-3 before-cut turns
    //    it off. Cycle 4: when the enemy leaves the fog the group keeps marching to its
    //    last sighting (`fog_memory`); when nothing was ever seen it sweeps the map, but
    //    only once the group has gathered (`army_target`, clamped to 3..=4).
    if aggression.advance {
        let gather = aggression.army_target.clamp(3, 4);

        branches.push(guard_leaf(
            "CanAdvance",
            move |blackboard| {
                conditions::can_advance(
                    blackboard,
                    aggression.engagement_range,
                    aggression.demand_quarters,
                    aggression.fog_memory,
                    aggression.fog_search,
                    gather,
                    profile.release_stale_targets,
                )
            },
            advance_on_enemy_leaf(
                aggression.engagement_range,
                aggression.fog_memory,
                aggression.fog_search,
                gather,
                profile.release_stale_targets,
            ),
        ));
    }

    // 2c. Cycle 5: spend earned gold on the strategy's attribute upgrades (the upgrade
    //     screen's packet 10 + 09). The oracle buys at `BeginTurn`, before the base
    //     manager plans production; the branch sits after combat and before the
    //     construction/economy branches so the gold is not silently absorbed by a long
    //     turn of production.
    if profile.upgrades_enabled {
        branches.push(guard_leaf(
            "UpgradeAvailable",
            conditions::upgrade_available,
            buy_upgrade_leaf(profile),
        ));
    }

    // 4. Build order: free what the base is waiting on (a factory holding a unit, a
    //    constructor standing on a completed site). The `Production` event is the fast
    //    path of the same branch.
    branches.push(event_reaction_leaf(
        PRODUCTION_EVENTS,
        guard_leaf(
            "FinishedWorkReady",
            conditions::finished_work_ready,
            release_finished_work_leaf(profile.surface_exit),
        ),
    ));
    branches.push(guard_leaf(
        "FinishedWorkReady",
        conditions::finished_work_ready,
        release_finished_work_leaf(profile.surface_exit),
    ));

    // 4b. Owner task 2026-12-17: the AI moves its own units off a factory exit ring
    //     instead of leaving them parked there. The oracle's `TaskActivate` asks the
    //     AI's `TaskClearZone` for exactly this when no exit cell is accessible
    //     (`taskactivate.cpp:168-185`); without the branch the last released unit
    //     never receives another order and the factory deadlocks in `Build/UnitReady`.
    branches.push(guard_leaf(
        "FactoryExitBlocked",
        conditions::factory_exit_blocked,
        clear_factory_exits_leaf(),
    ));

    // 4b2. A builder already raising a site must be kept supplied: the port pauses
    //     a mobile construction whose warehouse is short (`build_paused`), and the
    //     generic construction branches skip a builder with a queue (`is_building`).
    //     Without this top-up an Engineer saved with zero raw stayed in
    //     `Build`/`BuildInProgress` forever (the save5 engineer loop).
    branches.push(guard_leaf(
        "ActiveBuilderNeedsMaterials",
        active_builder_needs_materials,
        supply_active_builders_leaf(),
    ));

    // 4c. Owner task 2026-12-17: a building that sits outside every own complex is
    //     pulled in with a `CNCT_4W` before the base expands further; the oracle's
    //     `TaskConnectionAssistant` does the same (`ReconnectBuildings`).
    branches.push(base_connection_branch());

    // 4d. Owner task 2026-12-18 (rule 5): keep at least two constructors and three
    //     engineers alive. The oracle reproduces builders reactively through
    //     `RequestBuilder`; the owner's explicit floor is raised here before the
    //     combat/economy production so a lost builder is replaced first.
    branches.extend(builder_pool_branches());

    // 5. Eco: keep the extraction split right on the mines that already stand.
    branches.push(guard_leaf(
        "MineNeedsAllocation",
        move |blackboard| conditions::mine_needs_allocation(blackboard, aggression.fog_survey),
        allocate_mining_leaf(aggression.fog_survey),
    ));

    // 6. Expand: a new mine next to an unmined resource (the primary practice),
    //    down to the strategy's own expansion depth.
    branches.push(guard_leaf(
        "MinesBelow",
        move |blackboard| conditions::mines_below(blackboard, profile.mines),
        build_building_leaf(UnitType::MiningStation),
    ));

    // 6a. Owner task 2026-12-18 (rule 4): add the storage of a cargo kind when its
    //     complex load reaches 80% and the slot mines (or is raising a mine for) that
    //     kind. The oracle's `TaskManageBuildings::EndTurn` uses the same shape at 75%.
    branches.extend(storage_branches());

    // 6b. Cycle 5: with gold ore in reach, raise the **GoldRefinery** that turns it
    //     into the team's credit balance (the `COMMTWR` of §1.1, +5 credits per turn).
    if profile.upgrades_enabled {
        branches.push(guard_leaf(
            "GoldOreKnown",
            conditions::gold_ore_known,
            guard_leaf(
                "BuildingCountBelow",
                move |blackboard| {
                    conditions::building_count_below(blackboard, UnitType::GoldRefinery, 1)
                },
                build_building_leaf(UnitType::GoldRefinery),
            ),
        ));
    }

    // 7. Build order: the factory fills the army, then the economy. The type it queues
    //    is the strategy's preference among the factory's own menu. Cycle 5: a
    //    defensive profile first produces the Engineer that can raise its turrets —
    //    the starting Constructor builds the economy but not the
    //    `GunTurret`/`MissileLauncher`/`AntiAir` line (`production::BUILDABLE`), so
    //    without this the declared defence was never built.
    if profile.defense_builder {
        branches.push(guard_leaf(
            "BuildingCountBelow",
            move |blackboard| conditions::building_count_below(blackboard, UnitType::Engineer, 1),
            guard_leaf(
                "FactoryNeedsUnit",
                conditions::factory_needs_unit,
                produce_unit_leaf(UnitRole::Economy, profile),
            ),
        ));
    }

    branches.push(guard_leaf(
        "FactoryNeedsUnit",
        conditions::factory_needs_unit,
        guard_leaf(
            "ArmedUnitsBelow",
            move |blackboard| conditions::armed_units_below(blackboard, aggression.army_target),
            produce_unit_leaf(UnitRole::Combat, profile),
        ),
    ));

    // 7b. Defense reserve (B5 of `build-strategy-oracle.md` §1): once the army is
    //     formed, the factory of a strategy with a reserve composition queues its
    //     reserve type while the home defense is thinner than `GoalPercent` of the
    //     threat visible around the hub. A quiet base has no visible threat, so the
    //     branch is inert until an enemy approaches.
    if !profile.reserve().is_empty() {
        let quota_radius = aggression.threat_radius + 2;
        let goal_percent = profile.reserve_goal_percent();

        branches.push(guard_leaf(
            "FactoryNeedsUnit",
            conditions::factory_needs_unit,
            guard_leaf(
                "ArmedUnitsNotBelow",
                move |blackboard| {
                    !conditions::armed_units_below(blackboard, aggression.army_target)
                },
                guard_leaf(
                    "ReserveBelowQuota",
                    move |blackboard| {
                        conditions::reserve_below_quota(blackboard, quota_radius, goal_percent)
                    },
                    produce_unit_leaf(UnitRole::DefenseReserve, profile),
                ),
            ),
        ));
    }

    branches.push(guard_leaf(
        "FactoryNeedsUnit",
        conditions::factory_needs_unit,
        produce_unit_leaf(UnitRole::Economy, profile),
    ));

    // 8. Eco, the shared factory bootstrap and the strategy's plant expansion
    //    (`taskmanagebuildings.cpp:1015-1021,1071-1142`, G1/G2 of
    //    `docs/ai/build-strategy-oracle.md` §4).
    branches.extend(profile_factory_branches(&profile));

    // 10. Eco, power: the generators first (2 fuel → 1 power), a station when the
    //     builder cannot raise generators.
    branches.push(guard_leaf(
        "PowerShortage",
        conditions::power_shortage,
        build_building_leaf(UnitType::PowerGenerator),
    ));
    branches.push(guard_leaf(
        "PowerShortage",
        conditions::power_shortage,
        build_building_leaf(UnitType::PowerStation),
    ));

    // 11. Defence: the defensive strategy raises its turrets (§2.1 Defensive orders).
    for structure in profile.defense {
        branches.push(guard_leaf(
            "BuildingCountBelow",
            move |blackboard| conditions::building_count_below(blackboard, *structure, 1),
            build_building_leaf(*structure),
        ));
    }

    // 11b. Owner task 2026-12-18 (rule 3): an Engineer pulls the connector chain toward
    //      a still-building structure before it finishes. The built-component pass
    //      (4c) keeps its earlier priority; this advance pass runs once the defence
    //      lines have been placed.
    branches.push(advance_connection_branch());

    // 11c. Owner task 2026-12-19: an engineer or constructor left without work is
    //      offered the next construction in priority order (the need-driven branches
    //      above had their chance). The branch sits ahead of reconnaissance so other
    //      requests cannot starve the idle builder for the whole turn; the complex's
    //      materials decide whether the order can be paid for.
    branches.push(dispatch_idle_builders_leaf(profile));

    // 12. Reconnaissance: the surveyor marks the resources no mine covers yet.
    branches.push(guard_leaf(
        "SurveyorIdle",
        move |blackboard| conditions::surveyor_idle(blackboard, aggression.fog_survey),
        survey_resource_leaf(aggression.fog_survey),
    ));

    // 13b. Reconnaissance of a scout strategy: the idle scouts walk out to the
    //      resources no mine covers yet (§1.3; cycle-2 fix 1 turned this on for the
    //      horde).
    if profile.scout_screen {
        branches.push(guard_leaf(
            "ScoutsIdle",
            conditions::scouts_idle,
            scout_resources_leaf(),
        ));
    }

    // 13c. Proactive per-type reconnaissance: the searcher of each threat type
    //      (THREAT_PROFILES) takes its Move/patrol into the sea, sky, land frontier
    //      or the own base perimeter. The probes run even with zero knowledge
    //      (RECON_BASE) and never substitute radar for the infiltration perimeter.
    branches.extend(conjuncture_recon_branches());

    // 14. Nothing left this turn.
    branches.push(end_turn_leaf());

    BehaviorTree::new(with_goal_task_readonly(with_value_weights(
        Box::new(ReactiveSelector::new(branches)),
        profile.value,
    )))
    .with_name("TrainingStrategy")
    .with_step_budget(BT_MAX_OPERATIONS as usize)
}
