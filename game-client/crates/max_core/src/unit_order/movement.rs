//! Movement execution: moves, ground, air and path finishing.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Movement (port of UnitInfo::ExecuteMove / Move and GroundPath::Execute)
// ---------------------------------------------------------------------------

/// `UnitInfo::ExecuteMove` (`unitinfo.cpp:1633`).
pub(crate) fn execute_move(ctx: &mut OrderContext<'_>) -> bool {
    refresh_screen(&ctx.unit);

    if access::is_engaged(ctx.world, &ctx.unit) {
        return false;
    }

    if ctx.unit.path.is_some() {
        if ctx.unit.is_air() && ctx.unit.flags & HOVERING == 0 {
            ctx.set_new_order(UnitOrder::TakeOff, UnitOrderState::Init);
            ai_task_flag(ctx.world, "plane takeoff");
            false
        } else {
            if ctx.unit.speed != 0 {
                ai_task_flag(ctx.world, "moving");
            }
            path_execute(ctx)
        }
    } else if ctx.unit.flags & MISSILE_UNIT != 0 {
        // C++ `UnitInfo::ExecuteMove`: a missile without a path explodes on the current
        // cell — the parent strikes, the missile itself is destroyed.
        if let Some(parent_id) = ctx.unit.parent_unit {
            let position = ctx.unit.grid;
            ctx.world.end_attack(ctx.id);
            combat::attack(ctx.world, parent_id, position);
            ctx.world.destroy_unit(ctx.id);
        }
        false
    } else {
        ctx.unit.orders = UnitOrder::Await;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
        false
    }
}

/// `UnitPath::Execute` for the three path implementations.
pub(crate) fn path_execute(ctx: &mut OrderContext<'_>) -> bool {
    match ctx.unit.path.clone() {
        Some(UnitPath::Ground(_)) => ground_path_execute(ctx),
        Some(UnitPath::Air(path)) => {
            // `AirPath::Execute` (`airpath.cpp:175-295`) for a projectile
            // (`MISSILE_UNIT`) steps **pixel by pixel** along the line `m_start_* ->
            // `m_end_*`; `unit_move` (the paced pixel cell transition of a unit) does
            // not apply to projectiles, and the budget does not pace them.
            if ctx.unit.flags & MISSILE_UNIT != 0 {
                missile_path_execute(ctx, &path);
                false
            } else {
                air_path_execute(ctx, &path)
            }
        }
        Some(UnitPath::Builder(_)) => builder_path_execute(ctx),
        None => false,
    }
}

