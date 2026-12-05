//! Packets 12/13/14/18/43/57: mission supply, seed, deploy, chat, rename and group select.
//!
//! Split from `wire::command` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// 12 / 13 / 14 / 18 / 43 — mission supply, seed, deploy, chat, rename
// ---------------------------------------------------------------------------

pub(crate) fn read_packet_12(r: &mut Reader<'_>) -> WireResult<Command> {
    let team = read_team(r)?;
    let round = r.read_u8()?;
    let start_gold = r.read_u16()?;
    let team_gold = r.read_u16()?;
    let count = r.read_vec_len()?;
    let gold_spent_on_upgrades = r.read_u32()?;
    let starting_position = read_point(r)?;
    let proximity_alert_ack = r.read_u8()?;
    let mut units = Vec::with_capacity(count);
    for _ in 0..count {
        units.push(MissionSupplyEntry {
            unit_type: read_unit_type(r)?,
            cargo: r.read_u16()?,
        });
    }
    Ok(Command::MissionSupply(Packet12MissionSupply {
        team,
        round,
        start_gold,
        team_gold,
        units,
        gold_spent_on_upgrades,
        starting_position,
        proximity_alert_ack,
    }))
}

pub(crate) fn write_packet_12(w: &mut Writer, packet: &Packet12MissionSupply) -> WireResult<()> {
    if packet.units.len() > MAX_VECTOR_LEN {
        return Err(WireError::VectorTooLong {
            len: packet.units.len(),
            max: MAX_VECTOR_LEN,
        });
    }
    write_team(w, packet.team);
    w.write_u8(packet.round);
    w.write_u16(packet.start_gold);
    w.write_u16(packet.team_gold);
    w.write_u32(packet.units.len() as u32);
    w.write_u32(packet.gold_spent_on_upgrades);
    write_point(w, packet.starting_position);
    w.write_u8(packet.proximity_alert_ack);
    for entry in &packet.units {
        w.write_u16(entry.unit_type as u16);
        w.write_u16(entry.cargo);
    }
    Ok(())
}

pub(crate) fn read_packet_13(r: &mut Reader<'_>) -> WireResult<Command> {
    let _team = read_team(r)?;
    Ok(Command::Seed(Packet13Seed {
        seed: r.read_u32()?,
    }))
}

pub(crate) fn read_packet_14(r: &mut Reader<'_>) -> WireResult<Command> {
    let team = read_team(r)?;
    let unit_type = read_unit_type(r)?;
    let x = r.read_i32()?;
    let y = r.read_i32()?;
    let grid = Point::new(
        i16::try_from(x).map_err(|_| WireError::OutOfRange {
            value: i64::from(x),
            target: "Point.x",
        })?,
        i16::try_from(y).map_err(|_| WireError::OutOfRange {
            value: i64::from(y),
            target: "Point.y",
        })?,
    );
    Ok(Command::Deploy(Packet14DeployUnit {
        team,
        unit_type,
        grid,
    }))
}

pub(crate) fn write_packet_14(w: &mut Writer, packet: &Packet14DeployUnit) -> WireResult<()> {
    write_team(w, packet.team);
    w.write_u16(packet.unit_type as u16);
    w.write_i32(i32::from(packet.grid.x));
    w.write_i32(i32::from(packet.grid.y));
    Ok(())
}

pub(crate) fn read_packet_18(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::Chat(Packet18Chat {
        sender: read_team(r)?,
        message: r.read_smart_string()?,
    }))
}

pub(crate) fn write_packet_18(w: &mut Writer, packet: &Packet18Chat) -> WireResult<()> {
    write_team(w, packet.sender);
    w.write_smart_string(&packet.message)
}

pub(crate) fn read_packet_43(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::Rename(Packet43Rename {
        unit: read_unit(r)?,
        name: r.read_smart_string()?,
    }))
}

pub(crate) fn write_packet_43(w: &mut Writer, packet: &Packet43Rename) -> WireResult<()> {
    w.write_u16(packet.unit.0);
    w.write_smart_string(&packet.name)
}

// ---------------------------------------------------------------------------
// Packet 57 — group selection (BRH extension, no oracle layout)
// ---------------------------------------------------------------------------

pub(crate) fn read_packet_57(r: &mut Reader<'_>) -> WireResult<Command> {
    let team = read_team(r)?;
    let mode = r.read_u8()?;
    let mode = GroupSelectMode::from_u8(mode).ok_or(WireError::InvalidValue {
        kind: "GroupSelectMode",
        value: u32::from(mode),
    })?;
    let unit = read_parent(r)?;
    let member = read_parent(r)?;
    let upper = read_point(r)?;
    let lower = read_point(r)?;

    Ok(Command::GroupSelect(Packet57GroupSelect {
        team,
        mode,
        unit,
        member,
        upper,
        lower,
    }))
}

pub(crate) fn write_packet_57(w: &mut Writer, packet: &Packet57GroupSelect) -> WireResult<()> {
    write_team(w, packet.team);
    w.write_u8(packet.mode as u8);
    write_parent(w, packet.unit);
    write_parent(w, packet.member);
    write_point(w, packet.upper);
    write_point(w, packet.lower);
    Ok(())
}
