//! Build and activate order processors.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2834`).
pub(crate) fn process_order_build(ctx: &mut OrderContext<'_>) {
    match ctx.unit.state {
        UnitOrderState::Init => {
            ai_task_flag(ctx.world, "Build start");
            start_building(ctx.world, &mut ctx.unit);
        }
        UnitOrderState::InProgress => {
            let moved = execute_move(ctx);
            if moved {
                ai_task_flag(ctx.world, "Moving");
                unit_move(ctx);
            }
        }
        UnitOrderState::InTransition => {
            ai_task_flag(ctx.world, "Moving");
            unit_move(ctx);
        }
        UnitOrderState::BuildInProgress
            if ctx.world.settings_effects && ctx.unit.unit_type == UnitType::Constructor =>
        {
            // The construction animation advances `moved` (as in C++).
            ctx.unit.moved = ctx.unit.moved.wrapping_add(1);
        }
        UnitOrderState::BuildCancel | UnitOrderState::BuildAbort => {
            ai_task_flag(ctx.world, "Build cancel");
            // C++ `CancelBuilding` (`unitinfo.cpp:4284-4285`), CONSTRCT branch:
            // `move_to_grid` is the builder's own cell — the target of the tape
            // drive-back. Only the constructor branch writes it; an engineer keeps
            // its previous `move_to`.
            let constructor_cancel =
                ctx.unit.unit_type == UnitType::Constructor && ctx.unit.is_mobile();

            // The site is the construction tape, not the movement goal: resolve it
            // before `CancelBuilding` clears the queue. A builder that stands off
            // the tape still finds its own tape through the parent link.
            let tape_site = ctx
                .unit
                .build_list
                .first()
                .copied()
                .and_then(|unit_type| {
                    production::construction_tape_for_builder(
                        ctx.world,
                        ctx.unit.team,
                        ctx.unit.id,
                        ctx.unit.grid,
                        unit_type,
                    )
                })
                .and_then(|tape| ctx.world.unit(tape))
                .map(|tape| tape.grid);

            if constructor_cancel {
                ctx.data.move_to = ctx.unit.grid;
            }

            cancel_building(&mut ctx.unit);
            // `Access_DestroyUtilities(grid, true, false, false, false)`
            // (`unitinfo.cpp:4269`): only the site utilities and the slab.
            // The constructor's site is removed when its tape drive-back ends
            // (`PositionInTape` LEAVE, `unit_order::tape`): the tape unit anchors the
            // DEINIT/LEAVE sprite shift (`buildsite::tape_center_offset`).
            if !constructor_cancel {
                let site = tape_site.unwrap_or(ctx.unit.grid);
                access::destroy_utilities(ctx.world, site, true, false, false, false);
            }
        }
        UnitOrderState::SelectSite => {
            animate(&ctx.unit);
        }
        UnitOrderState::BuildClearing => {
            ai_task_flag(ctx.world, "Build clearing");
            // TODO(P3/P5): UnitsManager_BuildClearing — destruction
            // of the construction, rubble, utilities, unit return.
        }
        UnitOrderState::UnitReady => {
            // C++ `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2891`):
            // `if (unit->path) UnitsManager_BuildNext(unit); else unit->Animate();`
            // — a builder that completed a building with a **Path** queue starts the
            // next site of the route; without a path it just stands and animates.
            // The exit order is given by the **player** clicking a cell
            // (`game_manager.cpp:6879-6890`: `ORDER_STATE_UNIT_READY` →
            // `ORDER_ACTIVATE`/`IN_TRANSITION`), by the AI — the task
            // `TaskActivate` (`crate::unit_order::issue_builder_exit`).
            if ctx.unit.path.is_some() {
                // `UnitsManager_BuildNext`: continue while material is left and the
                // route end is not reached; otherwise `ClearBuildListAndPath`
                // (handled inside `production::build_next`).
                ctx.sync_to_world();
                let _ = production::build_next(ctx.world, ctx.id);
                ctx.sync_from_world();
            } else {
                animate(&ctx.unit);
            }
        }
        _ => {}
    }
}

