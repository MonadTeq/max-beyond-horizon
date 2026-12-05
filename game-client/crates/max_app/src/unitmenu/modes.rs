//! Click modes: cursor placement, stealth target and load/enter modes.
//!
//! Split from `unitmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Cursor click on an own unit with an active `cursor` mode (C++ `CURSOR_*`
/// branches of `GameManager_ProcessMouse`).
///
/// `repair` (`game_manager.cpp:4617`) and `reload` (`:4600`): cargo is required on
/// the selected one (`unit1->storage`), the target is not `ORDER_DISABLE`; the parent
/// becomes the target, the order — `ORDER_REPAIR`/`ORDER_RELOAD`, state `INIT`.
///
/// `x-fer` (`cursor = 3`) is handled in the UI by the
/// [`crate::transfermenu`] (`GameManager_TransferCargo` → `TransferMenu_Menu`):
/// here it does not turn into an order. `load` — [`load_mode_click`],
/// `steal`/`disable` — [`stealth_mode_click`] (a click on an enemy, see `ui.rs`).
pub fn cursor_mode_click(
    state: StateRef<'_>,
    selected: UnitId,
    target: UnitId,
    cursor: u8,
) -> Result<Option<max_core::input::Command>, String> {
    let Some(unit) = state.unit(selected) else {
        return Ok(None);
    };
    let Some(target_unit) = state.unit(target) else {
        return Ok(None);
    };

    if selected == target || target_unit.team != unit.team {
        return Ok(None);
    }

    let (order, label) = match cursor {
        CURSOR_REPAIR => (UnitOrder::Repair, "Repair"),
        CURSOR_RELOAD => (UnitOrder::Reload, "Reload"),
        _ => return Ok(None),
    };

    if target_unit.orders == UnitOrder::Disable {
        return Err(format!("{label}: цель отключена"));
    }

    if unit.storage == 0 {
        return Err(format!("{label}: у юнита нет груза (storage = 0)"));
    }

    Ok(p2_order(
        state,
        selected,
        order,
        UnitOrderState::Init,
        Some(target),
    ))
}

/// "Board the transport" order by click (C++ `CURSOR_UNIT_GO` + `enter_mode`):
/// `ORDER_MOVE_TO_UNIT` into the target cell, like `GameManager_SetUnitOrder`.
pub fn enter_mode_click(
    state: StateRef<'_>,
    selected: UnitId,
    target: UnitId,
) -> Option<max_core::input::Command> {
    let unit = state.unit(selected)?;
    let target_unit = state.unit(target)?;

    if selected == target || target_unit.team != unit.team {
        return None;
    }

    p3_order(
        state,
        selected,
        UnitOrder::MoveToUnit,
        UnitOrderState::Init,
        target_unit.grid,
        None,
    )
}

/// `UnitsManager_IsValidStealthTarget` (`units_manager.cpp:1370`) — what in general
/// can be a commando target: an electronic unit, not own, alive, not in flight,
/// not `IDLE`/`TRANSFORM`/`FIRE`/`EXPLODE`, adjacent and valid as an attack
/// target. For `ORDER_AWAIT_STEAL_UNIT` — also not stationary/not occupied
/// by a transport with cargo.
pub fn is_valid_stealth_target(
    state: StateRef<'_>,
    unit: &UnitInfo,
    target: &UnitInfo,
    order: UnitOrder,
) -> bool {
    let target_order = target.orders;

    if target.team == unit.team
        || target.hits == 0
        || target.flags & unit_flags::ELECTRONIC_UNIT == 0
        || (target.is_air() && target.flags & unit_flags::HOVERING != 0)
        || target_order == UnitOrder::Idle
        || (target_order == UnitOrder::AwaitScaling && target.prior_orders == UnitOrder::Idle)
        || target_order == UnitOrder::Transform
        || target_order == UnitOrder::Fire
        || target_order == UnitOrder::Explode
        || target.state == UnitOrderState::Destroy
        || !max_core::access::is_adjacent_to_grid(target, unit.grid)
        || !state.is_valid_attack_target(unit, target)
    {
        return false;
    }

    if order == UnitOrder::AwaitStealUnit {
        let transport_with_cargo = matches!(
            target.unit_type,
            UnitType::ArmouredPersonnelCarrier | UnitType::SeaTransport | UnitType::AirTransport
        ) && target.storage != 0;

        target.is_mobile() && !transport_with_cargo
    } else {
        target_order != UnitOrder::Disable
    }
}

