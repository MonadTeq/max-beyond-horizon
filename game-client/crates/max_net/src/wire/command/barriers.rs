//! Packets 00/01/06/45/50/52: turn and frame barriers, CRC, stop and end turn.
//!
//! Split from `wire::command` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// 00 / 01 / 06 / 45 / 50 / 52 — barriers and stops
// ---------------------------------------------------------------------------

pub(crate) fn read_packet_00(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::TurnBarrier(Packet00TurnBarrier {
        team: read_team(r)?,
        counter: r.read_u8()?,
    }))
}

pub(crate) fn read_packet_01(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::FrameBarrier(Packet01FrameBarrier {
        team: read_team(r)?,
        counter: r.read_u8()?,
    }))
}

pub(crate) fn read_packet_06(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::FinishedTurn(Packet06FinishedTurn {
        team: read_team(r)?,
    }))
}

pub(crate) fn read_packet_45(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::CrcBarrier(Packet45CrcBarrier {
        team: read_team(r)?,
        next_turn_index: r.read_u8()?,
        crc16: r.read_u16()?,
    }))
}

pub(crate) fn read_packet_50(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::Stop(Packet50StopUnit {
        unit: read_unit(r)?,
    }))
}

pub(crate) fn read_packet_52(r: &mut Reader<'_>) -> WireResult<Command> {
    Ok(Command::EndTurnBarrier(Packet52EndTurnBarrier {
        team: read_team(r)?,
        counter: r.read_u8()?,
    }))
}
