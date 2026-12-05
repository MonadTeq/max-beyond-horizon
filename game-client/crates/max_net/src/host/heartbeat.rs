//! Transport heartbeat (APPL packet 55) and the session policy it carries.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// Session policy carried by the heartbeat and the takeover frame
/// (`PLAN-host-mode.md` §4, §6.1).
///
/// This is the transport projection of the application-level `SessionPolicy`
/// (`max_app::host`): `Pause` is the deterministic default, `EliminateAfter`
/// removes a silent team after a number of **session ticks**
/// (`ticks_without_heartbeat`), never seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HostSessionPolicy {
    /// Wait for the silent guest.
    #[default]
    Pause,
    /// Eliminate the team after `ticks` silent session ticks.
    EliminateAfter {
        /// Tick budget before elimination.
        ticks: u32,
    },
}

impl HostSessionPolicy {
    /// Wire tag (`0` — pause, `1` — eliminate).
    pub const fn tag(self) -> u8 {
        match self {
            Self::Pause => 0,
            Self::EliminateAfter { .. } => 1,
        }
    }

    /// Tick budget (`0` for `Pause`).
    pub const fn ticks(self) -> u32 {
        match self {
            Self::Pause => 0,
            Self::EliminateAfter { ticks } => ticks,
        }
    }

    /// Decodes the tag/tick pair; an unknown tag is `Pause`, a zero tick budget
    /// is clamped to one (an elimination tick always exists).
    pub const fn from_wire(tag: u8, ticks: u32) -> Self {
        match tag {
            1 => Self::EliminateAfter {
                ticks: if ticks == 0 { 1 } else { ticks },
            },
            _ => Self::Pause,
        }
    }
}

/// Transport heartbeat, APPL packet 55 (`PLAN-host-mode.md` §3, §5 H1/H4).
///
/// This is **not** a [`Packet`] variant: it is host-to-guest transport data
/// used by the migration/quorum layer (H4), so it never reaches
/// `Dispatcher::route`.
///
/// The numbered `session_tick` and the per-team `last_seen`/`eliminated_tick`
/// fields make elimination drift-independent: every client derives the same
/// elimination tick from the same heartbeat, no matter when (or in which order)
/// it receives it.
///
/// Wire layout (all little-endian, 64 bytes, type byte included):
///
/// | offset | field | type |
/// |---|---|---|
/// | 0 | type | `u8` = [`HOST_HEARTBEAT_TYPE`] (`0x87`) |
/// | 1 | `host_epoch` | `u32` |
/// | 5 | `session_tick` | `u32` (monotonic host heartbeat number) |
/// | 9 | `turn_counter` | `i32` (mirrors `GameManager_TurnCounter`) |
/// | 13 | `phase` | `u8` (opaque host barrier-FSM phase tag) |
/// | 14 | `reachable` | `u32` (bitmask of reachable player nodes) |
/// | 18 | `last_seen` | `[u32; 4]` (per team slot: last heard session tick) |
/// | 34 | `policy_tag` | `u8` |
/// | 35 | `policy_ticks` | `u32` |
/// | 39 | `host_timeout_ms` | `u32` |
/// | 43 | `quorum` | `u8` |
/// | 44 | `eliminated` | `u32` (bitmask of eliminated team slots) |
/// | 48 | `eliminated_tick` | `[u32; 4]` (per team slot: tick of elimination) |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostHeartbeat {
    /// Monotonic host epoch (bumped on takeover, H4).
    pub host_epoch: u32,
    /// Monotonic heartbeat number of this authority (starts at 1).
    pub session_tick: u32,
    /// Host turn counter at the moment of the heartbeat.
    pub turn_counter: i32,
    /// Host barrier-FSM phase; opaque to the transport.
    pub phase: u8,
    /// Bitmask of player nodes the host can currently reach (`bit n` = node
    /// `n`). The transport only carries the value; the host driver fills it
    /// from its roster.
    pub reachable: u32,
    /// Per team slot: the last `session_tick` at which that team was heard.
    pub last_seen: [u32; TAKEOVER_MAX_ROSTER],
    /// Session policy of the match.
    pub policy: HostSessionPolicy,
    /// `host_timeout` the host asks guests to use.
    pub host_timeout_ms: u32,
    /// `quorum` of the session (`floor(N/2)+1`, `PLAN-host-mode.md` §4).
    pub quorum: u8,
    /// Bitmask of eliminated team slots.
    pub eliminated: u32,
    /// Per team slot: the tick at which it was eliminated (`0` — never).
    pub eliminated_tick: [u32; TAKEOVER_MAX_ROSTER],
}

impl HostHeartbeat {
    /// Encodes the complete APPL frame (type byte included).
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(HOST_HEARTBEAT_WIRE_LEN);
        w.write_u8(HOST_HEARTBEAT_TYPE);
        w.write_u32(self.host_epoch);
        w.write_u32(self.session_tick);
        w.write_i32(self.turn_counter);
        w.write_u8(self.phase);
        w.write_u32(self.reachable);
        for tick in self.last_seen {
            w.write_u32(tick);
        }
        w.write_u8(self.policy.tag());
        w.write_u32(self.policy.ticks());
        w.write_u32(self.host_timeout_ms);
        w.write_u8(self.quorum);
        w.write_u32(self.eliminated);
        for tick in self.eliminated_tick {
            w.write_u32(tick);
        }
        w.finish()
    }

    /// Decodes a complete APPL frame, rejecting a different type byte,
    /// a truncated body and trailing bytes.
    pub fn decode(frame: &[u8]) -> Result<Self, WireError> {
        let mut r = Reader::new(frame);
        let type_byte = r.read_u8()?;
        if type_byte != HOST_HEARTBEAT_TYPE {
            return Err(WireError::UnknownPacket(type_byte));
        }
        Self::decode_body(&mut r)
    }

    /// Decodes the body that follows the type byte (already consumed).
    ///
    /// This is the shape a guest sees inside a
    /// [`Packet::Unknown`](crate::wire::Packet::Unknown) frame: the session
    /// codec strips the type byte before the application inspects the payload.
    pub fn decode_body(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let host_epoch = r.read_u32()?;
        let session_tick = r.read_u32()?;
        let turn_counter = r.read_i32()?;
        let phase = r.read_u8()?;
        let reachable = r.read_u32()?;
        let mut last_seen = [0u32; TAKEOVER_MAX_ROSTER];
        for slot in &mut last_seen {
            *slot = r.read_u32()?;
        }
        let policy_tag = r.read_u8()?;
        let policy_ticks = r.read_u32()?;
        let host_timeout_ms = r.read_u32()?;
        let quorum = r.read_u8()?;
        let eliminated = r.read_u32()?;
        let mut eliminated_tick = [0u32; TAKEOVER_MAX_ROSTER];
        for slot in &mut eliminated_tick {
            *slot = r.read_u32()?;
        }
        if !r.is_empty() {
            return Err(WireError::TrailingBytes(r.remaining()));
        }
        Ok(Self {
            host_epoch,
            session_tick,
            turn_counter,
            phase,
            reachable,
            last_seen,
            policy: HostSessionPolicy::from_wire(policy_tag, policy_ticks),
            host_timeout_ms,
            quorum,
            eliminated,
            eliminated_tick,
        })
    }

    /// Decodes the payload of a `Packet::Unknown { kind: 55, .. }`.
    pub fn decode_payload(payload: &[u8]) -> Result<Self, WireError> {
        let mut r = Reader::new(payload);
        Self::decode_body(&mut r)
    }
}
