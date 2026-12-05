//! Packets 38 and 41: movement paths and the move-finished report.
//!
//! Split from `wire::command` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Packet 38 — movement with a path
// ---------------------------------------------------------------------------

pub(crate) fn read_packet_38(r: &mut Reader<'_>) -> WireResult<Command> {
    let unit = read_unit(r)?;
    let order = read_order(r, "order")?;
    let state = read_order_state(r)?;
    let grid = read_point(r)?;
    let move_to = read_point(r)?;
    let group_speed = r.read_u16()?;
    let steps_count = r.read_u16()? as usize;

    let path = if steps_count == 0 {
        None
    } else if steps_count == 1 && r.remaining() == 18 {
        // Air path: the receiver disambiguates by unit flag, the wire has no
        // explicit discriminator. Eighteen bytes of tail is unambiguous.
        Some(MovePathData::Air {
            end_x: r.read_i16()?,
            end_y: r.read_i16()?,
            distance_x: r.read_i32()?,
            distance_y: r.read_i32()?,
            euclidean_distance: r.read_i16()?,
            speed: r.read_u16()?,
            move_fraction: r.read_u8()?,
            max_velocity: r.read_u8()?,
        })
    } else {
        if steps_count > MAX_VECTOR_LEN {
            return Err(WireError::VectorTooLong {
                len: steps_count,
                max: MAX_VECTOR_LEN,
            });
        }
        let mut steps = Vec::with_capacity(steps_count);
        for _ in 0..steps_count {
            steps.push(PathStep::new(r.read_i8()?, r.read_i8()?));
        }
        Some(MovePathData::Ground(steps))
    };

    Ok(Command::Move(Packet38Move {
        unit,
        order,
        state,
        grid,
        move_to,
        group_speed,
        path,
    }))
}

pub(crate) fn write_packet_38(w: &mut Writer, packet: &Packet38Move) -> WireResult<()> {
    w.write_u16(packet.unit.0);
    w.write_u8(packet.order as u8);
    w.write_u8(packet.state as u8);
    write_point(w, packet.grid);
    write_point(w, packet.move_to);
    w.write_u16(packet.group_speed);

    match &packet.path {
        None => w.write_u16(0),
        Some(MovePathData::Ground(steps)) => {
            if steps.len() > MAX_VECTOR_LEN || steps.len() > u16::MAX as usize {
                return Err(WireError::VectorTooLong {
                    len: steps.len(),
                    max: MAX_VECTOR_LEN,
                });
            }
            w.write_u16(steps.len() as u16);
            for step in steps {
                w.write_i8(step.x);
                w.write_i8(step.y);
            }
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
            w.write_u16(1);
            w.write_i16(*end_x);
            w.write_i16(*end_y);
            w.write_i32(*distance_x);
            w.write_i32(*distance_y);
            w.write_i16(*euclidean_distance);
            w.write_u16(*speed);
            w.write_u8(*move_fraction);
            w.write_u8(*max_velocity);
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Packet 41 — movement finished
// ---------------------------------------------------------------------------

/// Bytes after `type, unit_id, mode` in the full protocol form.
const PACKET_41_TAIL: usize = 10;

pub(crate) fn read_packet_41(r: &mut Reader<'_>) -> WireResult<Command> {
    let unit = read_unit(r)?;
    let mode = r.read_bool()?;

    // Upstream `origins/max-cpp-port` sends only `unit_id, mode` (short form); the
    // fork (`src/remote.cpp`) and docs/protocol.md send the full form.
    if r.remaining() == 0 {
        return Ok(Command::MoveFinished(Packet41MoveFinished::port_form(
            unit, mode,
        )));
    }
    if r.remaining() != PACKET_41_TAIL {
        return Err(WireError::TrailingBytes(r.remaining()));
    }

    Ok(Command::MoveFinished(Packet41MoveFinished {
        unit,
        mode,
        grid: Some(read_point(r)?),
        speed: Some(r.read_u16()?),
        group_speed: Some(r.read_u16()?),
        shots: Some(r.read_u8()?),
        move_fraction: Some(r.read_u8()?),
    }))
}

pub(crate) fn write_packet_41(w: &mut Writer, packet: &Packet41MoveFinished) -> WireResult<()> {
    w.write_u16(packet.unit.0);
    w.write_bool(packet.mode);

    let fields = (
        packet.grid,
        packet.speed,
        packet.group_speed,
        packet.shots,
        packet.move_fraction,
    );
    let set = [
        fields.0.is_some(),
        fields.1.is_some(),
        fields.2.is_some(),
        fields.3.is_some(),
        fields.4.is_some(),
    ];
    if set.iter().all(|value| !value) {
        return Ok(());
    }
    if !set.iter().all(|value| *value) {
        return Err(WireError::PartialFields {
            packet: "41 (move finished)",
        });
    }

    let (Some(grid), Some(speed), Some(group_speed), Some(shots), Some(move_fraction)) =
        (fields.0, fields.1, fields.2, fields.3, fields.4)
    else {
        return Err(WireError::PartialFields {
            packet: "41 (move finished)",
        });
    };

    write_point(w, grid);
    w.write_u16(speed);
    w.write_u16(group_speed);
    w.write_u8(shots);
    w.write_u8(move_fraction);
    Ok(())
}
