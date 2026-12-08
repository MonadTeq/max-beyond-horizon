//! `TaskDefenseReserve` — the reserve's per-strategy composition and its
//! threat-sized replenishment.
//!
//! Oracle: `taskdefensereserve.cpp` — `EndTurn` (`:301-418`, the asset counting and
//! the eight `PlanDefenses` calls at `GoalPercent = 50`), `GetBaseDistances`
//! (`:49-106`), `GetBaseThreat` (`:111-126`), `IsAdjacentToWater` (`:128-157`) and
//! `RemoveSelf` (`:438-446`, `ClearUnitsList`); the manager itself (the rule table,
//! `IsUnitUsable`/`AddUnit`/`RemoveUnit`) is the sibling module
//! [`crate::ai::tasks::combat::defense_manager`] (`defense_manager.cpp`,
//! `taskdefensereserve.cpp:184-264`), and `MaintainDefences` (`defense_manager.cpp:113`)
//! is [`defense_reserve_maintain`].
//!
//! Split from `combat`/`attack_reserve` under HR-2.2.
//!
//! # What the reserve sizes from
//!
//! Defenses are sized **never** from the enemies' unit lists, only from the armed
//! enemy units the team has spotted within their own reach of its buildings
//! (`GetBaseDistances` + `GetBaseThreat`), and they aim for `GoalPercent` of the
//! build value of those units (`taskdefensereserve.cpp:350-352`). The land and sea
//! budgets are split in halves between the basic and the advanced manager, the air
//! budget is split by the land/sea share of the team's own buildings, and the
//! stealth budgets are taken whole (`:368-415`).

use super::*;
use crate::enums::UNIT_END;
use crate::game::GameState;
use crate::geo::{DIRECTION_OFFSETS, MAP_HEIGHT, MAP_WIDTH};

/// Every unit the reserve currently holds, in manager order.
pub fn defense_reserve_units(kind: &TaskKind) -> Vec<UnitId> {
    let TaskKind::DefenseReserve { managers, .. } = kind else {
        return Vec::new();
    };

    managers
        .iter()
        .flat_map(|manager| manager.units.iter().copied())
        .collect()
}

/// `TaskDefenseReserve::IsUnitUsable` (`taskdefensereserve.cpp:268`): any manager
/// takes the unit.
pub(crate) fn defense_reserve_is_unit_usable(
    _world: &GameState,
    header: TaskHeader,
    kind: &TaskKind,
    unit: UnitId,
) -> bool {
    let TaskKind::DefenseReserve { managers, .. } = kind else {
        return false;
    };

    let Some(info) = _world.unit(unit) else {
        return false;
    };

    if info.team != header.team || info.hits == 0 {
        return false;
    }

    if info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS)
        == 0
    {
        return false;
    }

    managers.iter().any(|manager| manager.is_unit_usable(info))
}

/// `TaskDefenseReserve::AddUnit` (`taskdefensereserve.cpp:284`): the first manager
/// that accepts the unit takes it.
pub(crate) fn defense_reserve_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::DefenseReserve { managers, .. } = kind else {
        return;
    };

    let Some(info) = ctx.unit(unit) else {
        return;
    };

    if info.team != header.team {
        return;
    }

    for manager in managers.iter_mut() {
        if manager.add_unit(&info) {
            ctx.attach(header.id, unit);

            return;
        }
    }
}

/// `TaskDefenseReserve::RemoveUnit` (`taskdefensereserve.cpp:448`): drop the unit
/// from every manager it is in.
pub(crate) fn defense_reserve_remove_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::DefenseReserve { managers, .. } = kind else {
        return;
    };

    let Some(info) = ctx.unit(unit) else {
        return;
    };

    for manager in managers.iter_mut() {
        manager.remove_unit(&info);
    }
}

