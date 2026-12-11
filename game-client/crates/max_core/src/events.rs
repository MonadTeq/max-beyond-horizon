//! Command queue, unit events and application of packets to [`GameState`].
//!
//! Oracle: `origins/max-cpp-port/src/remote.cpp` (`Remote_ProcessNetPackets` and
//! the `Remote_ReceiveNetPacket_*` handlers, order processors
//! `Remote_OrderProcessor{0..5}_Read`), `unitevents.cpp`
//! (`UnitEventEmergencyStop`), DESIGN.md §5.1 (step 1) and §6.2.
//!
//! # Application model
//!
//! There is no network in `max_core`: commands arrive already parsed
//! ([`crate::input::Command`]) and are put into [`CommandQueue`]. They are applied
//! **strictly in receive order** at a deterministic point of the loop — at the start
//! of the tick ([`crate::game::GameState::tick`], step 2), the analog of
//! `Remote_Synchronize()`/`Remote_ProcessNetPackets()`.
//!
//! # Correspondence with the C++ port
//!
//! * Packet **08** repeats the processor nesting: first
//!   `Remote_OrderProcessor1_Read` as a preliminary check
//!   (`Remote_ReceiveNetPacket_08` parses a copy of the packet), then the
//!   order-level processor (which applies the `P1` fields again). Both passes
//!   are performed, as in C++.
//! * Packet **50** does not change the unit immediately: C++ creates
//!   `UnitEventEmergencyStop` and puts it into `UnitEvent_UnitEvents`, and the event
//!   is processed in `UnitsManager_ProcessOrders` — likewise here
//!   ([`UnitEvent::EmergencyStop`]).
//! * Packets **00/01/45/52** are barrier facts: they are only recorded in
//!   state fields and do not affect units (DESIGN §8.4/§8.6).
//! * Packets **10/20** upgrade attributes via a copy of `UnitValues`
//!   (`UpdateVersion`/`MarkAsInUse`), like `Remote_ReceiveNetPacket_10/20`.
//! * Packet **14** (deployment) returns [`ApplyOutcome::Unsupported`]:
//!   `UnitsManager_DeployUnit` requires mission/landing-point data that
//!   comes from the setup layer (P3); the type flags are already in
//!   [`crate::access::unit_type_flags`], and the caller layer deploys the unit via
//!   [`crate::game::GameState::spawn_unit`].
//! * Packet **12** (mission supplies) is stored as data
//!   ([`crate::game::GameState::mission_supplies`]) and updates
//!   `stats_gold_spent_on_upgrades` — like the C++ receiver.
//! * Packet **54** is not a [`Command`] but an authoritative team state:
//!   [`apply_state_sync`] applies each unit's `Packet23Data`, deletes
//!   the extra ones (`Remote_RemoveExtraUnits`) and aligns the economy tail
//!   (`Remote_ReceiveNetPacket_54`).

