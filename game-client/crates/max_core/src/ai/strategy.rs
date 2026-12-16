//! The AI player — C++ `class AiPlayer` (`aiplayer.cpp/.hpp`).
//!
//! # What is ported
//!
//! * `AiPlayer::Init` (fields, `need_init`; the 18 weight tables are filled by
//!   [`super::weight_tables`]), `SelectStrategy`
//!   **without map regeneration** (DESIGN: `Ai_SetupStrategy` — strategy selection
//!   only): continents are built from `SurfaceMap` by the `Continent` class logic
//!   (`IsViableSite`/`IsViableContinent`/`TestIsolated`), strategy scores — by the
//!   `aiplayer.cpp:3760-3880` formulas, the choice — by the forced
//!   `menu_team_strategy_setting` or one weighted RNG roll, the landing point — by
//!   `SelectLandingSite` (`Randomizer_Generate(total_continent_size)`), as in C++;
//! * `SelectTeamClan`, `RollGreenhouseRatio`, `RollMinefieldDensity` — a port
//!   of the RNG call order and branches;
//! * `BeginTurn` (in full by structure): threat map reset, attack task
//!   rating (`UpdatePriorityTasks`), first-turn task initialization
//!   (`CheckAssaults`, `Survey`/`Explore`, `MineAssistant`, `UpdateTerrain`,
//!   `Scavenge`, `AssistMove`, `ManageBuildings`), attack selection against spotted
//!   units (`DetermineAttack`), powering buildings, registering
//!   idle units (`RegisterIdleUnits`), movement/attack reminders,
//!   `TaskManager::BeginTurn`;
//! * `CheckEndTurn` (`end_turn_retry_counter` 10/20/30/60/120), `CreateBuilding`
//!   (`FindManager` + `TaskManageBuildings::CreateBuilding`), `FindManager`,
//!   `UnitSpotted`/`UnitHidden`/`RemoveUnit`, `AddMilitaryUnit`,
//!   `GetMilitaryValue`, `DetermineAttack`, `IsKeyFacility`, `FindMines`,
//!   `GetDamagePotential(Map)`, `GetPredictedAttack`, `InvalidateThreatMaps`,
//!   `UpdateMap`/`UpdateThreatMaps`/`DetermineDefenses`/`DetermineThreats`/
//!   `NormalizeThreatMap`/`SumUpMaps` (threat maps), `SetInfoMapPoint`,
//!   `MarkMineMapPoint`, `UpdateMineMap`, `GetMineMapEntry`, `GuessEnemyAttackDirections`
//!   and `PlanMinefields` (simplified), `GetWeightTable`, `GetFilteredWeightTable`,
//!   `GetExtendedWeightTable`, `ChooseStrategicBuildOrders`,
//!   `ChooseGenericBuildOrders` (see [`super::build_orders`]),
//!   `ShouldUpgradeUnit`, `MatchPath`.
//!
//! # Intentional simplifications (documented in code)
//!
//! 1. `ChooseUpgrade`/`UpgradeUnitType`/`DetermineResearchProjects` rely on
//!    production data (`BuildMenu_*`, upgrade tables — P7/A.5) and are not ported
//!    yet: `begin_turn` plans the build orders (they are kept on the player) but
//!    does not purchase upgrades. The hooks themselves are present.
//! 2. `RollTeamMissionSupplies` (the starting loadout) — P2, not P6; the landing
//!    point itself is ported (`Continent::SelectLandingSite`).
//! 3. `GetThreatMap` in C++ caches 10 maps and lives on the global
//!    `AiPlayer_ThreatMaps` array; here the map is computed on demand, so
//!    reading does not require `&mut`. This does not change the result (the map is a pure
//!    function of state), but may cost more on large maps.

use crate::classification::UnitTypeClassify;
use crate::enums::{
    unit_flags, AiStrategy, CautionLevel, Opponent, ResearchTopic, TeamClan, UnitOrder,
    UnitOrderState, UnitType, AI_STRATEGY_MAX, INFO_MAP_EXPLORED, INFO_MAP_MINE_FIELD,
    INFO_MAP_NO_INFO,
};
use crate::game::{GameState, PLAYER_TEAM_COUNT};
use crate::geo::{Point, MAP_HEIGHT, MAP_TILES, MAP_WIDTH};
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo, UnitListKind};

