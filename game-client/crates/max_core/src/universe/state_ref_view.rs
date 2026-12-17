//! Read-only state queries of the play view.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> StateRef<'a> {
    /// `UnitInfo` by id.
    pub fn unit(&self, id: UnitId) -> Option<&'a crate::unit::UnitInfo> {
        self.state.unit(id)
    }
    /// Whether the unit exists.
    pub fn has_unit(&self, id: UnitId) -> bool {
        self.state.has_unit(id)
    }
    /// Number of live units.
    pub fn unit_count(&self) -> usize {
        self.state.unit_count()
    }
    /// All unit ids in canonical order (five lists + units outside them).
    pub fn unit_ids_in_order(&self) -> Vec<UnitId> {
        self.state.unit_ids_in_order()
    }
    /// One of the five unit lists in insertion order.
    pub fn unit_list(&self, kind: UnitListKind) -> &'a [UnitId] {
        self.state.unit_list(kind)
    }
    /// Units on a cell (`Hash_MapHash`).
    pub fn units_at(&self, grid: Point) -> &'a [UnitId] {
        self.state.units_at(grid)
    }
    /// The unit presentation fields (Q22) — the renderer's input.
    pub fn presentation(&self, id: UnitId) -> Option<&'a UnitPresentation> {
        self.state.presentation(id)
    }
    /// The unit's order data (`game.rs:861`): `move_to`/`fire_on`.
    pub fn order_data(&self, id: UnitId) -> OrderData {
        self.state.order_data(id)
    }
    /// `GameManager_TurnCounter`.
    pub fn turn_counter(&self) -> i32 {
        self.state.turn_counter
    }
    /// `GameManager_ActiveTurnTeam`.
    pub fn active_turn_team(&self) -> TeamId {
        self.state.active_turn_team
    }
    /// `GameManager_PlayerTeam` (the local player).
    pub fn player_team(&self) -> TeamId {
        self.state.player_team
    }
    /// The scan radius the unit contributes to `Access_UpdateMapStatus`
    /// (`access.cpp:762-796`), or `None` when it does not scan.
    ///
    /// The frame uses it to rebuild the same coverage from the **visual** anchors
    /// (`max_app::vision`), so the presentation never re-implements the rule; the
    /// coverage geometry is [`crate::is_within_scan_range_at`].
    pub fn scan_radius(&self, unit: &crate::unit::UnitInfo) -> Option<i32> {
        self.state.scan_radius(unit)
    }
    /// `GameManager_GameState`.
    pub fn game_state(&self) -> crate::enums::GameStateType {
        self.state.game_state
    }
    /// Route preview markers of a unit — `GroundPath::Draw`/`AirPath::Draw`
    /// (`groundpath.cpp:436`, `airpath.cpp:297`).
    ///
    /// `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:936-951`) draws
    /// them for the selected own unit: green markers are reachable this turn, blue
    /// ones belong to the following turns. Pure query — the markers are computed
    /// from the simulation path and the current movement points, nothing is stored.
    pub fn path_markers(&self, unit: &crate::unit::UnitInfo) -> Vec<crate::unit_order::PathMarker> {
        crate::unit_order::path_markers(self.state, unit)
    }
    /// Active construction site of a mobile builder — the construction tape cell,
    /// never the movement goal (`target_grid`/`move_to`).
    pub fn active_build_site(&self, unit: &crate::unit::UnitInfo) -> Option<Point> {
        crate::unit_order::active_build_site(self.state, unit)
    }
    /// `GameManager_PlayMode`.
    pub fn play_mode(&self) -> PlayMode {
        self.state.play_mode
    }
    /// `GameManager_IsActiveTurn` (`game.rs:2634`).
    pub fn is_active_turn(&self, team: TeamId) -> bool {
        self.state.is_active_turn(team)
    }
    /// The team the next turn-machine step would start; `None` — the round would
    /// close (`game.rs:2319`).
    pub fn upcoming_team(&self) -> Option<TeamId> {
        self.state.upcoming_team()
    }
    /// `GameManager_AreTeamsFinishedTurn` — the concurrent round barrier
    /// (`game.rs:2293`).
    pub fn are_teams_finished_turn(&self) -> bool {
        self.state.are_teams_finished_turn()
    }
    /// All team slots.
    pub fn teams(&self) -> &'a [TeamInfo; TEAM_SLOTS] {
        &self.state.teams
    }
    /// One team slot.
    pub fn team(&self, team: TeamId) -> Option<&'a TeamInfo> {
        self.state.teams.get(team.0 as usize)
    }
    /// The game map.
    pub fn map(&self) -> &'a Map {
        &self.state.map
    }
    /// Packet 45 CRC of the units (`crc.rs:179`).
    pub fn state_checksum(&self) -> u16 {
        crc::state_checksum(self.state)
    }
    /// CRC16 of [`GameState::snapshot_bytes`] (`crc.rs:205`).
    pub fn state_digest(&self) -> u16 {
        crc::state_digest(self.state)
    }
    /// The common packet 00 counter (`GameState::begin_turn_barrier`).
    pub fn begin_turn_barrier(&self) -> Option<u8> {
        self.state.begin_turn_barrier()
    }
    /// The common packet 52 counter (`GameState::end_turn_barrier`).
    pub fn end_turn_barrier(&self) -> Option<u8> {
        self.state.end_turn_barrier()
    }
    /// The common packet 45 index (`GameState::crc_barrier`).
    pub fn crc_barrier(&self) -> Option<u8> {
        self.state.crc_barrier()
    }
    /// Packet 00 consent predicate (`GameState::begin_turn_barrier_reached`).
    pub fn begin_turn_barrier_reached(&self, counter: u8) -> bool {
        self.state.begin_turn_barrier_reached(counter)
    }
    /// Packet 52 consent predicate (`GameState::end_turn_barrier_reached`).
    pub fn end_turn_barrier_reached(&self, counter: u8) -> bool {
        self.state.end_turn_barrier_reached(counter)
    }
    /// Packet 45 consent predicate (`GameState::crc_barrier_reached`).
    pub fn crc_barrier_reached(&self, index: u8) -> bool {
        self.state.crc_barrier_reached(index)
    }
    /// `GameState::state_sync_indices` — the last applied 54 index per team.
    pub fn state_sync_indices(&self) -> [u8; TEAM_SLOTS] {
        self.state.state_sync_indices
    }
    /// `Remote_TurnIndices` (packet 52 counters, `game.rs:319`).
    pub fn turn_indices(&self) -> [u8; TEAM_SLOTS] {
        self.state.turn_indices
    }
    /// `Remote_FrameSyncCounter` (packet 00 counters, `game.rs:325`).
    pub fn frame_sync_counter(&self) -> [u8; TEAM_SLOTS] {
        self.state.frame_sync_counter
    }
    /// `Remote_NextTurnIndices` (packet 45 indices, `game.rs:321`).
    pub fn next_turn_indices(&self) -> [u8; TEAM_SLOTS] {
        self.state.next_turn_indices
    }
}
