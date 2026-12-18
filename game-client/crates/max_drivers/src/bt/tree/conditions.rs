//! Condition catalogue of the tree: the predicates and their playact leaves.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral. Each predicate is the domain
//! function and each `*_leaf` constructor wraps it in a named [`playact::Condition`]
//! leaf (or a predicate for [`super::guard_leaf`]). The compile-time `Feature` switch
//! is folded at tree-construction time and is not a node (`playact-adoption.md` §1.2).

use super::*;

/// Always holds (a structural marker; the tree uses a `Succeed` leaf instead of a
/// condition where the branch is unconditional).
pub(crate) fn always(_blackboard: &AiBlackboard) -> bool {
    true
}

/// The announced phase is `phase`.
pub(crate) fn phase_is(blackboard: &AiBlackboard, phase: ViewPhaseKind) -> bool {
    blackboard.phase() == phase
}

/// At least one enemy unit is visible.
pub(crate) fn enemy_visible(blackboard: &AiBlackboard) -> bool {
    !blackboard.visible_enemies().is_empty()
}

/// No enemy unit is visible.
pub(crate) fn no_enemy_visible(blackboard: &AiBlackboard) -> bool {
    blackboard.visible_enemies().is_empty()
}

/// A visible enemy stands within `radius` (Chebyshev) of an own mobile unit.
pub(crate) fn threat_near_own_unit(blackboard: &AiBlackboard, radius: i16) -> bool {
    let threat = blackboard.threat_map();

    blackboard
        .own_mobile_units()
        .iter()
        .any(|unit| threat.threat_at(unit.grid, radius).is_some())
}

/// An own unit is damaged and can still move.
pub(crate) fn damaged_own_unit(blackboard: &AiBlackboard) -> bool {
    blackboard
        .view()
        .map(|view| view.own_units.iter().any(|unit| unit.damaged_this_turn))
        .unwrap_or(false)
}

/// The slot owns at least one military unit (an armed mobile unit, `ammo > 0`).
pub(crate) fn own_army_at_least_one(blackboard: &AiBlackboard) -> bool {
    blackboard
        .own_mobile_units()
        .iter()
        .any(|unit| unit.ammo > 0)
}

/// The slot owns **fewer** than `count` armed mobile units.
pub(crate) fn armed_units_below(blackboard: &AiBlackboard, count: u32) -> bool {
    (armed_units(blackboard).len() as u32) < count
}

/// Some own mobile unit stands on a cell the threat rings mark lethal
/// (`T(c) ≥ hits`, analyst's §3.3).
pub(crate) fn threatened_own_unit(blackboard: &AiBlackboard) -> bool {
    let threat = blackboard.threat_map();

    blackboard
        .own_mobile_units()
        .iter()
        .any(|unit| threat.is_lethal_for(unit))
}

/// Cycle 6: an armed unit carries a `MoveToAttack` whose target is gone or out of
/// reach with no route — a dead order that would park it for the rest of the match.
pub(crate) fn stale_attack_order(blackboard: &AiBlackboard) -> bool {
    blackboard
        .own_mobile_units()
        .iter()
        .any(|unit| attack_order_is_stale(blackboard, unit))
}

