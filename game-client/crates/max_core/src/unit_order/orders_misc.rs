//! Remaining order processors: idle, repair, reload, transfer and stealth.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;
use crate::unit_values::{ATTRIB_HITS, ATTRIB_TURNS};

/// `UnitsManager_ProcessOrderIdle` (`units_manager.cpp:3118`).
pub(crate) fn process_order_idle(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::BuildingReady {
        building_ready(ctx);
    }
}

/// `UnitsManager_ProcessOrderRepair` (`units_manager.cpp:3124`) +
/// `UnitInfo::ProcessRepair` (`unitinfo.cpp:5258`).
///
/// The repair shop (`this`) repairs its parent: a stationary shop pays from the
/// complex stock (`Complex::GetCargoInfo` + `Complex::Transfer`), a mobile
/// transport from its own `storage`. Every step consumes raw materials and
/// restores `hits`; the order is transient and is restored at the end.
pub(crate) fn process_order_repair(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Repairing");

    // `SmartPointer<UnitInfo> parent(GetParent())`: C++ would dereference a null
    // parent; the port keeps the unit consistent instead (the order is restored).
    let Some(parent_id) = ctx.unit.parent_unit else {
        ctx.restore_orders();
        return;
    };
    let Some(mut parent) = ctx.other(parent_id) else {
        ctx.restore_orders();
        return;
    };

    if let Some(complex) = ctx.unit.complex {
        let (materials, _) = crate::alloc::get_cargo_info(ctx.world, ctx.unit.team, complex);
        let repair_cost = repair(&mut parent, materials.raw);

        crate::transfer::complex_transfer(ctx.world, ctx.unit.team, complex, -repair_cost, 0, 0);
        ctx.sync_from_world();
    } else {
        let repair_cost = repair(&mut parent, i32::from(ctx.unit.storage));

        ctx.unit.storage = ctx.unit.storage.wrapping_sub(repair_cost as i16);
    }

    ctx.world.write_unit(parent_id, parent);
    // `parent->RefreshScreen()` is the draw-bounds update of the original — UI.
    ctx.restore_orders();
    schedule_delayed_tasks(ctx.world, parent_id, true);
}

/// `UnitInfo::GetTurnsToRepair()` (`unitinfo.cpp:1146`): the raw material cost of
/// repairing the unit to its maximum hits.
///
/// `hits_damage / (base_hits * 4)` is the share of one build cost — a unit pays
/// a quarter of its normal build cost per full hit bar repaired. A unit without
/// hits has nothing to repair (C++ divides by zero here; the port returns 0).
fn turns_to_repair(unit: &UnitInfo) -> i32 {
    let base_hits = unit.base_values.get_attribute(ATTRIB_HITS);

    if base_hits <= 0 {
        return 0;
    }

    let hits_damage = base_hits - i32::from(unit.hits);

    (base_hits * 4 + crate::get_normal_rate_build_cost(unit) * hits_damage - 1) / (base_hits * 4)
}

/// `UnitInfo::Repair(int32_t materials)` (`unitinfo.cpp:4213`): repairs as many
/// hits as `materials` buy and returns the materials actually spent.
///
/// When the stock cannot pay for the whole damage level, the repaired amount is
/// proportional to `materials` (`hits * 4 * materials / build_cost`), and the cost
/// is recomputed from that amount — the same two-step rounding as the original.
fn repair(unit: &mut UnitInfo, materials: i32) -> i32 {
    let base_hits = unit.base_values.get_attribute(ATTRIB_HITS);

    if base_hits <= 0 {
        return 0;
    }

    let build_cost = crate::get_normal_rate_build_cost(unit);

    if build_cost <= 0 {
        return 0;
    }

    let mut hits_damage_level = base_hits - i32::from(unit.hits);
    let mut repair_cost = turns_to_repair(unit);

    if repair_cost > materials {
        hits_damage_level = (base_hits * 4 * materials) / build_cost;
        repair_cost = (base_hits * 4 + build_cost * hits_damage_level - 1) / (base_hits * 4);
    }

    let new_hits = i32::from(unit.hits) + hits_damage_level;
    unit.hits = new_hits.min(i32::from(u16::MAX)) as u16;

    check_if_destroyed(unit);

    repair_cost
}

