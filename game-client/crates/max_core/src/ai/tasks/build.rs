//! Construction management: `TaskManageBuildings` and helpers
//! (`TaskPowerAssistant`, `TaskHabitatAssistant`, `TaskRadarAssistant`,
//! `TaskConnectionAssistant`, `TaskDefenseAssistant`,
//! `TaskFrontierAssistant`, `TaskMineAssistant`, `TaskUpdateTerrain`).
//!
//! Oracle: `taskmanagebuildings.cpp/.hpp`, `taskpowerassistant.cpp`,
//! `taskhabitatassistant.cpp`, `taskradarassistant.cpp`,
//! `taskconnectionassistant.cpp`, `taskdefenseassistant.cpp`,
//! `taskfrontierassistant.cpp`, `taskmineassistant.cpp`, `taskupdateterrain.cpp`,
//! `cargo.cpp`.
//!
//! # What the AI builds
//!
//! `TaskManageBuildings` is the "base manager": it keeps the buildings of a base
//! (`units`), its child `TaskCreateBuilding`s (`tasks`) and decides what to build
//! next.
//!
//! Ported decision logic:
//!
//! * `GetUnitCount` (units + planned tasks at or below a priority),
//!   `CreateBuildings` (a demand counted against the census), `CreateBuilding`
//!   (buildability, mission time, builder census, one plan per type, site
//!   search, child `TaskCreateBuilding`);
//! * `PlanNextBuildJob`: light plant → heavy plant → air plant / habitat /
//!   greenhouse / research, then strategy-driven factory expansion
//!   (`DEFENSIVE`/`SCOUT_HORDE` → light plants, `TANK_HORDE`/`COMBINED_ARMS` →
//!   heavy plants, `AIR` → air plants, `SEA` → shipyards, `ESPIONAGE` →
//!   training halls), then repair shops (`DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`),
//!   their capacity upkeep and the heavy-plant → shipyard step;
//! * `UpdateMiningNeeds`: the raw/fuel/gold demand computed from the cargo of
//!   builders and the consumption of buildings/plans (`cargo.cpp` rates), the
//!   mining-station capacity of own and planned mines, the communications tower
//!   call, and the `MININGST` decision of `CheckNeeds`;
//! * `EndTurn`: storage upkeep — `ADUMP`/`FDUMP`/`GOLDSM` when a mine fills the
//!   storage (needs `Survey_GetTotalResourcesInArea` for planned mines);
//! * `CheckPower`/`CheckWorkers` (driven by the power/habitat assistants) and
//!   the radar assistant's "is there still time" guard;
//! * unit production on factories: in C++ the factory branch lives in
//!   `TaskAttackReserve::AddUnit` (`taskattackreserve.cpp:136-164`); the reserve
//!   life cycle is phase A.4, so until then the same decision (filtered weight
//!   table by factory type → `RollUnitType` → `TaskObtainUnits`) is performed by
//!   the manager each turn (`plan_unit_production`).
//!
//! NOT ported (they require the `AccessMap` marking, P5/P7): the terrain
//! conversion of `ClearPlannedBuildings` (water/coast/air markers),
//! roads/bridges (`BuildBridge`, `BuildRoad`) and the defense-site search
//! (`FindDefenseSite`); ordinary sites come from
//! [`super::create::find_build_site`]. The construction-map marking and the
//! exit/access reservation (`MarkMiningAreas`, `MarkBuildingAreas`,
//! `ClearPathways`, `LimitBlockSize`/`ClearBlocks`) are ported in
//! `ai::tasks::create::site_marking`, and the `IsSafeSite` evaluation in
//! `ai::tasks::create::create_building_site`. The radar need and site marking
//! (`EvaluateNeedForRadar`/`FindSiteForRadar`) is ported on a local grid in
//! [`radar`]. The **connector** half of that marking is ported in [`connection`]
//! (`TaskConnectionAssistant` → `TaskManageBuildings::ReconnectBuildings`): a
//! detached building of the base is pulled into the complex by `CNCT_4W` orders,
//! one cell per turn.

use crate::enums::{UnitOrder, UnitType, UNIT_END};
use crate::geo::Point;
use crate::team::{Cargo, TeamId};
use crate::unit::{UnitId, UnitListKind};
use crate::unit_values::{ATTRIB_STORAGE, ATTRIB_TURNS};
use crate::victory::{
    cargo_fuel_consumption_rate, cargo_gold_consumption_rate, cargo_life_consumption_rate,
    cargo_power_consumption_rate, cargo_raw_consumption_rate, cargo_type_of, CargoType,
};

