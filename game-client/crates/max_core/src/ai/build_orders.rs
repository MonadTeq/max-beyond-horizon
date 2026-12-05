//! Build orders and weight-table consumers.
//!
//! Oracle: `aiplayer.cpp:945-1054` (`AiPlayer::GetWeightTable`),
//! `aiplayer.cpp:1647-2054` (`AddBuildOrder`, `CheckReconnaissanceNeeds`,
//! `GetMaxSpottedScan`, `ChooseStrategicBuildOrders`, `ProcessBuildOrders`,
//! `ChooseGenericBuildOrders`), `aiplayer.cpp:3387-3517`
//! (`GetFilteredWeightTable`, `GetExtendedWeightTable`).
//!
//! # What the AI builds
//!
//! `ChooseStrategicBuildOrders`/`ChooseGenericBuildOrders` produce the turn's
//! prioritised [`BuildOrder`] list: reconnaissance (`SCANNER`/`AWAC`/`FASTBOAT`/
//! `SCOUT`), strategy-driven combat types, plus the generic fallback list. The
//! list feeds `AiPlayer::ChooseUpgrade` in C++ (phase A.5) and is kept on
//! [`AiPlayer`] (`strategic_build_orders`/`generic_build_orders`) so that the
//! upgrade stage sees exactly what C++ sees at `aiplayer.cpp:2503-2504`.
//!
//! `GetWeightTable` and its filtered/extended variants select unit types by the
//! 18 [`WeightTable`]s of phase A.1. `GetWeightTable(INVALID_ID)` composes the
//! table from the air-defense, bomber and submarine tables, the commando table
//! (expert opponents) and the tables of every spotted enemy type — this is the
//! "army composition against what we have seen" rule. `GetExtendedWeightTable`
//! further adapts the table to a concrete target (alien/expert commando,
//! water-only targets, land/water reachability).
//!
//! `ProcessBuildOrders` drops orders for types that no team unit is
//! constructing right now (`ORDER_BUILD` and not `ORDER_STATE_UNIT_READY`); that
//! is why a depleted build list leads to building factories first.
//!
//! Determinism: no RNG is used anywhere in this module; every decision is a pure
//! function of the AI state, the spotted units and the current unit values.
//!
//! The module is split by concern (behaviour-neutral, HR-2.2): weight-table
//! construction lives in the private `weights` child module, the strategic and
//! generic selection in the private `strategic` child module. Both are re-exported
//! here, so the `crate::ai::build_orders::*` paths are unchanged.

use crate::access::{
    is_valid_attack_target_type, modified_surface_type, surface_type, unit_type_flags,
    unit_type_land_type, SURFACE_TYPE_LAND, SURFACE_TYPE_WATER,
};
use crate::enums::{unit_flags, AiStrategy, Opponent, UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::unit::UnitInfo;
use crate::unit_values::{
    ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SCAN,
    ATTRIB_SPEED,
};

use super::strategy::AiPlayer;
use super::threat::ZoneWalker;
use super::weight::WeightTable;

// The build-order body is split by concern into private child modules (HR-2.2).
mod strategic;
mod weights;

pub(crate) use self::weights::get_filtered_weight_table;

/// `struct BuildOrder` (`aiplayer.hpp:39`) — a unit type and the attribute the
/// upgrade should improve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildOrder {
    /// `primary_attribute` — an `ATTRIB_*` value.
    pub primary_attribute: u8,
    /// `unit_type`.
    pub unit_type: UnitType,
}

impl BuildOrder {
    /// `BuildOrder(primary_attribute, unit_type)`.
    pub const fn new(primary_attribute: u8, unit_type: UnitType) -> Self {
        Self {
            primary_attribute,
            unit_type,
        }
    }
}

/// `Builder_IsBuildable` (`builder.cpp:31`) under the default game rules: some
/// builder capability list contains the type (see [`crate::production::BUILDABLE`]).
pub(crate) fn is_buildable(unit_type: UnitType) -> bool {
    crate::production::builder_type(unit_type).is_some()
}

/// `AiPlayer::AddBuildOrder` (`aiplayer.cpp:1647`) — pushes only buildable types.
pub fn add_build_order(build_orders: &mut Vec<BuildOrder>, unit_type: UnitType, attribute: u8) {
    if is_buildable(unit_type) {
        build_orders.push(BuildOrder::new(attribute, unit_type));
    }
}

/// `AiPlayer::CheckReconnaissanceNeeds` (`aiplayer.cpp:1656`).
///
/// A reconnaissance type is ordered when the spotted armed enemy units outrange
/// the type's scan. `mode` — only faster-than-zero armed enemies count (mobile
/// C++ call sites), `false` — every armed enemy.
pub(crate) fn check_reconnaissance_needs(
    player: &AiPlayer,
    world: &crate::game::GameState,
    build_orders: &mut Vec<BuildOrder>,
    unit_type: UnitType,
    mode: bool,
) {
    let team_units = &world.team_units[player.player_team.0 as usize];
    let mut unit_range_max = 0;

    let unit_scan = team_units
        .base_unit_values(unit_type as u16)
        .get_attribute(ATTRIB_SCAN);

    for spotted in &player.spotted_units {
        let Some(unit) = spotted.unit.and_then(|unit_id| world.unit(unit_id)) else {
            continue;
        };

        if !player.is_enemy_team(world, unit.team) {
            continue;
        }

        let attack = unit.base_values.get_attribute(ATTRIB_ATTACK);
        let speed = unit.base_values.get_attribute(ATTRIB_SPEED);

        if attack > 0
            && (mode || speed != 0)
            && is_valid_attack_target_type(unit.unit_type, unit_type)
        {
            // Do not compete with units that are in another league.
            if team_units
                .base_unit_values(unit.unit_type as u16)
                .get_attribute(ATTRIB_RANGE)
                > unit_scan
            {
                continue;
            }

            unit_range_max = unit_range_max.max(unit.base_values.get_attribute(ATTRIB_RANGE) + 1);
        }
    }

    if unit_range_max
        > team_units
            .current_unit_values(unit_type as u16)
            .get_attribute(ATTRIB_SCAN)
    {
        add_build_order(build_orders, unit_type, ATTRIB_SCAN);
    }
}

/// `AiPlayer::ProcessBuildOrders` (`aiplayer.cpp:1935`).
///
/// Keeps only orders whose type some team unit is constructing right now
/// (`ORDER_BUILD`, not `ORDER_STATE_UNIT_READY`). Stationary factories and
/// mobile builders are both scanned.
pub(crate) fn process_build_orders(
    player: &AiPlayer,
    world: &crate::game::GameState,
    build_orders: &mut Vec<BuildOrder>,
) {
    let mut unit_types: Vec<UnitType> = Vec::new();

    for kind in [
        crate::unit::UnitListKind::Stationary,
        crate::unit::UnitListKind::MobileLandSea,
    ] {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.team != player.player_team
                || unit.orders != UnitOrder::Build
                || unit.state == UnitOrderState::UnitReady
            {
                continue;
            }

            let Some(constructed) = unit.build_list.first().copied() else {
                continue;
            };

            if !unit_types.contains(&constructed) {
                unit_types.push(constructed);
            }
        }
    }

    build_orders.retain(|order| unit_types.contains(&order.unit_type));
}

#[cfg(test)]
#[path = "build_orders_tests.rs"]
mod tests;
