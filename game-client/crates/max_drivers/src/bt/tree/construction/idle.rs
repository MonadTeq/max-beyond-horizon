//! Idle-builder dispatch: every idle engineer and constructor is offered the next
//! construction order by priority.
//!
//! Owner task 2026-12-19: the reference AI must check its idle engineers and
//! constructors every turn and keep them building while the complex has materials.
//! The branches before this leaf serve the declared needs and threats; this leaf is
//! the last construction branch, so a builder left without work spends the surplus
//! on the most useful structure the strategy still lacks. The head of the ladder
//! follows the task arbiter's current need (Integrity, Defense, Economy,
//! Utilization, Score) and then the fixed priority order.
//!
//! The dispatch handles one builder per branch call: the host polls the tree
//! repeatedly in a team turn, and after the first order the builder is no longer
//! idle. A builder that is walking to a committed site carries the blackboard intent
//! and is skipped, so the branch never re-tasks a builder that already has work.

use super::*;

use max_core::{cargo_type_of, CargoType};

use crate::bt::profile::StrategyProfile;
use crate::goal::NeedKind;

/// Fill targets of the idle builders, in priority order. The dedicated branches
/// already cover the needs below these counts; the idle dispatch tops the base up
/// and then keeps spending the surplus (the owner's "never idle while the complex
/// has materials").
const FILL_TARGETS: [(UnitType, usize); 22] = [
    (UnitType::GunTurret, 4),
    (UnitType::AntiAir, 3),
    (UnitType::MissileLauncher, 2),
    (UnitType::Artillery, 2),
    (UnitType::PowerGenerator, 4),
    (UnitType::PowerStation, 2),
    (UnitType::MaterialStorage, 4),
    (UnitType::FuelStorage, 3),
    (UnitType::GoldVault, 2),
    (UnitType::LightVehiclePlant, 3),
    (UnitType::HeavyVehiclePlant, 2),
    (UnitType::AirUnitsPlant, 2),
    (UnitType::Shipyard, 2),
    (UnitType::TrainingHall, 2),
    (UnitType::Habitat, 2),
    (UnitType::ResearchCentre, 2),
    (UnitType::EcoSphere, 2),
    (UnitType::Radar, 2),
    (UnitType::Depot, 2),
    (UnitType::Hangar, 2),
    (UnitType::Dock, 2),
    (UnitType::Barracks, 2),
];

/// Whether `unit` is an own mobile builder that can take a new order now and has
/// no running construction. A builder that is still carrying a committed site
/// counts as idle here: its resumed order is the first thing the dispatch issues.
fn is_idle_builder(unit: &ViewUnit) -> bool {
    unit.hits > 0 && heuristics::can_be_ordered(unit) && !heuristics::is_building(unit)
}

/// The construction types of idle builders that are still committed to a walk.
/// They are resumed before any new filler is planned.
fn committed_idle_types(blackboard: &AiBlackboard) -> Vec<UnitType> {
    let mut types: Vec<UnitType> = Vec::new();

    for unit in blackboard.own_builders() {
        if !is_idle_builder(unit) {
            continue;
        }

        if let Some(unit_type) = blackboard.construction_type(UnitId(unit.id)) {
            // Connectors belong to the connection branch above; a stale connector
            // intent is not resumed by the generic site search.
            if unit_type != UnitType::Connector && !types.contains(&unit_type) {
                types.push(unit_type);
            }
        }
    }

    types
}

/// Ownership count of one structure: live units plus the construction queues, the
/// same census the conditions use.
fn building_count(blackboard: &AiBlackboard, unit_type: UnitType) -> usize {
    let units = blackboard.own_units();
    let owned = units
        .iter()
        .filter(|unit| unit.unit_type == unit_type)
        .count();
    let queued = units
        .iter()
        .filter(|unit| unit.build_list.contains(&unit_type))
        .count();

    owned + queued
}

/// Whether the slot still has raw material on hand for a construction (a complex
/// pool or a builder's own cargo). Without it the fill leaf must not spend a site
/// search: the owner's rule is "never idle while the complex has resources".
fn has_raw_stock(blackboard: &AiBlackboard) -> bool {
    let Some(view) = blackboard.view() else {
        return false;
    };

    view.economy.complexes.iter().any(|complex| complex.raw > 0)
        || view
            .own_units
            .iter()
            .any(|unit| cargo_type_of(unit.unit_type) == CargoType::Raw && unit.storage > 0)
}

/// Whether an idle **uncommitted** builder can raise `unit_type`.
fn fill_compatible(blackboard: &AiBlackboard, unit_type: UnitType) -> bool {
    blackboard.own_builders().into_iter().any(|unit| {
        is_idle_builder(unit)
            && blackboard.construction_type(UnitId(unit.id)).is_none()
            && max_core::can_build(unit.unit_type, unit_type)
    })
}

/// The target of a fill-ladder type (`1` for a type the table does not name).
fn fill_target(unit_type: UnitType) -> usize {
    FILL_TARGETS
        .iter()
        .find(|(candidate, _)| *candidate == unit_type)
        .map_or(1, |(_, target)| *target)
}