use crate::enums::{ResearchTopic, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::input::{
    is_valid_order, is_valid_team_index, Command, MovePathData, OrderPayload, Packet08Order,
    Packet09TeamState, PayloadLevel, PayloadP1, PayloadP2, PayloadP3, PayloadP4, PayloadP5,
    UPGRADE_VALUE_COUNT,
};
use crate::team::{TeamId, TeamKind};
use crate::unit::{AirPath, GroundPath, UnitId, UnitInfo, UnitListKind, UnitPath};
use crate::unit_order;
use crate::unit_values::{
    ATTRIB_AGENT_ADJUST, ATTRIB_AMMO, ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_ATTACK_RADIUS,
    ATTRIB_HITS, ATTRIB_MOVE_AND_FIRE, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SCAN, ATTRIB_SPEED,
    ATTRIB_STORAGE, ATTRIB_TURNS,
};

// Packet 54 DTOs are pure lower-layer data (`max_types`, F5.2); here re-exported so
// that the path `max_core::events::…` does not change, while the `apply_unit_state`
// and `apply_state_sync` handlers (which work with `GameState`) live in `packets_state`.
pub use max_types::events::{StateSyncPacket, TeamStateSyncTail, UnitStatePacket};

mod packets_barriers;
mod packets_order;
mod packets_state;

pub(crate) use self::packets_barriers::apply_packet_00;
pub(crate) use self::packets_barriers::apply_packet_01;
pub(crate) use self::packets_barriers::apply_packet_06;
pub(crate) use self::packets_barriers::apply_packet_11;
pub(crate) use self::packets_barriers::apply_packet_18;
pub(crate) use self::packets_barriers::apply_packet_45;
pub(crate) use self::packets_barriers::apply_packet_52;
pub(crate) use self::packets_barriers::apply_packet_53;
pub use self::packets_barriers::command_end_turn_barrier;
pub use self::packets_barriers::command_finished_turn;
pub use self::packets_barriers::command_move_linear;
pub use self::packets_barriers::command_order_p1;
pub(crate) use self::packets_barriers::mark_finished_turn;
pub use self::packets_barriers::payload_p1_for;
pub use self::packets_barriers::research_topic_at;
pub use self::packets_barriers::unit_type_from_raw;
pub(crate) use self::packets_order::apply_packet_08;
pub(crate) use self::packets_order::apply_packet_38;
pub(crate) use self::packets_order::apply_packet_41;
pub(crate) use self::packets_order::apply_packet_50;
pub(crate) use self::packets_state::apply_packet_09;
pub(crate) use self::packets_state::apply_packet_10;
pub(crate) use self::packets_state::apply_packet_12;
pub(crate) use self::packets_state::apply_packet_20;
pub(crate) use self::packets_state::apply_packet_43;
pub(crate) use self::packets_state::apply_packet_57;
pub(crate) use self::packets_state::apply_state_sync;
pub use self::packets_state::UPGRADE_ATTRIBUTE_ORDER;

// ---------------------------------------------------------------------------
// Unit events (C++ `UnitEvent_UnitEvents`)
// ---------------------------------------------------------------------------

/// A unit event — C++ `class UnitEvent` (`unitevents.hpp`).
///
/// The only variant in the original is an emergency stop (`UnitEventEmergencyStop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitEvent {
    /// `UnitEventEmergencyStop::Process` (`unitevents.cpp:38`).
    EmergencyStop {
        /// The unit that received packet 50.
        unit: UnitId,
    },
}

impl UnitEvent {
    /// The unit the event refers to.
    pub const fn unit(&self) -> UnitId {
        match self {
            Self::EmergencyStop { unit } => *unit,
        }
    }
}

