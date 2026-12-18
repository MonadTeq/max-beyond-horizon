//! Order, movement and stop packets (08/38/41/50).
//! Split from `events` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// 08 — order to a unit
// ---------------------------------------------------------------------------

/// `(unit_type, site)` of a packet 08 that starts a construction
/// (`ORDER_BUILD`/`ORDER_STATE_INIT`, the `P4` level with the build queue).
///
/// `None` — the packet is not a `Build` order in its `INIT` state, or it carries
/// no build queue (a factory queueing a unit is a `Build` order too, but the
/// stationary builder branch of `StartBuilding` uses no site).
pub(crate) fn build_order_site(payload: &OrderPayload) -> Option<(UnitType, Point)> {
    let OrderPayload::P4(p4) = payload else {
        return None;
    };

    if p4.p3.p2.p1.order != UnitOrder::Build || p4.p3.p2.p1.state != UnitOrderState::Init {
        return None;
    }

    let unit_type = *p4.build_list.first()?;

    Some((unit_type, p4.p3.move_to))
}

pub(crate) fn apply_packet_08(state: &mut GameState, packet: &Packet08Order) -> ApplyOutcome {
    let Some(mut unit) = state.unit(packet.unit).cloned() else {
        return ApplyOutcome::UnknownUnit;
    };

    // Oracle invariant: a mobile builder raises the site on the cell (or the 2×2
    // corner) it stands on. `UnitInfo::StartBuilding` deploys the tape/cones at
    // `move_to` (`DeployConstructionSiteUtilities`, `unitinfo.cpp:3816-3827`) and
    // the constructor only slides **inside** the tape afterwards
    // (`PositionInTape`, `units_manager.cpp:3187`); it never walks to a site placed
    // somewhere else. The player's `GameManager_PathBuild` picks the anchor around
    // the builder (`game_manager.cpp:4566-4598`) and the AI walks the builder onto
    // the site before `BeginBuilding` issues `BuildOrder()`
    // (`TaskCreateBuilding::Execute`, `taskcreatebuilding.cpp:735-...`,
    // `:227-236`). An external order source (a driver's `08/P4`) may name any cell:
    // such an order is refused here — the builder keeps its current order and the
    // source re-plans — instead of raising a tape away from the builder.
    if let Some((unit_type, site)) = build_order_site(&packet.payload) {
        if crate::production::is_mobile_builder(unit.unit_type)
            && !crate::production::site_covers_builder(unit_type, unit.grid, site)
        {
            return ApplyOutcome::Unsupported;
        }
    }

    // `UnitsManager_NewOrderWhileScaling` (`units_manager.cpp:2529`): an order
    // arriving during `EXPAND` immediately calls
    // `UnitsManager_UpdateConnectors` in C++ — otherwise a building moved by an order
    // would never join the complex (the animation will not complete).
    let connectors_due =
        unit.orders == UnitOrder::AwaitScaling && unit.state == UnitOrderState::Expand;

    // `Remote_ReceiveNetPacket_08`: the preliminary `P1` pass over a copy of
    // the packet — validating orders before processor selection.
    if let Some(p1) = packet.payload.p1() {
        if !is_valid_order(p1.order) || !is_valid_order(p1.prior_order) {
            return ApplyOutcome::Malformed;
        }
        // Construction cannot be cancelled by a new order: in C++ moving the builder away from
        // an unfinished site via the map is impossible (`game_manager.cpp:5927-5931`
        // — `CURSOR_UNIT_NO_GO`), and cancellation goes only through an explicit `stop`
        // (`UnitsManager_Popup_OnClick_BuildStop` → `ORDER_BUILD`/
        // `ORDER_STATE_BUILD_CANCEL` → `UnitInfo::CancelBuilding`).
        apply_payload_p1(&mut unit, p1);
    }

    // Processor selection by the unit's *new* order (`Remote_OrderProcessors[...]`).
    let Some(order) = packet.payload.order() else {
        // `ORDER_17` (P0): empty payload, nothing to change.
        state.write_unit(packet.unit, unit);
        return ApplyOutcome::Applied;
    };

    // The processor must match the order (otherwise malformed). In C++
    // the processor is chosen by the unit's already applied order, so
    // the preliminary `P1` pass has already changed the unit by this point — as
    // here (first we write the copy, then report malformed).
    if packet.payload.level() != PayloadLevel::for_order(order) {
        state.write_unit(packet.unit, unit);
        return ApplyOutcome::Malformed;
    }

    let result = match &packet.payload {
        OrderPayload::Empty => ApplyOutcome::Applied,
        OrderPayload::P1(p1) => {
            apply_payload_p1(&mut unit, p1);
            ApplyOutcome::Applied
        }
        OrderPayload::P2(p2) => {
            apply_payload_p2(state, &mut unit, p2);
            ApplyOutcome::Applied
        }
        OrderPayload::P3(p3) => {
            apply_payload_p3(state, &mut unit, p3);
            ApplyOutcome::Applied
        }
        OrderPayload::P4(p4) => {
            apply_payload_p4(state, &mut unit, p4);
            ApplyOutcome::Applied
        }
        OrderPayload::P5(p5) => {
            apply_payload_p5(state, &mut unit, p5);
            ApplyOutcome::Applied
        }
    };

    // `MobileBuildMenu::Build` (`buildmenu.cpp:915`) clears the builder's route in the
    // same action that issues `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE`: the constructor
    // stops where it stands instead of walking on while the site is chosen (and does
    // not resume the stale route if the choice is cancelled). C++ sends packet 38 with
    // the cleared route and applies `SELECT_SITE` locally; the port sends one 08/P4
    // packet for the whole action, so the path is dropped here — on every peer.
    if unit.orders == UnitOrder::Build && unit.state == UnitOrderState::SelectSite {
        unit.path = None;
    }

    state.write_unit(packet.unit, unit);

    if connectors_due {
        crate::complex::update_connectors(state, packet.unit);
    }

    // `GameManager_SetUnitOrder` (`game_manager.cpp:4183-4185`): a boarding order
    // (`ORDER_MOVE_TO_UNIT`) breaks the group. C++ does it in the player-order
    // helper before `UnitsManager_SetNewOrder`; the port does it while applying
    // the resulting command, so **every** lockstep peer drops the group.
    if packet.payload.order() == Some(UnitOrder::MoveToUnit) {
        crate::access::clear_unit_group(state, packet.unit);
    }

    // The port places the site at order time (`DeployConstructionSiteUtilities` +
    // `PrepareConstructionSite`): C++ `StartBuilding` happens on the next tick
    // (`UnitsManager_ProcessOrderBuild`/`INIT`), but the port applies P4 immediately and
    // the slab (`LRGSLAB`/`SMLSLAB`) must appear on the confirmation frame
    // of the site — without a tick delay. `deploy_construction_site` is idempotent,
    // so `start_building` on the next tick does not place a second site.
    let deploy = state
        .unit(packet.unit)
        .filter(|unit| {
            unit.orders == UnitOrder::Build
                && unit.state == UnitOrderState::Init
                && unit.build_time > 0
                && crate::production::is_mobile_builder(unit.unit_type)
        })
        .and_then(|unit| {
            unit.build_list
                .first()
                .copied()
                .map(|head| (unit.team, head, unit.target_grid))
        });

    if let Some((team, head, site)) = deploy {
        // A fresh order replaces the builder's earlier live site (save5: the old
        // tape at (65,12) blocked the new one at (65,15)).
        crate::production::clear_abandoned_sites(state, team, packet.unit, site);
        let _ = crate::production::deploy_construction_site(state, packet.unit, head, site);
    }

    result
}

