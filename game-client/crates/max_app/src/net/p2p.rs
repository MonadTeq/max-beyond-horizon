//! Host migration, quorum gate and `SessionPolicy` enforcement
//! (`PLAN-host-mode.md` §3/§4, H4).
//!
//! # Responsibilities
//!
//! * **Heartbeat / `host_timeout`.** A guest that hears no heartbeat 55 for
//!   [`P2pTransport`]'s `host_timeout` declares the host failed. The timeout is
//!   a transport property, validated in `5..=300 s` by
//!   [`max_net::validate_host_timeout`], and is deliberately separate from the
//!   elimination budget (§6.2).
//! * **Deterministic election.** The successor is `min(player_node)` among the
//!   registered players other than the current host. Every client computes the
//!   same candidate from the roster it received in the lobby (packet 30), so the
//!   election needs no vote round.
//! * **Takeover (packet 56).** The candidate binds the session's ENet port and
//!   sends a [`Takeover`] proposal with `epoch + 1`, the lockstep position and
//!   the roster. Survivors validate the proposal against their own position and
//!   answer `Accept`/`Reject`; the candidate resumes only after
//!   `reachable + 1 >= quorum`.
//! * **Resume-54.** Migration is reported to the driver as
//!   [`DisconnectOutcome::Restored`], so the ordinary reconnect path re-publishes
//!   the survivor's own packet 54 and the barriers continue from the same point.
//! * **Quorum.** `quorum = floor(N/2)+1`. The host only closes a barrier when
//!   `reachable_peers + 1 >= quorum`; a lost guest is eliminated
//!   (`TeamEliminated`) only with quorum, so a minority section never continues.
//! * **SessionPolicy.** `Pause` (default) keeps the match frozen; `EliminateAfter
//!   { ticks }` removes a silent team after `ticks_without_heartbeat`. The
//!   counter is evaluated in **numbered session ticks** carried by the
//!   heartbeat, never in wall-clock seconds: two clients with different clock
//!   drift or heartbeat latency record the same elimination tick.
//!
//! # Tick model
//!
//! The host numbers every heartbeat: `session_tick` starts at 1 and is
//! incremented on each publish. The heartbeat also carries `last_seen[team]`
//! (the last tick at which the host heard the team) and the resulting
//! `eliminated`/`eliminated_tick` decisions. Elimination is therefore a pure
//! function of `last_seen + ticks`; a client that receives a heartbeat late (or
//! misses an intermediate one) applies exactly the tick the authority decided.
//!
//! # Boundaries
//!
//! This module is application policy: it lives in `max_app`, uses the
//! [`HostIo`] transport surface and never touches the barrier FSM
//! ([`crate::net::dispatcher`]) directly. Packets 55/56 are transport frames and
//! never reach `Dispatcher::route`.
//!
//! # H5: standalone guest reconnect and split-brain transport rules
//!
//! A guest that loses its ENet link while the authority is **alive** (the H5
//! gate) does not wait for a takeover: it probes the endpoint with `TP 00`, and
//! a live authority means an ordinary reconnect without a new lobby
//! ([`P2pTransport::reconnect_guest`]). The successor candidate takes over only
//! when the probe fails. A guest whose link is up but silent keeps that link —
//! during a split-brain the ENet session still holds the delayed traffic, and
//! the driver re-publishes the last closed and the pending barrier on
//! `Restored`/`PeerReconnected`, so no closed barrier packet is lost.

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::team::TeamId;
use max_net::{
    validate_host_timeout, HostConfig, HostError, HostEvent, HostEventKind, HostHandle,
    HostHeartbeat, HostSessionPolicy, Packet, Recipient, Session, SessionConfig, Takeover,
    TakeoverCounters, TakeoverKind, TakeoverRosterEntry, DEFAULT_HEARTBEAT_PERIOD,
    DEFAULT_HOST_TIMEOUT, DEFAULT_MAX_PEERS, TAKEOVER_MAX_ROSTER,
};

use crate::host::SessionPolicy;
use crate::net::dispatcher::BarrierPhase;
use crate::net::{DirectEndpoint, DisconnectOutcome, HostIo, IoEvent, ReconnectPolicy, SessionIo};

// The `p2p` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::p2p::*` paths are unchanged.
mod clock;
mod link;
mod lockstep;
mod migration;
mod wire;

