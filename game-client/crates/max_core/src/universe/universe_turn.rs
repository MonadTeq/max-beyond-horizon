//! Team-turn steps, research, AI hooks, combat and production orders.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// `GameManager_ManageEconomy` (`game.rs:1886`) — the start-of-turn economy
    /// pass (`start_turn` in `tests/support/mod.rs`).
    pub fn manage_economy(&mut self, team: TeamId) {
        self.state.manage_economy(team);
    }
    /// `GameManager_TeamTurnTurnBased` step (`game.rs:2400`); returns the
    /// transition so the harness can observe `Human`/`Computer`/`RoundClosed`/
    /// `GameOver` without touching the state.
    pub fn next_team(&mut self) -> TurnEvent {
        self.state.next_team()
    }
    /// Starts the next playing team of the **current** round and leaves the round
    /// close to the caller — the network Turn Based loop of a lockstep round.
    ///
    /// `None` — every playing team of the round has taken its turn; the round is
    /// closed by [`Self::finish_turn`] after the 52/54/45 barriers
    /// (`GameManager_TeamTurnTurnBased`, `game_manager.cpp:451-498`).
    pub fn start_next_team(&mut self) -> Option<TurnEvent> {
        self.state.start_next_team()
    }
    /// Round entry `GameManager_TeamTurnTurnBased` (`game.rs:2336`).
    pub fn begin_round(&mut self) {
        self.state.begin_round();
    }
    /// `GameManager_TeamTurnFinish` (`game.rs:2486`); `true` when the match is
    /// over.
    pub fn end_round(&mut self) -> bool {
        self.state.end_round()
    }
    /// Load entry (`game.rs:2361`): starts the saved active team without a second
    /// economy pass; `None` when no playing slot is left.
    pub fn resume_round(&mut self) -> Option<TurnEvent> {
        self.state.resume_round()
    }
    /// Enters `GAME_STATE_9_END_TURN` (`game.rs:2607`) — the phase
    /// [`Self::finish_turn`] requires.
    pub fn enter_end_turn(&mut self) {
        self.state.enter_end_turn();
    }
    /// `GameManager_TeamTurnFinish` (`game.rs:2649`); `true` when the match is
    /// over.
    pub fn finish_turn(&mut self) -> bool {
        self.state.finish_turn()
    }
    /// `Access_UpdateVisibilityStatus` (`ai/threat.rs:859`).
    pub fn update_visibility_status(&mut self, reset_visibility: bool) {
        self.state.update_visibility_status(reset_visibility);
    }
    /// `UnitInfo::SpotByTeam` + `Ai_UnitSpotted` (`ai/mod.rs:296`).
    pub fn spot_by_team(&mut self, id: UnitId, team: TeamId) {
        self.state.spot_by_team(id, team);
    }
    /// `GameState::take_industry_message` (`game.rs:2721`) — the UI report queue.
    pub fn take_industry_message(&mut self) -> Option<String> {
        self.state.take_industry_message()
    }
    /// `GameState::advance_research` (`game.rs:2064`) — the research turn.
    pub fn advance_research(&mut self, team: TeamId) -> Vec<crate::research::ResearchEvent> {
        self.state.advance_research(team)
    }
    /// `research::research_new_turn` (`research.rs`) — one research-centre turn
    /// over the team's economy and counters.
    pub fn research_new_turn(&mut self, team: TeamId) -> Vec<crate::research::ResearchEvent> {
        crate::research::research_new_turn(
            &mut self.state.team_units[team.0 as usize],
            &mut self.state.teams[team.0 as usize],
            team,
        )
    }
    /// `GameState::ai_begin_turn` (`ai/mod.rs:429`) — the AI turn start.
    pub fn ai_begin_turn(&mut self, team: TeamId) {
        self.state.ai_begin_turn(team);
    }
    /// Forces a computer team's turn closed — the analog of
    /// `GameManager_RefreshOrders(team, true)` in the AI's `> 120` retry branch
    /// (`aiplayer.cpp:2845-2848`).
    ///
    /// The network Turn Based loop calls it when the fixed 20 s AI budget expires,
    /// so a busy or stuck AI can never hold the round. Returns `false` when the
    /// team is not a playing computer or its `finished_turn` is already set.
    pub fn force_finish_ai_turn(&mut self, team: TeamId) -> bool {
        let closed = self.state.force_finish_ai_turn(team);

        if closed {
            // The turn transition is an observable state change: bump the facade
            // version once per atomic facade operation.
            self.seq += 1;
        }

        closed
    }
    /// `GameState::update_map_status` (`ai/threat.rs:708`) — the scan of one unit.
    pub fn update_map_status(&mut self, id: UnitId, mode: bool) {
        self.state.update_map_status(id, mode);
    }
    /// `GameState::ai_append_task` (`ai/mod.rs:240`) — the scenario task writer.
    pub fn ai_append_task(
        &mut self,
        team: TeamId,
        parent: Option<u32>,
        priority: u16,
        kind: crate::ai::TaskKind,
    ) -> u32 {
        self.state.ai_append_task(team, parent, priority, kind)
    }
    /// `GameState::ai_remind_move_finished` (`ai/mod.rs:260`).
    pub fn ai_remind_move_finished(&mut self, unit: UnitId, priority: bool) {
        self.state.ai_remind_move_finished(unit, priority);
    }
    /// `GameState::execute_reminders` (`ai/mod.rs:353`).
    pub fn execute_reminders(&mut self) -> bool {
        self.state.execute_reminders()
    }
    /// `TaskManager::begin_turn` through the temporary task-manager split
    /// (`GameState::with_task_manager`, `ai/mod.rs:229`) — the scenario harness
    /// drives the task manager turn directly.
    pub fn ai_task_begin_turn(&mut self, team: TeamId) {
        self.state
            .with_task_manager(|task_manager, world| task_manager.begin_turn(world, team));
    }
    /// `TaskManager::end_turn` through `GameState::with_task_manager`.
    pub fn ai_task_end_turn(&mut self, team: TeamId) {
        self.state
            .with_task_manager(|task_manager, world| task_manager.end_turn(world, team));
    }
    /// `TaskManager::attach_task_to_unit` through `GameState::with_task_manager`.
    pub fn ai_attach_task_to_unit(&mut self, unit: UnitId, task: u32) {
        self.state
            .with_task_manager(|task_manager, _| task_manager.attach_task_to_unit(unit, task));
    }
    /// `UnitInfo::RemoveTasks` (`unitinfo.cpp:1325`) — drop every AI task of the
    /// unit. C++ calls it from `UnitsManager_Popup_OnClick_Auto`
    /// (`units_manager.cpp:602`) when the Auto mode is switched off and from
    /// `TaskAutoSurvey::Execute` when there is nothing left to survey.
    pub fn ai_remove_unit_tasks(&mut self, unit: UnitId) {
        self.state
            .with_task_manager(|task_manager, world| task_manager.remove_unit_tasks(world, unit));
    }
    /// `Ai_EnableAutoSurvey` (`ai.cpp:184`) — create `TaskAutoSurvey` for the unit
    /// (`UnitsManager_Popup_OnClick_Auto`, `units_manager.cpp:598-599`).
    pub fn ai_enable_auto_survey(&mut self, unit: UnitId) {
        self.state.ai_enable_auto_survey(unit);
    }
    /// `GameState::add_to_draw_list` (`game.rs:1117`) — the V70 draw-list writer.
    pub fn add_to_draw_list(&mut self, id: UnitId) {
        self.state.add_to_draw_list(id);
    }
    /// `GameState::process_orders` (`game.rs:1780`) — the rules phase of one tick.
    ///
    /// Telemetry (Ar9/D13): the `game.process_orders` DEBUG span carries
    /// `tick_number`/`active_team`/`list_kind` (`all`: one pass over the five
    /// lists) and its wall time is recorded as the `orders` phase of
    /// `game_tick_duration_seconds`. Observation only — no state is read for the
    /// simulation and `snapshot_bytes`/CRC are untouched.
    #[tracing::instrument(
        name = "game.process_orders",
        level = "debug",
        skip_all,
        fields(
            tick_number = self.state.turn_counter,
            active_team = %crate::telemetry::team_label(self.state.active_turn_team),
            list_kind = "all"
        )
    )]
    pub fn process_orders(&mut self) {
        #[cfg(feature = "telemetry")]
        let started = std::time::Instant::now();
        self.state.process_orders();
        #[cfg(feature = "telemetry")]
        crate::telemetry::record_tick_duration("orders", started.elapsed().as_secs_f64());
    }
    /// `GameState::push_message` (`save_write.rs:857`) — the V70 message-log writer.
    pub fn push_message(&mut self, team: u8, text: &str, point: Point, unit: Option<UnitId>) {
        self.state.push_message(team, text, point, unit);
    }
    /// `combat::attack_unit` (`combat.rs:100`) — direct damage (scenario writer).
    pub fn attack_unit(
        &mut self,
        target_id: UnitId,
        attacker_id: UnitId,
        attack_potential: i32,
        direction: i32,
    ) {
        crate::combat::attack_unit(
            &mut self.state,
            target_id,
            attacker_id,
            attack_potential,
            direction,
        );
    }
    /// `combat::attack` (`combat.rs`) — the fire order of one unit.
    pub fn attack(&mut self, id: UnitId, grid: Point) {
        crate::combat::attack(&mut self.state, id, grid);
    }
    /// `combat::check_reaction` (`combat.rs:746`).
    pub fn check_reaction(&mut self, unit1_id: UnitId, unit2_id: UnitId) -> bool {
        crate::combat::check_reaction(&mut self.state, unit1_id, unit2_id)
    }
    /// `combat::spot_unit` (`combat.rs:207`).
    pub fn spot_unit(&mut self, id: UnitId, team: TeamId) {
        crate::combat::spot_unit(&mut self.state, id, team);
    }
    /// `events::process_unit_event` (`events.rs:86`).
    pub fn process_unit_event(&mut self, event: &UnitEvent) {
        events::process_unit_event(&mut self.state, event);
    }
    /// `deploy::deploy_starting_units` (`deploy.rs:654`).
    pub fn deploy_starting_units(
        &mut self,
        start_gold: u32,
        max_resources: i32,
        teams: &[crate::setup::TeamStart],
    ) -> usize {
        crate::deploy::deploy_starting_units(&mut self.state, start_gold, max_resources, teams)
    }
    /// `deploy::deploy_starting_units_with` (`deploy.rs:674`).
    pub fn deploy_starting_units_with(
        &mut self,
        max_resources: i32,
        deployments: &[crate::deploy::TeamDeployment],
    ) -> usize {
        crate::deploy::deploy_starting_units_with(&mut self.state, max_resources, deployments)
    }
    /// `victory::check_end_game_conditions` (`victory.rs:1506`).
    pub fn check_end_game_conditions(&mut self) -> bool {
        victory::check_end_game_conditions(&mut self.state)
    }
    /// `alloc::update_resources_total` (`alloc.rs:638`).
    pub fn update_resources_total(&mut self, team: TeamId, complex: crate::team::ComplexId) {
        crate::alloc::update_resources_total(&mut self.state, team, complex);
    }
    /// `transfer::transfer_cargo_kind` (`transfer.rs:183`).
    pub fn transfer_cargo_kind(&mut self, unit_id: UnitId, cargo: CargoType, amount: i32) {
        crate::transfer::transfer_cargo_kind(&mut self.state, unit_id, cargo, amount);
    }
    /// `transfer::process_transfer` (`transfer.rs:259`).
    pub fn process_transfer(&mut self, unit_id: UnitId) {
        crate::transfer::process_transfer(&mut self.state, unit_id);
    }
    /// `power::optimize_complex` (`power.rs:586`) — the industry allocator.
    pub fn optimize_complex(
        &mut self,
        team: TeamId,
        complex: crate::team::ComplexId,
        selected: Option<UnitId>,
        proposal: Option<UnitId>,
        show_messages: bool,
    ) -> crate::power::IndustryOutcome {
        crate::power::optimize_complex(
            &mut self.state,
            team,
            complex,
            selected,
            proposal,
            show_messages,
        )
    }
    /// `unit_order::issue_factory_exit` (`unit_order.rs:2380`).
    pub fn issue_factory_exit(&mut self, factory_id: UnitId) -> bool {
        crate::unit_order::issue_factory_exit(&mut self.state, factory_id)
    }
    /// `unit_order::process_order` (`unit_order.rs`) — one rules step of a unit.
    pub fn process_order(&mut self, id: UnitId) {
        crate::unit_order::process_order(&mut self.state, id);
    }
    /// `unit_order::position_in_tape` (`unit_order.rs`) — the builder tape step.
    pub fn position_in_tape(&mut self, unit: &mut UnitInfo, move_to: Point) {
        crate::unit_order::position_in_tape(&mut self.state, unit, move_to);
    }
    /// `access::build_clearing` (`access.rs`) — the terrain-clearing builder step.
    pub fn build_clearing(&mut self, unit_id: UnitId, mode: bool) -> Option<UnitId> {
        crate::access::build_clearing(&mut self.state, unit_id, mode)
    }
    /// `ai_unit_spotted` (`ai/mod.rs`) — the AI report of a spotted unit.
    pub fn ai_unit_spotted(&mut self, unit: UnitId, team: TeamId) {
        crate::ai::ai_unit_spotted(&mut self.state, unit, team);
    }
    /// The production queue of a team (`production.rs:1156`), borrowing the state.
    pub fn production_manager(&mut self, team: TeamId) -> crate::production::ProductionManager<'_> {
        crate::production::ProductionManager::new(&mut self.state, team)
    }
}
