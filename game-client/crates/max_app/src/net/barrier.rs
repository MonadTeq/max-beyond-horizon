//! Frame barriers and the lockstep position of the network game loop.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

impl App<NetworkDispatcher> {
    /// 00: `++Remote_FrameSyncCounter[own]` through the facade, then the packet.
    pub(crate) fn barrier_begin(&mut self) -> Vec<Packet> {
        let team = self.universe.dispatcher().local_team();
        let counter = self.universe.step_begin_turn_barrier(team);
        self.universe.dispatcher_mut().record_begin(counter)
    }
    /// 53: the owner's complex totals for the 1-based `GameManager_TurnCounter`.
    pub(crate) fn barrier_complex(&mut self) -> Vec<Packet> {
        let team = self.universe.dispatcher().local_team();
        // The match installs `turn_counter = 1` (`GameManager_TurnCounter`,
        // `game_manager.cpp:3035`) and the local install does the same, so the
        // simulation counter **is** the 1-based oracle number; no offset here.
        let turn = self.universe.snapshot().turn_counter();
        self.universe.dispatcher_mut().record_complex(turn);
        // Read-only projection after the record — the payload of the legacy `complex`.
        vec![complex_summary_for(self.universe.snapshot(), team, turn)]
    }
    /// 52: `++Remote_TurnIndices[own]` through the facade, then the packet.
    pub(crate) fn barrier_end(&mut self) -> Vec<Packet> {
        let team = self.universe.dispatcher().local_team();
        let counter = self.universe.step_end_turn_barrier(team);
        self.universe.dispatcher_mut().record_end(counter)
    }
    /// 54: `++Remote_StateSyncIndex` and the owner's authoritative team state.
    ///
    /// The receive-order queue is drained **before** the sync: a peer command sent
    /// during its turn is delivered before its `52` (the transport is ordered), and
    /// a client that ended its own turn first does not tick through the `52`/`54`
    /// waits. Without this flush the command stayed queued until the next round:
    /// the sender had already applied it (a build order raises the site's
    /// cones/tape/slab synchronously, `events::apply_packet_08`), while the receiver
    /// entered `54`/`45` without those units — packet 54 updates existing units only,
    /// so the CRC 45 diverged (`desync-turn20.txt`: units 15/16/17 missing).
    pub(crate) fn barrier_sync(&mut self) -> Vec<Packet> {
        self.universe.flush_commands();
        let team = self.universe.dispatcher().local_team();
        let index = self.universe.dispatcher_mut().record_sync();
        state_sync_for(self.universe.snapshot(), team, index)
            .into_iter()
            .map(Packet::StateSync)
            .collect()
    }
    /// 45: `++Remote_NextTurnIndices[own]` and the own CRC of the 45 round.
    ///
    /// Drains the receive-order queue once more: a command delivered while the
    /// `54` barrier was open must be part of the state both peers hash, otherwise
    /// the CRC would depend on the packet arrival order of the round.
    pub(crate) fn barrier_crc(&mut self) -> Vec<Packet> {
        self.universe.flush_commands();
        let team = self.universe.dispatcher().local_team();
        let index = self.universe.step_crc_barrier(team);
        let checksum = self.universe.snapshot().state_checksum();
        self.universe.dispatcher_mut().record_crc(index, checksum)
    }
    /// H4: read-only lockstep position of the local client at `phase`.
    ///
    /// The values are the same counters the barrier FSM exchanged
    /// (`Remote_FrameSyncCounter`/`Remote_TurnIndices`/`Remote_StateSyncIndex`/
    /// `Remote_NextTurnIndices` of the own team), which is exactly what a
    /// takeover must compare before letting the survivors resume.
    pub(crate) fn lockstep_position(&self, phase: BarrierPhase) -> p2p::LockstepPosition {
        let local = self.universe.dispatcher().local_team().0 as usize;
        let state = self.universe.snapshot();
        p2p::LockstepPosition {
            turn_counter: state.turn_counter(),
            phase: p2p::phase_tag(phase),
            begin: state.frame_sync_counter()[local],
            end: state.turn_indices()[local],
            sync: self.universe.dispatcher().sync_index(),
            crc: state.next_turn_indices()[local],
        }
    }
    /// Whether the current barrier phase is complete (all peers reported).
    pub(crate) fn barrier_reached(&self) -> bool {
        self.universe.dispatcher().reached(&self.universe)
    }
    /// Whether all peers' CRC matches the own one (after the 45 barrier).
    pub(crate) fn crc_matches(&self) -> bool {
        self.universe.dispatcher().crc_matches(&self.universe)
    }
    /// Peer teams whose barriers must be awaited (`TEAM_TYPE_REMOTE`).
    pub(crate) fn peer_count(&self) -> usize {
        self.universe
            .dispatcher()
            .remote_teams(&self.universe)
            .count()
    }
    /// Sends barrier packets without registering in the transport tracker (the retries
    /// are done by [`BarrierPending`], so there is no double tracking).
    pub(crate) async fn send_barrier<I: HostIo>(io: &mut I, packets: &[Packet]) -> Result<()> {
        for packet in packets {
            io.send_packet_untracked(packet.clone())
                .await
                .context("отправка барьера")?;
        }
        Ok(())
    }
    /// Per-frame barrier 01 (real-time pacing, §8.6) — A5: immediate, untracked.
    pub(crate) async fn send_frame_barrier<I: HostIo>(
        &mut self,
        io: &mut I,
        frame_counter: &mut u8,
    ) -> Result<()> {
        *frame_counter = frame_counter.wrapping_add(1) & 0x3F;
        let team = self.universe.dispatcher().local_team();
        let command = Command::FrameBarrier(Packet01FrameBarrier {
            team,
            counter: *frame_counter,
        });
        self.apply_immediate(command.clone());
        io.send_packet_untracked(Packet::Command(command))
            .await
            .context("отправка барьера 01")
    }
    /// Waits until all peers send the values of the current barrier.
    ///
    /// While waiting: drains events (applying commands/54), repeats the barrier
    /// packets via [`HostIo::send_packet_untracked`] every 3 s, sends 01 and after
    /// 30 s logs the timeout (but keeps waiting, like the Rust client in
    /// `docs/barrier-flow.md` §3).
    ///
    /// A windowed client also keeps drawing: it presents the current frame on the
    /// shared [`FrameClock`] deadline (60 Hz, the same cadence as the play loop and
    /// packet 01), so the window never freezes and the panel-open animation
    /// finishes. The wait is one transport call to the frame deadline, not a loop of
    /// 2 ms polls: with the clock the peer wait costs no CPU and no extra packets.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn wait_barrier<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        frame_counter: &mut u8,
        options: &NetworkOptions,
        sink: &mut Option<&mut dyn FrameSink>,
        frames: &mut FrameClock,
        phase: BarrierPhase,
        packets: Vec<Packet>,
        last_closed: &mut Vec<Packet>,
    ) -> Result<WaitOutcome> {
        let mut pending = BarrierPending::new(packets, Instant::now());
        // H4: publish the lockstep position before waiting, so a takeover
        // proposal is validated against the barrier the client is really at.
        let position = self.lockstep_position(phase);
        io.note_lockstep(position);
        let windowed = sink.is_some();

        loop {
            // Drain the transport until the frame is due (windowed) or for one
            // `event_wait` slice (headless), and re-check the barrier after **every**
            // applied event: a peer's packet closes the wait at once instead of at the
            // next frame deadline.
            let until = if windowed {
                frames.pump_until()
            } else {
                Instant::now() + options.event_wait
            };
            loop {
                match self.pump_event(io, stats, options, until).await? {
                    PumpStep::Stop => return Ok(WaitOutcome::Stopped),
                    PumpStep::Idle => break,
                    PumpStep::ResendBarrier => {
                        // H5: a peer (re)connected. Peers that are at or ahead of this
                        // barrier already hold these values (re-applying them is
                        // idempotent), while a peer that is one phase behind gets the
                        // packet it missed — no 3 s retransmit wait.
                        let mut replay = last_closed.clone();
                        replay.extend(pending.packets.iter().cloned());
                        if !replay.is_empty() {
                            tracing::warn!(
                                "барьер {}: пир переподключён — повтор закрытого и текущего \
                                 барьера ({} пакет(ов))",
                                phase.name(),
                                replay.len()
                            );
                            Self::send_barrier(io, &replay).await?;
                        }
                    }
                    // H4 quorum gate: the barrier is closed only when the authority
                    // can still reach a quorum (`reachable_peers + 1 >= quorum`). The
                    // FSM itself is untouched — the gate is a transport predicate.
                    PumpStep::Applied => {
                        if self.barrier_reached() && io.quorum_allows_barrier() {
                            *last_closed = pending.packets.clone();
                            return Ok(WaitOutcome::Reached);
                        }
                    }
                }
            }
            if self.barrier_reached() && io.quorum_allows_barrier() {
                *last_closed = pending.packets.clone();
                return Ok(WaitOutcome::Reached);
            }

            match pending.poll(Instant::now()) {
                Some(BarrierPoll::Retransmit) => {
                    tracing::debug!(
                        "барьер {}: повтор #{} ({} пакет(ов))",
                        phase.name(),
                        pending.attempts,
                        pending.packets.len()
                    );
                    Self::send_barrier(io, &pending.packets).await?;
                }
                Some(BarrierPoll::TimedOut) => {
                    stats.barrier_timeouts = stats.barrier_timeouts.saturating_add(1);
                    tracing::warn!(
                        "барьер {} не дождался пиров за {:?}; продолжаем ждать",
                        phase.name(),
                        BARRIER_TIMEOUT
                    );
                }
                None => {}
            }

            self.send_frame_barrier(io, frame_counter).await?;
            if windowed {
                // Presentation while the barrier is open (F3): one frame per clock
                // period — the rendering time no longer shifts the cadence.
                if Instant::now() >= frames.deadline() {
                    if let Some(sink) = sink.as_deref_mut() {
                        if !sink.wait_frame(self) {
                            return Ok(WaitOutcome::Stopped);
                        }
                    }
                    frames.advance();
                }
            } else {
                tokio::time::sleep(options.event_wait).await;
            }
        }
    }
}
