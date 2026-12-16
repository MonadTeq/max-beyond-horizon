//! `TaskSupportAttack` — supply and repair support for a large attack group.
//! Port of `tasksupportattack.cpp`: the support task gathers the supply and
//! repair units the parent `TaskAttack` needs and gives them orders through the
//! parent's combat movement.

use super::*;

/// Parent facts the support task needs (`TaskAttack::GetAccessFlags`,
/// `GetHighestScan`, `GetBounds` / `DeterminePosition`).
struct SupportParent {
    access_flags: u32,
    highest_scan: i32,
    position: Point,
}

/// Resolves the attack owning this support task.
fn support_parent(ctx: &TaskCtx<'_>, parent_id: u32) -> Option<SupportParent> {
    let parent = ctx.tm.task(parent_id)?;
    let TaskKind::Attack(state) = &parent.kind else {
        return None;
    };

    let mut scanned = Vec::new();
    if let Some(recon) = state.recon_unit {
        scanned.push(recon);
    }
    for task_id in &state.secondary_targets {
        if let Some(TaskKind::KillUnit(kill)) = ctx.tm.task(*task_id).map(|task| &task.kind) {
            scanned.extend(kill.units.iter().copied());
        }
    }

    let highest_scan = scanned
        .into_iter()
        .filter_map(|unit_id| ctx.unit(unit_id))
        .map(|unit| {
            unit.base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN)
        })
        .max()
        .unwrap_or(0);

    let position = state
        .kill_unit_task
        .and_then(|kill_id| ctx.tm.task(kill_id))
        .and_then(|task| match &task.kind {
            TaskKind::KillUnit(kill) => Some(kill.target_position),
            _ => None,
        })
        .unwrap_or(Point::ZERO);

    Some(SupportParent {
        access_flags: state.access_flags,
        highest_scan,
        position,
    })
}

/// `UnitInfo::IsReadyForOrders(this)` (`unitinfo.cpp:3770`).
fn is_ready_for_orders(ctx: &TaskCtx<'_>, task_id: u32, unit: UnitId) -> bool {
    ctx.ready_to_take_orders(unit) && ctx.tm.unit_task(unit) == Some(task_id)
}

/// Whether the unit type is one of the supply/repair helpers the support task
/// requests (`CARGOSHP`, `SPLYTRCK`, `REPAIR`).
fn is_support_unit(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::CargoShip | UnitType::SupplyTruck | UnitType::RepairUnit
    )
}

/// `TaskSupportAttack::ObtainUnits` (`tasksupportattack.cpp:34`).
fn support_attack_obtain_units(
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    parent: &SupportParent,
    units: &mut Vec<UnitId>,
    unit_type1: &mut Option<UnitType>,
    unit_type2: &mut Option<UnitType>,
) {
    let mut needs_supply_unit = true;
    let mut needs_repair_unit = true;

    if parent.access_flags & unit_flags::MOBILE_LAND_UNIT != 0 {
        needs_supply_unit = false;
        needs_repair_unit = false;
    }

    if parent.access_flags & unit_flags::MOBILE_SEA_UNIT != 0 {
        needs_supply_unit = false;
    }

    for unit_id in units.clone() {
        let Some(info) = ctx.unit(unit_id) else {
            units.retain(|id| *id != unit_id);
            continue;
        };

        if info.flags & parent.access_flags != 0
            && attack::get_target_value(&info) <= parent.highest_scan
        {
            if is_support_unit(info.unit_type) {
                if is_ready_for_orders(ctx, header.id, unit_id) && info.storage < 5 {
                    support_attack_request_materials(ctx, header, unit_id);
                }

                if info.unit_type == UnitType::RepairUnit {
                    needs_repair_unit = true;
                } else {
                    needs_supply_unit = true;
                }
            }
        } else {
            ctx.tm
                .clear_unit_tasks_and_remind_available(ctx.world, unit_id, false);
            units.retain(|id| *id != unit_id);
        }
    }

    if (!needs_supply_unit && unit_type1.is_none()) || (!needs_repair_unit && unit_type2.is_none())
    {
        let mut obtain = TaskKind::obtain_units(parent.position);

        if !needs_supply_unit && unit_type1.is_none() {
            let unit_type = if parent.access_flags & unit_flags::MOBILE_SEA_UNIT != 0 {
                UnitType::CargoShip
            } else {
                UnitType::SupplyTruck
            };
            *unit_type1 = Some(unit_type);
            crate::ai::tasks::create::obtain_units_add_type(&mut obtain, unit_type);
        }

        if !needs_repair_unit
            && unit_type2.is_none()
            && parent.access_flags & unit_flags::MOBILE_LAND_UNIT != 0
        {
            *unit_type2 = Some(UnitType::RepairUnit);
            crate::ai::tasks::create::obtain_units_add_type(&mut obtain, UnitType::RepairUnit);
        }

        let priority = ctx.priority_of(header.id);
        ctx.append_task(header.team, Some(header.id), priority, obtain);
    }
}

/// `TaskGetMaterials(this, unit, 5)` as requested by the support task.
fn support_attack_request_materials(ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    let priority = ctx.priority_of(header.id);
    let resource = crate::ai::tasks::GetResourceState {
        requestor: Some(unit),
        ..crate::ai::tasks::GetResourceState::default()
    };
    let kind = TaskKind::GetMaterials {
        resource,
        materials_needed: 5,
    };
    ctx.append_task(header.team, Some(header.id), priority, kind);
}

