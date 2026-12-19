//! The reference driver's behavior-tree leaves and helpers on the playact 0.5 engine
//! (`ai-plugin-design.md` §4.6.8, `playact-adoption.md`).
//!
//! The generic engine is playact: the reactive composites (`ReactiveSelector`),
//! the decorators (`Guard`/`Inverter`/`AlwaysSucceed`), the typed blackboard and the
//! per-tick step budget. The tactical ranking of the leaves uses playact's
//! `UtilitySelector` over the heuristic scores ([`super::utility`]). This module keeps
//! the **business logic** of the tree:
//!
//! * the shared helper predicates of the leaves (`is_moving`, `can_be_ordered`,
//!   `already_issued`, `armed_units`, …);
//! * the factory branches of a strategy profile;
//! * the thin constructors that wrap an action or condition function in a named
//!   playact leaf, staged against the typed outbox slot.
//!
//! `W` = [`AiBlackboard`], `C` = `max_core::input::Command`, exactly the playact shape
//! the design recommends: a tick reacts to the events/phases of the blackboard and
//! writes commands into the `Key<CommandBuffer<Command>>` outbox.

use std::collections::BTreeSet;

use max_core::enums::{unit_flags, AiStrategy, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, Packet09TeamState, Packet10UpgradeUnitType};
use max_core::observer::{ViewEnemyUnit, ViewPhaseKind, ViewUnit};
use max_core::order_build::{move_order_from_source, order_from_source, OrderSource};
use max_core::unit::UnitId;
use max_core::{UnitValues, MAP_HEIGHT, MAP_WIDTH};

use playact::{BoxedNode, CommandBuffer, Status};

use super::blackboard::{self, AiBlackboard};
use super::heuristics;
use super::profile::StrategyProfile;

/// The command staging area of one leaf evaluation.
pub(crate) type Outbox = CommandBuffer<Command>;

