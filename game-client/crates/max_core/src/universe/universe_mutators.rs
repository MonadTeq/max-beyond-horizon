//! Unit, team and state mutators used by the host and the tests.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> GameUniverse<D> {
    /// Spawns a unit — `UnitsManager_DeployUnit` (`game.rs:1311`).
    pub fn spawn_unit(
        &mut self,
        unit_type: UnitType,
        team: TeamId,
        grid: Point,
        flags: u32,
    ) -> Option<UnitId> {
        self.state.spawn_unit(unit_type, team, grid, flags)
    }
    /// Destroys a unit — `UnitsManager_DestroyUnit` (`game.rs:1562`).
    pub fn destroy_unit(&mut self, id: UnitId) {
        self.state.destroy_unit(id);
    }
    /// Writes a modified unit copy back (`game.rs:880`).
    pub fn write_unit(&mut self, id: UnitId, unit: UnitInfo) {
        self.state.write_unit(id, unit);
    }
    /// Mutable unit by id — the setup counterpart of [`StateRef::unit`]
    /// (`game.rs:818`).
    pub fn unit_mut(&mut self, id: UnitId) -> Option<&mut UnitInfo> {
        self.state.unit_mut(id)
    }
    /// Writes the unit presentation (`game.rs:841`).
    pub fn write_presentation(&mut self, id: UnitId, presentation: UnitPresentation) {
        self.state.write_presentation(id, presentation);
    }
    /// Mutable unit presentation — the setup counterpart of
    /// [`StateRef::presentation`] (`game.rs:835`).
    pub fn presentation_mut(&mut self, id: UnitId) -> Option<&mut UnitPresentation> {
        self.state.presentation_mut(id)
    }
    /// `UnitsManager_SetNewOrderInt` (`game.rs:1626`); returns `true` if a path
    /// request was removed.
    pub fn set_order(&mut self, id: UnitId, order: UnitOrder, state: UnitOrderState) -> bool {
        self.state.set_order(id, order, state)
    }
    /// Order-data write (`game.rs:868`).
    pub fn set_order_data(&mut self, id: UnitId, data: OrderData) {
        self.state.set_order_data(id, data);
    }
    /// Applies a parsed V70 save to the wrapped state (`game.rs:547`) — the
    /// setup entry that is not a facade version bump (see [`Self::from_save`]).
    pub fn load_state(&mut self, save: &crate::save::SaveFile) {
        self.state.load_state(save);
    }
    /// Replaces the V70 save/service fields (`save_write.rs:851`).
    pub fn set_save_meta(&mut self, meta: crate::save_write::SaveMeta) {
        self.state.set_save_meta(meta);
    }
    /// `Remote_IsNetworkGame` — network mode flag (`game.rs:350`).
    pub fn set_network_game(&mut self, value: bool) {
        self.state.network_game = value;
    }
    /// The `enemy_halt` setting (`game.rs:373`).
    pub fn set_enemy_halt(&mut self, value: bool) {
        self.state.enemy_halt = value;
    }
    /// `GameManager_PlayMode` (`game.rs:258`).
    pub fn set_play_mode(&mut self, value: PlayMode) {
        self.state.play_mode = value;
    }
    /// `GameManager_GameState` (`game.rs:256`).
    pub fn set_game_state(&mut self, value: GameStateType) {
        self.state.game_state = value;
    }
    /// `ini_setting_victory_type` (`game.rs:392`).
    pub fn set_victory_type(&mut self, value: VictoryType) {
        self.state.victory_type = value;
    }
    /// `ini_setting_victory_limit` (`game.rs:393`).
    pub fn set_victory_limit(&mut self, value: i32) {
        self.state.victory_limit = value;
    }
    /// `SaveFormatHeader::mission_index` (`game.rs:387`).
    pub fn set_mission_index(&mut self, value: u16) {
        self.state.mission_index = value;
    }
    /// `MissionManager::GetMission()->GetCategory()` (`game.rs:389`).
    pub fn set_mission_category(&mut self, value: MissionCategory) {
        self.state.mission_category = value;
    }
    /// The `effects` setting (`game.rs:355`).
    pub fn set_settings_effects(&mut self, value: bool) {
        self.state.settings_effects = value;
    }
    /// The `disable_fire` setting (`game.rs:357`).
    pub fn set_disable_fire(&mut self, value: bool) {
        self.state.disable_fire = value;
    }
    /// The `GameManager_RealTime` setting (`game.rs:360`).
    pub fn set_real_time(&mut self, value: bool) {
        self.state.real_time = value;
    }
    /// `GameManager_FastMovement` ("Double Unit Steps", `game_manager.cpp:224`) —
    /// the pace of the turn-close drain: the closing routes walk twice as fast.
    ///
    /// The setting only spaces the passes of the same simulation, so it is not part
    /// of the snapshot/CRC; the client installs the `fast_movement` preference here,
    /// the way C++ reads the setting at match start (`game_manager.cpp:3027`).
    pub fn set_fast_movement(&mut self, value: bool) {
        self.state.fast_movement = value;
    }
    /// Re-seeds the simulation RNG — `Randomizer_SetSeed` (`game.rs:226`), the
    /// same call packet 13 makes (`events.rs:216`).
    pub fn set_rng_seed(&mut self, seed: u32) {
        self.state.rng.set_seed(seed);
    }
    /// The simulation RNG, mutable — the scenario harness sets a saved state.
    pub fn rng_mut(&mut self) -> &mut crate::rng::Randomizer {
        &mut self.state.rng
    }
    /// `GameManager_TeamTurnTurnBased` round cursor (`game.rs:269`) — setup write.
    pub fn set_round_team(&mut self, value: usize) {
        self.state.round_team = value;
    }
    /// `UnitsManager_UnitIdCounter` (`game.rs:277`) — setup write (V70/CRC tests).
    pub fn set_unit_id_counter(&mut self, value: u32) {
        self.state.unit_id_counter = value;
    }
    /// The pending unit-event queue (`game.rs:293`), mutable (scenario harness).
    pub fn unit_events_mut(&mut self) -> &mut Vec<UnitEvent> {
        &mut self.state.unit_events
    }
    /// `UnitsManager_TeamInfo[PLAYER_TEAM_MAX]` — replaces the team table
    /// (`game.rs:222`).
    pub fn set_teams(&mut self, teams: [TeamInfo; TEAM_SLOTS]) {
        self.state.teams = teams;
    }
    /// `CTInfo::team_units[PLAYER_TEAM_MAX]` — replaces the team-economy table
    /// (`game.rs:224`).
    pub fn set_team_units(&mut self, team_units: [TeamUnits; TEAM_SLOTS]) {
        self.state.team_units = team_units;
    }
    /// Per-slot team configuration (`game.rs:222`): the setup counterpart of
    /// [`StateRef::team`], so a single slot can be edited without rebuilding the
    /// whole table (the reason [`Self::set_teams`] alone is not enough for §6).
    pub fn team_mut(&mut self, team: TeamId) -> Option<&mut TeamInfo> {
        self.state.teams.get_mut(team.0 as usize)
    }
    /// Per-slot team-economy configuration (`game.rs:224`): the setup counterpart
    /// of a single `team_units` slot.
    pub fn team_units_mut(&mut self, team: TeamId) -> Option<&mut TeamUnits> {
        self.state.team_units.get_mut(team.0 as usize)
    }
    /// The whole team table, mutable (setup/test writer; per-slot `team_mut` is
    /// preferable in production code).
    pub fn teams_mut(&mut self) -> &mut [TeamInfo; TEAM_SLOTS] {
        &mut self.state.teams
    }
    /// The whole team-economy table, mutable (setup/test writer).
    pub fn team_units_table_mut(&mut self) -> &mut [TeamUnits; TEAM_SLOTS] {
        &mut self.state.team_units
    }
    /// `UnitsManager_TeamInfo[team].team_type` (`game_manager.cpp:3940-3943`) — the
    /// narrow install setter of one team-control slot.
    ///
    /// The debug `Preferences` section (`red_team_player` … `gray_team_player`,
    /// `optionsmenu.hpp`) is its only caller: the C++ dialog edits the settings and
    /// `GameManager_MenuClickPreferencesButton` copies them into the live team table
    /// when the window closes. This is therefore an **install** write (the same kind
    /// as [`Self::set_teams`]), not a UI mutation channel; setup code keeps using
    /// [`Self::team_mut`]/[`Self::set_teams`].
    pub fn set_team_type(&mut self, team: TeamId, kind: TeamKind) {
        if let Some(info) = self.state.teams.get_mut(team.0 as usize) {
            info.team_type = kind;
        }
    }
    /// Host-authoritative team elimination (`PLAN-host-mode.md` §4, H4).
    ///
    /// Sets the slot to [`TeamKind::Eliminated`] — the barrier FSM's
    /// `remote_teams` filter and the victory ranking then stop waiting for it —
    /// and emits the deterministic [`GameEvent::PlayerEliminated`] report.
    ///
    /// The mutation is applied by every client at the same lockstep point and
    /// with the same `sequence` (the host heartbeat tick), so it is part of the
    /// deterministic state (`snapshot_bytes`). Returns `false` for an empty or
    /// already eliminated slot.
    pub fn eliminate_team(&mut self, team: TeamId, sequence: u32) -> bool {
        let Some(info) = self.team_mut(team) else {
            return false;
        };
        if info.team_type == TeamKind::None || info.team_type == TeamKind::Eliminated {
            return false;
        }
        info.team_type = TeamKind::Eliminated;
        self.bus
            .push(GameEvent::PlayerEliminated { team, sequence });
        true
    }
    /// `GameManager_PlayerTeam` (`game.rs:270`) — setup write.
    pub fn set_player_team(&mut self, team: TeamId) {
        self.state.player_team = team;
    }
    /// `GameManager_ActiveTurnTeam` (`game.rs:269`) — setup write.
    pub fn set_active_turn_team(&mut self, team: TeamId) {
        self.state.active_turn_team = team;
    }
    /// `GameManager_TurnCounter` (`game.rs:258`) — match start/resume write.
    pub fn set_turn_counter(&mut self, value: i32) {
        self.state.turn_counter = value;
    }
    /// Packet 12 mission supplies (`game.rs:340`) — the lobby setup input.
    pub fn set_mission_supplies(&mut self, supplies: [Option<Packet12MissionSupply>; TEAM_SLOTS]) {
        self.state.mission_supplies = supplies;
    }
    /// The AI state (`game.rs:366`) — setup configuration (`ai.settings.opponent`, …).
    pub fn ai_mut(&mut self) -> &mut AiState {
        &mut self.state.ai
    }
    /// The V70 save data (`game.rs:383`) — save/load configuration.
    pub fn save_meta_mut(&mut self) -> &mut SaveMeta {
        &mut self.state.save_meta
    }
    /// `GameState::complex_mut` (`game.rs:3148`) — the alloc-dialog writer.
    pub fn complex_mut(&mut self, team: TeamId, complex_id: u16) -> Option<&mut Complex> {
        self.state.complex_mut(team, complex_id)
    }
}
