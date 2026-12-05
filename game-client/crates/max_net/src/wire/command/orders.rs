//! Packet 08: the unit-order processor payloads (P0–P5).
//!
//! Split from `wire::command` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Packet 08 — unit order
// ---------------------------------------------------------------------------

fn write_p1(w: &mut Writer, p1: &PayloadP1) {
    w.write_u8(p1.order as u8);
    w.write_u8(p1.state as u8);
    w.write_u8(p1.prior_order as u8);
    w.write_u8(p1.prior_state as u8);
    w.write_bool(p1.disabled_reaction_fire);
}

fn write_p2(w: &mut Writer, p2: &PayloadP2) {
    write_p1(w, &p2.p1);
    write_parent(w, p2.parent_unit);
    w.write_i16(p2.experience);
}

fn write_p3(w: &mut Writer, p3: &PayloadP3) {
    write_p2(w, &p3.p2);
    write_point(w, p3.move_to);
    write_point(w, p3.fire_on);
    write_parent(w, p3.enemy_unit);
    w.write_i16(p3.transfer_cargo);
    w.write_u8(p3.stealth_dice_roll);
}

fn write_p4(w: &mut Writer, p4: &PayloadP4) -> WireResult<()> {
    if p4.build_list.len() > MAX_VECTOR_LEN {
        return Err(WireError::VectorTooLong {
            len: p4.build_list.len(),
            max: MAX_VECTOR_LEN,
        });
    }
    write_p3(w, &p4.p3);
    w.write_bool(p4.repeat_build);
    w.write_u8(p4.build_time);
    w.write_u16(p4.build_rate);
    w.write_u32(p4.build_list.len() as u32);
    for unit_type in &p4.build_list {
        w.write_u16(*unit_type as u16);
    }
    Ok(())
}

fn write_p5(w: &mut Writer, p5: &PayloadP5) {
    write_p3(w, &p5.p3);
    w.write_u8(p5.total_mining);
    w.write_u8(p5.raw_mining);
    w.write_u8(p5.fuel_mining);
    w.write_u8(p5.gold_mining);
}

/// Reads the processor payload whose shape is selected by the order byte.
///
/// Mirrors `Remote_OrderProcessors[unit->GetOrder()]` selection: the first
/// payload field is the new order, and the processor level decides how many
/// further fields follow (`PayloadLevel::for_order`).
fn read_order_payload(r: &mut Reader<'_>) -> WireResult<OrderPayload> {
    let order = read_order(r, "order")?;
    let level = PayloadLevel::for_order(order);

    // P0 (`ORDER_17`) has an empty payload: no state/prior/disabled bytes.
    if level == PayloadLevel::Empty {
        return Ok(OrderPayload::Empty);
    }

    let state = read_order_state(r)?;
    let prior_order = read_order(r, "prior_order")?;
    let prior_state = read_order_state(r)?;
    let disabled_reaction_fire = r.read_bool()?;
    let p1 = PayloadP1 {
        order,
        state,
        prior_order,
        prior_state,
        disabled_reaction_fire,
    };

    match level {
        // Handled above; included for exhaustiveness.
        PayloadLevel::Empty => Ok(OrderPayload::Empty),
        PayloadLevel::P1 => Ok(OrderPayload::P1(p1)),
        PayloadLevel::P2 => Ok(OrderPayload::P2(PayloadP2 {
            p1,
            parent_unit: read_parent(r)?,
            experience: r.read_i16()?,
        })),
        PayloadLevel::P3 => {
            let p2 = PayloadP2 {
                p1,
                parent_unit: read_parent(r)?,
                experience: r.read_i16()?,
            };
            Ok(OrderPayload::P3(read_p3_tail(r, p2)?))
        }
        PayloadLevel::P4 => {
            let p2 = PayloadP2 {
                p1,
                parent_unit: read_parent(r)?,
                experience: r.read_i16()?,
            };
            let p3 = read_p3_tail(r, p2)?;
            let repeat_build = r.read_bool()?;
            let build_time = r.read_u8()?;
            let build_rate = r.read_u16()?;
            let count = r.read_vec_len()?;
            let mut build_list = Vec::with_capacity(count);
            for _ in 0..count {
                build_list.push(read_unit_type(r)?);
            }
            Ok(OrderPayload::P4(PayloadP4 {
                p3,
                repeat_build,
                build_time,
                build_rate,
                build_list,
            }))
        }
        PayloadLevel::P5 => {
            let p2 = PayloadP2 {
                p1,
                parent_unit: read_parent(r)?,
                experience: r.read_i16()?,
            };
            let p3 = read_p3_tail(r, p2)?;
            Ok(OrderPayload::P5(PayloadP5 {
                p3,
                total_mining: r.read_u8()?,
                raw_mining: r.read_u8()?,
                fuel_mining: r.read_u8()?,
                gold_mining: r.read_u8()?,
            }))
        }
    }
}

/// Reads the P3-only tail (`move_to`, `fire_on`, `enemy`, `transfer`,
/// `stealth`) around an already-decoded `P2`.
fn read_p3_tail(r: &mut Reader<'_>, p2: PayloadP2) -> WireResult<PayloadP3> {
    Ok(PayloadP3 {
        p2,
        move_to: read_point(r)?,
        fire_on: read_point(r)?,
        enemy_unit: read_parent(r)?,
        transfer_cargo: r.read_i16()?,
        stealth_dice_roll: r.read_u8()?,
    })
}

fn write_order_payload(w: &mut Writer, payload: &OrderPayload) -> WireResult<()> {
    match payload {
        OrderPayload::Empty => w.write_u8(UnitOrder::Order17 as u8),
        OrderPayload::P1(p1) => write_p1(w, p1),
        OrderPayload::P2(p2) => write_p2(w, p2),
        OrderPayload::P3(p3) => write_p3(w, p3),
        OrderPayload::P4(p4) => write_p4(w, p4)?,
        OrderPayload::P5(p5) => write_p5(w, p5),
    }
    Ok(())
}

pub(crate) fn read_packet_08(r: &mut Reader<'_>) -> WireResult<Command> {
    let unit = read_unit(r)?;
    let payload = read_order_payload(r)?;
    Ok(Command::Order(Packet08Order { unit, payload }))
}

pub(crate) fn write_packet_08(w: &mut Writer, packet: &Packet08Order) -> WireResult<()> {
    w.write_u16(packet.unit.0);
    write_order_payload(w, &packet.payload)
}