/// Wraps a condition function in a named playact [`playact::Condition`] leaf.
pub(crate) fn condition_leaf<F>(name: &'static str, test: F) -> BoxedNode<AiBlackboard>
where
    F: Fn(&AiBlackboard) -> bool + Send + 'static,
{
    Box::new(playact::Condition::new(name, move |context| {
        test(context.world_ref())
    }))
}

/// Wraps a condition function in a named playact [`playact::Guard`] around `child`.
pub(crate) fn guard_leaf<P>(
    name: &'static str,
    test: P,
    child: BoxedNode<AiBlackboard>,
) -> BoxedNode<AiBlackboard>
where
    P: Fn(&AiBlackboard) -> bool + Send + 'static,
{
    Box::new(playact::Guard::new(move |context| test(context.world_ref()), child).with_name(name))
}

/// Wraps an action function in a named playact [`playact::Action`] leaf.
///
/// The leaf spends one unit of the playact step budget. When the budget is exhausted it
/// marks the world and fails instead of spinning (§4.6.7 self-protection). Commands the
/// function writes to the staged buffer are appended to the typed blackboard outbox.
pub(crate) fn action_leaf<F>(name: &'static str, run: F) -> BoxedNode<AiBlackboard>
where
    F: Fn(&mut AiBlackboard, &mut Outbox) -> Status + Send + 'static,
{
    Box::new(playact::Action::new(
        name,
        move |context: &mut playact::Context<'_, AiBlackboard>| {
            if !context.consume_step() {
                context.world().mark_budget_exhausted();

                return Status::Failure;
            }

            context.world().count_operation();

            let mut staged = Outbox::new();
            let status = run(context.world(), &mut staged);

            if !staged.is_empty() {
                context
                    .blackboard()
                    .get_or_insert_with(&blackboard::COMMAND_OUTBOX, Outbox::new)
                    .extend(staged.into_vec());
            }

            status
        },
    ))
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
pub(crate) fn factory_branches(profile: &StrategyProfile) -> Vec<BoxedNode<AiBlackboard>> {
    let mut branches: Vec<BoxedNode<AiBlackboard>> = Vec::new();

    for plant in [UnitType::LightVehiclePlant, UnitType::HeavyVehiclePlant] {
        branches.push(guard_leaf(
            "BuildingCountBelow",
            move |blackboard| conditions::building_count_below(blackboard, plant, 1),
            build_building_leaf(plant),
        ));
    }

    // The oracle's support block (`taskmanagebuildings.cpp:1032-1051`): once both the
    // light and the heavy plant stand, the base raises the air plant, a habitat, a
    // greenhouse and a research centre before the strategy's own plant expansion.
    // Without this continuation the tree stops at the starting row and its builders
    // never receive another `Build` after the first mine.
    for building in [
        UnitType::AirUnitsPlant,
        UnitType::Habitat,
        UnitType::EcoSphere,
        UnitType::ResearchCentre,
    ] {
        branches.push(guard_leaf(
            "BuildingCountBelow",
            move |blackboard| {
                conditions::bootstrap_plants_present(blackboard)
                    && conditions::building_count_below(blackboard, building, 1)
            },
            build_building_leaf(building),
        ));
    }

    for plant in profile.plants {
        if matches!(
            plant,
            UnitType::AirUnitsPlant | UnitType::Shipyard | UnitType::TrainingHall
        ) {
            branches.push(guard_leaf(
                "BuildingCountBelow",
                move |blackboard| conditions::building_count_below(blackboard, *plant, 1),
                build_building_leaf(*plant),
            ));
        }
    }

    let expansion_divisor = match profile.strategy {
        AiStrategy::Missiles | AiStrategy::Random => 0,
        AiStrategy::FastAttack => 6,
        _ => 3,
    };

    if expansion_divisor > 0 {
        for plant in profile.plants {
            branches.push(guard_leaf(
                "PlantExpansionBelow",
                move |blackboard| {
                    conditions::plant_expansion_below(blackboard, *plant, expansion_divisor)
                },
                build_building_leaf(*plant),
            ));
        }
    }

    // The repair shops of `taskmanagebuildings.cpp:1145-1163`: one per producer line.
    // The water shop (`DOCK`) and the naval branch are left out while the tree has no
    // water-aware site search (`flat_site` is land-only).
    for (producer, shop) in [
        (UnitType::HeavyVehiclePlant, UnitType::Depot),
        (UnitType::AirUnitsPlant, UnitType::Hangar),
        (UnitType::TrainingHall, UnitType::Barracks),
    ] {
        branches.push(guard_leaf(
            "BuildingCountBelow",
            move |blackboard| {
                !conditions::building_count_below(blackboard, producer, 1)
                    && conditions::building_count_below(blackboard, shop, 1)
            },
            build_building_leaf(shop),
        ));
    }

    branches
}

/// The base-connection branch of the tree: a detached own building is pulled into the
/// complex one `CNCT_4W` at a time (the oracle's `TaskConnectionAssistant` →
/// `TaskManageBuildings::ReconnectBuildings`).
pub(crate) fn base_connection_branch() -> BoxedNode<AiBlackboard> {
    guard_leaf(
        "ConnectorNeeded",
        conditions::connector_needed,
        reconnect_building_leaf(),
    )
}

/// The advance-connection branch: an Engineer pulls the connector chain toward a
/// planned or still-running construction site before the structure finishes
/// (owner task 2026-12-18, rule 3 of `economy-placement-rules.md`).
pub(crate) fn advance_connection_branch() -> BoxedNode<AiBlackboard> {
    guard_leaf(
        "AdvanceConnectorNeeded",
        conditions::advance_connector_needed,
        reconnect_building_leaf(),
    )
}

// The `tree` body is split by concern into child modules (HR-2.2); the leaves
// are re-exported below so a strategy can be composed from the catalogue.
mod acceleration;
mod actions;
mod combat;
pub(crate) mod conditions;
mod construction;
mod defense;
mod economy;
mod endgame;
mod events;
mod recon;

// Action leaves.
pub use self::actions::{
    attack_nearest_enemy_leaf, end_turn_leaf, hold_position_leaf, release_stale_attacks_leaf,
    retreat_by_rings_leaf, retreat_from_threat_leaf, scout_nearest_resource_leaf,
};
pub use self::combat::{advance_on_enemy_leaf, engage_priority_target_leaf};
pub(crate) use self::construction::active_builder_needs_materials;
pub use self::construction::{
    build_building_leaf, clear_factory_exits_leaf, dispatch_idle_builders_leaf,
    reconnect_building_leaf, release_finished_work_leaf, supply_active_builders_leaf,
};
pub(crate) use self::defense::conjuncture_defense_branch;
pub use self::economy::{
    allocate_mining_leaf, buy_upgrade_leaf, produce_unit_leaf, scout_resources_leaf,
    survey_resource_leaf,
};
pub(crate) use self::economy::{builder_pool_branches, storage_branches};
pub use self::endgame::finish_off_leaf;
pub(crate) use self::recon::conjuncture_recon_branches;

// Event-driven leaves (playact `EventKey` queues, `OnEvent`/`WaitForEvent`/`OnBroadcastEvent`).
pub use self::events::{
    event_pending_leaf, event_reaction_leaf, interrupt_on_broadcast_leaf, interrupt_on_event_leaf,
};

// Condition leaves.
pub use self::conditions::{
    always_leaf, armed_units_below_leaf, building_count_below_leaf, can_advance_leaf,
    can_engage_leaf, damaged_own_unit_leaf, enemy_visible_leaf, factory_missing_leaf,
    factory_needs_unit_leaf, finish_off_condition_leaf, finished_work_ready_leaf,
    gold_ore_known_leaf, mine_needs_allocation_leaf, mines_below_leaf, no_enemy_visible_leaf,
    own_army_at_least_one_leaf, phase_is_leaf, plant_expansion_below_leaf, power_shortage_leaf,
    reserve_below_quota_leaf, scouts_idle_leaf, stale_attack_order_leaf, surveyor_idle_leaf,
    threat_near_own_unit_leaf, threatened_own_unit_leaf, upgrade_available_leaf,
};

// Shared helper predicates imported into the tree root for the leaf modules.
use self::combat::can_be_redirected;
use self::combat::pick_advance;
use self::combat::pick_engagement;
use self::combat::standoff_cell;
use self::combat::within_weapon_reach;
use self::economy::allocation_differs;
use self::economy::mine_allocations;
pub use self::economy::MiningSplit;
pub use self::economy::UnitRole;
pub use self::economy::FACTORY_MATERIAL_FLOOR;
pub use self::economy::MINE_CAPACITY;
pub use self::economy::MINE_FUEL_GENERATOR_CAP;
pub use self::economy::MINE_FUEL_HEADROOM;
pub use self::economy::MINE_FUEL_PER_GENERATOR;
pub use self::economy::MINE_GOLD_REFINERY_SHARE;
pub use self::economy::MINE_GOLD_SHARE;
use self::endgame::finish_target;
pub(crate) use self::factory_branches as profile_factory_branches;
