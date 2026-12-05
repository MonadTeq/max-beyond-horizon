//! Read-only projections of the simulation onto the wire (packets 45 and 53).
//!
//! Split from `session` under HR-2.2; behaviour-neutral.

use super::*;

/// Read-only projection: sim → wire. Does not call apply_*, does not mutate GameState.
///
/// Builds the packet 45 CRC barrier from the authoritative local state.
///
/// The checksum is exactly what `max_core::crc::state_checksum` gives (the
/// same fields and order as `GameManager_CheckDesync`), so the owner team can
/// send its units' CRC without duplicating the algorithm in `max_net`.
pub fn crc_barrier_for(
    team: max_types::team::TeamId,
    next_turn_index: u8,
    state: max_core::universe::StateRef<'_>,
) -> Packet {
    Packet::Command(Command::CrcBarrier(max_types::input::Packet45CrcBarrier {
        team,
        next_turn_index,
        crc16: state.state_checksum(),
    }))
}

/// Read-only projection: sim → wire. Does not call apply_*, does not mutate GameState.
///
/// Builds packet 53 — the owner's complex totals at the start of a turn.
///
/// Port of `Remote_SendNetPacket_53` (`remote.cpp:4243-4258`): `turn` is the
/// C++ `GameManager_TurnCounter` (**1-based**), while `max_core` starts at 0 —
/// the caller maps it (`state.turn_counter + 1`). Complex order — the
/// `TeamUnits::complexes()` order (ascending id), values in `Complex::WritePacket`
/// order.
pub fn complex_summary_for(
    state: max_core::universe::StateRef<'_>,
    team: max_types::team::TeamId,
    turn: i32,
) -> Packet {
    let complexes = state.team_units()[team.0 as usize]
        .complexes()
        .iter()
        .map(|complex| max_types::input::ComplexSummaryEntry {
            complex_id: complex.id as u16,
            values: [
                complex.raw,
                complex.fuel,
                complex.gold,
                complex.power,
                complex.workers,
                complex.buildings,
            ],
        })
        .collect();

    Packet::Command(Command::ComplexSummary(
        max_types::input::Packet53ComplexSummary {
            team,
            turn,
            complexes,
        },
    ))
}
