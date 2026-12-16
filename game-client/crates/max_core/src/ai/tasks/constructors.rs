//! TaskKind constructors for the task classes.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

impl TaskKind {
    /// `TaskCreateUnit::TaskCreateUnit(unit_type, task, site)`.
    pub fn create_unit(unit_type: UnitType, site: Point) -> Self {
        Self::CreateUnit {
            unit_type,
            site,
            op_state: create_unit_state::INITIALIZING,
            builder: None,
        }
    }
    /// `TaskCreateBuilding::TaskCreateBuilding(task, priority, unit_type, site, manager)`.
    pub fn create_building(unit_type: UnitType, site: Point, manager: Option<u32>) -> Self {
        Self::CreateBuilding {
            unit_type,
            site,
            op_state: create_building_state::INITIALIZING,
            builder: None,
            building: None,
            manager,
            needs_water_platforms: false,
            tasks: Vec::new(),
        }
    }
    /// `TaskTransport::TaskTransport(TaskMove*, transporter)`
    /// (`tasktransport.cpp:36`) — the task starts with its first client and the
    /// transporter type it needs; `Init` requests the transporter when the team
    /// does not own one yet.
    pub fn transport(client_task: u32, transporter_unit_type: UnitType) -> Self {
        Self::Transport {
            transporter_unit_type,
            unit_transporter: None,
            move_tasks: vec![client_task],
            task_move: Some(client_task),
            task_obtain_units: None,
            transporter_move: None,
            unload_site: None,
        }
    }
    /// `TaskObtainUnits::TaskObtainUnits(task, point)` (`taskobtainunits.cpp:26`):
    /// the C++ constructor sets `init = reinit = true`.
    pub fn obtain_units(point: Point) -> Self {
        Self::ObtainUnits {
            units: Vec::new(),
            point,
            init: true,
            reinit: true,
        }
    }
    /// `TaskMove::TaskMove(unit, task, minimum_distance, caution_level, destination, callback)`.
    pub fn move_to(
        unit: UnitId,
        destination: Point,
        minimum_distance: u16,
        caution_level: CautionLevel,
    ) -> Self {
        let mut state = MoveState::default();
        state.unit = Some(unit);
        state.destination = destination;
        state.destination_waypoint = destination;
        state.minimum_distance = minimum_distance;
        state.caution_level = caution_level;
        Self::Move(Box::new(state))
    }
    /// `TaskFrontalAttack::TaskFrontalAttack(team, spotted_unit, caution_level)`.
    pub fn frontal_attack(spotted_unit: u32, site: Point, caution_level: CautionLevel) -> Self {
        Self::FrontalAttack {
            movement_in_progress: false,
            spotted_unit: Some(spotted_unit),
            units1: Vec::new(),
            units2: Vec::new(),
            caution_level,
            site,
        }
    }
    /// `TaskRetreat::TaskRetreat(unit, task, priority, caution_level)`.
    pub fn retreat(unit: UnitId, _task: Option<u32>, caution_level: CautionLevel) -> Self {
        Self::Retreat {
            unit_to_retreat: Some(unit),
            search_radius: 3,
            position: Point::ZERO,
            direction: 0,
            steps_in_direction: 0,
            caution_level,
            found_valid_position: 0,
            destination: Point::ZERO,
        }
    }
    /// `TaskRepair::TaskRepair(unit)`.
    pub fn repair(unit: UnitId) -> Self {
        Self::Repair {
            repair: RepairState {
                target_unit: Some(unit),
                operator_unit: None,
                operator_requested: false,
            },
        }
    }
    /// `TaskReload::TaskReload(unit)`.
    pub fn reload(unit: UnitId) -> Self {
        Self::Reload {
            repair: RepairState {
                target_unit: Some(unit),
                operator_unit: None,
                operator_requested: false,
            },
        }
    }
    /// `TaskUpgrade::TaskUpgrade(unit)`.
    pub fn upgrade(unit: UnitId) -> Self {
        Self::Upgrade {
            repair: RepairState {
                target_unit: Some(unit),
                operator_unit: None,
                operator_requested: false,
            },
        }
    }
    /// `TaskWaitToAttack::TaskWaitToAttack(unit)`.
    pub fn wait_to_attack(unit: UnitId) -> Self {
        Self::WaitToAttack {
            attacker: Some(unit),
        }
    }
    /// `TaskSupportAttack::TaskSupportAttack(task)` (`tasksupportattack.cpp:142`).
    pub fn support_attack() -> Self {
        Self::SupportAttack {
            units: Vec::new(),
            unit_type1: None,
            unit_type2: None,
            unit_flags: 0,
        }
    }
    /// `TaskAttack::TaskAttack(spotted_unit, priority)`.
    pub fn attack(target_team: TeamId, site: Point, initial_target: Option<u32>) -> Self {
        let mut state = AttackState::default();
        state.target_team = Some(target_team);
        state.site = site;
        state.initial_target = initial_target;
        // C++ sets `access_flags = 0` in the constructor; `Init` sets the mobile
        // mask and `BeginTurn` narrows it to land or sea.
        state.access_flags = 0;
        Self::Attack(Box::new(state))
    }
    /// `TaskKillUnit::TaskKillUnit(task_attack, spotted_unit, priority)`.
    pub fn kill_unit(target: UnitId, target_type: UnitType, position: Point) -> Self {
        let mut state = KillUnitState::default();
        state.target_position = position;
        state.target_type = Some(target_type);
        let _ = target;
        state.required_damage = u16::MAX;
        state.recruit_turn = -1;
        let _ = TASK_PRIORITY_MOVE;
        Self::KillUnit(Box::new(state))
    }
    /// `TaskManageBuildings::TaskManageBuildings(team, site)`.
    pub fn manage_buildings(site: Point) -> Self {
        Self::ManageBuildings {
            building_site: site,
            units: Vec::new(),
            tasks: Vec::new(),
            cargo_demand: Cargo::init(),
            initialized: false,
        }
    }
    /// `TaskMineAssistant::TaskMineAssistant(team)`.
    pub fn mine_assistant() -> Self {
        Self::MineAssistant { manager: None }
    }
    /// `TaskSurvey::TaskSurvey(team, point)`.
    pub fn survey(point: Point) -> Self {
        Self::Survey {
            search: SearchState {
                point,
                ..SearchState::default()
            },
        }
    }
    /// `TaskExplore::TaskExplore(team, point)`.
    pub fn explore(point: Point) -> Self {
        Self::Explore {
            search: SearchState {
                point,
                ..SearchState::default()
            },
            obtain_requests: Vec::new(),
        }
    }
    /// Prototype `TaskFindMines::TaskFindMines(team, point)`.
    pub fn find_mines(point: Point) -> Self {
        Self::FindMines {
            search: SearchState {
                point,
                ..SearchState::default()
            },
        }
    }
    /// `TaskUpdateTerrain::TaskUpdateTerrain(team)`.
    pub fn update_terrain() -> Self {
        Self::UpdateTerrain {
            location: Point::ZERO,
        }
    }
    /// `TaskScavenge::TaskScavenge(team)`.
    pub fn scavenge() -> Self {
        Self::Scavenge {
            units: Vec::new(),
            wait_for_unit: false,
        }
    }
    /// `TaskPlaceMines::TaskPlaceMines(team)`.
    pub fn place_mines() -> Self {
        Self::PlaceMines {
            units: Vec::new(),
            mine_layer_count: 0,
            sea_mine_layer_count: 0,
        }
    }
    /// Task type (`GetType`).
    pub fn get_type(&self) -> u8 {
        match self {
            Self::Activate { .. } => TASK_TYPE_ACTIVATE,
            Self::AssistMove { .. } => TASK_TYPE_ASSIST_MOVE,
            Self::Attack(_) => TASK_TYPE_ATTACK,
            Self::AttackReserve { .. } => TASK_TYPE_ATTACK_RESERVE,
            Self::AutoSurvey { .. } => TASK_TYPE_AUTO_SURVEY,
            Self::CheckAssaults { .. } => TASK_TYPE_CHECK_ASSAULTS,
            Self::ClearZone { .. } => TASK_TYPE_CLEAR_ZONE,
            Self::CreateUnit { .. } => TASK_TYPE_CREATE_UNIT,
            Self::CreateBuilding { .. } => TASK_TYPE_CREATE_BUILDING,
            Self::Escort { .. } => TASK_TYPE_ESCORT,
            Self::Explore { .. } => TASK_TYPE_EXPLORE,
            Self::DefenseAssistant { .. } => TASK_TYPE_DEFENSE_ASSISTANT,
            Self::DefenseReserve { .. } => TASK_TYPE_DEFENSE_RESERVE,
            Self::Dump { .. } => TASK_TYPE_DUMP,
            Self::FindMines { .. } => TASK_TYPE_FIND_MINES,
            Self::FindPath { .. } => TASK_TYPE_FIND_PATH,
            Self::FrontalAttack { .. } => TASK_TYPE_FRONTAL_ATTACK,
            Self::GetMaterials { .. } => TASK_TYPE_GET_MATERIALS,
            Self::HabitatAssistant { .. } => TASK_TYPE_HABITAT_ASSISTANT,
            Self::KillUnit(_) => TASK_TYPE_KILL_UNIT,
            Self::ManageBuildings { .. } => TASK_TYPE_MANAGE_BUILDINGS,
            Self::MineAssistant { .. } => TASK_TYPE_MINE_ASSISTANT,
            Self::Move(_) => TASK_TYPE_MOVE,
            Self::MoveHome { .. } => TASK_TYPE_MOVE_HOME,
            Self::ObtainUnits { .. } => TASK_TYPE_OBTAIN_UNITS,
            Self::PlaceMines { .. } => TASK_TYPE_PLACE_MINES,
            Self::ConnectionAssistant { .. } => TASK_TYPE_CONNECTION_ASSISTANT,
            Self::RadarAssistant { .. } => TASK_TYPE_RADAR_ASSISTANT,
            Self::FrontierAssistant { .. } => TASK_TYPE_FRONTIER_ASSISTANT,
            Self::PowerAssistant { .. } => TASK_TYPE_POWER_ASSISTANT,
            Self::Reload { .. } => TASK_TYPE_RELOAD,
            Self::RemoveMines { .. } => TASK_TYPE_REMOVE_MINES,
            Self::RemoveRubble(_) => TASK_TYPE_REMOVE_RUBBLE,
            Self::Rendezvous { .. } => TASK_TYPE_RENDEZVOUS,
            Self::Repair { .. } => TASK_TYPE_REPAIR,
            Self::Retreat { .. } => TASK_TYPE_RETREAT,
            Self::SearchDestination { .. } => TASK_TYPE_SEARCH_DESTINATION,
            Self::Scavenge { .. } => TASK_TYPE_SCAVENGE,
            Self::SupportAttack { .. } => TASK_TYPE_SUPPORT_ATTACK,
            Self::Survey { .. } => TASK_TYPE_SURVEY,
            Self::Transport { .. } => TASK_TYPE_TRANSPORT,
            Self::UpdateTerrain { .. } => TASK_TYPE_UPDATE_TERRAIN,
            Self::Upgrade { .. } => TASK_TYPE_UPGRADE,
            Self::WaitToAttack { .. } => TASK_TYPE_WAIT_TO_ATTACK,
        }
    }
}