// Re-exports of the moved items keep the crate paths unchanged.
#[cfg(test)]
pub(crate) use self::clock::deterministic_eliminations;
pub(crate) use self::clock::GuestSessionView;
pub(crate) use self::clock::SessionClock;
pub(crate) use self::wire::phase_tag;
pub(crate) use self::wire::policy_from_wire;
pub(crate) use self::wire::policy_to_wire;

/// Backoff between migration attempts.
const MIGRATION_RETRY: Duration = Duration::from_millis(200);
/// Timeout of one survivor reconnect attempt.
const MIGRATION_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// `TP 00` liveness probe of the old authority before a takeover.
const MIGRATION_PROBE_TIMEOUT: Duration = Duration::from_millis(500);
/// How long a survivor may stay paused without a quorum before the driver ends
/// the paused match (the state is consistent; nothing is advanced).
const MIGRATION_WINDOW: Duration = Duration::from_secs(3);
/// Maximum blocking wait of one transport step; the driver polls every ~2 ms.
const STEP_MAX_WAIT: Duration = Duration::from_millis(20);
/// Upper bound of the frames held during the test-only split-brain injection.
#[cfg(test)]
const BLACKOUT_MAX_FRAMES: usize = 32;

/// One team the session authority removed (`TeamEliminated`, §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeamEliminated {
    /// Removed team.
    pub team: TeamId,
    /// Deterministic session tick of the decision (also the `sequence` of
    /// `PlayerEliminated`).
    pub tick: u32,
}

impl TeamEliminated {
    /// `sequence` reported to the simulation (`PlayerEliminated{team, sequence}`).
    pub const fn sequence(self) -> u32 {
        self.tick
    }
}

/// Lockstep position of one client, used to validate a takeover.
///
/// All values are read-only projections of the simulation
/// (`Remote_FrameSyncCounter`/`Remote_TurnIndices`/`Remote_StateSyncIndex`/
/// `Remote_NextTurnIndices` of the own team), so the takeover is validated
/// without inspecting the private barrier FSM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LockstepPosition {
    /// `GameState::turn_counter`.
    pub turn_counter: i32,
    /// Barrier-FSM phase tag (see [`phase_tag`]).
    pub phase: u8,
    /// Packet 00 counter of the own team.
    pub begin: u8,
    /// Packet 52 counter of the own team.
    pub end: u8,
    /// Packet 54 index of the own team.
    pub sync: u8,
    /// Packet 45 index of the own team.
    pub crc: u8,
}

impl LockstepPosition {
    /// Counter block carried by a takeover frame.
    pub const fn counters(self) -> TakeoverCounters {
        TakeoverCounters {
            begin: self.begin,
            end: self.end,
            sync: self.sync,
            crc: self.crc,
        }
    }

    /// Whether `takeover` describes exactly this lockstep point.
    ///
    /// A mismatch means the two clients are not at the same barrier; resuming
    /// would diverge, so the survivor refuses the takeover and pauses
    /// (`PLAN-host-mode.md` §3: "a mismatch = STOP").
    pub fn matches(self, takeover: &Takeover) -> bool {
        self.turn_counter == takeover.turn_counter
            && self.phase == takeover.phase
            && self.counters() == takeover.counters
    }
}

/// Registered players of the session (packet 30 `team_nodes` + `host_node`).
#[derive(Debug, Clone)]
pub(crate) struct P2pRoster {
    /// Own player node.
    pub local_node: u16,
    /// Current authority node (`host_node`).
    pub host_node: u16,
    /// Team slot → player node (`0` — empty slot).
    pub team_nodes: [u16; PLAYER_TEAM_COUNT],
}

impl P2pRoster {
    /// Roster of a lobby snapshot.
    pub fn new(local_node: u16, host_node: u16, team_nodes: [u16; PLAYER_TEAM_COUNT]) -> Self {
        Self {
            local_node,
            host_node,
            team_nodes,
        }
    }

    /// Number of players registered at the start (`node > 4`, like
    /// `Remote_SetupPlayers`).
    pub fn active_players(&self) -> usize {
        self.team_nodes.iter().filter(|&&node| node > 4).count()
    }