/// `DefenseManager::MaintainDefences` (`defense_manager.cpp:113`) for every
/// manager: repair, reload or upgrade the reserve units.
///
/// The oracle's order is repair (`hits != base hits` and `opponent >= APPRENTICE`),
/// then reload (`ammo < rounds * 2`), then upgrade (a mobile, non-regenerating unit
/// the team wants upgraded). All three task classes are `TaskRepair` subclasses and
/// therefore run at `TASK_PRIORITY_REPAIR` (`TaskReload`/`TaskUpgrade` derive from
/// `TaskRepair`, `taskreload.cpp:27`, `taskupgrade.cpp:29`).
pub(crate) fn defense_reserve_maintain(
    managers: &mut [DefenseManager],
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let opponent = ctx.world.ai.settings.opponent;
    let mut scheduled: Vec<TaskKind> = Vec::new();

    for manager in managers.iter() {
        for unit_id in manager.units.iter().copied() {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            if !ctx.ready_to_take_orders(unit_id) {
                continue;
            }

            let base_hits = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_HITS);
            let rounds = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

            if i32::from(info.hits) != base_hits && opponent >= Opponent::Apprentice as u8 {
                scheduled.push(TaskKind::repair(unit_id));
            } else if i32::from(info.ammo) < rounds * 2 {
                scheduled.push(TaskKind::reload(unit_id));
            } else if info.flags
                & (unit_flags::MOBILE_AIR_UNIT
                    | unit_flags::MOBILE_SEA_UNIT
                    | unit_flags::MOBILE_LAND_UNIT)
                != 0
                && info.flags & unit_flags::REGENERATING_UNIT == 0
                && ctx.world.ai.players[header.team.0 as usize]
                    .should_upgrade_unit(ctx.world, &info)
            {
                scheduled.push(TaskKind::upgrade(unit_id));
            }
        }
    }

    for kind in scheduled {
        ctx.append_task(header.team, None, TASK_PRIORITY_REPAIR, kind);
    }
}

/// `DefenseManager::EvaluateNeeds` (`defense_manager.cpp:139`): every planned type
/// reserves one production slot of its builder for the turn.
fn evaluate_needs(manager: &DefenseManager, unit_counts: &mut [i32]) {
    for unit_type in manager.unit_types.iter().copied() {
        let Some(builder_type) = crate::production::builder_type(unit_type) else {
            continue;
        };

        if unit_counts[builder_type as usize] > 0 {
            unit_counts[builder_type as usize] -= 1;
        }
    }
}

/// `TaskDefenseReserve_GetBaseDistances` (`taskdefensereserve.cpp:49`): distance of
/// every cell to the nearest stationary unit of `team`.
///
/// A chamfer distance transform (orthogonal step 2, diagonal step 3) over the
/// `x * height + y` layout of the oracle, forward and backward pass. `i32::MAX / 2`
/// marks a cell no stationary unit reaches.
pub(crate) fn base_distances(world: &GameState, team: TeamId) -> Vec<i32> {
    let width = i32::from(MAP_WIDTH);
    let height = i32::from(MAP_HEIGHT);
    let mut distances = vec![i32::MAX / 2; (width * height) as usize];

    for id in world.unit_list(UnitListKind::Stationary) {
        let Some(info) = world.unit(*id) else {
            continue;
        };
        if info.team == team {
            distances[(i32::from(info.grid.x) * height + i32::from(info.grid.y)) as usize] = 0;
        }
    }

    for x in 0..width {
        for y in 0..height {
            let index = (x * height + y) as usize;
            let mut distance = distances[index];

            if y > 0 {
                distance = distance.min(distances[(x * height + y - 1) as usize] + 2);
            }

            if x > 0 {
                distance = distance.min(distances[((x - 1) * height + y) as usize] + 2);

                if y > 0 {
                    distance = distance.min(distances[((x - 1) * height + y - 1) as usize] + 3);
                }

                if y < height - 1 {
                    distance = distance.min(distances[((x - 1) * height + y + 1) as usize] + 3);
                }
            }

            distances[index] = distance;
        }
    }

    for x in (0..width).rev() {
        for y in (0..height).rev() {
            let index = (x * height + y) as usize;
            let mut distance = distances[index];

            if y < height - 1 {
                distance = distance.min(distances[(x * height + y + 1) as usize] + 2);
            }

            if x < width - 1 {
                distance = distance.min(distances[((x + 1) * height + y) as usize] + 2);

                if y < height - 1 {
                    distance = distance.min(distances[((x + 1) * height + y + 1) as usize] + 3);
                }

                if y > 0 {
                    distance = distance.min(distances[((x + 1) * height + y - 1) as usize] + 3);
                }
            }

            distances[index] = distance;
        }
    }

    distances
}