/// A visible enemy can be engaged by the group with the oracle's demand rule
/// (`projected ≥ hits × demand/4`, `combat.rs:305-356`).
pub(crate) fn can_engage(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> bool {
    pick_engagement(blackboard, max_range, demand_quarters, euclidean).is_some()
}

/// No visible enemy can be shot yet and the group can march to one: the approach
/// phase of the oracle's `TaskAttack` (`GATHER_FORCES → ADVANCE`,
/// `combat.rs:1490-1654`).
pub(crate) fn can_advance(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> bool {
    pick_advance(
        blackboard,
        max_range,
        demand_quarters,
        remember,
        search,
        gather,
        release,
    )
    .is_some()
}

/// The finish-off condition: the own army's military value is at least `ratio` times
/// the visible enemy's and a target is known.
pub(crate) fn finish_off(blackboard: &AiBlackboard, ratio: i32) -> bool {
    finish_target(blackboard, ratio).is_some()
}

/// An attribute upgrade is affordable with the team's **earned** gold and one was
/// not bought from this snapshot yet.
pub(crate) fn upgrade_available(blackboard: &AiBlackboard) -> bool {
    !blackboard.upgrade_issued() && blackboard.view().is_some_and(|view| view.economy.gold > 0)
}

/// A visible gold deposit exists.
pub(crate) fn gold_ore_known(blackboard: &AiBlackboard) -> bool {
    blackboard.view().is_some_and(|view| {
        view.map.resources.iter().any(|resource| {
            resource.kind == max_core::map::ResourceKind::Gold && resource.amount > 0
        })
    })
}

/// A finished construction waits for its exit order.
pub(crate) fn finished_work_ready(blackboard: &AiBlackboard) -> bool {
    !finished_work(blackboard).is_empty()
}

/// An own mobile unit parks on an own factory's exit ring.
///
/// That unit must leave the ring before the factory can release (or keep releasing)
/// queued work; the oracle's `TaskActivate` asks the AI to clear the zone in that case
/// (`taskactivate.cpp:168-185`, `TaskClearZone`).
pub(crate) fn factory_exit_blocked(blackboard: &AiBlackboard) -> bool {
    super::construction::factory_exit_blocked(blackboard)
}

/// A factory has an empty queue and its complex can pay for a unit.
pub(crate) fn factory_needs_unit(blackboard: &AiBlackboard) -> bool {
    !factories_needing_units(blackboard).is_empty()
}

/// An own mine's extraction split differs from the tree's allocation policy.
pub(crate) fn mine_needs_allocation(blackboard: &AiBlackboard, fallback: bool) -> bool {
    mine_allocations(blackboard, fallback)
        .iter()
        .any(|(mine, split)| allocation_differs(mine, split))
}

/// A team complex runs a power deficit (`Complex::power ≤ 0`).
pub(crate) fn power_shortage(blackboard: &AiBlackboard) -> bool {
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

/// The slot owns no factory at all.
pub(crate) fn factory_missing(blackboard: &AiBlackboard) -> bool {
    blackboard.own_producers().is_empty()
}

/// A visible resource cell is outside every own mine's window and the slot has fewer
/// than `target` mines.
pub(crate) fn mines_below(blackboard: &AiBlackboard, target: usize) -> bool {
    blackboard.own_mines().len() < target && !unmined_resources(blackboard).is_empty()
}

/// How many `unit_type` buildings the base plan already counts.
///
/// Own structures plus the ones a builder has already started: a builder's
/// `build_list` while the site is running (`is_building`). A builder that is still
/// walking to the anchor is **not** counted here: its branch must stay enabled so the
/// same builder can resume the walk/build next turn (the committed `construction_sites`
/// intent keeps it on that site). Starting a second copy is prevented inside
/// `build_building`, which prefers the builder already committed to the type.
fn counted_buildings(blackboard: &AiBlackboard, unit_type: UnitType) -> usize {
    let units = blackboard.own_units();
    let owned = units
        .iter()
        .filter(|unit| unit.unit_type == unit_type)
        .count();
    let in_progress = units
        .iter()
        .filter(|unit| unit.build_list.contains(&unit_type))
        .count();

    owned + in_progress
}

/// The slot owns fewer than `count` units of `unit_type`.
pub(crate) fn building_count_below(
    blackboard: &AiBlackboard,
    unit_type: UnitType,
    count: usize,
) -> bool {
    counted_buildings(blackboard, unit_type) < count
}

/// The slot's expansion demand for a plant: `floor(factory_count / divisor)`.
pub(crate) fn plant_expansion_below(
    blackboard: &AiBlackboard,
    unit_type: UnitType,
    divisor: usize,
) -> bool {
    let factory_count = blackboard.own_producers().len();

    if divisor == 0 {
        return false;
    }

    let demand = factory_count / divisor;
    let owned = counted_buildings(blackboard, unit_type);

    owned < demand
}

/// Whether the two bootstrap plants exist (`LIGHTPLT` and `LANDPLT`), the gate of the
/// oracle's support block (`taskmanagebuildings.cpp:1032`).
pub(crate) fn bootstrap_plants_present(blackboard: &AiBlackboard) -> bool {
    let units = blackboard.own_units();

    [UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant]
        .into_iter()
        .all(|plant| units.iter().any(|unit| unit.unit_type == plant))
}

/// The complex with the most own stationary buildings (lowest id on a tie).
///
/// A detached building forms a complex of its own, so `complex.is_none()` does not
/// identify it: the base is the complex that holds the bulk of the buildings.
pub(crate) fn primary_complex(blackboard: &AiBlackboard) -> Option<i16> {
    let mut counts: std::collections::BTreeMap<i16, usize> = std::collections::BTreeMap::new();

    for unit in blackboard.own_units() {
        if unit.hits > 0 && unit.flags & unit_flags::STATIONARY != 0 {
            if let Some(complex) = unit.complex {
                *counts.entry(complex).or_insert(0) += 1;
            }
        }
    }

    let mut best: Option<(i16, usize)> = None;

    for (complex, count) in counts {
        if best.is_none_or(|(_, best_count)| count > best_count) {
            best = Some((complex, count));
        }
    }

    best.map(|(complex, _)| complex)
}

/// Whether an own stationary building stands outside the primary base complex.
///
/// The oracle's base manager reconnects those with `CNCT_4W` (`TaskConnectionAssistant`
/// → `TaskManageBuildings::ReconnectBuildings`); an isolated plant shares neither power
/// nor cargo with the base.
pub(crate) fn station_detached(blackboard: &AiBlackboard) -> bool {
    let Some(primary) = primary_complex(blackboard) else {
        return false;
    };

    blackboard.own_units().iter().any(|unit| {
        unit.hits > 0
            && unit.flags & unit_flags::STATIONARY != 0
            && unit.unit_type != UnitType::Connector
            && unit.complex != Some(primary)
    })
}

/// A detached own building and an Engineer that can place the next connector
/// (`TaskManageBuildings::ReconnectBuildings`, `taskmanagebuildings.cpp:2441-2519`,
/// the built component pass).
pub(crate) fn connector_needed(blackboard: &AiBlackboard) -> bool {
    super::construction::connection_needed(blackboard)
}

/// An unconnected construction site and an Engineer that can pull the connector chain
/// toward it while the structure is still building (`taskmanagebuildings.cpp:2454-2473`).
pub(crate) fn advance_connector_needed(blackboard: &AiBlackboard) -> bool {
    super::construction::advance_connection_needed(blackboard)
}

/// An own surveyor can still be ordered and there is either a resource cell not
/// mined yet or, with `explore`, an unscouted frontier to walk.
pub(crate) fn surveyor_idle(blackboard: &AiBlackboard, explore: bool) -> bool {
    blackboard
        .own_surveyors()
        .into_iter()
        .any(heuristics::can_be_ordered)
        && (!unmined_resources(blackboard).is_empty() || explore)
}

/// An own **scout** can still be ordered.
pub(crate) fn scouts_idle(blackboard: &AiBlackboard) -> bool {
    blackboard
        .own_units()
        .iter()
        .any(|unit| unit.unit_type == UnitType::Scout && heuristics::can_be_ordered(unit))
}

/// [`reserve_below_quota`]: the value of the armed enemies visible within `radius`
/// of the hub, against `goal_percent` of it that the home defense is worth.
pub(crate) fn reserve_below_quota(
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

// ---------------------------------------------------------------------------
// Named playact condition leaves
// ---------------------------------------------------------------------------

/// A never-failing condition leaf.
pub fn always_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("Always", always)
}

/// The announced phase is `phase`.
pub fn phase_is_leaf(phase: ViewPhaseKind) -> BoxedNode<AiBlackboard> {
    condition_leaf("PhaseIs", move |blackboard| phase_is(blackboard, phase))
}

/// At least one enemy unit is visible.
pub fn enemy_visible_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("EnemyVisible", enemy_visible)
}

/// No enemy unit is visible.
pub fn no_enemy_visible_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("NoEnemyVisible", no_enemy_visible)
}

/// A visible enemy stands within `radius` (Chebyshev) of an own mobile unit.
pub fn threat_near_own_unit_leaf(radius: i16) -> BoxedNode<AiBlackboard> {
    condition_leaf("ThreatNearOwnUnit", move |blackboard| {
        threat_near_own_unit(blackboard, radius)
    })
}

/// An own unit is damaged and can still move.
pub fn damaged_own_unit_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("DamagedOwnUnit", damaged_own_unit)
}

