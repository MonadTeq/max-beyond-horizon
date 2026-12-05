//! `TaskActivate`: `ORDER_ACTIVATE` to the container and the completion check.
//! Split from `create` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskActivate
// ---------------------------------------------------------------------------

/// `TaskActivate::Activate` (`taskactivate.cpp`): `ORDER_ACTIVATE` to the container.
pub(crate) fn activate_run(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Activate {
        unit_to_activate,
        unit_parent,
        activate_issued,
        ..
    } = kind
    else {
        return;
    };

    let (Some(payload), Some(container)) = (*unit_to_activate, *unit_parent) else {
        return;
    };

    if !ctx.world.is_active_turn(header.team) {
        return;
    }

    if *activate_issued {
        return;
    }

    let payload_info = ctx.unit(payload);
    let container_info = ctx.unit(container);

    if let (Some(payload_info), Some(container_info)) = (payload_info, container_info) {
        if payload_info.grid == container_info.grid || payload_info.parent_unit == Some(container) {
            // `UnitsManager_SetNewOrder(container, ORDER_ACTIVATE, INIT)`.
            let mut info = container_info;
            info.parent_unit = Some(payload);
            ctx.write_unit(container, info);
            ctx.set_new_order(container, UnitOrder::Activate, UnitOrderState::Init);
            *activate_issued = true;
        }
    }
}

/// `TaskActivate_IsComplete` (`taskactivate.cpp`): the cargo is unloaded onto the map.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn task_activate_is_complete(
    world: &crate::game::GameState,
    payload: UnitId,
    container: UnitId,
) -> bool {
    let Some(payload_info) = world.unit(payload) else {
        return true;
    };
    let Some(container_info) = world.unit(container) else {
        return true;
    };

    payload_info.grid != container_info.grid && payload_info.parent_unit != Some(container)
}