use super::super::build_orders::is_buildable;
use super::super::task::{
    task_estimate_turns_till_mission_end, TaskHeader, TASK_PRIORITY_BUILDING_CONNECTOR,
    TASK_PRIORITY_BUILDING_DEFENSE, TASK_PRIORITY_BUILDING_DUMP, TASK_PRIORITY_BUILDING_EXPANSION,
    TASK_PRIORITY_BUILDING_GREENHOUSE, TASK_PRIORITY_BUILDING_HABITAT,
    TASK_PRIORITY_BUILDING_HEAVY_PLANT, TASK_PRIORITY_BUILDING_LIGHT_PLANT,
    TASK_PRIORITY_BUILDING_LOW, TASK_PRIORITY_BUILDING_MEDIUM, TASK_PRIORITY_BUILDING_POWER,
    TASK_PRIORITY_BUILDING_RADAR, TASK_PRIORITY_BUILDING_REPAIR_SHOP,
    TASK_PRIORITY_BUILDING_UPGRADES, TASK_PRIORITY_MANAGE_BUILDINGS,
    TASK_PRIORITY_OFFSET_CENSUS_SLACK,
};
use super::{TaskCtx, TaskKind};
mod assistants;
mod census;
mod connection;
mod defense;
mod demand;
mod lifecycle;
mod plan;
mod radar;

pub(crate) use self::assistants::defense_assistant_begin_turn;
pub(crate) use self::assistants::frontier_assistant_begin_turn;
pub(crate) use self::assistants::habitat_assistant_begin_turn;
pub(crate) use self::assistants::mine_assistant_begin_turn;
pub(crate) use self::assistants::power_assistant_begin_turn;
pub(crate) use self::assistants::radar_assistant_begin_turn;
pub(crate) use self::assistants::update_terrain_begin_turn;
pub(crate) use self::census::create_buildings;
pub(crate) use self::census::get_unit_count;
pub(crate) use self::census::manage_create_building;
pub(crate) use self::census::manager_site;
pub(crate) use self::census::manager_tasks;
pub(crate) use self::census::manager_units;
pub(crate) use self::census::read_manager_kind;
pub(crate) use self::census::write_manager_kind;
pub(crate) use self::connection::connection_assistant_begin_turn;
pub(crate) use self::defense::find_defense_site;
pub(crate) use self::defense::is_defense_structure;
pub(crate) use self::demand::check_needs;
pub(crate) use self::demand::estimate_build_time;
pub(crate) use self::demand::plan_unit_production;
pub(crate) use self::lifecycle::manage_buildings_add_unit;
pub(crate) use self::lifecycle::manage_buildings_begin_turn;
pub(crate) use self::lifecycle::manage_buildings_end_turn;
pub(crate) use self::lifecycle::manage_buildings_is_unit_usable;
pub(crate) use self::plan::plan_next_build_job;
pub(crate) use self::radar::find_site_for_radar;
pub(crate) use self::radar::find_site_for_task;

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// `Init` for build classes.
pub fn init(kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    matches!(
        kind,
        TaskKind::ManageBuildings { .. }
            | TaskKind::PowerAssistant { .. }
            | TaskKind::HabitatAssistant { .. }
            | TaskKind::RadarAssistant { .. }
            | TaskKind::ConnectionAssistant { .. }
            | TaskKind::DefenseAssistant { .. }
            | TaskKind::FrontierAssistant { .. }
            | TaskKind::MineAssistant { .. }
            | TaskKind::UpdateTerrain { .. }
    )
}

