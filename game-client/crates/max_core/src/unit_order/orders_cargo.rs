//! Cargo order processors: unload, loading and landing.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitsManager_ProcessOrderUnload` (`units_manager.cpp:2994`).
pub(crate) fn process_order_unload(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Unloading");

    match ctx.unit.state {
        UnitOrderState::Init => {
            ctx.unit.moved = 0;
            ctx.unit.state = UnitOrderState::UnloadingInProgress;

            if access::is_unload_site_taken(ctx.world, &ctx.unit)
                || access::paths_is_occupied(
                    ctx.world,
                    ctx.unit.grid,
                    i32::from(ctx.unit.angle),
                    ctx.unit.team,
                )
            {
                ctx.unit.orders = UnitOrder::Await;
                ctx.unit.state = UnitOrderState::ExecutingOrder;
            } else {
                progress_unloading(ctx);
            }
        }
        UnitOrderState::UnloadingInProgress => progress_unloading(ctx),
        UnitOrderState::FinishUnloading => process_unloading(ctx),
        _ => {}
    }
}

/// `UnitsManager_ProgressUnloading` (`units_manager.cpp:4035`).
pub(crate) fn progress_unloading(ctx: &mut OrderContext<'_>) {
    let landed = ctx.land();
    if !landed {
        return;
    }

    let Some(parent_id) = ctx.unit.parent_unit else {
        return;
    };
    let Some(mut client) = ctx.other(parent_id) else {
        return;
    };

    // `UnitsManager_ProgressUnloading` (`units_manager.cpp:4035-4069`):
    //   Access_TriggerEnemyMine(client->team, unit->grid_x, unit->grid_y);
    //   UnitsManager_UpdateMapHash(client, unit->grid_x, unit->grid_y);
    //   client->RestoreOrders(); client->SetSpriteFrameForTerrain(unit->grid);
    //   Access_UpdateMapStatus(client, true); UnitsManager_ScaleUnit(EXPAND);
    // The unloaded unit was removed from `Hash_MapHash` when it was stored, so
    // the cell of the **transport** (not the stale loading cell) must be added
    // again: otherwise the released unit is invisible and does not block paths.
    let landing_grid = ctx.unit.grid;
    let landing_team = client.team;
    access::trigger_enemy_mine(ctx.world, landing_team, landing_grid);

    ctx.world
        .map_hash_remove(parent_id, client.grid, client.flags);

    // `UnitsManager_UpdateMapHash(client, unit->grid)` moves the entry. When the
    // unload cell equals the stale loading cell (`write_unit` then skips the
    // hash), the unit still has to be added again — it was removed from the hash
    // when it was stored; adding it twice when the cell did change would
    // duplicate the id, because `MapHash::Add` does not deduplicate.
    let cell_changed = client.grid != landing_grid;

    client.grid = landing_grid;
    client.target_grid = landing_grid;
    update_grid_position(&mut client);

    if !cell_changed {
        ctx.world
            .map_hash_add(parent_id, landing_grid, client.flags);
    }

    restore_orders(&mut client);
    set_sprite_frame_for_terrain(ctx.world, &mut client, landing_grid);

    ctx.world.write_unit(parent_id, client);
    ctx.world.update_map_status(parent_id, true);

    ctx.scale_other(parent_id, UnitOrderState::Expand);

    ctx.unit.storage = ctx.unit.storage.saturating_sub(1);
    ctx.unit.moved = 0;
    ctx.unit.state = UnitOrderState::FinishUnloading;
}

/// `UnitInfo::ProcessUnloading` (`unitinfo.cpp:5184`).
pub(crate) fn process_unloading(ctx: &mut OrderContext<'_>) {
    if ctx.take() {
        ctx.unit.orders = UnitOrder::Await;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
        ctx.unit.parent_unit = None;
    }
}

