//! Command queue, event drains and barrier steppers.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// Applies a command right away — the **FSM channel** (stage C §5).
    ///
    /// **Channel:** local machine (A3) — the immediate packet entry. UI code never
    /// calls it: a UI intent goes through [`Self::submit`], so that the peers see it.
    ///
    /// The barrier FSM and the immediate command paths (`06`/`01`, decision A5)
    /// need the effect before the next `tick`, which the lockstep [`Self::submit`]
    /// cannot give (it only queues). The outcome is observable by the caller —
    /// exactly like `Remote_ReceiveNetPacket` — and the call is not a state
    /// version (`seq` unchanged), so it never shifts the snapshot/CRC.
    pub fn apply_now(&mut self, command: Command) -> ApplyOutcome {
        let outcome = events::apply_command(&mut self.state, &command);
        #[cfg(feature = "telemetry")]
        crate::telemetry::record_command_processed(
            crate::telemetry::command_kind_label(command.kind()),
            matches!(outcome, ApplyOutcome::Applied),
        );

        outcome
    }
    /// Applies the already queued commands — the **FSM/config boundary** (§5).
    ///
    /// `GameState::apply_pending_commands` at a configuration boundary where the
    /// caller must observe the queued lobby packets before the world is regenerated
    /// (`net::initialize_game` reads the mission supplies); the regular path
    /// applies the queue inside [`Self::tick`].
    pub fn flush_commands(&mut self) -> usize {
        self.state.apply_pending_commands()
    }
    /// `GameState::take_production_events` (`game.rs:2695`).
    pub fn take_production_events(&mut self) -> Vec<ProductionEvent> {
        self.state.take_production_events()
    }
    /// `GameState::take_research_events` (`game.rs:2075`).
    pub fn take_research_events(&mut self) -> Vec<ResearchEvent> {
        self.state.take_research_events()
    }
    /// `GameState::take_unit_sounds` (`game.rs:2083`).
    pub fn take_unit_sounds(&mut self) -> Vec<UnitSound> {
        self.state.take_unit_sounds()
    }
    /// `GameState::take_group_selection` (`game.rs`): the leader a just applied
    /// group-selection command focused — a UI report of `Access_MultiSelect` →
    /// `GameManager_MenuUnitSelect(parent)` and of the Shift+click branch.
    pub fn take_group_selection(&mut self) -> Option<UnitId> {
        self.state.take_group_selection()
    }
    /// Applies an authoritative state sync (packet 54) immediately — the **FSM
    /// channel** (stage C §5).
    ///
    /// Packet 54 is authoritative state, not an intent, so [`Self::submit_remote`]
    /// (`RemoteHandling::ApplyStateSync`) applies it without waiting for a tick;
    /// it counts as a state version, like that branch (owner decision 2).
    pub fn apply_state_sync(&mut self, packet: &StateSyncPacket) -> ApplyOutcome {
        let outcome = events::apply_state_sync(&mut self.state, packet);
        self.seq += 1;
        #[cfg(feature = "telemetry")]
        crate::telemetry::record_command_processed(
            crate::telemetry::STATE_SYNC_COMMAND_TYPE,
            matches!(outcome, ApplyOutcome::Applied),
        );

        outcome
    }
    /// Applies a barrier-consent packet (`00`/`52`/`45`) immediately — the **FSM
    /// channel** (stage C §5, decision A4).
    ///
    /// Barrier packets are read by the synchronous barrier wait
    /// (`net::wait_barrier`), so they cannot wait for the next `tick`; the state
    /// version is bumped, as for any observable state change.
    pub fn apply_barrier(&mut self, command: &Command) -> ApplyOutcome {
        let outcome = events::apply_command(&mut self.state, command);
        #[cfg(feature = "telemetry")]
        crate::telemetry::record_command_processed(
            crate::telemetry::command_kind_label(command.kind()),
            matches!(outcome, ApplyOutcome::Applied),
        );
        if outcome == ApplyOutcome::Applied {
            self.seq += 1;
        }
        outcome
    }
    /// `Remote_WaitBeginTurnAcknowledge`: `++Remote_FrameSyncCounter[team]` → 00.
    ///
    /// Stage B decision A1 (`game-universe-stage-b.md` §0.2): `GameState`'s
    /// steppers become `pub(crate)` in the final visibility cut, so the barrier FSM
    /// (`max_app::NetworkDispatcher`) steps them **only through this facade
    /// passthrough**. The body is a 1:1 call — the counter stays simulation state
    /// (`snapshot_bytes`). Returns the new counter.
    pub fn step_begin_turn_barrier(&mut self, team: TeamId) -> u8 {
        self.state.step_begin_turn_barrier(team)
    }
    /// `Remote_WaitEndTurnAcknowledge`: `++Remote_TurnIndices[team]` → 52.
    ///
    /// See [`Self::step_begin_turn_barrier`] (A1). Returns the new counter.
    pub fn step_end_turn_barrier(&mut self, team: TeamId) -> u8 {
        tracy_zone!("barrier_52_end_turn");

        self.state.step_end_turn_barrier(team)
    }
    /// `Remote_CheckDesync`: `++Remote_NextTurnIndices[team]` → 45.
    ///
    /// See [`Self::step_begin_turn_barrier`] (A1). Returns the new index.
    pub fn step_crc_barrier(&mut self, team: TeamId) -> u8 {
        tracy_zone!("barrier_45_crc");

        self.state.step_crc_barrier(team)
    }
}