/// `UnitsManager_ProcessOrderActivate` (`units_manager.cpp:2908`).
pub(crate) fn process_order_activate(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Activation");

    match ctx.unit.state {
        UnitOrderState::ExecutingOrder => {
            // A **mobile builder is never a container**. The completed building on
            // its site and the builder are mutual parents while the builder waits
            // for the exit (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3536-3586`).
            // Treating the builder as a container would make `ActivateUnit` cast
            // its parent building as the released "client" and **move the
            // building** to the clicked cell (owner defect: `вывод` shifted the
            // building, not the builder). The builder's own exit is
            // `Activate`/`InTransition` (`hud::build_builder_exit_order`); if a
            // launch/activate order still arrives in `ExecutingOrder`, route an
            // awaiting builder to that exit and restore any other builder order.
            if production::is_mobile_builder(ctx.unit.unit_type) {
                let awaiting_exit = ctx
                    .unit
                    .parent_unit
                    .and_then(|parent| ctx.other(parent))
                    .is_some_and(|parent| production::is_awaiting_builder_exit(&parent));

                if awaiting_exit {
                    ctx.unit.state = UnitOrderState::InTransition;
                } else {
                    ctx.restore_orders();
                }
            } else {
                // `UnitsManager_ActivateUnit(unit)` (`units_manager.cpp:3826`):
                // `unit` — the container (factory/transport), `unit->GetParent()` —
                // the ready unit the player brings out by clicking (packet 08/P3) or the AI
                // (`issue_factory_exit`).
                activate_unit(ctx);
            }
        }
        UnitOrderState::InTransition => {
            if ctx.unit.unit_type == UnitType::Constructor {
                ctx.unit.state = UnitOrderState::BuildInProgress;
                ctx.set_new_order(
                    UnitOrder::AwaitTapePositioning,
                    UnitOrderState::TapePositioningDeinit,
                );
            } else {
                activate_engineer(ctx);
            }
        }
        UnitOrderState::BuildInProgress => {
            activate_engineer(ctx);
        }
        _ => {}
    }
}

