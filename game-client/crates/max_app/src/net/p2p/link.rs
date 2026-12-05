//! The peer link: construction, blackout, send/flush and link drops.
//!
//! Split from `p2p` under HR-2.2; behaviour-neutral.

use super::*;

impl P2pTransport {
    /// Host side of a match that already completed the lobby (`run_host`).
    ///
    /// `heartbeat_period` is the publishing cadence of the numbered
    /// heartbeats; the ENet transport itself must be configured with
    /// `heartbeat: Duration::ZERO` so that only numbered frames are sent.
    pub fn host(
        handle: HostHandle,
        roster: P2pRoster,
        local_team: TeamId,
        policy: SessionPolicy,
        host_timeout: Duration,
        heartbeat_period: Duration,
    ) -> Self {
        let clock = SessionClock::new(&roster, local_team, policy, host_timeout, heartbeat_period);
        let now = Instant::now();
        Self {
            mode: P2pMode::Host,
            guest: None,
            host: Some(handle),
            endpoint: DirectEndpoint {
                host: Ipv4Addr::LOCALHOST.to_string(),
                port: 0,
            },
            session_config: SessionConfig::new(
                Ipv4Addr::LOCALHOST.to_string(),
                0,
                "",
                max_net::DataHash {
                    max_res: None,
                    patches_res: None,
                },
            ),
            reconnect: ReconnectPolicy {
                attempts: 0,
                ..ReconnectPolicy::default()
            },
            roster,
            position: LockstepPosition::default(),
            epoch: 1,
            policy,
            host_timeout,
            heartbeat_period: heartbeat_period.max(Duration::from_millis(1)),
            clock,
            view: GuestSessionView::default(),
            last_heartbeat: now,
            last_publish: now,
            last_attempt: now,
            attempts: 0,
            accepted: Vec::new(),
            rejected: false,
            accepted_takeover: false,
            takeover_completed: false,
            resume_pending: false,
            failure_since: now,
            pending: VecDeque::new(),
            #[cfg(test)]
            blackout: None,
            #[cfg(test)]
            blackout_out: Vec::new(),
            #[cfg(test)]
            link_drop: None,
        }
    }
    /// Guest side of a direct P2P session (after its lobby).
    #[allow(clippy::too_many_arguments)]
    pub fn guest(
        io: SessionIo,
        session_config: SessionConfig,
        endpoint: DirectEndpoint,
        roster: P2pRoster,
        local_team: TeamId,
        policy: SessionPolicy,
        host_timeout: Duration,
        reconnect: ReconnectPolicy,
    ) -> Self {
        Self::with_link(
            Some(io),
            session_config,
            endpoint,
            roster,
            local_team,
            policy,
            host_timeout,
            reconnect,
        )
    }
    /// Common constructor of the guest role (also used by the unit tests with
    /// `io = None`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with_link(
        io: Option<SessionIo>,
        session_config: SessionConfig,
        endpoint: DirectEndpoint,
        roster: P2pRoster,
        local_team: TeamId,
        policy: SessionPolicy,
        host_timeout: Duration,
        reconnect: ReconnectPolicy,
    ) -> Self {
        let clock = SessionClock::new(
            &roster,
            local_team,
            policy,
            host_timeout,
            DEFAULT_HEARTBEAT_PERIOD,
        );
        let now = Instant::now();
        Self {
            mode: P2pMode::Guest,
            guest: io,
            host: None,
            endpoint,
            session_config,
            reconnect,
            roster,
            position: LockstepPosition::default(),
            epoch: 1,
            policy,
            host_timeout,
            heartbeat_period: DEFAULT_HEARTBEAT_PERIOD,
            clock,
            view: GuestSessionView::default(),
            last_heartbeat: now,
            last_publish: now,
            last_attempt: now,
            attempts: 0,
            accepted: Vec::new(),
            rejected: false,
            accepted_takeover: false,
            takeover_completed: false,
            resume_pending: false,
            failure_since: now,
            pending: VecDeque::new(),
            #[cfg(test)]
            blackout: None,
            #[cfg(test)]
            blackout_out: Vec::new(),
            #[cfg(test)]
            link_drop: None,
        }
    }
    /// Current epoch (diagnostics/tests).
    #[cfg(test)]
    pub const fn epoch(&self) -> u32 {
        self.epoch
    }
    /// Queues an event for the driver.
    pub(crate) fn push(&mut self, event: IoEvent) {
        self.pending.push_back(event);
    }
    /// Pops a queued event.
    pub(crate) fn pop(&mut self) -> Option<IoEvent> {
        self.pending.pop_front()
    }
    /// Hands the current lockstep position to the transport.
    pub fn note_lockstep(&mut self, position: LockstepPosition) {
        self.position = position;
    }
    /// Whether the test-only relay breaker is active.
    pub(crate) fn blacked_out(&self) -> bool {
        #[cfg(test)]
        if let Some(flag) = &self.blackout {
            return flag.load(std::sync::atomic::Ordering::Relaxed);
        }
        false
    }
    /// Sends one frame through the active role (no blackout gate).
    pub(crate) async fn send_to_peers(&mut self, packet: Packet) -> Result<()> {
        match self.mode {
            P2pMode::Host => {
                if let Some(host) = self.host.as_ref() {
                    host.send(Recipient::Broadcast, packet)
                        .await
                        .context("p2p: broadcast пакета")?;
                }
            }
            P2pMode::Guest => {
                if let Some(guest) = self.guest.as_mut() {
                    guest
                        .send_packet_untracked(packet)
                        .await
                        .context("p2p: отправка пакета")?;
                }
            }
            // Frozen: nothing may reach a diverged authority.
            P2pMode::HostFailure
            | P2pMode::SuccessorCollecting
            | P2pMode::AwaitingTakeover
            | P2pMode::Paused => {}
        }
        Ok(())
    }
    /// Releases the frames held during a test-only blackout (relay heal).
    #[cfg(test)]
    pub(crate) async fn flush_blackout(&mut self) -> Result<()> {
        if self.blacked_out() || self.blackout_out.is_empty() {
            return Ok(());
        }
        let held = std::mem::take(&mut self.blackout_out);
        tracing::debug!(
            "p2p: раскол устранён — отправка {} отложенных пакетов",
            held.len()
        );
        for packet in held {
            self.send_to_peers(packet).await?;
        }
        Ok(())
    }
    /// Installs the test-only split-brain breaker (host side).
    #[cfg(test)]
    pub fn set_blackout(&mut self, flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.blackout = Some(flag);
    }
    /// Installs the test-only guest-link breaker (H5 standalone reconnect).
    #[cfg(test)]
    pub fn set_link_drop(&mut self, flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.link_drop = Some(flag);
    }
    /// Drops the guest ENet link if the test breaker fired.
    #[cfg(test)]
    pub(crate) fn take_link_drop(&mut self) -> bool {
        let Some(flag) = self.link_drop.as_ref() else {
            return false;
        };
        if !flag.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        if let Some(guest) = self.guest.take() {
            guest.abort();
        }
        true
    }
    /// Whether the host may close the current barrier
    /// (`reachable_peers + 1 >= quorum`, `PLAN-host-mode.md` §4).
    pub fn quorum_allows_barrier(&self) -> bool {
        match self.mode {
            P2pMode::Host => self.clock.quorum_allows(),
            P2pMode::SuccessorCollecting | P2pMode::Paused => false,
            _ => true,
        }
    }
}
