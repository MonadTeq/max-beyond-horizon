//! Order machine: `UnitOrder` (32) × `UnitOrderState` (47).
//!
//! Oracle: `origins/max-cpp-port/src/units_manager.cpp` (`UnitsManager_SetNewOrderInt`,
//! `UnitsManager_SetNewOrder`, `UnitsManager_ProcessOrder`,
//! `UnitsManager_ProcessUnitOrders`, 32 `UnitsManager_ProcessOrder*` functions,
//! `UnitsManager_EndAttack`, `UnitsManager_PinAttackTargets`,
//! `UnitsManager_ScaleUnit`, `UnitsManager_NewOrderWhileScaling`,
//! `UnitsManager_FinishUnitScaling`, `UnitsManager_LoadUnit`), `unitinfo.cpp`
//! (`UnitInfo::RestoreOrders`,
//! `ExecuteMove`, `Move`, `MoveFinished`, `BlockedOnPathRequest`, `StopMove`,
//! `StopMovement`, `Land`, `Take`, `ProcessLanding`, `ProcessLoading`,
//! `ProcessUnloading`, `PositionInTape`, `UpdateAngle`, `StartBuilding`,
//! `CancelBuilding`,
//! `PowerUp`, `PowerDown`, `Reload`, `Repair`, `Transfer`, `Upgrade`,
//! `CheckIfDestroyed`), `groundpath.cpp` (`GroundPath::Execute`,
//! `GroundPath::UpdateUnitAngle`, `CancelMovement`),
//! `airpath.cpp` (`AirPath::Execute`, `Paths_FinishMove`), `paths.cpp`
//! (`Paths_GetAngle`, `Paths_UpdateAngle`,
//! `Paths_CalculateStep`), DESIGN.md §5.2.
//!
//! There is no separate `unitorder.cpp` file in the C++ port: the order machine lives in
//! `units_manager.cpp` (dispatcher and processors) and `unitinfo.cpp` (the
//! `UnitInfo` methods implementing the transitions). The port repeats this split: processors
//! and the dispatcher — here, operations on the unit — [`UnitInfo`] methods,
//! list traversal and inter-unit effects — [`crate::game::GameState`].
//!
//! # Model
//!
//! An order is processed over a **working copy** of the unit ([`OrderContext`]):
//! `UnitInfo` is cloned, the machine changes the copy, and at the end the copy is written back.
//! In C++ all changes go through pointers; the copy is equivalent because
//! `ProcessOrders` visits each list exactly once and does not re-execute
//! the same unit in the same pass. Inter-unit effects (parent,
//! target, live attack, lists) are performed by explicit `GameState` methods, so
//! they are visible to other units immediately — as in C++.
//!
//! # P5/P6 integration
//!
//! Combat (`crate::combat`), passability/occupancy (`crate::access`) and paths
//! (`crate::pathfinding`) are connected to the order machine: `ProcessOrderFire`
//! uses `AimAtTarget`/`PrepareFire`/`ProgressFire`/`Attack`,
//! `InitUnitPath` puts requests into the `PathsManager` queue, `PursueEnemy` and
//! `MoveToAttack` search for a path to the attack position, `IsEngaged`/`CanReceiveUnits`/
//! `SetUnitDestination` come from `access`. P6 AI hooks are connected:
//! `MoveFinished` calls `Ai_EvaluateAttackTargets` and `Ai_CheckMines`,
//! `PerformAutoSurvey` — `Ai_EnableAutoSurvey`, `ScheduleDelayedTasks` —
//! `TaskManager::ScheduleDelayedTasks`. The remaining `TODO(P3)` are economy and
//! complexes; `TODO(P5)` at points that require `UnitsManager_DeployUnit`
//! of concrete types (master builder, activation).
//!
//! # Divergences from C++
//!
//! 1. **Movement** (DESIGN 5.1, divergence 3): C++ moves the unit pixel by pixel
//!    (`UnitInfo::Move`: `velocity`/`moved`/`GFX_MAP_TILE_SIZE`) and in a network
//!    game completes at most one cell per tick. `max_core` is lockstep and walks the
//!    **same pixels**: [`unit_move`] advances the hull by the per-tick movement
//!    budget (`GameState::movement_pixels`, four cells per second at 60 Hz),
//!    recomputes `grid = x >> 6` on the cell border and completes the cell on its
//!    center. `velocity` (the oracle's acceleration) is replaced by the constant
//!    budget pace. Aircraft walk the same budget in sub-steps of `AirPath`.
//! 2. `Paths_CalculateStep` is ported in full (`speed` spend, `move_fraction`,
//!    `shots`, `max_velocity`), so the per-turn movement range matches C++
//!    with the same attributes.
//! 3. `Animate`/`RefreshScreen`/`AddToDrawList` rendering — UI, not ported.
//! 4. The `Effects` setting (construction animation, `UnitInfo::Animate`) is
//!    accounted for in the simulation only where it changes state fields
//!    (`moved` in `ORDER_BUILD`); see [`crate::game::GameState::settings_effects`].

