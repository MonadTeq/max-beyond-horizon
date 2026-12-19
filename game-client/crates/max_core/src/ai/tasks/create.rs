//! Unit and building creation: `TaskCreate*`, `TaskObtainUnits`, `TaskActivate`.
//!
//! Oracle: `taskcreate.cpp/.hpp`, `taskcreateunit.cpp/.hpp`,
//! `taskcreatebuilding.cpp/.hpp`, `taskobtainunits.cpp/.hpp`,
//! `taskactivate.cpp/.hpp`, `builder.cpp` (`Builder_GetBuilderType`).
//!
//! # What is ported verbatim
//!
//! * `TaskCreateUnit`: states `CREATE_UNIT_STATE_*`, `Init`/`BeginTurn`/
//!   `EndTurn`/`Execute`/`AddUnit`/`RemoveUnit`, `WaitForMaterials`,
//!   `IsUnitStillNeeded`, `IsActivelyBuilding`, `HasCommittedToSite`.
//! * `TaskObtainUnits`: `CountInstancesOfUnitType`, `FindUnit`,
//!   `IsValidCandidate`, `AddUnit`, `Init`/`BeginTurn`/`EndTurn`,
//!   `RequestUnits` (simplified, see below), `IsEndTurnNeeded`.
//! * `TaskCreateBuilding`: constructor, `Init`, `AddUnit`, `Execute`,
//!   `BeginTurn`, `EndTurn`, `RequestBuilder`, `BeginBuilding`,
//!   `FindBuildSite`, `CheckMaterials`, `Activate`, `Finish`, `Abort`,
//!   `IsActivelyBuilding`, `HasCommittedToSite`, `IsEndTurnNeeded`.
//!
//! # Intentional simplifications (P6)
//!
//! 1. `Builder_GetBuildableUnits`/`BuildMenu_*` — production data
//!    (the P3 `resourcetable`), so `TaskObtainUnits::RequestUnits`
//!    orders one `TaskCreateUnit` per missing unit rather than
//!    "2×(factories)+1 − already ordered";
//! 2. `CheckMaterials` is a port of the oracle (`taskcreatebuilding.cpp:1033`):
//!    the raw reserve branch plus the builder's own cargo against
//!    `turns_to_build * Cargo_GetRawConsumptionRate(builder, 1)`; when the cargo is
//!    short, a `TaskGetMaterials` child sends the builder to the base storage
//!    (`:1070-1078`). The port keeps one fetch task per construction instead of
//!    appending a new one on every failed check;
//! 3. sites for roads/bridges/water platforms (`BuildRoad`,
//!    `BuildBoardwalks`, `BuildBridges`, `RequestWaterPlatform`) are not
//!    ported — they rely on `AccessMap` and `Zone` clearing (P5/P7);
//!    the corresponding states remain "blocking", as in C++ on
//!    a request refusal.