    /// `floor(N_active / 2) + 1` (`PLAN-host-mode.md` §4).
    pub fn quorum(&self) -> usize {
        self.active_players() / 2 + 1
    }

    /// Team slot holding `node`.
    pub fn team_slot(&self, node: u16) -> Option<usize> {
        self.team_nodes
            .iter()
            .position(|&candidate| candidate == node)
    }

    /// Whether a team slot is occupied by a client.
    pub fn occupied(&self, team: usize) -> bool {
        self.team_nodes.get(team).copied().unwrap_or(0) > 4
    }

    /// Deterministic successor: `min(player_node)` among the registered
    /// players except the current authority (`None` when nobody qualifies).
    ///
    /// Every client computes the same candidate from the lobby roster, so no
    /// vote is needed. A candidate that is dead simply never takes over, which
    /// is safe: the survivors pause instead of electing a minority section.
    pub fn successor(&self) -> Option<u16> {
        self.team_nodes
            .iter()
            .copied()
            .filter(|&node| node > 4 && node != self.host_node)
            .min()
    }

    /// Whether the local node is the deterministic successor.
    pub fn is_successor(&self) -> bool {
        self.successor() == Some(self.local_node)
    }

    /// Full roster for a takeover proposal.
    pub fn takeover_roster(&self) -> Vec<TakeoverRosterEntry> {
        let mut entries: Vec<TakeoverRosterEntry> = self
            .team_nodes
            .iter()
            .enumerate()
            .filter(|(_, &node)| node > 4)
            .map(|(team, &node)| TakeoverRosterEntry {
                node,
                team_slot: team as u8,
                reachable: node != self.host_node,
            })
            .collect();
        entries.truncate(TAKEOVER_MAX_ROSTER);
        entries
    }

    /// Whether `entries` describes the same player set as this roster.
    pub fn roster_matches(&self, entries: &[TakeoverRosterEntry]) -> bool {
        if entries.len() != self.active_players() {
            return false;
        }
        entries
            .iter()
            .all(|entry| self.team_slot(entry.node) == Some(usize::from(entry.team_slot)))
    }
}

/// Role-specific state of [`P2pTransport`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P2pMode {
    /// Acting as the session authority (the initial host or a completed
    /// successor).
    Host,
    /// Ordinary guest of a live authority.
    Guest,
    /// The authority went silent; deciding between takeover and reconnect.
    HostFailure,
    /// The candidate bound the server and is collecting `Accept` frames.
    SuccessorCollecting,
    /// Reconnected; waiting for the proposal (or a heartbeat of the old
    /// authority, which means a healed split-brain).
    AwaitingTakeover,
    /// The survivor refused the takeover (position mismatch) or lost quorum;
    /// the match stays frozen.
    Paused,
}