/// `UnitsManager_ProcessOrderClear` (`units_manager.cpp:3021`) —
/// `UnitsManager_StartClearing` (`:4094-4129`).
pub(crate) fn process_order_clear(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::Init {
        ai_task_flag(ctx.world, "Clear start");

        let Some(parent) = ctx.parent() else {
            // C++ dereferences the parent (`UnitsManager_StartClearing`), so a clear
            // without a rubble target cannot happen there. The port keeps the unit
            // alive: no fence, no site, the order simply completes.
            ctx.unit.state = UnitOrderState::InProgress;
            return;
        };

        let Some((_tape, tape_type)) =
            deploy_clearing_site(ctx.world, ctx.id, parent.unit_type, parent.grid)
        else {
            ctx.unit.state = UnitOrderState::InProgress;
            return;
        };

        // `unit->ClearUnitList()` — the clearer drops its group order.
        crate::access::clear_unit_group(ctx.world, ctx.id);

        ctx.unit.state = UnitOrderState::InProgress;

        // `if (tape_type == LRGTAPE) SetNewOrderInt(AWAIT_TAPE_POSITIONING,
        // TAPE_POSITIONING_INIT)` (`units_manager.cpp:4120-4122`): the same
        // constructor-style drive onto the rubble centre. The prior order
        // (`CLEAR`/`IN_PROGRESS`) is restored by `PositionInTape`.
        if tape_type == UnitType::LargeTape {
            ctx.set_new_order(
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningInit,
            );
        }

        // `DrawSpriteFrame(image_index + 8)` (`units_manager.cpp:4124`) — the
        // bulldozer's working pose; `SpawnNewUnit` returns it with `- 8`
        // (`unitinfo.cpp:3469`).
        ctx.unit.image_index = ctx.unit.image_index.saturating_add(8);
    }
}

/// `UnitsManager_ProcessOrderSentry` (`units_manager.cpp:3029`).
pub(crate) fn process_order_sentry(ctx: &mut OrderContext<'_>) {
    if ctx.unit.flags & ANIMATED != 0 && ctx.world.settings_effects {
        if ctx.unit.image_index < ctx.unit.image_index_max {
            ctx.unit.image_index = ctx.unit.image_index.wrapping_add(1);
        } else {
            ctx.unit.image_index = ctx.unit.image_base;
        }
    } else {
        animate(&ctx.unit);
    }
}

/// `UnitsManager_ProcessOrderLand` (`units_manager.cpp:3043`).
pub(crate) fn process_order_land(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Landing");

    // An occupied aircraft does not descend into the hangar; the landing site keeps it
    // on the map.
    if ctx.unit.parent_unit.is_some() && access::is_engaged(ctx.world, &ctx.unit) {
        return;
    }

    match ctx.unit.state {
        UnitOrderState::Init => {
            ctx.unit.moved = 0;
            ctx.unit.state = UnitOrderState::FinishLanding;
            process_landing(ctx);
        }
        UnitOrderState::FinishLanding => process_landing(ctx),
        _ => {}
    }
}

/// `UnitInfo::ProcessLanding` (`unitinfo.cpp:5139`).
pub(crate) fn process_landing(ctx: &mut OrderContext<'_>) {
    if ctx.land() {
        if ctx.unit.parent_unit.is_some() {
            ctx.unit.orders = UnitOrder::Idle;
            ctx.unit.state = UnitOrderState::Store;
            ctx.scale(UnitOrderState::Shrink);
        } else {
            let id = ctx.id;
            // `UnitsManager_RemoveUnitFromUnitLists(this)` + `AddToDrawList()`.
            remove_from_list(ctx.world, id, ctx.unit.unit_list);
            ctx.world.add_to_draw_list(id);

            ctx.unit.orders = UnitOrder::Await;
            ctx.unit.state = UnitOrderState::ExecutingOrder;
        }
    }
}

