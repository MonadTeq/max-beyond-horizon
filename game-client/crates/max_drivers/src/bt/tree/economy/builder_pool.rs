//! Builder-pool branches: keep at least two constructors and three engineers alive.
//!
//! Owner task 2026-12-18, rule 5 of `economy-placement-rules.md`. The oracle has no
//! hard-coded pool: it reproduces builders reactively through `TaskCreateBuilding::
//! RequestBuilder` → `TaskObtainUnits` → `TaskCreateUnit` (`taskcreatebuilding.cpp:111-128`,
//! `taskobtainunits.cpp:207-214`). The owner's explicit floor is a deliberate deviation
//! from the oracle.
//!
//! Split from `economy` under HR-2.2.

use super::*;

/// Minimum live constructors (owner task).
pub const MIN_CONSTRUCTORS: usize = 2;
/// Minimum live engineers (owner task).
pub const MIN_ENGINEERS: usize = 3;

/// The factories that can produce `unit_type` for the owner's builder floor.
///
/// A free factory is always preferred. When every compatible factory is busy with
/// other production, a busy one is preempted: the owner's minimum outranks the unit
/// that happened to be in its queue, otherwise a factory held by another production
/// task leaves the pool below its floor (observed in the 100-turn run).
fn builder_factories(blackboard: &AiBlackboard, unit_type: UnitType) -> Vec<ViewUnit> {
    let free: Vec<ViewUnit> = super::super::factories_needing_units(blackboard)
        .into_iter()
        .filter(|factory| max_core::can_build(factory.unit_type, unit_type))
        .collect();

    if !free.is_empty() {
        return free;
    }

    let mut busy: Vec<ViewUnit> = blackboard
        .own_producers()
        .into_iter()
        .filter(|factory| factory.hits > 0 && max_core::can_build(factory.unit_type, unit_type))
        .filter(|factory| factory.parent_unit.is_none())
        .filter(|factory| {
            matches!(
                factory.orders,
                UnitOrder::Build | UnitOrder::Await | UnitOrder::Sentry
            )
        })
        .filter(|factory| {
            !(factory.orders == UnitOrder::Build && factory.state == UnitOrderState::UnitReady)
        })
        .filter(|factory| factory.build_list.first().copied() != Some(unit_type))
        .filter(|factory| {
            blackboard.complex_of(factory).is_some_and(|complex| {
                complex.raw > super::super::FACTORY_MATERIAL_FLOOR
                    && complex.fuel > super::super::FACTORY_MATERIAL_FLOOR
            })
        })
        .cloned()
        .collect();

    busy.sort_by_key(|factory| factory.id);
    busy
}

/// Whether a factory can build `unit_type` for the owner's builder floor, idle or busy.
fn factory_can_produce(blackboard: &AiBlackboard, unit_type: UnitType) -> bool {
    !builder_factories(blackboard, unit_type).is_empty()
}

/// Whether the slot owns fewer than `minimum` units of `unit_type`, counting the ones a
/// factory has already queued for production.
fn pool_below(blackboard: &AiBlackboard, unit_type: UnitType, minimum: usize) -> bool {
    super::super::conditions::building_count_below(blackboard, unit_type, minimum)
}

/// `ORDER_BUILD` (`08/P4`) of a fixed unit type on every factory that is ready and can
/// build it.
fn produce_unit_type(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    unit_type: UnitType,
) -> Status {
    let factories = builder_factories(blackboard, unit_type);
    let mut produced = 0;

    for factory in factories {
        if !max_core::can_build(factory.unit_type, unit_type) {
            continue;
        }

        if already_issued(blackboard, &factory, UnitOrder::Build, factory.grid) {
            continue;
        }

        // The owner's acceleration ladder (docs/analysis/construction-acceleration.md §3.2).
        let build_rate = super::super::acceleration::factory_rate(blackboard, &factory, unit_type);
        let mut source = OrderSource::from_view(&factory);
        source.build_list = vec![unit_type];
        source.build_time = heuristics::turns(unit_type).clamp(1, 255) as u8;
        source.build_rate = build_rate;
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

        outbox.push(command);
        blackboard.mark_issued(UnitId(factory.id), UnitOrder::Build, factory.grid);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// [`produce_unit_type`] as a leaf.
pub fn produce_unit_type_leaf(unit_type: UnitType) -> BoxedNode<AiBlackboard> {
    action_leaf("ProduceBuilder", move |blackboard, outbox| {
        produce_unit_type(blackboard, outbox, unit_type)
    })
}

/// The two builder-pool branches, constructors first.
pub(crate) fn builder_pool_branches() -> Vec<BoxedNode<AiBlackboard>> {
    [
        (UnitType::Constructor, MIN_CONSTRUCTORS),
        (UnitType::Engineer, MIN_ENGINEERS),
    ]
    .into_iter()
    .map(|(unit_type, minimum)| {
        guard_leaf(
            "BuilderPoolBelow",
            move |blackboard| {
                pool_below(blackboard, unit_type, minimum)
                    && factory_can_produce(blackboard, unit_type)
            },
            produce_unit_type_leaf(unit_type),
        )
    })
    .collect()
}