/// `Remote_OrderProcessor1_Read` (`remote.cpp:379`).
pub(crate) fn apply_payload_p1(unit: &mut UnitInfo, p1: &PayloadP1) {
    if !is_valid_order(p1.order) || !is_valid_order(p1.prior_order) {
        return;
    }

    // Reset of the unfinished scaling animation before the order change.
    unit_order::new_order_while_scaling(unit);

    unit.disabled_reaction_fire = p1.disabled_reaction_fire;
    unit.orders = p1.order;
    unit.state = p1.state;
    unit.prior_orders = p1.prior_order;
    unit.prior_state = p1.prior_state;
}

/// `Remote_OrderProcessor2_Read` (`remote.cpp:426`).
pub(crate) fn apply_payload_p2(state: &mut GameState, unit: &mut UnitInfo, p2: &PayloadP2) {
    apply_payload_p1(unit, &p2.p1);

    unit.parent_unit = p2.parent_unit;
    unit.experience = p2.experience;
    let _ = state;
}

/// `Remote_OrderProcessor3_Read` (`remote.cpp:462`).
pub(crate) fn apply_payload_p3(state: &mut GameState, unit: &mut UnitInfo, p3: &PayloadP3) {
    apply_payload_p2(state, unit, &p3.p2);

    let mut data = state.order_data(unit.id);
    data.move_to = p3.move_to;
    data.fire_on = p3.fire_on;
    // The V70 field `target_grid` mirrors `move_to` (see `OrderData`).
    unit.target_grid = p3.move_to;
    state.set_order_data(unit.id, data);

    unit.enemy_unit = p3.enemy_unit;
    unit.transfer_cargo = p3.transfer_cargo;
    unit.stealth_dice_roll = p3.stealth_dice_roll;
}