/// `TaskSupportAttack::AddUnit` (`tasksupportattack.cpp:171`).
pub(crate) fn support_attack_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::SupportAttack {
        units,
        unit_type1,
        unit_type2,
        ..
    } = kind
    else {
        return;
    };

    if header.parent.is_none() {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
        return;
    }

    let Some(mut info) = ctx.unit(unit) else {
        return;
    };

    ctx.attach(header.id, unit);
    units.push(unit);
    info.attack_site = Point::ZERO;
    ctx.write_unit(unit, info.clone());

    match info.unit_type {
        UnitType::CargoShip | UnitType::SupplyTruck => *unit_type1 = None,
        UnitType::RepairUnit => *unit_type2 = None,
        _ => {}
    }

    if is_support_unit(info.unit_type) && info.storage < 5 {
        support_attack_request_materials(ctx, header, unit);
    }
}

/// `TaskSupportAttack::RemoveUnit` (`tasksupportattack.cpp:256`).
pub(crate) fn support_attack_remove_unit(kind: &mut TaskKind, unit: UnitId) {
    if let TaskKind::SupportAttack { units, .. } = kind {
        units.retain(|id| *id != unit);
    }
}

/// `TaskSupportAttack::RemoveSelf` (`tasksupportattack.cpp:244`).
pub(crate) fn support_attack_remove_self(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::SupportAttack { units, .. } = kind else {
        return;
    };

    for unit_id in units.clone() {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, unit_id, false);
    }

    units.clear();
    ctx.set_parent(header.id, None);
    ctx.remove_self(header.id);
}

/// `TaskSupportAttack::BeginTurn` (`tasksupportattack.cpp:198`).
pub(crate) fn support_attack_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::SupportAttack {
        units,
        unit_type1,
        unit_type2,
        unit_flags,
    } = kind
    else {
        return;
    };

    let Some(parent_id) = header.parent else {
        return;
    };

    let Some(parent) = support_parent(ctx, parent_id) else {
        return;
    };

    *unit_flags = parent.access_flags;
    support_attack_obtain_units(ctx, header, &parent, units, unit_type1, unit_type2);

    let scheduled = ctx
        .tm
        .task(header.id)
        .map(|task| task.scheduled_for_turn_end)
        .unwrap_or(true);
    if !scheduled {
        ctx.remind_turn_end(header.id, false);
    }
}

/// `TaskSupportAttack::AddReminders` (`tasksupportattack.cpp:258`).
pub(crate) fn support_attack_add_reminders(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::SupportAttack { units, .. } = kind else {
        return false;
    };

    for unit_id in units.clone() {
        let Some(info) = ctx.unit(unit_id) else {
            continue;
        };

        if attack::is_ready_to_move(&info) {
            return true;
        }

        if info.speed > 0 && is_ready_for_orders(ctx, header.id, unit_id) {
            ctx.remind_move_finished(unit_id, false);
        }
    }

    false
}

/// `TaskSupportAttack::EndTurn` (`tasksupportattack.cpp:208`).
pub(crate) fn support_attack_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    support_attack_add_reminders(kind, ctx, header);
}

/// `TaskSupportAttack::IssueOrders` (`tasksupportattack.cpp:100`).
fn support_attack_issue_orders(
    units: &mut Vec<UnitId>,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(parent_id) = header.parent else {
        return false;
    };

    if !is_ready_for_orders(ctx, header.id, unit) {
        return false;
    }

    let Some(info) = ctx.unit(unit) else {
        return false;
    };

    if info.speed == 0 {
        return false;
    }

    let rounds = info
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);

    if i32::from(info.ammo) >= rounds {
        if crate::ai::task::task_is_repair_due(&info, false) {
            ctx.tm.remove_unit_tasks(ctx.world, unit);
            units.retain(|id| *id != unit);

            let repair = TaskKind::repair(unit);
            ctx.append_task(header.team, None, TASK_PRIORITY_REPAIR, repair);
            true
        } else {
            attack_move_combat_unit(ctx, parent_id, header.id, unit)
        }
    } else {
        ctx.tm
            .clear_unit_tasks_and_remind_available(ctx.world, unit, false);
        units.retain(|id| *id != unit);
        false
    }
}

/// `TaskSupportAttack::Execute` (`tasksupportattack.cpp:210`).
pub(crate) fn support_attack_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::SupportAttack { units, .. } = kind else {
        return false;
    };

    if header.parent.is_none() {
        units.retain(|id| *id != unit);
        ctx.detach(header.id, unit, false);
        return false;
    }

    if !is_ready_for_orders(ctx, header.id, unit) {
        return false;
    }

    if attack::evaluate_assault(ctx.tm, ctx.world, unit, Some(header.id)) {
        let _ = attack::evaluate_attack(ctx.tm, ctx.world, unit, true);
        true
    } else {
        support_attack_issue_orders(units, ctx, header, unit)
    }
}

/// `TaskSupportAttack::MoveFinishedCallback` (`tasksupportattack.cpp:136`).
pub(crate) fn support_attack_move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
    result: i8,
) {
    let TaskKind::SupportAttack { units, .. } = kind else {
        return;
    };

    if result != crate::ai::task::TASKMOVE_RESULT_SUCCESS
        || !attack::evaluate_assault(ctx.tm, ctx.world, unit, Some(header.id))
    {
        support_attack_issue_orders(units, ctx, header, unit);
    }
}
