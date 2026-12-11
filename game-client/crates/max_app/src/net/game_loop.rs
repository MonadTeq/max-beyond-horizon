//! The network game loop: frame pumping, session events and packets.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

impl App<NetworkDispatcher> {
    /// Game loop of a lockstep client per the FSM `docs/barrier-flow.md` §3.
    ///
    /// Generic over the transport (`PLAN-host-mode.md` §5 H3): a guest runs it
    /// over [`SessionIo`], the host (a player **and** the relay-arbiter of the
    /// star) — over its `max_net::HostHandle`. The barrier phases, counters,
    /// timings and packets are verbatim; only [`HostIo`] moves them.
    pub(crate) async fn run_game_loop<I: HostIo>(
        &mut self,
        io: &mut I,
        options: &NetworkOptions,
        sink: &mut Option<NetFrame<'_>>,
    ) -> Result<GameLoopStats> {
        let local_team = self.universe.dispatcher().local_team();
        // The lockstep driver feeds the shared frame probe (`MAX_NET_PROFILE=1`,
        // log only): the `NETPROF:` line carries `mode=network`.
        crate::net::perf::set_mode(crate::net::perf::SessionMode::Network);
        // The palette clock policy of a network session (`PaletteClockPolicy::Turn`)
        // is set once by the session entry (`net::landing::run_client_session`),
        // not by this loop: the policy is a property of the session type.
        let mut stats = GameLoopStats::default();
        let mut frame_counter: u8 = 0;
        // H5: the last closed barrier batch, re-published when a peer reconnects.
        let mut last_closed: Vec<Packet> = Vec::new();
        // A windowed session draws (and steps) on the 60 Hz frame deadline: the
        // play loop and the barrier waits share one clock, so the cadence does not
        // change at a phase boundary. Without a window the headless cadence stays
        // `tick_interval`/`event_wait` (no painting, the transport is polled in short
        // slices).
        let windowed = sink.is_some();
        let mut frames = FrameClock::new(FRAME_INTERVAL);

        tracing::info!(
            "игровой цикл: local_team={} play_mode={:?} пиров={}",
            local_team.0,
            self.state_ref().play_mode(),
            self.peer_count()
        );

        // BEGIN (00): loading the match and every turn in SimultaneousMoves.
        let packets = self.barrier_begin();
        stats.sent.note_all(&packets);
        Self::send_barrier(io, &packets).await?;
        if self
            .wait_barrier(
                io,
                &mut stats,
                &mut frame_counter,
                options,
                sink,
                &mut frames,
                BarrierPhase::Begin,
                packets,
                &mut last_closed,
            )
            .await?
            == WaitOutcome::Stopped
        {
            return Ok(stats);
        }
        io.clear_barriers().await?;
        tracing::info!("барьер 00 (начало хода) пройден");

        loop {
            // PLAY (53): base totals at the start of the turn, then one tick and 06.
            let packets = self.barrier_complex();
            stats.sent.note_all(&packets);
            Self::send_barrier(io, &packets).await?;
            if self
                .wait_barrier(
                    io,
                    &mut stats,
                    &mut frame_counter,
                    options,
                    sink,
                    &mut frames,
                    BarrierPhase::Play,
                    packets,
                    &mut last_closed,
                )
                .await?
                == WaitOutcome::Stopped
            {
                return Ok(stats);
            }
            io.clear_barriers().await?;
            tracing::debug!(
                "барьер 53 (итоги баз) пройден: turn={}",
                self.universe.dispatcher().complex_turn()
            );

            // Turn ticks. Headless (no window or no `--turn-wait`) — one tick and
            // immediately 06: the turn closes as soon as the command queue is drained.
            // With a window and `--turn-wait N` — an interactive window: we run ticks and
            // frames until the player presses End Turn (or N seconds expire), otherwise
            // the human has no time to do anything — the turn lasts one frame.
            let interactive = sink.is_some() && !options.turn_wait.is_zero();
            // `TURN_WAIT_UNTIL_END_TURN` (`Duration::MAX`) overflows the deadline:
            // `None` is "no deadline", the turn waits for End Turn only.
            let play_deadline = Instant::now().checked_add(options.turn_wait);

            if self.state_ref().play_mode() == PlayMode::TurnBased {
                // `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451-498`):
                // the teams of the round act one after another, RED -> GRAY (the
                // sequence lives in `net::turn_loop`). The round close stays below,
                // after the 52/54/45 barriers (`GameManager_TeamTurnFinish`,
                // `:583`).
                if self
                    .play_turn_based_round(
                        io,
                        &mut stats,
                        options,
                        sink,
                        &mut frames,
                        &mut frame_counter,
                        &last_closed,
                        interactive,
                        local_team,
                    )
                    .await?
                {
                    return Ok(stats);
                }
            } else {
                // `GameManager_TeamTurnConcurrent`: the whole round is one open turn
                // and every team's orders execute while the local player plays.
                loop {
                    if self
                        .play_network_frame(
                            io,
                            &mut stats,
                            options,
                            sink,
                            &mut frames,
                            &mut frame_counter,
                            &last_closed,
                            interactive,
                        )
                        .await?
                        .is_some()
                    {
                        return Ok(stats);
                    }

                    let end_requested = self.hud_mut().take_end_turn_request();
                    // `GameManager_RefreshOrders(team, false)` — the concurrent click
                    // handler's shortage gate (`game_manager.cpp:5443-5451`,
                    // `:5691-5697`): a shortage interrupts the close and packet 06 is
                    // not sent. A headless harness has no player to reallocate, so its
                    // click is the forced close and is not gated.
                    let close_refused =
                        end_requested && interactive && !self.close_local_turn_checked();
                    if end_requested && !close_refused {
                        tracing::info!(
                            "HUD: End Turn нажат — закрываем ход команды {} (06 + 52)",
                            local_team.0
                        );
                    }

                    if !interactive
                        || (end_requested && !close_refused)
                        || play_deadline.is_some_and(|deadline| Instant::now() >= deadline)
                    {
                        break;
                    }

                    if interactive {
                        // The next frame is due one period after this one; the wait
                        // itself happens in `wait_next_frame` at the top of the
                        // iteration, so the transport keeps being serviced.
                        frames.advance();
                    } else {
                        tokio::time::sleep(options.tick_interval).await;
                    }
                }

                // 06 — exactly once per turn, when the local team has finished (A5:
                // immediate `apply_now`, untracked send — not `submit`).
                if !self.universe.dispatcher().local_finished_sent() {
                    self.send_finished_turn(io, local_team).await?;
                }
            }

            // END (52).
            let packets = self.barrier_end();
            stats.sent.note_all(&packets);
            Self::send_barrier(io, &packets).await?;
            if self
                .wait_barrier(
                    io,
                    &mut stats,
                    &mut frame_counter,
                    options,
                    sink,
                    &mut frames,
                    BarrierPhase::End,
                    packets,
                    &mut last_closed,
                )
                .await?
                == WaitOutcome::Stopped
            {
                return Ok(stats);
            }
            io.clear_barriers().await?;
            tracing::debug!("барьер 52 (конец хода) пройден");

            // SYNC (54): the authoritative state of the own team.
            let packets = self.barrier_sync();
            stats.sent.note_all(&packets);
            Self::send_barrier(io, &packets).await?;
            if self
                .wait_barrier(
                    io,
                    &mut stats,
                    &mut frame_counter,
                    options,
                    sink,
                    &mut frames,
                    BarrierPhase::Sync,
                    packets,
                    &mut last_closed,
                )
                .await?
                == WaitOutcome::Stopped
            {
                return Ok(stats);
            }
            io.clear_barriers().await?;
            tracing::debug!("барьер 54 (состояние команды) пройден");

            // CRC (45): the own CRC after the 54 correction, then the comparison with the peers.
            let packets = self.barrier_crc();
            stats.sent.note_all(&packets);
            Self::send_barrier(io, &packets).await?;
            if self
                .wait_barrier(
                    io,
                    &mut stats,
                    &mut frame_counter,
                    options,
                    sink,
                    &mut frames,
                    BarrierPhase::Crc,
                    packets,
                    &mut last_closed,
                )
                .await?
                == WaitOutcome::Stopped
            {
                return Ok(stats);
            }
            io.clear_barriers().await?;

            // DEBUG trace of the round's unit positions: both clients of a match must
            // print the same cells, so `build\net-ui.ps1` can compare the host's and
            // the guest's log line by line (`tests` in `net::lockstep_tests` check the
            // same parity in-process).
            self.log_round_positions();

            if self.crc_matches() {
                tracing::debug!(
                    "барьер 45 (CRC 0x{:04X}) пройден",
                    self.universe.dispatcher().crc_checksum()
                );
            } else {
                stats.desyncs = stats.desyncs.saturating_add(1);
                let peers: Vec<String> = self
                    .universe
                    .dispatcher()
                    .remote_teams(&self.universe)
                    .map(|team| {
                        format!(
                            "{}:0x{:04X}",
                            team,
                            self.state_ref().team_data_crc16()[team]
                        )
                    })
                    .collect();
                tracing::warn!(
                    "CRC 45: свой 0x{:04X}, у пиров [{}] — десинк (ждём 51/desync-отчёт)",
                    self.universe.dispatcher().crc_checksum(),
                    peers.join(", ")
                );

                // H5: desync audit 23/24/49 (`remote.cpp:880-1428`). The authority
                // compares every non-mining unit with its peers and writes
                // `desync-turn<turn>.txt`; a guest answers 23 with 24 and waits for 49.
                // Both sides stay at the same lockstep point.
                let turn = self.state_ref().turn_counter();
                let audit = if io.is_authority() {
                    self.run_host_desync_audit(io, &mut stats, turn, options.audit_dir.as_deref())
                        .await?
                } else {
                    self.wait_desync_audit(io, &mut stats, turn).await?
                };
                stats.audits.push(audit);

                // `DesyncMenu_Menu` (`menu.cpp:2505-2511`): the confirmed mismatch
                // turns into the player-visible Restart/Quit recovery. The lockstep
                // loop stops between turns until the player answers (or a peer's
                // packet 51 arrives, which the popup treats as `Enter`).
                if self.resolve_desync_menu(io, sink, &mut stats).await? {
                    return Ok(stats);
                }
            }

            // finish_turn: 52 is closed, all peers move to the next turn.
            self.universe.enter_end_turn();
            let game_over = self.universe.finish_turn();
            self.universe.dispatcher_mut().on_turn_finished();
            stats.turns_finished = stats.turns_finished.saturating_add(1);
            tracing::info!(
                "ход закрыт: turn_counter={} (всего {})",
                self.state_ref().turn_counter(),
                stats.turns_finished
            );

            if game_over {
                tracing::info!("партия завершена (check_end_game_conditions)");
                stats.game_over = true;

                break;
            }

            if options.max_turns > 0 && stats.turns_finished >= options.max_turns {
                tracing::info!("достигнут лимит ходов (--turns {})", options.max_turns);
                break;
            }

            // Turn Based: the next round opens on its first playing team, the
            // counterpart of the round entry (`GameManager_TeamTurnTurnBased` starts
            // its loop at `PLAYER_TEAM_RED`, `game_manager.cpp:458`). The team start
            // runs its own economy/progress/AI, so the round never re-arms another
            // team's AI — the defect "the AI drives in every team's turn".
            if self.state_ref().play_mode() == PlayMode::TurnBased {
                self.universe.begin_round();
                let _ = self.universe.start_next_team();
            }

            // 00 of the next turn — only in SimultaneousMoves.
            if self.universe.dispatcher().simultaneous() {
                let packets = self.barrier_begin();
                stats.sent.note_all(&packets);
                Self::send_barrier(io, &packets).await?;
                if self
                    .wait_barrier(
                        io,
                        &mut stats,
                        &mut frame_counter,
                        options,
                        sink,
                        &mut frames,
                        BarrierPhase::Begin,
                        packets,
                        &mut last_closed,
                    )
                    .await?
                    == WaitOutcome::Stopped
                {
                    break;
                }
                io.clear_barriers().await?;
                tracing::debug!("барьер 00 следующего хода пройден");
            }

            // A windowed session is already paced by the frame clock; the headless
            // loops keep the historical tick pause so they do not spin.
            if !windowed {
                tokio::time::sleep(options.tick_interval).await;
            }
        }

        Ok(stats)
    }
    /// Drains transport events; [`PumpOutcome::Stop`] — the session/loop is finished.
    ///
    /// [`PumpOutcome::ResendBarrier`] means a peer (re)connected or the local link
    /// was restored: the caller re-publishes the last closed and the pending
    /// barrier, so the peer does not have to wait for the 3 s retransmit (H5).
    ///
    /// Waits one [`NetworkOptions::event_wait`] slice — the headless cadence. A
    /// windowed session waits for its frame deadline with [`Self::pump_event`].
    pub(crate) async fn pump_events<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        options: &NetworkOptions,
    ) -> Result<PumpOutcome> {
        let until = Instant::now() + options.event_wait;
        loop {
            match self.pump_event(io, stats, options, until).await? {
                PumpStep::Applied => {}
                PumpStep::Idle => return Ok(PumpOutcome::Continue),
                PumpStep::ResendBarrier => return Ok(PumpOutcome::ResendBarrier),
                PumpStep::Stop => return Ok(PumpOutcome::Stop),
            }
        }
    }
    /// Applies the next transport event, waiting at most until `until`.
    ///
    /// This is the wait primitive of a windowed session: one transport call sleeps
    /// until the frame deadline (or an earlier packet) instead of a loop of 2 ms
    /// polls, so the client neither spins the CPU nor draws on a separate timer.
    /// [`PumpStep::Idle`] means "the transport timed out: the frame is due" — the
    /// caller checks its own condition (the barrier) after every
    /// [`PumpStep::Applied`], so a peer's packet closes a wait immediately.
    pub(crate) async fn pump_event<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        options: &NetworkOptions,
        until: Instant,
    ) -> Result<PumpStep> {
        loop {
            let event = {
                let now = Instant::now();
                if now >= until {
                    return Ok(PumpStep::Idle);
                }
                io.next_io_event(until - now).await?
            };
            match event {
                // A disconnect does not end the run silently: first an automatic
                // ENet connect + TP 00 per ReconnectPolicy, then resume-54 and
                // continuation of the barriers. The host (H3) has no session to
                // restore: a lost guest link keeps the match waiting (the H4
                // session policy owns the pause/elimination decision).
                //
                // H4: a host silent for `host_timeout` is the same path — the
                // P2P transport elects the successor, negotiates the takeover
                // (packet 56) and reports `Restored` for the resume-54.
                IoEvent::Disconnected | IoEvent::HostTimeout => {
                    let host_timeout = matches!(event, IoEvent::HostTimeout);
                    if host_timeout {
                        stats.host_timeouts = stats.host_timeouts.saturating_add(1);
                        tracing::warn!(
                            "транспорт: хост молчит {:?} — миграция (H4)",
                            options.host_timeout
                        );
                    } else {
                        stats.disconnects = stats.disconnects.saturating_add(1);
                        // Guest: the server closed the ENet session; host: a guest
                        // left (the outcome below decides what happens next).
                        tracing::warn!("транспорт: соединение потеряно");
                    }
                    match io.on_disconnect().await? {
                        DisconnectOutcome::Restored { attempts, migrated } => {
                            stats.reconnect_attempts =
                                stats.reconnect_attempts.saturating_add(attempts);
                            stats.reconnects = stats.reconnects.saturating_add(1);
                            if migrated {
                                stats.migrations = stats.migrations.saturating_add(1);
                            }
                            stats.reconnect_pending_state = false;

                            // We do not reset the state: lockstep barriers prevent
                            // the match from moving ahead without our team, so
                            // the local turn/units are the continuation point. We re-publish
                            // our 54 (the server and peers apply the owner's state),
                            // the peers' 54 will correct the remote teams
                            // at the nearest SYNC; 53/52/45 are caught up by repeats.
                            let packets =
                                self.universe.dispatcher().resume_state_sync(&self.universe);
                            Self::send_barrier(io, &packets)
                                .await
                                .context("reconnect: публикация своего 54 после TP00")?;

                            // A Turn Based round advances the teams on packet 06,
                            // and a lost `06` is not part of the barrier retransmit:
                            // a peer that already closed its turn in this round
                            // re-publishes the signal, so an observer that waited
                            // through the outage resumes the team sequence instead
                            // of stalling on a packet the transport dropped.
                            let local_team = self.universe.dispatcher().local_team();
                            if self.universe.dispatcher().local_finished_sent() {
                                let finish = Command::FinishedTurn(Packet06FinishedTurn {
                                    team: local_team,
                                });
                                io.send_packet_untracked(Packet::Command(finish))
                                    .await
                                    .context("reconnect: повтор 06 своего хода")?;
                            }

                            tracing::warn!(
                            "reconnect: транспорт восстановлен (ENet+TP00, попыток {attempts}, \
                             миграция={migrated}); партия продолжена, отправлен resume-54 \
                             команды {} (index {}, {} пакет(ов))",
                            self.universe.dispatcher().local_team().0,
                            self.universe.dispatcher().sync_index(),
                            packets.len()
                        );
                            // H5: re-publish the barrier of the current phase right
                            // away instead of waiting for the 3 s retransmit.
                            return Ok(PumpStep::ResendBarrier);
                        }
                        DisconnectOutcome::Exhausted { attempts, migrated } => {
                            stats.reconnect_attempts =
                                stats.reconnect_attempts.saturating_add(attempts);
                            if migrated {
                                stats.migrations = stats.migrations.saturating_add(1);
                            }
                            stats.reconnect_pending_state = true;
                            tracing::error!(
                                "reconnect: переподключение не удалось за {attempts} попыт(ок) — \
                             прогон завершён (миграция={migrated})"
                            );
                            return Ok(PumpStep::Stop);
                        }
                        DisconnectOutcome::Disabled => {
                            stats.reconnect_pending_state = true;
                            tracing::warn!("reconnect: автоматическое переподключение выключено");
                            return Ok(PumpStep::Stop);
                        }
                        DisconnectOutcome::Ignored => {
                            tracing::warn!(
                            "транспорт потерял пира; матч продолжается, решение — SessionPolicy"
                        );
                            return Ok(PumpStep::Applied);
                        }
                    }
                }
                IoEvent::Idle => return Ok(PumpStep::Idle),
                IoEvent::Closed => return Ok(PumpStep::Stop),
                // H5: a guest rejoined the live authority — the caller re-publishes
                // the last closed and the pending barrier.
                IoEvent::PeerReconnected => return Ok(PumpStep::ResendBarrier),
                // Transport bookkeeping (a late `Connected`/`Verified`) carries no
                // game meaning for the driver: keep waiting.
                IoEvent::Control => {}
                event => {
                    // H5: guest side of the desync audit — answer packet 23 with
                    // 24 before the packet reaches the simulation.
                    if let IoEvent::Packet(packet) = &event {
                        if !io.is_authority() {
                            if let Some(reply) = self.audit_reply(packet) {
                                io.send_packet_untracked(reply)
                                    .await
                                    .context("desync-audit: отправка 24")?;
                                return Ok(PumpStep::Applied);
                            }
                        }
                    }
                    if !self.handle_session_event(event, stats)? {
                        return Ok(PumpStep::Stop);
                    }
                    return Ok(PumpStep::Applied);
                }
            }
        }
    }
    /// Sleeps until the next frame of a windowed session, applying every transport
    /// event that arrives meanwhile.
    ///
    /// `None` — the frame is due (the transport went idle at the deadline).
    /// `Some(outcome)` — the frame is over: the session must stop or the barrier of
    /// the current phase must be re-published (H5).
    pub(crate) async fn wait_next_frame<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        options: &NetworkOptions,
        frames: &mut FrameClock,
    ) -> Result<Option<PumpOutcome>> {
        // One frame budget for the whole drain: the wait is fixed before the
        // first transport call, so a stream of peer packets cannot keep pushing
        // it forward and keep the frame from being drawn.
        let until = frames.pump_until();
        loop {
            match self.pump_event(io, stats, options, until).await? {
                PumpStep::Applied => {}
                PumpStep::Idle => return Ok(None),
                PumpStep::ResendBarrier => return Ok(Some(PumpOutcome::ResendBarrier)),
                PumpStep::Stop => return Ok(Some(PumpOutcome::Stop)),
            }
        }
    }
    /// Handles one transport event; `false` — the session has ended.
    pub(crate) fn handle_session_event(
        &mut self,
        event: IoEvent,
        stats: &mut GameLoopStats,
    ) -> Result<bool> {
        match event {
            IoEvent::Packet(packet) => {
                stats.received.note(&packet);
                self.handle_incoming_packet(packet)?;
            }
            IoEvent::HandshakeOk => {}
            // H4: apply the host-authoritative eliminations of this heartbeat.
            IoEvent::Heartbeat {
                heartbeat,
                eliminated,
            } => {
                tracing::trace!(
                    "H4: heartbeat epoch={} tick={} turn={} phase={}",
                    heartbeat.host_epoch,
                    heartbeat.session_tick,
                    heartbeat.turn_counter,
                    heartbeat.phase
                );
                for elimination in eliminated {
                    if self.apply_team_eliminated(elimination.team, elimination.sequence()) {
                        stats.eliminations = stats.eliminations.saturating_add(1);
                    }
                }
            }
            IoEvent::TeamEliminated(elimination) => {
                if self.apply_team_eliminated(elimination.team, elimination.sequence()) {
                    stats.eliminations = stats.eliminations.saturating_add(1);
                }
            }
            IoEvent::BarrierDue { attempt } => {
                tracing::debug!("барьер сессии: повтор #{attempt}");
            }
            IoEvent::BarrierTimeout => {
                stats.barrier_timeouts = stats.barrier_timeouts.saturating_add(1);
                tracing::warn!("барьер сессии: таймаут пиров");
            }
            IoEvent::HandshakeRejected {
                reason,
                reason_text,
            } => {
                return Err(anyhow!("хендшейк отклонён: {reason:?} ({reason_text})"));
            }
            IoEvent::Disconnected => {
                tracing::info!("сервер отключил клиента");
                return Ok(false);
            }
            IoEvent::Malformed { error } => {
                tracing::warn!("битый пакет: {error}");
            }
            IoEvent::HostTimeout => {
                tracing::warn!("хост молчит дольше host_timeout");
            }
            IoEvent::Idle | IoEvent::Closed | IoEvent::Control | IoEvent::PeerReconnected => {}
        }

        Ok(true)
    }
    /// One DEBUG line per turn close: the canonical position of every unit.
    ///
    /// Format: `units=<id>:<team>:<grid.x>:<grid.y>:<x>:<y> ...` — the cells are the
    /// state the packet-45 CRC covers, the pixels are the sprite points the frame
    /// draws. `build\net-ui.ps1` compares the line of the host and the guest of a
    /// live match (`qa/out/net-ui/run.log`): a different cell on the two clients is a
    /// lockstep desync, a different pixel inside the same cell is the per-frame
    /// movement phase only.
    pub(crate) fn log_round_positions(&self) {
        let state = self.state_ref();
        let units: Vec<String> = state
            .unit_ids_in_order()
            .into_iter()
            .filter_map(|id| {
                state.unit(id).map(|unit| {
                    format!(
                        "{}:{}:{}:{}:{}:{}",
                        id.0, unit.team.0, unit.grid.x, unit.grid.y, unit.x, unit.y
                    )
                })
            })
            .collect();

        tracing::debug!(
            "unit-positions turn={} units={}",
            state.turn_counter(),
            units.join(" ")
        );
    }
    /// H4: applies a host-authoritative elimination to the simulation.
    ///
    /// Every client reaches this point with the same `sequence` (the
    /// heartbeat tick), so the mutation is deterministic and part of
    /// `snapshot_bytes`/CRC.
    pub(crate) fn apply_team_eliminated(&mut self, team: TeamId, sequence: u32) -> bool {
        if self.universe.eliminate_team(team, sequence) {
            tracing::warn!(
                "H4: команда {} устранена (sequence {}); барьеры больше её не ждут",
                team.0,
                sequence
            );
            true
        } else {
            false
        }
    }
    /// Feeds one incoming APPL packet into the facade (the former packet arms).
    pub(crate) fn handle_incoming_packet(&mut self, packet: Packet) -> Result<()> {
        match packet {
            Packet::Command(command) => {
                // Packet 13 — `Remote_RngSeed`. The world is already generated with this seed from
                // the settings 30 (`initialize_game`), and `GameManager_PopulateMapWithResources`
                // in C++ re-seeds the RNG and continues the stream. A repeated
                // `Randomizer_SetSeed` in the middle of a match would reset the stream and diverge
                // from the server simulation.
                if matches!(command, Command::Seed(_)) {
                    tracing::debug!("13: seed уже применён при инициализации мира");
                    return Ok(());
                }

                // 06 — a peer's turn close is a **consent fact of the round**, applied
                // on receipt like `00`/`52`/`45`. The oracle does the same:
                // `Remote_ProcessNetPackets` (`remote.cpp:1937-1976`, the
                // `finished_turn`/`GAME_STATE_9_END_TURN` writes at `:1947`/`:1949`)
                // runs inside every barrier wait, i.e. while the local client has no
                // tick running. A replayed `06` therefore waited for the next tick,
                // and a client that was waiting at a barrier reached the next round
                // first: the peer looked "finished" before it had played — a stale
                // `finished_turn` stopped its units (`unit_order::orders_move`) and
                // made the observer's End Turn button report the wrong team
                // (`panels::end_turn_shown_team`). The queue is applied first, so the
                // packet keeps its arrival order behind the peer's own orders.
                if matches!(command, Command::FinishedTurn(_)) {
                    self.universe.flush_commands();
                    self.apply_immediate(command);
                    return Ok(());
                }

                // 53 — not only applying the base totals but also a fact for the barrier.
                if let Command::ComplexSummary(summary) = &command {
                    self.universe
                        .dispatcher_mut()
                        .note_complex(summary.team, summary.turn);
                }
                // 18 — chat: `apply_command` writes to `GameState::chat_log`, but
                // the player sees the HUD log, so we duplicate the line there too in
                // the C++ format (`Remote_ReceiveNetPacket_18`: `<team>: <text>`).
                if let Command::Chat(chat) = &command {
                    let line = crate::hud::chat_line(chat.sender, &chat.message);
                    self.hud_mut().push_log(line);
                }
                // 00 — the team is ALWAYS taken from the payload `team` field, not from the
                // ENet sender: the relay copy comes from the server, which has
                // no team of its own (`docs/barrier-flow.md` §1, `remote.cpp:2313`).
                if let Command::TurnBarrier(barrier) = &command {
                    tracing::debug!(
                        "00: команда {} счётчик {} (team из payload)",
                        barrier.team.0,
                        barrier.counter
                    );
                }
                // A6: a peer packet is the facade `RemoteCommand`; the dispatcher
                // decides Replay / ApplyBarrier / ApplyStateSync (00/52/45 → immediate,
                // 54 → authoritative state, the rest → receive-order queue).
                self.universe.submit_remote(RemoteCommand::Command(command));
            }
            Packet::StateSync(sync) => {
                // A port of `Remote_ReceiveNetPacket_54`: we apply the authoritative
                // team state, otherwise the worlds diverge and the CRC barrier honestly
                // shows a desync.
                let packet = sync.to_core();
                self.universe
                    .submit_remote(RemoteCommand::StateSync(packet));
                tracing::debug!(
                    "54: команда {} индекс {} ({} юнитов, last={})",
                    sync.team.0,
                    sync.sync_index,
                    sync.units.len(),
                    sync.is_last
                );
            }
            Packet::Desync { team, param } => {
                tracing::warn!(
                    "сервер сообщил о десинке: команда {} param {}",
                    team.0,
                    param
                );
                // `Remote_ReceiveNetPacket_51` (`remote.cpp:1257-1259`) sets the
                // restart-after-desync event; an open `DesyncMenu` reads it as `Enter`
                // (`Remote_CheckRestartAfterDesyncEvent`, `remote.cpp:1051-1055`).
                if self.desync_menu().is_some() {
                    self.desync_peer_restart();
                }
            }
            Packet::Lobby(lobby) => {
                tracing::debug!("игровой канал: лобби {lobby:?}");
            }
            packet => {
                tracing::debug!("игровой канал: {packet:?}");
            }
        }

        Ok(())
    }
}
#[cfg(test)]
#[path = "lockstep_tests.rs"]
mod lockstep_tests;
#[cfg(test)]
#[path = "pacing_tests.rs"]
mod pacing_tests;