use crate::classification::UnitTypeClassify;
use crate::enums::{CautionLevel, UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::team::TeamId;
use crate::unit::{UnitId, UnitListKind};
use crate::victory::cargo_raw_consumption_rate;

use super::super::task::{
    task_estimate_turns_till_mission_end, task_retreat_from_danger, TaskHeader, TASK_PRIORITY_MOVE,
    TASK_PRIORITY_OFFSET_CENSUS_SLACK, TASK_TYPE_CREATE_UNIT, TASK_TYPE_OBTAIN_UNITS,
};
use super::super::task_manager::TaskManager;
use super::{create_building_state, create_unit_state, GetResourceState, TaskCtx, TaskKind};
mod activate;
mod create_building_plan;
mod create_building_site;
mod create_building_work;
mod create_unit;
mod obtain_units;
mod production;
pub(crate) mod site_marking;
pub(crate) mod site_units;

pub(crate) use self::activate::activate_run;
pub(crate) use self::create_building_plan::active_build_footprints;
pub(crate) use self::create_building_plan::create_building_add_unit;
pub(crate) use self::create_building_plan::create_building_end_turn;
pub(crate) use self::create_building_plan::create_building_execute;
pub(crate) use self::create_building_plan::planned_build_footprints;
pub(crate) use self::create_building_site::find_build_site_for_task;
pub(crate) use self::create_building_site::is_safe_site;
pub(crate) use self::create_building_site::is_valid_building_site;
pub(crate) use self::create_building_work::create_building_abort;
pub(crate) use self::create_building_work::create_building_activate;
pub(crate) use self::create_building_work::create_building_begin;
pub(crate) use self::create_building_work::create_building_finish;
pub(crate) use self::create_building_work::create_building_request_materials;
pub(crate) use self::create_unit::create_unit_add_unit;
pub(crate) use self::create_unit::create_unit_end_turn;
pub(crate) use self::create_unit::create_unit_remove_unit;
pub(crate) use self::obtain_units::count_instances;
pub use self::obtain_units::obtain_units;
pub(crate) use self::obtain_units::obtain_units_add_type;
pub(crate) use self::obtain_units::obtain_units_end_turn;
pub(crate) use self::obtain_units::obtain_units_is_unit_usable;
pub use self::production::builder_type_for;
pub use self::production::cargo_type_of;
pub(crate) use self::production::check_materials;
pub(crate) use self::production::check_unit_materials;
pub(crate) use self::production::construction_demand;
pub(crate) use self::production::create_building_build_rate;
pub(crate) use self::production::create_unit_build_rate;
pub(crate) use self::production::need_to_reserve_raw_materials;
pub use self::production::raw_consumption_rate;
pub(crate) use self::production::turns_to_build;
pub use self::production::CargoType;

// ---------------------------------------------------------------------------
// Lifecycle dispatch
// ---------------------------------------------------------------------------

/// `Init` for create classes.
pub fn init(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::CreateUnit { builder, .. } => {
            if let Some(builder_id) = *builder {
                ctx.attach(header.id, builder_id);
            }
            // `TaskCreateUnit::Init`: `RemindTurnStart(true)`.
            ctx.remind_turn_start(header.id, true);
            true
        }
        TaskKind::CreateBuilding { .. } => {
            let builder = match kind {
                TaskKind::CreateBuilding { builder, .. } => *builder,
                _ => None,
            };

            if let Some(builder_id) = builder {
                ctx.attach(header.id, builder_id);

                let ready = ctx
                    .world
                    .unit(builder_id)
                    .map(|unit| unit.state == UnitOrderState::UnitReady)
                    .unwrap_or(false);

                if ready {
                    create_building_activate(kind, ctx, header);
                }
            } else {
                // `TaskCreateBuilding::Init`: without a builder — `RemindTurnStart(true)`.
                ctx.remind_turn_start(header.id, true);
            }

            true
        }
        TaskKind::ObtainUnits { .. } => {
            // `TaskObtainUnits::Init`: `RemindTurnEnd(true)` once.
            if let TaskKind::ObtainUnits {
                reinit,
                init: init_flag,
                ..
            } = kind
            {
                if *reinit {
                    ctx.remind_turn_end(header.id, true);
                    *init_flag = true;
                    *reinit = false;
                }
            }
            true
        }
        TaskKind::Activate {
            unit_to_activate,
            unit_parent,
            ..
        } => {
            if let Some(parent) = *unit_parent {
                ctx.attach(header.id, parent);
            }
            if unit_to_activate.is_some() && unit_parent.is_some() {
                ctx.remind_turn_start(header.id, true);
            } else {
                ctx.remove_self(header.id);
            }
            true
        }
        _ => false,
    }
}

/// `BeginTurn` for create classes.
pub fn begin_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::CreateUnit { .. } => {
            create_unit_end_turn(kind, ctx, header);
            true
        }
        TaskKind::CreateBuilding { op_state, .. } => {
            if *op_state == create_building_state::SITE_BLOCKED {
                *op_state = create_building_state::EVALUATING_SITE;
            }

            let parent_needed = header
                .parent
                .map(|parent| {
                    ctx.tm
                        .task(parent)
                        .map(|task| task.is_needed(ctx.tm))
                        .unwrap_or(true)
                })
                .unwrap_or(true);

            if *op_state < create_building_state::BUILDING && !parent_needed {
                create_building_abort(kind, ctx, header);
            } else {
                create_building_end_turn(kind, ctx, header);
            }

            true
        }
        TaskKind::ObtainUnits { .. } => {
            if let TaskKind::ObtainUnits { reinit, .. } = kind {
                *reinit = true;
            }
            obtain_units_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Activate { .. } => {
            activate_run(kind, ctx, header);
            true
        }
        TaskKind::Escort { .. }
        | TaskKind::DefenseAssistant { .. }
        | TaskKind::PowerAssistant { .. } => false,
        _ => false,
    }
}