/// `TaskDefenseReserve_GetBaseThreat` (`taskdefensereserve.cpp:111`): the spotted
/// unit when it is an armed enemy whose last known position lies within
/// `2 * AiAttack_GetReach` of one of the team's stationary units.
fn base_threat(
    world: &GameState,
    spotted: &crate::ai::strategy::SpottedUnit,
    team: TeamId,
    distances: &[i32],
) -> Option<UnitId> {
    let unit_id = spotted.unit?;
    let info = world.unit(unit_id)?;

    if info.team == team || !crate::ai::task::is_enemy_team(world, info.team) {
        return None;
    }

    if info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ATTACK)
        <= 0
    {
        return None;
    }

    let position = spotted.last_position_of(world);
    let reach = attack::get_reach(info);

    if position.x < 0 || position.y < 0 || position.x >= MAP_WIDTH || position.y >= MAP_HEIGHT {
        return None;
    }

    let distance =
        distances[(i32::from(position.x) * i32::from(MAP_HEIGHT) + i32::from(position.y)) as usize];

    if distance <= 2 * reach {
        Some(unit_id)
    } else {
        None
    }
}

/// `TaskDefenseReserve::IsAdjacentToWater` (`taskdefensereserve.cpp:128`): whether
/// the ring around the unit's footprint touches a water cell.
///
/// The oracle walks the perimeter from `(grid_x - 1, grid_y + unit_size)` with the
/// even `DIRECTION_OFFSETS` (N, E, S, W), `unit_size + 1` steps each, and it keeps
/// the running position between directions — that is what makes the four runs close
/// the ring instead of restarting.
pub(crate) fn is_adjacent_to_water(world: &GameState, info: &UnitInfo) -> bool {
    let unit_size: i16 = if info.flags & unit_flags::BUILDING != 0 {
        2
    } else {
        1
    };

    let mut position = Point::new(info.grid.x - 1, info.grid.y + unit_size);

    for direction in (0..8).step_by(2) {
        for _ in 0..unit_size + 1 {
            position += DIRECTION_OFFSETS[direction];

            if position.x < 0
                || position.y < 0
                || position.x >= MAP_WIDTH
                || position.y >= MAP_HEIGHT
            {
                continue;
            }

            if crate::access::modified_surface_type(world, position, false)
                == crate::access::SURFACE_TYPE_WATER
            {
                return true;
            }
        }
    }

    false
}

