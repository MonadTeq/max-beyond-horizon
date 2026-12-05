//! Codecs for the in-game APPL commands (`docs/protocol.md` §8.4).
//!
//! The DTOs are [`max_types::input`] types: the protocol model already exists
//! there and is what [`max_core::events::apply_command`] consumes, so the wire
//! layer is a pure byte ⇄ `Command` mapping (no duplicate packet structs).
//!
//! Layouts were cross-checked against the headless server (`src/remote.cpp`,
//! `Remote_SendNetPacket_*` / `Remote_ReceiveNetPacket_*`). The fork's `src/`
//! carries the same richer layouts as `docs/protocol.md` (grid in 38, round in
//! 12, full form of 41), while the upstream `origins/max-cpp-port/` snapshot still has
//! shorter forms; both forms of 41 are accepted on decode.

use max_types::enums::{UnitOrder, UnitOrderState, UnitType};
use max_types::geo::{PathStep, Point};
use max_types::input::{
    Command, ComplexSummaryEntry, GroupSelectMode, MissionSupplyEntry, MovePathData, OrderPayload,
    Packet00TurnBarrier, Packet01FrameBarrier, Packet06FinishedTurn, Packet08Order,
    Packet09TeamState, Packet10UpgradeUnitType, Packet11ComplexOrder, Packet12MissionSupply,
    Packet13Seed, Packet14DeployUnit, Packet18Chat, Packet20UpgradeUnit, Packet38Move,
    Packet41MoveFinished, Packet43Rename, Packet45CrcBarrier, Packet50StopUnit,
    Packet52EndTurnBarrier, Packet53ComplexSummary, Packet57GroupSelect, PayloadLevel, PayloadP1,
    PayloadP2, PayloadP3, PayloadP4, PayloadP5, UPGRADE_VALUE_COUNT,
};
use max_types::team::{ResearchTopicInfo, TeamId};
use max_types::unit::UnitId;

use super::reader::{Reader, WireError, WireResult, Writer, MAX_VECTOR_LEN};

/// Number of research topics in packet 09 (C++ `RESEARCH_TOPIC_COUNT`).
const RESEARCH_TOPIC_COUNT: usize = max_types::enums::RESEARCH_TOPIC_COUNT;

/// Reads a `u16` team index into [`TeamId`].
fn read_team(r: &mut Reader<'_>) -> WireResult<TeamId> {
    let raw = r.read_u16()?;
    Ok(TeamId(raw as u8))
}

fn write_team(w: &mut Writer, team: TeamId) {
    w.write_u16(u16::from(team.0));
}

fn read_unit(r: &mut Reader<'_>) -> WireResult<UnitId> {
    Ok(UnitId(r.read_u16()?))
}

fn read_point(r: &mut Reader<'_>) -> WireResult<Point> {
    Ok(Point::new(r.read_i16()?, r.read_i16()?))
}

fn write_point(w: &mut Writer, point: Point) {
    w.write_i16(point.x);
    w.write_i16(point.y);
}

fn read_unit_type(r: &mut Reader<'_>) -> WireResult<UnitType> {
    let raw = r.read_u16()?;
    UnitType::try_from(raw).map_err(|_| WireError::InvalidValue {
        kind: "UnitType",
        value: u32::from(raw),
    })
}

fn read_order(r: &mut Reader<'_>, kind: &'static str) -> WireResult<UnitOrder> {
    let raw = r.read_u8()?;
    UnitOrder::try_from(raw).map_err(|_| WireError::InvalidValue {
        kind,
        value: u32::from(raw),
    })
}

fn read_order_state(r: &mut Reader<'_>) -> WireResult<UnitOrderState> {
    let raw = r.read_u8()?;
    UnitOrderState::try_from(raw).map_err(|_| WireError::InvalidValue {
        kind: "UnitOrderState",
        value: u32::from(raw),
    })
}

fn read_parent(r: &mut Reader<'_>) -> WireResult<Option<UnitId>> {
    let raw = r.read_u16()?;
    Ok((raw != 0).then_some(UnitId(raw)))
}

fn write_parent(w: &mut Writer, parent: Option<UnitId>) {
    w.write_u16(parent.map_or(0, |unit| unit.0));
}

fn read_values13(r: &mut Reader<'_>) -> WireResult<[u16; UPGRADE_VALUE_COUNT]> {
    let mut values = [0u16; UPGRADE_VALUE_COUNT];
    for value in &mut values {
        *value = r.read_u16()?;
    }
    Ok(values)
}

fn write_values13(w: &mut Writer, values: &[u16; UPGRADE_VALUE_COUNT]) {
    for value in values {
        w.write_u16(*value);
    }
}

// The command codecs are split by packet family into private child modules
// (HR-2.2); their items are re-exported below, so the field readers/writers
// and the dispatch table keep using the same names.
mod barriers;
mod control;
mod movement;
mod orders;
mod teams;

