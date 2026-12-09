//! Host I/O events, the session I/O bridge and the game-loop stats.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

/// One transport event, normalized for the generic lockstep driver.
#[derive(Debug)]
pub(crate) enum IoEvent {
    /// A decoded APPL packet from a peer (for a guest — a relayed copy).
    Packet(Packet),
    /// The `TP 00` exchange completed (guest only; informational).
    HandshakeOk,
    /// A tracked barrier is due for retransmission (diagnostic only).
    BarrierDue {
        /// Retransmission number.
        attempt: u32,
    },
    /// A tracked barrier waited longer than the transport timeout.
    BarrierTimeout,
    /// The transport refused the handshake.
    HandshakeRejected {
        /// Reject reason.
        reason: RejectReason,
        /// Diagnostic text.
        reason_text: String,
    },
    /// A malformed APPL frame (ignored like the C++ receiver).
    Malformed {
        /// Decode error.
        error: WireError,
    },
    /// The link is gone; [`HostIo::on_disconnect`] decides what happens next.
    Disconnected,
    /// The transport task ended — no reconnect is possible.
    Closed,
    /// Transport bookkeeping with no game meaning (a late `Connected`/`Verified`).
    Control,
    /// A guest (re)connected to the host authority (H5): the driver re-publishes
    /// the last closed and the pending barrier, so the peer catches up at once.
    PeerReconnected,
    /// No event within the wait.
    Idle,
    /// A host heartbeat (packet 55) with the eliminations it carries (H4).
    Heartbeat {
        /// Decoded transport heartbeat.
        heartbeat: max_net::HostHeartbeat,
        /// Teams the authority eliminated at this tick (reported exactly once).
        eliminated: Vec<p2p::TeamEliminated>,
    },
    /// Host-authoritative elimination (`TeamEliminated`, H4).
    TeamEliminated(p2p::TeamEliminated),
    /// The host authority was silent longer than `host_timeout` (H4): the
    /// transport drives takeover/reconnect, the match is frozen meanwhile.
    HostTimeout,
}

/// What a transport does after [`IoEvent::Disconnected`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisconnectOutcome {
    /// The transport was restored; the driver publishes its resume-54.
    Restored {
        /// Number of the successful attempt.
        attempts: u32,
        /// Whether the restoration was an H4 host migration (takeover) rather
        /// than an ordinary ENet reconnect.
        migrated: bool,
    },
    /// Every reconnect attempt failed.
    Exhausted {
        /// Number of attempts made.
        attempts: u32,
        /// Whether a takeover was attempted (no quorum ⇒ the match stays
        /// paused).
        migrated: bool,
    },
    /// `ReconnectPolicy::attempts == 0`.
    Disabled,
    /// The transport has no session to restore (host): the match keeps waiting
    /// for the peer; the session policy owns the pause/elimination decision.
    Ignored,
}

/// Transport surface of the generic lockstep driver (`PLAN-host-mode.md` §5 H3).
///
/// In the star topology the host is a player **and** the relay-arbiter: the host
/// and its guests run the **same** game loop (the barrier FSM of
/// `docs/barrier-flow.md` §3); only the transport differs:
///
/// * [`SessionIo`] — a guest: one ENet link to the host, with the session
///   barrier tracker and the reconnect policy;
/// * `HostHandle` — the host: the ENet server, where every driver packet is a
///   broadcast to the verified guests (the host's own copy is applied locally
///   by the facade and never looped back through the relay).
///
/// The driver keeps the FSM semantics verbatim: it decides **what** to send and
/// **when** a barrier is reached, while the implementation only moves opaque
/// [`Packet`]s.
#[allow(async_fn_in_trait)]
pub(crate) trait HostIo {
    /// Sends a lockstep packet to every peer.
    async fn send_packet(&mut self, packet: Packet) -> Result<()>;

    /// Sends a lockstep packet **without** transport-level barrier tracking.
    ///
    /// The driver retries barriers itself ([`BarrierPending`]), so a retry must
    /// not add a second entry to a session tracker
    /// (`docs/barrier-flow.md` §6.8).
    async fn send_packet_untracked(&mut self, packet: Packet) -> Result<()>;

