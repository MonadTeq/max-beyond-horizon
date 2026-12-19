//! AI task base class — C++ `class Task` (`task.cpp`/`task.hpp`).
//!
//! # What is here
//!
//! * task type constants [`TASK_TYPE_*`] and their names (`Task_TaskNames`);
//! * the priority scale [`TASK_PRIORITY_*`] (lower is more urgent; the high byte —
//!   the level, the low one — an offset within the level, C++ `TASK_PRIORITY_*`);
//! * [`Task`] — common fields (`id`, `team`, `base_priority`, `parent`,
//!   scheduling flags) plus [`TaskKind`] — the state of a concrete task class
//!   (a structural analog of subclass fields in `task*.hpp`);
//! * free `Task_*` functions from `task.cpp` (readiness to accept orders,
//!   the "unit is doomed" estimate, retreat, adjacency, estimate of turns until
//!   game end) — they are needed by tasks, `aiattack.cpp` and `task_manager.cpp`;
//! * estimates relying on AI maps ([`crate::ai::strategy::AiPlayer`]).
//!
//! The free functions live in two private child modules split by concern: `readiness`
//! (readiness, unit-list and caution-level queries) and `combat` (recruitment, shot
//! reservation, retreat). Both are re-exported here, so the `crate::ai::task::*` paths
//! are unchanged.
//!
//! # Determinism
//!
//! `ComparePriority` (C++ `Task::ComparePriority`) does not saturate outside
//! the `±TASK_PRIORITY_TOLERANCE` window and inside the window returns the difference
//! of the dynamic `GetPriority()` and the argument — as in C++ (`task.cpp:444`).

use crate::classification::UnitTypeClassify;
use crate::enums::{unit_flags, CautionLevel, Opponent, UnitOrder, UnitOrderState, UnitType};
use crate::game::{GameState, PLAYER_TEAM_COUNT};
use crate::geo::Point;
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo};

use super::tasks::TaskKind;

// The free `Task_*` functions live in private child modules (HR-2.2).
mod combat;
mod readiness;

pub(crate) use self::combat::task_is_recruitable;
pub(crate) use self::combat::task_is_unit_doomed_to_destruction;
pub(crate) use self::combat::task_remove_movement_tasks;
pub(crate) use self::combat::task_retreat_from_danger;
pub(crate) use self::combat::task_retreat_if_necessary;
pub(crate) use self::combat::task_should_reserve_shot;
pub(crate) use self::combat::team_of;
pub(crate) use self::readiness::default_caution_level;
pub(crate) use self::readiness::is_enemy_team;
pub(crate) use self::readiness::task_estimate_turns_till_mission_end;
pub(crate) use self::readiness::task_get_ready_units_count;
pub use self::readiness::task_is_adjacent;
pub(crate) use self::readiness::task_is_ready_to_take_orders;
pub use self::readiness::task_is_repair_due;
pub use self::readiness::task_unit_list_kind;

// ---------------------------------------------------------------------------
// Task types — C++ `enum TaskType_*` (`task.hpp:33`)
// ---------------------------------------------------------------------------

