//! Unit-specific movement: loading, builder and missile paths, unit move.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitsManager_LoadUnit` (`units_manager.cpp:5027`) — an air unit that finished its
/// path over its own landing pad or hangar starts landing instead of stopping.
///
/// Returns `true` when the order was taken over; the caller then skips the rest of
/// `Paths_FinishMove`.
pub(crate) fn load_unit(ctx: &mut OrderContext<'_>) -> bool {
    let grid = ctx.unit.grid;
    let Some(shop_id) = access::get_receiver_unit(ctx.world, &ctx.unit, grid) else {
        return false;
    };
    let Some(shop) = ctx.other(shop_id) else {
        return false;
    };

    if shop.unit_type == UnitType::LandingPad
        && access::get_unit2(ctx.world, grid, ctx.unit.team).is_none()
    {
        ctx.unit.parent_unit = None;
        ctx.unit.orders = UnitOrder::Land;
        ctx.unit.state = UnitOrderState::Init;

        return true;
    }

    if shop.unit_type == UnitType::Hangar && ctx.unit.orders == UnitOrder::MoveToUnit {
        let stored_units = access::get_stored_unit_count(ctx.world, &shop);
        let storable_units = shop
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_STORAGE);

        if stored_units == storable_units {
            ctx.unit.orders = UnitOrder::Await;
            ctx.unit.state = UnitOrderState::ExecutingOrder;
        } else {
            ctx.unit.parent_unit = Some(shop_id);
            ctx.unit.orders = UnitOrder::Land;
            ctx.unit.state = UnitOrderState::Init;
        }

        return true;
    }

    false
}

/// `BuilderPath::Execute` (`builderpath.cpp`) — the builder's step to the target.
pub(crate) fn builder_path_execute(ctx: &mut OrderContext<'_>) -> bool {
    let target = ctx.data.move_to;
    let Some(step) = pathfinding::builder_path_step(ctx.world, &ctx.unit, target) else {
        ctx.blocked_on_path_request(true);
        return false;
    };

    let angle = paths_get_angle(i32::from(step.x), i32::from(step.y));
    if paths_update_angle(&mut ctx.unit, angle) {
        return false;
    }

    ctx.unit.state = UnitOrderState::InTransition;
    ctx.unit.in_transit = true;
    ctx.unit.moved = 0;
    true
}

