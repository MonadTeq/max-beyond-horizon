//! `TaskAttack::EvaluateLandAttack` (`taskattack.cpp:811`) — the land/sea
//! domain switch of an attack.
//!
//! The attack reserve is a single pool; the domain is applied here by weighing
//! the recruitable land and sea units against the first primary target's
//! extended weight table. When the target has no sea composition (or no
//! primary target exists) the attack is a land attack. Otherwise the land
//! component reachable from the primary targets (plus visible bridges) is
//! flooded and the worth of recruitable land units on it is compared with the
//! worth of recruitable sea units. Sized by this decision, `BeginTurn` narrows
//! `access_flags` to `AIR | LAND` or `AIR | SEA`.

use super::*;

/// `TaskAttack::EvaluateLandAttack` (`taskattack.cpp:811`).
///
/// Returns `true` when the attack should be a **land** attack
/// (`access_flags = AIR | LAND`), `false` for a **sea** attack
/// (`access_flags = AIR | SEA`).
pub(crate) fn attack_evaluate_land_attack(
    ctx: &TaskCtx<'_>,
    header: TaskHeader,
    state: &crate::ai::tasks::AttackState,
) -> bool {
    // `for (i = 0; !unit && i < primary_targets.GetCount(); ++i) unit =
    // primary_targets[i].GetUnitSpotted();` — the first live primary target.
    let Some(target) = primary_target(ctx, header.team, state) else {
        return true;
    };

    let weight_table = ctx.world.ai.players[header.team.0 as usize]
        .get_extended_weight_table(ctx.world, &target, 0x03);

    // A positive weight on a type that is sea-mobile but not land-mobile.
    let sea_unit_present = weight_table.entries().iter().any(|entry| {
        entry.weight > 0
            && entry.unit_type.is_some_and(|unit_type| {
                let flags = crate::access::unit_type_flags(unit_type);
                flags & unit_flags::MOBILE_LAND_UNIT == 0
                    && flags & unit_flags::MOBILE_SEA_UNIT != 0
            })
    });

    if !sea_unit_present {
        // `Must attack via land, targets are not near water`.
        return true;
    }

    let mut access_map = vec![0u8; crate::geo::MAP_TILES];

    // Land cells are fillable (`2`); the flood below marks the connected land
    // component of the primary targets with the continent filler (`3`).
    for x in 0..crate::geo::MAP_WIDTH {
        for y in 0..crate::geo::MAP_HEIGHT {
            let site = Point::new(x, y);

            if crate::access::surface_type(ctx.world, site) == crate::access::SURFACE_TYPE_LAND {
                access_map[site.index()] = 2;
            }
        }
    }

    for unit_id in ctx.list(UnitListKind::GroundCover) {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if info.unit_type == UnitType::Bridge && info.is_visible_to_team(header.team) {
            access_map[info.grid.index()] = 2;
        }
    }

    // `Continent(access_map.GetMap(), 3, position, 0)` around every primary
    // target that stands on land: the flood is 8-connected (`ContinentFiller`
    // inherits `MAXFloodFill` with diagonal expansion) and marks every cell of
    // the component with `3`.
    for task_id in &state.primary_targets {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) else {
            continue;
        };
        let Some(index) = kill.spotted_unit else {
            continue;
        };
        let Some((_, position, _)) = spotted_target_for_ai(ctx.world, header.team, index) else {
            continue;
        };
        let Some(cell) = crate::map::SurfaceMap::index(position.x, position.y) else {
            continue;
        };

        if access_map[cell] == 2 {
            flood_land_component(&mut access_map, position);
        }
    }

    let weight_table = ctx.world.ai.players[header.team.0 as usize]
        .get_extended_weight_table(ctx.world, &target, 0x01);

    // `TaskAttack::GetPriority()`: the first secondary target's priority while
    // there is one, otherwise the base priority with the "least urgent in my
    // tier" penalty. `ctx.world.ai.task_manager` is taken out during a task
    // handler, so the lookup goes through `ctx.tm`.
    let priority = match state
        .secondary_targets
        .first()
        .copied()
        .and_then(|task_id| ctx.tm.task(task_id))
    {
        Some(target_task) => target_task.kind.get_priority(ctx.world, target_task),
        None => header
            .base_priority
            .wrapping_add(crate::ai::task::TASK_PRIORITY_TOLERANCE),
    };

    let mut worth_of_land_units = 0;
    let mut worth_of_sea_units = 0;

    for unit_id in ctx.list(UnitListKind::MobileLandSea) {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        let rounds = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

        if info.ammo == 0
            || i32::from(info.ammo) < rounds
            || info.flags & unit_flags::MOBILE_AIR_UNIT != 0
        {
            continue;
        }

        let Some(cell) = crate::map::SurfaceMap::index(info.grid.x, info.grid.y) else {
            continue;
        };

        if info.flags & unit_flags::MOBILE_SEA_UNIT == 0 && access_map[cell] != 3 {
            continue;
        }

        if !crate::ai::task::task_is_recruitable(ctx.tm, ctx.world, unit_id, header.team, priority)
        {
            continue;
        }

        if weight_table.get_weight(info.unit_type) == 0 {
            continue;
        }

        let turns = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_TURNS);

        if info.flags & unit_flags::MOBILE_SEA_UNIT != 0 {
            worth_of_sea_units += turns;
        } else {
            worth_of_land_units += turns;
        }
    }

    if worth_of_sea_units > 0 || worth_of_land_units > 0 {
        return worth_of_land_units > worth_of_sea_units;
    }

    // No recruitable unit: a `LANDPLT` on the target's land component decides
    // for land; otherwise any own stationary unit there does. Without a
    // `LANDPLT` this is the second chance for a stationary position.
    let mut stationary_unit_present = false;

    for unit_id in ctx.list(UnitListKind::Stationary) {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if info.team != header.team || info.unit_type != UnitType::HeavyVehiclePlant {
            continue;
        }

        stationary_unit_present = true;

        if access_map[info.grid.index()] == 3 {
            return true;
        }
    }

    if !stationary_unit_present {
        for unit_id in ctx.list(UnitListKind::Stationary) {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            if info.team == header.team && access_map[info.grid.index()] == 3 {
                return true;
            }
        }
    }

    false
}