/// `EndTurn` for create classes.
pub fn end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::CreateUnit { .. } => {
            create_unit_end_turn(kind, ctx, header);
            true
        }
        TaskKind::CreateBuilding { .. } => {
            create_building_end_turn(kind, ctx, header);
            true
        }
        TaskKind::ObtainUnits { .. } => {
            obtain_units_end_turn(kind, ctx, header);
            true
        }
        TaskKind::Activate { .. } => {
            activate_run(kind, ctx, header);
            true
        }
        _ => false,
    }
}

/// `Execute(unit)` for create classes.
pub fn execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::CreateUnit { .. } => {
            let is_target_unit = ctx
                .world
                .unit(unit)
                .map(|info| {
                    matches!(kind, TaskKind::CreateUnit { unit_type, .. } if info.unit_type == *unit_type)
                })
                .unwrap_or(false);

            if is_target_unit {
                create_unit_add_unit(kind, ctx, header, unit);
            }

            let is_builder = matches!(kind, TaskKind::CreateUnit { builder: Some(builder), .. } if *builder == unit);

            if is_builder {
                begin_turn(kind, ctx, header);
            }

            false
        }
        TaskKind::CreateBuilding { builder, .. } => {
            let is_builder = *builder == Some(unit);
            if is_builder {
                create_building_execute(kind, ctx, header, unit)
            } else {
                false
            }
        }
        TaskKind::Activate {
            unit_to_activate, ..
        } => {
            if *unit_to_activate == Some(unit) {
                activate_run(kind, ctx, header);
            }
            false
        }
        _ => false,
    }
}

/// `AddUnit(unit)` for create classes.
pub fn add_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    match kind {
        TaskKind::CreateUnit { .. } => create_unit_add_unit(kind, ctx, header, unit),
        TaskKind::CreateBuilding { .. } => create_building_add_unit(kind, ctx, header, unit),
        TaskKind::ObtainUnits { units, .. } => {
            let Some(unit_info) = ctx.unit(unit) else {
                return;
            };

            if count_instances(units, unit_info.unit_type) > 0 {
                // `TaskCreateBuilding::AddUnit` (`taskcreatebuilding.cpp:588-602`):
                // a parent whose `builder` slot is already set ignores a second
                // builder ("Already have builder."). Do not drain the request for an
                // ignored handover — keep the requirement so the unit can be offered
                // to the next request.
                if let Some(parent) = header.parent {
                    if ctx.tm.task(parent).is_some_and(|task| {
                        matches!(
                            &task.kind,
                            TaskKind::CreateBuilding {
                                builder: Some(_),
                                ..
                            }
                        )
                    }) {
                        return;
                    }
                }

                if let Some(index) = units
                    .iter()
                    .position(|candidate| *candidate == unit_info.unit_type)
                {
                    units.remove(index);
                }

                if let Some(parent) = header.parent {
                    ctx.tm.task_add_unit(ctx.world, parent, unit);
                }

                if units.is_empty() {
                    if let Some(parent) = header.parent {
                        ctx.tm.task_child_complete(ctx.world, parent, header.id);
                    }

                    ctx.set_parent(header.id, None);
                    ctx.remove_self(header.id);
                }
            }
        }
        TaskKind::Activate {
            unit_to_activate,
            unit_parent,
            ..
        } if (*unit_to_activate == Some(unit) || *unit_parent == Some(unit)) => {
            activate_run(kind, ctx, header);
        }
        _ => {}
    }
}

/// `RemoveUnit(unit)` for create classes.
pub fn remove_unit(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader, unit: UnitId) {
    let _ = header;
    match kind {
        TaskKind::CreateUnit { .. } => create_unit_remove_unit(kind, ctx, unit),
        TaskKind::CreateBuilding { builder, .. } if *builder == Some(unit) => {
            *builder = None;
        }
        TaskKind::ObtainUnits { .. } => {}
        TaskKind::Activate {
            unit_to_activate,
            unit_parent,
            ..
        } if (*unit_to_activate == Some(unit) || *unit_parent == Some(unit)) => {
            ctx.remove_self(header.id);
        }
        _ => {}
    }
}