/// `UnitsManager_ProcessOrderUpgrade` (`units_manager.cpp:3228`) +
/// `UnitInfo::Upgrade` (`unitinfo.cpp:4339`).
///
/// The shop (`this`) upgrades its parent: when the team's current values differ
/// from the parent's own values and the complex has `GetUpgradeCost()` raw
/// materials, the parent is merged to the team row ([`upgrade_unit`]) and the
/// complex is charged. The order is transient and the shop's parent is cleared
/// afterwards (`SetParent(nullptr)`).
pub(crate) fn process_order_upgrade(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Upgrading");

    let Some(parent_id) = ctx.unit.parent_unit else {
        ctx.restore_orders();
        ctx.unit.parent_unit = None;
        return;
    };
    let Some(mut parent) = ctx.other(parent_id) else {
        ctx.restore_orders();
        ctx.unit.parent_unit = None;
        return;
    };

    let mut result = false;
    let team_values =
        *ctx.world.team_units[parent.team.0 as usize].current_unit_values(parent.unit_type as u16);

    if parent.base_values != team_values {
        if let Some(complex) = ctx.unit.complex {
            let (materials, _) = crate::alloc::get_cargo_info(ctx.world, ctx.unit.team, complex);
            let materials_cost = crate::get_upgrade_cost(&parent);

            if materials.raw >= materials_cost {
                upgrade_unit(ctx.world, parent_id, &mut parent);
                crate::transfer::complex_transfer(
                    ctx.world,
                    ctx.unit.team,
                    complex,
                    -materials_cost,
                    0,
                    0,
                );
                ctx.sync_from_world();
                result = true;
            }
        }
    }

    ctx.world.write_unit(parent_id, parent);
    ctx.restore_orders();
    ctx.unit.parent_unit = None;
    schedule_delayed_tasks(ctx.world, parent_id, result);
}

/// `UnitInfo::UpgradeInt()` (`unitinfo.cpp:3969`): merges the unit's own values
/// with the team's current values, attribute by attribute.
///
/// Every attribute takes the better value (`ATTRIB_TURNS` — the lower one, but at
/// least 1); when the merged row equals the team row the unit shares it (`version`
/// unchanged), otherwise it becomes a unique row with `version + 1`. Current hits
/// shift by the change of `ATTRIB_HITS` and are capped at `UINT16_MAX`; the scan
/// coverage of the old values is removed and the new one is added
/// (`Access_UpdateMapStatus`).
fn upgrade_unit(state: &mut GameState, unit_id: UnitId, unit: &mut UnitInfo) {
    let team_values =
        *state.team_units[unit.team.0 as usize].current_unit_values(unit.unit_type as u16);
    let merged = merged_values(&team_values, unit);

    let best_values = if merged == team_values {
        // The unit shares the team row (`best_values = team_values`): the mark and
        // the version of the row are kept, the row is only marked as in use.
        let mut shared = merged;
        shared.mark_as_in_use();
        shared
    } else {
        // A unique unit version: `SetVersion(base_values->GetVersion() + 1)`.
        let mut unique = merged;
        unique.version = unit.base_values.version.wrapping_add(1);
        unique.mark_as_in_use();
        unique
    };

    let new_hits = i32::from(unit.hits) + best_values.get_attribute(ATTRIB_HITS)
        - unit.base_values.get_attribute(ATTRIB_HITS);
    unit.hits = new_hits.min(i32::from(u16::MAX)) as u16;

    check_if_destroyed(unit);

    let old = unit.clone();
    unit.base_values = best_values;

    state.write_unit(unit_id, unit.clone());
    state.update_map_status(unit_id, true);
    state.update_map_status_unit(&old, false);
}