use super::task::{
    TASK_PRIORITY_ASSIST_MOVE, TASK_PRIORITY_ATTACK_DEFAULT, TASK_PRIORITY_ATTACK_MOBILE,
    TASK_PRIORITY_ATTACK_PRIORITY_TARGET, TASK_PRIORITY_CHECK_ASSAULTS, TASK_PRIORITY_ESCORT,
    TASK_PRIORITY_EXPLORE, TASK_PRIORITY_FIND_MINES, TASK_PRIORITY_FRONTIER,
    TASK_PRIORITY_MANAGE_BUILDINGS, TASK_PRIORITY_SCAVENGE,
};
use super::tasks::{TaskCtx, TaskKind};
use super::threat::ThreatMap;
use super::weight::WeightTable;
mod strategy_attack;
mod strategy_choice;
mod strategy_continents;
mod strategy_management;
mod strategy_observations;
mod strategy_threat;
mod strategy_turn;

pub(crate) use self::strategy_attack::calculate_projected_damage;
pub(crate) use self::strategy_attack::get_damage_potential;
pub(crate) use self::strategy_attack::get_damage_potential_map;
pub(crate) use self::strategy_attack::get_projected_damage;
pub use self::strategy_attack::ATTACK_TASK_LIMIT_MAX;
pub use self::strategy_attack::ATTACK_TASK_LIMIT_MIN;
pub use self::strategy_attack::ATTACK_VALUE;
#[cfg(test)]
pub(crate) use self::strategy_choice::apply_clan;
pub use self::strategy_choice::parse_team_strategy;
pub use self::strategy_choice::TEAM_STRATEGY_NAMES;
pub(crate) use self::strategy_continents::filler_at;
#[cfg(test)]
pub(crate) use self::strategy_continents::has_viable_site;
pub(crate) use self::strategy_continents::is_close_proximity;
#[cfg(test)]
pub(crate) use self::strategy_continents::is_flat_site;
pub(crate) use self::strategy_continents::land_continents;
pub(crate) use self::strategy_management::add_building;
pub use self::strategy_management::choose_upgrade_topic;
pub(crate) use self::strategy_management::create_building;
pub(crate) use self::strategy_management::normal_rate_build_cost;
pub(crate) use self::strategy_management::turns_to_build;
pub use self::strategy_observations::SpottedUnit;
pub(crate) use self::strategy_threat::build_threat_map;
pub use self::strategy_threat::THREAT_MAP_CACHE_ENTRIES;

/// `AI_SAFE_ENEMY_DISTANCE` (`ai.cpp:41`).
pub const AI_SAFE_ENEMY_DISTANCE: i32 = 400;