/// Click on an enemy unit in commando cursor mode (8/9) —
/// `GameManager_ProcessMouse` → `GameManager_StealUnit`/`GameManager_DisableUnit`
/// (`game_manager.cpp:4680/4696`).
///
/// Sets `parent = target`, `stealth_dice_roll = Randomizer_Generate(101)` and
/// `ORDER_AWAIT_STEAL_UNIT`/`ORDER_AWAIT_DISABLE_UNIT` + `INIT` (packet 08/P3).
/// `Err` — the commando has no action left for this turn (`_(f37a)`/`_(3e56)`).
pub fn stealth_mode_click(
    state: StateRef<'_>,
    selected: UnitId,
    target: UnitId,
    cursor: u8,
    stealth_dice_roll: u8,
) -> Result<Option<max_core::input::Command>, String> {
    let (order, message) = match cursor {
        CURSOR_STEAL => (
            UnitOrder::AwaitStealUnit,
            "Infiltrator has already used his action this turn. Try again next turn.",
        ),
        CURSOR_DISABLE => (
            UnitOrder::AwaitDisableUnit,
            "Infiltrator has already used his action this turn. Try again next turn.",
        ),
        _ => return Ok(None),
    };

    let Some(unit) = state.unit(selected) else {
        return Ok(None);
    };
    if selected == target || unit.unit_type != UnitType::Infiltrator || unit.shots == 0 {
        return Err(message.to_string());
    }

    // `Access_GetAttackTarget(unit1, target->grid)` (e.g. a platform target).
    let Some(target_unit) = state.unit(target) else {
        return Ok(None);
    };
    let target_id = if is_valid_stealth_target(state, unit, target_unit, order) {
        target
    } else if let Some(other) = state.get_attack_target(unit, target_unit.grid, false) {
        let Some(other_unit) = state.unit(other) else {
            return Ok(None);
        };
        if !is_valid_stealth_target(state, unit, other_unit, order) {
            return Ok(None);
        }
        other
    } else {
        return Ok(None);
    };

    let unit = state.unit(selected).expect("юнит проверен");
    let payload = max_core::input::PayloadP3 {
        p2: max_core::input::PayloadP2 {
            p1: max_core::input::PayloadP1 {
                order,
                state: UnitOrderState::Init,
                prior_order: unit.orders,
                prior_state: unit.state,
                disabled_reaction_fire: unit.disabled_reaction_fire,
            },
            parent_unit: Some(target_id),
            experience: unit.experience,
        },
        move_to: unit.target_grid,
        fire_on: state.order_data(selected).fire_on,
        enemy_unit: None,
        transfer_cargo: unit.transfer_cargo,
        stealth_dice_roll,
    };

    Ok(Some(max_core::input::Command::Order(
        max_core::input::Packet08Order {
            unit: selected,
            payload: max_core::input::OrderPayload::P3(payload),
        },
    )))
}

