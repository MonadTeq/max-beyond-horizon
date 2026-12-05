//! Packets 09/10/11/20/53: team state, unit upgrades and complex summaries.
//!
//! Split from `wire::command` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Packet 09 — team state (gold / upgrade spending / research allocation)
// ---------------------------------------------------------------------------
//
// Oracle: `Remote_SendNetPacket_09` / `Remote_ReceiveNetPacket_09`
// (`remote.cpp:2067/2088`). The research array is written as its raw in-memory
// struct bytes: 8 × { i32 level, i32 turns, i32 allocation } = 96 bytes.

pub(crate) fn read_packet_09(r: &mut Reader<'_>) -> WireResult<Command> {
    let team = read_team(r)?;
    let gold = r.read_u32()?;
    let gold_spent_on_upgrades = r.read_u32()?;

    let mut research = [ResearchTopicInfo::default(); RESEARCH_TOPIC_COUNT];
    for topic in &mut research {
        *topic = ResearchTopicInfo {
            research_level: r.read_i32()? as u32,
            turns_to_complete: r.read_i32()? as u32,
            allocation: r.read_i32()? as u32,
        };
    }

    let name = r.read_smart_string()?;

    Ok(Command::TeamState(Packet09TeamState {
        team,
        gold,
        gold_spent_on_upgrades,
        research,
        name,
    }))
}

pub(crate) fn write_packet_09(w: &mut Writer, packet: &Packet09TeamState) -> WireResult<()> {
    write_team(w, packet.team);
    w.write_u32(packet.gold);
    w.write_u32(packet.gold_spent_on_upgrades);
    for topic in &packet.research {
        w.write_i32(topic.research_level as i32);
        w.write_i32(topic.turns_to_complete as i32);
        w.write_i32(topic.allocation as i32);
    }
    w.write_smart_string(&packet.name)
}

// ---------------------------------------------------------------------------
// 10 / 20 / 11 / 53 — upgrades and complexes
// ---------------------------------------------------------------------------

pub(crate) fn read_packet_10(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::UpgradeUnitType(Packet10UpgradeUnitType {
        team: read_team(r)?,
        unit_type: read_unit_type(r)?,
        values: read_values13(r)?,
    }))
}

pub(crate) fn read_packet_20(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::UpgradeUnit(Packet20UpgradeUnit {
        unit: read_unit(r)?,
        values: read_values13(r)?,
    }))
}

pub(crate) fn read_packet_11(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::ComplexOrder(Packet11ComplexOrder {
        team: read_team(r)?,
        complex_id: r.read_u16()?,
        raw: r.read_i16()?,
        fuel: r.read_i16()?,
        gold: r.read_i16()?,
        power: r.read_i16()?,
        workers: r.read_i16()?,
        buildings: r.read_i16()?,
    }))
}

pub(crate) fn read_packet_53(r: &mut Reader<'_>) -> WireResult<Command> {
    let team = read_team(r)?;
    let turn = r.read_i32()?;
    let count = r.read_u16()? as usize;
    if count > MAX_VECTOR_LEN {
        return Err(WireError::VectorTooLong {
            len: count,
            max: MAX_VECTOR_LEN,
        });
    }
    let mut complexes = Vec::with_capacity(count);
    for _ in 0..count {
        complexes.push(ComplexSummaryEntry {
            complex_id: r.read_u16()?,
            values: [
                r.read_i16()?,
                r.read_i16()?,
                r.read_i16()?,
                r.read_i16()?,
                r.read_i16()?,
                r.read_i16()?,
            ],
        });
    }
    Ok(Command::ComplexSummary(Packet53ComplexSummary {
        team,
        turn,
        complexes,
    }))
}
