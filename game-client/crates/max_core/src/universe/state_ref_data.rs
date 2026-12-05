//! Read-only access to the game data tables and digests.
//! Split from `universe` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> StateRef<'a> {
    /// `GameState::team_data_crc16` — the peer CRCs of the current 45 round.
    pub fn team_data_crc16(&self) -> [u16; TEAM_SLOTS] {
        self.state.team_data_crc16
    }
    /// In-game chat (packet 18) — `game.rs:338`; a UI/log report.
    pub fn chat_log(&self) -> &'a [(TeamId, String)] {
        &self.state.chat_log
    }
    /// Mission supplies per team (packet 12) — `game.rs:340`; setup input data.
    pub fn mission_supplies(
        &self,
    ) -> &'a [Option<crate::input::Packet12MissionSupply>; TEAM_SLOTS] {
        &self.state.mission_supplies
    }
    /// The replay digest CRC (`crc.rs`) — the trailer of `replay_digest_bytes`.
    pub fn replay_digest_crc(&self) -> u16 {
        crc::replay_digest_crc(self.state)
    }
    /// The canonical replay digest (`crc.rs:242`) — end-to-end parity bytes.
    pub fn replay_digest_bytes(&self) -> Vec<u8> {
        crc::replay_digest_bytes(self.state)
    }
    /// The canonical state bytes.
    pub fn snapshot_bytes(&self) -> Vec<u8> {
        self.state.snapshot_bytes()
    }
    /// `CTInfo::team_units[PLAYER_TEAM_MAX]` — the team-economy table
    /// (`game.rs:224`).
    pub fn team_units(&self) -> &'a [TeamUnits; TEAM_SLOTS] {
        &self.state.team_units
    }
    /// `ini_setting_victory_type` (`game.rs:392`).
    pub fn victory_type(&self) -> VictoryType {
        self.state.victory_type
    }
    /// `ini_setting_victory_limit` (`game.rs:393`).
    pub fn victory_limit(&self) -> i32 {
        self.state.victory_limit
    }
    /// `MissionManager::GetMission()->GetCategory()` (`game.rs:389`).
    pub fn mission_category(&self) -> MissionCategory {
        self.state.mission_category
    }
    /// `SaveFormatHeader::mission_index` (`game.rs:387`).
    pub fn mission_index(&self) -> u16 {
        self.state.mission_index
    }
    /// `Remote_IsNetworkGame` (`game.rs:350`).
    pub fn network_game(&self) -> bool {
        self.state.network_game
    }
    /// Who leads `team`'s slot — see [`crate::game::SlotDriver`].
    ///
    /// Install/config read: the assignment is match configuration, not simulation
    /// state (it is not part of the snapshot/CRC), so it stays outside the
    /// command channel.
    pub fn slot_driver(&self, team: TeamId) -> crate::game::SlotDriver {
        self.state.slot_driver(team)
    }
    /// Whether the port's own AI runs `team`'s current turn — the built-in slot, or an
    /// external slot whose turn the fallback ladder handed over
    /// ([`GameState::begin_builtin_fallback`], `ai-plugin-design.md` §4.5).
    pub fn builtin_drives_turn(&self, team: TeamId) -> bool {
        self.state.builtin_drives_turn(team)
    }
    /// The `enemy_halt` setting (`game.rs:373`).
    pub fn enemy_halt(&self) -> bool {
        self.state.enemy_halt
    }
    /// The `effects` setting (`game.rs:355`).
    pub fn settings_effects(&self) -> bool {
        self.state.settings_effects
    }
    /// The `disable_fire` setting (`game.rs:357`).
    pub fn disable_fire(&self) -> bool {
        self.state.disable_fire
    }
    /// `GameManager_RealTime` (`game.rs:360`).
    pub fn real_time(&self) -> bool {
        self.state.real_time
    }
    /// The AI state (players, task manager, heat maps) — `game.rs:366`.
    pub fn ai(&self) -> &'a AiState {
        &self.state.ai
    }
    /// V70 save data that is not simulation state (`game.rs:383`).
    pub fn save_meta(&self) -> &'a SaveMeta {
        &self.state.save_meta
    }
    /// The simulation RNG (`game.rs:226`) — read-only for the scenario digests.
    pub fn rng(&self) -> &'a crate::rng::Randomizer {
        &self.state.rng
    }
    /// `Hash_MapHash` — the cell → units index (`game.rs:240`).
    pub fn map_hash(&self) -> &'a crate::hash::MapHash {
        &self.state.map_hash
    }
    /// `UnitsManager_UnitIdCounter` (`game.rs:277`).
    pub fn unit_id_counter(&self) -> u32 {
        self.state.unit_id_counter
    }
    /// `GameState::to_save` (`save_write.rs:835`) — the live state as a V70 tree.
    pub fn to_save(&self) -> crate::save::SaveFile {
        self.state.to_save()
    }
    /// `GameState::is_visible_on_heat_map` (`ai/threat.rs:888`).
    pub fn is_visible_on_heat_map(&self, unit: &crate::unit::UnitInfo, team: TeamId) -> bool {
        self.state.is_visible_on_heat_map(unit, team)
    }
    /// `GameState::ai_heat_map_complete` (`ai/threat.rs:895`).
    pub fn ai_heat_map_complete(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        self.state.ai_heat_map_complete(team, grid_x, grid_y)
    }
    /// `GameState::ai_heat_map_stealth_sea` (`ai/threat.rs:902`).
    pub fn ai_heat_map_stealth_sea(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        self.state.ai_heat_map_stealth_sea(team, grid_x, grid_y)
    }
    /// `GameState::ai_heat_map_stealth_land` (`ai/threat.rs:909`).
    pub fn ai_heat_map_stealth_land(&self, team: TeamId, grid_x: i32, grid_y: i32) -> u32 {
        self.state.ai_heat_map_stealth_land(team, grid_x, grid_y)
    }
    /// `TeamUnits::CreateComplex`-computed research allocation (`game.rs:1994`).
    pub fn research_allocation(&self, team: TeamId) -> [u32; RESEARCH_TOPIC_COUNT] {
        self.state.research_allocation(team)
    }
    /// `GameManager_TeamTurnTurnBased` round cursor (`game.rs:265`) — not CRC state.
    pub fn round_team(&self) -> usize {
        self.state.round_team
    }
    /// `UnitsManager_OrdersPending` (`game.rs:294`).
    pub fn orders_pending(&self) -> bool {
        self.state.orders_pending
    }
    /// The complex industry message of the last production turn (`game.rs:336`).
    pub fn industry_message(&self) -> Option<&'a str> {
        self.state.industry_message.as_deref()
    }
    /// The path request queue (`game.rs:262`).
    pub fn path_requests(&self) -> &'a std::collections::VecDeque<PathRequest> {
        &self.state.path_requests
    }
    /// The incoming command queue (`game.rs:378`).
    pub fn commands(&self) -> &'a CommandQueue {
        &self.state.commands
    }
    /// `UnitEvent_UnitEvents` (`game.rs:312`).
    pub fn unit_events(&self) -> &'a [UnitEvent] {
        &self.state.unit_events
    }
    /// A team complex by id (`game.rs:3139`).
    pub fn complex(&self, team: TeamId, complex_id: u16) -> Option<&'a Complex> {
        self.state.complex(team, complex_id)
    }
    /// V70 save bytes of the state (`save_write.rs`).
    pub fn to_save_bytes(&self) -> Result<Vec<u8>, crate::save::SaveError> {
        self.state.to_save_bytes()
    }
}