/// `TaskType_TaskActivate`.
pub const TASK_TYPE_ACTIVATE: u8 = 0;
/// `TaskType_TaskAssistMove`.
pub const TASK_TYPE_ASSIST_MOVE: u8 = 1;
/// `TaskType_TaskAttack`.
pub const TASK_TYPE_ATTACK: u8 = 2;
/// `TaskType_TaskAttackReserve`.
pub const TASK_TYPE_ATTACK_RESERVE: u8 = 3;
/// `TaskType_TaskAutoSurvey`.
pub const TASK_TYPE_AUTO_SURVEY: u8 = 4;
/// `TaskType_TaskCheckAssaults`.
pub const TASK_TYPE_CHECK_ASSAULTS: u8 = 6;
/// `TaskType_TaskClearZone`.
pub const TASK_TYPE_CLEAR_ZONE: u8 = 7;
/// `TaskType_TaskCreateUnit`.
pub const TASK_TYPE_CREATE_UNIT: u8 = 8;
/// `TaskType_TaskCreateBuilding`.
pub const TASK_TYPE_CREATE_BUILDING: u8 = 9;
/// `TaskType_TaskEscort`.
pub const TASK_TYPE_ESCORT: u8 = 10;
/// `TaskType_TaskExplore`.
pub const TASK_TYPE_EXPLORE: u8 = 11;
/// `TaskType_TaskDefenseAssistant`.
pub const TASK_TYPE_DEFENSE_ASSISTANT: u8 = 12;
/// `TaskType_TaskDefenseReserve`.
pub const TASK_TYPE_DEFENSE_RESERVE: u8 = 13;
/// `TaskType_TaskDump`.
pub const TASK_TYPE_DUMP: u8 = 14;
/// `TaskType_TaskFindMines`.
pub const TASK_TYPE_FIND_MINES: u8 = 15;
/// `TaskType_TaskFindPath`.
pub const TASK_TYPE_FIND_PATH: u8 = 16;
/// `TaskType_TaskFrontalAttack`.
pub const TASK_TYPE_FRONTAL_ATTACK: u8 = 17;
/// `TaskType_TaskGetMaterials`.
pub const TASK_TYPE_GET_MATERIALS: u8 = 18;
/// `TaskType_TaskHabitatAssistant`.
pub const TASK_TYPE_HABITAT_ASSISTANT: u8 = 19;
/// `TaskType_TaskKillUnit`.
pub const TASK_TYPE_KILL_UNIT: u8 = 20;
/// `TaskType_TaskManageBuildings`.
pub const TASK_TYPE_MANAGE_BUILDINGS: u8 = 21;
/// `TaskType_TaskMineAssisstant`.
pub const TASK_TYPE_MINE_ASSISTANT: u8 = 22;
/// `TaskType_TaskMove`.
pub const TASK_TYPE_MOVE: u8 = 23;
/// `TaskType_TaskMoveHome`.
pub const TASK_TYPE_MOVE_HOME: u8 = 24;
/// `TaskType_TaskObtainUnits`.
pub const TASK_TYPE_OBTAIN_UNITS: u8 = 25;
/// `TaskType_TaskPlaceMines`.
pub const TASK_TYPE_PLACE_MINES: u8 = 26;
/// `TaskType_TaskConnectionAssistant`.
pub const TASK_TYPE_CONNECTION_ASSISTANT: u8 = 27;
/// `TaskType_TaskRadarAssistant`.
pub const TASK_TYPE_RADAR_ASSISTANT: u8 = 28;
/// `TaskType_TaskFrontierAssistant`.
pub const TASK_TYPE_FRONTIER_ASSISTANT: u8 = 29;
/// `TaskType_TaskPowerAssistant`.
pub const TASK_TYPE_POWER_ASSISTANT: u8 = 30;
/// `TaskType_TaskReload`.
pub const TASK_TYPE_RELOAD: u8 = 33;
/// `TaskType_TaskRemoveMines`.
pub const TASK_TYPE_REMOVE_MINES: u8 = 34;
/// `TaskType_TaskRemoveRubble`.
pub const TASK_TYPE_REMOVE_RUBBLE: u8 = 35;
/// `TaskType_TaskRendezvous`.
pub const TASK_TYPE_RENDEZVOUS: u8 = 36;
/// `TaskType_TaskRepair`.
pub const TASK_TYPE_REPAIR: u8 = 37;
/// `TaskType_TaskRetreat`.
pub const TASK_TYPE_RETREAT: u8 = 38;
/// `TaskType_TaskSearchDestination`.
pub const TASK_TYPE_SEARCH_DESTINATION: u8 = 39;
/// `TaskType_TaskScavenge`.
pub const TASK_TYPE_SCAVENGE: u8 = 40;
/// `TaskType_TaskSupportAttack`.
pub const TASK_TYPE_SUPPORT_ATTACK: u8 = 42;
/// `TaskType_TaskSurvey`.
pub const TASK_TYPE_SURVEY: u8 = 43;
/// `TaskType_TaskTransport`.
pub const TASK_TYPE_TRANSPORT: u8 = 45;
/// `TaskType_TaskUpdateTerrain`.
pub const TASK_TYPE_UPDATE_TERRAIN: u8 = 46;
/// `TaskType_TaskUpgrade`.
pub const TASK_TYPE_UPGRADE: u8 = 47;
/// `TaskType_TaskWaitToAttack`.
pub const TASK_TYPE_WAIT_TO_ATTACK: u8 = 48;

