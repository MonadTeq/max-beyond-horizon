//! Observation-only trace of the `shots` writers (owner item 2.1).
//!
//! The owner reported a unit that had spent its shots receiving charges and
//! attacking during the opponent's turn. Before changing any rule the port must
//! show **who** writes `UnitInfo::shots` and **when**: `max_core` has exactly three
//! writers that can raise the value —
//!
//! * `economy::update_production` — `UnitInfo::UpdateProduction`
//!   (`unitinfo.cpp:2939-2954`), refreshed only at the unit's **own** team turn
//!   start (`game_manager.cpp:2042-2067`);
//! * `game::spawn` — `UnitInfo::UnitInfo`/`DeployUnit` (`unitinfo.cpp:285-294`,
//!   `units_manager.cpp:2382-2384`), a freshly spawned unit gets its rounds;
//! * packet 41 — `Remote_ReceiveNetPacket_41` (`units_manager.cpp:4660-4680`),
//!   the lockstep speed/shots synchronization of a finished move.
//!
//! The trace is a `tracing::info` line with a process-wide sequence number, the
//! unit, the writer, the turn and whether the unit's team is the **active** team.
//! It carries no state: no RNG, no snapshot field, no CRC (the module exists only
//! while the owner item is being investigated; the call sites do not branch on it).

use std::sync::atomic::{AtomicU64, Ordering};

use crate::game::GameState;
use crate::unit::UnitInfo;

/// Process-wide write order (observation only: never in the state or the CRC).
static WRITE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Logs a write that **raises** `shots`; a restore to the same or a lower value is
/// not a "charge grant" and is ignored.
pub(crate) fn trace_shots_write(
    state: &GameState,
    unit: &UnitInfo,
    source: &'static str,
    before: u8,
) {
    if unit.shots <= before {
        return;
    }

    let sequence = WRITE_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;

    tracing::info!(
        target: "max_core::shots",
        sequence,
        unit = ?unit.id,
        team = unit.team.0,
        source,
        before,
        after = unit.shots,
        ammo = unit.ammo,
        orders = ?unit.orders,
        order_state = ?unit.state,
        turn = state.turn_counter,
        active_team = state.active_turn_team.0,
        own_turn = state.active_turn_team == unit.team,
        "shots write"
    );
}