use crate::access;
use crate::combat;
use crate::deploy;
use crate::enums::{unit_flags::*, UnitOrder, UnitOrderState, UnitType};
use crate::game::{GameState, OrderData};
use crate::geo::{PathStep, Point, DIRECTION_OFFSETS};
use crate::pathfinding;
use crate::production;
use crate::unit::{AirPath, GroundPath, UnitId, UnitInfo, UnitListKind, UnitPath};
use crate::unit_values::{ATTRIB_AMMO, ATTRIB_MOVE_AND_FIRE, ATTRIB_ROUNDS, ATTRIB_SPEED};
mod build;
mod clearing;
mod context;
mod movement;
mod movement_units;
mod orders;
mod orders_build;
mod orders_cargo;
mod orders_effects;
mod orders_misc;
mod orders_move;
mod paths;
mod tape;
mod terrain;
mod unit_state;

pub(crate) use self::build::active_build_site;
pub use self::build::cancel_building;
pub use self::build::clear_build_list_and_path;
pub(crate) use self::build::power_down;
pub use self::build::power_up;
pub(crate) use self::build::start_building;
pub(crate) use self::clearing::deploy_clearing_site;
pub use self::context::OrderContext;
pub(crate) use self::movement::execute_move;
pub(crate) use self::movement_units::builder_path_execute;
pub(crate) use self::movement_units::load_unit;
pub(crate) use self::movement_units::missile_path_execute;
pub(crate) use self::movement_units::unit_move;
pub use self::orders::blocked_on_path_request;
pub use self::orders::clear_movement_wait;
pub use self::orders::finish_unit_scaling;
pub(crate) use self::orders::finish_unit_scaling_in;
pub use self::orders::move_finished;
pub use self::orders::new_order_while_scaling;
pub use self::orders::register_movement_wait;
pub use self::orders::restore_orders;
pub use self::orders::scale_unit;
pub use self::orders::set_new_order_int;
pub use self::orders::stop_move;
pub use self::orders::stop_movement;
pub(crate) use self::orders_build::activation_exit_cell;
pub(crate) use self::orders_build::building_ready;
pub(crate) use self::orders_build::issue_builder_exit;
pub(crate) use self::orders_build::issue_factory_exit;
pub(crate) use self::orders_build::process_order_activate;
pub(crate) use self::orders_build::process_order_build;
pub(crate) use self::orders_build::stored_passenger;
pub(crate) use self::orders_build::transport_drop_possible;
pub(crate) use self::orders_cargo::process_order_clear;
pub(crate) use self::orders_cargo::process_order_land;
pub(crate) use self::orders_cargo::process_order_load;
pub(crate) use self::orders_cargo::process_order_sentry;
pub(crate) use self::orders_cargo::process_order_take_off;
pub(crate) use self::orders_cargo::process_order_unload;
pub(crate) use self::orders_effects::process_order_explode;
pub(crate) use self::orders_effects::process_order_new_allocate;
pub(crate) use self::orders_effects::process_order_power_off;
pub(crate) use self::orders_effects::process_order_power_on;
pub use self::orders_effects::EXPLOSION_FRAME_STEPS;
pub(crate) use self::orders_misc::process_order;
pub(crate) use self::orders_move::process_order_await;
pub(crate) use self::orders_move::process_order_fire;
pub(crate) use self::orders_move::process_order_move;
pub(crate) use self::orders_move::process_order_transform;
pub(crate) use self::orders_move::remove_from_list;
pub use self::paths::ground_path_update_unit_angle;
pub(crate) use self::paths::path_markers;
pub use self::paths::paths_calculate_step;
pub use self::paths::paths_get_angle;
pub use self::paths::paths_take_step;
pub use self::paths::paths_update_angle;
pub use self::paths::PathMarker;
pub use self::paths::PATH_MARKER_POINTS;
pub(crate) use self::tape::get_target_unit_angle;
pub(crate) use self::tape::position_in_tape;
pub use self::terrain::is_bridge_elevated;
pub(crate) use self::terrain::set_sprite_frame_for_terrain;
pub(crate) use self::terrain::terrain_image_base;
pub use self::unit_state::air_shadow_offset;
pub use self::unit_state::check_if_destroyed;
pub use self::unit_state::land;
pub use self::unit_state::take;
pub use self::unit_state::update_grid_position;