/// The slot owns at least one military unit.
pub fn own_army_at_least_one_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("OwnArmyAtLeastOne", own_army_at_least_one)
}

/// The slot owns fewer than `count` armed mobile units.
pub fn armed_units_below_leaf(count: u32) -> BoxedNode<AiBlackboard> {
    condition_leaf("ArmedUnitsBelow", move |blackboard| {
        armed_units_below(blackboard, count)
    })
}

/// The home defense is thinner than the threat quota of the reserve.
pub fn reserve_below_quota_leaf(radius: i16, goal_percent: i32) -> BoxedNode<AiBlackboard> {
    condition_leaf("ReserveBelowQuota", move |blackboard| {
        reserve_below_quota(blackboard, radius, goal_percent)
    })
}

/// Some own mobile unit stands on a lethal cell.
pub fn threatened_own_unit_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("ThreatenedOwnUnit", threatened_own_unit)
}

/// An armed unit carries a dead `MoveToAttack` order.
pub fn stale_attack_order_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("StaleAttackOrder", stale_attack_order)
}

/// A visible enemy can be engaged with the oracle's demand rule.
pub fn can_engage_leaf(
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> BoxedNode<AiBlackboard> {
    condition_leaf("CanEngage", move |blackboard| {
        can_engage(blackboard, max_range, demand_quarters, euclidean)
    })
}

/// No visible enemy can be shot yet and the group can march to one.
pub fn can_advance_leaf(
    max_range: i16,
    demand_quarters: i32,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> BoxedNode<AiBlackboard> {
    condition_leaf("CanAdvance", move |blackboard| {
        can_advance(
            blackboard,
            max_range,
            demand_quarters,
            remember,
            search,
            gather,
            release,
        )
    })
}

/// The finish-off condition.
pub fn finish_off_condition_leaf(ratio: i32) -> BoxedNode<AiBlackboard> {
    condition_leaf("FinishOff", move |blackboard| finish_off(blackboard, ratio))
}

/// An attribute upgrade is affordable and not bought from this snapshot yet.
pub fn upgrade_available_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("UpgradeAvailable", upgrade_available)
}

/// A visible gold deposit exists.
pub fn gold_ore_known_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("GoldOreKnown", gold_ore_known)
}

