//! Storage branches: add a dump/vault when the complex load reaches the threshold.
//!
//! Owner task 2026-12-18, rule 4 of `economy-placement-rules.md`: the driver adds a
//! `MaterialStorage`/`FuelStorage`/`GoldVault` when the load of that cargo kind reaches
//! 80% of its capacity, and that kind is being mined. The oracle's
//! `TaskManageBuildings::EndTurn` (`taskmanagebuildings.cpp:2332-2343`) uses the same
//! shape with the 75% threshold; the owner's explicit 80% is a deliberate deviation
//! from the oracle.
//!
//! Split from `economy` under HR-2.2.

use super::*;

use max_core::map::ResourceKind;
use max_core::CargoType;

/// Load percentage at which a storage building is requested (owner task).
pub const STORAGE_LOAD_PERCENT: i64 = 80;
/// The oracle's capacity ceiling: no dump is added to a complex holding this much of the
/// cargo kind (`capacity < 500`, `taskmanagebuildings.cpp:2335`).
pub const STORAGE_CAPACITY_CAP: i32 = 500;

/// The storage building of a cargo kind, or `None` for the other roles.
pub fn storage_type_of(kind: CargoType) -> Option<UnitType> {
    match kind {
        CargoType::Raw => Some(UnitType::MaterialStorage),
        CargoType::Fuel => Some(UnitType::FuelStorage),
        CargoType::Gold => Some(UnitType::GoldVault),
        _ => None,
    }
}

/// The deposit kind of a cargo kind, or `None` for the non-storage kinds.
fn resource_kind_of(kind: CargoType) -> Option<ResourceKind> {
    match kind {
        CargoType::Raw => Some(ResourceKind::Raw),
        CargoType::Fuel => Some(ResourceKind::Fuel),
        CargoType::Gold => Some(ResourceKind::Gold),
        _ => None,
    }
}

/// The storage capacity of one unit type, from the static `SC_ATTRI` table.
fn capacity_of(unit_type: UnitType) -> i32 {
    max_core::base_unit_values(unit_type)
        .get_attribute(max_core::ATTRIB_STORAGE)
        .max(0)
}

/// The current cargo and capacity of one kind over the own stationary buildings, with
/// the capacity of a storage or mine still under construction counted in advance
/// (`TaskManageBuildings::EndTurn` adds the planned tasks' storage,
/// `taskmanagebuildings.cpp:2323-2330`).
fn storage_usage(blackboard: &AiBlackboard, kind: CargoType) -> (i32, i32) {
    let mut cargo = 0i32;
    let mut capacity = 0i32;

    for unit in blackboard.own_units() {
        if unit.hits == 0
            || unit.flags & unit_flags::STATIONARY == 0
            || max_core::cargo_type_of(unit.unit_type) != kind
        {
            continue;
        }

        cargo = cargo.saturating_add(i32::from(unit.storage.max(0)));
        capacity = capacity.saturating_add(capacity_of(unit.unit_type));
    }

    for builder in blackboard.own_builders() {
        let Some((unit_type, _)) =
            super::super::construction::planned_building(blackboard, builder)
        else {
            continue;
        };

        if max_core::cargo_type_of(unit_type) == kind {
            capacity = capacity.saturating_add(capacity_of(unit_type));
        }
    }

    (cargo, capacity)
}

/// Whether the slot mines (or is raising a mine that will mine) the deposit kind.
///
/// The oracle's `raw_mining_max`/`fuel_mining_max`/`gold_mining_max` come from the
/// mining stations' own area survey (`taskmanagebuildings.cpp:2312-2321`); the driver
/// reads the same 2×2 footprint of each own mine and of a mining station under
/// construction.
fn mining_potential(blackboard: &AiBlackboard, kind: CargoType) -> bool {
    let Some(resource) = resource_kind_of(kind) else {
        return false;
    };
    let Some(view) = blackboard.view() else {
        return false;
    };

    if blackboard
        .own_mines()
        .iter()
        .any(|mine| heuristics::footprint_ore_of_kind(view, mine.grid, resource) > 0)
    {
        return true;
    }

    blackboard.own_builders().into_iter().any(|builder| {
        let Some((unit_type, site)) =
            super::super::construction::planned_building(blackboard, builder)
        else {
            return false;
        };

        unit_type == UnitType::MiningStation
            && heuristics::footprint_ore_of_kind(view, site, resource) > 0
    })
}

/// Whether the cargo kind is ready for another storage building.
pub(crate) fn storage_needed(blackboard: &AiBlackboard, kind: CargoType) -> bool {
    if storage_type_of(kind).is_none() || !mining_potential(blackboard, kind) {
        return false;
    }

    let (cargo, capacity) = storage_usage(blackboard, kind);

    if capacity >= STORAGE_CAPACITY_CAP {
        return false;
    }

    // A complex with no storage of this kind at all is always short: there is nothing
    // to hold the output of the mine, so the 80% test is not meaningful.
    if capacity <= 0 {
        return true;
    }

    i64::from(cargo) * 100 >= i64::from(capacity) * STORAGE_LOAD_PERCENT
}

/// The three storage branches of the tree, in raw/fuel/gold order.
pub(crate) fn storage_branches() -> Vec<BoxedNode<AiBlackboard>> {
    [CargoType::Raw, CargoType::Fuel, CargoType::Gold]
        .into_iter()
        .filter_map(|kind| {
            let storage = storage_type_of(kind)?;

            Some(guard_leaf(
                "StorageLoadHigh",
                move |blackboard| storage_needed(blackboard, kind),
                build_building_leaf(storage),
            ))
        })
        .collect()
}