/// The first primary target with a live spotted unit
/// (`TaskAttack::EvaluateLandAttack`, the target selection loop).
fn primary_target(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    state: &crate::ai::tasks::AttackState,
) -> Option<UnitInfo> {
    for task_id in &state.primary_targets {
        let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) else {
            continue;
        };
        let Some(index) = kill.spotted_unit else {
            continue;
        };
        let Some((unit_id, _, _)) = spotted_target_for_ai(ctx.world, team, index) else {
            continue;
        };

        if let Some(info) = ctx.unit(unit_id) {
            return Some(info);
        }
    }

    None
}

/// `ContinentFiller` (`continentfiller.cpp`) — flood the 8-connected component
/// of `2` cells from `start` and mark it with the filler value `3`.
fn flood_land_component(access_map: &mut [u8], start: Point) {
    let Some(start_index) = crate::map::SurfaceMap::index(start.x, start.y) else {
        return;
    };

    access_map[start_index] = 3;
    let mut stack = vec![start];

    while let Some(position) = stack.pop() {
        for offset in crate::geo::DIRECTION_OFFSETS.iter() {
            let next = Point::new(position.x + offset.x, position.y + offset.y);
            let Some(next_index) = crate::map::SurfaceMap::index(next.x, next.y) else {
                continue;
            };

            if access_map[next_index] == 2 {
                access_map[next_index] = 3;
                stack.push(next);
            }
        }
    }
}

#[cfg(test)]
#[path = "attack_land_sea_tests.rs"]
mod tests;