/// The merged values row of [`upgrade_unit`] (`UnitInfo::UpgradeInt`): the better
/// value of the unit row and the team row, attribute by attribute.
fn merged_values(
    team_values: &crate::unit_values::UnitValues,
    unit: &UnitInfo,
) -> crate::unit_values::UnitValues {
    let mut best_values = *team_values;

    for attribute in crate::unit_values::ATTRIB_ATTACK..crate::unit_values::ATTRIB_COUNT {
        let current_value = unit.base_values.get_attribute(attribute);
        let team_value = team_values.get_attribute(attribute);

        if attribute == ATTRIB_TURNS {
            best_values.set_attribute(attribute, current_value.min(team_value).max(1));
        } else {
            best_values.set_attribute(attribute, current_value.max(team_value));
        }
    }

    best_values
}

/// `UnitsManager_ProcessOrderReload` (`units_manager.cpp:3130`) +
/// `UnitInfo::Reload` (`unitinfo.cpp:4301`).
pub(crate) fn process_order_reload(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Reloading");

    let mut need_action = false;

    if let Some(complex) = ctx.unit.complex {
        let (materials, _) = crate::alloc::get_cargo_info(ctx.world, ctx.unit.team, complex);

        if materials.raw > 0 {
            need_action = true;
            crate::transfer::complex_transfer(ctx.world, ctx.unit.team, complex, -1, 0, 0);
        }
    } else if ctx.unit.storage > 0 {
        need_action = true;
        ctx.unit.storage -= 1;
    }

    if need_action {
        if let Some(parent_id) = ctx.unit.parent_unit {
            if let Some(mut parent) = ctx.other(parent_id) {
                parent.ammo = parent.base_values.get_attribute(ATTRIB_AMMO) as u8;
                ctx.world.write_unit(parent_id, parent);
            }
        }
    }

    ctx.restore_orders();
}

/// `UnitsManager_ProcessOrderTransfer` (`units_manager.cpp:3136`) +
/// `UnitInfo::ProcessTransfer` (`unitinfo.cpp:5294`).
pub(crate) fn process_order_transfer(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Tranferring");

    // Transfer of materials/fuel/gold between the unit and the parent: the sign of
    // `transfer_cargo` sets the direction, `ProcessTransfer` itself calls
    // `RestoreOrders`. `ctx.commit()` at the end writes the `ctx.unit` snapshot, so
    // we re-read the unit after the processor — otherwise the `storage`/order changes
    // would be overwritten by the stale copy.
    crate::transfer::process_transfer(ctx.world, ctx.id);

    if let Some(unit) = ctx.world.unit(ctx.id) {
        ctx.unit = unit.clone();
    }
}

/// `UnitsManager_ProcessOrderHaltBuilding` (`units_manager.cpp:3142`).
pub(crate) fn process_order_halt_building(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::BuildCancel {
        ai_task_flag(ctx.world, "Build halting");
        // C++ `CancelBuilding` (`unitinfo.cpp:4284-4285`), CONSTRCT branch: the tape
        // drive-back target is the builder's own cell (an engineer keeps `move_to`).
        let constructor_cancel =
            ctx.unit.unit_type == UnitType::Constructor && ctx.unit.is_mobile();

        if constructor_cancel {
            ctx.data.move_to = ctx.unit.grid;
        }

        cancel_building(&mut ctx.unit);
        // See `ProcessOrderBuild`: the port does not move the builder onto the site,
        // so utilities are removed from `target_grid`, not from `grid`;
        // the flag set — as in `CancelBuilding` (`true, false, false, false`).
        // The constructor's site is removed after its tape drive-back
        // (`PositionInTape` LEAVE, `unit_order::tape`).
        if !constructor_cancel {
            access::destroy_utilities(ctx.world, ctx.unit.target_grid, true, false, false, false);
        }
    }
}