/// All task names in type-value order (`Task_TaskNames`, `task.cpp:43`).
pub const TASK_NAMES: [&str; 49] = [
    "Activate",
    "AssistMove",
    "Attack",
    "AttackReserve",
    "AutoSurvey",
    "Unknown",
    "CheckAssaults",
    "ClearZone",
    "CreateUnit",
    "CreateBuilding",
    "Escort",
    "Explore",
    "DefenseAssistant",
    "DefenseReserve",
    "Dump",
    "FindMines",
    "FindPath",
    "FrontalAttack",
    "GetMaterials",
    "HabitatAssistant",
    "KillUnit",
    "ManageBuildings",
    "MineAssisstant",
    "Move",
    "MoveHome",
    "ObtainUnits",
    "PlaceMines",
    "ConnectionAssistant",
    "RadarAssistant",
    "FrontierAssistant",
    "PowerAssistant",
    "Unknown",
    "Unknown",
    "Reload",
    "RemoveMines",
    "RemoveRubble",
    "Rendezvous",
    "Repair",
    "Retreat",
    "SearchDestination",
    "Scavenge",
    "Unknown",
    "SupportAttack",
    "Survey",
    "Unknown",
    "Transport",
    "UpdateTerrain",
    "Upgrade",
    "WaitToAttack",
];

/// `Task_GetName` (`task.cpp:95`).
pub fn task_get_name(task_type: u8) -> &'static str {
    TASK_NAMES
        .get(task_type as usize)
        .copied()
        .unwrap_or("Unknown")
}

// ---------------------------------------------------------------------------
// Priorities — C++ `enum : uint16_t` (`task.hpp:92`)
// ---------------------------------------------------------------------------

/// The `Task::ComparePriority` comparability window; also the penalty of a task without
/// targets in `GetPriority()`.
pub const TASK_PRIORITY_TOLERANCE: u16 = 0xFF;
/// Priority level mask.
pub const TASK_PRIORITY_MASK: u16 = 0xFF00;
/// "Half-tier" offset (a child build precedes the parent).
pub const TASK_PRIORITY_OFFSET_HALF_TIER: u16 = 0x80;
/// Bridge-link offset.
pub const TASK_PRIORITY_OFFSET_BRIDGE: u16 = 0xC8;
/// Priority bonus of a request when re-censusing pending work.
pub const TASK_PRIORITY_OFFSET_CENSUS_SLACK: u16 = 0xFA;

/// Emergency reactions.
pub const TASK_PRIORITY_EMERGENCY: u16 = 0x0000;
/// Air assault monitoring.
pub const TASK_PRIORITY_CHECK_ASSAULTS: u16 = 0x001E;
/// Mine removal on a site.
pub const TASK_PRIORITY_REMOVE_RUBBLE_LOW: u16 = 0x0100;
/// Rubble clearing on a site.
pub const TASK_PRIORITY_REMOVE_RUBBLE: u16 = 0x0200;
/// Massive frontal assault.
pub const TASK_PRIORITY_FRONTAL_ATTACK: u16 = 0x0400;
/// First ore station of a new base.
pub const TASK_PRIORITY_BUILDING_LOW: u16 = 0x0500;
/// Light factory.
pub const TASK_PRIORITY_BUILDING_LIGHT_PLANT: u16 = 0x0700;
/// Connector.
pub const TASK_PRIORITY_BUILDING_CONNECTOR: u16 = 0x0800;
/// Storage.
pub const TASK_PRIORITY_BUILDING_DUMP: u16 = 0x0A00;
/// Power station/generator.
pub const TASK_PRIORITY_BUILDING_POWER: u16 = 0x0B00;
/// Habitat.
pub const TASK_PRIORITY_BUILDING_HABITAT: u16 = 0x0C00;
/// Radar.
pub const TASK_PRIORITY_BUILDING_RADAR: u16 = 0x0D00;
/// Ore station replacement.
pub const TASK_PRIORITY_BUILDING_MEDIUM: u16 = 0x0E00;
/// Escort.
pub const TASK_PRIORITY_ESCORT: u16 = 0x0F00;
/// Mobile threat attack.
pub const TASK_PRIORITY_ATTACK_MOBILE: u16 = 0x1000;
/// Repair/rearm/upgrade.
pub const TASK_PRIORITY_REPAIR: u16 = 0x1100;
/// Defense reserve follows attackers.
pub const TASK_PRIORITY_FOLLOW_DEFENSE: u16 = 0x1100;
/// Defensive turret.
pub const TASK_PRIORITY_BUILDING_DEFENSE: u16 = 0x1200;
/// First heavy factory and training hall.
pub const TASK_PRIORITY_BUILDING_HEAVY_PLANT: u16 = 0x1300;
/// The "request is urgent enough, land access is irrelevant" threshold.
pub const TASK_PRIORITY_LAND_ACCESS_THRESHOLD: u16 = 0x1300;
/// Repair shop.
pub const TASK_PRIORITY_BUILDING_REPAIR_SHOP: u16 = 0x1400;
/// Research center.
pub const TASK_PRIORITY_BUILDING_UPGRADES: u16 = 0x1500;
/// Greenhouse.
pub const TASK_PRIORITY_BUILDING_GREENHOUSE: u16 = 0x1600;
/// Attack on the leader's priority target.
pub const TASK_PRIORITY_ATTACK_PRIORITY_TARGET: u16 = 0x1700;
/// Factory expansion by strategy.
pub const TASK_PRIORITY_BUILDING_EXPANSION: u16 = 0x1800;
/// Defense reserve.
pub const TASK_PRIORITY_DEFENSE_RESERVE: u16 = 0x1900;
/// Frontier: mining and mine laying.
pub const TASK_PRIORITY_FRONTIER: u16 = 0x1A00;
/// Map exploration.
pub const TASK_PRIORITY_EXPLORE: u16 = 0x1B00;
/// Bridge construction.
pub const TASK_PRIORITY_BRIDGE_BASE: u16 = 0x1C00;
/// Construction management.
pub const TASK_PRIORITY_MANAGE_BUILDINGS: u16 = 0x1D00;
/// Default attack.
pub const TASK_PRIORITY_ATTACK_DEFAULT: u16 = 0x1F00;
/// Sweeping enemy minefields.
pub const TASK_PRIORITY_FIND_MINES: u16 = 0x2000;
/// Attack reserve follows attackers of this priority.
pub const TASK_PRIORITY_FOLLOW_ATTACK: u16 = 0x2000;
/// Resource scavenging.
pub const TASK_PRIORITY_SCAVENGE: u16 = 0x2100;
/// Terrain survey.
pub const TASK_PRIORITY_AUTO_SURVEY: u16 = 0x2200;
/// Default resource delivery.
pub const TASK_PRIORITY_GET_RESOURCE: u16 = 0x2300;
/// Attack support.
pub const TASK_PRIORITY_SUPPORT_ATTACK: u16 = 0x2500;
/// Attack reserve pool.
pub const TASK_PRIORITY_ATTACK_RESERVE_POOL: u16 = 0x2600;
/// Transport assistance.
pub const TASK_PRIORITY_ASSIST_MOVE: u16 = 0x2800;
/// Weakest request: movement.
pub const TASK_PRIORITY_MOVE: u16 = 0x2900;

