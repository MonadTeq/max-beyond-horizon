//! AI task classes (`ai/tasks/*`) — a port of `task*.cpp` / `task*.hpp`.
//!
//! Each task class is a [`TaskKind`] variant with the state fields of
//! the corresponding `task*.hpp`, plus lifecycle handlers
//! (`Init`/`BeginTurn`/`EndTurn`/`Execute`/`AddUnit`/…). Handlers
//! are grouped by file:
//!
//! | File | C++ classes |
//! |---|---|
//! | [`create`] | `taskcreate.cpp`, `taskcreateunit.cpp`, `taskcreatebuilding.cpp`, `taskobtainunits.cpp`, `taskactivate.cpp` |
//! | [`combat`] | `taskattack.cpp`, `taskkillunit.cpp`, `taskfrontalattack.cpp`, `taskwaittoattack.cpp`, `tasksupportattack.cpp`, `taskattackreserve.cpp`, `taskdefensereserve.cpp`, `taskescort.cpp`, `taskretreat.cpp` |
//! | [`move`] | `taskmove.cpp`, `taskmovehome.cpp`, `taskfindpath.cpp`, `tasksearchdestination.cpp`, `taskrendezvous.cpp`, `taskassistmove.cpp`, `tasktransport.cpp`, `taskdump.cpp` |
//! | [`build`] | `taskmanagebuildings.cpp`, `taskpowerassistant.cpp`, `taskhabitatassistant.cpp`, `taskradarassistant.cpp`, `taskconnectionassistant.cpp`, `taskdefenseassistant.cpp`, `taskfrontierassistant.cpp`, `taskmineassistant.cpp`, `taskupdateterrain.cpp` |
//! | [`misc`] | `taskgetresource.cpp`, `taskgetmaterials.cpp`, `taskrepair.cpp`, `taskreload.cpp`, `taskupgrade.cpp`, `taskremoverubble.cpp`, `taskremovemines.cpp`, `taskfindmines.cpp`, `taskplacemines.cpp`, `taskscavenge.cpp`, `taskabstractsearch.cpp`, `tasksurvey.cpp`, `taskexplore.cpp`, `taskautosurvey.cpp`, `taskclearzone.cpp`, `taskcheckassaults.cpp` |
//!
//! # How tasks access the game
//!
//! A task lives in [`crate::ai::task_manager::TaskManager`], which is in
//! `GameState.ai.task_manager`. Mutating handlers receive
//! [`TaskCtx`] — `&mut TaskManager` + `&mut GameState` at once; `TaskKind`
//! itself is taken from a clone of the task and written back after the call
//! (`TaskManager::write_kind`). This repeats the semantics of C++ pointers
//! (`SmartPointer<Task>`) and avoids borrowing `Self` because of the game
//! state.

