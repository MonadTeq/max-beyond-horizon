//! The task kind enum and its class payloads.
//! Split from `tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskKind
// ---------------------------------------------------------------------------

/// State and type of a concrete task — the analog of `class Task*` from `task*.hpp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    /// `TaskActivate`.
    Activate {
        /// `unit_to_activate`.
        unit_to_activate: Option<UnitId>,
        /// `unit_parent`.
        unit_parent: Option<UnitId>,
        /// Zone cleared (`EventZoneCleared`).
        zone_cleared: bool,
        /// Activation ordered.
        activate_issued: bool,
    },
    /// `TaskAssistMove`.
    AssistMove {
        /// `transporters`.
        transporters: Vec<UnitId>,
    },
    /// `TaskAttack`.
    Attack(Box<AttackState>),
    /// `TaskAttackReserve`.
    AttackReserve {
        /// `units`.
        units: Vec<UnitId>,
        /// `site`.
        site: Point,
        /// `total_worth`.
        total_worth: i32,
    },
    /// `TaskAutoSurvey`.
    AutoSurvey {
        /// `central_site`.
        central_site: Point,
        /// `unit`.
        unit: Option<UnitId>,
        /// `radius`.
        radius: u16,
        /// `direction`.
        direction: u16,
        /// `position`.
        position: Point,
        /// `destination`.
        destination: Point,
        /// `direction2`.
        direction2: u16,
        /// `continue_search`.
        continue_search: bool,
        /// `location_found`.
        location_found: bool,
        /// `current_radius`.
        current_radius: u16,
    },
    /// `TaskCheckAssaults`.
    CheckAssaults {
        /// Index of the current unit in the list (the C++ iterator is replaced by an index).
        index: usize,
        /// There are unfinished checks.
        active: bool,
    },
    /// `TaskClearZone`.
    ClearZone {
        /// `state` (`CLEARZONE_STATE_*`).
        state: u8,
        /// `zones` — sites requiring clearing.
        zones: Vec<Point>,
        /// `moving_unit`.
        moving_unit: Option<UnitId>,
    },
    /// `TaskCreateUnit`.
    CreateUnit {
        /// `unit_type`.
        unit_type: UnitType,
        /// `site`.
        site: Point,
        /// `op_state`.
        op_state: u8,
        /// `builder` (`TaskCreate::builder`).
        builder: Option<UnitId>,
    },
    /// `TaskCreateBuilding`.
    CreateBuilding {
        /// `unit_type`.
        unit_type: UnitType,
        /// `site`.
        site: Point,
        /// `op_state`.
        op_state: u8,
        /// `builder`.
        builder: Option<UnitId>,
        /// `building`.
        building: Option<UnitId>,
        /// `manager` — the `TaskManageBuildings` id (or `None`).
        manager: Option<u32>,
        /// `needs_water_platforms`.
        needs_water_platforms: bool,
        /// `tasks` — child tasks (rubble/mine removal, platform).
        tasks: Vec<u32>,
    },
    /// `TaskEscort`.
    Escort {
        /// `target`.
        target: Option<UnitId>,
        /// `escort`.
        escort: Option<UnitId>,
        /// `unit_type`.
        unit_type: UnitType,
        /// `is_escort_requested`.
        is_escort_requested: bool,
    },
    /// `TaskExplore`.
    Explore {
        /// `TaskAbstractSearch`.
        search: SearchState,
        /// `obtain_requests[UNIT_END]`.
        obtain_requests: Vec<UnitType>,
    },
    /// `TaskDefenseAssistant`.
    DefenseAssistant {
        /// `manager`.
        manager: Option<u32>,
        /// `unit_type`.
        unit_type: UnitType,
    },
    /// `TaskDefenseReserve`.
    DefenseReserve {
        /// `managers[TASK_DEFENSE_MANAGER_COUNT]` — the eight `DefenseManager`s
        /// (`defense_manager.hpp`): the per-strategy unit rules, the reserve pool and
        /// the threat-sized asset budget of every defense type.
        managers: Vec<crate::ai::tasks::combat::DefenseManager>,
        /// `site`.
        site: Point,
    },
    /// `TaskDump`.
    Dump {
        /// `task_move`.
        task_move: Option<u32>,
        /// `transporter_unit`.
        transporter_unit: Option<UnitId>,
        /// `steps_limit`.
        steps_limit: i16,
        /// `direction`.
        direction: i16,
        /// `steps_counter`.
        steps_counter: i16,
        /// `destination`.
        destination: Point,
        /// `keep_searching`.
        keep_searching: bool,
    },
    /// `TaskFindMines`.
    FindMines {
        /// `TaskAbstractSearch`.
        search: SearchState,
    },
    /// `TaskFindPath`.
    FindPath {
        /// Request unit.
        unit: Option<UnitId>,
        /// Destination.
        destination: Point,
        /// Parent task waiting for a path.
        parent_move: Option<u32>,
        /// Request completed.
        finished: bool,
    },
    /// `TaskFrontalAttack`.
    FrontalAttack {
        /// `movement_in_progress`.
        movement_in_progress: bool,
        /// `spotted_unit`.
        spotted_unit: Option<u32>,
        /// `units1`.
        units1: Vec<UnitId>,
        /// `units2`.
        units2: Vec<UnitId>,
        /// `caution_level`.
        caution_level: CautionLevel,
        /// Target cell.
        site: Point,
    },
    /// `TaskGetMaterials`.
    GetMaterials {
        /// `TaskGetResource`.
        resource: GetResourceState,
        /// `materials_needed`.
        materials_needed: u16,
    },
    /// `TaskHabitatAssistant`.
    HabitatAssistant {
        /// `manager`.
        manager: Option<u32>,
    },
    /// `TaskKillUnit`.
    KillUnit(Box<KillUnitState>),
    /// `TaskManageBuildings`.
    ManageBuildings {
        /// `building_site`.
        building_site: Point,
        /// `units`.
        units: Vec<UnitId>,
        /// `tasks` — child `TaskCreateBuilding`s.
        tasks: Vec<u32>,
        /// `cargo_demand`.
        cargo_demand: Cargo,
        /// Primary initialization done.
        initialized: bool,
    },
    /// `TaskMineAssistant`.
    MineAssistant {
        /// `manager`.
        manager: Option<u32>,
    },
    /// `TaskMove`.
    Move(Box<MoveState>),
    /// `TaskMoveHome`.
    MoveHome {
        /// `unit`.
        unit: Option<UnitId>,
        /// Target cell.
        site: Point,
    },
    /// `TaskObtainUnits`.
    ObtainUnits {
        /// `units` — required types.
        units: Vec<UnitType>,
        /// `point`.
        point: Point,
        /// `init`.
        init: bool,
        /// `reinit`.
        reinit: bool,
    },
    /// `TaskPlaceMines`.
    PlaceMines {
        /// `units`.
        units: Vec<UnitId>,
        /// `mine_layer_count`.
        mine_layer_count: u16,
        /// `sea_mine_layer_count`.
        sea_mine_layer_count: u16,
    },
    /// `TaskConnectionAssistant`.
    ConnectionAssistant {
        /// `manager`.
        manager: Option<u32>,
    },
    /// `TaskRadarAssistant`.
    RadarAssistant {
        /// `manager`.
        manager: Option<u32>,
    },
    /// `TaskFrontierAssistant`.
    FrontierAssistant {
        /// The site around which the frontier is searched.
        site: Point,
    },
    /// `TaskPowerAssistant`.
    PowerAssistant {
        /// `manager`.
        manager: Option<u32>,
    },
    /// `TaskReload` (a `TaskRepair` subclass).
    Reload {
        /// `TaskRepair`.
        repair: RepairState,
    },
    /// `TaskRemoveMines` (a `TaskRemoveRubble` subclass).
    RemoveMines {
        /// `TaskRemoveRubble`.
        rubble: RemoveRubbleState,
    },
    /// `TaskRemoveRubble`.
    RemoveRubble(RemoveRubbleState),
    /// `TaskRendezvous`.
    Rendezvous {
        /// `unit1`.
        unit1: Option<UnitId>,
        /// `unit2`.
        unit2: Option<UnitId>,
        /// Completion mode.
        mode: RendezvousMode,
    },
    /// `TaskRepair`.
    Repair {
        /// `TaskRepair`.
        repair: RepairState,
    },
    /// `TaskRetreat`.
    Retreat {
        /// `unit_to_retreat`.
        unit_to_retreat: Option<UnitId>,
        /// `search_radius`.
        search_radius: i16,
        /// `position`.
        position: Point,
        /// `direction`.
        direction: i16,
        /// `steps_in_direction`.
        steps_in_direction: i16,
        /// `caution_level`.
        caution_level: CautionLevel,
        /// `found_valid_position`.
        found_valid_position: i8,
        /// Found retreat site.
        destination: Point,
    },
    /// `TaskSearchDestination`.
    SearchDestination {
        /// `unit`.
        unit: Option<UnitId>,
        /// `initial_position`.
        initial_position: Point,
        /// `search_task` — id `TaskAbstractSearch`.
        search_task: Option<u32>,
        /// `search_radius`.
        search_radius: u16,
        /// `index`.
        index: i16,
        /// `continue_search_at_radius`.
        continue_search_at_radius: bool,
        /// `is_doomed`.
        is_doomed: bool,
        /// `valid_sites`.
        valid_sites: i16,
        /// `searched_sites`.
        searched_sites: i16,
        /// `enterable_sites`.
        enterable_sites: i16,
        /// Found site.
        destination: Point,
    },
    /// `TaskScavenge`.
    Scavenge {
        /// `units`.
        units: Vec<UnitId>,
        /// `wait_for_unit`.
        wait_for_unit: bool,
    },
    /// `TaskSupportAttack`.
    SupportAttack {
        /// `units`.
        units: Vec<UnitId>,
        /// `unit_type1` (`INVALID_ID` = none).
        unit_type1: Option<UnitType>,
        /// `unit_type2` (`INVALID_ID` = none).
        unit_type2: Option<UnitType>,
        /// `unit_flags`.
        unit_flags: u32,
    },
    /// `TaskSurvey`.
    Survey {
        /// `TaskAbstractSearch`.
        search: SearchState,
    },
    /// `TaskTransport`.
    Transport {
        /// `transporter_unit_type`.
        transporter_unit_type: UnitType,
        /// `unit_transporter`.
        unit_transporter: Option<UnitId>,
        /// `move_tasks` — clients.
        move_tasks: Vec<u32>,
        /// `task_move`.
        task_move: Option<u32>,
        /// `task_obtain_units`.
        task_obtain_units: Option<u32>,
        /// The transporter's own `TaskMove` child (C++ `TaskMove` created in
        /// `Execute`); kept so that a new one is not appended every turn.
        transporter_move: Option<u32>,
        /// The cell the transporter unloads the current client on
        /// (`TaskTransport_FinishTransport`); the release is observed here because
        /// the port has no `EventUnitUnloaded` notification.
        unload_site: Option<Point>,
    },
    /// `TaskUpdateTerrain`.
    UpdateTerrain {
        /// `location`.
        location: Point,
    },
    /// `TaskUpgrade` (a `TaskRepair` subclass).
    Upgrade {
        /// `TaskRepair`.
        repair: RepairState,
    },
    /// `TaskWaitToAttack`.
    WaitToAttack {
        /// `attacker`.
        attacker: Option<UnitId>,
    },
}