/// Transport of one P2P participant: a guest session or a host server, plus the
/// H4 migration/quorum state machine (`PLAN-host-mode.md` §5 H4).
pub(crate) struct P2pTransport {
    mode: P2pMode,
    guest: Option<SessionIo>,
    host: Option<HostHandle>,
    /// Endpoint the guests (and a reconnecting survivor) connect to.
    endpoint: DirectEndpoint,
    /// Session config of the guest link (reconnect timeouts/hashes).
    session_config: SessionConfig,
    /// Reconnect policy of the guest link.
    reconnect: ReconnectPolicy,
    /// Registered players and the deterministic election.
    roster: P2pRoster,
    /// Own lockstep position (updated by the driver via `note_lockstep`).
    position: LockstepPosition,
    /// Current authority epoch.
    epoch: u32,
    /// Session policy (host: configured; guest: advertised).
    policy: SessionPolicy,
    /// `host_timeout` (host: advertised; guest: adopted from the heartbeat).
    host_timeout: Duration,
    /// Heartbeat period (host publishing cadence).
    heartbeat_period: Duration,
    /// Host session clock (used once the transport becomes an authority).
    clock: SessionClock,
    /// Heartbeat/elimination view of the current authority (guest side).
    view: GuestSessionView,
    /// Last heartbeat received from an authority (guest side).
    last_heartbeat: Instant,
    /// Last heartbeat published (host side).
    last_publish: Instant,
    /// Last bind/reconnect attempt (migration throttle).
    last_attempt: Instant,
    /// Reconnect attempts of the current failure episode.
    attempts: u32,
    /// Accepted survivor nodes of the candidate.
    accepted: Vec<u16>,
    /// The candidate was rejected: stay paused.
    rejected: bool,
    /// The survivor accepted a proposal (before `Resume`).
    accepted_takeover: bool,
    /// This failure episode changed the authority epoch (a real takeover, not
    /// a healed relay break).
    takeover_completed: bool,
    /// The transport resumed and the driver must publish resume-54.
    resume_pending: bool,
    /// Migration window start.
    failure_since: Instant,
    /// Pending events produced by the transport (eliminations, etc.).
    pending: VecDeque<IoEvent>,
    /// Test-only relay breaker: while set, the host neither publishes
    /// heartbeats nor reads guest packets (split-brain injection). Outgoing
    /// game frames are held in `blackout_out` and released when the relay
    /// heals — a break delays the lockstep traffic, it does not destroy it.
    #[cfg(test)]
    blackout: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Test-only frames produced during a `blackout` (delivered on heal).
    #[cfg(test)]
    blackout_out: Vec<Packet>,
    /// Test-only link breaker: while set, the guest drops its ENet session and
    /// takes the ordinary reconnect path (H5 standalone reconnect).
    #[cfg(test)]
    link_drop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl P2pTransport {
    // -- host side -----------------------------------------------------//

    // -- successor side ------------------------------------------------//

    // -- guest side ----------------------------------------------------//

    // -- failure handling ----------------------------------------------//

    /// Closes the guest session and/or the host server.
    pub async fn shutdown(mut self) {
        if let Some(guest) = self.guest.take() {
            guest.shutdown().await;
        }
        if let Some(host) = self.host.take() {
            host.shutdown().await;
        }
    }
}

/// Resolves the ENet session endpoint into the address the successor binds.
///
/// On localhost/single-machine deployments (the H4/H5 gates) every participant
/// resolves the same loopback address; a real LAN host address belongs to the
/// dead machine, so a successor cannot bind it — it then stays paused, which is
/// the safe behaviour (`PLAN-host-mode.md` §6: LAN/NAT is out of MVP scope).
fn resolve_bind_ip(host: &str) -> Option<Ipv4Addr> {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Some(ip);
    }
    (host, 0)
        .to_socket_addrs()
        .ok()?
        .find_map(|address| match address {
            SocketAddr::V4(v4) => Some(*v4.ip()),
            SocketAddr::V6(_) => None,
        })
}

impl HostIo for P2pTransport {
    async fn send_packet(&mut self, packet: Packet) -> Result<()> {
        self.send_packet_untracked(packet).await
    }

    async fn send_packet_untracked(&mut self, packet: Packet) -> Result<()> {
        #[cfg(test)]
        if self.blacked_out() {
            // Split-brain injection: the relay is down, so the frame is held
            // (frame pacing 01 is dropped — it is not a lockstep fact) and
            // released by `flush_blackout` when the relay heals.
            if !matches!(
                packet,
                Packet::Command(max_core::input::Command::FrameBarrier(_))
            ) && self.blackout_out.len() < BLACKOUT_MAX_FRAMES
            {
                self.blackout_out.push(packet);
            }
            return Ok(());
        }
        self.send_to_peers(packet).await
    }

    async fn clear_barriers(&mut self) -> Result<()> {
        if let Some(guest) = self.guest.as_mut() {
            guest.clear_barriers().await?;
        }
        Ok(())
    }

    async fn next_io_event(&mut self, wait: Duration) -> Result<IoEvent> {
        #[cfg(test)]
        self.flush_blackout().await?;
        if let Some(event) = self.pop() {
            return Ok(event);
        }
        self.step(wait).await?;
        Ok(self.pop().unwrap_or(IoEvent::Idle))
    }

    async fn on_disconnect(&mut self) -> Result<DisconnectOutcome> {
        self.drive_migration().await
    }

    fn note_lockstep(&mut self, position: LockstepPosition) {
        P2pTransport::note_lockstep(self, position);
    }

    fn quorum_allows_barrier(&self) -> bool {
        P2pTransport::quorum_allows_barrier(self)
    }

    fn is_authority(&self) -> bool {
        matches!(self.mode, P2pMode::Host)
    }
}

#[cfg(test)]
#[path = "p2p_tests.rs"]
mod tests;