use crate::enums::{CautionLevel, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::team::{Cargo, TeamId};
use crate::unit::{Rect, UnitId, UnitInfo, UnitListKind};
use crate::unit_order;

use super::task::{
    TaskHeader, TASK_PRIORITY_MOVE, TASK_TYPE_ACTIVATE, TASK_TYPE_ASSIST_MOVE, TASK_TYPE_ATTACK,
    TASK_TYPE_ATTACK_RESERVE, TASK_TYPE_AUTO_SURVEY, TASK_TYPE_CHECK_ASSAULTS,
    TASK_TYPE_CLEAR_ZONE, TASK_TYPE_CONNECTION_ASSISTANT, TASK_TYPE_CREATE_BUILDING,
    TASK_TYPE_CREATE_UNIT, TASK_TYPE_DEFENSE_ASSISTANT, TASK_TYPE_DEFENSE_RESERVE, TASK_TYPE_DUMP,
    TASK_TYPE_ESCORT, TASK_TYPE_EXPLORE, TASK_TYPE_FIND_MINES, TASK_TYPE_FIND_PATH,
    TASK_TYPE_FRONTAL_ATTACK, TASK_TYPE_FRONTIER_ASSISTANT, TASK_TYPE_GET_MATERIALS,
    TASK_TYPE_HABITAT_ASSISTANT, TASK_TYPE_KILL_UNIT, TASK_TYPE_MANAGE_BUILDINGS,
    TASK_TYPE_MINE_ASSISTANT, TASK_TYPE_MOVE, TASK_TYPE_MOVE_HOME, TASK_TYPE_OBTAIN_UNITS,
    TASK_TYPE_PLACE_MINES, TASK_TYPE_POWER_ASSISTANT, TASK_TYPE_RADAR_ASSISTANT, TASK_TYPE_RELOAD,
    TASK_TYPE_REMOVE_MINES, TASK_TYPE_REMOVE_RUBBLE, TASK_TYPE_RENDEZVOUS, TASK_TYPE_REPAIR,
    TASK_TYPE_RETREAT, TASK_TYPE_SCAVENGE, TASK_TYPE_SEARCH_DESTINATION, TASK_TYPE_SUPPORT_ATTACK,
    TASK_TYPE_SURVEY, TASK_TYPE_TRANSPORT, TASK_TYPE_UPDATE_TERRAIN, TASK_TYPE_UPGRADE,
    TASK_TYPE_WAIT_TO_ATTACK,
};
use super::task_manager::TaskManager;
use super::Task;
mod constructors;
mod ctx;
mod helpers;
mod kind;
mod lifecycle;
mod queries;

pub use self::ctx::TaskCtx;
pub(crate) use self::helpers::append_task;
pub(crate) use self::helpers::task_begin_turn;
pub(crate) use self::helpers::task_end_turn;
pub(crate) use self::helpers::task_execute;
pub use self::helpers::RetreatState;
pub use self::kind::TaskKind;

pub mod build;
pub mod combat;
pub mod create;
pub mod misc;
pub mod move_tasks;
pub mod search;

// ---------------------------------------------------------------------------
// Task class state (fields from task*.hpp)
// ---------------------------------------------------------------------------

/// `ATTACK_STATE_*` (`taskattack.hpp:33`).
pub mod attack_state {
    /// `ATTACK_STATE_INIT`.
    pub const INIT: u8 = 0;
    /// `ATTACK_STATE_WAIT`.
    pub const WAIT: u8 = 1;
    /// `ATTACK_STATE_GATHER_FORCES`.
    pub const GATHER_FORCES: u8 = 2;
    /// `ATTACK_STATE_ADVANCE`.
    pub const ADVANCE: u8 = 3;
    /// `ATTACK_STATE_ADVANCE_USING_TRANSPORT`.
    pub const ADVANCE_USING_TRANSPORT: u8 = 4;
    /// `ATTACK_STATE_NORMAL_SEARCH`.
    pub const NORMAL_SEARCH: u8 = 5;
    /// `ATTACK_STATE_BOLD_SEARCH`.
    pub const BOLD_SEARCH: u8 = 6;
    /// `ATTACK_STATE_ATTACK`.
    pub const ATTACK: u8 = 7;
}

/// `CREATE_UNIT_STATE_*` (`taskcreateunit.cpp:33`).
pub mod create_unit_state {
    /// `CREATE_UNIT_STATE_INITIALIZING`.
    pub const INITIALIZING: u8 = 0;
    /// `CREATE_UNIT_STATE_OBTAININING_BUILDER`.
    pub const OBTAINING_BUILDER: u8 = 1;
    /// `CREATE_UNIT_STATE_WAITING_FOR_MATERIALS`.
    pub const WAITING_FOR_MATERIALS: u8 = 2;
    /// `CREATE_UNIT_STATE_BUILDING`.
    pub const BUILDING: u8 = 3;
    /// `CREATE_UNIT_STATE_ACTIVATING`.
    pub const ACTIVATING: u8 = 4;
    /// `CREATE_UNIT_STATE_FINISHED`.
    pub const FINISHED: u8 = 5;
}

/// `CREATE_BUILDING_STATE_*` (`taskcreatebuilding.cpp:50`).
pub mod create_building_state {
    /// `CREATE_BUILDING_STATE_INITIALIZING`.
    pub const INITIALIZING: u8 = 0;
    /// `CREATE_BUILDING_STATE_WAITING_FOR_PLATFORM`.
    pub const WAITING_FOR_PLATFORM: u8 = 1;
    /// `CREATE_BUILDING_STATE_REMOVING_MINE`.
    pub const REMOVING_MINE: u8 = 2;
    /// `CREATE_BUILDING_STATE_GETTING_BUILDER`.
    pub const GETTING_BUILDER: u8 = 3;
    /// `CREATE_BUILDING_STATE_GETTING_MATERIALS`.
    pub const GETTING_MATERIALS: u8 = 4;
    /// `CREATE_BUILDING_STATE_EVALUTING_SITE`.
    pub const EVALUATING_SITE: u8 = 5;
    /// `CREATE_BUILDING_STATE_SITE_BLOCKED`.
    pub const SITE_BLOCKED: u8 = 6;
    /// `CREATE_BUILDING_STATE_MOVING_TO_SITE`.
    pub const MOVING_TO_SITE: u8 = 7;
    /// `CREATE_BUILDING_STATE_CLEARING_SITE`.
    pub const CLEARING_SITE: u8 = 8;
    /// `CREATE_BUILDING_STATE_BUILDING`.
    pub const BUILDING: u8 = 9;
    /// `CREATE_BUILDING_STATE_MOVING_OFF_SITE`.
    pub const MOVING_OFF_SITE: u8 = 10;
    /// `CREATE_BUILDING_STATE_FINISHED`.
    pub const FINISHED: u8 = 11;
}

/// `TaskAttack` — attack state (`taskattack.hpp:44`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AttackState {
    /// `target_team`.
    pub target_team: Option<TeamId>,
    /// `op_state`.
    pub op_state: u8,
    /// `primary_targets` — `TaskKillUnit` tasks.
    pub primary_targets: Vec<u32>,
    /// `secondary_targets`.
    pub secondary_targets: Vec<u32>,
    /// `SpottedUnit` index the attack was started on (`TaskAttack` constructor).
    pub initial_target: Option<u32>,
    /// `kill_unit_task`.
    pub kill_unit_task: Option<u32>,
    /// `support_attack_task`.
    pub support_attack_task: Option<u32>,
    /// `leader`.
    pub leader: Option<UnitId>,
    /// `leader_task`.
    pub leader_task: Option<u32>,
    /// `access_flags`.
    pub access_flags: u32,
    /// `recon_unit`.
    pub recon_unit: Option<UnitId>,
    /// `managed_unit_types`.
    pub managed_unit_types: Vec<UnitType>,
    /// `attack_zone_reached`.
    pub attack_zone_reached: bool,
    /// `fire_target` (id of the target that was fired at).
    pub fire_target: Option<UnitId>,
    /// `fire_turn`.
    pub fire_turn: i32,
    /// `defenders_fire`.
    pub defenders_fire: i32,
    /// Last computed safe scan distance against air targets
    /// (`TaskAttack::GetSafeDistances`).
    pub safe_distance_air: i32,
    /// Last computed safe scan distance against ground targets.
    pub safe_distance_ground: i32,
    /// Rally site (`DeterminePosition`).
    pub site: Point,
}