/// `Remote_OrderProcessor4_Read` (`remote.cpp:502`).
pub(crate) fn apply_payload_p4(state: &mut GameState, unit: &mut UnitInfo, p4: &PayloadP4) {
    apply_payload_p3(state, unit, &p4.p3);

    unit.repeat_build = p4.repeat_build;
    unit.build_time = p4.build_time;
    unit.build_rate = p4.build_rate;

    unit.build_list.clear();
    unit.build_list.extend_from_slice(&p4.build_list);
}

/// `Remote_OrderProcessor5_Read` (`remote.cpp:535`).
pub(crate) fn apply_payload_p5(state: &mut GameState, unit: &mut UnitInfo, p5: &PayloadP5) {
    apply_payload_p3(state, unit, &p5.p3);

    unit.total_mining = p5.total_mining;
    unit.raw_mining = p5.raw_mining;
    unit.fuel_mining = p5.fuel_mining;
    unit.gold_mining = p5.gold_mining;
}

// ---------------------------------------------------------------------------
// 38 — movement with a path
// ---------------------------------------------------------------------------

pub(crate) fn apply_packet_38(
    state: &mut GameState,
    packet: &crate::input::Packet38Move,
) -> ApplyOutcome {
    let Some(mut unit) = state.unit(packet.unit).cloned() else {
        return ApplyOutcome::UnknownUnit;
    };

    // `Remote_ReceiveNetPacket_38`: clear the old path, finish scaling,
    // then set the order/state.
    if unit.path.is_some() {
        unit.path = None;
    }

    unit_order::new_order_while_scaling(&mut unit);

    // A movement order does not cancel construction: cancellation is only an explicit `stop`
    // (`UnitInfo::CancelBuilding`), see `apply_packet_08`.

    unit.orders = packet.order;
    unit.state = packet.state;

    let mut data = state.order_data(packet.unit);
    data.move_to = packet.move_to;
    unit.target_grid = packet.move_to;
    state.set_order_data(packet.unit, data);

    unit.group_speed = packet.group_speed;

    // `grid_x/grid_y` (protocol §8.4, `Remote_RelocateUnit`): at the receiver
    // the unit stands on the owner's cell. The C++ port sends 38 without these fields,
    // so only an actual discrepancy is applied.
    if unit.grid != packet.grid {
        unit.grid = packet.grid;
        // The pixel position follows the relocated cell (`UnitInfo::SetPosition`,
        // `unitinfo.cpp:1301`), so a later explosion is drawn on the new cell.
        unit_order::update_grid_position(&mut unit);
    }

    match &packet.path {
        Some(MovePathData::Ground(steps)) if !steps.is_empty() => {
            unit.path = Some(UnitPath::Ground(GroundPath {
                end_x: packet.move_to.x,
                end_y: packet.move_to.y,
                step_index: 0,
                steps: steps.clone(),
            }));
        }
        Some(MovePathData::Air {
            end_x,
            end_y,
            distance_x,
            distance_y,
            euclidean_distance,
            speed,
            move_fraction,
            max_velocity,
        }) => {
            let angle = unit_order::paths_get_angle(
                i32::from(*end_x) - i32::from(unit.grid.x),
                i32::from(*end_y) - i32::from(unit.grid.y),
            );
            unit.path = Some(UnitPath::Air(AirPath {
                length: *euclidean_distance,
                angle: (angle & 7) as i8,
                start_x: unit.grid.x,
                start_y: unit.grid.y,
                end_x: *end_x,
                end_y: *end_y,
                step_x: *distance_x,
                step_y: *distance_y,
                delta_x: 0,
                delta_y: 0,
            }));
            unit.speed = *speed;
            unit.move_fraction = *move_fraction;
            unit.max_velocity = *max_velocity;
        }
        _ => {}
    }

    let path_is_missing = unit.path.is_none();
    let needs_path = matches!(
        unit.orders,
        UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
    ) && matches!(
        unit.state,
        UnitOrderState::Init
            | UnitOrderState::MoveInit
            | UnitOrderState::NewOrder
            | UnitOrderState::MoveGettingPath
    );

    state.write_unit(packet.unit, unit);
    state.set_order_data(packet.unit, data);

    // Packet 38 without steps (the C++ port short form): the path is requested from
    // the synchronous pathfinding instead of being built linearly (DESIGN §5.1, risk 2).
    if path_is_missing && needs_path {
        crate::pathfinding::request_path(
            state,
            packet.unit,
            crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        );
    }

    ApplyOutcome::Applied
}

