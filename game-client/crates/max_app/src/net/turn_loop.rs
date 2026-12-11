//! The Turn Based team sequence of one network round.
//!
//! `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451-498`) plays the teams
//! **one after another**, RED → GRAY: `GameManager_ManageEconomy` and
//! `GameManager_ProgressBuildState` run at each team's turn start, a computer team
//! gets its `Ai_BeginTurn` there (`GameManager_UpdateGui`, `:2478`), and the round
//! finishes once — `GameManager_TeamTurnFinish` (`:583`) — after the last team.
//!
//! The lockstep loop of [`super::game_loop`] keeps the barrier FSM of the round
//! (`53 → 06 → 52 → 54 → 45`) and calls this module for the part between the
//! economy barrier and the turn-close barrier. The match mode decides: a
//! `TurnBased` party uses this sequence, a `SimultaneousMoves` party keeps the
//! concurrent round (`GameManager_TeamTurnConcurrent`, `:500`).
//!
//! Split from `net` under HR-2.2.

use super::*;

/// Duration between two repeats of the local team's 06 while a peer's human team
/// plays — the recovery of a one-shot signal the transport or the relay lost.
pub(crate) const FINISH_RESEND: Duration = Duration::from_millis(500);

impl App<NetworkDispatcher> {
    /// The shortage gate of a local End Turn click in a lockstep match —
    /// `GameManager_RefreshOrders(team, check_production)` with `check_production ==
    /// false` (`game_manager.cpp:838-891`), run by the click handler
    /// (`:5443-5451`, `:5691-5697`).
    ///
    /// The local team's turn is closed only when no complex has a negative balance:
    /// otherwise the factories are stopped, the optimizer's WARN is shown and the
    /// turn stays open (packet 06 is not sent), so the player reallocates and presses
    /// End Turn again. A headless harness has no player to reallocate — its click is
    /// the forced close and must not be gated, hence the caller checks `interactive`.
    ///
    /// Returns `false` when the close was refused.
    pub(crate) fn close_local_turn_checked(&mut self) -> bool {
        let team = self.state_ref().player_team();

        if let max_core::universe::LocalTurnClose::Interrupted { message } =
            self.universe.finish_team_turn(team, false)
        {
            self.hud_mut()
                .push_log("End Turn: shortage — the turn is not passed");
            if let Some(message) = message {
                self.hud_mut().push_log(message.replace('\n', " "));
                self.hud_mut()
                    .set_notice(message, crate::hud::NoticeKind::ProductionShortage);
            }

            return false;
        }

        true
    }
    /// Plays every team turn of one lockstep round, in the turn-machine order.
    ///
    /// The round is already open on its first playing team (the install entry or
    /// the previous round close). Each iteration:
    ///
    /// * logs `network turn: team N turn=T` (the playtest harnesses count it);
    /// * plays the local human's turn until End Turn (or the `--turn-wait`
    ///   deadline), runs a computer team's turn until `AiPlayer::CheckEndTurn`
    ///   closes it in-core, or awaits a peer's human team until its packet 06 sets
    ///   `finished_turn` (an eliminated team's turn closes at the elimination);
    /// * sends the local human team's 06 once and advances the round cursor with
    ///   `GameUniverse::start_next_team`.
    ///
    /// The round close stays with the caller, after the 52/54/45 barriers.
    ///
    /// Returns `true` when the session ended (the window closed).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn play_turn_based_round<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        options: &NetworkOptions,
        sink: &mut Option<NetFrame<'_>>,
        frames: &mut FrameClock,
        frame_counter: &mut u8,
        last_closed: &[Packet],
        interactive: bool,
        local_team: TeamId,
    ) -> Result<bool> {
        let mut team_turns = 0u32;
        let mut finish_resend = Instant::now();

        loop {
            let team = self.state_ref().active_turn_team();
            let kind = self
                .state_ref()
                .team(team)
                .map(|info| info.team_type)
                .unwrap_or(TeamKind::None);
            let local_turn = team == local_team;
            let local_human = local_turn && kind == TeamKind::Player;
            let computer_turn = kind == TeamKind::Computer;
            // The turn clock restarts at every team turn, exactly as
            // `GameManager_UpdateGui` calls `GameManager_UpdateTurnTimer(true, …)`
            // per started team (`game_manager.cpp:2490-2492`): a human team gets
            // the party Turn Time, a computer team the fixed AI budget.
            self.restart_network_turn_timer(computer_turn);
            // Owner rule 2026-12-10: a network AI turn is closed forcibly when its
            // 20 s budget runs out, even if the AI still has pending actions — the
            // turn must never hold the round. A normal `AiPlayer::CheckEndTurn`
            // close earlier (or the elimination) wins.
            let ai_deadline = computer_turn.then(|| {
                Instant::now() + Duration::from_secs(u64::from(crate::hud::NETWORK_AI_TURN_SECONDS))
            });
            // The open-turn deadline is per **team turn**: `--turn-wait N` gives
            // the local human N seconds in its own turn, not in the whole round.
            let play_deadline = Instant::now().checked_add(options.turn_wait);
            // DEBUG evidence of the sequential round for the playtest harnesses
            // (`build\net-ui.ps1`, `cicd\scripts\net-ai.ps1`): one line per team
            // turn, in the order the round really plays.
            tracing::info!(
                "network turn: team {} turn={}",
                team.0,
                self.state_ref().turn_counter()
            );

            // The team's own turn: the local human plays until End Turn (or a
            // deadline), every other team (the local AI, a peer's human team, a
            // computer team) is awaited until its turn closes. A computer team
            // closes in-core (`AiPlayer::CheckEndTurn`); a remote human team's
            // close is its packet 06, which `apply_packet_06` turns into
            // `finished_turn`.
            loop {
                if self
                    .play_network_frame(
                        io,
                        stats,
                        options,
                        sink,
                        frames,
                        frame_counter,
                        last_closed,
                        interactive,
                    )
                    .await?
                    .is_some()
                {
                    return Ok(true);
                }

                // Packet 06 is a one-shot signal outside the barrier retransmit.
                // While a peer's human team plays, the local client (already
                // finished in this round) repeats its own 06 every
                // [`FINISH_RESEND`]: a signal lost on the network or in a relay
                // blackout then arrives from the repeat, and the observer of the
                // peer's turn does not stall on a packet that will never be
                // re-sent. The repeat is harmless on the receiver — the active
                // team there is a human team, and a duplicate 06 is a no-op
                // (`apply_packet_06` returns early for a finished team).
                if !local_turn
                    && kind == TeamKind::Remote
                    && self.universe.dispatcher().local_finished_sent()
                    && finish_resend.elapsed() >= FINISH_RESEND
                {
                    let finish = Command::FinishedTurn(Packet06FinishedTurn { team: local_team });
                    io.send_packet_untracked(Packet::Command(finish))
                        .await
                        .context("повтор 06 своего хода")?;
                    finish_resend = Instant::now();
                }

                let finished = self
                    .state_ref()
                    .team(team)
                    .is_some_and(|info| info.finished_turn);
                // An eliminated team never sends its 06 (a silent peer is removed
                // by the host's heartbeat policy, H4): its turn is over as soon as
                // the elimination reaches the state, so the round does not wait
                // for a packet that will never come.
                let eliminated = self
                    .state_ref()
                    .team(team)
                    .is_some_and(|info| info.team_type == TeamKind::Eliminated);
                // A request of the local player is honoured only in the local
                // team's own turn; a stale one (a click on the observer's pressed
                // button) is dropped, so it cannot close the local turn as soon as
                // it opens.
                let end_requested = self.hud_mut().take_end_turn_request();

                // The 20 s AI cap: the turn is closed by force once the budget is
                // spent, whether or not `AiPlayer::CheckEndTurn` ever reaches its
                // own close. The oracle analog is `RefreshOrders(force)` (the
                // `RequestMenuExit → 1003 → RefreshOrders(true)` path, and the
                // `> 120` retry branch of `AiPlayer::CheckEndTurn`,
                // `aiplayer.cpp:2845-2848`).
                let ai_timed_out = computer_turn
                    && !finished
                    && !eliminated
                    && ai_deadline.is_some_and(|deadline| Instant::now() >= deadline);
                if ai_timed_out {
                    tracing::warn!(
                        "network AI: team {} turn={} hit the {}-second limit \
                         (orders_pending={} tasks_pending={} counter={} finished_turn={}); \
                         the turn is closed by force",
                        team.0,
                        self.state_ref().turn_counter(),
                        crate::hud::NETWORK_AI_TURN_SECONDS,
                        self.state_ref().orders_pending(),
                        self.state_ref().ai().players[team.0 as usize].tasks_pending,
                        self.state_ref().ai().players[team.0 as usize].end_turn_retry_counter,
                        self.state_ref().teams()[team.0 as usize].finished_turn,
                    );
                    self.universe.force_finish_ai_turn(team);
                    break;
                }

                if local_human {
                    // `GameManager_RefreshOrders(team, false)` — the click handler's
                    // shortage gate: a complex with a negative balance interrupts the
                    // close, the factories stop, the WARN is shown and packet 06 is
                    // not sent. A headless harness has no player to reallocate, so its
                    // click is the forced close (the timer's rule) and is not gated.
                    let close_refused = end_requested
                        && !eliminated
                        && interactive
                        && !self.close_local_turn_checked();
                    if end_requested && !close_refused {
                        tracing::info!(
                            "HUD: End Turn нажат — закрываем ход команды {} (06 + 52)",
                            local_team.0
                        );
                    }
                    if eliminated
                        || !interactive
                        || (end_requested && !close_refused)
                        || play_deadline.is_some_and(|deadline| Instant::now() >= deadline)
                    {
                        break;
                    }
                } else if finished || eliminated {
                    break;
                }

                if interactive {
                    frames.advance();
                } else {
                    tokio::time::sleep(options.tick_interval).await;
                }
            }

            // 06 — the local human team's turn close, exactly once per round
            // (`GameManager_RefreshOrders` → `Remote_SendNetPacket_06`). A team
            // eliminated during its own turn no longer sends it.
            let still_player = self
                .state_ref()
                .team(team)
                .is_some_and(|info| info.team_type == TeamKind::Player);
            if local_human && still_player && !self.universe.dispatcher().local_finished_sent() {
                self.send_finished_turn(io, local_team).await?;
            }

            team_turns = team_turns.saturating_add(1);

            // The next playing team of the round; `None` — every team has taken
            // its turn, the round is ready for the barriers.
            if self.universe.start_next_team().is_none() {
                break;
            }
        }

        tracing::debug!(
            "ход: команды раунда отыграны ({} ходов команд), turn={}",
            team_turns,
            self.state_ref().turn_counter()
        );

        Ok(false)
    }
    /// Packet 06 of a Turn Based round: the local human team closes its turn.
    ///
    /// `GameManager_RefreshOrders` → `Remote_SendNetPacket_06`
    /// (`game_manager.cpp:868`, `:884-887`): the packet is applied immediately
    /// (`finished_turn` and the Turn Based `GAME_STATE_9_END_TURN`) and sent
    /// untracked. A peer applies it on receipt (`handle_incoming_packet`), and its
    /// `finished_turn` is the fact the round's team sequence waits for. The
    /// once-per-round flag of the barrier FSM is set here.
    pub(crate) async fn send_finished_turn<I: HostIo>(
        &mut self,
        io: &mut I,
        team: TeamId,
    ) -> Result<()> {
        let finish = Command::FinishedTurn(Packet06FinishedTurn { team });
        self.apply_immediate(finish.clone());
        io.send_packet_untracked(Packet::Command(finish))
            .await
            .context("отправка пакета 06")?;
        self.universe.dispatcher_mut().mark_local_finished();

        Ok(())
    }
    /// One frame of the network play phase: the transport pump plus the single
    /// session step (`poll input → order → tick → render`).
    ///
    /// `Some(PumpOutcome::Stop)` — the session ended (the window closed); a peer
    /// reconnect re-publishes the last closed barrier and keeps the frame going.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn play_network_frame<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        options: &NetworkOptions,
        sink: &mut Option<NetFrame<'_>>,
        frames: &mut FrameClock,
        frame_counter: &mut u8,
        last_closed: &[Packet],
        interactive: bool,
    ) -> Result<Option<PumpOutcome>> {
        // Wait for the next frame (windowed) or one `event_wait` slice (headless)
        // while draining the transport: the loop sleeps exactly until the frame is
        // due instead of polling on a fixed timer.
        let pumped = {
            // Network phase probe (`MAX_NET_PROFILE=1`): the pump includes the
            // idle wait up to the 60 Hz deadline, so it is reported separately
            // from the work of the frame.
            let _pump = crate::net::perf::phase(crate::net::perf::Phase::Pump);
            if interactive {
                self.wait_next_frame(io, stats, options, frames).await?
            } else {
                match self.pump_events(io, stats, options).await? {
                    PumpOutcome::Continue => None,
                    outcome => Some(outcome),
                }
            }
        };
        match pumped {
            Some(PumpOutcome::Stop) => return Ok(Some(PumpOutcome::Stop)),
            Some(PumpOutcome::ResendBarrier) => {
                // H5: a peer rejoined while the turn is in play; the last closed
                // barrier (53) is what a lagging peer still needs.
                if !last_closed.is_empty() {
                    tracing::warn!(
                        "игра: пир переподключён — повтор последнего барьера ({} пакет(ов))",
                        last_closed.len()
                    );
                    Self::send_barrier(io, last_closed).await?;
                }
            }
            Some(PumpOutcome::Continue) | None => {}
        }

        // The single session step (SDL/UI Stage C1): `poll input → order → tick →
        // render`. The guest and the host run exactly this step; only the frame
        // differs (a window/QA frame or the headless one). The dispatcher capability
        // routes the orders: `session_orders` submits this frame's `hud.pending`
        // (SDL/UI Stage C2), the tick queues them for the facade and the broadcast
        // below sends them.
        let outcome = crate::session::session_step(self, SESSION_FRAME_DT, sink);

        // Transport bookkeeping of the frame (not one of the four phases): the
        // commands the order stage submitted go out first, then packet 01 paces the
        // peers.
        {
            let _send = crate::net::perf::phase(crate::net::perf::Phase::Send);
            self.broadcast_outgoing(io).await?;
            self.send_frame_barrier(io, frame_counter).await?;
        }

        // `MAX_NET_PROFILE=1`: the periodic cumulative line (every 300 frames);
        // the final one is written when the session ends.
        crate::net::perf::note_drawn_frame();

        if matches!(outcome, crate::session::StepOutcome::Leave) {
            tracing::info!("окно закрыто — завершаем сессию");
            return Ok(Some(PumpOutcome::Stop));
        }

        Ok(None)
    }
}
