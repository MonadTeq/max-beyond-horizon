//! `TaskGetMaterials`/`TaskGetResource` material hauling and the `TaskRepair`/`TaskReload`/`TaskUpgrade` shop delivery.
//! Split from `misc` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskGetMaterials / TaskGetResource
// ---------------------------------------------------------------------------

/// `TaskGetMaterials::EndTurn` + `TaskGetResource::ChooseSource`/`EndTurn`
/// (`taskgetmaterials.cpp:99`, `taskgetresource.cpp:24/103`).
///
/// The requestor is the unit that needs raw material (a mobile builder of a
/// `TaskCreateBuilding`); `source` is a stationary raw storage of the team
/// (`FindBuilding`) and `supplier` is the unit that carries the material — a
/// truck (`FindTruck`) or, when the team has none, the source building itself
/// (`ChooseSource`: `if (!supplier) supplier = unit`). An adjacent building
/// transfers straight into the requestor (`DoTransfer`), otherwise the
/// requestor walks to it (`TaskRendezvous`).
///
/// This is the branch the AI needs to keep a builder going once the team's raw
/// material sits in a dump instead of the builder's own cargo: without it a
/// builder with an empty `storage` waited forever in
/// `CREATE_BUILDING_STATE_GETTING_MATERIALS` while the base's complex was full.
pub(crate) fn get_materials_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::GetMaterials {
        resource,
        materials_needed,
    } = kind
    else {
        return;
    };

    let Some(requestor) = resource.requestor else {
        release_source(ctx, header, resource);
        ctx.remove_self(header.id);
        return;
    };

    let Some(requestor_info) = ctx.unit(requestor) else {
        release_source(ctx, header, resource);
        ctx.remove_self(header.id);
        return;
    };

    let team = requestor_info.team;
    let needed = i32::from(*materials_needed);

    // `TaskGetResource::EndTurn` (`taskgetresource.cpp:103`): the requestor
    // owns this task; a rendezvous or another higher task on top means wait.
    if ctx.tm.unit_task(requestor) != Some(header.id) {
        return;
    }

    // `TaskGetMaterials::EndTurn`: already on hand — the task is done
    // (`EventCargoTransfer` → `requestor->RemoveTask(this)`).
    if i32::from(requestor_info.storage) >= needed {
        release_source(ctx, header, resource);
        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
        return;
    }

    // `if (source && requestor->GetTask() == this && source->storage <= 0)
    // ReleaseSource();` (`taskgetmaterials.cpp:102`).
    if let Some(source) = resource.source {
        let empty = ctx
            .unit(source)
            .map(|info| info.storage <= 0)
            .unwrap_or(true);

        if empty {
            release_source(ctx, header, resource);
        }
    }

    // `ChooseSource` (`taskgetresource.cpp:24`): `FindBuilding` + `FindTruck`,
    // the building/truck distance rule, and `source = supplier` when a truck is
    // selected: a truck is the source of its own cargo, not a unit sent to a
    // warehouse to load.
    if resource.source.is_none() {
        let building = find_source_building(ctx, team, requestor);
        let truck = find_truck(ctx, team, requestor, header.base_priority, header.id);

        let supplier = match (building, truck) {
            (Some(building), Some(truck)) => {
                let building_distance = approximate_between(ctx, building, requestor);
                let truck_distance = approximate_between(ctx, truck, requestor);

                if truck_distance / 2 > building_distance {
                    Some(building)
                } else {
                    Some(truck)
                }
            }
            (Some(building), None) => Some(building),
            (None, Some(truck)) => Some(truck),
            (None, None) => None,
        };

        let Some(supplier) = supplier else {
            return;
        };

        resource.supplier = Some(supplier);
        resource.source = if Some(supplier) == building {
            building
        } else {
            Some(supplier)
        };

        // `source->AddTask(this)` (`taskgetresource.cpp:51`).
        if let Some(source) = resource.source {
            ctx.attach(header.id, source);
        }
    }

    let Some(source) = resource.source else {
        return;
    };

    let Some(supplier) = resource.supplier else {
        return;
    };

    let Some(supplier_info) = ctx.unit(supplier) else {
        release_source(ctx, header, resource);
        return;
    };

    if ctx.unit(source).is_none() {
        release_source(ctx, header, resource);
        return;
    }

    // `TaskGetResource::EndTurn` (`taskgetresource.cpp:117-131`): wait for the
    // supplier to be adjacent, then `DoTransfer`; otherwise bring the requestor
    // and the supplier together through `TaskRendezvous`.
    if crate::ai::task::task_is_adjacent(
        &supplier_info,
        requestor_info.grid.x,
        requestor_info.grid.y,
    ) {
        if ctx.world.is_active_turn(team) {
            do_transfer(ctx, source, requestor, needed);
        }

        return;
    }

    let priority = ctx.priority_of(header.id);
    let rendezvous = TaskKind::Rendezvous {
        unit1: Some(requestor),
        unit2: Some(supplier),
        mode: crate::ai::tasks::RendezvousMode::Failed,
    };
    ctx.append_task(team, Some(header.id), priority, rendezvous);
}

/// `TaskGetResource::ReleaseSource` (`taskgetresource.cpp:78`): forget the
/// source/supplier and drop this task from the source unit.
fn release_source(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    resource: &mut crate::ai::tasks::GetResourceState,
) {
    if let Some(source) = resource.source.take() {
        ctx.detach(header.id, source, false);
    }

    resource.supplier = None;
    resource.started = false;
}