/// The AI player — C++ `class AiPlayer`.
#[derive(Debug, Clone)]
pub struct AiPlayer {
    /// `player_team`.
    pub player_team: TeamId,
    /// `strategy`.
    pub strategy: AiStrategy,
    /// Whether `Ai_SetupStrategy` already picked the strategy, the landing site and
    /// the mission supplies of this slot (`SelectStrategy` +
    /// `RollTeamMissionSupplies`, `aiplayer.cpp:4060-4088`).
    ///
    /// C++ calls `Ai_SetupStrategy` exactly once per computer team
    /// (`game_manager.cpp:3098`); the port does it from the world generator and the
    /// flag keeps a second call (the application setup) from re-rolling, which would
    /// pick another strategy and spend the deposit twice. Not part of the V70 save —
    /// a loaded match takes `strategy` from the file, so the flag is only consulted
    /// during match creation.
    pub strategy_selected: bool,
    /// `greenhouse_ratio` (-1 — not rolled).
    pub greenhouse_ratio: i16,
    /// `minefield_density` (-1 — not rolled).
    pub minefield_density: i16,
    /// `upgrade_cost` — the cost of [`Self::build_order`] (`INT16_MAX` when no
    /// upgrade is planned).
    pub upgrade_cost: i16,
    /// `build_order` (`aiplayer.hpp:58`) — the upgrade chosen by
    /// `ChooseUpgrade` (`None` is the C++ `INVALID_ID` unit type). Per-turn
    /// scratch state; it is recomputed before every use.
    pub build_order: Option<super::build_orders::BuildOrder>,
    /// `ChooseStrategicBuildOrders(false)` of the current turn
    /// (`aiplayer.cpp:2503`) — the strategy-driven build orders.
    pub strategic_build_orders: Vec<super::build_orders::BuildOrder>,
    /// `ChooseGenericBuildOrders()` of the current turn
    /// (`aiplayer.cpp:2504`) — the generic build orders.
    pub generic_build_orders: Vec<super::build_orders::BuildOrder>,
    /// `need_init`.
    pub need_init: bool,
    /// `tasks_pending`.
    pub tasks_pending: bool,
    /// `end_turn_retry_counter`.
    pub end_turn_retry_counter: u8,
    /// `task_clear_ground_zone`/`task_clear_air_zone` — zone clearing task ids.
    pub task_clear_ground_zone: Option<u32>,
    /// Air-zone clearing task.
    pub task_clear_air_zone: Option<u32>,
    /// `task_list`.
    pub task_list: Vec<u32>,
    /// `check_assaults_task`.
    pub check_assaults_task: Option<u32>,
    /// `defense_reserve_task`.
    pub defense_reserve_task: Option<u32>,
    /// `find_mines_task`.
    pub find_mines_task: Option<u32>,
    /// `place_mines_task`.
    pub place_mines_task: Option<u32>,
    /// `attack_reserve_task`.
    pub attack_reserve_task: Option<u32>,
    /// `attack_tasks` — from most urgent to least urgent.
    pub attack_tasks: Vec<Option<u32>>,
    /// `attack_value_share`.
    pub attack_value_share: i32,
    /// `spotted_units` (detection order).
    pub spotted_units: Vec<SpottedUnit>,
    /// `air_force`.
    pub air_force: Vec<UnitId>,
    /// `ground_forces`.
    pub ground_forces: Vec<UnitId>,
    /// `dimension_x`.
    pub dimension_x: i16,
    /// `info_map` (`INFO_MAP_*`).
    pub info_map: Vec<u8>,
    /// `mine_map` (mine density per cell).
    pub mine_map: Vec<i8>,
    /// `transport_orders` — simplified: `(client, transport, target)`.
    pub transport_orders: Vec<(UnitId, UnitId, Point)>,
    /// `target_location`.
    pub target_location: Point,
    /// Weight tables (`WeightTable` × 18, `aiplayer.hpp:93`).
    pub weight_table_ground_defense: WeightTable,
    /// `weight_table_scout`.
    pub weight_table_scout: WeightTable,
    /// `weight_table_tanks`.
    pub weight_table_tanks: WeightTable,
    /// `weight_table_assault_guns`.
    pub weight_table_assault_guns: WeightTable,
    /// `weight_table_missile_launcher`.
    pub weight_table_missile_launcher: WeightTable,
    /// `weight_table_air_defense`.
    pub weight_table_air_defense: WeightTable,
    /// `weight_table_aircrafts`.
    pub weight_table_aircrafts: WeightTable,
    /// `weight_table_bomber`.
    pub weight_table_bomber: WeightTable,
    /// `weight_table_9`.
    pub weight_table_9: WeightTable,
    /// `weight_table_fastboat`.
    pub weight_table_fastboat: WeightTable,
    /// `weight_table_corvette`.
    pub weight_table_corvette: WeightTable,
    /// `weight_table_submarine`.
    pub weight_table_submarine: WeightTable,
    /// `weight_table_battleships`.
    pub weight_table_battleships: WeightTable,
    /// `weight_table_missileboat`.
    pub weight_table_missileboat: WeightTable,
    /// `weight_table_support_ships`.
    pub weight_table_support_ships: WeightTable,
    /// `weight_table_commando`.
    pub weight_table_commando: WeightTable,
    /// `weight_table_infantry`.
    pub weight_table_infantry: WeightTable,
    /// `weight_table_generic`.
    pub weight_table_generic: WeightTable,
    /// Threat map cache (`AiPlayer_ThreatMaps`; filled on demand).
    pub threat_maps: Vec<ThreatMap>,
}

impl Default for AiPlayer {
    fn default() -> Self {
        Self::new(TeamId::RED)
    }
}