// Re-exports of the moved items keep the codec paths unchanged.
pub(crate) use self::barriers::{
    read_packet_00, read_packet_01, read_packet_06, read_packet_45, read_packet_50, read_packet_52,
};
pub(crate) use self::control::{
    read_packet_12, read_packet_13, read_packet_14, read_packet_18, read_packet_43, read_packet_57,
    write_packet_12, write_packet_14, write_packet_18, write_packet_43, write_packet_57,
};
pub(crate) use self::movement::{read_packet_38, read_packet_41, write_packet_38, write_packet_41};
pub(crate) use self::orders::{read_packet_08, write_packet_08};
pub(crate) use self::teams::{
    read_packet_09, read_packet_10, read_packet_11, read_packet_20, read_packet_53, write_packet_09,
};

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// Decodes a command body (the APPL type byte is already consumed).
pub fn decode_command(kind: u8, r: &mut Reader<'_>) -> WireResult<Command> {
    match kind {
        0x00 => read_packet_00(r),
        0x01 => read_packet_01(r),
        0x06 => read_packet_06(r),
        0x08 => read_packet_08(r),
        0x09 => read_packet_09(r),
        0x0A => read_packet_10(r),
        0x0B => read_packet_11(r),
        0x0C => read_packet_12(r),
        0x0D => read_packet_13(r),
        0x0E => read_packet_14(r),
        0x12 => read_packet_18(r),
        0x14 => read_packet_20(r),
        0x26 => read_packet_38(r),
        0x29 => read_packet_41(r),
        0x2B => read_packet_43(r),
        0x2D => read_packet_45(r),
        0x32 => read_packet_50(r),
        0x34 => read_packet_52(r),
        0x35 => read_packet_53(r),
        0x39 => read_packet_57(r),
        other => Err(WireError::Unencodable { kind: other }),
    }
}

/// Encodes a command body (the APPL type byte is written by the envelope).
pub fn encode_command(command: &Command, w: &mut Writer) -> WireResult<()> {
    match command {
        Command::TurnBarrier(packet) => {
            write_team(w, packet.team);
            w.write_u8(packet.counter);
            Ok(())
        }
        Command::FrameBarrier(packet) => {
            write_team(w, packet.team);
            w.write_u8(packet.counter);
            Ok(())
        }
        Command::FinishedTurn(packet) => {
            write_team(w, packet.team);
            Ok(())
        }
        Command::Order(packet) => write_packet_08(w, packet),
        Command::TeamState(packet) => write_packet_09(w, packet),
        Command::UpgradeUnitType(packet) => {
            write_team(w, packet.team);
            w.write_u16(packet.unit_type as u16);
            write_values13(w, &packet.values);
            Ok(())
        }
        Command::ComplexOrder(packet) => {
            write_team(w, packet.team);
            w.write_u16(packet.complex_id);
            w.write_i16(packet.raw);
            w.write_i16(packet.fuel);
            w.write_i16(packet.gold);
            w.write_i16(packet.power);
            w.write_i16(packet.workers);
            w.write_i16(packet.buildings);
            Ok(())
        }
        Command::MissionSupply(packet) => write_packet_12(w, packet),
        Command::Seed(packet) => {
            write_team(w, TeamId(0));
            w.write_u32(packet.seed);
            Ok(())
        }
        Command::Deploy(packet) => write_packet_14(w, packet),
        Command::Chat(packet) => write_packet_18(w, packet),
        Command::UpgradeUnit(packet) => {
            w.write_u16(packet.unit.0);
            write_values13(w, &packet.values);
            Ok(())
        }
        Command::Move(packet) => write_packet_38(w, packet),
        Command::MoveFinished(packet) => write_packet_41(w, packet),
        Command::Rename(packet) => write_packet_43(w, packet),
        Command::GroupSelect(packet) => write_packet_57(w, packet),
        Command::CrcBarrier(packet) => {
            write_team(w, packet.team);
            w.write_u8(packet.next_turn_index);
            w.write_u16(packet.crc16);
            Ok(())
        }
        Command::Stop(packet) => {
            w.write_u16(packet.unit.0);
            Ok(())
        }
        Command::EndTurnBarrier(packet) => {
            write_team(w, packet.team);
            w.write_u8(packet.counter);
            Ok(())
        }
        Command::ComplexSummary(packet) => {
            if packet.complexes.len() > u16::MAX as usize {
                return Err(WireError::VectorTooLong {
                    len: packet.complexes.len(),
                    max: u16::MAX as usize,
                });
            }
            write_team(w, packet.team);
            w.write_i32(packet.turn);
            w.write_u16(packet.complexes.len() as u16);
            for entry in &packet.complexes {
                w.write_u16(entry.complex_id);
                for value in &entry.values {
                    w.write_i16(*value);
                }
            }
            Ok(())
        }
    }
}