/// Conditions for showing `CURSOR_LOAD` over the target — `GameManager_GetWindowCursor`
/// (`game_manager.cpp:4416-4518`): the selected one has room, and the target is the type
/// that this transport/bay accepts.
pub fn load_mode_applies(selected: &UnitInfo, target: &UnitInfo) -> bool {
    if selected.id == target.id || selected.team != target.team || target.hits == 0 {
        return false;
    }

    let storage = selected.base_values.get_attribute(ATTRIB_STORAGE);
    if i32::from(selected.storage) >= storage {
        return false;
    }

    // `MOBILE_*` bits include amphibians: `is_ground()/is_sea()` — pure ones only.
    let target_land = target.is_ground() || target.is_amphibious();
    let target_air = target.is_air();
    let target_sea = target.is_sea() || target.is_amphibious();
    let infantry = matches!(target.unit_type, UnitType::Infiltrator | UnitType::Infantry);

    match selected.unit_type {
        UnitType::AirTransport => target_land,
        UnitType::ArmouredPersonnelCarrier => infantry,
        UnitType::SeaTransport => target_land,
        UnitType::Depot => target_land && !infantry,
        UnitType::Hangar => target_air,
        UnitType::Dock => target_sea && !target_land,
        UnitType::Barracks => infantry,
        _ => false,
    }
}

/// Click in cursor mode `load` (`cursor = 7`) —
/// `GameManager_ProcessMouse`, the `CURSOR_LOAD` branch (`game_manager.cpp:6807-6842`).
///
/// * `AIRTRANS`: the transport flies to the target cell (`parent = target`);
/// * the target is disabled — message `_(9897)`;
/// * the target is already in the transport cell and ready — `ORDER_LAND`/`INIT`
///   (the passenger "folds" into cargo). The order is processor 1
///   (`Remote_Init`, `remote.cpp:661-724`), whose body has no parent field
///   (`Remote_OrderProcessor1_Write`, `:371-377`): C++ stages the carrier with
///   `GameManager_Unit->SetParent(GameManager_SelectedUnit)` (`:6830`) before
///   `UnitsManager_SetNewOrder`, so the parent is local state, not a packet field
///   ([`crate::App::load_mode_click`] performs that staging);
/// * otherwise — the **target** gets `ORDER_MOVE_TO_UNIT` into the transport cell
///   (`GameManager_Unit` in C++, not the selected unit).
pub fn load_mode_click(
    state: StateRef<'_>,
    selected: UnitId,
    target: UnitId,
) -> Result<Option<max_core::input::Command>, String> {
    let Some(unit) = state.unit(selected) else {
        return Ok(None);
    };
    let Some(target_unit) = state.unit(target) else {
        return Ok(None);
    };

    if selected == target || unit.team != target_unit.team || target_unit.hits == 0 {
        return Ok(None);
    }

    if i32::from(unit.storage) >= unit.base_values.get_attribute(ATTRIB_STORAGE) {
        return Ok(None);
    }

    if target_unit.orders == UnitOrder::Disable {
        return Err("Unable to load disabled units.".to_string());
    }

    if unit.unit_type == UnitType::AirTransport {
        let payload = max_core::input::PayloadP3 {
            p2: max_core::input::PayloadP2 {
                p1: max_core::input::PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: Some(target),
                experience: unit.experience,
            },
            move_to: target_unit.grid,
            fire_on: state.order_data(selected).fire_on,
            enemy_unit: None,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        };

        return Ok(Some(max_core::input::Command::Order(
            max_core::input::Packet08Order {
                unit: selected,
                payload: max_core::input::OrderPayload::P3(payload),
            },
        )));
    }

    let same_cell =
        unit.grid == target_unit.grid && target_unit.state == UnitOrderState::ExecutingOrder;

    if same_cell {
        // `ORDER_LAND` is processor 1 (`Remote_Init`, `remote.cpp:661-724`), so the
        // packet is 08/P1. Building it as P2 wrote a body the order byte does not
        // select: `events::apply_packet_08` rejected the level mismatch as
        // malformed (`:311`) and the wire decoder (`read_order_payload`) read a P1
        // shape from a P2 body. The carrier never travels here — C++ stages it
        // locally (`GameManager_Unit->SetParent`, `game_manager.cpp:6830`).
        return Ok(order_with_reaction_fire(
            state,
            target,
            UnitOrder::Land,
            UnitOrderState::Init,
            target_unit.disabled_reaction_fire,
        ));
    }

    Ok(p3_order(
        state,
        target,
        UnitOrder::MoveToUnit,
        UnitOrderState::Init,
        unit.grid,
        None,
    ))
}
