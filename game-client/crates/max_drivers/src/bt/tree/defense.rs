//! Conjuncture-driven per-type defense branches of the training tree
//! (`docs/ai/defense-conjuncture-strategy.md` §5, §8.3).
//!
//! The branch reads the blackboard's [`AiBlackboard::defense_weights`] and lets a
//! playact [`playact::UtilitySelector`] choose one of the four countermeasure
//! subtrees by weight — the same ranking as `dominant(T)`, with declaration-order
//! ties. The chosen subtree raises the type's countermeasure structure and, when
//! the home reserve is short, queues a type-matched reserve unit. Nothing here
//! consumes the driver's RNG; two runs of one seed produce the same batch.

use max_core::enums::{UnitOrder, UnitType};
use max_core::observer::ViewUnit;
use max_core::order_build::{order_from_source, OrderSource};
use max_core::unit::UnitId;
use playact::{BoxedNode, ReactiveSelector, UtilityChild, UtilityCurve, UtilitySelector};

use crate::bt::utility::unit_interval;
use crate::conjuncture::{ThreatType, THREAT_PROFILES};

use super::*;

/// How many factory-built countermeasure units a threatened type keeps in reserve.
///
/// The countermeasure structures are not part of the reserve count: they have their
/// own branch. The target is the reserve term of `defense-conjuncture-strategy.md`
/// §5; a quiet conjuncture never reaches this branch.
pub(crate) const COUNTERMEASURE_RESERVE_TARGET: usize = 2;

/// Structures a threatened type raises before it falls back to reserve production.
///
/// The mobile reserve of a type is produced by an existing factory; the supporting
/// plant is part of the countermeasure where the type's roster needs one
/// (`Shipyard` for the sea reserve, `TrainingHall` for the infiltration guards).
fn countermeasure_structures(threat_type: ThreatType) -> &'static [UnitType] {
    match threat_type {
        ThreatType::Naval => &[UnitType::GunTurret, UnitType::Shipyard],
        ThreatType::Air => &[UnitType::AntiAir],
        ThreatType::Ground => &[
            UnitType::GunTurret,
            UnitType::Artillery,
            UnitType::MissileLauncher,
        ],
        ThreatType::Infiltration => &[UnitType::TrainingHall],
    }
}

/// `true` while at least one per-type defense weight is positive.
fn threat_active(blackboard: &AiBlackboard) -> bool {
    blackboard
        .defense_weights()
        .iter()
        .any(|weight| *weight > 0)
}

/// The defense branch of the training tree: a `UtilitySelector` over the four
/// per-type countermeasure subtrees, scored by `defense_weight(T)`.
///
/// The selector's scores are the min-max shifted integer weights in `[0, 1]`, the
/// same transformation as [`crate::bt::utility`]; equal weights resolve to the
/// earlier child, so the tie order is [`ThreatType::ALL`] (the `dominant` order).
pub(crate) fn conjuncture_defense_branch(profile: &StrategyProfile) -> BoxedNode<AiBlackboard> {
    let mut children = Vec::with_capacity(ThreatType::COUNT);

    for threat_type in ThreatType::ALL {
        let index = threat_type.index();
        let branch = defense_type_branch(threat_type, profile);
        let score = move |context: &playact::Context<'_, AiBlackboard>| {
            let weights = context.world_ref().defense_weights();
            let minimum = weights.iter().copied().min().unwrap_or(0);
            let maximum = weights.iter().copied().max().unwrap_or(0);

            unit_interval(weights[index], minimum, maximum)
        };

        children.push(
            UtilityChild::new(score, branch)
                .with_curve(UtilityCurve::Linear)
                .with_weight(1.0),
        );
    }

    let selector = Box::new(
        UtilitySelector::new(children)
            .with_name("DefenseConjuncture")
            .with_hysteresis(0.0),
    );

    guard_leaf("ConjunctureThreat", threat_active, selector)
}

