//! Transfer target resolution and the cargo order construction.
//!
//! Split from `transfermenu` under HR-2.2; behaviour-neutral.

use super::*;

/// `GameManager_TransferCargo` (`game_manager.cpp:4634`) as far as target selection goes.
///
/// * the target is in `ORDER_DISABLE` — `Err` (C++ shows `NCANC0` and a message);
/// * the cargo type matches — the target as is;
/// * the target is a stationary complex building that has a building with the
///   needed cargo — the target is replaced with that building (`GetUnitWithCargoType`);
/// * otherwise `Ok(None)` — C++ silently does nothing.
pub fn resolve_target(
    state: StateRef<'_>,
    source: UnitId,
    clicked: UnitId,
) -> Result<Option<UnitId>, String> {
    let Some(source_unit) = state.unit(source) else {
        return Ok(None);
    };
    let Some(target_unit) = state.unit(clicked) else {
        return Ok(None);
    };

    if source == clicked || target_unit.team != source_unit.team {
        return Ok(None);
    }

    if target_unit.orders == UnitOrder::Disable {
        return Err("x-fer: цель отключена".to_string());
    }

    let cargo = cargo_type_of(source_unit.unit_type);
    if !matches!(cargo, CargoType::Raw | CargoType::Fuel | CargoType::Gold) {
        return Ok(None);
    }

    if cargo_type_of(target_unit.unit_type) == cargo {
        return Ok(Some(clicked));
    }

    if let Some(complex) = target_unit.complex {
        if !target_unit.is_mobile() {
            if let Some(id) = state.find_unit_with_cargo_type(target_unit.team, complex, cargo) {
                return Ok(Some(id));
            }
        }
    }

    Ok(None)
}

/// `GameManager_TransferCargo` → `unit1->transfer_cargo = cargo_transferred;
/// UnitsManager_SetNewOrder(unit1, ORDER_TRANSFER, ORDER_STATE_INIT)`.
///
/// Packet **08/P3** (`docs/architecture/client/protocol.md` §8.4): `parent_unit` —
/// the target, `transfer_cargo` — a signed amount. `prior_order`/`prior_state`
/// are taken from the unit, like `Remote_SendNetPacket_08` after `SetNewOrder`.
pub fn transfer_order(
    state: StateRef<'_>,
    unit_id: UnitId,
    target: UnitId,
    amount: i16,
) -> Option<max_core::input::Command> {
    let unit = state.unit(unit_id)?;
    let data = state.order_data(unit_id);

    Some(max_core::input::Command::Order(
        max_core::input::Packet08Order {
            unit: unit_id,
            payload: max_core::input::OrderPayload::P3(max_core::input::PayloadP3 {
                p2: max_core::input::PayloadP2 {
                    p1: max_core::input::PayloadP1 {
                        order: UnitOrder::Transfer,
                        state: UnitOrderState::Init,
                        prior_order: unit.orders,
                        prior_state: unit.state,
                        disabled_reaction_fire: unit.disabled_reaction_fire,
                    },
                    parent_unit: Some(target),
                    experience: unit.experience,
                },
                move_to: data.move_to,
                fire_on: data.fire_on,
                enemy_unit: None,
                transfer_cargo: amount,
                stealth_dice_roll: unit.stealth_dice_roll,
            }),
        },
    ))
}

/// `UTILITY`: the signed transfer amount from the window state.
pub fn amount_to_transfer(menu: &TransferMenu) -> i16 {
    menu.amount.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// QA check: the target is valid for x-fer (for tests/log).
pub fn can_transfer_between(state: StateRef<'_>, source: UnitId, target: UnitId) -> bool {
    resolve_target(state, source, target)
        .ok()
        .flatten()
        .is_some()
}

/// Unit cargo by type (for QA/log).
pub fn unit_storage_of(state: StateRef<'_>, unit_id: UnitId) -> i32 {
    state
        .unit(unit_id)
        .map_or(0, |unit| i32::from(unit.storage))
}

/// Cargo units in the complex by type — a wrapper for QA lines.
pub fn stored_in_complex(
    state: StateRef<'_>,
    team: TeamId,
    complex: max_core::team::ComplexId,
    cargo: CargoType,
) -> i32 {
    state.complex_stored(team, complex, cargo)
}