/// `TaskKillUnit::UnitDamage` — a unit's contribution to damage against the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitDamage {
    /// Unit.
    pub unit: UnitId,
    /// Expected damage.
    pub damage: i32,
}

/// `TaskKillUnit` — target destruction state (`taskkillunit.hpp:42`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KillUnitState {
    /// `unit_requests`.
    pub unit_requests: u16,
    /// `spotted_unit` — the `SpottedUnit` id in `AiPlayer::spotted_units`.
    pub spotted_unit: Option<u32>,
    /// `units`.
    pub units: Vec<UnitId>,
    /// `unit_damages`.
    pub unit_damages: Vec<UnitDamage>,
    /// `required_damage`.
    pub required_damage: u16,
    /// `hits`.
    pub hits: u16,
    /// `managed_unit`.
    pub managed_unit: Option<UnitId>,
    /// `weight_table` — the types used to finish the target.
    pub weight_table: super::weight::WeightTable,
    /// `seek_target`.
    pub seek_target: bool,
    /// `recruit_turn`.
    pub recruit_turn: i32,
    /// Target position (`spotted_unit->GetLastPosition`).
    pub target_position: Point,
    /// Target type.
    pub target_type: Option<UnitType>,
    /// Active recruit gathering this turn (`HoldRecruitsThisTurn`).
    pub recruits_held: bool,
}

