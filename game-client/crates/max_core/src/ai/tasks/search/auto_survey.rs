//! `TaskAutoSurvey`: the known-deposit pass and the outward spiral.
//! Split from `search` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// `TaskAutoSurvey`
// ---------------------------------------------------------------------------

/// `TransporterMap::Search` of `TaskAutoSurvey` (`taskautosurvey.cpp:77`:
/// `TransporterMap map(&*unit, 2, CAUTION_LEVEL_AVOID_ALL_DAMAGE)`).
///
/// The C++ `TransporterMap` flood-fills the map from the unit with transports
/// chained in and `AccessModifier_SameClassBlocks` (flags `2`); `Search(site)` is
/// true only for a cell the fill actually reached. `TransporterMap` is not ported
/// (see the module docs and `ai-port-status.md`), so the same decision is
/// expressed with the port's pathfinding: a cell is a candidate only when the
/// **same** `AccessModifier_SameClassBlocks` search that
/// `UnitsManager_InitUnitPath` uses for the following move
/// (`unit_order::orders_move::init_unit_path`) can reach it.
///
/// This must be a connectivity check, not just an `Access_IsAccessible` test of
/// the destination cell: a friendly unit in the way makes a free cell
/// unreachable, the move path request then fails, and `TaskAutoSurvey` re-picks
/// the same cell on the next tick. That loop left the surveyor in
/// `ORDER_MOVE`/`ORDER_STATE_INIT` forever, and the turn-close predicate
/// (`GameState::task_events_pending`, the `Init` clause) never settled
/// (`QA-UAT-SAVE5-CLOSE-HANG`).
///
/// The unit's own cell is not a candidate: the path request for a zero-length
/// move fails (`find_ground_path` has no route to the start), and the oracle's
/// deposit-cell pass needs a neighbour cell surveyed — standing still surveys
/// nothing.
pub(crate) fn auto_survey_can_reach(
    ctx: &TaskCtx<'_>,
    unit: &UnitInfo,
    map: Option<&crate::ai::ThreatMap>,
    reachable: &crate::pathfinding::ReachableMap,
    site: Point,
) -> bool {
    site != unit.grid
        && is_inside_map(site)
        && is_safe(map, site)
        && ctx.accessible(
            unit.unit_type,
            unit.team,
            site,
            crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        )
        && reachable.contains(site)
}

/// `survey_is_visited` for the auto-survey (`TaskAutoSurvey::Execute`:
/// `!(ResourceManager_CargoMap[...] & hash_team_id)`).
pub(crate) fn auto_survey_is_known(ctx: &TaskCtx<'_>, team: TeamId, site: Point) -> bool {
    ctx.world
        .map
        .resources
        .get(site.x, site.y)
        .is_visible_to(team.0)
}

/// `UnitsManager_SetNewOrder(&*unit, ORDER_MOVE, ORDER_STATE_INIT)`
/// (`taskautosurvey.cpp:102`, `:219`) with the target written into the order data
/// (C++ `unit->move_to_grid_x/y = destination`).
pub(crate) fn issue_survey_move(ctx: &mut TaskCtx<'_>, unit: UnitId, destination: Point) {
    let mut data = ctx.order_data(unit);
    data.move_to = destination;
    ctx.set_order_data(unit, data);

    if let Some(mut info) = ctx.unit(unit) {
        info.target_grid = destination;
        ctx.write_unit(unit, info);
    }

    ctx.set_new_order(
        unit,
        crate::enums::UnitOrder::Move,
        crate::enums::UnitOrderState::Init,
    );
}