/// `UnitEvent::Process` — applies the event to the game.
///
/// `UnitEventEmergencyStop::Process` (`unitevents.cpp:38`) only calls
/// `UnitInfo::StopMovement` (`unitinfo.cpp:3222`). On the turn state that reaches
/// `GroundPath::CancelMovement` (`groundpath.cpp:161`) → `BlockedOnPathRequest()`
/// with the default `mode = true`, and `UnitInfo::BlockedOnPathRequest`
/// (`unitinfo.cpp:3628`) → `MoveFinished(true)` → `UnitsManager_AddToDelayedReactionList`
/// (`unitinfo.cpp:3692-3694`). The stopped unit becomes a reaction target at the
/// cell where it halted — that is the intercept: enemy units open fire there
/// instead of at the destination of the interrupted route.
pub(crate) fn process_unit_event(state: &mut GameState, event: &UnitEvent) {
    match event {
        UnitEvent::EmergencyStop { unit } => {
            let Some(target) = state.unit(*unit).cloned() else {
                return;
            };
            if target.hits == 0 {
                return;
            }

            // `UnitInfo::StopMovement` reacts only to a move order whose path is
            // still being walked; everything else is a no-op.
            if target.orders != UnitOrder::Move
                || target.path.is_none()
                || !matches!(
                    target.state,
                    UnitOrderState::InProgress | UnitOrderState::InTransition
                )
            {
                return;
            }

            // `GroundPath::CancelMovement`: the turn state calls
            // `BlockedOnPathRequest()` (`mode = true`), the transition state only
            // empties the remaining steps and the reaction is queued when the
            // current cell completes.
            let blocked = target.state == UnitOrderState::InProgress;
            let mut target = target;
            unit_order::stop_movement(&mut target, state.disable_fire);
            state.write_unit(*unit, target.clone());

            if blocked && !state.disable_fire {
                state.add_to_delayed_reaction_list(*unit);

                // `MoveFinished(true)` also reports a minelayer and evaluates the
                // unit's own attack targets (`Ai_CheckMines`/`Ai_EvaluateAttackTargets`).
                if matches!(
                    target.unit_type,
                    UnitType::MineLayer | UnitType::SeaMineLayer
                ) {
                    crate::ai::ai_check_mines(state, *unit);
                }
                if target.ammo > 0 {
                    state.ai_evaluate_attack_targets(*unit);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Command queue
// ---------------------------------------------------------------------------

/// Queue of input commands in receive order (DESIGN §5.1 step 1).
///
/// `VecDeque` is a FIFO without hash-table iteration; the order is fully
/// determined by packet arrival order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandQueue {
    pending: std::collections::VecDeque<Command>,
    applied: u64,
}

impl CommandQueue {
    /// Empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes a command to the back (receive order).
    pub fn push(&mut self, command: Command) {
        self.pending.push_back(command);
    }

    /// Pops the oldest command.
    pub fn pop_front(&mut self) -> Option<Command> {
        let command = self.pending.pop_front()?;
        self.applied = self.applied.wrapping_add(1);
        Some(command)
    }

    /// How many commands are not applied yet.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// How many commands have been applied since creation (diagnostics).
    pub const fn applied(&self) -> u64 {
        self.applied
    }

    /// Clears the queue (reconnect/new run).
    pub fn clear(&mut self) {
        self.pending.clear();
    }
}

// ---------------------------------------------------------------------------
// Application result
// ---------------------------------------------------------------------------

/// Command application result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// The command was applied.
    Applied,
    /// The packet refers to an unknown unit (`Remote_NetErrorUnknownUnit`).
    UnknownUnit,
    /// Malformed packet (`NetPacket::SetMalformed` in C++).
    Malformed,
    /// The packet is valid but not applicable at this phase (see the module header).
    Unsupported,
    /// The packet was ignored (invalid team index, unknown complex).
    Ignored,
}

// ---------------------------------------------------------------------------
// Applying the queue
// ---------------------------------------------------------------------------

/// Applies all accumulated commands in receive order.
///
/// Returns the number of applied commands (as `Remote_ProcessNetPackets`
/// drains the queue to `REMOTE_RECEIVE_EMPTY`).
pub(crate) fn apply_pending(state: &mut GameState) -> usize {
    let mut applied = 0;

    while let Some(command) = state.commands.pop_front() {
        let outcome = apply_command(state, &command);
        #[cfg(feature = "telemetry")]
        crate::telemetry::record_command_processed(
            crate::telemetry::command_kind_label(command.kind()),
            matches!(outcome, ApplyOutcome::Applied),
        );
        #[cfg(not(feature = "telemetry"))]
        let _ = outcome;
        applied += 1;
    }

    applied
}

/// Applies one command to the state — the analog of `Remote_ReceiveNetPacket_*`.
pub(crate) fn apply_command(state: &mut GameState, command: &Command) -> ApplyOutcome {
    match command {
        Command::Order(order) => apply_packet_08(state, order),
        Command::Move(movement) => apply_packet_38(state, movement),
        Command::MoveFinished(finished) => apply_packet_41(state, finished),
        Command::Stop(stop) => apply_packet_50(state, stop),
        Command::FinishedTurn(finished) => apply_packet_06(state, finished),
        Command::EndTurnBarrier(barrier) => apply_packet_52(state, barrier),
        Command::CrcBarrier(barrier) => apply_packet_45(state, barrier),
        Command::TurnBarrier(barrier) => apply_packet_00(state, barrier),
        Command::FrameBarrier(barrier) => apply_packet_01(state, barrier),
        Command::Chat(chat) => apply_packet_18(state, chat),
        Command::ComplexOrder(order) => apply_packet_11(state, order),
        Command::ComplexSummary(summary) => apply_packet_53(state, summary),
        Command::TeamState(team_state) => apply_packet_09(state, team_state),
        Command::UpgradeUnitType(upgrade) => apply_packet_10(state, upgrade),
        Command::UpgradeUnit(upgrade) => apply_packet_20(state, upgrade),
        Command::Rename(rename) => apply_packet_43(state, rename),
        Command::GroupSelect(select) => apply_packet_57(state, select),
        Command::Seed(seed) => {
            // Packet 13 is the only simulation seeding point
            // (DESIGN §6.1). C++ stores the seed in `Remote_RngSeed` and applies it
            // at game start; `max_core` applies it immediately — there are no other
            // seed consumers in the simulation.
            state.rng.set_seed(seed.seed);
            ApplyOutcome::Applied
        }
        Command::Deploy(_deploy) => ApplyOutcome::Unsupported,
        Command::MissionSupply(supply) => apply_packet_12(state, supply),
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