/// `TaskMove` — movement state (`taskmove.hpp:41`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveState {
    /// `passenger`.
    pub passenger: Option<UnitId>,
    /// `minimum_distance`.
    pub minimum_distance: u16,
    /// `caution_level`.
    pub caution_level: CautionLevel,
    /// `passenger_waypoint`.
    pub passenger_waypoint: Point,
    /// `transport_waypoint`.
    pub transport_waypoint: Point,
    /// `destination_waypoint`.
    pub destination_waypoint: Point,
    /// `transporter_unit_type`.
    pub transporter_unit_type: Option<UnitType>,
    /// `passenger_destination`.
    pub passenger_destination: Point,
    /// `planned_path`.
    pub planned_path: Vec<Point>,
    /// `finish_on_arrival`.
    pub finish_on_arrival: bool,
    /// `is_optional`.
    pub is_optional: bool,
    /// `move_order_issued`.
    pub move_order_issued: bool,
    /// `path_result`.
    pub path_result: u8,
    /// Destination (`GetDestination`).
    pub destination: Point,
    /// The unit that moves.
    pub unit: Option<UnitId>,
    /// The order was issued and a path was requested.
    pub started: bool,
    /// The request's real destination before the transport split
    /// (C++ `passenger_destination`/`destination_waypoint`; `AttemptTransport`
    /// rewrites `destination_waypoint` to the boarding cell).
    pub final_destination: Point,
    /// The move needs a transporter (`TaskMove::AttemptTransport`).
    pub transport_needed: bool,
    /// The passenger is in the transporter's hold (C++ `ORDER_IDLE` +
    /// `parent_unit == transporter`); without the `EventUnitLoaded` event the
    /// task polls this flag.
    pub transport_loaded: bool,
    /// The `TaskTransport` that carries the passenger.
    pub transport_task: Option<u32>,
}

impl Default for MoveState {
    fn default() -> Self {
        Self {
            passenger: None,
            minimum_distance: 0,
            caution_level: CautionLevel::AvoidNextTurnsFire,
            passenger_waypoint: Point::ZERO,
            transport_waypoint: Point::ZERO,
            destination_waypoint: Point::ZERO,
            transporter_unit_type: None,
            passenger_destination: Point::ZERO,
            planned_path: Vec::new(),
            finish_on_arrival: false,
            is_optional: false,
            move_order_issued: false,
            path_result: TASKMOVE_RESULT_NONE,
            destination: Point::ZERO,
            unit: None,
            started: false,
            final_destination: Point::ZERO,
            transport_needed: false,
            transport_loaded: false,
            transport_task: None,
        }
    }
}

/// "No result" for `TaskMove::path_result`.
pub const TASKMOVE_RESULT_NONE: u8 = 0xFF;

/// `TaskAbstractSearch` — abstract search state (`taskabstractsearch.hpp`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchState {
    /// `point`.
    pub point: Point,
    /// `units`.
    pub units: Vec<UnitId>,
    /// `requestors`.
    pub requestors: i16,
}

/// `TaskRepair` (base for `TaskReload`/`TaskUpgrade`) — `taskrepair.hpp:43`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepairState {
    /// `target_unit`.
    pub target_unit: Option<UnitId>,
    /// `operator_unit`.
    pub operator_unit: Option<UnitId>,
    /// Waiting for the operator to arrive.
    pub operator_requested: bool,
}

/// `TaskRemoveRubble` (base for `TaskRemoveMines`) — `taskremoverubble.hpp:33`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoveRubbleState {
    /// `unit`.
    pub unit: Option<UnitId>,
    /// `target`.
    pub target: Option<UnitId>,
    /// Target cell (`target->grid`).
    pub site: Point,
    /// A unit request was made.
    pub unit_requested: bool,
}

/// `TaskGetResource` — supply state (`taskgetresource.hpp:32`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GetResourceState {
    /// `requestor` — who it is delivered to.
    pub requestor: Option<UnitId>,
    /// `supplier` — who delivers.
    pub supplier: Option<UnitId>,
    /// `source` — from where.
    pub source: Option<UnitId>,
    /// Transportation started.
    pub started: bool,
}

/// `TaskRendezvous` completion mode — the result of the `Primary/Secondary` callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendezvousMode {
    /// Both units are in place.
    Success,
    /// Failed.
    Failed,
}

/// `TaskDump`/`TaskTransport` — unload direction.
pub const DUMP_NONE: i16 = -1;

impl Default for TaskKind {
    fn default() -> Self {
        Self::MineAssistant { manager: None }
    }
}

// ---------------------------------------------------------------------------
// Task class constructors (C++ `Task*::Task*` constructors)
// ---------------------------------------------------------------------------

impl TaskKind {}

impl<'a> TaskCtx<'a> {}

impl Default for RetreatState {
    fn default() -> Self {
        Self {
            unit_to_retreat: None,
            search_radius: 0,
            position: Point::ZERO,
            direction: 0,
            steps_in_direction: 0,
            caution_level: CautionLevel::None,
            found_valid_position: 0,
            destination: Point::ZERO,
        }
    }
}

// ---------------------------------------------------------------------------
// Lifecycle: dispatch by task class
// ---------------------------------------------------------------------------

impl TaskKind {}

// ---------------------------------------------------------------------------
// Lifecycle: each module handles its variants and reports it
// ---------------------------------------------------------------------------

impl TaskKind {}
