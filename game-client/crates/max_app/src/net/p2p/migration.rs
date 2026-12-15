//! Host migration: proposals, takeover frames, failure and reconnects.
//!
//! Split from `p2p` under HR-2.2; behaviour-neutral.

use super::*;

impl P2pTransport {
    /// Liveness probe of the current authority: a `TP 00` exchange on a fresh
    /// temporary session.
    ///
    /// A relay break does not stop the ENet server from answering the transport
    /// handshake, so a live host is detected even when its heartbeats cannot
    /// reach the survivors. In that case the candidate must not bind a second
    /// authority: both sides stay at the barrier until the relay heals
    /// (`PLAN-host-mode.md` §4, split-brain).
    pub(crate) async fn old_host_is_alive(&self) -> bool {
        let mut config = self.session_config.clone();
        config.connect_timeout = MIGRATION_PROBE_TIMEOUT;
        config.handshake_timeout = MIGRATION_PROBE_TIMEOUT;
        Session::connect(config).await.is_ok()
    }
    /// Binds the session port as the new authority and starts collecting
    /// `Accept` frames. `authority_alive` is the result of the `TP 00` liveness
    /// probe; when the old authority answers, the candidate must not bind a
    /// second one (`PLAN-host-mode.md` §4, split-brain). `Ok(false)` means the
    /// port is still held: the caller stays paused/reconnects.
    pub(crate) async fn try_start_takeover(&mut self, authority_alive: bool) -> Result<bool> {
        if authority_alive {
            tracing::debug!(
                "p2p: старый хост {}:{} отвечает на TP 00 — takeover отменён (пауза)",
                self.endpoint.host,
                self.endpoint.port
            );
            return Ok(false);
        }
        let Some(bind_ip) = resolve_bind_ip(&self.endpoint.host) else {
            return Ok(false);
        };
        let config = HostConfig {
            bind_ip,
            port: self.endpoint.port,
            game_version: self.session_config.game_version,
            data_hash: self.session_config.data_hash,
            max_peers: DEFAULT_MAX_PEERS,
            heartbeat: Duration::ZERO,
            host_timeout: self.host_timeout,
        };
        match HostHandle::bind(config) {
            Ok(handle) => {
                self.host = Some(handle);
                self.accepted.clear();
                self.rejected = false;
                self.accepted_takeover = false;
                self.epoch = self.epoch.saturating_add(1);
                self.clock.reset_for_epoch(self.epoch);
                self.takeover_completed = true;
                self.mode = P2pMode::SuccessorCollecting;
                tracing::warn!(
                    "p2p: хост молчит; узел {} поднимает сервер на {}:{} (epoch {})",
                    self.roster.local_node,
                    bind_ip,
                    self.endpoint.port,
                    self.epoch
                );
                // The previous guest link is dropped: the survivors reconnect
                // to the new authority (`TP 00` without a new lobby).
                self.guest = None;
                self.send_proposal().await?;
                Ok(true)
            }
            Err(error) => {
                tracing::debug!(
                    "p2p: порт {}:{} занят ({error}); раскол не подтверждён — пауза",
                    bind_ip,
                    self.endpoint.port
                );
                Ok(false)
            }
        }
    }
    /// Sends the proposal to every verified survivor.
    pub(crate) async fn send_proposal(&mut self) -> Result<()> {
        let proposal = Takeover {
            kind: TakeoverKind::Proposal,
            epoch: self.epoch,
            turn_counter: self.position.turn_counter,
            phase: self.position.phase,
            counters: self.position.counters(),
            node: self.roster.local_node,
            roster: self.roster.takeover_roster(),
        };
        if let Some(host) = self.host.as_ref() {
            host.send_frame(Recipient::Broadcast, proposal.encode())
                .await
                .context("p2p: отправка Takeover 56")?;
        }
        Ok(())
    }
    /// Handles a takeover frame addressed to the candidate.
    pub(crate) async fn on_takeover_packet(&mut self, packet: &Packet) -> Result<()> {
        let Packet::Unknown { kind, payload } = packet else {
            return Ok(());
        };
        if *kind != max_net::HOST_TAKEOVER_PACKET_NUMBER {
            return Ok(());
        }
        let Ok(takeover) = Takeover::decode_payload(payload) else {
            return Ok(());
        };
        match takeover.kind {
            TakeoverKind::Accept => {
                if takeover.epoch != self.epoch || self.roster.team_slot(takeover.node).is_none() {
                    return Ok(());
                }
                if self.position.matches(&takeover) {
                    if !self.accepted.contains(&takeover.node) {
                        self.accepted.push(takeover.node);
                    }
                } else {
                    tracing::error!(
                        "p2p: узел {} на другой lockstep-позиции — takeover отклонён",
                        takeover.node
                    );
                    self.rejected = true;
                    self.mode = P2pMode::Paused;
                }
                self.maybe_finish_takeover().await?;
            }
            TakeoverKind::Reject => {
                tracing::error!("p2p: узел {} отверг takeover — пауза", takeover.node);
                self.rejected = true;
                self.mode = P2pMode::Paused;
            }
            TakeoverKind::Proposal | TakeoverKind::Resume => {}
        }
        Ok(())
    }
    /// Completes the takeover once the quorum of survivors accepted.
    pub(crate) async fn maybe_finish_takeover(&mut self) -> Result<()> {
        if self.mode != P2pMode::SuccessorCollecting || self.rejected {
            return Ok(());
        }
        // The candidate itself counts as one reachable player.
        if self.accepted.len() + 1 < self.roster.quorum() {
            tracing::info!(
                "p2p: takeover epoch {} ждёт кворум ({}/{})",
                self.epoch,
                self.accepted.len() + 1,
                self.roster.quorum()
            );
            return Ok(());
        }

        // The departed host cannot come back: its team is removed with the
        // authority's quorum, independent of the session policy.
        if let Some(host_team) = self
            .roster
            .team_slot(self.roster.host_node)
            .map(|slot| TeamId(slot as u8))
        {
            if let Some(elimination) = self.clock.force_eliminate(host_team) {
                tracing::warn!(
                    "p2p: команда {} устранена (узел {} покинул сессию, tick {})",
                    elimination.team.0,
                    self.roster.host_node,
                    elimination.tick
                );
                self.push(IoEvent::TeamEliminated(elimination));
            }
        }

        self.mode = P2pMode::Host;
        self.last_publish = Instant::now();
        self.resume_pending = true;
        self.publish_heartbeat().await?;

        let resume = Takeover {
            kind: TakeoverKind::Resume,
            epoch: self.epoch,
            ..Takeover::default()
        };
        if let Some(host) = self.host.as_ref() {
            host.send_frame(Recipient::Broadcast, resume.encode())
                .await
                .context("p2p: отправка Takeover::Resume")?;
        }
        tracing::warn!(
            "p2p: takeover завершён — epoch {}, кворум {}/{}; матч продолжен",
            self.epoch,
            self.accepted.len() + 1,
            self.roster.quorum()
        );
        Ok(())
    }
    /// Handles the candidate's proposal / resume.
    pub(crate) async fn on_takeover_frame(&mut self, takeover: Takeover) -> Result<()> {
        match takeover.kind {
            TakeoverKind::Proposal => {
                if matches!(self.mode, P2pMode::SuccessorCollecting | P2pMode::Paused) {
                    return Ok(());
                }
                let expected = self.roster.successor();
                if expected != Some(takeover.node) {
                    tracing::error!(
                        "p2p: proposal от узла {} (ожидался {:?}) — отклонён",
                        takeover.node,
                        expected
                    );
                    self.reject_takeover(&takeover).await?;
                    return Ok(());
                }
                if takeover.epoch <= self.epoch
                    || !self.roster.roster_matches(&takeover.roster)
                    || !self.position.matches(&takeover)
                {
                    tracing::error!(
                        "p2p: takeover epoch {} не совпал с позицией/ростером — отказ + пауза",
                        takeover.epoch
                    );
                    self.reject_takeover(&takeover).await?;
                    return Ok(());
                }

                self.epoch = takeover.epoch;
                self.accepted_takeover = true;
                self.takeover_completed = true;
                self.mode = P2pMode::AwaitingTakeover;
                self.send_ack(TakeoverKind::Accept).await?;
                tracing::warn!(
                    "p2p: takeover epoch {} принят (позиция turn={} phase={})",
                    takeover.epoch,
                    takeover.turn_counter,
                    takeover.phase
                );
            }
            TakeoverKind::Resume => {
                if takeover.epoch == self.epoch && self.accepted_takeover {
                    self.mode = P2pMode::Guest;
                    self.resume_pending = true;
                    self.last_heartbeat = Instant::now();
                    tracing::warn!("p2p: Resume epoch {} — матч продолжен", takeover.epoch);
                }
            }
            TakeoverKind::Accept | TakeoverKind::Reject => {}
        }
        Ok(())
    }
    /// Sends a rejection and freezes forever (position mismatch = STOP).
    pub(crate) async fn reject_takeover(&mut self, takeover: &Takeover) -> Result<()> {
        self.rejected = true;
        self.send_ack(TakeoverKind::Reject).await?;
        self.mode = P2pMode::Paused;
        let _ = takeover;
        Ok(())
    }
    /// Sends `Accept`/`Reject` with this client's own position.
    pub(crate) async fn send_ack(&mut self, kind: TakeoverKind) -> Result<()> {
        let frame = Takeover {
            kind,
            epoch: self.epoch,
            turn_counter: self.position.turn_counter,
            phase: self.position.phase,
            counters: self.position.counters(),
            node: self.roster.local_node,
            roster: Vec::new(),
        }
        .encode();
        if let Some(guest) = self.guest.as_mut() {
            guest
                .send_frame(frame)
                .await
                .context("p2p: отправка Takeover 56")?;
        }
        Ok(())
    }
    /// Starts (or continues) the host-failure episode.
    pub(crate) fn enter_failure(&mut self) -> Result<()> {
        if matches!(
            self.mode,
            P2pMode::HostFailure | P2pMode::Host | P2pMode::Paused | P2pMode::SuccessorCollecting
        ) {
            return Ok(());
        }
        tracing::warn!(
            "p2p: хост молчит дольше {:?}; узел {} — {}",
            self.host_timeout,
            self.roster.local_node,
            if self.roster.is_successor() {
                "кандидат на takeover"
            } else {
                "ждёт нового хоста"
            }
        );
        self.mode = P2pMode::HostFailure;
        self.failure_since = Instant::now();
        self.attempts = 0;
        self.last_attempt = Instant::now() - MIGRATION_RETRY;
        self.resume_pending = false;
        self.takeover_completed = false;
        Ok(())
    }
    /// Reconnects the guest link to the session endpoint.
    ///
    /// This is the ordinary H5 reconnect (no lobby, no host-mode re-entry): the lockstep
    /// point is kept, and once a heartbeat of the live authority arrives the
    /// transport reports `Restored`, so the driver publishes its resume-54 and
    /// the barriers continue (`protocol.md` §9.1). Returns whether a new `TP 00`
    /// session was established.
    pub(crate) async fn reconnect_guest(&mut self) -> bool {
        self.attempts = self.attempts.saturating_add(1);
        let mut config = self.session_config.clone();
        config.connect_timeout = MIGRATION_CONNECT_TIMEOUT;
        config.handshake_timeout = MIGRATION_CONNECT_TIMEOUT;
        match Session::connect(config).await {
            Ok(session) => {
                let handle = session.start();
                self.guest = Some(SessionIo::new(
                    handle,
                    self.session_config.clone(),
                    self.reconnect,
                ));
                // The new link is fresh: do not immediately time it out with
                // the age of the dead authority's heartbeat.
                self.last_heartbeat = Instant::now();
                self.accepted_takeover = false;
                self.mode = P2pMode::AwaitingTakeover;
                tracing::info!(
                    "p2p: узел {} переподключён к {}:{} (попыток {})",
                    self.roster.local_node,
                    self.endpoint.host,
                    self.endpoint.port,
                    self.attempts
                );
                true
            }
            Err(error) => {
                tracing::debug!("p2p: переподключение не удалось: {error}");
                false
            }
        }
    }
    /// Polls the still-open guest link during a failure episode.
    ///
    /// A heartbeat of the (possibly healed) authority resumes the session. Any
    /// other packet is **preserved** in the pending queue: during a relay break
    /// the link is up but silent, and once it heals ENet delivers exactly the
    /// barrier packets the client missed, so dropping them here would deadlock
    /// the lockstep (`PLAN-host-mode.md` §4, split-brain). Returns `true` when a
    /// heartbeat was applied.
    pub(crate) async fn poll_live_link(&mut self) -> Result<bool> {
        let Some(guest) = self.guest.as_mut() else {
            return Ok(false);
        };
        let event = guest.next_io_event(Duration::from_millis(5)).await?;
        match event {
            IoEvent::Packet(Packet::Unknown { kind, payload })
                if kind == max_net::HOST_HEARTBEAT_PACKET_NUMBER =>
            {
                if let Ok(heartbeat) = HostHeartbeat::decode_payload(&payload) {
                    self.on_heartbeat(heartbeat);
                    return Ok(true);
                }
            }
            IoEvent::Closed | IoEvent::Disconnected => {
                self.guest = None;
            }
            IoEvent::Idle => {}
            event => self.push(event),
        }
        Ok(false)
    }
    /// One step of the failure episode.
    pub(crate) async fn failure_step(&mut self, _wait: Duration) -> Result<()> {
        if self.blacked_out() {
            return Ok(());
        }
        if self.failure_since.elapsed() >= self.host_timeout + MIGRATION_WINDOW {
            tracing::error!(
                "p2p: сессия не восстановлена за {:?} — матч остаётся на паузе",
                self.host_timeout + MIGRATION_WINDOW
            );
            self.mode = P2pMode::Paused;
            self.push(IoEvent::Closed);
            return Ok(());
        }

        // The candidate is the deterministic successor, but a lost guest link
        // is not necessarily a lost authority (H5 standalone reconnect): probe
        // the old host first. A live `TP 00` means the ordinary reconnect, not
        // a takeover; only a dead endpoint starts the election.
        if self.roster.is_successor() {
            // Keep polling the old guest link for a healed heartbeat; only a
            // failed `TP 00` probe proves the host is really gone.
            if self.poll_live_link().await? {
                return Ok(());
            }
            if self.last_attempt.elapsed() >= MIGRATION_RETRY && self.guest.is_none() {
                // The old link is gone (a dead session or an aborted one), so
                // the authority is only reachable through a new `TP 00`:
                // a live probe means an ordinary reconnect, silence — takeover.
                self.last_attempt = Instant::now();
                if self.old_host_is_alive().await {
                    // The authority is alive: reconnect as an ordinary guest
                    // (the successor only takes over when the host is silent).
                    self.reconnect_guest().await;
                    return Ok(());
                }
                if self.try_start_takeover(false).await? {
                    return Ok(());
                }
                // The port was still held (a dying authority): a reconnect may
                // already work through the same endpoint.
                self.reconnect_guest().await;
            }
        } else {
            // A survivor that is not the candidate also keeps its live ENet
            // session: during a relay break the session is up but silent (a
            // split-brain, not a dead link), and only ENet's reliable queue can
            // still deliver the packets of the other survivors when the relay
            // heals. Reconnecting would throw that queue away.
            if self.poll_live_link().await? {
                return Ok(());
            }
            if self.last_attempt.elapsed() >= MIGRATION_RETRY && self.guest.is_none() {
                self.last_attempt = Instant::now();
                self.reconnect_guest().await;
            }
        }
        Ok(())
    }
    /// One step while waiting for the proposal/resume after a reconnect.
    pub(crate) async fn awaiting_step(&mut self, wait: Duration) -> Result<()> {
        if self.last_heartbeat.elapsed() >= self.host_timeout {
            self.enter_failure()?;
            self.push(IoEvent::HostTimeout);
            return Ok(());
        }
        if self.blacked_out() {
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
            // Game traffic stays frozen until the proposal is validated.
            _ => {}
        }
        Ok(())
    }
    /// Completes a migration episode: `Restored` when the transport is usable
    /// again, `Exhausted` when the match must stay frozen.
    pub async fn drive_migration(&mut self) -> Result<DisconnectOutcome> {
        if matches!(self.mode, P2pMode::Host | P2pMode::Paused) {
            return Ok(DisconnectOutcome::Ignored);
        }
        if self.mode != P2pMode::HostFailure {
            self.enter_failure()?;
        }
        loop {
            if self.blacked_out() {
                // Split-brain injection: no progress is possible, but the
                // migration episode must keep its wall-clock window.
                tokio::time::sleep(STEP_MAX_WAIT).await;
                if self.failure_since.elapsed() >= self.host_timeout + MIGRATION_WINDOW {
                    self.mode = P2pMode::Paused;
                    self.push(IoEvent::Closed);
                }
                continue;
            }
            if self.resume_pending {
                self.resume_pending = false;
                return Ok(DisconnectOutcome::Restored {
                    attempts: self.attempts,
                    migrated: self.takeover_completed,
                });
            }
            match self.mode {
                P2pMode::Host => {
                    return Ok(DisconnectOutcome::Restored {
                        attempts: self.attempts,
                        migrated: self.takeover_completed,
                    });
                }
                P2pMode::Paused => {
                    return Ok(DisconnectOutcome::Exhausted {
                        attempts: self.attempts,
                        migrated: false,
                    });
                }
                P2pMode::HostFailure => self.failure_step(STEP_MAX_WAIT).await?,
                P2pMode::SuccessorCollecting => self.successor_step(STEP_MAX_WAIT).await?,
                P2pMode::AwaitingTakeover => self.awaiting_step(STEP_MAX_WAIT).await?,
                P2pMode::Guest => {
                    self.step(Duration::from_millis(1)).await?;
                }
            }
            // Queue everything except control traffic; the driver applies it
            // after `on_disconnect` returns (eliminations, heartbeats, …).
            // Requeue through a temporary buffer: pushing straight back into
            // the same queue would spin forever.
            let mut deferred = Vec::new();
            while let Some(event) = self.pop() {
                if !matches!(event, IoEvent::Control | IoEvent::Idle) {
                    deferred.push(event);
                }
            }
            for event in deferred {
                self.pending.push_back(event);
            }
        }
    }
}
