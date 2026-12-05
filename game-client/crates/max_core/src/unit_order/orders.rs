//! Pure order transitions on a unit: set, restore, scale, stop and move finished.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitInfo::RestoreOrders` (`unitinfo.cpp:3783`).
pub fn restore_orders(unit: &mut UnitInfo) {
    if unit.prior_orders == unit.orders
        && unit.unit_type != UnitType::GoldRefinery
        && unit.unit_type != UnitType::MiningStation
        && unit.unit_type != UnitType::Habitat
        && unit.unit_type != UnitType::PowerGenerator
        && unit.unit_type != UnitType::PowerStation
        && unit.unit_type != UnitType::ResearchCentre
    {
        unit.prior_orders = UnitOrder::Await;
        unit.prior_state = UnitOrderState::ExecutingOrder;
    }

    unit.orders = unit.prior_orders;
    unit.state = unit.prior_state;
}

/// `UnitsManager_SetNewOrderInt` (`units_manager.cpp:1945`).
///
/// Returns `true` if the caller must remove the path request
/// (`ResourceManager_GetPathsManager().RemoveRequest(unit)`).
pub fn set_new_order_int(unit: &mut UnitInfo, order: UnitOrder, state: UnitOrderState) -> bool {
    if unit.orders == UnitOrder::Explode || unit.state == UnitOrderState::Destroy {
        return false;
    }

    let mut delete_path = false;

    if unit.orders == UnitOrder::AwaitScaling {
        new_order_while_scaling(unit);
    }

    if unit.state == UnitOrderState::NewOrder {
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;

        delete_path = true;
    }

    if order == UnitOrder::Explode || unit.orders != UnitOrder::Fire {
        if unit.orders != UnitOrder::NewAllocate {
            unit.prior_orders = unit.orders;
            unit.prior_state = unit.state;
        }

        unit.orders = order;
        unit.state = state;
    }

    delete_path
}

/// `UnitsManager_ScaleUnit` (`units_manager.cpp:1847`) — start the building
/// scaling animation; returns `delete_path` from `SetNewOrderInt`.
pub fn scale_unit(unit: &mut UnitInfo, state: UnitOrderState) -> bool {
    set_new_order_int(unit, UnitOrder::AwaitScaling, state)
}

/// `UnitsManager_NewOrderWhileScaling` (`units_manager.cpp:2529`).
pub fn new_order_while_scaling(unit: &mut UnitInfo) {
    if unit.orders != UnitOrder::AwaitScaling {
        return;
    }
    if unit.state == UnitOrderState::Expand {
        unit.scaler_adjust = 0;
        // `UnitsManager_UpdateConnectors(unit)` requires `GameState`; the callers
        // of its branches (order/packet 08) do it themselves — see
        // [`crate::complex::update_connectors`]. A pure function cannot.
    } else {
        unit.scaler_adjust = 4;
        finish_unit_scaling(unit);
    }
}

/// `UnitsManager_FinishUnitScaling` (`units_manager.cpp:2471`) — version without
/// game state (for the `NewOrderWhileScaling` packet path); "container does not
/// accept" is the safe variant, otherwise the unit would stay in `ORDER_IDLE`.
pub fn finish_unit_scaling(unit: &mut UnitInfo) {
    restore_orders(unit);

    if unit.orders == UnitOrder::Idle {
        unit.parent_unit = None;

        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;

        if unit.is_air() {
            set_new_order_int(unit, UnitOrder::TakeOff, UnitOrderState::Init);
        }

        scale_unit(unit, UnitOrderState::Expand);
    }
}

/// `UnitsManager_FinishUnitScaling` with game access: if the container can
/// accept the unit (`Access_CanReceiveUnits`, `storage < ATTRIB_STORAGE`, same
/// team), the unit goes into the hold (`ORDER_IDLE` + `Hash_MapHash.Remove`).
pub(crate) fn finish_unit_scaling_in(state: &mut GameState, unit: &mut UnitInfo) {
    restore_orders(unit);

    if unit.orders != UnitOrder::Idle {
        return;
    }

    let parent_id = unit.parent_unit;
    let mut stored = false;

    if let Some(parent_id) = parent_id {
        if let Some(mut parent) = state.unit(parent_id).cloned() {
            let storage_limit = parent
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_STORAGE);
            if access::can_receive_units(&parent)
                && i32::from(parent.storage) < storage_limit
                && parent.team == unit.team
            {
                unit.orders = UnitOrder::Await;
                state.map_hash_remove(unit.id, unit.grid, unit.flags);
                unit.orders = UnitOrder::Idle;
                parent.storage = parent.storage.wrapping_add(1);
                state.write_unit(parent_id, parent);
                stored = true;
            }
        }
    }

    if stored {
        return;
    }

    let parent_alive = parent_id
        .and_then(|parent_id| state.unit(parent_id))
        .map(access::can_receive_units)
        .unwrap_or(false);

    if !parent_alive {
        unit.parent_unit = None;
    }

    unit.orders = UnitOrder::Await;
    unit.state = UnitOrderState::ExecutingOrder;

    if unit.is_air() {
        set_new_order_int(unit, UnitOrder::TakeOff, UnitOrderState::Init);
    }

    scale_unit(unit, UnitOrderState::Expand);
}

