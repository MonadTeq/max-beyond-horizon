//! The local turn machine and barrier facts.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// Local End Turn: packet `06` **immediately**, then `enter_end_turn` and one
    /// run of the team-turn machine to the next acting team (ADR §1, §4).
    ///
    /// **Channel:** local machine (A3) — the turn close of a single-player match;
    /// a network dispatcher does not advance turns here (see
    /// [`Dispatcher::advances_turns`]).
    ///
    /// Together with [`Self::begin_local_round`] (the round entry) this is the only
    /// way the sequential machine advances in a single-player match, and the only
    /// trigger of a turn close. `06` is applied right away (not queued): in the
    /// simultaneous mode the round is closed by `are_teams_finished_turn`, which
    /// needs a synchronous `finished_turn` (stage-A task §5 item 5). Every machine
    /// step is emitted as [`GameEvent::Turn`] with the pre-transition peek data
    /// ([`TurnNotice`]).
    ///
    /// Returns `true` when the machine finished the match
    /// ([`TurnEvent::GameOver`]); `false` — the next acting team started, or the
    /// dispatcher does not advance turns. The value is the application's `over`
    /// flag; it does not change the state.
    pub fn end_local_turn(&mut self, team: TeamId) -> bool {
        self.end_local_turn_with(team, false, false).is_over()
    }
    /// Local End Turn of a turn whose clock ran out — `GameManager_TurnTimerValue == 0`.
    ///
    /// The only simulation rule the turn clock feeds is the blocked-cell branch of
    /// `GroundPath::Execute` (`groundpath.cpp:415-423`): a unit that runs into an
    /// inaccessible route cell gets a new path while the clock is still running and
    /// is stopped with its route dropped once the clock is zero. A match without a
    /// turn timer (`settings["timer"] == 0`) is at zero from the first turn, so its
    /// closes use this entry; a timed match uses it only when the clock expires
    /// (`App::local_clock`). Not part of the snapshot/CRC — see
    /// `max_core::game::ClosingTurn::timer_zero`.
    pub fn end_local_turn_timed_out(&mut self, team: TeamId) -> bool {
        self.end_local_turn_with(team, true, false).is_over()
    }
    /// Local End Turn that **forces** the transfer through a shortage — the oracle's
    /// `GameManager_RefreshOrders(team, true)` (the turn timer's
    /// `GameManager_RequestMenuExit` path, `game_manager.cpp:5393-5413`, and the AI
    /// `> 120` retry, `aiplayer.cpp:2845-2848`).
    ///
    /// The end-of-turn optimizer still runs (factories stop, the WARN is composed),
    /// but the shortage no longer interrupts: the turn is passed.
    pub fn end_local_turn_forced(&mut self, team: TeamId) -> bool {
        self.end_local_turn_with(team, false, true).is_over()
    }
    /// `GameManager_RefreshOrders(team, check_production)` **without** the team-turn
    /// machine — the shortage gate of a turn close the caller completes itself.
    ///
    /// The network Turn Based and concurrent loops close the local human's turn with
    /// packet `06` and advance the round through the barriers (`net/turn_loop.rs`,
    /// `net/game_loop.rs`), so they must run the gate and the end-of-turn economy pass
    /// **before** sending `06` — a shortage has to leave the turn open, exactly as
    /// the oracle's click handler does (`game_manager.cpp:5443-5451`, `:5691-5697`).
    ///
    /// The local machine path ([`Self::end_local_turn_with`]) embeds the same gate;
    /// both use [`GameState::refresh_orders`]. A team already closed in-core by the
    /// AI is left as it is (its pass has run).
    pub fn finish_team_turn(&mut self, team: TeamId, check_production: bool) -> LocalTurnClose {
        if self
            .state
            .teams
            .get(team.0 as usize)
            .is_none_or(|info| info.finished_turn)
        {
            return LocalTurnClose::Closed { over: false };
        }

        if !self.state.refresh_orders(team, check_production) {
            self.seq += 1;
            return LocalTurnClose::Interrupted {
                message: self.state.take_industry_message(),
            };
        }

        events::mark_finished_turn(&mut self.state, team);
        // The close is an observable state change (ADR §1.3).
        self.seq += 1;

        // The round close belongs to the caller: the machine does not run here.
        LocalTurnClose::Closed { over: false }
    }
    /// Shared body of the local turn closes ([`Self::end_local_turn`] and friends).
    ///
    /// It is `GameManager_RefreshOrders(team, check_production)`
    /// (`game_manager.cpp:838-891`): the end-of-turn economy pass that decides
    /// whether the turn may be transferred, then — only on `true` — `finished_turn`
    /// and `GameManager_TeamTurnTurnBased` (the turn close, the movement drain and
    /// the team-turn machine).
    ///
    /// `timer_zero` — see [`Self::end_local_turn_timed_out`]. `check_production` —
    /// `false` on an ordinary End Turn: a complex of `team` with a negative balance
    /// **interrupts** the transfer ([`LocalTurnClose::Interrupted`]), the turn stays
    /// open and the player reallocates; `true` passes the turn through the deficit
    /// (the timer and the AI retry).
    pub fn end_local_turn_with(
        &mut self,
        team: TeamId,
        timer_zero: bool,
        check_production: bool,
    ) -> LocalTurnClose {
        if !self.dispatcher.advances_turns() {
            return LocalTurnClose::Closed { over: false };
        }

        // A computer team may have closed its own turn **in-core** already
        // (`AiPlayer::CheckEndTurn` → `GameManager_RefreshOrders(player_team, true)`,
        // `aiplayer.cpp:2845-2848`). That pass has run, so the local close must not
        // run it a second time: only the machine step is left.
        let finished_in_core = self
            .state
            .teams
            .get(team.0 as usize)
            .is_some_and(|info| info.finished_turn);

        if !finished_in_core {
            // `GameManager_RefreshOrders`: the shortage gate and the end-of-turn
            // economy pass. A refused close leaves the turn open.
            if !self.state.refresh_orders(team, check_production) {
                // The turn transition attempt is an observable facade step, but the
                // state's team turn did not advance: bump the version only.
                self.seq += 1;
                return LocalTurnClose::Interrupted {
                    message: self.state.take_industry_message(),
                };
            }

            // `UnitsManager_TeamInfo[team].finished_turn = true` and the `06`
            // signal (`game_manager.cpp:868-880`). The team's own 06 is applied
            // synchronously, as `local.rs` did before (ADR §4).
            events::mark_finished_turn(&mut self.state, team);
            // Observation only (Ar9): the local turn close applies packet `06`
            // outside the command queue, so it feeds `commands_processed_total`
            // here under the catalog's `finished_turn` discriminator. Nothing
            // enters the state or the snapshot/CRC.
            #[cfg(feature = "telemetry")]
            crate::telemetry::record_command_processed(
                crate::telemetry::command_kind_label(crate::input::PacketKind::FinishedTurn),
                true,
            );
        }
        // The sequential loop closes every team turn through `GAME_STATE_9_END_TURN`
        // (`finish_turn` requires the phase; `06` itself sets it only in `TurnBased`).
        self.state.enter_end_turn();
        // `GameManager_TeamTurnTurnBased`/`GameManager_TeamTurnConcurrent`: the turn
        // close waits for the still-walking routes —
        // `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
        // (`game_manager.cpp:488-490`, `:549-558`). The walk itself is paced by the
        // simulation-wide movement budget (`GameState::movement_budget`) on every
        // tick, so the simulation walks a pixel exactly when the frame draws it (the
        // cell changes on the pixel border). The
        // machine runs on the tick that finishes the walk, i.e. the next team starts
        // after the movement — as in the oracle, where the same loop ends the drain.
        let pending = self.state.begin_end_turn_movement(team, timer_zero);
        // The turn transition is an observable state change (ADR §1.3): bump the
        // facade version once per atomic facade operation.
        self.seq += 1;

        if pending {
            // The turn stays open until the movement is finished: the caller keeps
            // ticking ([`Self::turn_close_pending`]).
            return LocalTurnClose::Closed { over: false };
        }

        self.state.end_closing_turn();
        LocalTurnClose::Closed {
            over: self.run_turn_machine(),
        }
    }
    /// Whether the local turn machine is waiting for the closing team's movement to
    /// finish ([`GameState::closing_turn_pending`]).
    ///
    /// **Channel:** presentation read, not simulation: the frame keeps the sprite of
    /// a closing team's unit on the simulation cell while this is `true`, and the
    /// application keeps ticking until the machine advances the turn.
    pub fn turn_close_pending(&self) -> bool {
        self.state.closing_turn_pending()
    }
    /// The team whose turn is closing (`GameState::closing_turn_team`).
    ///
    /// **Channel:** presentation read: the frame keeps the closing team on the
    /// simulation position for one more frame (the closing state ends on the tick
    /// that enters the last cell), like every routed unit.
    pub fn closing_turn_team(&self) -> Option<TeamId> {
        self.state.closing_turn_team()
    }
    /// Passes the closing drain has run (diagnostics and tests).
    pub fn closing_turn_passes(&self) -> u32 {
        self.state.closing_turn_passes()
    }
    /// Runs `GameState::next_team` until a team has to act (`Human`/`Computer`) or
    /// the match is over; `RoundClosed` continues into the next round (ADR §4).
    ///
    /// Returns `true` for [`TurnEvent::GameOver`].
    ///
    /// The peek values are taken **before** each step, as the application did in
    /// `local.rs:790-804`:
    ///
    /// * `previous_player_team` — `GameManager_PlayerTeam` before `next_team`
    ///   switches it for a human team;
    /// * `status` — `WinLoss_EvaluateStatus` before `finish_turn`, only when the
    ///   step is the closing one (`upcoming_team().is_none()`), and only reported
    ///   on [`TurnEvent::GameOver`] (ADR §3).
    pub(crate) fn run_turn_machine(&mut self) -> bool {
        loop {
            let previous_player_team = self.state.player_team;
            let closing = self.state.upcoming_team().is_none();
            let status =
                closing.then(|| victory::evaluate_status(&self.state, self.state.turn_counter));

            let event = self.state.next_team();

            self.bus.push(GameEvent::Turn(TurnNotice {
                event,
                previous_player_team,
                status: if event == TurnEvent::GameOver {
                    status
                } else {
                    None
                },
            }));

            match event {
                TurnEvent::Human(_) | TurnEvent::Computer(_) | TurnEvent::Driver(_) => {
                    return false
                }
                TurnEvent::GameOver => return true,
                TurnEvent::RoundClosed => {}
            }
        }
    }
    /// The barrier counters right after the rules phase.
    pub(crate) fn barrier_facts(&self) -> BarrierFacts {
        BarrierFacts {
            begin_turn: self.state.begin_turn_barrier(),
            end_turn: self.state.end_turn_barrier(),
            crc: self.state.crc_barrier(),
            state_sync: self.state.state_sync_indices,
            local_team: self.state.player_team,
            play_mode: self.state.play_mode,
        }
    }
    /// Reports an incoming chat line as an event.
    ///
    /// Chat is a UI report, so it is announced at submission time (the state also
    /// keeps `chat_log` for the HUD); the simulation application itself stays in
    /// the queue like every other command.
    pub(crate) fn notify_chat(&mut self, command: &Command) {
        if let Command::Chat(packet) = command {
            self.bus
                .push(GameEvent::Chat(packet.sender, packet.message.clone()));
        }
    }
}