/// One type's countermeasure subtree: raise the missing structures first, then
/// queue the type-matched reserve.
fn defense_type_branch(
    threat_type: ThreatType,
    profile: &StrategyProfile,
) -> BoxedNode<AiBlackboard> {
    let mut actions: Vec<BoxedNode<AiBlackboard>> = Vec::new();

    for structure in countermeasure_structures(threat_type).iter().copied() {
        actions.push(guard_leaf(
            "ConjunctureStructureBelow",
            move |blackboard| conditions::building_count_below(blackboard, structure, 1),
            build_building_leaf(structure),
        ));
    }

    let quota_radius = profile.aggression.threat_radius + 2;
    let goal_percent = profile.reserve_goal_percent();

    actions.push(guard_leaf(
        "ConjunctureReserveNeeded",
        move |blackboard| reserve_needed(blackboard, threat_type, quota_radius, goal_percent),
        produce_countermeasure_leaf(threat_type, *profile),
    ));

    if threat_type == ThreatType::Infiltration {
        actions.push(guard_leaf(
            "ConjunctureInfiltrationGuard",
            super::recon::infiltration_guard_available,
            super::recon::perimeter_patrol_leaf(),
        ));
    }

    Box::new(ReactiveSelector::new(actions).with_name(format!("Defend{}", threat_type.name())))
}

/// The per-type reserve is needed while the type's factory-built countermeasure
/// roster is below the reserve target, or while the home defense is below the
/// oracle quota.
fn reserve_needed(
    blackboard: &AiBlackboard,
    threat_type: ThreatType,
    quota_radius: i16,
    goal_percent: i32,
) -> bool {
    let roster = THREAT_PROFILES[threat_type.index()].countermeasure;
    let reserve: usize = roster
        .iter()
        .copied()
        .filter(|unit_type| {
            max_core::production::builder_type(*unit_type)
                .is_some_and(max_core::production::is_factory)
        })
        .map(|unit_type| own_and_queued_count(blackboard, unit_type))
        .sum();

    reserve < COUNTERMEASURE_RESERVE_TARGET
        || conditions::reserve_below_quota(blackboard, quota_radius, goal_percent)
}

/// `ORDER_BUILD` on every factory that can build a type-matched reserve unit.
fn produce_countermeasure_leaf(
    threat_type: ThreatType,
    profile: StrategyProfile,
) -> BoxedNode<AiBlackboard> {
    action_leaf("ProduceConjunctureReserve", move |blackboard, outbox| {
        produce_countermeasure(blackboard, outbox, threat_type, &profile)
    })
}

/// Queues the type's countermeasure unit on every factory that can build one.
fn produce_countermeasure(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    threat_type: ThreatType,
    profile: &StrategyProfile,
) -> Status {
    let factories = factories_needing_units(blackboard);
    let mut produced = 0;

    for factory in factories {
        let Some(unit_type) = countermeasure_type_for(blackboard, &factory, threat_type, profile)
        else {
            continue;
        };

        if already_issued(blackboard, &factory, UnitOrder::Build, factory.grid) {
            continue;
        }

        // The owner's acceleration ladder (docs/analysis/construction-acceleration.md §3.2).
        let build_rate = super::acceleration::factory_rate(blackboard, &factory, unit_type);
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

/// The best type-matched countermeasure unit `factory` can build: highest profile
/// production weight, fewer owned copies, then the profile roster order.
fn countermeasure_type_for(
    blackboard: &AiBlackboard,
    factory: &ViewUnit,
    threat_type: ThreatType,
    profile: &StrategyProfile,
) -> Option<UnitType> {
    let roster = THREAT_PROFILES[threat_type.index()].countermeasure;
    let mut best: Option<(i32, usize, usize, UnitType)> = None;

    for (order, unit_type) in roster.iter().copied().enumerate() {
        if !max_core::can_build(factory.unit_type, unit_type) {
            continue;
        }

        let weight = profile.production_weight(unit_type);
        let owned = own_and_queued_count(blackboard, unit_type);
        let better = best.is_none_or(|(best_weight, best_owned, best_order, _)| {
            weight > best_weight
                || (weight == best_weight
                    && (owned < best_owned || (owned == best_owned && order < best_order)))
        });

        if better {
            best = Some((weight, owned, order, unit_type));
        }
    }

    best.map(|(_, _, _, unit_type)| unit_type)
}

/// Own units plus units already queued on a factory (`build_list`).
fn own_and_queued_count(blackboard: &AiBlackboard, unit_type: UnitType) -> usize {
    blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == unit_type || unit.build_list.contains(&unit_type))
        .count()
}