// ---------------------------------------------------------------------------
// TaskMove result codes — C++ `enum` (`taskmove.hpp:33`)
// ---------------------------------------------------------------------------

/// Success.
pub const TASKMOVE_RESULT_SUCCESS: i8 = 0;
/// Already in range.
pub const TASKMOVE_RESULT_ALREADY_IN_RANGE: i8 = 1;
/// Blocked.
pub const TASKMOVE_RESULT_BLOCKED: i8 = 2;
/// Cancelled.
pub const TASKMOVE_RESULT_CANCELLED: i8 = 3;

// ---------------------------------------------------------------------------
// Task
// ---------------------------------------------------------------------------

/// An AI task — C++ `class Task`.
///
/// The common fields match `task.hpp`: `m_id`, `m_team`, `m_base_priority`,
/// `m_parent`, `m_needs_processing`, `m_scheduled_for_turn_start/end`.
/// The concrete class state is in [`TaskKind`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// `m_id` (`Task::++task_id`).
    pub id: u32,
    /// `m_team`.
    pub team: TeamId,
    /// `m_base_priority`.
    pub base_priority: u16,
    /// `m_parent` — the parent task id.
    pub parent: Option<u32>,
    /// `m_needs_processing`.
    pub needs_processing: bool,
    /// `m_scheduled_for_turn_start`.
    pub scheduled_for_turn_start: bool,
    /// `m_scheduled_for_turn_end`.
    pub scheduled_for_turn_end: bool,
    /// The task class state.
    pub kind: TaskKind,
}

impl Task {
    /// `Task::Task` (`task.cpp:388`).
    pub fn new(id: u32, team: TeamId, parent: Option<u32>, priority: u16, kind: TaskKind) -> Self {
        Self {
            id,
            team,
            base_priority: priority,
            parent,
            needs_processing: true,
            scheduled_for_turn_start: false,
            scheduled_for_turn_end: false,
            kind,
        }
    }

    /// `GetType()` — task type ([`TASK_TYPE_*`] values).
    pub fn get_type(&self) -> u8 {
        self.kind.get_type()
    }

