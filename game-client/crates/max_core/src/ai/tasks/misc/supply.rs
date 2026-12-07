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
        ctx.remove_self(header.id);
        return;
    };

    let Some(requestor_info) = ctx.unit(requestor) else {
        ctx.remove_self(header.id);
        return;
    };

    let team = requestor_info.team;
    let needed = i32::from(*materials_needed);

    // `TaskGetMaterials::EndTurn`: already on hand — the task is done
    // (`EventCargoTransfer` → `requestor->RemoveTask(this)`).
    if i32::from(requestor_info.storage) >= needed {
        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
        return;
    }

    // `ChooseSource` → `FindBuilding` + `FindTruck`.
    if resource.source.is_none() {
        resource.source = find_source_building(ctx, team, requestor);
    }

    let Some(source) = resource.source else {
        return;
    };

    if resource.supplier.is_none() {
        resource.supplier = find_truck(ctx, team, requestor).or(Some(source));
    }

    let Some(supplier) = resource.supplier else {
        return;
    };

    let Some(supplier_info) = ctx.unit(supplier) else {
        resource.supplier = None;
        return;
    };

    let Some(source_info) = ctx.unit(source) else {
        resource.source = None;
        return;
    };

    // The building itself delivers (`supplier == source`): wait for adjacency,
    // then transfer the missing amount straight into the requestor.
    if supplier == source {
        if distance_squared(requestor_info.grid, source_info.grid) <= 2 {
            if ctx.world.is_active_turn(team) {
                do_transfer(ctx, source, requestor, needed);
            }
        } else {
            let priority = ctx.priority_of(header.id);
            let rendezvous = TaskKind::Rendezvous {
                unit1: Some(source),
                unit2: Some(requestor),
                mode: crate::ai::tasks::RendezvousMode::Failed,
            };
            ctx.append_task(team, Some(header.id), priority, rendezvous);
        }

        return;
    }

    // At the source: load (`ORDER_TRANSFER` order).
    if distance_squared(supplier_info.grid, source_info.grid) <= 2 {
        if i32::from(supplier_info.storage) < needed {
            if supplier_info.orders == UnitOrder::Await {
                if let Some(mut supplier_info) = ctx.unit(supplier) {
                    supplier_info.transfer_cargo = *materials_needed as i16;
                    supplier_info.parent_unit = Some(source);
                    ctx.write_unit(supplier, supplier_info);
                }

                ctx.set_new_order(supplier, UnitOrder::Transfer, UnitOrderState::Init);
            }
        } else {
            // Transport to the requestor.
            if supplier_info.orders == UnitOrder::Await {
                let priority = ctx.priority_of(header.id);
                let move_kind = TaskKind::move_to(
                    supplier,
                    requestor_info.grid,
                    2,
                    CautionLevel::AvoidNextTurnsFire,
                );
                ctx.append_task(team, Some(header.id), priority, move_kind);
            }
        }

        return;
    }

    // Move to the source.
    if supplier_info.orders == UnitOrder::Await || supplier_info.orders == UnitOrder::Sentry {
        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(
            supplier,
            source_info.grid,
            2,
            CautionLevel::AvoidNextTurnsFire,
        );
        ctx.append_task(team, Some(header.id), priority, move_kind);
    }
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