/// `BeginTurn` for build classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::ManageBuildings { .. } => {
            manage_buildings_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::PowerAssistant { .. } => {
            power_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::HabitatAssistant { .. } => {
            habitat_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::RadarAssistant { .. } => {
            radar_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::ConnectionAssistant { .. } => {
            connection_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::DefenseAssistant { .. } => {
            defense_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::FrontierAssistant { .. } => {
            frontier_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::MineAssistant { .. } => {
            mine_assistant_begin_turn(kind, ctx, header);
            true
        }
        TaskKind::UpdateTerrain { .. } => {
            update_terrain_begin_turn(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `EndTurn` for build classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::ManageBuildings { .. } => {
            manage_buildings_end_turn(kind, ctx, header);
            true
        }
        TaskKind::PowerAssistant { .. }
        | TaskKind::HabitatAssistant { .. }
        | TaskKind::RadarAssistant { .. }
        | TaskKind::ConnectionAssistant { .. }
        | TaskKind::DefenseAssistant { .. }
        | TaskKind::FrontierAssistant { .. }
        | TaskKind::MineAssistant { .. }
        | TaskKind::UpdateTerrain { .. } => true,
        _ => false,
    }
}

/// `Execute(unit)` — assistants do not execute orders.
pub fn execute(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `AddUnit(unit)` for build classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    if let TaskKind::ManageBuildings { .. } = kind {
        manage_buildings_add_unit(kind, ctx, header, unit)
    }
}

/// `RemoveUnit(unit)` for build classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::ManageBuildings { units, .. } => {
            units.retain(|id| *id != unit);
        }
        _ => {
            let _ = (ctx, header);
        }
    }
}

/// `RemoveSelf()` for build classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::ManageBuildings { tasks, .. } => {
            for task in tasks.clone() {
                ctx.tm.task_remove_self(ctx.world, task);
            }
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::PowerAssistant { .. }
        | TaskKind::HabitatAssistant { .. }
        | TaskKind::RadarAssistant { .. }
        | TaskKind::ConnectionAssistant { .. }
        | TaskKind::DefenseAssistant { .. }
        | TaskKind::FrontierAssistant { .. }
        | TaskKind::MineAssistant { .. }
        | TaskKind::UpdateTerrain { .. } => {
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` — the manager removes a completed task.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    match kind {
        TaskKind::ManageBuildings { tasks, .. } => {
            tasks.retain(|task| *task != child);
            true
        }
        TaskKind::PowerAssistant { .. }
        | TaskKind::HabitatAssistant { .. }
        | TaskKind::RadarAssistant { .. }
        | TaskKind::ConnectionAssistant { .. }
        | TaskKind::DefenseAssistant { .. }
        | TaskKind::FrontierAssistant { .. }
        | TaskKind::MineAssistant { .. }
        | TaskKind::UpdateTerrain { .. } => {
            let _ = (ctx, header, child);
            true
        }
        _ => false,
    }
}

/// Notification about a child `TaskMove` completion.
pub fn move_finished(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
    _result: i8,
) -> bool {
    false
}

/// `CheckReactions` — the construction manager does not react.
pub fn check_reactions(_kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    false
}

/// `ExchangeOperator` — not overridden.
pub fn exchange_operator(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitDestroyed(unit)` — the manager forgets the building.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::ManageBuildings { units, .. } => {
            units.retain(|id| *id != unit);
            true
        }
        _ => {
            let _ = (ctx, header, unit);
            false
        }
    }
}

/// `EventEnemyUnitSpotted` — not overridden.
pub fn event_enemy_unit_spotted(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventCargoTransfer` — not overridden.
pub fn event_cargo_transfer(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit: UnitId,
) -> bool {
    false
}

/// `EventUnitLoaded` — not overridden.
pub fn event_unit_loaded(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    false
}

/// `EventUnitUnloaded` — not overridden.
pub fn event_unit_unloaded(
    _kind: &mut TaskKind,
    _ctx: &mut TaskCtx<'_>,
    _header: TaskHeader,
    _unit1: UnitId,
    _unit2: UnitId,
) -> bool {
    false
}

/// Requests a factory for the delivery planner (logistics):
/// `TaskManageBuildings::CreateBuilding` (`taskmanagebuildings.cpp:2360`).
///
/// The planner runs inside a task handler, where the task manager is temporarily
/// outside `world`; the manager's census and site search therefore go through
/// the manager task taken from `TaskCtx` rather than `AiPlayer::find_manager`.
/// Returns the planned `TaskCreateBuilding` id, or `None` when no manager exists
/// or the census/site refused the order.
pub(crate) fn request_delivery_factory(
    ctx: &mut TaskCtx<'_>,
    team: TeamId,
    unit_type: UnitType,
    priority: u16,
) -> Option<u32> {
    let manager = ctx
        .tm
        .tasks()
        .iter()
        .filter(|task| task.team == team && matches!(task.kind, TaskKind::ManageBuildings { .. }))
        .map(|task| task.id)
        .min()?;

    let (mut kind, header) = read_manager_kind(ctx, manager)?;
    let child = manage_create_building(&mut kind, ctx, header, unit_type, priority);
    write_manager_kind(ctx, manager, kind);

    child
}

/// Assistant priorities (exported for `task.hpp` conformance tests).
pub const ASSISTANT_PRIORITIES: [(u16, &str); 12] = [
    (TASK_PRIORITY_BUILDING_LOW, "MiningStation(first)"),
    (TASK_PRIORITY_BUILDING_LIGHT_PLANT, "LightPlant"),
    (TASK_PRIORITY_BUILDING_HEAVY_PLANT, "HeavyPlant"),
    (TASK_PRIORITY_BUILDING_CONNECTOR, "Connector"),
    (TASK_PRIORITY_BUILDING_DUMP, "Dump"),
    (TASK_PRIORITY_BUILDING_POWER, "Power"),
    (TASK_PRIORITY_BUILDING_HABITAT, "Habitat"),
    (TASK_PRIORITY_BUILDING_RADAR, "Radar"),
    (TASK_PRIORITY_BUILDING_MEDIUM, "MiningStation(replacement)"),
    (TASK_PRIORITY_BUILDING_DEFENSE, "Defense"),
    (TASK_PRIORITY_BUILDING_REPAIR_SHOP, "RepairShop"),
    (TASK_PRIORITY_BUILDING_UPGRADES, "Research"),
];

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "build/economy_rule_tests.rs"]
mod economy_rule_tests;

#[cfg(test)]
#[path = "build_overlap_tests.rs"]
mod build_overlap_tests;

#[cfg(test)]
#[path = "build_orphan_tests.rs"]
mod build_orphan_tests;