/// `AirPath::Execute` (`airpath.cpp:175-295`) for a **projectile**: a pixel step
/// along the line from the launch point to the target.
///
/// C++ `AirPath::Execute` on each call:
///
/// ```text
/// m_step_x += m_delta_x;                      // airpath.cpp:219-220
/// m_step_y += m_delta_y;
/// position_x = (m_step_x >> 16) + m_start_x;  // :222-223
/// position_y = (m_step_y >> 16) + m_start_y;
/// grid_x = (position_x >> 6) - unit->grid_x;  // :226-227
/// if (grid_x || grid_y) {                     // :229
///     if (MISSILE_UNIT) Paths_DrawMissile(unit, position_x, position_y);  // :231
/// }
/// unit->OffsetDrawZones(offset_x, offset_y);  // :240 — x/y := position
/// unit->grid_x = unit->x >> 6;                 // :241-242
/// --m_length;                                  // :244
/// ```
///
/// `m_delta_*` — the 22-bit step fraction (pixels/tick), `m_start_*` — the pixel
/// of the launch cell center, `m_length` — the number of ticks (≈ the number of cells of distance).
/// Result: the projectile traverses **the same segment** as in the original, not an 8-direction
/// polyline over cells. The cell (`grid`) is recomputed from the pixel, and
/// the trail (`Paths_DrawMissile`) is placed from "was → became" — also along the line.
pub(crate) fn missile_path_execute(ctx: &mut OrderContext<'_>, path: &AirPath) {
    let mut path = *path;

    // The projectile does not turn (`AirPath::AirPath`: `m_angle = unit->angle`),
    // so `Paths_UpdateAngle` in C++ returns false immediately; the step
    // is performed only when the angle already matches.
    if paths_update_angle(&mut ctx.unit, i32::from(path.angle)) {
        if let Some(UnitPath::Air(stored)) = ctx.unit.path.as_mut() {
            *stored = path;
        }

        return;
    }

    path.step_x = path.step_x.wrapping_add(path.delta_x);
    path.step_y = path.step_y.wrapping_add(path.delta_y);

    let position_x = (path.step_x >> 16) + i32::from(path.start_x);
    let position_y = (path.step_y >> 16) + i32::from(path.start_y);

    let old_grid = ctx.unit.grid;
    let old_pixel = (i32::from(ctx.unit.x), i32::from(ctx.unit.y));

    // `OffsetDrawZones`: the pixel position of the projectile sprite.
    ctx.unit.x = position_x.clamp(0, i32::from(u16::MAX)) as u16;
    ctx.unit.y = position_y.clamp(0, i32::from(u16::MAX)) as u16;

    let grid = Point::new(
        (position_x >> 6).clamp(0, i32::from(crate::geo::MAP_WIDTH) - 1) as i16,
        (position_y >> 6).clamp(0, i32::from(crate::geo::MAP_HEIGHT) - 1) as i16,
    );

    if grid != old_grid {
        ctx.unit.grid = grid;
        // `Paths_DrawMissile(unit, position_x, position_y)` (`airpath.cpp:231`,
        // `:362-406`): three particles in the **left** cell (`grid_x/grid_y` are still
        // old: C++ calls this before updating `unit->grid_*`) on the segment "old
        // pixel в†’ new pixel".
        spawn_missile_trail(
            ctx.world,
            &ctx.unit,
            old_grid,
            old_pixel,
            (position_x, position_y),
        );
    }

    path.length = path.length.saturating_sub(1);

    if path.length > 0 {
        if let Some(UnitPath::Air(stored)) = ctx.unit.path.as_mut() {
            *stored = path;
        }

        return;
    }

    // `Paths_FinishMove` (`airpath.cpp:408-420`) for `MISSILE_UNIT`:
    // `UnitsManager_EndAttack` → `parent->Attack(grid_x, grid_y)` →
    // `UnitsManager_DestroyUnit(unit)`.
    ctx.unit.path = None;

    if let Some(parent_id) = ctx.unit.parent_unit {
        let position = ctx.unit.grid;
        ctx.world.end_attack(ctx.id);
        combat::attack(ctx.world, parent_id, position);
        ctx.world.destroy_unit(ctx.id);
    }
}

/// `Paths_DrawMissile` (`airpath.cpp:362-406`) — the trail behind a flying projectile.
///
/// C++ on every projectile cell transition (`AirPath::Execute`,
/// `airpath.cpp:229-232`, the `grid_x || grid_y` branch for `MISSILE_UNIT`) calls
/// `Paths_DrawMissile` and places **three** effect units on the cell the projectile
/// leaves:
/// * `ROCKET` → `RKTSMOKE` (5 frames `D_RKTSMOKE`), `TORPEDO` → `TRPBUBLE`
///   (3 frames `D_TRPBUBLE`);
/// * `UnitsManager_DeployUnit(..., skip_map_status_update = true)` with flags from
///   `SC_UNITS`: both have `EXPLODING|ANIMATED|MISSILE_UNIT` (`TRPBUBLE` also
///   `GROUND_COVER`), so `UnitInfo` immediately gets
///   `ORDER_EXPLODE`/`ORDER_STATE_DESTROY` (`units_manager.cpp:2390-2393`);
/// * frames are advanced by `UnitsManager_ProgressExplosion` (`units_manager.cpp:4006`):
///   `moved & 1` → `image_index + 1`, removal at `image_index ==
///   `image_index_max` (4 for smoke, 2 for bubbles);
/// * `OffsetDrawZones` spreads the three particles along the segment "old projectile pixel
///   в†’ new pixel" at 0, 1/3 and 2/3 вЂ” this is drawing only (`unit->x/y` of the
///   particles themselves does not change).
///
/// The port stores the spread in the particles' pixel `x/y` (the effect renderer takes them
/// instead of the cell), the cell itself stays the C++ one (left). The spawn does not depend
/// on visibility: in C++ `Paths_DrawMissile` is called only with
/// `IsVisibleToTeam(GameManager_PlayerTeam)`, but `GameManager_PlayerTeam` is a
/// local UI field, and binding to it would diverge client states
/// (DESIGN §6.1). Particle visibility is set by `UnitInfo::InitStealthStatus`
/// (own team; `skip_map_status_update = true`), so foreign trails are not
/// drawn — as in C++.
pub(crate) fn spawn_missile_trail(
    state: &mut GameState,
    unit: &UnitInfo,
    spawn_grid: Point,
    from_pixel: (i32, i32),
    to_pixel: (i32, i32),
) {
    let particle_type = match unit.unit_type {
        UnitType::Rocket => UnitType::RocketSmoke,
        UnitType::Torpedo => UnitType::TorpedoBubble,
        _ => return,
    };

    let (start_x, start_y) = from_pixel;
    let delta_x = to_pixel.0 - start_x;
    let delta_y = to_pixel.1 - start_y;

    if delta_x == 0 && delta_y == 0 {
        return;
    }

    // `index = 3` in C++: exactly three particles per cell.
    for index in 0..3 {
        let Some(particle_id) = state.spawn_unit(particle_type, unit.team, spawn_grid, 0) else {
            continue;
        };

        if let Some(mut particle) = state.unit(particle_id).cloned() {
            // `OffsetDrawZones(unit->x + (delta >> 16) - particle->x)`:
            // 0, 1/3 and 2/3 of the segment.
            particle.x = (start_x + delta_x * index / 3) as u16;
            particle.y = (start_y + delta_y * index / 3) as u16;
            // Visibility — like `UnitInfo::InitStealthStatus` at
            // `UnitsManager_DeployUnit`: the particle is seen only by its own team
            // (`Paths_DrawMissile` skips `Access_UpdateMapStatus`).
            state.write_unit(particle_id, particle);
        }
    }
}

