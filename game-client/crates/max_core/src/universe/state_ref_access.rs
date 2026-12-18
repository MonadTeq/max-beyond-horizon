//! Read-only passability, combat and economy queries of the play view.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> StateRef<'a> {
    /// `Paths_GetGroundPath` (`pathfinding.rs`) — the HUD route preview query.
    pub fn find_ground_path(
        &self,
        unit: &UnitInfo,
        destination: Point,
        flags: u32,
        minimum_distance: i32,
    ) -> Option<crate::unit::GroundPath> {
        crate::pathfinding::find_ground_path(self.state, unit, destination, flags, minimum_distance)
    }
    /// `Access_IsEngaged` (`access.rs:1145`).
    pub fn is_engaged(&self, unit: &UnitInfo) -> bool {
        crate::access::is_engaged(self.state, unit)
    }
    /// `Access_GetGroupMembers`-style group lookup (`access.rs:1532`).
    pub fn group_members_of(&self, id: UnitId) -> Option<Vec<UnitId>> {
        crate::access::group_members_of(self.state, id)
    }
    /// The head of the unit's group (`UnitInfo::GetFirstFromUnitList`) — the group
    /// leader of `Access_MultiSelect` (`access.cpp:2249-2251`).
    pub fn group_leader_of(&self, id: UnitId) -> Option<UnitId> {
        self.state.group_leader(id)
    }
    /// Number of units in the unit's group (`SmartList::GetCount`); `0` — no group.
    pub fn group_member_count(&self, id: UnitId) -> usize {
        self.state.group_member_count(id)
    }
    /// `Access_IsAccessible` (`access.rs:365`).
    pub fn is_accessible(&self, unit_type: UnitType, team: TeamId, grid: Point, flags: u32) -> u32 {
        crate::access::is_accessible(self.state, unit_type, team, grid, flags)
    }
    /// `Access_GetEnemyMineOnSentry` (`access.cpp:2050`): whether an enemy
    /// sentried land/sea mine occupies the cell — the quick-build placement
    /// check (`quickbuild.cpp:457-472`).
    pub fn has_enemy_mine_on_sentry(&self, team: TeamId, grid: Point) -> bool {
        crate::access::get_enemy_mine_on_sentry(self.state, team, grid).is_some()
    }
    /// `Access_GetTeamUnit` (`access.rs:875`).
    pub fn get_team_unit(&self, grid: Point, team: TeamId, flags: u32) -> Option<UnitId> {
        crate::access::get_team_unit(self.state, grid, team, flags)
    }
    /// `Access_GetTeamUnitByEnvironment` (`access.rs:896`).
    pub fn get_team_unit_by_environments(
        &self,
        grid: Point,
        team: TeamId,
        environments: &[Environment],
    ) -> Option<UnitId> {
        crate::access::get_team_unit_by_environments(self.state, grid, team, environments)
    }
    /// `Access_GetAttackTarget` (`access.rs:790`).
    pub fn get_attack_target(&self, unit: &UnitInfo, grid: Point, mode: bool) -> Option<UnitId> {
        crate::access::get_attack_target(self.state, unit, grid, mode)
    }
    /// `Access_WithinAttackRange` (`access.rs:624`).
    pub fn is_within_attack_range(&self, unit: &UnitInfo, grid: Point, range: i32) -> bool {
        crate::access::is_within_attack_range(self.state, unit, grid, range)
    }
    /// `Access_IsValidAttackTarget` (`access.rs:769`).
    pub fn is_valid_attack_target(&self, attacker: &UnitInfo, target: &UnitInfo) -> bool {
        crate::access::is_valid_attack_target(self.state, attacker, target)
    }
    /// `UnitsManager_GetStealthChancePercentage` (`units_manager.cpp:1354`) — the
    /// capture/disable success percentage drawn by the cursor preview
    /// (`Cursor_DrawStealthActionChanceCursor`, `cursor.cpp:533-552`).
    pub fn stealth_chance_percentage(
        &self,
        unit: &UnitInfo,
        target: &UnitInfo,
        order: UnitOrder,
    ) -> i32 {
        crate::combat::get_stealth_chance_percentage(self.state, unit, target, order)
    }
    /// `Access_GetReceiverUnit` (`access.rs:1034`).
    pub fn get_receiver_unit(&self, unit: &UnitInfo, grid: Point) -> Option<UnitId> {
        crate::access::get_receiver_unit(self.state, unit, grid)
    }
    /// `UnitInfo::GetTargetUnitAngle` (`unit_order.rs:584`).
    pub fn target_unit_angle(&self, unit: &UnitInfo, move_to: Point) -> i32 {
        crate::unit_order::get_target_unit_angle(self.state, unit, move_to)
    }
    /// The stored unit the next `activate` brings out — the first passenger in
    /// the hold (`RepairShopMenu` slot order, `repairshopmenu.cpp:737-745`).
    pub fn stored_passenger(&self, container: UnitId) -> Option<UnitId> {
        crate::unit_order::stored_passenger(self.state, container)
    }
    /// `RepairShopMenu::Activate` (`repairshopmenu.cpp:676-690`): can the stored
    /// passenger be set down next to the container at all?
    pub fn transport_drop_possible(&self, container: &UnitInfo, passenger: &UnitInfo) -> bool {
        crate::unit_order::transport_drop_possible(self.state, container, passenger)
    }
    /// `UnitInfo::GetTurnsToBuild` (`production.rs`) — the team's upgrade value.
    pub fn turns_to_build(&self, team: TeamId, unit_type: UnitType) -> i32 {
        crate::production::turns_to_build(self.state, team, unit_type)
    }
    /// `UnitInfo::GetTurnsToBuild` (`production.rs`) — the `build_time` a new order
    /// fixes: the remaining work for the unchanged queue head, the full turns otherwise.
    pub fn order_build_time(&self, builder: &UnitInfo, unit_type: UnitType) -> i32 {
        crate::production::order_build_time(self.state, builder, unit_type)
    }
    /// `UnitInfo::GetTurnsAndConsumption` (`production.rs`).
    pub fn turns_and_consumption(
        &self,
        builder: &UnitInfo,
        unit_type: UnitType,
        build_speed_multiplier: i32,
    ) -> (i32, i32) {
        crate::production::turns_and_consumption(
            self.state,
            builder,
            unit_type,
            build_speed_multiplier,
        )
    }
    /// `TaskCreateBuilding::FindBuildSite` (`production.rs`).
    pub fn find_build_site(
        &self,
        team: TeamId,
        unit_type: UnitType,
        origin: Point,
    ) -> Option<Point> {
        crate::production::find_build_site(self.state, team, unit_type, origin)
    }
    /// `Builder_AwaitingExit` (`production.rs`).
    pub fn builder_awaiting_exit(&self, builder_id: UnitId) -> Option<UnitId> {
        crate::production::builder_awaiting_exit(self.state, builder_id)
    }
    /// `UnitsManager_GetBuildSite` (`production.rs`).
    pub fn initial_build_site(
        &self,
        team: TeamId,
        unit_type: UnitType,
        builder_grid: Point,
        ignored: &[UnitId],
    ) -> Option<Point> {
        crate::production::initial_build_site(self.state, team, unit_type, builder_grid, ignored)
    }
    /// `UnitsManager_IsAccessible` (`production.rs`).
    pub fn is_site_accessible_ignoring(
        &self,
        team: TeamId,
        unit_type: UnitType,
        site: Point,
        ignored: &[UnitId],
    ) -> bool {
        crate::production::is_site_accessible_ignoring(self.state, team, unit_type, site, ignored)
    }
    /// `PrepareConstructionSite` (`production.rs`) — the construction tape at `site`.
    pub fn construction_utility(&self, team: TeamId, site: Point) -> Option<UnitId> {
        crate::production::construction_utility(self.state, team, site)
    }
    /// `UnitInfo::GetActivationExitCell` (`production.rs`).
    pub fn factory_exit_cell(&self, container: &UnitInfo, client: &UnitInfo) -> Option<Point> {
        crate::production::factory_exit_cell(self.state, container, client)
    }
    /// `Cargo_GetNetProduction` (`victory.rs:667`).
    pub fn cargo_get_net_production(&self, unit: &UnitInfo, current_order: bool) -> NetProduction {
        crate::victory::cargo_get_net_production(self.state, unit, current_order)
    }
    /// `WinLoss_EvaluateStatus` at the current turn counter (`victory.rs:1411`).
    pub fn evaluate_status(&self) -> WinLossStatus {
        victory::evaluate_status(self.state, self.state.turn_counter)
    }
    /// `Transfer_FindUnitWithCargoType` (`transfer.rs:57`).
    pub fn find_unit_with_cargo_type(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
        cargo_type: CargoType,
    ) -> Option<UnitId> {
        crate::transfer::find_unit_with_cargo_type(self.state, team, complex, cargo_type)
    }
    /// `TransferMenu_GetCargoInfo` (`transfer.rs:327`).
    pub fn transfer_menu_cargo_info(
        &self,
        source: UnitId,
        destination: UnitId,
        cargo: CargoType,
    ) -> (i32, i32) {
        crate::transfer::transfer_menu_cargo_info(self.state, source, destination, cargo)
    }
    /// `Complex::GetCargoInfo` for one cargo type (`transfer.rs:363`).
    pub fn complex_stored(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
        cargo: CargoType,
    ) -> i32 {
        crate::transfer::complex_stored(self.state, team, complex, cargo)
    }
    /// `Complex::GetCargoMining` (`alloc.rs`) — extraction and capacity.
    pub fn cargo_mining(&self, team: TeamId, complex: crate::team::ComplexId) -> (Cargo, Cargo) {
        crate::alloc::get_cargo_mining(self.state, team, complex)
    }
    /// `Complex::GetCargoMinable` (`alloc.rs`) — consumption.
    pub fn cargo_minable(&self, team: TeamId, complex: crate::team::ComplexId) -> Cargo {
        crate::alloc::get_cargo_minable(self.state, team, complex)
    }
    /// `Complex::GetCargoInfo` (`alloc.rs`) — materials and capacity.
    pub fn cargo_info(&self, team: TeamId, complex: crate::team::ComplexId) -> (Cargo, Cargo) {
        crate::alloc::get_cargo_info(self.state, team, complex)
    }
    /// `alloc::get_cargo_info` (`alloc.rs:`) — the C++ name.
    pub fn get_cargo_info(&self, team: TeamId, complex: crate::team::ComplexId) -> (Cargo, Cargo) {
        crate::alloc::get_cargo_info(self.state, team, complex)
    }
    /// `alloc::get_cargo_mining` — extraction and capacity.
    pub fn get_cargo_mining(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
    ) -> (Cargo, Cargo) {
        crate::alloc::get_cargo_mining(self.state, team, complex)
    }
    /// `alloc::get_cargo_minable` — consumption.
    pub fn get_cargo_minable(&self, team: TeamId, complex: crate::team::ComplexId) -> Cargo {
        crate::alloc::get_cargo_minable(self.state, team, complex)
    }
    /// `alloc::total_mining` (`alloc.rs:712`).
    pub fn total_mining(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
        kind: crate::alloc::MiningKind,
    ) -> i32 {
        crate::alloc::total_mining(self.state, team, complex, kind)
    }
    /// `alloc::mining_survey` (`alloc.rs:197`).
    pub fn mining_survey(&self, grid: Point) -> (i32, i32, i32) {
        crate::alloc::mining_survey(self.state, grid)
    }
    /// `power::complex_totals` (`power.rs:306`).
    pub fn complex_totals(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
    ) -> crate::power::EnergyTotals {
        crate::power::complex_totals(self.state, team, complex)
    }
    /// [`crate::production::site_surface_allowed`] — whether every footprint cell of
    /// the type at `site` carries a surface its `land_type` accepts.
    pub fn site_surface_allowed(&self, unit_type: UnitType, site: Point) -> bool {
        crate::production::site_surface_allowed(self.state, unit_type, site)
    }
    /// `access::modified_surface_type` (`access.rs:331`).
    pub fn modified_surface_type(&self, grid: Point, mode: bool) -> u8 {
        crate::access::modified_surface_type(self.state, grid, mode)
    }
    /// `production::complex_raw_materials` (`production.rs:1083`).
    pub fn complex_raw_materials(&self, team: TeamId, complex: crate::team::ComplexId) -> i32 {
        crate::production::complex_raw_materials(self.state, team, complex)
    }
    /// `victory::default_win_loss_conditions` (`victory.rs:880`).
    pub fn default_win_loss_conditions(&self, team: TeamId) -> crate::enums::WinLossState {
        crate::victory::default_win_loss_conditions(self.state, team)
    }
    /// `victory::count_ready_units` (`victory.rs:170`).
    pub fn count_ready_units(&self, team: TeamId, unit_type: UnitType) -> i32 {
        crate::victory::count_ready_units(self.state, team, unit_type)
    }
    /// `access::is_accessible_ignoring` (`access.rs:381`).
    pub fn is_accessible_ignoring(
        &self,
        unit_type: UnitType,
        team: TeamId,
        grid: Point,
        flags: u32,
        ignored: &[UnitId],
    ) -> u32 {
        crate::access::is_accessible_ignoring(self.state, unit_type, team, grid, flags, ignored)
    }
    /// `TaskManager::task_is_unit_usable` (`ai/task_manager.rs:1271`).
    pub fn task_is_unit_usable(&self, task_id: u32, unit: UnitId) -> bool {
        self.state
            .ai
            .task_manager
            .task_is_unit_usable(self.state, task_id, unit)
    }
    /// `access::surface_type` (`access.rs:324`).
    pub fn surface_type(&self, grid: Point) -> u8 {
        crate::access::surface_type(self.state, grid)
    }
    /// `deploy::survey_resources_in_area` (`deploy.rs:121`).
    pub fn survey_resources_in_area(&self, grid: Point, radius: i32) -> (i32, i32, i32) {
        crate::deploy::survey_resources_in_area(self.state, grid, radius)
    }
    /// `transfer::complex_free_capacity` (`transfer.rs:376`).
    pub fn complex_free_capacity(
        &self,
        team: TeamId,
        complex: crate::team::ComplexId,
        cargo: CargoType,
    ) -> i32 {
        crate::transfer::complex_free_capacity(self.state, team, complex, cargo)
    }
    /// `build_orders::get_filtered_weight_table` (`ai/build_orders.rs`).
    pub fn get_filtered_weight_table(
        &self,
        player: &crate::ai::AiPlayer,
        unit_type: Option<UnitType>,
        flags: u8,
    ) -> crate::ai::weight::WeightTable {
        crate::ai::build_orders::get_filtered_weight_table(player, self.state, unit_type, flags)
    }
}