/// `TaskAutoSurvey::Execute` (`taskautosurvey.cpp:68-238`).
///
/// Two modes, selected by `radius`:
///
/// * `radius == 0` — the "known deposit" pass: over the `grid ± 5` square
///   (`:177-180`, the C++ bounds are exclusive on `lrx`/`lry`) look for a cell the
///   team **already surveyed** that has materials (`cargo & hash_team_id` and
///   `cargo & 0x1F`, `:189`); for each, check its 3×3 neighbours for an unsurveyed
///   non-air cell, and if there is one, drive **onto the surveyed deposit cell**
///   (`destination = position`, `:201-203`);
/// * `radius > 0` — the outward spiral (`:79-171`): walk the ring
///   `direction`/`current_radius` around the mine, prefer unsurveyed reachable
///   cells "away from" the unit's approach direction (`direction2`, `:132-142`),
///   nudge the destination one cell further out from the mining station
///   (`:151-161`), and after a full ring either move (`location_found`), start a
///   wider ring (`continue_search`) or give up (`:96-122`).
///
/// Giving up clears `unit->auto_survey` and the unit's tasks (`:116-117`) — in
/// C++ that is what ends the Auto mode; the port used to leave the flag on and
/// spawned a fresh task every tick.
///
/// The C++ time budget (`TickTimer_HaveTimeToThink() || loop_count < 20`,
/// `:85`) is not modeled: the port runs the search synchronously (the same
/// simplification as `find_search_destination`, see the module docs).
pub(crate) fn auto_survey_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let spiral_mode = matches!(&*kind, TaskKind::AutoSurvey { radius, .. } if *radius != 0);
    let TaskKind::AutoSurvey {
        central_site: _,
        unit: slot,
        radius,
        direction,
        position,
        destination,
        direction2: _,
        continue_search,
        location_found,
        current_radius,
    } = kind
    else {
        return false;
    };

    if *slot != Some(unit) {
        return false;
    }

    // `unit->IsReadyForOrders(this) && GameManager_IsActiveTurn(m_team) && unit->speed > 0`
    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    if !is_ready_for_task(ctx, header, unit)
        || !ctx.world.is_active_turn(info.team)
        || info.speed == 0
    {
        return false;
    }

    if spiral_mode {
        return auto_survey_spiral(kind, ctx, header, unit);
    }

    // `TransporterMap map(&*unit, 2, CAUTION_LEVEL_AVOID_ALL_DAMAGE)` — the threat
    // part of its flood fill.
    let map = damage_map(ctx.world, info.team, &info);
    // The fill half: one `AccessModifier_SameClassBlocks` flood fill per task
    // execution, exactly like `TransporterMap`, so the candidate scan does not
    // run a separate search per cell.
    let reachable = crate::pathfinding::ReachableMap::new(
        ctx.world,
        &info,
        crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    );

    // `Rect bounds`: `ulx = max(1, grid_x - 5)`, `lrx = min(size.x - 1, grid_x + 6)`
    // (exclusive in the C++ loop), the same for `y` (`taskautosurvey.cpp:177-180`).
    let grid_x = i32::from(info.grid.x);
    let grid_y = i32::from(info.grid.y);
    let ulx = (grid_x - 5).max(1);
    let lrx = (grid_x + 6).min(i32::from(MAP_WIDTH) - 1);
    let uly = (grid_y - 5).max(1);
    let lry = (grid_y + 6).min(i32::from(MAP_HEIGHT) - 1);

    *location_found = false;
    let mut minimum_distance = i32::MAX;

    let mut x = ulx;

    while x < lrx {
        let mut y = uly;

        while y < lry {
            let site = Point::new(x as i16, y as i16);
            let cargo = ctx.world.map.resources.get(site.x, site.y);

            // `(cargo_at_site & hash_team_id) && (cargo_at_site & 0x1F)`.
            if cargo.is_visible_to(info.team.0) && cargo.amount() != 0 {
                let distance = crate::access::squared_distance(info.grid, site);

                if !*location_found || minimum_distance > distance {
                    for index_x in (x - 1)..=(x + 1) {
                        for index_y in (y - 1)..=(y + 1) {
                            let inner = ctx.world.map.resources.get(index_x as i16, index_y as i16);

                            // An unsurveyed neighbour that is not open air — the
                            // deposit can still hide something (`:198-199`).
                            if inner.is_visible_to(info.team.0)
                                || surface_type(
                                    ctx.world,
                                    Point::new(index_x as i16, index_y as i16),
                                ) == crate::access::SURFACE_TYPE_AIR
                            {
                                continue;
                            }

                            if auto_survey_can_reach(ctx, &info, map.as_ref(), &reachable, site) {
                                *location_found = true;
                                *destination = site;
                                minimum_distance = distance;
                            }
                        }
                    }
                }
            }

            y += 1;
        }

        x += 1;
    }

    if *location_found {
        // `move_to = destination; radius = 0; SetNewOrder(ORDER_MOVE, ORDER_STATE_INIT)`.
        *radius = 0;
        let target = *destination;
        issue_survey_move(ctx, unit, target);
    } else {
        // `position = (grid_x - 1, grid_y + 1); radius = 1; direction = 0;
        //  current_radius = 0; continue_search = false` (`:222-227`) — switch to
        // the spiral mode on the next call.
        *position = Point::new(info.grid.x.saturating_sub(1), info.grid.y.saturating_add(1));
        *radius = 1;
        *direction = 0;
        *current_radius = 0;
        *continue_search = false;
    }

    true
}