    /// `Task_GetName(this)`.
    pub fn get_name(&self) -> &'static str {
        task_get_name(self.get_type())
    }

    /// `Task::ComparePriority` (`task.cpp:444`).
    ///
    /// Outside the `±TASK_PRIORITY_TOLERANCE` window — saturation `±1` by the static
    /// priority, inside the window — the difference of the dynamic `GetPriority()`.
    pub(crate) fn compare_priority(&self, world: &GameState, task_priority: u16) -> i32 {
        let base = i32::from(self.base_priority);
        let tolerance = i32::from(TASK_PRIORITY_TOLERANCE);
        let argument = i32::from(task_priority);

        if base + tolerance >= argument {
            if base - tolerance <= argument {
                i32::from(self.get_priority(world)) - argument
            } else {
                1
            }
        } else {
            -1
        }
    }

    /// `GetPriority()` — base by default; overridden in subclasses.
    pub(crate) fn get_priority(&self, world: &GameState) -> u16 {
        self.kind.get_priority(world, self)
    }

    /// `GetCautionLevel(unit)` — `Task::GetCautionLevel` by default.
    pub(crate) fn get_caution_level(&self, world: &GameState, unit: &UnitInfo) -> CautionLevel {
        self.kind
            .get_caution_level(world, self, unit)
            .unwrap_or_else(|| default_caution_level(world, unit))
    }

    /// `DeterminePosition()` — `GetBounds().ul`, unless overridden.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub(crate) fn determine_position(&self, world: &GameState) -> Point {
        let bounds = self.kind.get_bounds(world, self.header());
        Point::new(bounds.ulx as i16, bounds.uly as i16)
    }

    /// `Task::IsEndTurnNeeded()` — `true` by default.
    pub fn is_end_turn_needed(&self) -> bool {
        self.kind.is_end_turn_needed_kind()
    }

    /// `Task::IsEndTurnNeeded()` with the manager available — the parent-dependent
    /// cases of `TaskObtainUnits::IsEndTurnNeeded` (`taskobtainunits.cpp:293`):
    /// the initial search, an empty request, a missing parent or a parent that is no
    /// longer needed. After the one-shot search an outstanding request waits for a
    /// unit handover and needs no per-turn re-search.
    pub(crate) fn is_end_turn_needed_with(
        &self,
        manager: &super::task_manager::TaskManager,
    ) -> bool {
        match &self.kind {
            TaskKind::ObtainUnits { init, units, .. } => {
                *init
                    || units.is_empty()
                    || self.parent.is_none()
                    || self
                        .parent
                        .and_then(|parent| manager.task(parent))
                        .map(|task| !task.is_needed(manager))
                        .unwrap_or(true)
            }
            _ => self.is_end_turn_needed(),
        }
    }

    /// `Task::IsThinking()` — `false` by default.
    #[allow(dead_code)] // Oracle trace: reached only from TaskManager::AreTasksThinking.
    pub(crate) fn is_thinking(&self, world: &GameState) -> bool {
        let _ = world;
        self.kind.is_thinking_kind()
    }

    /// `IsNeeded()` — follows the parent by default (`task.cpp:613`).
    pub fn is_needed(&self, manager: &super::task_manager::TaskManager) -> bool {
        // `TaskSupportAttack::IsNeeded` (`tasksupportattack.cpp:169`): alive
        // exactly while it has a parent, independent of the parent's census.
        if matches!(&self.kind, TaskKind::SupportAttack { .. }) {
            return self.parent.is_some();
        }

        match self.parent {
            Some(parent) => manager
                .task(parent)
                .map(|task| task.is_needed(manager))
                .unwrap_or(true),
            None => true,
        }
    }
}

/// Copy of the task's base fields for task-class handlers.
///
/// Needed so that the handler receives both `&mut TaskKind` and the base fields without
/// double-borrowing `Task`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskHeader {
    /// `m_id`.
    pub id: u32,
    /// `m_team`.
    pub team: TeamId,
    /// `m_base_priority`.
    pub base_priority: u16,
    /// `m_parent`.
    pub parent: Option<u32>,
    /// `m_needs_processing`.
    pub needs_processing: bool,
}

impl Task {
    /// Copy of the base fields.
    pub fn header(&self) -> TaskHeader {
        TaskHeader {
            id: self.id,
            team: self.team,
            base_priority: self.base_priority,
            parent: self.parent,
            needs_processing: self.needs_processing,
        }
    }

    /// `WriteStatusLog()` — a short description (for logs and tests).
    pub fn write_status_log(&self) -> String {
        self.kind.write_status_log(self)
    }
}

#[cfg(test)]
#[path = "task_tests.rs"]
mod tests;
