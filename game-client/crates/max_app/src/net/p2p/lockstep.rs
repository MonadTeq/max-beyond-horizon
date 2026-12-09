//! Lockstep progression: heartbeats, host/guest steps and packets.
//!
//! Split from `p2p` under HR-2.2; behaviour-neutral.

use super::*;

impl P2pTransport {
    /// Publishes one numbered heartbeat and queues the eliminations decided at
    /// this tick.
    pub(crate) async fn publish_heartbeat(&mut self) -> Result<()> {
        let eliminations = self.clock.advance();
        for elimination in &eliminations {
            tracing::warn!(
                "p2p: команда {} не подаёт признаков {} тиков — устранена (tick {})",
                elimination.team.0,
                match self.policy {
                    SessionPolicy::EliminateAfter { ticks } => ticks,
                    SessionPolicy::Pause => 0,
                },
                elimination.tick
            );
            self.push(IoEvent::TeamEliminated(*elimination));
        }
        let heartbeat = self.clock.heartbeat(self.position);
        if let Some(host) = self.host.as_ref() {
            host.publish_heartbeat(heartbeat)
                .await
                .context("p2p: публикация heartbeat 55")?;
        }
        self.last_publish = Instant::now();
        Ok(())
    }
    /// One host transport step.
    pub(crate) async fn host_step(&mut self, wait: Duration) -> Result<()> {
        if self.blacked_out() {
            // Split-brain injection: the relay is down, nothing is published
            // and no guest packet is read (the socket buffers them).
            return Ok(());
        }
        if self.last_publish.elapsed() >= self.heartbeat_period {
            self.publish_heartbeat().await?;
            // The socket is serviced in the same step: a step that only
            // published would skip the receive path, and a caller whose step
            // interval is longer than the heartbeat period (a drawn frame that
            // overran its 60 Hz period) would then never read a peer packet —
            // the barrier would never close.
        }
        let Some(host) = self.host.as_mut() else {
            self.mode = P2pMode::Paused;
            return Ok(());
        };
        let wait = wait
            .min(
                self.heartbeat_period
                    .saturating_sub(self.last_publish.elapsed()),
            )
            .clamp(Duration::from_millis(1), STEP_MAX_WAIT);
        match host.next_event_timeout(wait).await {
            Ok(Some(event)) => self.on_host_event(event).await?,
            Ok(None) => {
                self.push(IoEvent::Closed);
                self.mode = P2pMode::Paused;
            }
            Err(HostError::Timeout { .. }) => {}
            Err(error) => return Err(error).context("p2p: ожидание события хоста"),
        }
        Ok(())
    }
    /// One candidate step: only the takeover exchange, the clock is not
    /// running yet.
    pub(crate) async fn successor_step(&mut self, wait: Duration) -> Result<()> {
        if self.blacked_out() {
            return Ok(());
        }
        if self.failure_since.elapsed() >= self.host_timeout + MIGRATION_WINDOW {
            tracing::error!(
                "p2p: takeover epoch {} не собрал кворум {}/{} — пауза",
                self.epoch,
                self.accepted.len() + 1,
                self.roster.quorum()
            );
            self.mode = P2pMode::Paused;
            self.push(IoEvent::Closed);
            return Ok(());
        }
        let Some(host) = self.host.as_mut() else {
            self.mode = P2pMode::Paused;
            return Ok(());
        };
        let wait = wait.clamp(Duration::from_millis(1), STEP_MAX_WAIT);
        match host.next_event_timeout(wait).await {
            Ok(Some(event)) => self.on_host_event(event).await?,
            Ok(None) => {
                self.push(IoEvent::Closed);
                self.mode = P2pMode::Paused;
            }
            Err(HostError::Timeout { .. }) => {}
            Err(error) => return Err(error).context("p2p: ожидание события кандидата"),
        }
        Ok(())
    }
    /// Handles one event of the host/candidate transport.
    pub(crate) async fn on_host_event(&mut self, event: HostEvent) -> Result<()> {
        match event.kind {
            HostEventKind::Packet(packet) => {
                if self.mode == P2pMode::SuccessorCollecting {
                    self.on_takeover_packet(&packet).await?;
                    return Ok(());
                }
                // Liveness: any packet of a team is its heartbeat
                // (`ticks_without_heartbeat` counts silent teams).
                if let Some(team) = max_net::payload_team(&packet) {
                    let slot = team.0 as usize;
                    if slot < PLAYER_TEAM_COUNT && self.clock.occupied[slot] {
                        self.clock.heard(slot);
                    }
                }
                self.push(IoEvent::Packet(packet));
            }
            HostEventKind::Verified => {
                if self.mode == P2pMode::SuccessorCollecting {
                    self.send_proposal().await?;
                    self.push(IoEvent::Control);
                } else if self.mode == P2pMode::Host {
                    // H5: a guest (re)connected to the live authority. The driver
                    // re-publishes the last closed and the pending barrier so the
                    // guest can catch up without waiting for the 3 s retransmit.
                    self.push(IoEvent::PeerReconnected);
                } else {
                    self.push(IoEvent::Control);
                }
            }
            HostEventKind::Connected => self.push(IoEvent::Control),
            HostEventKind::Disconnected => {
                if self.mode == P2pMode::SuccessorCollecting {
                    // A survivor that is not needed for the quorum may leave;
                    // the candidate keeps collecting.
                    self.push(IoEvent::Control);
                } else {
                    self.push(IoEvent::Disconnected);
                }
            }
        }
        Ok(())
    }
    /// One guest transport step.
    pub(crate) async fn guest_step(&mut self, wait: Duration) -> Result<()> {
        // Detection is wall-clock based and must still run while the relay is
        // broken; only the actual I/O of the degraded link is skipped.
        if self.last_heartbeat.elapsed() >= self.host_timeout {
            self.enter_failure()?;
            self.push(IoEvent::HostTimeout);
            return Ok(());
        }
        if self.blacked_out() {
            return Ok(());
        }
        #[cfg(test)]
        if self.take_link_drop() {
            // H5 test hook: a lost link while the authority is alive.
            self.enter_failure()?;
            self.push(IoEvent::Disconnected);
            return Ok(());
        }
        let Some(guest) = self.guest.as_mut() else {
            self.enter_failure()?;
            self.push(IoEvent::Disconnected);
            return Ok(());
        };
        let wait = wait.clamp(Duration::from_millis(1), STEP_MAX_WAIT);
        match guest.next_io_event(wait).await? {
            IoEvent::Packet(packet) => self.on_guest_packet(packet).await?,
            IoEvent::Idle => {}
            IoEvent::Closed | IoEvent::Disconnected | IoEvent::HostTimeout => {
                self.enter_failure()?;
                self.push(IoEvent::Disconnected);
            }
            event => self.push(event),
        }
        Ok(())
    }
    /// Handles one packet received by a guest.
    pub(crate) async fn on_guest_packet(&mut self, packet: Packet) -> Result<()> {
        match packet {
            Packet::Unknown { kind, payload } if kind == max_net::HOST_HEARTBEAT_PACKET_NUMBER => {
                if let Ok(heartbeat) = HostHeartbeat::decode_payload(&payload) {
                    self.on_heartbeat(heartbeat);
                }
            }
            Packet::Unknown { kind, payload } if kind == max_net::HOST_TAKEOVER_PACKET_NUMBER => {
                if let Ok(takeover) = Takeover::decode_payload(&payload) {
                    self.on_takeover_frame(takeover).await?;
                }
            }
            other => self.push(IoEvent::Packet(other)),
        }
        Ok(())
    }
    /// Applies one host heartbeat (or detects a healed split-brain).
    pub(crate) fn on_heartbeat(&mut self, heartbeat: HostHeartbeat) {
        if heartbeat.host_epoch < self.epoch {
            // A lower epoch is a minority authority: ignore and stay frozen.
            tracing::warn!(
                "p2p: heartbeat устаревшего epoch {} (у нас {}) — игнорирован",
                heartbeat.host_epoch,
                self.epoch
            );
            return;
        }
        // A higher epoch without a validated proposal is not trusted: the
        // candidate sends its proposal before it starts heartbeating.
        if heartbeat.host_epoch > self.epoch && !self.accepted_takeover {
            tracing::warn!(
                "p2p: heartbeat epoch {} без валидированного takeover — игнорирован",
                heartbeat.host_epoch
            );
            return;
        }

        self.last_heartbeat = Instant::now();
        self.epoch = heartbeat.host_epoch;
        self.policy = policy_from_wire(heartbeat.policy);
        let timeout = Duration::from_millis(u64::from(heartbeat.host_timeout_ms));
        if validate_host_timeout(timeout).is_ok() {
            self.host_timeout = timeout;
        }

        // A heartbeat of the *known* authority during a failure means the
        // relay is healed: cancel the pending takeover and resume as a guest.
        if matches!(self.mode, P2pMode::HostFailure | P2pMode::AwaitingTakeover)
            && !self.accepted_takeover
        {
            self.attempts = 0;
            self.mode = P2pMode::Guest;
            self.resume_pending = true;
            tracing::warn!(
                "p2p: heartbeat epoch {} снова получен — раскол устранён, пауза снята",
                heartbeat.host_epoch
            );
        }

        let eliminations = self.view.apply(&heartbeat);
        self.push(IoEvent::Heartbeat {
            heartbeat,
            eliminated: eliminations,
        });
    }
    /// One non-blocking transport step (no pending-queue pop).
    pub(crate) async fn step(&mut self, wait: Duration) -> Result<()> {
        match self.mode {
            P2pMode::Host => self.host_step(wait).await,
            P2pMode::Guest => self.guest_step(wait).await,
            P2pMode::HostFailure => self.failure_step(wait).await,
            P2pMode::SuccessorCollecting => self.successor_step(wait).await,
            P2pMode::AwaitingTakeover => self.awaiting_step(wait).await,
            P2pMode::Paused => Ok(()),
        }
    }
}