    /// Stops the transport barrier retransmission of the current turn.
    async fn clear_barriers(&mut self) -> Result<()>;

    /// Waits up to `wait` for the next transport event.
    async fn next_io_event(&mut self, wait: Duration) -> Result<IoEvent>;

    /// Reaction to a lost link (the guest reconnects, the host keeps playing).
    async fn on_disconnect(&mut self) -> Result<DisconnectOutcome>;

    /// Reports the current lockstep position to transports that negotiate a
    /// takeover (H4). The default is a no-op: a plain session/host has no
    /// migration state.
    fn note_lockstep(&mut self, _position: p2p::LockstepPosition) {}

    /// Whether the host may close the current barrier
    /// (`reachable_peers + 1 >= quorum`, `PLAN-host-mode.md` §4).
    ///
    /// The default allows the barrier: only the P2P transport has a roster and
    /// a quorum; the barrier FSM itself is untouched.
    fn quorum_allows_barrier(&self) -> bool {
        true
    }

    /// Whether this transport is the session authority (the H5 desync audit is
    /// host-driven, `remote.cpp:1357-1371`). The default is "no".
    fn is_authority(&self) -> bool {
        false
    }
}

/// Guest side of [`HostIo`]: one ENet session to the host (or the server).
///
/// A thin adapter, not a new transport: [`SessionHandle`] gains the session
/// configuration the reconnect path needs (`--reconnect-*`), which is
/// application state and cannot live inside `max_net`. The trait is implemented
/// for this wrapper so that the generic driver depends on [`HostIo`] only.
pub(crate) struct SessionIo {
    handle: SessionHandle,
    session_config: SessionConfig,
    reconnect: ReconnectPolicy,
}

impl SessionIo {
    /// Wraps a connected session with its reconnect context.
    pub(crate) fn new(
        handle: SessionHandle,
        session_config: SessionConfig,
        reconnect: ReconnectPolicy,
    ) -> Self {
        Self {
            handle,
            session_config,
            reconnect,
        }
    }

    /// Disconnects and waits for the session task to finish.
    pub(crate) async fn shutdown(self) {
        self.handle.shutdown().await;
    }

    /// Drops the session task without a graceful disconnect (test hook for the
    /// H5 standalone-reconnect gate).
    #[cfg(test)]
    pub(crate) fn abort(self) {
        self.handle.abort();
    }

    /// Sends an already encoded transport frame (takeover 56).
    pub(crate) async fn send_frame(&mut self, frame: Vec<u8>) -> Result<()> {
        self.handle
            .send_frame(frame)
            .await
            .map_err(anyhow::Error::from)
    }
}

#[allow(async_fn_in_trait)]
impl HostIo for SessionIo {
    async fn send_packet(&mut self, packet: Packet) -> Result<()> {
        self.handle.send(packet).await.map_err(anyhow::Error::from)
    }

    async fn send_packet_untracked(&mut self, packet: Packet) -> Result<()> {
        self.handle
            .send_untracked(packet)
            .await
            .map_err(anyhow::Error::from)
    }

    async fn clear_barriers(&mut self) -> Result<()> {
        self.handle
            .clear_barriers()
            .await
            .map_err(anyhow::Error::from)
    }

    async fn next_io_event(&mut self, wait: Duration) -> Result<IoEvent> {
        match self.handle.next_event_timeout(wait).await {
            Ok(Some(SessionEvent::Packet(packet))) => Ok(IoEvent::Packet(packet)),
            Ok(Some(SessionEvent::HandshakeOk)) => Ok(IoEvent::HandshakeOk),
            Ok(Some(SessionEvent::BarrierDue { attempt, .. })) => {
                Ok(IoEvent::BarrierDue { attempt })
            }
            Ok(Some(SessionEvent::BarrierTimeout { .. })) => Ok(IoEvent::BarrierTimeout),
            Ok(Some(SessionEvent::HandshakeRejected {
                reason,
                reason_text,
            })) => Ok(IoEvent::HandshakeRejected {
                reason,
                reason_text,
            }),
            Ok(Some(SessionEvent::Disconnected)) => Ok(IoEvent::Disconnected),
            Ok(Some(SessionEvent::Malformed { error })) => Ok(IoEvent::Malformed { error }),
            Ok(Some(SessionEvent::Error(error))) => {
                Err(anyhow::Error::from(error).context("ошибка сессии"))
            }
            Ok(None) => Ok(IoEvent::Closed),
            Err(SessionError::Timeout { .. }) => Ok(IoEvent::Idle),
            Err(error) => Err(anyhow::Error::from(error)),
        }
    }

