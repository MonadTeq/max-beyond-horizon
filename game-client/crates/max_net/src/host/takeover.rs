//! Transport takeover negotiation (APPL packet 56): kinds, counters and roster.
//!
//! Split from `host` under HR-2.2; behaviour-neutral.

use super::*;

/// Kind of a transport takeover frame (packet 56).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TakeoverKind {
    /// The successor offers its epoch and lockstep position.
    #[default]
    Proposal,
    /// A survivor agrees that its position matches (`TakeoverAck`).
    Accept,
    /// A survivor refuses: its lockstep position does not match.
    Reject,
    /// The new authority resumes the match for every accepted survivor.
    Resume,
}

impl TakeoverKind {
    /// Wire tag.
    pub const fn tag(self) -> u8 {
        match self {
            Self::Proposal => 0,
            Self::Accept => 1,
            Self::Reject => 2,
            Self::Resume => 3,
        }
    }

    /// Decodes a wire tag (`None` — unknown).
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Proposal),
            1 => Some(Self::Accept),
            2 => Some(Self::Reject),
            3 => Some(Self::Resume),
            _ => None,
        }
    }
}

/// Barrier counters carried by a takeover: the lockstep position of the
/// sender (`Remote_FrameSyncCounter`/`Remote_TurnIndices`/`Remote_StateSyncIndex`/
/// `Remote_NextTurnIndices`, own team).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TakeoverCounters {
    /// Packet 00 counter.
    pub begin: u8,
    /// Packet 52 counter.
    pub end: u8,
    /// Packet 54 index.
    pub sync: u8,
    /// Packet 45 index.
    pub crc: u8,
}

/// One roster entry of a takeover proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakeoverRosterEntry {
    /// Player node id (`entity_id`).
    pub node: u16,
    /// Team slot 0..=3.
    pub team_slot: u8,
    /// Whether the node is reachable from the proposer.
    pub reachable: bool,
}

/// Transport takeover frame (APPL packet 56, `PLAN-host-mode.md` §3).
///
/// The frame is **transport only**: it never reaches `Dispatcher::route`. A
/// `Proposal` carries the new epoch, the lockstep position and the roster;
/// `Accept`/`Reject` carry the survivor's own position; `Resume` releases the
/// accepted survivors after the quorum is reached.
///
/// Wire layout (all little-endian):
///
/// | type `0x88` | kind `u8` | epoch `u32` | `turn_counter i32` | `phase u8` |
/// | `begin u8` | `end u8` | `sync u8` | `crc u8` | `node u16` | `len u8` |
/// | `(node u16, team_slot u8, reachable u8)` × len |
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Takeover {
    /// Frame kind.
    pub kind: TakeoverKind,
    /// Proposed authority epoch (`old + 1`).
    pub epoch: u32,
    /// Lockstep turn counter of the sender.
    pub turn_counter: i32,
    /// Barrier phase tag of the sender.
    pub phase: u8,
    /// Barrier counters of the sender.
    pub counters: TakeoverCounters,
    /// Sender player node.
    pub node: u16,
    /// Full roster (only a `Proposal` needs it; empty otherwise).
    pub roster: Vec<TakeoverRosterEntry>,
}

impl Takeover {
    /// Encodes the complete APPL frame (type byte included).
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(32 + self.roster.len() * 4);
        w.write_u8(HOST_TAKEOVER_TYPE);
        self.encode_body(&mut w);
        w.finish()
    }

    /// Body of the frame (type byte already written/consumed).
    pub fn encode_body(&self, w: &mut Writer) {
        w.write_u8(self.kind.tag());
        w.write_u32(self.epoch);
        w.write_i32(self.turn_counter);
        w.write_u8(self.phase);
        w.write_u8(self.counters.begin);
        w.write_u8(self.counters.end);
        w.write_u8(self.counters.sync);
        w.write_u8(self.counters.crc);
        w.write_u16(self.node);
        let len = self.roster.len().min(TAKEOVER_MAX_ROSTER);
        w.write_u8(len as u8);
        for entry in self.roster.iter().take(len) {
            w.write_u16(entry.node);
            w.write_u8(entry.team_slot);
            w.write_u8(u8::from(entry.reachable));
        }
    }

    /// Encodes the body into a fresh buffer (for `Packet::Unknown`).
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut w = Writer::with_capacity(24 + self.roster.len() * 4);
        self.encode_body(&mut w);
        w.finish()
    }

    /// Decodes a complete frame (type byte included).
    pub fn decode(frame: &[u8]) -> Result<Self, WireError> {
        let mut r = Reader::new(frame);
        let type_byte = r.read_u8()?;
        if type_byte != HOST_TAKEOVER_TYPE {
            return Err(WireError::UnknownPacket(type_byte));
        }
        Self::decode_body(&mut r)
    }

    /// Decodes the payload of `Packet::Unknown { kind: 56, .. }`.
    pub fn decode_payload(payload: &[u8]) -> Result<Self, WireError> {
        let mut r = Reader::new(payload);
        Self::decode_body(&mut r)
    }

    /// Decodes the frame body (after the type byte).
    pub fn decode_body(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let tag = r.read_u8()?;
        let kind = TakeoverKind::from_tag(tag).ok_or(WireError::InvalidValue {
            kind: "takeover kind",
            value: u32::from(tag),
        })?;
        let epoch = r.read_u32()?;
        let turn_counter = r.read_i32()?;
        let phase = r.read_u8()?;
        let counters = TakeoverCounters {
            begin: r.read_u8()?,
            end: r.read_u8()?,
            sync: r.read_u8()?,
            crc: r.read_u8()?,
        };
        let node = r.read_u16()?;
        let len = usize::from(r.read_u8()?);
        if len > TAKEOVER_MAX_ROSTER {
            return Err(WireError::InvalidValue {
                kind: "takeover roster",
                value: len as u32,
            });
        }
        let mut roster = Vec::with_capacity(len);
        for _ in 0..len {
            roster.push(TakeoverRosterEntry {
                node: r.read_u16()?,
                team_slot: r.read_u8()?,
                reachable: r.read_u8()? != 0,
            });
        }
        if !r.is_empty() {
            return Err(WireError::TrailingBytes(r.remaining()));
        }
        Ok(Self {
            kind,
            epoch,
            turn_counter,
            phase,
            counters,
            node,
            roster,
        })
    }
}