/// `RemoveSelf()` for create classes.
pub fn remove_self(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    match kind {
        TaskKind::CreateUnit { builder, .. } => {
            if let Some(builder_id) = *builder {
                ctx.clear_unit_tasks(builder_id, false);
            }
            *builder = None;
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::CreateBuilding { .. } => {
            // `TaskCreateBuilding::RemoveSelf` → `Abort()`.
            create_building_abort(kind, ctx, header);
            true
        }
        TaskKind::ObtainUnits { units, .. } => {
            units.clear();
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        TaskKind::Activate { .. } => {
            ctx.set_parent(header.id, None);
            ctx.remove_self(header.id);
            true
        }
        _ => false,
    }
}

/// `ChildComplete(task)` for create classes.
pub fn child_complete(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    child: u32,
) -> bool {
    match kind {
        TaskKind::CreateBuilding { tasks, .. } => {
            tasks.retain(|task| *task != child);
            true
        }
        TaskKind::CreateUnit { .. } => {
            let _ = (ctx, header, child);
            true
        }
        TaskKind::Activate { .. } => {
            let _ = (ctx, header, child);
            true
        }
        _ => false,
    }
}

/// Notification about `TaskMove` completion.
pub fn move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
    result: i8,
) -> bool {
    match kind {
        TaskKind::CreateBuilding { builder, .. } => {
            if *builder == Some(unit) {
                create_building_execute(kind, ctx, header, unit);
            }
            let _ = result;
            true
        }
        TaskKind::CreateUnit { builder, .. } => {
            if *builder == Some(unit) {
                begin_turn(kind, ctx, header);
            }
            true
        }
        _ => false,
    }
}

/// `ExchangeOperator` for create classes.
pub fn exchange_operator(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let TaskKind::CreateBuilding {
        builder,
        op_state,
        site,
        ..
    } = kind
    else {
        return false;
    };

    let Some(builder_id) = *builder else {
        return false;
    };

    let Some(builder_info) = ctx.unit(builder_id) else {
        return false;
    };
    let Some(candidate) = ctx.unit(unit) else {
        return false;
    };

    if builder_info.unit_type != candidate.unit_type || *op_state >= create_building_state::BUILDING
    {
        return false;
    }

    let builder_distance = crate::access::squared_distance(builder_info.grid, *site);
    let candidate_distance = crate::access::squared_distance(candidate.grid, *site);

    if builder_distance <= candidate_distance {
        return false;
    }

    ctx.clear_unit_tasks(builder_id, false);

    if builder.is_none() {
        create_building_add_unit(kind, ctx, header, unit);
    }

    true
}

/// `EventUnitDestroyed` for create classes.
pub fn event_unit_destroyed(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    match kind {
        TaskKind::CreateBuilding { builder, .. } => {
            if *builder == Some(unit) {
                *builder = None;
            }
            let _ = (ctx, header);
            true
        }
        TaskKind::CreateUnit { builder, .. } => {
            if *builder == Some(unit) {
                *builder = None;
            }
            true
        }
        TaskKind::ObtainUnits { .. } | TaskKind::Activate { .. } => {
            if unit == UnitId::NO_ID {
                ctx.remove_self(header.id);
            }
            true
        }
        _ => false,
    }
}

/// `TaskObtainUnits::IsNeeded`.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn is_needed(world: &crate::game::GameState, header: TaskHeader) -> bool {
    let Some(parent) = header.parent else {
        return false;
    };

    world
        .ai
        .task_manager
        .task(parent)
        .map(|task| task.is_needed(&world.ai.task_manager))
        .unwrap_or(false)
}

/// `TaskCreateUnit::GetUnitType` (`TaskCreate::GetUnitType`) — for the census.
pub fn create_kind_type(kind: &TaskKind) -> Option<UnitType> {
    match kind {
        TaskKind::CreateUnit { unit_type, .. } | TaskKind::CreateBuilding { unit_type, .. } => {
            Some(*unit_type)
        }
        _ => None,
    }
}

/// Other handlers that create classes do not override.
pub fn check_reactions(_kind: &mut TaskKind, _ctx: &mut TaskCtx<'_>, _header: TaskHeader) -> bool {
    false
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

/// An unused marker so that `TASK_TYPE_CREATE_UNIT`/`TASK_TYPE_OBTAIN_UNITS`
/// remain visible in this module (task type correspondence).
pub const CREATE_MODULE_TASK_TYPES: [u8; 2] = [TASK_TYPE_CREATE_UNIT, TASK_TYPE_OBTAIN_UNITS];