    async fn on_disconnect(&mut self) -> Result<DisconnectOutcome> {
        match reconnect_session(&mut self.handle, &self.session_config, self.reconnect).await {
            ReconnectOutcome::Restored { attempts, .. } => Ok(DisconnectOutcome::Restored {
                attempts,
                migrated: false,
            }),
            ReconnectOutcome::Exhausted { attempts } => Ok(DisconnectOutcome::Exhausted {
                attempts,
                migrated: false,
            }),
            ReconnectOutcome::Disabled => Ok(DisconnectOutcome::Disabled),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct GameLoopStats {
    pub(crate) turns_finished: u32,
    pub(crate) barrier_timeouts: u32,
    /// Turns whose packet-45 CRC did not match every peer (`crc_matches`).
    pub(crate) desyncs: u32,
    /// ENet session disconnects per run.
    pub(crate) disconnects: u32,
    /// Reconnect attempts made.
    pub(crate) reconnect_attempts: u32,
    /// Successful transport restorations and match continuations.
    pub(crate) reconnects: u32,
    /// H4 host-failure detections (`host_timeout` exceeded).
    pub(crate) host_timeouts: u32,
    /// H4 host migrations that reached a quorum (`Takeover` completed).
    pub(crate) migrations: u32,
    /// Host-authoritative team eliminations applied to the simulation.
    pub(crate) eliminations: u32,
    /// The transport was restored, but the match state could not be restored
    /// (currently `false` after a successful resume-54; the field is kept for the report).
    pub(crate) reconnect_pending_state: bool,
    /// The match ended by its victory condition (`check_end_game_conditions`), not by a
    /// lost transport or a closed window. The final barrier packets of that round are
    /// still queued in the transport, so the session drains them before the result
    /// screen stops the loop's pumping (`net::landing::run_client_session`).
    pub(crate) game_over: bool,
    /// Barrier packets the FSM produced in this run (gate (b)).
    pub(crate) sent: PacketHistogram,
    /// Barrier packets the transport delivered in this run (gate (b)).
    pub(crate) received: PacketHistogram,
    /// H5: desync audit rounds (23/24/49) of this run.
    pub(crate) audits: Vec<DesyncAudit>,
}

/// Outcome of one transport pump iteration of the lockstep driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PumpOutcome {
    /// Keep waiting/playing.
    Continue,
    /// A peer (re)connected or the local link was restored: the barrier of the
    /// current phase must be re-published (H5 standalone reconnect).
    ResendBarrier,
    /// The session ended; the driver must stop.
    Stop,
}

/// What one transport step did — the pause primitive of a windowed session.
///
/// Unlike [`PumpOutcome`] it separates "an event was applied" from "the transport
/// timed out": the caller re-checks its own condition (the barrier, the end-turn
/// request) after [`Self::Applied`], so a peer's packet is acted on at once, and
/// paints the frame on [`Self::Idle`] — one frame deadline, no polling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PumpStep {
    /// A game event was applied (a packet, a heartbeat, an elimination).
    Applied,
    /// No event arrived before the budget — the frame is due.
    Idle,
    /// A peer (re)connected: the barrier must be re-published (H5).
    ResendBarrier,
    /// The session ended; the driver must stop.
    Stop,
}

/// Diagnostic text for `TicketKind` (short, for logs).
pub(crate) trait TicketKindShort {
    fn kind_short(&self) -> String;
}

impl TicketKindShort for max_net::Ticket {
    fn kind_short(&self) -> String {
        match self.kind {
            max_net::TicketKind::Signed => "signed".to_string(),
            max_net::TicketKind::Legacy => "legacy".to_string(),
            max_net::TicketKind::Unspecified => "unspecified".to_string(),
        }
    }
}