/// `GroundPath::Execute` (`groundpath.cpp:210`).
///
/// The pixel part (`Paths_CalculateStep` speed spend) is preserved;
/// the cell transition is performed by [`unit_move`] (divergence 1 in the
/// module header).
pub(crate) fn ground_path_execute(ctx: &mut OrderContext<'_>) -> bool {
    let (end_x, end_y, step_index) = match ctx.unit.path.as_ref() {
        Some(UnitPath::Ground(path)) => (path.end_x, path.end_y, path.step_index),
        _ => return false,
    };

    ctx.data.move_to = Point::new(end_x, end_y);
    ctx.unit.target_grid = ctx.data.move_to;

    let mut step_index = step_index as usize;
    let step;

    // Skipping zero steps (`for (step = m_steps[m_step_index]; step->x == 0 ...)`).
    loop {
        let steps = match ctx.unit.path.as_ref() {
            Some(UnitPath::Ground(path)) => &path.steps,
            _ => return false,
        };

        if step_index >= steps.len() {
            ctx.blocked_on_path_request(true);
            if let Some(UnitPath::Ground(path)) = ctx.unit.path.as_mut() {
                path.step_index = step_index as u32;
            }
            return false;
        }

        let candidate = steps[step_index];
        if candidate.x != 0 || candidate.y != 0 {
            step = candidate;
            break;
        }

        step_index += 1;
    }

    if let Some(UnitPath::Ground(path)) = ctx.unit.path.as_mut() {
        path.step_index = step_index as u32;
    }

    let angle = paths_get_angle(i32::from(step.x), i32::from(step.y));
    let offset = DIRECTION_OFFSETS[(angle & 7) as usize];

    let mut speed = ctx.unit.speed;
    if ctx.unit.group_speed > 0 {
        speed = ctx.unit.group_speed - 1;
    }

    if speed == 0 || ctx.unit.engine == 0 {
        if ctx.unit.engine != 0 {
            ctx.unit.state = UnitOrderState::ExecutingOrder;
            ctx.move_finished(true);
        } else {
            // `ClearUnitList()` — removing the group order (P5 access).
            ctx.blocked_on_path_request(true);
        }
        return false;
    }

    if paths_update_angle(&mut ctx.unit, angle) {
        return false;
    }

    let grid = ctx.unit.grid;
    let target = Point::new(grid.x + offset.x, grid.y + offset.y);

    if ctx.world.map.index(target.x, target.y).is_none() {
        ctx.blocked_on_path_request(true);
        return false;
    }

    // `ORDER_MOVE_TO_UNIT`: receiving cargo on the target cell.
    if ctx.unit.orders == UnitOrder::MoveToUnit {
        if let Some(receiver) = access::get_receiver_unit(ctx.world, &ctx.unit, target) {
            let receiver_unit = ctx.other(receiver);
            let stored = receiver_unit
                .as_ref()
                .map(|unit| access::get_stored_unit_count(ctx.world, unit))
                .unwrap_or(0);
            let storable = receiver_unit
                .as_ref()
                .map(|unit| {
                    unit.base_values
                        .get_attribute(crate::unit_values::ATTRIB_STORAGE)
                })
                .unwrap_or(0);

            if stored >= storable {
                ctx.blocked_on_path_request(true);
            } else {
                ctx.unit.orders = UnitOrder::Idle;
                let receiver_type = receiver_unit.as_ref().map(|unit| unit.unit_type);
                if receiver_type == Some(UnitType::SeaTransport)
                    || receiver_type == Some(UnitType::ArmouredPersonnelCarrier)
                {
                    ctx.unit.state = UnitOrderState::PrepareStore;
                } else {
                    ctx.unit.state = UnitOrderState::Store;
                }
                ctx.unit.parent_unit = Some(receiver);
                ctx.unit.path = None;
                ctx.scale(UnitOrderState::Shrink);
            }
            return false;
        }
    }

    access::paths_is_occupied(ctx.world, target, i32::from(ctx.unit.angle), ctx.unit.team);

    let cost = access::is_accessible_unit(
        ctx.world,
        &ctx.unit,
        target,
        access::ACCESS_MODIFIER_IGNORE_VISIBILITY
            | access::ACCESS_MODIFIER_MOVES_UNDER_BRIDGE
            | access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) as i32;

    if cost != 0 {
        let is_diagonal_step = offset.x != 0 && offset.y != 0;

        if paths_calculate_step(
            &mut ctx.unit,
            cost,
            is_diagonal_step,
            false,
            ctx.world.real_time,
        ) {
            ctx.unit.moved = 0;
            clear_movement_wait(&mut ctx.unit);
            ctx.unit.state = UnitOrderState::InTransition;
            ctx.unit.in_transit = true;
            true
        } else {
            ctx.unit.state = UnitOrderState::ExecutingOrder;
            ctx.move_finished(true);
            false
        }
    } else {
        // `Access_SetUnitDestination` (`groundpath.cpp:398`).
        let mode = !ctx.unit.is_sea() && !ctx.unit.is_amphibious();
        if access::set_unit_destination(ctx.world, &ctx.unit, grid, target, mode) {
            if register_movement_wait(&mut ctx.unit) {
                ctx.blocked_on_path_request(true);
            }
        } else {
            clear_movement_wait(&mut ctx.unit);

            // `groundpath.cpp:415-423`:
            //
            // ```c
            // if (unit->GetOrder() == ORDER_BUILD ||
            //     UnitsManager_TeamInfo[unit->team].team_type == TEAM_TYPE_ELIMINATED ||
            //     (GameManager_GameState == GAME_STATE_9_END_TURN && GameManager_TurnTimerValue == 0)) {
            //     unit->BlockedOnPathRequest();
            // } else if (... || Paths_RequestPath(unit, …)) {
            //     unit->SetOrderState(ORDER_STATE_NEW_ORDER);
            // }
            // ```
            //
            // The turn clock conjunct was missing: for as long as the turn is only
            // being **closed** (`GAME_STATE_9_END_TURN`, the `ClosingTurn` drain) the
            // port treated every blocked route cell as "out of time" and dropped the
            // route (`BlockedOnPathRequest`: path = `None`, order `AWAIT`) where the
            // oracle asks for a new path and keeps walking. The unit therefore lost
            // its route exactly at the turn end — the manual defect "the assigned
            // route is dropped instead of being walked at the end of the turn".
            // `GameState::turn_timer_zero` is the port of `GameManager_TurnTimerValue
            // == 0` (timer off or expired, carried in by the close).
            if ctx.unit.orders == UnitOrder::Build
                || ctx.world.teams[ctx.unit.team.0 as usize].team_type
                    == crate::team::TeamKind::Eliminated
                || (ctx.world.game_state == crate::enums::GameStateType::EndTurn
                    && ctx.world.turn_timer_zero())
            {
                ctx.blocked_on_path_request(true);
            } else if ctx.world.teams[ctx.unit.team.0 as usize].team_type
                == crate::team::TeamKind::Remote
                || pathfinding::request_path(
                    ctx.world,
                    ctx.id,
                    access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                )
            {
                ctx.unit.state = UnitOrderState::NewOrder;
            }
        }
        false
    }
}