/// `UnitInfo::BlockedOnPathRequest` (`unitinfo.cpp:3628`).
///
/// `disable_fire` — the setting that disables reaction fire (DESIGN §6.5:
/// game settings are input facts; in max_core — a `GameState` field).
pub fn blocked_on_path_request(unit: &mut UnitInfo, mode: bool, disable_fire: bool) {
    unit.path = None;

    if unit.orders != UnitOrder::MoveToAttack || unit.state == UnitOrderState::NewOrder {
        unit.orders = UnitOrder::Await;
    }

    unit.state = UnitOrderState::ExecutingOrder;

    if !disable_fire {
        unit.delayed_reaction = 1;
    }

    move_finished(unit, mode, disable_fire);
}

/// `UnitInfo::MoveFinished` (`unitinfo.cpp:3654`).
///
/// Setting `delayed_reaction` and adding to the delayed reaction list
/// are done by the caller layer ([`OrderContext::move_finished`]) because
/// they need game state access. Here — reset of the movement counters,
/// which are entirely local to the unit.
///
/// `Ai_CheckMines` also requires the game, so it is called from
/// [`OrderContext::move_finished`].
pub fn move_finished(unit: &mut UnitInfo, mode: bool, disable_fire: bool) {
    unit.velocity = 0;
    unit.moved = 0;

    clear_movement_wait(unit);

    if unit.unit_type == UnitType::Infantry || unit.unit_type == UnitType::Infiltrator {
        // `UpdateSpriteFrame(0, image_index_max)` — UI.
    }

    unit.in_transit = false;

    if mode && !disable_fire {
        unit.delayed_reaction = 1;
    }
}

/// `UnitInfo::StopMove` (`unitinfo.cpp:3703`).
pub fn stop_move(unit: &mut UnitInfo, disable_fire: bool) {
    if unit.has_move_order() {
        move_finished(unit, false, disable_fire);
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::ExecutingOrder;
    }
}

/// `UnitInfo::StopMovement` (`unitinfo.cpp:3222`) — emergency stop.
pub fn stop_movement(unit: &mut UnitInfo, disable_fire: bool) {
    if unit.orders == UnitOrder::Move
        && unit.path.is_some()
        && (unit.state == UnitOrderState::InProgress || unit.state == UnitOrderState::InTransition)
    {
        match unit.path.take() {
            Some(UnitPath::Air(mut path)) => {
                // `AirPath::CancelMovement` (`airpath.cpp:118-171`): an aircraft
                // never stops between cells. The emergency stop settles it on the
                // centre of the cell it is entering (or leaving, depending on the
                // direction of travel), so the sprite, `grid` and `x/y` agree on one
                // cell. Without this the AWAC hovered on a grid corner over four
                // cells (the reported defect).
                settle_air_path(unit, &mut path);
                blocked_on_path_request(unit, false, disable_fire);
            }
            Some(other) => {
                unit.path = Some(other);
                cancel_movement(unit, disable_fire);
            }
            None => {}
        }
    }
}

/// `AirPath::CancelMovement` (`airpath.cpp:118-171`): settles an aircraft on the
/// centre of the current/next cell.
///
/// C++ redirects the remaining segment to the cell centre and executes it over the
/// next ticks. In the port the stop can arrive with the unit's speed already spent
/// (or with the order switched to `AWAIT` by the interception), which left the short
/// path forever pending — the aircraft stayed on a grid corner. The settle is
/// therefore applied at once: the pixel moves less than half a cell plus one pixel
/// (a sub-cell snap, not a cell hop), and `grid` is updated with it. Returns `false`
/// when the aircraft is still turning (`angle != path.angle`, `airpath.cpp:158-166`):
/// the caller then blocks it without a path.
pub(crate) fn settle_air_path(unit: &mut UnitInfo, path: &mut AirPath) -> bool {
    if path.angle != unit.angle as i8 {
        return false;
    }

    let x = i32::from(unit.x);
    let y = i32::from(unit.y);
    // The cell the aircraft is heading to: forward of the half-cell border when
    // moving in the positive direction, the current cell backwards
    // (`m_end_x = (x + 32) / 64` / `x / 64`, `airpath.cpp:123-135`).
    let end_x = if path.delta_x > 0 {
        (x + 32) / 64
    } else {
        x / 64
    };
    let end_y = if path.delta_y > 0 {
        (y + 32) / 64
    } else {
        y / 64
    };

    unit.x = (end_x * 64 + 32) as u16;
    unit.y = (end_y * 64 + 32) as u16;
    unit.grid = Point::new(end_x as i16, end_y as i16);

    true
}

/// `GroundPath::CancelMovement` (`groundpath.cpp:161`).
pub(crate) fn cancel_movement(unit: &mut UnitInfo, disable_fire: bool) {
    if unit.state == UnitOrderState::InProgress {
        blocked_on_path_request(unit, true, disable_fire);
    } else if let Some(UnitPath::Ground(path)) = unit.path.as_mut() {
        path.step_index = 0;
        path.steps.clear();
        path.steps.push(PathStep::new(0, 0));
    }
}

/// `UnitInfo::RegisterMovementWait` (`unitinfo.cpp:3618`).
pub fn register_movement_wait(unit: &mut UnitInfo) -> bool {
    if unit.movement_wait_count < MOVEMENT_WAIT_LIMIT {
        unit.movement_wait_count = unit.movement_wait_count.wrapping_add(1);
    }
    unit.movement_wait_count >= MOVEMENT_WAIT_LIMIT
}

/// `UnitInfo::ClearMovementWait` (`unitinfo.cpp:3626`).
pub fn clear_movement_wait(unit: &mut UnitInfo) {
    unit.movement_wait_count = 0;
}