/// `UnitInfo::Move` (`unitinfo.cpp:1730`) — one pixel step of a cell transition,
/// paced by the movement budget.
///
/// The oracle walks the hull **pixel by pixel** and enters the next cell only when
/// `moved` reached `GFX_MAP_TILE_SIZE`: `OffsetDrawZones(distance_x, distance_y)`
/// moves `x/y`, `grid_x = x >> 6` recomputes the cell from the pixel, and the last
/// step completes the cell (`path->UpdateUnitAngle`, `IN_PROGRESS`). The speed of
/// the walk is the `velocity` acceleration (`unitinfo.cpp:1741-1747`); the port
/// substitutes the per-tick movement budget
/// ([`GameState::movement_pixels`], `MOVEMENT_CELLS_PER_SECOND` cells per second at
/// 60 Hz) — the same pixels per tick the drawing used to interpolate with, now
/// walked by the simulation itself.
///
/// # The cell border
///
/// `grid_x = x >> 6` changes the unit's cell when its **pixel** crosses the border
/// between two cells — half a cell before the sprite reaches the next center. That
/// is the oracle's moment for `Hash_MapHash.Remove/Add` and
/// `Access_UpdateMapStatus`, so the port's reaction/interception check
/// ([`GameState::check_movement_interception`], triggered by the grid change in
/// [`GameState::write_unit`]) fires on the same border. The cell transition itself
/// ends on the next center (`moved == 64`), where `x/y` is snapped exactly to
/// `UnitInfo::SetPosition`.
pub(crate) fn unit_move(ctx: &mut OrderContext<'_>) {
    if access::is_engaged(ctx.world, &ctx.unit) {
        return;
    }

    refresh_screen(&ctx.unit);

    if ctx.unit.state != UnitOrderState::InTransition {
        return;
    }

    let offset = DIRECTION_OFFSETS[(ctx.unit.angle & 7) as usize];

    // Whole pixels of this pass: the movement budget (the oracle's `velocity`),
    // clipped to the end of the cell so the hull lands exactly on the center.
    let pixels = ctx.world.movement_pixels(ctx.id);
    let moved = i32::from(ctx.unit.moved);
    let remaining = GFX_MAP_TILE_SIZE - moved;
    let step = i32::try_from(pixels)
        .unwrap_or(remaining)
        .clamp(0, remaining);

    if step == 0 {
        return;
    }

    // The step destination cell — what `GroundPath::Execute` validated before the
    // transition started (`groundpath.cpp:264-319`). It is only known while the hull
    // still is in its source cell: at `moved >= 32` the pixel has already crossed the
    // border and `grid` is the entered cell, so `grid + offset` would be the cell
    // beyond it. This is also the cell the hull **enters**:
    //
    // a diagonal step puts the raster pixel exactly on the shared corner of four
    // cells at the crossing (`moved + step == 64` with the 4-pixel budget), where
    // `x >> 6`/`y >> 6` names a *side* cell — for a NE step from `(22,21)` the
    // corner pixel belongs to `(23,21)`, not to the entered `(23,20)`. The side cell
    // then made the occupancy check below cancel the whole route (the engineer was
    // blocked by a unit standing beside the diagonal, stopped mid-cell and snapped
    // back — the "engineer does not move" defect).
    let target = Point::new(ctx.unit.grid.x + offset.x, ctx.unit.grid.y + offset.y);

    if moved == 0 && ctx.world.map.index(target.x, target.y).is_none() {
        ctx.blocked_on_path_request(true);
        return;
    }

    let distance_x = i32::from(offset.x) * step;
    let distance_y = i32::from(offset.y) * step;
    let x = (i32::from(ctx.unit.x) + distance_x).clamp(0, i32::from(u16::MAX));
    let y = (i32::from(ctx.unit.y) + distance_y).clamp(0, i32::from(u16::MAX));

    // Cell occupancy at the moment the hull crosses the border. The step was
    // validated by `ground_path_execute` when it started, but the hull remains on
    // the source cell until the pixels pass `GFX_MAP_TILE_SIZE / 2`
    // (`grid_x = x / GFX_MAP_TILE_SIZE`, `unitinfo.cpp:1801-1803`): two units that
    // start the same cell in one tick both pass that check and would then share it.
    // `Access_IsAccessible` with `AccessModifier_SameClassBlocks` is the rule (a
    // mobile sea/land unit blocks the cell, `access.cpp:139-148`), and it keeps the
    // allowed cases open: a bridge (`access.cpp:169-192`), a mine
    // (`access.cpp:194-199`) and ground cover (`ROAD`/slabs) leave the cell
    // enterable, so only a second ship is refused here.
    //
    // The entered cell is the step destination (`target`), never the raw pixel cell:
    // on a diagonal the pixel cell is a side cell (see above). The crossing itself is
    // detected on the pixel, as before — the hull changes cells at the border.
    let crossed = x >> 6 != i32::from(ctx.unit.grid.x) || y >> 6 != i32::from(ctx.unit.grid.y);
    let entered = if crossed { target } else { ctx.unit.grid };

    if entered != ctx.unit.grid
        && access::is_accessible_unit(
            ctx.world,
            &ctx.unit,
            entered,
            access::ACCESS_MODIFIER_IGNORE_VISIBILITY
                | access::ACCESS_MODIFIER_MOVES_UNDER_BRIDGE
                | access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) == 0
    {
        // `BlockedOnPathRequest`: the unit stops on its own cell instead of
        // entering the occupied one (the same outcome as a blocked step in the
        // oracle); `move_finished` resets `moved`/`in_transit`. The pixel is
        // snapped back to the cell center, so the sprite, the cell and the CRC
        // agree on the stop point.
        ctx.blocked_on_path_request(true);
        update_grid_position(&mut ctx.unit);

        return;
    }

    ctx.world.spend_movement(ctx.id, i64::from(step));

    // `OffsetDrawZones(distance_x, distance_y)` and `grid_x = x / GFX_MAP_TILE_SIZE`
    // (`unitinfo.cpp:1799-1803`): the sprite pixel and the cell it occupies.
    ctx.unit.x = x as u16;
    ctx.unit.y = y as u16;
    ctx.unit.grid = entered;
    ctx.unit.moved = (moved + step) as u8;

    if moved + step < GFX_MAP_TILE_SIZE {
        // Still walking inside the cell: the order stays `IN_TRANSITION`.
        return;
    }

    // `moved == GFX_MAP_TILE_SIZE`: the cell is complete. The pixel is snapped to the
    // center of the entered cell (`UnitInfo::SetPosition`, `:1301`), so the sprite
    // and every cell-derived effect agree on the stop point.
    ctx.unit.moved = 0;
    ctx.unit.in_transit = false;
    update_grid_position(&mut ctx.unit);

    // `GroundPath::Execute` (`groundpath.cpp:327-360`): an amphibious unit
    // switches its sprite block with the terrain it just entered — the carrier
    // submerges on water and surfaces on land, `SUBMARNE` keeps its underwater
    // block (the surfaced one is set by `SpotByTeam`).
    if ctx.unit.flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) == (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT)
    {
        let entered = ctx.unit.grid;
        let base = terrain_image_base(ctx.world, &ctx.unit, entered);

        if ctx.unit.image_base != base {
            ctx.unit.image_base = base;
            ctx.unit.image_index = base.wrapping_add(i16::from(ctx.unit.angle));

            if let Some(presentation) = ctx.world.presentation_mut(ctx.id) {
                presentation.firing_image_base =
                    if ctx.unit.unit_type == UnitType::ArmouredPersonnelCarrier {
                        base
                    } else {
                        base.wrapping_add(16)
                    };
            }
        }
    }

    // Projectiles do not reach here: [`path_execute`] moves them pixel by pixel
    // ([`missile_path_execute`]) and the trail is placed from the pixel segment
    // (`Paths_DrawMissile`, `airpath.cpp:229-232`).

    // C++ `Move()` at `moved == GFX_MAP_TILE_SIZE`:
    // `path_steps[step_index]->x -= offset_x` — the step is "eaten" by the transition.
    if let Some(UnitPath::Ground(path)) = ctx.unit.path.as_mut() {
        if let Some(step) = path.steps.get_mut(path.step_index as usize) {
            // An emergency stop that arrived while the hull was mid-cell emptied the
            // route (`GroundPath::CancelMovement`: `m_steps.Clear(); AddStep(0, 0)`).
            // The oracle never subtracts the offset from that empty marker — its
            // `Move()` completes the cell before the queued stop is processed — so
            // the port skips the subtraction for a zero step: otherwise the marker
            // turns into the opposite direction and the halted unit walks back a cell.
            if step.x != 0 || step.y != 0 {
                step.x = step.x.wrapping_sub(offset.x as i8);
                step.y = step.y.wrapping_sub(offset.y as i8);
            }
        }
    }

    // C++ `UnitInfo::Move` (`unitinfo.cpp:1835`): when a cell completes
    // `path->UpdateUnitAngle(this)` makes one rotation step toward the next route
    // step. A temporary step snapshot is needed to avoid holding a
    // `ctx.unit.path` borrow at the same time as `&mut ctx.unit`.
    if let Some(UnitPath::Ground(path)) = ctx.unit.path.as_ref() {
        if let Some(next) = path.steps.get(path.step_index as usize + 1).copied() {
            paths_update_angle(
                &mut ctx.unit,
                paths_get_angle(i32::from(next.x), i32::from(next.y)),
            );
        }
    }

    ctx.unit.state = UnitOrderState::InProgress;

    // C++ `UnitInfo::Move` (`unitinfo.cpp:1835-1844`): when a cell is completed and
    // the order is `ORDER_BUILD` with a non-empty queue, the builder starts the next
    // building on the cell it just entered — `UnitInfo::Build`:
    // `IssueBuildOrder(this, &grid_x, &grid_y, *build_list[0])` (the four anchors
    // around the builder, `units_manager.cpp:4998`), then `build_time` from
    // `BuildMenu_GetTurnsToBuild` and `StartBuilding()` at that site. This is the
    // repeated construction of a `Path` order (`GameManager_PathBuild`).
    if ctx.unit.orders == UnitOrder::Build && !ctx.unit.build_list.is_empty() {
        let head = ctx.unit.build_list[0];

        if let Some(site) =
            production::initial_build_site(ctx.world, ctx.unit.team, head, ctx.unit.grid, &[ctx.id])
        {
            ctx.unit.target_grid = site;
            ctx.data.move_to = site;
            ctx.unit.build_time = production::turns_to_build(ctx.world, ctx.unit.team, head)
                .clamp(0, i32::from(u8::MAX)) as u8;
            ctx.unit.state = UnitOrderState::BuildInProgress;

            // `DeployConstructionSiteUtilities` + `PrepareConstructionSite`.
            let _ = production::deploy_construction_site(ctx.world, ctx.id, head, site);

            if ctx.unit.unit_type == UnitType::Constructor {
                // `StartBuilding`: the 2×2 constructor first centers on the tape.
                ctx.set_new_order(
                    UnitOrder::AwaitTapePositioning,
                    UnitOrderState::TapePositioningInit,
                );
            }
        } else {
            // `UnitInfo::Build` with a path: `IssueBuildOrder` failed (no passable
            // anchor around the builder) → `SetParent(nullptr)` +
            // `ClearBuildListAndPath`.
            ctx.unit.parent_unit = None;
            clear_build_list_and_path(&mut ctx.unit);
        }
    }

    if ctx.unit.has_move_order() {
        // `FollowUnit()` — group order (P5 access).
    }

    // The C++ repeat-transition loop (`while (IN_TRANSITION &&
    // !visible)`) is not executed in network mode: one pixel step per order pass
    // (`GameState::movement_pixels`), and the cell completes on its center.
}