impl AiPlayer {
    /// `AiPlayer::AiPlayer` — an empty team player.
    pub fn new(player_team: TeamId) -> Self {
        let team = player_team.0;

        Self {
            player_team,
            strategy: AiStrategy::Random,
            strategy_selected: false,
            greenhouse_ratio: -1,
            minefield_density: -1,
            upgrade_cost: 0,
            build_order: None,
            strategic_build_orders: Vec::new(),
            generic_build_orders: Vec::new(),
            need_init: true,
            tasks_pending: true,
            end_turn_retry_counter: 0,
            task_clear_ground_zone: None,
            task_clear_air_zone: None,
            task_list: Vec::new(),
            check_assaults_task: None,
            defense_reserve_task: None,
            find_mines_task: None,
            place_mines_task: None,
            attack_reserve_task: None,
            attack_tasks: vec![None; ATTACK_TASK_LIMIT_MIN as usize],
            attack_value_share: ATTACK_VALUE,
            spotted_units: Vec::new(),
            air_force: Vec::new(),
            ground_forces: Vec::new(),
            dimension_x: MAP_WIDTH,
            info_map: vec![INFO_MAP_NO_INFO; MAP_TILES],
            mine_map: vec![0; MAP_TILES],
            transport_orders: Vec::new(),
            target_location: Point::ZERO,
            weight_table_ground_defense: WeightTable::new(team),
            weight_table_scout: WeightTable::new(team),
            weight_table_tanks: WeightTable::new(team),
            weight_table_assault_guns: WeightTable::new(team),
            weight_table_missile_launcher: WeightTable::new(team),
            weight_table_air_defense: WeightTable::new(team),
            weight_table_aircrafts: WeightTable::new(team),
            weight_table_bomber: WeightTable::new(team),
            weight_table_9: WeightTable::new(team),
            weight_table_fastboat: WeightTable::new(team),
            weight_table_corvette: WeightTable::new(team),
            weight_table_submarine: WeightTable::new(team),
            weight_table_battleships: WeightTable::new(team),
            weight_table_missileboat: WeightTable::new(team),
            weight_table_support_ships: WeightTable::new(team),
            weight_table_commando: WeightTable::new(team),
            weight_table_infantry: WeightTable::new(team),
            weight_table_generic: WeightTable::new(team),
            threat_maps: Vec::new(),
        }
    }

    /// `AiPlayer::Init` (`aiplayer.cpp:2902`) — reset the player state and fill
    /// the 18 weight tables (`opponent` is the AI difficulty setting).
    pub fn init(&mut self, opponent: u8) {
        self.strategy = AiStrategy::Random;
        self.strategy_selected = false;
        self.greenhouse_ratio = -1;
        self.minefield_density = -1;
        self.spotted_units.clear();
        self.air_force.clear();
        self.ground_forces.clear();
        self.need_init = true;
        self.tasks_pending = true;
        self.task_list.clear();
        self.find_mines_task = None;
        self.place_mines_task = None;
        self.task_clear_ground_zone = None;
        self.task_clear_air_zone = None;
        self.check_assaults_task = None;
        self.attack_reserve_task = None;
        self.defense_reserve_task = None;
        self.attack_tasks = vec![None; ATTACK_TASK_LIMIT_MIN as usize];
        self.attack_value_share = ATTACK_VALUE;
        self.end_turn_retry_counter = 0;
        self.transport_orders.clear();
        self.target_location = Point::ZERO;
        // Per-turn scratch upgrade state (`ChooseUpgrade` overwrites both
        // before use; C++ `Init` leaves its POD fields untouched).
        self.upgrade_cost = 0;
        self.build_order = None;
        self.strategic_build_orders.clear();
        self.generic_build_orders.clear();
        self.info_map = vec![INFO_MAP_NO_INFO; MAP_TILES];
        self.mine_map = vec![0; MAP_TILES];
        self.threat_maps.clear();
        self.init_weight_tables(opponent);
    }

    /// `AiPlayer::GetStrategy`.
    pub fn get_strategy(&self) -> AiStrategy {
        self.strategy
    }

    /// `AiPlayer::GetAttackValueShare`.
    pub fn get_attack_value_share(&self) -> i32 {
        self.attack_value_share
    }

    /// `AiPlayer::GetTargetLocation`.
    pub fn get_target_location(&self) -> Point {
        self.target_location
    }

    /// `AiPlayer::ChangeTasksPendingFlag`.
    pub fn change_tasks_pending_flag(&mut self, value: bool) {
        self.tasks_pending = value;
    }

    /// `AiPlayer::IsEnemyTeam` (`aiplayer.cpp:2208`).
    pub(crate) fn is_enemy_team(&self, world: &GameState, team: TeamId) -> bool {
        team != self.player_team && super::task::is_enemy_team(world, team)
    }
}

#[cfg(test)]
#[path = "strategy_tests.rs"]
mod tests;