/// Helper check "path without steps" (see the 38 branch).
#[allow(dead_code)]
pub(crate) fn steps_is_empty(packet: &crate::input::Packet38Move) -> bool {
    match &packet.path {
        None => true,
        Some(MovePathData::Ground(steps)) => steps.is_empty(),
        Some(MovePathData::Air { .. }) => false,
    }
}

// ---------------------------------------------------------------------------
// 41 / 50 — completion and emergency stop
// ---------------------------------------------------------------------------

pub(crate) fn apply_packet_41(
    state: &mut GameState,
    packet: &crate::input::Packet41MoveFinished,
) -> ApplyOutcome {
    let Some(mut unit) = state.unit(packet.unit).cloned() else {
        return ApplyOutcome::UnknownUnit;
    };

    // Protocol §8.4 fields (absent in the C++ port short form).
    if let Some(grid) = packet.grid {
        unit.grid = grid;
    }
    if let Some(speed) = packet.speed {
        unit.speed = speed;
    }
    if let Some(group_speed) = packet.group_speed {
        unit.group_speed = group_speed;
    }
    if let Some(shots) = packet.shots {
        // Owner item 2.1: observation-only trace of the lockstep writer.
        let shots_before = unit.shots;
        unit.shots = shots;
        crate::shots_trace::trace_shots_write(
            state,
            &unit,
            "packet41::move_finished",
            shots_before,
        );
    }
    if let Some(move_fraction) = packet.move_fraction {
        unit.move_fraction = move_fraction;
    }

    // `Remote_ReceiveNetPacket_41`: `unit->BlockedOnPathRequest(mode, true)`.
    // `MoveFinished(mode)` adds the unit to the delayed reaction list only
    // with `mode` and return fire enabled.
    unit_order::blocked_on_path_request(&mut unit, packet.mode, state.disable_fire);
    state.write_unit(packet.unit, unit);
    if packet.mode && !state.disable_fire {
        state.add_to_delayed_reaction_list(packet.unit);
    }
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_50(
    state: &mut GameState,
    packet: &crate::input::Packet50StopUnit,
) -> ApplyOutcome {
    if !state.has_unit(packet.unit) {
        return ApplyOutcome::UnknownUnit;
    }

    // `Remote_ReceiveNetPacket_50`: the event is enqueued and executed
    // in `UnitsManager_ProcessOrders`.
    state
        .unit_events
        .push(UnitEvent::EmergencyStop { unit: packet.unit });
    ApplyOutcome::Applied
}