/// `DefenseManager::PlanDefenses` (`defense_manager.cpp:151`): fill the manager's
/// pool to `asset_value_goal` with rolled unit types and queue the missing ones.
///
/// The roll is [`WeightTable::roll_unit_type`] over a **copy** of the rule table, so
/// the per-turn pruning does not change the rules; each planned type consumes one
/// production slot of its builder (`unit_counts`), and the builder's whole row is
/// disabled once its slots are used up.
fn plan_defenses(
    manager: &mut DefenseManager,
    asset_value_goal: i32,
    team: TeamId,
    world: &mut GameState,
    unit_counts: &mut [i32],
    requested: &mut Vec<UnitType>,
) {
    if manager.weight_table.is_empty() {
        return;
    }

    let turns_till_mission_end = crate::ai::task::task_estimate_turns_till_mission_end(world);
    let mut build_costs = 0;

    for unit_type in manager.unit_types.iter().copied() {
        build_costs += crate::ai::strategy::normal_rate_build_cost(world, team, unit_type);
    }

    manager.asset_value_goal = asset_value_goal;

    let mut table = manager.weight_table.clone();

    for index in 0..table.len() {
        let Some(unit_type) = table.entries()[index].unit_type else {
            continue;
        };

        let values = world.team_units[team.0 as usize].current_unit_values(unit_type as u16);
        let turns = values.get_attribute(crate::unit_values::ATTRIB_TURNS);
        let speed = values.get_attribute(crate::unit_values::ATTRIB_SPEED);
        let builder_type = crate::production::builder_type(unit_type);

        let unusable = turns > turns_till_mission_end
            || speed == 0
            || crate::access::unit_type_flags(unit_type) & unit_flags::REGENERATING_UNIT != 0
            || builder_type.is_none()
            || builder_type
                .map(|builder| unit_counts[builder as usize] == 0)
                .unwrap_or(true);

        if unusable {
            table.entries_mut()[index].weight = 0;
        }
    }

    while manager.asset_value + build_costs < manager.asset_value_goal {
        let Some(unit_type) = table.roll_unit_type(&mut world.rng) else {
            return;
        };

        let Some(builder_type) = crate::production::builder_type(unit_type) else {
            // The oracle writes `table[unit_type]` — it indexes the table by the
            // *unit type* instead of by an entry position (`defense_manager.cpp:202`).
            // The pruning above already removed every entry without a builder, so the
            // branch is unreachable there; the port zeroes the entry by position and
            // keeps the loop count, without an out-of-range write.
            for index in 0..table.len() {
                if table.entries()[index].unit_type == Some(unit_type) {
                    table.entries_mut()[index].weight = 0;
                }
            }

            continue;
        };

        unit_counts[builder_type as usize] -= 1;

        if unit_counts[builder_type as usize] == 0 {
            for index in 0..table.len() {
                let entry = table.entries()[index];

                if entry.weight != 0
                    && entry
                        .unit_type
                        .and_then(crate::production::builder_type)
                        .map(|builder| builder == builder_type)
                        .unwrap_or(false)
                {
                    table.entries_mut()[index].weight = 0;
                }
            }
        }

        build_costs += crate::ai::strategy::normal_rate_build_cost(world, team, unit_type);
        manager.unit_types.push(unit_type);
        requested.push(unit_type);
    }
}