/// `UnitsManager_ProcessOrderTakeOff` (`units_manager.cpp:3065`).
pub(crate) fn process_order_take_off(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Taking off");

    match ctx.unit.state {
        UnitOrderState::Init => {
            ctx.unit.moved = 0;
            ctx.unit.state = UnitOrderState::FinishTakeOff;

            if ctx.take() {
                let id = ctx.id;
                remove_from_list(ctx.world, id, ctx.unit.unit_list);
                ctx.world.add_to_draw_list(id);
                ctx.restore_orders();
            }
        }
        UnitOrderState::FinishTakeOff => {
            let taken_off = ctx.take();
            if taken_off {
                let id = ctx.id;
                remove_from_list(ctx.world, id, ctx.unit.unit_list);
                ctx.world.add_to_draw_list(id);
                ctx.restore_orders();
            }
        }
        _ => {}
    }
}

/// `UnitsManager_ProcessOrderLoad` (`units_manager.cpp:3092`).
pub(crate) fn process_order_load(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Loading");

    match ctx.unit.state {
        UnitOrderState::Init => {
            // An occupied passenger is not picked up until the attack/stealth action ends.
            let parent_engaged = ctx
                .parent()
                .map(|parent| access::is_engaged(ctx.world, &parent))
                .unwrap_or(false);

            if !parent_engaged {
                ctx.unit.moved = 0;
                ctx.unit.state = UnitOrderState::LoadingInProgress;

                if let Some(parent) = ctx.unit.parent_unit {
                    ctx.scale_other(parent, UnitOrderState::Shrink);
                }

                progress_loading(ctx);
            }
        }
        UnitOrderState::LoadingInProgress => progress_loading(ctx),
        UnitOrderState::FinishLoading => process_loading(ctx),
        _ => {}
    }
}

/// `UnitsManager_ProgressLoading` (`units_manager.cpp:4131`).
pub(crate) fn progress_loading(ctx: &mut OrderContext<'_>) {
    let parent_engaged = ctx
        .parent()
        .map(|parent| access::is_engaged(ctx.world, &parent))
        .unwrap_or(false);
    if parent_engaged {
        return;
    }

    if !ctx.land() {
        return;
    }

    if let Some(parent_id) = ctx.unit.parent_unit {
        if let Some(mut parent) = ctx.other(parent_id) {
            if parent.hits > 0
                && parent.orders != UnitOrder::Fire
                && parent.orders != UnitOrder::Explode
                && parent.state != UnitOrderState::Destroy
            {
                parent.path = None;
                parent.parent_unit = Some(ctx.id);

                if parent.orders != UnitOrder::Disable {
                    parent.orders = UnitOrder::Await;
                    parent.state = UnitOrderState::ExecutingOrder;
                }

                // `Hash_MapHash.Remove(parent)` + `Access_UpdateMapStatus(parent, false)`
                // (`units_manager.cpp:4148-4156`): the stored unit leaves the map,
                // otherwise it kept blocking/drawing on the loading cell.
                ctx.world
                    .map_hash_remove(parent_id, parent.grid, parent.flags);
                ctx.world.write_unit(parent_id, parent);
                ctx.world.update_map_status(parent_id, false);

                // `UnitsManager_SetNewOrderInt(&*parent, ORDER_IDLE,
                // ORDER_STATE_PREPARE_STORE)`.
                ctx.world
                    .set_order(parent_id, UnitOrder::Idle, UnitOrderState::PrepareStore);

                ctx.unit.storage = ctx.unit.storage.wrapping_add(1);
            }
        }
    }

    ctx.unit.moved = 0;
    ctx.unit.state = UnitOrderState::FinishLoading;
}

/// `UnitInfo::ProcessLoading` (`unitinfo.cpp:5161`).
pub(crate) fn process_loading(ctx: &mut OrderContext<'_>) {
    if ctx.take() {
        ctx.unit.orders = UnitOrder::Await;
        ctx.unit.state = UnitOrderState::ExecutingOrder;
        ctx.unit.parent_unit = None;
    }
}