/// The spiral half of `TaskAutoSurvey::Execute` (`taskautosurvey.cpp:79-171`).
pub(crate) fn auto_survey_spiral(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::AutoSurvey {
        central_site,
        unit: _,
        radius,
        direction,
        position,
        destination,
        direction2,
        continue_search,
        location_found,
        current_radius,
    } = kind
    else {
        return false;
    };

    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    let map = damage_map(ctx.world, info.team, &info);
    let reachable = crate::pathfinding::ReachableMap::new(
        ctx.world,
        &info,
        crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    );

    // `target_direction = UnitsManager_GetTargetAngle(unit->grid - central_site)`
    // (`:82-83`): the direction the unit approached the centre from.
    let target_direction = crate::combat::get_target_angle(
        i32::from(info.grid.x) - i32::from(central_site.x),
        i32::from(info.grid.y) - i32::from(central_site.y),
    ) & 0x7;

    loop {
        let step = DIRECTION_OFFSETS[usize::from(*direction) & 0x7];
        *position = Point::new(
            position.x.saturating_add(step.x),
            position.y.saturating_add(step.y),
        );
        *current_radius = current_radius.saturating_add(1);

        if *current_radius >= (*radius).saturating_mul(2) {
            *current_radius = 0;
            *direction = direction.saturating_add(2);

            if *direction >= 8 {
                if *location_found {
                    *radius = 0;
                    let target = *destination;
                    issue_survey_move(ctx, unit, target);

                    return true;
                } else if *continue_search {
                    // The ring was not empty: widen the spiral (`:108-114`).
                    *direction = 0;
                    *continue_search = false;
                    *radius = radius.saturating_add(1);
                    *position =
                        Point::new(position.x.saturating_sub(1), position.y.saturating_add(1));
                } else {
                    // Nothing left to survey: Auto off + `RemoveTasks()` (`:115-122`).
                    if let Some(mut info) = ctx.unit(unit) {
                        info.auto_survey = false;
                        ctx.write_unit(unit, info);
                    }

                    ctx.tm.remove_unit_tasks(ctx.world, unit);
                    ctx.remove_self(header.id);

                    return false;
                }
            }
        }

        if is_inside_map(*position) {
            *continue_search = true;

            if !auto_survey_is_known(ctx, info.team, *position) {
                let mut direction_difference = (crate::combat::get_target_angle(
                    i32::from(position.x) - i32::from(info.grid.x),
                    i32::from(position.y) - i32::from(info.grid.y),
                ) - target_direction
                    + 8)
                    & 0x7;

                if direction_difference > 4 {
                    direction_difference = 8 - direction_difference;
                }

                if (!*location_found || direction_difference > i32::from(*direction2))
                    && auto_survey_can_reach(ctx, &info, map.as_ref(), &reachable, *position)
                {
                    *location_found = true;
                    *destination = *position;
                    *direction2 = direction_difference as u16;

                    // `backup_position = position + DIRECTION_OFFSETS[
                    //  GetTargetAngle(position - central_site)]` (`:151-161`):
                    // step one cell away from the mining station while that
                    // cell is still reachable.
                    let backup_direction = crate::combat::get_target_angle(
                        i32::from(position.x) - i32::from(central_site.x),
                        i32::from(position.y) - i32::from(central_site.y),
                    ) & 0x7;
                    let offset = DIRECTION_OFFSETS[backup_direction as usize];
                    let backup = Point::new(
                        position.x.saturating_add(offset.x),
                        position.y.saturating_add(offset.y),
                    );

                    if auto_survey_can_reach(ctx, &info, map.as_ref(), &reachable, backup) {
                        *destination = backup;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "auto_survey_tests.rs"]
mod tests;