/// `TaskDefenseReserve::EndTurn` (`taskdefensereserve.cpp:301`): maintain the reserve
/// units, size the eight managers from the spotted threats and queue the missing
/// units through a `TaskObtainUnits`.
pub(crate) fn defense_reserve_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::DefenseReserve { managers, site } = kind else {
        return;
    };

    defense_reserve_maintain(managers, ctx, header);

    // `unit_counts[UNIT_END]` — the stationary units of the team by type, plus one
    // production slot for every plant type (`taskdefensereserve.cpp:333-344`).
    let mut unit_counts = vec![0i32; UNIT_END as usize];

    for id in ctx.list(UnitListKind::Stationary) {
        let Some(info) = ctx.unit(id) else {
            continue;
        };

        if info.team == header.team {
            unit_counts[info.unit_type as usize] += 1;
        }
    }

    unit_counts[UnitType::AirUnitsPlant as usize] += 1;
    unit_counts[UnitType::HeavyVehiclePlant as usize] += 1;
    unit_counts[UnitType::LightVehiclePlant as usize] += 1;
    unit_counts[UnitType::Shipyard as usize] += 1;
    unit_counts[UnitType::TrainingHall as usize] += 1;

    // The team's own building value, split by the water adjacency of the building.
    let mut total_assets_land = 0;
    let mut total_assets_sea = 0;

    for id in ctx.list(UnitListKind::Stationary) {
        let Some(info) = ctx.unit(id) else {
            continue;
        };

        if info.team != header.team || info.flags & unit_flags::BUILDING == 0 {
            continue;
        }

        let cost = crate::get_normal_rate_build_cost(&info);

        if is_adjacent_to_water(ctx.world, &info) {
            total_assets_sea += cost;
        } else {
            total_assets_land += cost;
        }
    }

    for manager in managers.iter() {
        evaluate_needs(manager, &mut unit_counts);
    }

    let distances = base_distances(ctx.world, header.team);
    let threats: Vec<UnitId> = ctx.world.ai.players[header.team.0 as usize]
        .spotted_units
        .iter()
        .filter_map(|spotted| base_threat(ctx.world, spotted, header.team, &distances))
        .collect();

    let mut requested: Vec<UnitType> = Vec::new();

    if total_assets_land + total_assets_sea > 0 {
        let mut total_assets_air = 0;

        for unit_id in threats.iter().copied() {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            if info.flags & unit_flags::MOBILE_AIR_UNIT != 0 {
                total_assets_air += crate::get_normal_rate_build_cost(&info);
            }
        }

        total_assets_air = (total_assets_air * GOAL_PERCENT) / 100;

        let land_goal =
            (total_assets_land * total_assets_air) / (total_assets_land + total_assets_sea);
        let sea_goal =
            (total_assets_sea * total_assets_air) / (total_assets_sea + total_assets_land);

        plan_defenses(
            &mut managers[DEFENSE_TYPE_LAND_ANTIAIR],
            land_goal,
            header.team,
            ctx.world,
            &mut unit_counts,
            &mut requested,
        );

        plan_defenses(
            &mut managers[DEFENSE_TYPE_SEA_ANTIAIR],
            sea_goal,
            header.team,
            ctx.world,
            &mut unit_counts,
            &mut requested,
        );
    }

    let mut total_assets_land = 0;
    let mut total_assets_sea = 0;
    let mut total_assets_stealth_land = 0;
    let mut total_assets_stealth_sea = 0;

    for unit_id in threats.iter().copied() {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if info.flags & (unit_flags::MOBILE_SEA_UNIT | unit_flags::MOBILE_LAND_UNIT) == 0 {
            continue;
        }

        let cost = crate::get_normal_rate_build_cost(&info);

        if info.unit_type == UnitType::Infiltrator {
            total_assets_stealth_land += cost;
        } else if info.unit_type == UnitType::Submarine {
            total_assets_stealth_sea += cost;
        } else if info.flags & unit_flags::MOBILE_SEA_UNIT != 0 {
            total_assets_sea += cost;
        } else {
            total_assets_land += cost;
        }
    }

    total_assets_land = (total_assets_land * GOAL_PERCENT) / 100;
    total_assets_sea = (total_assets_sea * GOAL_PERCENT) / 100;
    total_assets_stealth_land = (total_assets_stealth_land * GOAL_PERCENT) / 100;
    total_assets_stealth_sea = (total_assets_stealth_sea * GOAL_PERCENT) / 100;

    plan_defenses(
        &mut managers[DEFENSE_TYPE_LAND_STEALTH],
        total_assets_stealth_land,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    plan_defenses(
        &mut managers[DEFENSE_TYPE_BASIC_LAND],
        total_assets_land / 2,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    plan_defenses(
        &mut managers[DEFENSE_TYPE_ADVANCED_LAND],
        total_assets_land / 2,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    plan_defenses(
        &mut managers[DEFENSE_TYPE_SEA_STEALTH],
        total_assets_stealth_sea,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    plan_defenses(
        &mut managers[DEFENSE_TYPE_BASIC_SEA],
        total_assets_sea / 2,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    plan_defenses(
        &mut managers[DEFENSE_TYPE_ADVANCED_SEA],
        total_assets_sea / 2,
        header.team,
        ctx.world,
        &mut unit_counts,
        &mut requested,
    );

    // `TaskObtainUnits(this, site)` filled by the `PlanDefenses` calls above. The
    // C++ appends it last, after every manager planned its units
    // (`taskdefensereserve.cpp:416-417`).
    let priority = ctx.priority_of(header.id);
    let mut obtain = TaskKind::obtain_units(*site);

    if let TaskKind::ObtainUnits { units, .. } = &mut obtain {
        units.extend(requested);
    }

    ctx.append_task(header.team, Some(header.id), priority, obtain);
}

#[cfg(test)]
#[path = "defense_reserve_tests.rs"]
mod tests;