/// `UnitsManager_ActivateUnit` (`units_manager.cpp:3826-3913`) — bringing a ready
/// unit out of the container.
///
/// Called for the **container**: at a factory `parent_unit` is the ready unit
/// (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3513`:
/// `SetParent(factory_unit.Get())`), at a transport — the passenger. C++
/// (`units_manager.cpp:3827-3936`):
///
/// ```text
/// client = unit->GetParent();                      // the ready unit
/// if ((client->MOBILE_AIR_UNIT && client->speed > 0) ||
///     (!Paths_IsOccupied(move_to) && !client->MOBILE_AIR_UNIT &&
///      Access_IsAccessible(client->type, move_to, SameClassBlocks))) {
///     --unit->storage; unit->SetParent(nullptr);
///     if (unit->GetBuildList().GetCount() > 0) { ORDER_BUILD/EXECUTING_ORDER;
///         build_time = turns; StartBuilding(); }       // the next order
///     else { ORDER_AWAIT/EXECUTING_ORDER; }
///     if (client->MOBILE_AIR_UNIT) {
///         client->SetParent(nullptr); client->move_to = unit->move_to;
///         client->SetOrder(ORDER_MOVE); SetOrderState(INIT);
///         ScaleUnit(client, EXPAND);                   // takeoff from the factory
///     } else {
///         Access_TriggerEnemyMine(move_to);
///         UnitsManager_UpdateMapHash(client, move_to); // the unit on the click cell
///         client->SetOrder(ORDER_AWAIT); SetOrderState(EXECUTING_ORDER);
///         client->InitStealthStatus(); ScaleUnit(client, EXPAND);
///     }
/// } else { unit->RestoreOrders(); }
/// ```
///
/// An air unit exits **by itself** (`ORDER_MOVE`/`INIT` → `ExecuteMove` →
/// `ORDER_TAKE_OFF`), a ground/naval one is moved to the click cell. If the
/// cell is occupied/impassable — the order returns to the deferred one (the factory stays
/// in `ORDER_BUILD`/`UNIT_READY`), exactly as in C++.
pub(crate) fn activate_unit(ctx: &mut OrderContext<'_>) {
    // A mobile builder is never a container: the parent link on a builder points
    // at a construction site (or a transfer target), not at a stored ready unit.
    // Releasing that parent would move the **building** instead of the builder.
    if production::is_mobile_builder(ctx.unit.unit_type) {
        ctx.restore_orders();
        return;
    }

    let Some(client_id) = ctx.unit.parent_unit else {
        ctx.restore_orders();
        return;
    };
    let Some(client) = ctx.other(client_id) else {
        ctx.restore_orders();
        return;
    };

    let move_to = ctx.data.move_to;
    let is_air = client.is_air();
    let destination_ok = if is_air {
        // An air unit does not need a site — only fuel/engine:
        // `(client->flags & MOBILE_AIR_UNIT) && client->speed > 0`.
        client.speed > 0
    } else {
        !access::paths_is_occupied(ctx.world, move_to, 0, ctx.unit.team)
            && access::is_accessible(
                ctx.world,
                client.unit_type,
                ctx.unit.team,
                move_to,
                access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) > 0
    };

    if !destination_ok {
        ctx.restore_orders();
        return;
    }

    // `--unit->storage; unit->SetParent(nullptr);` — the container released the unit.
    ctx.unit.storage = ctx.unit.storage.saturating_sub(1);
    ctx.unit.parent_unit = None;

    if let Some(&next) = ctx.unit.build_list.first() {
        // `SetOrder(ORDER_BUILD); SetOrderState(EXECUTING_ORDER);
        //  build_time = BuildMenu_GetTurnsToBuild(...); StartBuilding();`
        let turns = production::turns_to_build(ctx.world, ctx.unit.team, next).max(1);
        ctx.unit.build_time = turns.min(i32::from(u8::MAX)) as u8;
        ctx.unit.build_paused = false;
        ctx.unit.orders = UnitOrder::Build;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
        start_building(ctx.world, &mut ctx.unit);
    } else {
        ctx.unit.orders = UnitOrder::Await;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
    }

    if is_air {
        // `client->SetParent(nullptr); client->move_to = unit->move_to;
        //  SetOrder(ORDER_MOVE); SetOrderState(ORDER_STATE_INIT);
        //  Access_UpdateMapStatus(client, true); ScaleUnit(EXPAND);`
        let mut client = client;
        client.parent_unit = None;
        client.target_grid = move_to;
        client.orders = UnitOrder::Move;
        client.state = UnitOrderState::Init;
        ctx.world.write_unit(client_id, client);
        ctx.world.update_map_status(client_id, true);

        let mut data = ctx.world.order_data(client_id);
        data.move_to = move_to;
        ctx.world.set_order_data(client_id, data);

        // `UnitsManager_ScaleUnit(client, ORDER_STATE_EXPAND)`: the aircraft
        // "grows" out of the factory (`scaler_adjust` 4 → 0), then
        // `RestoreOrders` returns `ORDER_MOVE`/`INIT` → takeoff.
        ctx.world.scale_unit(client_id, UnitOrderState::Expand);
    } else {
        // `UnitsManager_UpdateMapHash(client, move_to)` +
        // `UnitInfo::UpdateGridPosition` (`unitinfo.cpp:4995-5011`): the cell and
        // the pixel center of the cell.
        let mut client = client;
        client.grid = move_to;
        client.target_grid = move_to;
        client.x = (i32::from(move_to.x) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        client.y = (i32::from(move_to.y) * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        client.parent_unit = None;
        client.orders = UnitOrder::Await;
        client.state = UnitOrderState::ExecutingOrder;

        // `SetSpriteFrameForTerrain` + `InitStealthStatus`
        // (`units_manager.cpp:3884-3900`): the released amphibious unit takes the
        // pose of the cell and its stealth visibility is initialized for the new
        // position. A naval unit released onto a bridge raises it so that it can
        // pass underneath.
        set_sprite_frame_for_terrain(ctx.world, &mut client, move_to);
        combat::init_stealth_status(&mut client, ctx.world.ai.all_visible);

        let client_flags = client.flags;

        ctx.world.write_unit(client_id, client);

        if client_flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) == MOBILE_SEA_UNIT {
            if let Some(bridge_id) = access::get_bridge(ctx.world, move_to) {
                if let Some(mut bridge) = ctx.world.unit(bridge_id).cloned() {
                    set_new_order_int(&mut bridge, UnitOrder::Move, UnitOrderState::Elevate);
                    ctx.world.write_unit(bridge_id, bridge);
                }
            }
        }

        let mut data = ctx.world.order_data(client_id);
        data.move_to = move_to;
        ctx.world.set_order_data(client_id, data);

        ctx.world.update_map_status(client_id, true);
        ctx.world.scale_unit(client_id, UnitOrderState::Expand);
    }
}

/// `UnitsManager_ActivateEngineer` (`units_manager.cpp:3407`).
pub(crate) fn activate_engineer(ctx: &mut OrderContext<'_>) {
    // `Access_DestroyUtilities(grid, false, false, false, false)` — only
    // the construction site tapes/cones are removed.
    access::destroy_utilities(ctx.world, ctx.unit.grid, false, false, false, false);
    ctx.unit.prior_orders = UnitOrder::Await;
    ctx.unit.prior_state = UnitOrderState::ExecutingOrder;
    ctx.unit.orders = UnitOrder::Move;
    ctx.unit.state = UnitOrderState::Init;

    if let Some(parent) = ctx.unit.parent_unit {
        // `unit->GetParent()->SetParent(unit); unit->SetParent(nullptr);`
        if let Some(mut parent_unit) = ctx.other(parent) {
            parent_unit.parent_unit = Some(ctx.id);
            ctx.world.write_unit(parent, parent_unit);
        }
        ctx.unit.parent_unit = None;
    }
}

/// `TaskActivate::Activate` — the first passable cell around the container.
///
/// C++ (`taskactivate.cpp:106-167`): start at
/// `(container.grid_x - 1, container.grid_y + unit_size)`, where `unit_size` is
/// the **container** size (2 for a building, 1 for a transport), then four
/// directions (`N, E, S, W` — `direction += 2`) for `unit_size + 1` steps
/// cumulatively; the first cell passable for the **exiting** type
/// (`Access_IsAccessible(client->type, …, SameClassBlocks)`) becomes the target.
pub(crate) fn activation_exit_cell(
    state: &GameState,
    client: &UnitInfo,
    container: &UnitInfo,
) -> Option<Point> {
    // **Container** size: 2 for a 2×2 structure, 1 for 1×1 (including a turret —
    // `Footprint::Single`, although semantically it is a building).
    let unit_size: i16 = if container.is_quad() { 2 } else { 1 };

    let mut position = Point::new(
        container.grid.x.wrapping_sub(1),
        container.grid.y.wrapping_add(unit_size),
    );

    for direction in (0..8).step_by(2) {
        for _ in 0..=unit_size {
            let step = DIRECTION_OFFSETS[direction as usize];
            position = Point::new(
                position.x.wrapping_add(step.x),
                position.y.wrapping_add(step.y),
            );

            if position == client.grid {
                continue;
            }

            if access::is_accessible(
                state,
                client.unit_type,
                client.team,
                position,
                access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) > 0
            {
                return Some(position);
            }
        }
    }

    None
}

/// A builder leaves a completed site — `TaskActivate::Activate`
/// (`taskactivate.cpp:104-167`), the **AI** path.
///
/// In C++ for the player the exit order is born in the click handler
/// (`game_manager.cpp:6879-6890`): `move_to_grid` = the cell under the cursor and
/// `UnitsManager_SetNewOrder(selected, ORDER_ACTIVATE, ORDER_STATE_IN_TRANSITION)`;
/// the port sends the same by packet 08/P3 (`hud::build_builder_exit_order`).
/// The AI has no click: `TaskCreateBuilding::Activate` attaches `TaskActivate`, which
/// searches the first passable cell around the building (`builder_exit_cell`) and issues
/// the same order. `true` — the order was set.
pub(crate) fn issue_builder_exit(state: &mut GameState, builder_id: UnitId) -> bool {
    let Some(builder) = state.unit(builder_id).cloned() else {
        return false;
    };
    let Some(building_id) = production::builder_awaiting_exit(state, builder_id) else {
        return false;
    };
    let Some(building) = state.unit(building_id).cloned() else {
        return false;
    };
    let Some(exit) = production::builder_exit_cell(state, &builder, &building) else {
        return false;
    };

    let mut data = state.order_data(builder_id);
    data.move_to = exit;
    data.fire_on = Point::ZERO;
    state.set_order_data(builder_id, data);

    // `unit_to_activate->move_to_grid_x/y = position;`
    if let Some(mut unit) = state.unit(builder_id).cloned() {
        unit.target_grid = exit;
        state.write_unit(builder_id, unit);
    }

    // `UnitsManager_SetNewOrder(unit_to_activate.Get(), ORDER_ACTIVATE,
    //  ORDER_STATE_IN_TRANSITION);` — `prior` = `ORDER_BUILD`/`UNIT_READY`.
    state.set_order(
        builder_id,
        UnitOrder::Activate,
        UnitOrderState::InTransition,
    );

    true
}

/// A factory brings out a ready unit — `TaskCreateUnit::BeginTurn`
/// (`taskcreateunit.cpp:147-155`) via `TaskActivate::Activate`
/// (`taskactivate.cpp:135-144`), the **AI** path.
///
/// For the player the same order is born by clicking a cell at the factory
/// (`game_manager.cpp:6918-6926`, `CURSOR_ACTIVATE` branch) — the port sends it
/// by packet 08/P3 (`hud::build_activate_order`). The AI has no click: the task searches
/// the first passable cell around the factory ([`activation_exit_cell`]) and sets
/// **the factory** to `ORDER_ACTIVATE`/`ORDER_STATE_EXECUTING_ORDER` (at the factory
/// `parent_unit` is the ready unit, `UnitInfo::SpawnNewUnit`,
/// `unitinfo.cpp:3513`), after which `UnitsManager_ActivateUnit` brings the unit out.
///
/// `true` — the order was set.
pub(crate) fn issue_factory_exit(state: &mut GameState, factory_id: UnitId) -> bool {
    let Some(factory) = state.unit(factory_id).cloned() else {
        return false;
    };

    // `TaskActivate::Activate`: the order only for a factory in
    // `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` (`taskactivate.cpp:70`);
    // the ready unit is in `ORDER_IDLE` (`unitinfo.cpp:3499`).
    if factory.orders != UnitOrder::Build || factory.state != UnitOrderState::UnitReady {
        return false;
    }

    let Some(client_id) = factory.parent_unit else {
        return false;
    };
    let Some(client) = state.unit(client_id).cloned() else {
        return false;
    };

    if client.orders != UnitOrder::Idle {
        return false;
    }

    let Some(exit) = activation_exit_cell(state, &client, &factory) else {
        return false;
    };

    let mut data = state.order_data(factory_id);
    data.move_to = exit;
    state.set_order_data(factory_id, data);

    if let Some(mut unit) = state.unit(factory_id).cloned() {
        unit.target_grid = exit;
        state.write_unit(factory_id, unit);
    }

    // `unit_parent->SetParent(unit_to_activate)` — at the factory the parent is already the ready
    // unit (`SpawnNewUnit`), the link does not change.
    state.set_order(
        factory_id,
        UnitOrder::Activate,
        UnitOrderState::ExecutingOrder,
    );

    true
}

/// The stored unit the next `activate` brings out - the first slot of the hold.
///
/// C++ `RepairShopMenu` builds its slots by walking the mobile lists from
/// `Begin()` (`RepairShopMenu::Init`, `repairshopmenu.cpp:527-538`, filtered by
/// `Access_IsHeldByUnit`) and its `Activate` button releases exactly that slot
/// (`RepairShopSlot_OnClick_Activate`, `:737-745`). The mobile land/sea list is
/// `PushFront`-ed (`UnitInfo::AddToDrawList`), so its head - the first slot - is
/// the most recently deployed held unit; `GameState::unit_ids_in_order` walks the
/// same list in the same order. The port has no slot screen and takes that slot.
pub(crate) fn stored_passenger(state: &GameState, container: UnitId) -> Option<UnitId> {
    state.unit_ids_in_order().into_iter().find(|id| {
        state.unit(*id).is_some_and(|unit| {
            unit.orders == UnitOrder::Idle && unit.parent_unit == Some(container)
        })
    })
}

/// `RepairShopMenu::Activate` (`repairshopmenu.cpp:676-690`), the non-air
/// branch: `Access_FindReachableSpot(passenger type, passenger,
/// grid = container cell, range = 1, exclusion = container is a building,
/// mode 0)` - is there at least one cell next to the container where the
/// passenger fits?
///
/// The oracle uses the found cell only as a go/no-go for the message
/// `_(755b)`/`_(a1f0)`; the cell itself is not recorded. The player points at a
/// cell afterwards, and `UnitsManager_ActivateUnit` (`units_manager.cpp:3832-3836`)
/// validates it again (`Paths_IsOccupied` + `Access_IsAccessible`).
pub(crate) fn transport_drop_possible(
    state: &GameState,
    container: &UnitInfo,
    passenger: &UnitInfo,
) -> bool {
    let mut position = container.grid;
    let exclusion_zone = if container.is_building() { 1 } else { 0 };

    deploy::find_reachable_spot(
        state,
        passenger.unit_type,
        passenger.team,
        &mut position,
        1,
        exclusion_zone,
    )
}

/// `UnitsManager_BuildingReady` (`units_manager.cpp:4183`) —
/// `UnitsManager_ProcessOrderIdle` for a completed building.
///
/// The building stands on the site in `ORDER_IDLE`/`BUILDING_READY` (and is not drawn)
/// until its builder parent leaves the building footprint. Then
/// the tape and cones are removed (the slab remains with `remove_slabs = false` as the
/// foundation), orders are restored, `scaler_adjust = 4`, and the building
/// unfolds via `ScaleUnit(EXPAND)` — exactly the C++ order.
pub(crate) fn building_ready(ctx: &mut OrderContext<'_>) {
    // The building is already unfolding: a second `BuildingReady` pass (the completed
    // building is re-entered through `ORDER_IDLE` while the animation runs) must not
    // restart the growth, otherwise `ScaleUnit(EXPAND)` overwrites the prior order
    // with `AWAIT_SCALING` itself and the animation can never be restored.
    if ctx.unit.orders == UnitOrder::AwaitScaling {
        return;
    }

    let parent = ctx.unit.parent_unit.and_then(|id| ctx.other(id));
    let is_found;

    match parent {
        Some(parent) if parent.orders != UnitOrder::Idle => {
            if parent.hits > 0 {
                if parent.orders == UnitOrder::Move
                    && parent.state != UnitOrderState::ExecutingOrder
                {
                    // The builder is still moving — the building waits.
                    is_found = false;
                } else {
                    is_found = !production::unit_bounds_contains(&ctx.unit, parent.grid);

                    // The builder returned into the 2×2 footprint (the path did not take it
                    // off the site): C++ `ReturnToConstructionSite` returns it
                    // to the center so that it leaves again.
                    if !is_found
                        && ctx.unit.is_quad()
                        && parent.orders == UnitOrder::Await
                        && parent.state == UnitOrderState::ExecutingOrder
                    {
                        return_to_construction_site(ctx, parent);
                        return;
                    }
                }
            } else {
                is_found = !production::unit_bounds_contains(&ctx.unit, parent.grid);

                if !is_found {
                    // The builder died on the site: the utilities and the building are removed
                    // (`Access_DestroyUtilities(grid, true, ...)`, then
                    // `UnitsManager_DestroyUnit`).
                    access::destroy_utilities(ctx.world, ctx.unit.grid, true, false, false, false);
                    ctx.world.destroy_unit(ctx.id);
                    return;
                }
            }
        }
        _ => {
            is_found = true;
        }
    }

    if !is_found {
        return;
    }

    if ctx.unit.unit_type != UnitType::Connector {
        let remove_road = ctx.unit.unit_type != UnitType::Road;

        access::destroy_utilities(ctx.world, ctx.unit.grid, false, false, true, remove_road);

        if ctx.unit.is_quad() {
            let other_cells = [
                Point::new(ctx.unit.grid.x.wrapping_add(1), ctx.unit.grid.y),
                Point::new(ctx.unit.grid.x, ctx.unit.grid.y.wrapping_add(1)),
                Point::new(
                    ctx.unit.grid.x.wrapping_add(1),
                    ctx.unit.grid.y.wrapping_add(1),
                ),
            ];

            for cell in other_cells {
                access::destroy_utilities(ctx.world, cell, false, false, true, remove_road);
            }
        }
    }

    ctx.restore_orders();

    // A completed building whose prior order is `IDLE`/`BUILDING_READY` (the
    // degenerate double `SpawnNewUnit`) has no order to return to: restoring it
    // re-enters `BuildingReady` right after the growth animation and the building
    // grows forever. Give such a building the waiting order instead — the mine/plant
    // is then switched on by its owner, exactly like a building without a prior.
    if ctx.unit.orders == UnitOrder::Idle {
        ctx.unit.orders = UnitOrder::Await;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
        ctx.unit.prior_orders = UnitOrder::Await;
        ctx.unit.prior_state = UnitOrderState::ExecutingOrder;
    }

    ctx.unit.scaler_adjust = 4;
    ctx.unit.parent_unit = None;
    ctx.unit.target_grid = ctx.unit.grid;
    ctx.set_new_order(UnitOrder::AwaitScaling, UnitOrderState::Expand);

    // `Access_UpdateMapStatus(unit, true)` — coverage is recomputed by
    // `GameState::write_unit` on order/cell change; a separate call is not
    // required in the port.
}

/// `UnitInfo::ReturnToConstructionSite` (`unitinfo.cpp:4488`).
pub(crate) fn return_to_construction_site(ctx: &mut OrderContext<'_>, builder: UnitInfo) {
    // A builder without speed will not move: leave the building waiting
    // (otherwise the repeats "return to center → leave" spin without progress and do not
    // let the AI finish the turn).
    if builder.speed == 0 {
        return;
    }

    let building_grid = ctx.unit.grid;
    let mut builder_unit = builder;

    builder_unit.target_grid = Point::new(
        if builder_unit.grid.x == building_grid.x {
            building_grid.x.wrapping_add(1)
        } else {
            building_grid.x
        },
        if builder_unit.grid.y == building_grid.y {
            building_grid.y.wrapping_add(1)
        } else {
            building_grid.y
        },
    );

    builder_unit.parent_unit = Some(ctx.id);
    builder_unit.orders = UnitOrder::Build;
    builder_unit.state = UnitOrderState::UnitReady;
    ctx.world.write_unit(builder_unit.id, builder_unit.clone());

    let mut data = ctx.world.order_data(builder_unit.id);
    data.move_to = builder_unit.target_grid;
    ctx.world.set_order_data(builder_unit.id, data);

    // `UnitsManager_SetNewOrderInt(this, ORDER_AWAIT_TAPE_POSITIONING,
    // ORDER_STATE_TAPE_POSITIONING_DEINIT)`.
    ctx.world.set_order(
        builder_unit.id,
        UnitOrder::AwaitTapePositioning,
        UnitOrderState::TapePositioningDeinit,
    );
}
