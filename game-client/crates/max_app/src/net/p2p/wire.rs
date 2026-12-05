//! Wire tags and policy conversions of the P2P roster.
//!
//! Split from `p2p` under HR-2.2; behaviour-neutral.

use super::*;

/// Opaque phase tag of the barrier FSM (`00/53/52/54/45`).
///
/// The FSM itself is untouched: the driver maps its `BarrierPhase` to this
/// stable wire value and hands the position to the transport.
pub(crate) const fn phase_tag(phase: BarrierPhase) -> u8 {
    match phase {
        BarrierPhase::Begin => 1,
        BarrierPhase::Play => 2,
        BarrierPhase::End => 3,
        BarrierPhase::Sync => 4,
        BarrierPhase::Crc => 5,
    }
}

/// Application policy → heartbeat wire value.
pub(crate) const fn policy_to_wire(policy: SessionPolicy) -> HostSessionPolicy {
    match policy {
        SessionPolicy::Pause => HostSessionPolicy::Pause,
        SessionPolicy::EliminateAfter { ticks } => HostSessionPolicy::EliminateAfter { ticks },
    }
}

/// Inverse of [`policy_to_wire`].
pub(crate) const fn policy_from_wire(policy: HostSessionPolicy) -> SessionPolicy {
    match policy {
        HostSessionPolicy::Pause => SessionPolicy::Pause,
        HostSessionPolicy::EliminateAfter { ticks } => SessionPolicy::EliminateAfter { ticks },
    }
}