/// `UnitsManager_ProcessOrderAwaitScaling` (`units_manager.cpp:3150`).
pub(crate) fn process_order_await_scaling(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Scaling");
    refresh_screen(&ctx.unit);

    if ctx.unit.prior_orders == UnitOrder::AwaitDisableUnit
        || ctx.unit.prior_orders == UnitOrder::AwaitStealUnit
    {
        ctx.world.combat_effects_active = true;
    }

    match ctx.unit.state {
        UnitOrderState::Expand => {
            if ctx.unit.scaler_adjust != 0 {
                ctx.unit.scaler_adjust -= 1;
            } else {
                ctx.unit.scaler_adjust = 0;
                ctx.restore_orders();

                // The prior order of the unit is `AWAIT_SCALING` itself — a new order
                // arrived during the growth and `NewOrderWhileScaling` reset
                // `scaler_adjust` to 0 (`units_manager.cpp:2529`), so `RestoreOrders`
                // returns to the same animation. The animation is over; parking the
                // unit in `AWAIT` is the only state it can leave through, and without
                // it the turn-close drain (`Access_AreTaskEventsPending` counts
                // `ORDER_AWAIT_SCALING`) never settles.
                if ctx.unit.orders == UnitOrder::AwaitScaling {
                    ctx.unit.orders = UnitOrder::Await;
                    ctx.unit.state = UnitOrderState::ExecutingOrder;
                    ctx.unit.prior_orders = UnitOrder::Await;
                    ctx.unit.prior_state = UnitOrderState::ExecutingOrder;
                }

                // `UnitsManager_UpdateConnectors(unit)` (`units_manager.cpp:3166`):
                // the building took the final order and becomes a complex
                // member (merging via connectors).
                ctx.sync_to_world();
                crate::complex::update_connectors(ctx.world, ctx.id);
                ctx.sync_from_world();
                schedule_delayed_tasks(ctx.world, ctx.id, true);
            }
        }
        UnitOrderState::Shrink => {
            if ctx.unit.scaler_adjust == 4 {
                finish_unit_scaling_in(ctx.world, &mut ctx.unit);
            } else {
                ctx.unit.scaler_adjust = ctx.unit.scaler_adjust.wrapping_add(1);
            }
        }
        _ => {}
    }
}

/// `UnitsManager_ProcessOrderAwaitTapePositioning` (`units_manager.cpp:3187`).
pub(crate) fn process_order_await_tape_positioning(ctx: &mut OrderContext<'_>) {
    let move_to = ctx.data.move_to;
    position_in_tape(ctx.world, &mut ctx.unit, move_to);
}

/// `UnitsManager_ProcessOrderAwaitDisableStealUnit`
/// (`units_manager.cpp:3189`).
pub(crate) fn process_order_await_disable_steal_unit(ctx: &mut OrderContext<'_>) {
    ctx.world.combat_effects_active = true;
    ai_task_flag(ctx.world, "Disable/Steal");

    match ctx.unit.state {
        UnitOrderState::Init => {
            ctx.unit.state = UnitOrderState::InProgress;
            ctx.scale(UnitOrderState::Shrink);
        }
        UnitOrderState::ExecutingOrder => {
            if combat::attempt_stealth_action(ctx.world, &mut ctx.unit) {
                if ctx.unit.orders == UnitOrder::AwaitStealUnit {
                    if let Some(parent) = ctx.unit.parent_unit {
                        combat::capture_unit(ctx.world, ctx.id, parent);
                    }
                } else if let Some(parent) = ctx.unit.parent_unit {
                    combat::disable_unit(ctx.world, ctx.id, parent);
                }
            }

            ctx.unit.orders = UnitOrder::Await;
        }
        UnitOrderState::InProgress => {
            if let Some(parent_id) = ctx.unit.parent_unit {
                // `UnitInfo::ShakeSabotage` (`unitinfo.cpp:4680`): the shake
                // counter 0..15; the full cycle returns the target to its initial
                // state, then the saboteur "expands".
                if let Some(mut parent) = ctx.other(parent_id) {
                    parent.shake_effect_state = parent.shake_effect_state.wrapping_add(1) & 0x0F;
                    ctx.world.write_unit(parent_id, parent);
                }

                let parent_shaking = ctx
                    .other(parent_id)
                    .map(|parent| parent.shake_effect_state != 0)
                    .unwrap_or(false);

                if !parent_shaking {
                    ctx.unit.state = UnitOrderState::ExecutingOrder;
                    ctx.scale(UnitOrderState::Expand);
                }
            } else {
                ctx.unit.state = UnitOrderState::ExecutingOrder;
            }
        }
        _ => {}
    }
}