/// `AirPath::Execute` (`airpath.cpp:175-295`) — an aircraft flies **in pixels**
/// along the straight segment built by `Paths_GetAirPath`: `m_step_x += m_delta_x`,
/// `position = (m_step >> 16) + m_start`, `unit->x/y` is the sprite position and
/// `grid_x/grid_y` are only recomputed from it (`>> 6`). The angle is `m_angle`
/// (`UnitsManager_GetTargetAngle` of the segment), so a diagonal route is a
/// straight line in the air, not the 8-direction cell stair of the ground path.
///
/// The movement is paced **per pixel**, not per cell: one `AirPath` step
/// (`unit->max_velocity` quarter-cell steps, `Paths_GetAirPath`, `paths.cpp:97`)
/// is spread over several simulation ticks by the movement budget
/// ([`GameState::movement_pixels`], [`crate::game::AirCredit`]), so the aircraft
/// advances the same 4-5 pixels per tick as a ground unit and the drawing never
/// sees a 16-pixel hop. `Paths_TakeStep(unit, 1)` is still called on exactly the
/// C++ condition `m_length % unit->max_velocity == 0` after a step completes —
/// one movement point per cell, so the per-turn range is unchanged.
///
/// The C++ `do { } while (unit invisible)` loop only batches steps for an
/// invisible unit; `GameManager_PlayerTeam` is a local UI field, so the port takes
/// the single per-tick step (DESIGN 6.1).
///
/// Returns `false` always: the cell is not completed by [`unit_move`] — the pixel
/// position is the state, so `InTransition` is not entered for aircraft.
pub(crate) fn air_path_execute(ctx: &mut OrderContext<'_>, path: &AirPath) -> bool {
    ctx.data.move_to = Point::new(path.end_x, path.end_y);
    ctx.unit.target_grid = ctx.data.move_to;

    let grid = ctx.unit.grid;
    let dx = i32::from(path.end_x) - i32::from(grid.x);
    let dy = i32::from(path.end_y) - i32::from(grid.y);

    if dx == 0 && dy == 0 && path.length <= 0 {
        // `AirPath::Execute` (`airpath.cpp:281-283`): the last pixel step calls
        // `Paths_FinishMove` — the arrival is not a plain "blocked" end of move.
        paths_finish_move(ctx);
        return false;
    }

    if ctx.unit.is_air() {
        // C++ `AirPath::Execute` (`airpath.cpp:186-199`): the speed and engine
        // check is **inside** `if (unit->flags & MOBILE_AIR_UNIT)`, and the speed
        // compared is the usable one (with a group order — `group_speed - 1`). For
        // projectiles (`MISSILE_UNIT`, `speed = 0` from `SC_ATTRI`) there is no
        // such check — they fly by `m_length` and finish with `Paths_FinishMove`.
        let mut speed = ctx.unit.speed;

        if ctx.unit.group_speed > 0 {
            speed = ctx.unit.group_speed - 1;
        }

        if speed == 0 || ctx.unit.engine == 0 {
            ctx.unit.state = UnitOrderState::ExecutingOrder;
            ctx.move_finished(true);
            return false;
        }
    }

    if paths_update_angle(&mut ctx.unit, i32::from(path.angle)) {
        return false;
    }

    let mut path = *path;
    let max_velocity = i32::from(ctx.unit.max_velocity).max(1);
    let mut stepped = false;

    // The movement budget paces the pixel substeps: at most one budget window per
    // tick (`MOVEMENT_CELLS_PER_SECOND` cells/s), and every pixel is charged.
    let pixels = ctx.world.movement_pixels(ctx.id);
    let mut budget = i32::try_from(pixels).unwrap_or(i32::MAX);
    let mut advanced = 0i32;

    while budget > 0 && path.length > 0 {
        // One phase query borrows the budget table; the borrow ends with the block
        // so the unit/path updates below are free.
        let (take, position_x, position_y, steps) =
            match ctx.world.air_credit(ctx.id, &path, &ctx.unit) {
                Some(credit) => {
                    let remaining = credit.remaining_pixels(&path).max(1);
                    let take = remaining.min(budget);
                    let (x, y, steps) = credit.advance(take);

                    (take, x, y, steps)
                }
                None => break,
            };

        budget -= take;
        advanced += take;
        stepped = true;

        // `OffsetDrawZones` + `grid_x = x >> 6` (`airpath.cpp:238-242`): the pixel
        // is the drawn position, the cell only follows it.
        ctx.unit.x = position_x.clamp(0, i32::from(u16::MAX)) as u16;
        ctx.unit.y = position_y.clamp(0, i32::from(u16::MAX)) as u16;
        ctx.unit.grid = Point::new(
            (position_x >> 6).clamp(0, i32::from(crate::geo::MAP_WIDTH) - 1) as i16,
            (position_y >> 6).clamp(0, i32::from(crate::geo::MAP_HEIGHT) - 1) as i16,
        );

        // A whole `AirPath` step: the counters advance exactly as in
        // `m_step_x += m_delta_x; --m_length` (`airpath.cpp:219-244`).
        for _ in 0..steps.min(i32::from(path.length)) {
            path.step_x = path.step_x.wrapping_add(path.delta_x);
            path.step_y = path.step_y.wrapping_add(path.delta_y);
            path.length -= 1;

            // `Paths_TakeStep(unit, 1)` (`airpath.cpp:272-278`): one `speed` point
            // per `max_velocity` pixel steps, i.e. one point per crossed cell.
            // Without it an aircraft flew its whole `speed` allowance on every order
            // and never ran out of it within a turn (defect 3 of the manual 1.2 run).
            if ctx.unit.is_air() && i32::from(path.length) % max_velocity == 0 {
                paths_take_step(&mut ctx.unit, 1, ctx.world.real_time);
            }
        }
    }

    if path.length <= 0 {
        // The last pixel lands exactly on the segment endpoint: `m_step` now holds
        // the whole segment (`airpath.cpp` `Paths_FinishMove` reads the cell, the
        // port also snaps the pixel). On the destination cell the endpoint is its
        // center (`UnitInfo::SetPosition`): the fixed-point `m_delta` truncates the
        // step by up to a pixel, so the landing pixel is snapped to the center.
        let mut end_x = i32::from(path.start_x) + (path.step_x >> 16);
        let mut end_y = i32::from(path.start_y) + (path.step_y >> 16);

        if (end_x >> 6) == i32::from(path.end_x) && (end_y >> 6) == i32::from(path.end_y) {
            end_x = i32::from(path.end_x) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
            end_y = i32::from(path.end_y) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2;
        }

        ctx.unit.x = end_x.clamp(0, i32::from(u16::MAX)) as u16;
        ctx.unit.y = end_y.clamp(0, i32::from(u16::MAX)) as u16;
        ctx.unit.grid = Point::new(
            (end_x >> 6).clamp(0, i32::from(crate::geo::MAP_WIDTH) - 1) as i16,
            (end_y >> 6).clamp(0, i32::from(crate::geo::MAP_HEIGHT) - 1) as i16,
        );

        if let Some(credit) = ctx.world.air_credit(ctx.id, &path, &ctx.unit) {
            credit.complete_segment(&path);
        }
    }

    ctx.world.spend_movement(ctx.id, i64::from(advanced));

    if let Some(UnitPath::Air(stored)) = ctx.unit.path.as_mut() {
        *stored = path;
    }

    if path.length <= 0 {
        // `m_length == 0` (`airpath.cpp:281-283`) → `Paths_FinishMove`: on the end
        // cell the route is over; short of it the route was clamped by `speed`
        // (`Paths_GetAirPath`), and the oracle re-requests the rest of the segment
        // and finishes the move for this turn (`airpath.cpp:437-444`).
        if ctx.unit.grid == Point::new(path.end_x, path.end_y) {
            paths_finish_move(ctx);
        } else {
            ctx.unit.state = UnitOrderState::ExecutingOrder;
            let target = Point::new(path.end_x, path.end_y);
            ctx.unit.path = pathfinding::paths_get_air_path(ctx.world, &mut ctx.unit, target)
                .map(UnitPath::Air);
            ctx.move_finished(true);
        }
    } else if stepped {
        // The order stays `ORDER_STATE_IN_PROGRESS`, like the C++ `Execute`.
        ctx.unit.state = UnitOrderState::InProgress;
    }

    false
}

