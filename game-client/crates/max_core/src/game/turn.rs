//! Team-turn machine, barriers and the simulation tick loop.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

impl GameState {
    /// `GameManager_AreTeamsFinishedTurn` (`game_manager.cpp:2520`) — the
    /// concurrent round barrier: every playing team has finished its turn.
    pub fn are_teams_finished_turn(&self) -> bool {
        self.first_unfinished_playing_slot().is_none()
    }
    /// The first playing slot whose team has not finished the round
    /// (`GameManager_AreTeamsFinishedTurn`); `None` — all playing teams finished.
    pub(crate) fn first_unfinished_playing_slot(&self) -> Option<usize> {
        (0..PLAYER_TEAM_COUNT).find(|&team| {
            let info = &self.teams[team];
            info.team_type != TeamKind::None
                && info.team_type != TeamKind::Eliminated
                && !info.finished_turn
        })
    }
    // -----------------------------------------------------------------------
    // Team-turn machine (`GameManager_TeamTurnTurnBased` /
    // `GameManager_TeamTurnConcurrent`, `GameManager_GameLoop`)
    // -----------------------------------------------------------------------

    /// The team the next [`Self::next_team`] call will start; `None` — the next
    /// call closes the round ([`TurnEvent::RoundClosed`]/[`TurnEvent::GameOver`]).
    ///
    /// Read-only peek: the application layer needs it for the values C++ takes
    /// *before* the transition (`WinLoss_Status` before `GameManager_TeamTurnFinish`,
    /// `GameManager_PlayerTeam` before `GameManager_UpdateGui` switches it).
    pub fn upcoming_team(&self) -> Option<TeamId> {
        (self.round_team..PLAYER_TEAM_COUNT).find_map(|team| {
            let kind = self.teams[team].team_type;
            (kind != TeamKind::None && kind != TeamKind::Eliminated).then_some(TeamId(team as u8))
        })
    }
    /// Enters a round of the turn machine: resets the round cursor, as
    /// `GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`
    /// (`game_manager.cpp:458`).
    ///
    /// The economy of every team is managed by [`Self::next_team`] at the start
    /// of that team's turn (`GameManager_ManageEconomy` inside the C++ loop).
    ///
    /// A **loaded** match does not use this entry: its starting slot is
    /// `GameManager_ActiveTurnTeam`, not `PLAYER_TEAM_RED`, and the economy of that
    /// team must not run again — see [`Self::resume_round`].
    pub(crate) fn begin_round(&mut self) {
        self.round_team = 0;
    }
    /// Resumes the team-turn machine at the saved active team after a V70 load
    /// (`GAME_STATE_10_LOAD_GAME`, `game_manager.cpp:458-480`).
    ///
    /// C++ starts the `for` loop of `GameManager_TeamTurnTurnBased` at
    /// `GameManager_ActiveTurnTeam` (`:458`), skips `GameManager_ManageEconomy`
    /// (`:462-464`) and `GameManager_ProgressBuildState` (`:2450/2468/2484`) for the
    /// loaded phase, and starts **one** team: the load branch breaks out of the loop
    /// after the first `GameManager_UpdateGui` (`:476-480`). This method is that one
    /// step of the loop body:
    ///
    /// * the round cursor is armed at `active_turn_team` (the slot V70 stores in
    ///   `SaveLoad_Load`, `saveload.cpp:905-910`), because the C++ loop variable is
    ///   not part of the save;
    /// * the first playing slot at or after it is started ([`Self::upcoming_team`]
    ///   skips `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`, as the C++ loop condition
    ///   does);
    /// * [`TeamTurnEntry::Resumed`] skips the economy/build-progress start-of-turn
    ///   work and keeps the loaded phase.
    ///
    /// Returns `None` when no playing slot is left at or after the saved active
    /// team — C++ then never enters the loop body (`for` bound reached).
    pub(crate) fn resume_round(&mut self) -> Option<TurnEvent> {
        // `GameManager_TeamTurnTurnBased` loop start for the load phase
        // (`game_manager.cpp:458`).
        self.round_team = usize::from(self.active_turn_team.0);
        let team = self.upcoming_team()?;
        Some(self.start_team(team, TeamTurnEntry::Resumed))
    }
    /// One step of the team-turn machine (`GameManager_TeamTurnTurnBased`,
    /// `game_manager.cpp:451-498`; `GameManager_TeamTurnConcurrent`,
    /// `game_manager.cpp:500-581`; the `GameManager_GameLoop` body, `:651-665`).
    ///
    /// Finds the next playing slot (skipping `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`),
    /// resets its `finished_turn`, runs `GameManager_ManageEconomy(team)` (round
    /// start only — a loaded match resumes through [`Self::resume_round`], which
    /// skips it), sets `GameManager_ActiveTurnTeam`/`GameManager_GameState` and, for
    /// a computer team, calls `Ai_BeginTurn(team)` — the `GameManager_UpdateGui`
    /// switch (`game_manager.cpp:2430-2488`). For a human team it switches
    /// `GameManager_PlayerTeam` (`:2445`) and returns [`TurnEvent::Human`].
    ///
    /// # Both play modes
    ///
    /// The port iterates the slots sequentially in **both** modes, because the
    /// caller owns the simulation ticks and several teams cannot be advanced
    /// "at once": a `SimultaneousMoves` round visits the same slots in the same
    /// order as a `TurnBased` one, so the observable state evolution does not
    /// depend on the mode (the C++ `TeamTurnConcurrent` economy/AI pass is
    /// expanded into the per-team turn starts, the same order RED..GRAY).
    /// The concurrent contract is kept where it is deterministic:
    ///
    /// * the round closes only through [`Self::end_round`], and in
    ///   `SimultaneousMoves` it additionally waits for the
    ///   [`Self::are_teams_finished_turn`] barrier (`TeamTurnConcurrent`'s
    ///   `while (!GameManager_AreTeamsFinishedTurn())`): if a playing team has
    ///   not finished, the cursor is re-armed on it instead of closing;
    /// * packets 00/52/45 stay with the caller ([`Self::step_begin_turn_barrier`],
    ///   [`Self::step_end_turn_barrier`], [`Self::step_crc_barrier`] and the
    ///   matching `*_barrier_reached` predicates), so `TurnBarrierFsm` keeps the
    ///   network wait/retransmit.
    pub(crate) fn next_team(&mut self) -> TurnEvent {
        loop {
            let Some(team) = self.upcoming_team() else {
                // Cursor exhausted: the concurrent oracle does not close the
                // round until every playing team finished (`TeamTurnConcurrent`).
                if self.play_mode == PlayMode::SimultaneousMoves && !self.are_teams_finished_turn()
                {
                    if let Some(slot) = self.first_unfinished_playing_slot() {
                        self.round_team = slot;
                        continue;
                    }
                }

                // `GameManager_GameLoop`: `GameManager_TeamTurnFinish` → next round.
                return if self.end_round() {
                    TurnEvent::GameOver
                } else {
                    TurnEvent::RoundClosed
                };
            };

            // A round start enters the team with its economy — the C++ loop body
            // (`game_manager.cpp:462-464`).
            return self.start_team(team, TeamTurnEntry::RoundStart);
        }
    }
    /// Starts the next playing team of the current round — the network Turn Based
    /// loop advances the teams one by one and keeps the round close
    /// (`finish_turn`) for the barrier phase, exactly as
    /// `GameManager_TeamTurnTurnBased` walks `PLAYER_TEAM_RED` → `GRAY`
    /// (`game_manager.cpp:451-498`).
    ///
    /// The difference from [`Self::next_team`] is the round close: this call stops
    /// after the last team (`None`), while `next_team` then runs
    /// `GameManager_TeamTurnFinish` (`finish_turn` + `begin_round`). A lockstep
    /// round closes only after the 52/54/45 barriers, so the caller owns that
    /// close.
    ///
    /// A started team runs `GameManager_ManageEconomy` and
    /// `GameManager_ProgressBuildState` for its own turn start
    /// (`TeamTurnEntry::RoundStart`, `:462-464`) and, for a computer team, its
    /// `Ai_BeginTurn` (`:2478`) — the only place a full AI turn starts.
    pub(crate) fn start_next_team(&mut self) -> Option<TurnEvent> {
        let team = self.upcoming_team()?;

        Some(self.start_team(team, TeamTurnEntry::RoundStart))
    }
    /// One started team of the loop body: `finished_turn` reset, the start-of-turn
    /// work selected by `entry`, `GameManager_ActiveTurnTeam`/phase, the round
    /// cursor moved past the team and the AI start.
    ///
    /// The caller owns the slot selection ([`Self::next_team`] scans a whole round,
    /// [`Self::start_next_team`] starts one team of a round, [`Self::resume_round`]
    /// starts exactly one saved slot).
    pub(crate) fn start_team(&mut self, team: TeamId, entry: TeamTurnEntry) -> TurnEvent {
        let slot = team.0 as usize;
        let kind = self.teams[slot].team_type;

        // `GameManager_TeamTurnTurnBased`: `finished_turn` is reset before
        // `GameManager_UpdateGui` (`game_manager.cpp:472`).
        self.teams[slot].finished_turn = false;

        if entry == TeamTurnEntry::RoundStart {
            // `GameManager_ManageEconomy(team)` + `GameManager_ProgressBuildState(team)`
            // of the team turn start (`game_manager.cpp:462-464`, `:2450/2468/2484`).
            // The load branch skips both: the economy of the saved team was already
            // applied before the save.
            self.start_team_turn(team);
        }

        // `GameManager_UpdateGui`: `GameManager_ActiveTurnTeam = team` (`:2411`).
        // The phase is `GAME_STATE_11_TURN_ACTIVE` on a round start (`:2423`), but
        // the loaded `SaveLoadMenu_GameState` on a resume (`:2417`); the port has no
        // 8/11 split (`InGame` is its active phase), so the loaded value is kept.
        self.active_turn_team = team;
        // A new turn belongs to the slot's configured leader again: the
        // `BuiltinForTurn` fallback of the previous turn does not outlive it
        // (`ai-plugin-design.md` §4.5).
        if let Some(fallback) = self.builtin_fallback.get_mut(slot) {
            *fallback = false;
        }
        if entry == TeamTurnEntry::RoundStart {
            self.game_state = GameStateType::InGame;
        }
        // The cursor moves past the started team: after the turn is closed
        // by packet 06 the next step continues with the following slot.
        self.round_team = slot + 1;

        match kind {
            TeamKind::Player => {
                // `TEAM_TYPE_PLAYER`: the local player owns the turn.
                self.player_team = team;
                TurnEvent::Human(team)
            }
            // Engine seam (`ai-plugin-design.md` §3.3): a slot led by an external
            // order source starts **without** `Ai_BeginTurn` and reports
            // `TurnEvent::Driver`; everything else about the turn start (economy,
            // phase, round cursor) is the same. The default map is all-`Builtin`,
            // so this arm never runs in a match that did not ask for a driver.
            TeamKind::Computer if self.slot_driver(team) == SlotDriver::External => {
                TurnEvent::Driver(team)
            }
            _ => {
                // `TEAM_TYPE_COMPUTER`: `Ai_BeginTurn(team)`. A local match
                // never has `TEAM_TYPE_REMOTE` teams, so the remote branch of
                // `GameManager_UpdateGui` has no event of its own here. C++ starts
                // the AI unconditionally, also for the load phase
                // (`game_manager.cpp:2478`).
                self.ai_begin_turn(team);
                TurnEvent::Computer(team)
            }
        }
    }
    /// `GameManager_TeamTurnFinish` (`game_manager.cpp:583`) and the transition
    /// to the next round: [`Self::finish_turn`] (victory check, `finished_turn`
    /// reset, score graph, `turn_counter += 1`, production/research turns),
    /// then [`Self::begin_round`].
    ///
    /// Returns `true` when the match is over
    /// ([`crate::victory::check_end_game_conditions`]) — then the turn counter
    /// stays and no next round is entered, as in C++.
    pub(crate) fn end_round(&mut self) -> bool {
        let over = self.finish_turn();

        if !over {
            self.begin_round();
        }

        over
    }
    /// The common end-of-turn barrier counter (packet 52) if **all** playing
    /// teams sent the same value — `Remote_ServerWaitBarrier`
    /// (`docs/protocol.md` §8.6: "waits until all remote teams send
    /// the same counter value").
    ///
    /// `None` — the barrier is not assembled yet (or the teams diverged).
    pub fn end_turn_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.turn_indices[team])
    }
    /// The common start-of-turn barrier counter (packet 00) — the analog of
    /// [`Self::end_turn_barrier`] by `Remote_FrameSyncCounter`
    /// (`Remote_WaitBeginTurnAcknowledge`, `remote.cpp:1876-1933`).
    ///
    /// `None` — not all playing teams entered the round with one counter.
    pub fn begin_turn_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.frame_sync_counter[team])
    }
    /// `Remote_StateSyncIndices[team]` — the last applied index of 54.
    #[cfg(test)]
    #[inline]
    pub fn state_sync_index(&self, team: TeamId) -> u8 {
        self.state_sync_indices
            .get(team.0 as usize)
            .copied()
            .unwrap_or(0)
    }
    /// The common next-turn number of the CRC barrier (packet 45): all playing
    /// teams agree. `None` — the barrier is not assembled (desync/waiting).
    pub fn crc_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.next_turn_indices[team])
    }
    // -----------------------------------------------------------------------
    // Barrier steppers (the local team's pre-increment, `remote.cpp`)
    //
    // The read-only `*_barrier()` above are the "all playing teams agree" view;
    // the "every peer reported this value" view the network FSM needs is below
    // (`*_barrier_reached`). Both stay in the deterministic core: the counters
    // are simulation state (`snapshot_bytes`), so the UI must not write them.
    // -----------------------------------------------------------------------

    /// `Remote_WaitBeginTurnAcknowledge`: `++Remote_FrameSyncCounter[team]` —
    /// the own team's 00 counter of the round (`remote.cpp`). Pre-increment like
    /// C++, so the first report is 1. Returns the new counter.
    pub(crate) fn step_begin_turn_barrier(&mut self, team: TeamId) -> u8 {
        let Some(counter) = self.frame_sync_counter.get(team.0 as usize).copied() else {
            return 0;
        };
        let counter = counter.wrapping_add(1);
        self.frame_sync_counter[team.0 as usize] = counter;
        counter
    }
    /// `Remote_WaitEndTurnAcknowledge`: `++Remote_TurnIndices[team]` — the own
    /// team's 52 counter of the round (`remote.cpp`). Returns the new counter.
    pub(crate) fn step_end_turn_barrier(&mut self, team: TeamId) -> u8 {
        let Some(counter) = self.turn_indices.get(team.0 as usize).copied() else {
            return 0;
        };
        let counter = counter.wrapping_add(1);
        self.turn_indices[team.0 as usize] = counter;
        counter
    }
    /// `Remote_CheckDesync`: `++Remote_NextTurnIndices[team]` — the own team's 45
    /// index of the round (`remote.cpp`). Returns the new index.
    pub(crate) fn step_crc_barrier(&mut self, team: TeamId) -> u8 {
        let Some(index) = self.next_turn_indices.get(team.0 as usize).copied() else {
            return 0;
        };
        let index = index.wrapping_add(1);
        self.next_turn_indices[team.0 as usize] = index;
        index
    }
    /// Packet 00 barrier: every remote team (`TEAM_TYPE_REMOTE`) reports
    /// `counter` in `Remote_FrameSyncCounter` (`Remote_WaitBeginTurnAcknowledge`,
    /// `remote.cpp:1876-1933`).
    pub fn begin_turn_barrier_reached(&self, counter: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.frame_sync_counter[team], counter)
    }
    /// Packet 52 barrier: every remote team reports `counter` in
    /// `Remote_TurnIndices` (`Remote_WaitEndTurnAcknowledge`).
    pub fn end_turn_barrier_reached(&self, counter: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.turn_indices[team], counter)
    }
    /// Packet 45 barrier: every remote team reports `index` in
    /// `Remote_NextTurnIndices` (`Remote_CheckDesync`).
    pub fn crc_barrier_reached(&self, index: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.next_turn_indices[team], index)
    }
    /// Whether every remote team (`TEAM_TYPE_REMOTE`) reports the expected value
    /// (`None` — trivially true, e.g. a local match).
    pub(crate) fn remote_barrier_reached(
        &self,
        value: impl Fn(&Self, usize) -> u8,
        expected: u8,
    ) -> bool {
        (0..PLAYER_TEAM_COUNT)
            .filter(|&team| self.teams[team].team_type == TeamKind::Remote)
            .all(|team| value(self, team) == expected)
    }
    /// `GameManager_RefreshOrders`: the team finished its turn — the phase
    /// becomes `GAME_STATE_9_END_TURN`, which [`Self::finish_turn`] requires.
    ///
    /// Packet 06 sets it for `TurnBased` only ([`crate::events::apply_command`],
    /// `remote.cpp:1949`); the sequential loop closes **every** team turn through
    /// this phase, so the caller forces it after 06 — the state change stays in
    /// the deterministic core.
    pub(crate) fn enter_end_turn(&mut self) {
        self.game_state = GameStateType::EndTurn;
    }
    /// The common barrier value by teams (`None` — no agreement).
    ///
    /// `None`/`Eliminated` teams do not participate (as in `Remote_ServerWaitBarrier`).
    pub(crate) fn common_barrier(&self, value: impl Fn(&Self, usize) -> u8) -> Option<u8> {
        let mut common: Option<u8> = None;

        for team in 0..PLAYER_TEAM_COUNT {
            let kind = self.teams[team].team_type;
            if kind == TeamKind::None || kind == TeamKind::Eliminated {
                continue;
            }

            match common {
                None => common = Some(value(self, team)),
                Some(expected) if expected == value(self, team) => {}
                Some(_) => return None,
            }
        }

        common
    }
    /// `GameManager_IsActiveTurn` (`game_manager.cpp:8296`).
    pub fn is_active_turn(&self, team: TeamId) -> bool {
        self.active_turn_team == team
            || self.play_mode == PlayMode::SimultaneousMoves
            || self.play_mode == PlayMode::Unknown
            || self.teams[team.0 as usize].team_type == TeamKind::Remote
    }
    /// Who leads `team`'s slot ([`SlotDriver`]) — `Builtin` for an out-of-range slot.
    ///
    /// The map is the engine seam of `ai-plugin-design.md` §3.3; it is read only by
    /// [`Self::start_team`] and by `Ai_CheckEndTurn`, so the engine never learns what
    /// a driver *is* (N3, N9).
    #[inline]
    pub fn slot_driver(&self, team: TeamId) -> SlotDriver {
        self.slot_drivers
            .get(usize::from(team.0))
            .copied()
            .unwrap_or(SlotDriver::Builtin)
    }
    /// Assigns the slot leader ([`SlotDriver`]).
    ///
    /// Install/config call, not a command: the assignment belongs to the match setup
    /// (`LocalSetup::team_drivers` locally, the lobby/server configuration remotely)
    /// and is deliberately **not** part of the snapshot/CRC — the simulation state
    /// does not depend on it, only which events the turn machine reports.
    pub fn set_slot_driver(&mut self, team: TeamId, driver: SlotDriver) {
        if let Some(slot) = self.slot_drivers.get_mut(usize::from(team.0)) {
            *slot = driver;
        }
    }
    /// Whether the port's own AI runs `team`'s current turn — the built-in slot, or an
    /// external slot whose turn the fallback ladder handed over
    /// ([`Self::begin_builtin_fallback`]).
    #[inline]
    pub fn builtin_drives_turn(&self, team: TeamId) -> bool {
        self.slot_driver(team) == SlotDriver::Builtin
            || self
                .builtin_fallback
                .get(usize::from(team.0))
                .copied()
                .unwrap_or(false)
    }
    /// Hands `team`'s **current** turn to the port's own AI — the `BuiltinForTurn`
    /// fallback of `ai-plugin-design.md` §4.5.
    ///
    /// The slot stays `SlotDriver::External` (the driver keeps it for the following
    /// turns), but `Ai_BeginTurn` runs now and `Ai_CheckEndTurn` is allowed to close
    /// this turn (the flag is reset by the next [`Self::start_team`]). The flag is
    /// match runtime state and **not** part of the snapshot/CRC.
    ///
    /// Returns `false` when the slot is not `External` (nothing to hand over).
    pub fn begin_builtin_fallback(&mut self, team: TeamId) -> bool {
        if self.slot_driver(team) != SlotDriver::External {
            return false;
        }

        let Some(slot) = self.builtin_fallback.get_mut(usize::from(team.0)) else {
            return false;
        };
        *slot = true;

        self.ai_begin_turn(team);

        true
    }
    /// `GameManager_TeamTurnFinish` (`game_manager.cpp:583`) — closing the turn:
    /// victory/defeat check (P7), `finished_turn` reset, score graph,
    /// turn counter.
    ///
    /// Returns `true` if the game is over
    /// ([`crate::victory::check_end_game_conditions`] — a port of
    /// `menu_check_end_game_conditions`): then C++ does not reset
    /// `finished_turn` and does not increment the turn counter.
    pub(crate) fn finish_turn(&mut self) -> bool {
        if self.game_state != GameStateType::EndTurn {
            return false;
        }
        self.game_state = GameStateType::InGame;

        // `menu_check_end_game_conditions(GameManager_TurnCounter, …, false)`.
        if crate::victory::check_end_game_conditions(self) {
            return true;
        }

        for team in 0..PLAYER_TEAM_COUNT {
            self.teams[team].finished_turn = false;
        }

        self.update_score_graph();
        self.turn_counter += 1;

        // `GameManager_TeamTurnFinish` → the next round's `GameManager_UpdateGui`:
        // in a **sequential** (local/hot-seat) match each team's
        // `ManageEconomy`/`ProgressBuildState` pair runs at its own turn start
        // ([`Self::start_team_turn`] from `start_team`). The network **Turn Based**
        // loop does the same: it starts every team of the round through
        // [`Self::start_next_team`], so its round close only runs the turn finish.
        // A **concurrent** network round (`SimultaneousMoves`) never starts a team
        // individually, so the C++ `TeamTurnConcurrent` pass is expanded here:
        // `ManageEconomy` for every team, then `ProgressBuildState` for every team
        // (`game_manager.cpp:507-522`, `Leader`/`UpdateGui`); every computer team
        // also starts its `Ai_BeginTurn` (`:524-528`).
        self.production_events.clear();
        self.research_events.clear();
        self.industry_message = None;

        if self.network_game && self.play_mode != PlayMode::TurnBased {
            for team in 0..PLAYER_TEAM_COUNT {
                let kind = self.teams[team].team_type;
                if kind == TeamKind::None || kind == TeamKind::Eliminated {
                    continue;
                }

                let team_id = TeamId(team as u8);
                self.start_team_turn(team_id);
                if kind == TeamKind::Computer {
                    self.ai_begin_turn(team_id);
                }
            }
        }

        false
    }
    /// Takes the production events of the last turn (for the HUD log).
    pub(crate) fn take_production_events(&mut self) -> Vec<crate::production::ProductionEvent> {
        std::mem::take(&mut self.production_events)
    }
    /// Appends a line to the complex power message — C++
    /// `ComposeIndustryMessage`/`DrawResourceMessage`
    /// (`production_manager.cpp:308-330/792-804`).
    pub fn push_industry_message(&mut self, message: impl Into<String>) {
        let message = message.into();

        if message.is_empty() {
            return;
        }

        match &mut self.industry_message {
            Some(buffer) => {
                if !buffer.ends_with('\n') {
                    buffer.push('\n');
                }
                buffer.push_str(&message);
            }
            None => self.industry_message = Some(message),
        }
    }
    /// Takes the accumulated power message (for `hud.hint`).
    pub(crate) fn take_industry_message(&mut self) -> Option<String> {
        self.industry_message.take()
    }
    // -----------------------------------------------------------------------
    // Tick loop (DESIGN §5.1, `GameManager_ProcessTick`, `game_manager.cpp:5144`)
    // -----------------------------------------------------------------------

    /// One simulation tick.
    ///
    /// Order (C++ `GameManager_ProcessTick`):
    /// 1. `PathsManager.PollResults()` — path results (P5);
    /// 2. apply input commands (`Remote_Synchronize`/`ProcessNetPackets`);
    /// 3. if the phase ≠ `TURN_ACTIVE` — `UnitsManager_ProcessOrders()`;
    /// 4. if the phase ≠ `TURN_ACTIVE` and there is no `OrdersPending`: `Ai_CheckReactions`
    ///    via the `update_flag` alternation, `DispatchJobs`, `Ai_CheckReactions`,
    ///    `Ai_CheckEndTurn`.
    pub(crate) fn tick(&mut self) {
        tracy_zone!("GameState::tick");

        // Combat sounds accumulate until the client reads them (`App::collect_combat_sounds`
        // right after the tick). Headless runs do not take them, so the queue
        // is trimmed: events are a UI report, not game state.
        const MAX_UNIT_SOUNDS: usize = 256;
        if self.unit_sounds.len() > MAX_UNIT_SOUNDS {
            let excess = self.unit_sounds.len() - MAX_UNIT_SOUNDS;
            self.unit_sounds.drain(0..excess);
        }

        // 1. `ResourceManager_GetPathsManager().PollResults()` — P5.
        self.poll_path_results();

        // 2. Input commands: in arrival order.
        self.apply_pending_commands();

        // 3. Orders. Every routed unit receives the movement budget of this tick
        //    before the pass; the pass advances at most that many whole pixels and
        //    charges them as it moves. The simulation walks the route at the visual
        //    pace ([`MOVEMENT_CELLS_PER_SECOND`]) in **every** phase, so the frame
        //    can draw each unit on the simulation pixel and a shot/intercept always
        //    lands where the sprite is.
        if self.game_state != GameStateType::TurnActive {
            self.grant_movement_budget();
            self.process_orders();
        }

        // 4. AI reactions and end of turn.
        if self.game_state != GameStateType::TurnActive && !self.orders_pending {
            if self.update_flag {
                self.check_reactions();
            }

            self.update_flag = !self.update_flag;

            self.dispatch_path_jobs();
            self.check_reactions();
            self.check_end_turn();
        }
    }
    /// Applies all accumulated commands via [`crate::events::apply_command`].
    pub(crate) fn apply_pending_commands(&mut self) -> usize {
        crate::events::apply_pending(self)
    }
    /// Enqueues a command (in receive order).
    pub(crate) fn enqueue(&mut self, command: Command) {
        self.commands.push(command);
    }
    /// `ResourceManager_GetPathsManager().PollResults()` — P5 pathfinding.
    ///
    /// Synchronously computes and applies all requests in submission order
    /// (DESIGN risk 2): the `GameState::path_requests` queue.
    pub(crate) fn poll_path_results(&mut self) {
        crate::pathfinding::poll_results(self);
    }
    /// `ResourceManager_GetPathsManager().DispatchJobs()` — in the synchronous model
    /// the work is done in [`Self::poll_path_results`]; the call site is kept
    /// so that the tick order matches C++ (DESIGN §5.1).
    pub(crate) fn dispatch_path_jobs(&mut self) {
        crate::pathfinding::dispatch_jobs(self);
    }
    /// `Ai_CheckReactions` (`ai.cpp:407`) — AI reactions to spotted targets,
    /// processing the reminder queue via the `Ai_AiReactionState` alternation.
    pub(crate) fn check_reactions(&mut self) {
        tracy_zone!("check_reactions");

        crate::ai::ai_check_reactions(self);
    }
    /// `Ai_CheckEndTurn` (`ai.cpp:239)` — checking end-of-turn conditions.
    ///
    /// For computer teams the decision is made by the AI player
    /// (`AiPlayer::CheckEndTurn`); humans and remote teams finish the turn
    /// with packet 06.
    pub(crate) fn check_end_turn(&mut self) {
        crate::ai::ai_check_end_turn(self);
    }
}