/// `UnitsManager_AttemptStealthAction` — a thin wrapper over
/// [`combat::attempt_stealth_action`] (see the call in the order processor).
#[allow(dead_code)]
pub(crate) fn attempt_stealth_action(ctx: &mut OrderContext<'_>) -> bool {
    combat::attempt_stealth_action(ctx.world, &mut ctx.unit)
}

/// `UnitsManager_ProcessOrderDisable` (`units_manager.cpp:3226`).
pub(crate) fn process_order_disable(ctx: &mut OrderContext<'_>) {
    // `unit->Animate()` — UI; the state does not change while disable turns
    // are passing (`UpdateProduction` decrements `disabled_turns_remaining`).
    animate(&ctx.unit);
}

/// `UnitsManager_ProcessOrderLayMine` (`units_manager.cpp:3234`).
pub(crate) fn process_order_lay_mine(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "lay mines");

    match ctx.unit.state {
        UnitOrderState::Inactive => {
            ctx.unit.laying_state = 0;
        }
        UnitOrderState::PlacingMines => {
            ctx.unit.laying_state = 2;
            place_mine(ctx.world, &mut ctx.unit);
        }
        UnitOrderState::RemovingMines => {
            ctx.unit.laying_state = 1;
            pick_up_mine(ctx.world, &mut ctx.unit);
        }
        _ => {}
    }

    ctx.restore_orders();
    schedule_delayed_tasks(ctx.world, ctx.id, true);
}

/// `UnitInfo::PlaceMine` (`unitinfo.cpp:4500`).
pub(crate) fn place_mine(state: &mut GameState, unit: &mut UnitInfo) {
    if (unit.unit_type != UnitType::MineLayer && unit.unit_type != UnitType::SeaMineLayer)
        || unit.storage <= 0
    {
        return;
    }

    let mine_type = if unit.unit_type == UnitType::SeaMineLayer {
        UnitType::SeaMine
    } else {
        UnitType::LandMine
    };

    if state
        .units_at(unit.grid)
        .iter()
        .filter_map(|id| state.unit(*id))
        .any(|other| other.unit_type == mine_type)
    {
        return;
    }

    let flags = access::unit_type_flags(mine_type);
    if let Some(mine) = state.spawn_unit(mine_type, unit.team, unit.grid, flags) {
        // The mine is visible to all surveyor-unit teams in 3×3 (`SpotByTeam`).
        let mut surveyor_teams = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let grid = Point::new(unit.grid.x + dx, unit.grid.y + dy);
                for id in state.units_at(grid) {
                    if let Some(other) = state.unit(*id) {
                        if other.unit_type == UnitType::Surveyor
                            && !surveyor_teams.contains(&other.team)
                        {
                            surveyor_teams.push(other.team);
                        }
                    }
                }
            }
        }
        for team in surveyor_teams {
            combat::spot_unit(state, mine, team);
        }
    }

    unit.storage = unit.storage.wrapping_sub(1);
    if unit.storage == 0 {
        unit.laying_state = 0;
    }
}

/// `UnitInfo::PickUpMine` (`unitinfo.cpp:4559`).
pub(crate) fn pick_up_mine(state: &mut GameState, unit: &mut UnitInfo) {
    if unit.unit_type != UnitType::MineLayer && unit.unit_type != UnitType::SeaMineLayer {
        return;
    }

    let storage_limit = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_STORAGE);
    if i32::from(unit.storage) >= storage_limit {
        return;
    }

    let mine_type = if unit.unit_type == UnitType::SeaMineLayer {
        UnitType::SeaMine
    } else {
        UnitType::LandMine
    };

    let mine = state.units_at(unit.grid).iter().copied().find(|id| {
        state
            .unit(*id)
            .map(|other| other.unit_type == mine_type)
            .unwrap_or(false)
    });

    if let Some(mine) = mine {
        state.destroy_unit(mine);
        unit.storage = unit.storage.wrapping_add(1);
        if i32::from(unit.storage) == storage_limit {
            unit.laying_state = 0;
        }
    }
}