/// `UnitInfo::MOVEMENT_WAIT_LIMIT` (`unitinfo.hpp:400`).
pub const MOVEMENT_WAIT_LIMIT: u16 = 512;

/// `GFX_MAP_TILE_SIZE` — the cell side in pixels (`unitinfo.cpp`).
pub const GFX_MAP_TILE_SIZE: i32 = 64;

// ---------------------------------------------------------------------------
// Bridges in AI (P6)
// ---------------------------------------------------------------------------

/// `UnitInfo::Animate` / `RefreshScreen` — UI animation and dirty regions (not needed by P4).
fn animate(_unit: &UnitInfo) {}

/// `UnitInfo::RefreshScreen` — UI.
fn refresh_screen(_unit: &UnitInfo) {}

/// `Ai_SetTasksPendingFlag(name)` (`ai.cpp:140`).
///
/// C++ sets the "the computer team has work" flag on every tick
/// in which a unit actually does something (`UnitsManager_ProcessOrder*` and
/// `UnitInfo::ExecuteMove`/`PositionInTape`); `Ai_ClearTasksPendingFlags`
/// resets it at the start of `UnitsManager_ProcessOrders`. It is this flag, not
/// "are there unfinished tasks", that decides whether the AI can end the turn
/// (`AiPlayer::CheckEndTurn`): a unit that ran out of speed does not set the flag,
/// and the turn closes.
fn ai_task_flag(state: &mut GameState, _name: &str) {
    crate::ai::ai_set_tasks_pending_flag(state);
}

/// `UnitInfo::ScheduleDelayedTasks` — P6: remind the unit's top task
/// about movement completion (C++ `Task_RemindMoveFinished`).
pub(crate) fn schedule_delayed_tasks(state: &mut GameState, id: UnitId, priority: bool) {
    state.with_task_manager(|task_manager, world| {
        task_manager.schedule_delayed_tasks(world, id, priority);
    });
}

// Moving a mobile builder away from an unfinished site is **impossible** without an explicit
// cancellation — this is an excluded path from C++.
//
// In C++ a movement order to the builder during construction is not issued via the map
// (`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5927-5931`: for
// `BUILD_IN_PROGRESS` the cursor is `CURSOR_UNIT_NO_GO`), and cancellation goes only through
// the popup `stop` (`UnitsManager_Popup_OnClick_BuildStop` →
// `GameManager_SelectBuildSite` → `ORDER_BUILD`/`BUILD_CANCEL` →
// `UnitInfo::CancelBuilding`). The former port behavior "auto-cancel on move-away"
// contradicted the oracle and was removed: a new order (packet 08/38, AI, group)
// does not cancel construction — the order just changes `orders`, and the site/queue
// remain until an explicit `stop`.
//
// A completed site (`ORDER_STATE_UNIT_READY`) is the exception: there the exit by order
// is allowed and handled by `ORDER_ACTIVATE` (see
// [`crate::production::builder_awaiting_exit`]), because the building is already
// completed.

impl<'a> OrderContext<'a> {}

#[cfg(test)]
#[path = "unit_order_tests.rs"]
mod tests;