/// `Access_GetApproximateDistance` between two units.
fn approximate_between(ctx: &TaskCtx<'_>, first: UnitId, second: UnitId) -> i32 {
    let Some(first) = ctx.unit(first) else {
        return 0;
    };
    let Some(second) = ctx.unit(second) else {
        return 0;
    };

    crate::access::approximate_distance(
        i32::from(first.grid.x) - i32::from(second.grid.x),
        i32::from(first.grid.y) - i32::from(second.grid.y),
    )
}

/// `TaskGetMaterials::DoTransfer` (`taskgetmaterials.cpp:158`): the source hands
/// the missing material to the requestor.
///
/// A stationary source pays from its **complex stock** (`GetComplex()->GetCargoInfo`),
/// a mobile one from its own `storage`; the amount is capped by the requestor's
/// free `ATTRIB_STORAGE`. The transfer itself is the regular `ORDER_TRANSFER`
/// order of the source with the requestor as its parent.
pub(crate) fn do_transfer(
    ctx: &mut TaskCtx<'_>,
    source: UnitId,
    requestor: UnitId,
    materials_needed: i32,
) {
    let Some(source_info) = ctx.unit(source) else {
        return;
    };

    let Some(requestor_info) = ctx.unit(requestor) else {
        return;
    };

    if source_info.orders == UnitOrder::Transfer {
        return;
    }

    let capacity = requestor_info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_STORAGE);
    let storage = i32::from(requestor_info.storage);

    // `source->GetComplex()->GetCargoInfo(materials, capacity)` — the **storage**
    // sum over the complex (`complex.cpp:136-147`), not the
    // `Access_UpdateResourcesTotal` cache `complex.raw`, which also carries the
    // current turn's mining production: the cache can promise material no member
    // storage physically holds, and the truck then stalls waiting for it.
    let available = match source_info.complex {
        Some(complex) => {
            crate::alloc::get_cargo_info(ctx.world, source_info.team, complex)
                .0
                .raw
        }
        None => i32::from(source_info.storage),
    };

    let amount = (materials_needed - storage)
        .min(capacity - storage)
        .min(available);

    if amount <= 0 {
        return;
    }

    if let Some(mut source_info) = ctx.unit(source) {
        source_info.transfer_cargo = amount as i16;
        source_info.parent_unit = Some(requestor);
        ctx.write_unit(source, source_info);
    }

    ctx.set_new_order(source, UnitOrder::Transfer, UnitOrderState::Init);
}

pub(crate) fn get_resource_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    // `TaskGetResource` — base: parameters match `TaskGetMaterials`.
    if matches!(kind, TaskKind::GetMaterials { .. }) {
        get_materials_end_turn(kind, ctx, header);
    }
}

// ---------------------------------------------------------------------------
// TaskRepair / TaskReload / TaskUpgrade
// ---------------------------------------------------------------------------

/// `TaskRepair::EndTurn` (base for `Reload`/`Upgrade`): deliver the unit to the shop.
pub(crate) fn repair_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let (repair, issue_order) = match kind {
        TaskKind::Repair { repair } => (repair, UnitOrder::Repair),
        TaskKind::Reload { repair } => (repair, UnitOrder::Reload),
        TaskKind::Upgrade { repair } => (repair, UnitOrder::Upgrade),
        _ => return,
    };

    let Some(target) = repair.target_unit else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(target_info) = ctx.unit(target) else {
        ctx.remove_self(header.id);
        return;
    };

    let team = target_info.team;
    let shop_type = repair_shop_type(target_info.unit_type);

    // `SelectRepairShop` — the team's shop.
    if repair.operator_unit.is_none() {
        match find_closest_unit_of_type(ctx, team, shop_type, target_info.grid) {
            Some(shop) => {
                repair.operator_unit = Some(shop);
            }
            None => {
                // No shop: order a build (structurally, via the manager).
                ctx.remove_self(header.id);
                return;
            }
        }
    }

    let Some(shop) = repair.operator_unit else {
        return;
    };

    let Some(shop_info) = ctx.unit(shop) else {
        repair.operator_unit = None;
        return;
    };

    // Next to the shop — issue the order to the shop.
    if distance_squared(target_info.grid, shop_info.grid) <= 2 {
        if shop_info.orders == UnitOrder::Await || shop_info.orders == UnitOrder::Sentry {
            if let Some(mut shop_info) = ctx.unit(shop) {
                shop_info.parent_unit = Some(target);
                ctx.write_unit(shop, shop_info);
            }

            ctx.set_new_order(shop, issue_order, UnitOrderState::Init);
        }

        // The target stays in the task until the repair ends.
        let finished = match kind {
            TaskKind::Reload { .. } => {
                target_info.ammo as i32
                    >= target_info
                        .base_values
                        .get_attribute(crate::unit_values::ATTRIB_ROUNDS)
            }
            TaskKind::Upgrade { .. } => false,
            _ => !task_is_repair_due(&target_info, false),
        };

        if finished {
            ctx.clear_unit_tasks(shop, false);
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
        }

        return;
    }

    // Move to the shop.
    if target_info.orders == UnitOrder::Await || target_info.orders == UnitOrder::Sentry {
        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(target, shop_info.grid, 2, CautionLevel::AvoidAllDamage);
        ctx.append_task(team, Some(header.id), priority, move_kind);
    }
}

#[cfg(test)]
#[path = "supply_tests.rs"]
mod tests;
