//! Research, build and production API of the universe.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// `GameState::set_research_allocation` (`game.rs:2014`); returns the actual
    /// allocation.
    ///
    /// The research menu does **not** call this writer any more: its `Done` produces
    /// packet 09 (`Command::TeamState`, allocation = the menu target) and
    /// `events::apply_packet_09` delegates here. The writer stays as the documented
    /// core API for tests and configuration scripts.
    pub fn set_research_allocation(
        &mut self,
        team: TeamId,
        targets: [u32; RESEARCH_TOPIC_COUNT],
    ) -> [u32; RESEARCH_TOPIC_COUNT] {
        self.state.set_research_allocation(team, targets)
    }
    /// `ResearchMenu_UpdateResearchProgress` (`game.rs:1972`) — the research-centre
    /// allocation of one topic.
    pub fn update_research_progress(
        &mut self,
        team: TeamId,
        topic: ResearchTopic,
        allocation: i32,
    ) {
        self.state.update_research_progress(team, topic, allocation);
    }
    /// `DeployConstructionSiteUtilities` (`production.rs`) — the setup/QA builder order.
    pub fn deploy_construction_site(
        &mut self,
        builder: UnitId,
        unit_type: UnitType,
        site: Point,
    ) -> Option<crate::production::ConstructionSite> {
        crate::production::deploy_construction_site(&mut self.state, builder, unit_type, site)
    }
    /// `ProductionManager::enqueue` (`production.rs`) — the QA/test build queue.
    pub fn enqueue_build(
        &mut self,
        team: TeamId,
        builder: UnitId,
        unit_type: UnitType,
    ) -> Result<usize, crate::production::BuildError> {
        let mut manager = crate::production::ProductionManager::new(&mut self.state, team);
        manager.enqueue(builder, unit_type)
    }
    /// `ProductionManager::commit` (`production.rs`) — the QA/test build order.
    pub fn commit_build(
        &mut self,
        team: TeamId,
        builder: UnitId,
    ) -> Result<crate::production::BuildReport, crate::production::BuildError> {
        let mut manager = crate::production::ProductionManager::new(&mut self.state, team);
        manager.commit(builder)
    }
    /// `GameManager_ProgressBuildState` (`production.rs`) — the QA production turn.
    pub fn progress_build_state(&mut self, team: TeamId) -> Vec<ProductionEvent> {
        crate::production::progress_build_state(&mut self.state, team)
    }
    /// `issue_builder_exit` (`unit_order.rs`) — the builder leaves the finished building.
    pub fn issue_builder_exit(&mut self, builder: UnitId) -> bool {
        crate::unit_order::issue_builder_exit(&mut self.state, builder)
    }
    /// `Ai_Init` (`ai.cpp:154`) — the `GameManager_InitGame` (new game) entry.
    pub fn ai_init(&mut self) {
        crate::ai::ai_init(&mut self.state);
    }
    /// `Ai_FileLoad` (`ai.cpp:164`) tail of a V70 load (`saveload.cpp:1046`).
    ///
    /// The loaded `AiPlayer` fields stay as the file has them; `Ai_Init` inside
    /// the file load only empties the task queue, sets `need_init` (the task
    /// lists are not serialized) and rebuilds the weight tables for `opponent`.
    pub fn ai_file_load(&mut self, opponent: u8) {
        crate::ai::ai_file_load(&mut self.state, opponent);
    }
    /// `Ai_SetupStrategy` (`ai/mod.rs:467`) — the computer-team strategy choice.
    pub fn ai_setup_strategy(&mut self, team: TeamId) -> bool {
        crate::ai::ai_setup_strategy(&mut self.state, team)
    }
    /// `AllocMenu_Optimize` (`alloc.rs`) — the mining allocation writer.
    pub fn optimize_allocation(
        &mut self,
        team: TeamId,
        complex: crate::team::ComplexId,
        kind: crate::alloc::MiningKind,
        material: i32,
    ) -> i32 {
        crate::alloc::optimize(&mut self.state, team, complex, kind, material)
    }
    /// `AllocMenu_ReduceProduction` (`alloc.rs`) — the mining allocation writer.
    pub fn reduce_production_allocation(
        &mut self,
        team: TeamId,
        complex: crate::team::ComplexId,
        kind: crate::alloc::MiningKind,
        amount: i32,
    ) {
        crate::alloc::reduce_production(&mut self.state, team, complex, kind, amount);
    }
    /// The game map, mutable (setup/test writer: resources, surfaces).
    pub fn map_mut(&mut self) -> &mut Map {
        &mut self.state.map
    }
    /// Barrier-counter write for the FSM/network tests (`game.rs:319-333`).
    pub fn set_frame_sync_counter(&mut self, team: TeamId, value: u8) {
        self.state.frame_sync_counter[team.0 as usize] = value;
    }
    /// `Remote_TurnIndices` write (packet 52 tests).
    pub fn set_turn_index(&mut self, team: TeamId, value: u8) {
        self.state.turn_indices[team.0 as usize] = value;
    }
    /// `Remote_NextTurnIndices` write (packet 45 tests).
    pub fn set_next_turn_index(&mut self, team: TeamId, value: u8) {
        self.state.next_turn_indices[team.0 as usize] = value;
    }
    /// `Remote_StateSyncIndices` write (packet 54 tests).
    pub fn set_state_sync_index(&mut self, team: TeamId, value: u8) {
        self.state.state_sync_indices[team.0 as usize] = value;
    }
    /// `Remote_TeamDataCrc16` write (packet 45 tests).
    pub fn set_team_data_crc16(&mut self, team: TeamId, value: u16) {
        self.state.team_data_crc16[team.0 as usize] = value;
    }
    /// `Remote_FrameSyncCounter` table, mutable (packet 00 tests).
    pub fn frame_sync_counters_mut(&mut self) -> &mut [u8; TEAM_SLOTS] {
        &mut self.state.frame_sync_counter
    }
    /// `Remote_TurnIndices` table, mutable (packet 52 tests).
    pub fn turn_indices_mut(&mut self) -> &mut [u8; TEAM_SLOTS] {
        &mut self.state.turn_indices
    }
    /// `Remote_NextTurnIndices` table, mutable (packet 45 tests).
    pub fn next_turn_indices_mut(&mut self) -> &mut [u8; TEAM_SLOTS] {
        &mut self.state.next_turn_indices
    }
    /// `Remote_TeamDataCrc16` table, mutable (packet 45 tests).
    pub fn team_data_crc16_mut(&mut self) -> &mut [u16; TEAM_SLOTS] {
        &mut self.state.team_data_crc16
    }
    /// `Complex::Transfer` (`transfer.rs`) — the QA complex-stock writer.
    pub fn complex_transfer(
        &mut self,
        team: TeamId,
        complex: crate::team::ComplexId,
        raw: i32,
        fuel: i32,
        gold: i32,
    ) {
        crate::transfer::complex_transfer(&mut self.state, team, complex, raw, fuel, gold);
    }
    /// `Randomizer_Generate(101)` — the stealth dice roll of packet 08/P3
    /// (`GameManager_StealUnit`/`GameManager_DisableUnit`, `game_manager.cpp:4680/4696`).
    ///
    /// The roll goes into the command payload, so it is generated by the application
    /// but consumes the simulation RNG stream exactly as before.
    pub fn generate_rng_i32(&mut self, bound: i32) -> i32 {
        self.state.rng.generate(bound)
    }
    /// `AllocMenu_Balance` (`alloc.rs`) — normalizes the complex distribution and
    /// returns the `cargo_2` balance.
    pub fn allocation_balance(
        &mut self,
        team: TeamId,
        complex: crate::team::ComplexId,
        kind: crate::alloc::MiningKind,
        material1: i32,
        material2: i32,
    ) -> i32 {
        crate::alloc::balance(&mut self.state, team, complex, kind, material1, material2)
    }
}