/// Appends `types` to `order`, keeping the first occurrence of each type.
fn extend_unique(order: &mut Vec<UnitType>, types: impl IntoIterator<Item = UnitType>) {
    for unit_type in types {
        if !order.contains(&unit_type) {
            order.push(unit_type);
        }
    }
}

/// The priority order of the fill ladder for the current need. The dedicated
/// branches run first; this order decides where the surplus goes when an idle
/// builder remains.
fn fill_order(profile: &StrategyProfile, need: Option<NeedKind>) -> Vec<UnitType> {
    let mut order: Vec<UnitType> = Vec::new();

    // The strategy's declared defensive line comes before the generic ladder.
    extend_unique(&mut order, profile.defense.iter().copied());

    // Turrets first: the owner requires every turret and structure to be connected
    // and a newly raised turret becomes another connector target (the connection
    // branch precedes this leaf).
    extend_unique(
        &mut order,
        [
            UnitType::GunTurret,
            UnitType::AntiAir,
            UnitType::MissileLauncher,
            UnitType::Artillery,
        ],
    );
    extend_unique(
        &mut order,
        [
            UnitType::PowerGenerator,
            UnitType::PowerStation,
            UnitType::MaterialStorage,
            UnitType::FuelStorage,
            UnitType::GoldVault,
            UnitType::MiningStation,
            UnitType::LightVehiclePlant,
            UnitType::HeavyVehiclePlant,
            UnitType::AirUnitsPlant,
            UnitType::Shipyard,
            UnitType::TrainingHall,
            UnitType::Habitat,
            UnitType::ResearchCentre,
            UnitType::EcoSphere,
            UnitType::Radar,
            UnitType::Depot,
            UnitType::Hangar,
            UnitType::Dock,
            UnitType::Barracks,
        ],
    );

    // The arbiter's chosen need rotates the head of the ladder: an economy or
    // utilization need spends surplus on the industrial line first, a defense need
    // on the turret line, a score need on the habitat line.
    let head = match need {
        Some(NeedKind::Defense) => Some(UnitType::GunTurret),
        Some(NeedKind::Economy | NeedKind::Utilization) => Some(UnitType::PowerGenerator),
        Some(NeedKind::Score) => Some(UnitType::Habitat),
        _ => None,
    };

    if let Some(head) = head {
        if let Some(position) = order.iter().position(|unit_type| *unit_type == head) {
            order.rotate_left(position);
        }
    }

    order
}

/// One idle-builder order, at most one site search per tick.
fn dispatch_idle_builders(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    profile: StrategyProfile,
) -> Status {
    if !has_raw_stock(blackboard) || !blackboard.own_builders().into_iter().any(is_idle_builder) {
        return Status::Failure;
    }

    // A builder that already committed to a site gets its walk or construction
    // resumed first: this is the work it was left without while the site is still
    // valid. The fill ladder only runs once those commitments are served.
    let mut candidates = committed_idle_types(blackboard);

    if candidates.is_empty() {
        let need = blackboard.current_task().map(|decision| decision.task);
        let order = fill_order(&profile, need);

        // Target pass: structures still under their target. A candidate the idle
        // builders cannot raise is dropped before the expensive site search.
        candidates = order
            .iter()
            .copied()
            .filter(|unit_type| {
                building_count(blackboard, *unit_type) < fill_target(*unit_type)
                    && fill_compatible(blackboard, *unit_type)
            })
            .collect();

        if candidates.is_empty() {
            // Overflow pass: every target is met. Spend the surplus on the thinnest
            // structure of the ladder (ties by the priority order) so the base keeps
            // growing instead of a single turret count running away.
            let mut overflow: Vec<(usize, usize, UnitType)> = order
                .iter()
                .enumerate()
                .filter(|(_, unit_type)| fill_compatible(blackboard, **unit_type))
                .map(|(index, unit_type)| {
                    (building_count(blackboard, *unit_type), index, *unit_type)
                })
                .collect();
            overflow.sort_by_key(|(count, index, _)| (*count, *index));

            candidates = overflow
                .into_iter()
                .map(|(_, _, unit_type)| unit_type)
                .collect();
        }
    }

    if candidates.is_empty() {
        return Status::Failure;
    }

    let unit_type = candidates[(blackboard.seq() as usize) % candidates.len()];

    // At most one construction attempt per tick: a full ladder of site searches
    // exceeded the driver watchdog (the AI-vs-AI observation's RED failures). The
    // sequence-based rotation gives every candidate its turn over the following
    // ticks, so a type without a free site cannot starve the rest.
    build_building(blackboard, outbox, unit_type)
}

/// The last construction branch: keep every idle engineer and constructor working.
pub fn dispatch_idle_builders_leaf(profile: StrategyProfile) -> BoxedNode<AiBlackboard> {
    action_leaf("DispatchIdleBuilders", move |blackboard, outbox| {
        dispatch_idle_builders(blackboard, outbox, profile)
    })
}
