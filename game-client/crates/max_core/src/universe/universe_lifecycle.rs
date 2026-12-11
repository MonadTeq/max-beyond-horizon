//! Construction, dispatcher plumbing, submission and the tick.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// Wraps an existing state with a dispatcher (crate-internal: the public
    /// constructors are [`Self::with_dispatcher`],
    /// [`Self::with_setup_and_dispatcher`] and `GameUniverse::<LocalDispatcher>`'s
    /// `with_setup`/`from_save`).
    pub(crate) fn new(state: GameState, dispatcher: D) -> Self {
        Self {
            state,
            dispatcher,
            seq: 0,
            outgoing: Vec::new(),
            bus: EventBus::default(),
        }
    }
    /// An empty world with the given dispatcher (network-FSM/test harness).
    pub fn with_dispatcher(dispatcher: D) -> Self {
        Self::new(GameState::new(), dispatcher)
    }
    /// A world from `GameState::with_setup` with an explicit dispatcher (A3).
    ///
    /// This is the common world generator of the local and the network
    /// constructors: only the dispatcher differs, so the canonical world bytes are
    /// the same. `GameUniverse::<LocalDispatcher>::with_setup` delegates here with
    /// [`LocalDispatcher`].
    pub fn with_setup_and_dispatcher(
        map: Map,
        team_kinds: [TeamKind; PLAYER_TEAM_COUNT],
        dispatcher: D,
    ) -> Self {
        Self::new(GameState::with_setup(map, team_kinds), dispatcher)
    }
    /// Replaces the world with a fresh `GameState::with_setup` state, keeping the
    /// dispatcher (stage C §4.1, A3).
    ///
    /// The counterpart of [`Self::with_setup_and_dispatcher`] for a universe that
    /// already owns its transport policy: the common world generator of the local
    /// and the network constructors writes the generated state **in place**, so the
    /// large state is never returned or moved by value. The facade counters
    /// (`seq`, `outgoing`) and the event bus start over — exactly the state after
    /// the constructor above, so the canonical bytes are identical.
    pub fn reset_world(&mut self, map: Map, team_kinds: [TeamKind; PLAYER_TEAM_COUNT]) {
        self.state = GameState::with_setup(map, team_kinds);
        self.seq = 0;
        self.outgoing.clear();
        self.bus = EventBus::default();
    }
    /// The transport policy stored in this universe (A2).
    ///
    /// This is the documented entry point of the asynchronous driver (the network
    /// game loop): the driver owns the barrier FSM, reads the world through
    /// [`Self::snapshot`] and pairs this accessor with [`Self::drain_outgoing`] and
    /// [`Self::submit_remote`]. The dispatcher is **facade** state: it never enters
    /// `GameState::snapshot_bytes` or any CRC (ADR §3, guardrails 6).
    pub fn dispatcher(&self) -> &D {
        &self.dispatcher
    }
    /// The transport policy stored in this universe, mutable (A2) — see
    /// [`Self::dispatcher`].
    pub fn dispatcher_mut(&mut self) -> &mut D {
        &mut self.dispatcher
    }
    /// Who leads `team`'s slot — see [`crate::game::SlotDriver`].
    ///
    /// Install/config read: the assignment is match configuration, not simulation
    /// state (it is not part of the snapshot/CRC), so it stays outside the command
    /// channel.
    pub fn slot_driver(&self, team: TeamId) -> crate::game::SlotDriver {
        self.state.slot_driver(team)
    }
    /// Assigns `team`'s slot leader — the **install channel** (`App::start_local_game`
    /// from `LocalSetup::team_drivers`; the server from its session configuration).
    ///
    /// Must be called **before** the slot's turn starts: the decision is taken by the
    /// turn machine in [`crate::game::GameState::start_team`], which reports
    /// [`crate::game::TurnEvent::Driver`] instead of
    /// [`crate::game::TurnEvent::Computer`] and skips `Ai_BeginTurn`.
    pub fn set_slot_driver(&mut self, team: TeamId, driver: crate::game::SlotDriver) {
        self.state.set_slot_driver(team, driver);
    }
    /// Hands `team`'s current turn to the port's own AI — the `BuiltinForTurn`
    /// fallback of `ai-plugin-design.md` §4.5.
    ///
    /// The **local machine** channel: the driver host decides the fallback
    /// (`FallbackPolicy`), the application calls this for the slot. `Ai_BeginTurn`
    /// runs immediately and the built-in AI may close that turn (`Ai_CheckEndTurn`);
    /// the slot keeps `SlotDriver::External`, so the driver leads the following turns
    /// again. Returns `false` for a slot that is not `External`.
    pub fn begin_builtin_fallback(&mut self, team: TeamId) -> bool {
        self.state.begin_builtin_fallback(team)
    }
    /// Accepts a command: routes it and puts it into the simulation queue.
    ///
    /// **Channel:** lockstep (A3) — the command entry of a match. UI code writes
    /// here; the install API never routes commands.
    ///
    /// `submit` is **not** `apply_command`: the mutation happens in [`Self::tick`]
    /// through `events::apply_pending` → `apply_command`, strictly in receive order
    /// (ADR §1 item 1). The one-tick shift of `06`/lobby commands is the accepted
    /// price of the single path (owner decision 2).
    pub fn submit(&mut self, cmd: Command) -> SubmitOutcome {
        // The clone keeps the full command for `CommandRejected` diagnostics
        // (owner decision 7); submissions are user input, not a per-tick cost.
        match self.dispatcher.route(cmd.clone()) {
            RoutedCommand::Local(command) => {
                self.notify_chat(&command);
                self.state.enqueue(command);
                SubmitOutcome::Accepted
            }
            RoutedCommand::Broadcast(command) => {
                self.notify_chat(&command);
                self.state.enqueue(command.clone());
                self.outgoing.push(NetworkCommand::Command(command));
                SubmitOutcome::Accepted
            }
            RoutedCommand::Drop => {
                self.bus.push(GameEvent::CommandRejected {
                    cmd,
                    outcome: ApplyOutcome::Ignored,
                    tick: self.seq,
                    source: RejectSource::DroppedByRoute,
                });
                SubmitOutcome::Dropped
            }
        }
    }
    /// One simulation step (a step, not a loop; Q23).
    ///
    /// **Channel:** shared clock (A3) — the step of the lockstep channel and of the
    /// local machine alike; it is not a rendering or input entry.
    ///
    /// Phases (ADR §5), all after the simulation itself:
    ///
    /// 1. **rules/counters** — [`GameState::tick`] wraps the whole existing
    ///    sequence (path results, `apply_pending_commands`, `process_orders`, AI).
    ///    The facade must not decompose it: `poll_path_results`/`dispatch_path_jobs`
    ///    are private, and stage A forbids changes in `game.rs`;
    /// 2. **barriers** — [`BarrierFacts`] is built right after the rules phase and
    ///    before the checksum (owner item 3);
    /// 3. **version** — `seq += 1`;
    /// 4. **events** — the UI/QA reports of the step are taken from the state and
    ///    pushed into the buffer;
    /// 5. **outgoing** — `dispatcher.plan(&facts)`.
    ///
    /// The barrier steppers (`step_begin_turn_barrier`/`step_end_turn_barrier`/
    /// `step_crc_barrier`) are **not** called here: their only production callers
    /// are in `max_app::net` (the barrier FSM). Stepping them in a local match would
    /// change `snapshot_bytes` (ADR §2, guardrail 7).
    ///
    /// Telemetry (Ar9/D13, `docs/qa/test-infrastructure-design.md` §11.3): the
    /// `game.tick` DEBUG span carries `tick_number`/`active_team`; the wall time
    /// is measured here in the facade, never in `GameState` (HR-3.4). Both are
    /// observation only — `snapshot_bytes`/CRC are untouched (§11.4).
    #[tracing::instrument(
        name = "game.tick",
        level = "debug",
        skip_all,
        fields(
            tick_number = self.state.turn_counter,
            active_team = %crate::telemetry::team_label(self.state.active_turn_team)
        )
    )]
    pub fn tick(&mut self) {
        tracy_zone!("GameUniverse::tick");
        #[cfg(feature = "telemetry")]
        let started = std::time::Instant::now();

        // Phases 1-3 of the owner table: the unchanged simulation tick.
        self.state.tick();

        // The turn close of the local machine (`GameState::ClosingTurn`): the closing
        // team has finished walking, so the machine advances to the next team — the
        // oracle runs it right after the
        // `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();` loop
        // (`game_manager.cpp:488-490`). The notices go to the event stream of this
        // tick, so the application sees the turn change on the frame the movement
        // ended.
        if self.state.closing_turn_active() && !self.state.closing_turn_pending() {
            self.state.end_closing_turn();
            self.run_turn_machine();
            self.seq += 1;
        }

        // Barrier facts: after the rules phase, before the checksum (owner item 3).
        let facts = self.barrier_facts();

        // Phase 4: the facade version (never part of the snapshot/CRC).
        self.seq += 1;

        // Phase 5: the UI/QA reports of this step.
        for event in self.state.take_production_events() {
            self.bus.push(GameEvent::Production(event));
        }
        for event in self.state.take_research_events() {
            self.bus.push(GameEvent::Research(event));
        }
        for sound in self.state.take_unit_sounds() {
            self.bus.push(GameEvent::Sound(sound));
        }
        for unit in self.state.take_spotted_reports() {
            self.bus.push(GameEvent::EnemySpotted { unit });
        }
        for report in self.state.take_sabotage_reports() {
            self.bus.push(GameEvent::Sabotage(report));
        }
        for report in self.state.take_sabotage_failures() {
            self.bus.push(GameEvent::SabotageFailed(report));
        }
        for notice in self.state.take_combat_notices() {
            self.bus.push(GameEvent::Combat(notice));
        }
        for unit in self.state.take_reaction_fire_reports() {
            self.bus.push(GameEvent::ReactionFire { unit });
        }
        for unit in self.state.take_submarine_spotted_reports() {
            self.bus.push(GameEvent::SubmarineSpotted { unit });
        }
        for team in self.state.take_gold_earned_reports() {
            self.bus.push(GameEvent::GoldEarned { team });
        }
        for unit in self.state.take_ammo_low_reports() {
            self.bus.push(GameEvent::AmmoLow { unit });
        }
        for team in self.state.take_enemy_ecosphere_reports() {
            self.bus.push(GameEvent::EnemyEcosphere { team });
        }
        if let Some(message) = self.state.take_industry_message() {
            self.bus.push(GameEvent::Industry(message));
        }

        // Phase 6: the transport plan.
        //
        // The plan is **extended**, not replaced: a `submit(Broadcast)` packet is
        // queued at submission time and must survive the following `tick`
        // (decision A2: `NetworkDispatcher::plan` returns `vec![]`). `drain_outgoing`
        // takes everything accumulated since the previous drain.
        self.outgoing.extend(self.dispatcher.plan(&facts));

        #[cfg(feature = "telemetry")]
        {
            // The whole-step wall time is attributed to the `begin` phase until the
            // tick reports its sub-phases (telemetry-catalog §3/§8.4).
            crate::telemetry::record_tick_duration("begin", started.elapsed().as_secs_f64());

            // `units_active` is re-derived from the unit lists at the turn end of
            // every facade tick (telemetry-catalog §3: spawn/destroy + turn end).
            let mut counts = [0u64; crate::game::TEAM_SLOTS];
            for id in self.state.unit_ids_in_order() {
                if let Some(unit) = self.state.unit(id) {
                    if let Some(count) = counts.get_mut(unit.team.0 as usize) {
                        *count += 1;
                    }
                }
            }
            for (index, count) in counts.iter().enumerate() {
                crate::telemetry::record_units_active(crate::team::TeamId(index as u8), *count);
            }
        }
    }
    /// The current borrowed snapshot.
    pub fn snapshot(&self) -> StateRef<'_> {
        StateRef { state: &self.state }
    }
    /// The changes since `seq`; `None` when the caller is already up to date.
    pub fn delta_since(&self, seq: u64) -> Option<StateDelta<'_>> {
        if seq >= self.seq {
            return None;
        }

        Some(StateDelta {
            from_seq: seq,
            seq: self.seq,
            checksum: crc::state_digest(&self.state),
            state: self.snapshot(),
        })
    }
    /// The current state version.
    pub const fn seq(&self) -> u64 {
        self.seq
    }
    /// A fresh cursor at the current end of the event buffer.
    pub fn subscribe(&self) -> EventStream {
        EventStream {
            cursor: self.bus.position(),
        }
    }
    /// Takes the outgoing DTOs planned by the last [`Self::tick`].
    ///
    /// **Channel:** lockstep (A3) — the write half of the transport; the driver
    /// pairs it with [`Self::submit_remote`].
    pub fn drain_outgoing(&mut self) -> Vec<NetworkCommand> {
        std::mem::take(&mut self.outgoing)
    }
    /// Applies a DTO that arrived from a peer.
    ///
    /// **Channel:** lockstep (A3) — the read half of the transport; the driver
    /// pairs it with [`Self::drain_outgoing`].
    ///
    /// * a replayed command is queued (applied at the next tick);
    /// * a barrier-consent packet `00`/`52`/`45` is applied **immediately**
    ///   (decision A4): the barrier wait reads the consent counters without
    ///   ticking, so a queued barrier would time out;
    /// * an authoritative state sync (packet 54) is applied **immediately** and
    ///   counts as a state version (owner decision 2).
    pub fn submit_remote(&mut self, cmd: RemoteCommand) {
        match self.dispatcher.receive(cmd) {
            RemoteHandling::Replay(command) => {
                self.notify_chat(&command);
                self.state.enqueue(command);
            }
            RemoteHandling::ApplyBarrier(command) => {
                self.apply_barrier(&command);
            }
            RemoteHandling::ApplyStateSync(packet) => {
                self.apply_state_sync(&packet);
            }
            RemoteHandling::Ignore => {}
        }
    }
}