/// A finished construction waits for its exit order.
pub fn finished_work_ready_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("FinishedWorkReady", finished_work_ready)
}

/// A factory has an empty queue and its complex can pay for a unit.
pub fn factory_needs_unit_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("FactoryNeedsUnit", factory_needs_unit)
}

/// An own mine's extraction split differs from the tree's allocation policy.
pub fn mine_needs_allocation_leaf(fallback: bool) -> BoxedNode<AiBlackboard> {
    condition_leaf("MineNeedsAllocation", move |blackboard| {
        mine_needs_allocation(blackboard, fallback)
    })
}

/// A team complex runs a power deficit.
pub fn power_shortage_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("PowerShortage", power_shortage)
}

/// The slot owns no factory at all.
pub fn factory_missing_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("FactoryMissing", factory_missing)
}

/// A visible resource cell is outside every own mine's window and the slot has fewer
/// than `target` mines.
pub fn mines_below_leaf(target: usize) -> BoxedNode<AiBlackboard> {
    condition_leaf("MinesBelow", move |blackboard| {
        mines_below(blackboard, target)
    })
}

/// The slot owns fewer than `count` units of `unit_type`.
pub fn building_count_below_leaf(unit_type: UnitType, count: usize) -> BoxedNode<AiBlackboard> {
    condition_leaf("BuildingCountBelow", move |blackboard| {
        building_count_below(blackboard, unit_type, count)
    })
}

/// The slot's expansion demand for a plant.
pub fn plant_expansion_below_leaf(unit_type: UnitType, divisor: usize) -> BoxedNode<AiBlackboard> {
    condition_leaf("PlantExpansionBelow", move |blackboard| {
        plant_expansion_below(blackboard, unit_type, divisor)
    })
}

/// An own surveyor can still be ordered and there is work for it.
pub fn surveyor_idle_leaf(explore: bool) -> BoxedNode<AiBlackboard> {
    condition_leaf("SurveyorIdle", move |blackboard| {
        surveyor_idle(blackboard, explore)
    })
}

/// An own scout can still be ordered.
pub fn scouts_idle_leaf() -> BoxedNode<AiBlackboard> {
    condition_leaf("ScoutsIdle", scouts_idle)
}