/// `Paths_FinishMove` (`airpath.cpp:408-456`) — the air path is exhausted
/// (`m_length == 0`): the unit lands into a bay, starts loading into a transport, or
/// finishes its move.
///
/// The port used to go straight to [`OrderContext::blocked_on_path_request`], which is
/// the last resort of the C++ function only: an air transport that reached the passenger
/// it was sent to load stayed in `ORDER_AWAIT` with `parent = passenger` and the
/// passenger was never taken aboard.
///
/// The `path->GetEndX() != grid_x` branch of C++ (an air route clamped by `speed`:
/// the rest of the segment is re-requested and `MoveFinished` runs) is handled by
/// the caller [`air_path_execute`], which checks the end cell before calling this
/// function — so here "at the path end" always means "at the order destination".
pub(crate) fn paths_finish_move(ctx: &mut OrderContext<'_>) {
    // `unit->Redraw()` — the shadow of a hovering aircraft; the presentation layer
    // recomputes it from `HOVERING` (`air_shadow_offset`).
    ctx.unit.path = None;

    // `if (!UnitsManager_LoadUnit(unit)) { вЂ¦ unit->BlockedOnPathRequest(); }`
    if load_unit(ctx) {
        return;
    }

    if ctx.unit.unit_type == UnitType::AirTransport {
        if let Some(passenger_id) = ctx.unit.parent_unit {
            if i32::from(ctx.unit.storage)
                < ctx
                    .unit
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_STORAGE)
            {
                if access::get_team_unit(ctx.world, ctx.unit.grid, ctx.unit.team, MOBILE_LAND_UNIT)
                    == Some(passenger_id)
                {
                    // `unit->SetOrder(ORDER_LOAD); unit->SetOrderState(ORDER_STATE_INIT)`
                    // (plain setters in C++, not `UnitsManager_SetNewOrder`).
                    ctx.unit.orders = UnitOrder::Load;
                    ctx.unit.state = UnitOrderState::Init;

                    return;
                }
            } else {
                // The hold is full: the transport is no longer waiting for this passenger.
                ctx.unit.parent_unit = None;
            }
        }
    }

    ctx.blocked_on_path_request(true);
}