/// `UnitsManager_ProcessOrder` (`units_manager.cpp:3257`) — dispatcher of 32
/// orders.
///
/// The mappings are preserved verbatim, including `ORDER_MOVE_TO_UNIT`/`_TO_ATTACK` →
/// `ProcessOrderMove` and `ORDER_HALT_BUILDING_2` → `ProcessOrderHaltBuilding`.
/// `ORDER_17` (0x12) has no `switch` branch in C++ — also unhandled.
///
/// `ORDER_STATE_10` (0xA) and `ORDER_STATE_21` (0x15) are declared in
/// `enums.hpp`, but the C++ port never uses them, so there are no branches for them
/// (a full match, not an omission).
pub(crate) fn process_order(state: &mut GameState, id: UnitId) {
    let Some(unit) = state.unit(id).cloned() else {
        return;
    };
    let data = state.order_data(id);
    let mut ctx = OrderContext {
        world: state,
        id,
        unit,
        data,
    };

    // Header of `UnitsManager_ProcessOrder`.
    if ctx.unit.shake_effect_state != 0 && !access::is_engaged_by_infiltrator(ctx.world, &ctx.unit)
    {
        // The infiltrator that shook the unit died or left stealth.
        ctx.unit.shake_effect_state = 0;
    }

    if ctx.unit.flags & SPINNING_TURRET != 0 && ctx.unit.orders != UnitOrder::Disable {
        // `SpinningTurretAdvanceAnimation` — UI.
    }

    if ctx.unit.flags & MISSILE_UNIT != 0 || ctx.unit.state == UnitOrderState::Destroy {
        ctx.world.orders_pending = true;
        ctx.world.combat_effects_active = true;
    }

    match ctx.unit.orders {
        UnitOrder::Await => process_order_await(&mut ctx),
        UnitOrder::Transform => process_order_transform(&mut ctx),
        UnitOrder::Move => process_order_move(&mut ctx),
        UnitOrder::Fire => process_order_fire(&mut ctx),
        UnitOrder::Build => process_order_build(&mut ctx),
        UnitOrder::Activate => process_order_activate(&mut ctx),
        UnitOrder::NewAllocate => process_order_new_allocate(&mut ctx),
        UnitOrder::PowerOn => process_order_power_on(&mut ctx),
        UnitOrder::PowerOff => process_order_power_off(&mut ctx),
        UnitOrder::Explode => process_order_explode(&mut ctx),
        UnitOrder::Unload => process_order_unload(&mut ctx),
        UnitOrder::Clear => process_order_clear(&mut ctx),
        UnitOrder::Sentry => process_order_sentry(&mut ctx),
        UnitOrder::Land => process_order_land(&mut ctx),
        UnitOrder::TakeOff => process_order_take_off(&mut ctx),
        UnitOrder::Load => process_order_load(&mut ctx),
        UnitOrder::Idle => process_order_idle(&mut ctx),
        UnitOrder::Repair => process_order_repair(&mut ctx),
        // `ORDER_17`: no branch in the C++ port (unused slot).
        UnitOrder::Order17 => {}
        UnitOrder::Reload => process_order_reload(&mut ctx),
        UnitOrder::Transfer => process_order_transfer(&mut ctx),
        UnitOrder::HaltBuilding => process_order_halt_building(&mut ctx),
        UnitOrder::AwaitScaling => process_order_await_scaling(&mut ctx),
        UnitOrder::AwaitTapePositioning => process_order_await_tape_positioning(&mut ctx),
        UnitOrder::AwaitStealUnit | UnitOrder::AwaitDisableUnit => {
            process_order_await_disable_steal_unit(&mut ctx)
        }
        UnitOrder::Disable => process_order_disable(&mut ctx),
        UnitOrder::MoveToUnit => process_order_move(&mut ctx),
        UnitOrder::Upgrade => process_order_upgrade(&mut ctx),
        UnitOrder::LayMine => process_order_lay_mine(&mut ctx),
        UnitOrder::MoveToAttack => process_order_move(&mut ctx),
        UnitOrder::HaltBuilding2 => process_order_halt_building(&mut ctx),
    }

    ctx.commit();
}

#[cfg(test)]
#[path = "orders_shop_tests.rs"]
mod tests;
