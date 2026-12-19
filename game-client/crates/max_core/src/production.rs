//! Production and construction — factory and builder queues (P2).
//!
//! # Oracle
//!
//! * `buildmenu.cpp` — menu composition and the "which builder builds what" table
//!   (`Builder_GetBuildableUnits` → `GameRulesHandler` → `max_get_buildable_units`
//!   from `default.game_rules.lua`, [`BUILDABLE`]);
//! * `unitinfo.cpp` — `BuildOrder`, `StartBuilding`, `SpawnNewUnit`,
//!   `CancelBuilding`, `GetTurnsToBuild`;
//! * `game_manager.cpp` — `GameManager_ManageEconomy` (`UpdateProduction`,
//!   per-turn charging) and `GameManager_ProgressBuildState`
//!   (`GameManager_SpawnNewUnits` — spawn at the end of the "production turn");
//! * `cargo.cpp` — `Cargo_GetRawConsumptionRate` (the consumption rate),
//!   `Cargo_ApplyUnitConsumption` (raw + fuel + power + life + gold);
//! * `production_manager.cpp` — `ProductionManager_OptimizeProduction`
//!   (power/workers; the port — [`crate::power`]).
//!
//! # Model
//!
//! 1. Every builder/factory has a queue [`crate::unit::UnitInfo::build_list`],
//!    `build_time` (how many "build turns" remain) and `build_rate`
//!    (1/2/4 — acceleration, `buildmenu.cpp:729`).
//! 2. The `Build` order ([`ProductionManager::commit`]) fixes the first queue
//!    element: `build_time = turns`, `build_rate = rate`, `target_grid = site`
//!    (for a mobile builder the site is searched by [`find_build_site`], as
//!    `UnitsManager_IssueBuildOrder`).
//! 3. Every turn [`ProductionManager::progress`] (called from
//!    [`crate::game::GameState::finish_turn`]) **first** charges the turn
//!    cost, **then** advances/spawns — the C++ order
//!    (`ManageEconomy` → `ProgressBuildState`).
//! 4. `build_time <= build_rate` → [`ProductionManager::spawn_new_unit`]:
//!    the factory spawns the unit into an adjacent cell and gets
//!    `ORDER_STATE_UNIT_READY` (like `UnitInfo::SpawnNewUnit`), while a mobile
//!    builder completes the building on the site: the building is placed on the tape cell
//!    in `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` (not drawn), the builder —
//!    `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` and **stays on the site**
//!    ([`builder_awaiting_exit`]). The exit is initiated by the player clicking a cell
//!    (`ORDER_ACTIVATE`/`IN_TRANSITION`, `game_manager.cpp:6879`) or by the AI with the
//!    `TaskActivate` task ([`crate::unit_order::issue_builder_exit`]); unfolding
//!    (`ScaleUnit(EXPAND)`, tape removal, the slab stays) is done by
//!    the [`crate::game::GameState::process_orders`] `BuildingReady` branch only after
//!    the builder leaves the site (`UnitsManager_BuildingReady`).
//!
//! # Economy
//!
//! C++ spends **materials** on production (`Cargo_GetRawConsumptionRate`,
//! `cargo.cpp:140`), not team gold:
//!
//! * a mobile ground builder — from **its own storage** (`UnitInfo::
//!   UpdateProduction`, `unitinfo.cpp:2904-2915`): `storage -= rate`; the port
//!   does the same in [`crate::game::GameState::update_production`], but **without**
//!   driving storage negative**: if `storage < rate`, there is no charge, and the unit
//!   gets `build_paused` and the construction turn does not advance
//!   ([`ProductionEventKind::PausedNoResources`]). In this case C++ goes into
//!   debt and still completes the build — the port does not (a QA requirement);
//! * a stationary factory — from **its complex's materials**
//!   (`UnitInfo::StartBuilding`, `unitinfo.cpp:2757`:
//!   `complex->material -= Cargo_GetRawConsumptionRate`; `Cargo_GetNetProduction`,
//!   `cargo.cpp:88-95` subtracts the same rate from the balance every turn), and
//!   `ProductionManager::ValidateIndustry` (`production_manager.cpp:673-707`)
//!   interrupts the construction when the complex lacks materials. A complex is
//!   a connected group of buildings/connectors ([`crate::complex`]), and its stock and
//!   capacity are the **sum** of connected storages (`Complex::GetCargoInfo`,
//!   `complex.cpp:136-147`): `ADUMP`/`FDUMP`/`GOLDSM`/mine in one group
//!   form a common pool. The rate is charged from member storages in
//!   `UnitsManager_StationaryUnits` order — like `Complex::Transfer`
//!   (`complex.cpp:178-203`). A shortage pauses the order
//!   ([`ProductionEventKind::PausedNoMaterials`]), the order is not lost;
//! * **power and workers** — also from the complex pool (`Cargo_ApplyUnitConsumption`,
//!   `cargo.cpp:132-138`): every factory under construction spends `power`, `life` —
//!   `TRAINHAL`/`GREENHSE`/`RESEARCH`. Before the start and on every turn
//!   [`crate::power::optimize_complex`] turns producers on
//!   (`POWGEN`/`POWERSTN`), turns consumers off on a deficit and pauses
//!   the construction (`PausedNoPower`/`PausedNoWorkers`); the order **does not
//!   start** if the first turn cannot be paid ([`BuildError::NotEnoughPower`],
//!   [`BuildError::NotEnoughWorkers`]). The message about this —
//!   [`crate::power::IndustryOutcome::message`]
//!   (`production_manager.cpp:308-330/792-804`);
//! * **team gold is not spent on production** — in C++ it is needed only by
//!   `CargoMenu` (purchases during mobilization) and upgrades. The port's old behavior
//!   ("the factory pays with gold") caused "factories produce nothing":
//!   after mobilization credits are usually zero, while mines yield materials.
//!
//! Total construction at `rate = 1` — `cargo_raw_consumption_rate(builder, 1) * turns`,
//! exactly `UnitInfo::GetNormalRateBuildCost` / `CargoMenu::BuyUnit`.
//!
//! `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`) requires the whole
//! construction cost on hand at 1× — [`BuildError::NotEnoughMaterials`].
//!
//! # What is simplified (honestly)
//!
//! * power/workers are ported in [`crate::power`] to the extent of the observable
//!   balance: the exact `OptimizePowerProduction` arithmetic with `count` is replaced
//!   by an equivalent deterministic choice "stations → generators" (see
//!   the `power` header), and `OptimizeCargoProduction` (redistribution of mining
//!   for fuel) is not ported;
//! * **consumers** disabled on a deficit (`RESEARCH`/`GREENHSE`/`COMMTWR`/
//!   `MININGST`) are not turned back on by C++ itself — only by the player/AI; the port follows
//!   this rule (`production_manager.cpp:729-790`);
//! * the factory spawns the unit directly into a free adjacent cell instead of storing it
//!   inside nor "driving out" via `AWAIT_TAPE_POSITIONING`;
//! * `quick_build` (a training-mission setting) is not modeled;
//! * a mobile builder places the building on `target_grid` without the move
//!   animation/`StartBuilding` teleport; the construction site (tape, cones, slab)
//!   appears immediately on order (`PrepareConstructionSite` when
//!   packet 08/P4 is applied, `events::apply_command`), not after 4 frames
//!   `TAPE_POSITIONING`;
//! * the slab/building "growing" animation (`scaler_adjust`/`AwaitScaling`) runs
//!   in the simulation, but the render frame does not scale it yet.

use serde::{Deserialize, Serialize};

use crate::access;
use crate::classification::UnitTypeClassify;
use crate::deploy::{LARGE_SLAB_IMAGE_COUNT, SMALL_SLAB_IMAGE_COUNT};
use crate::enums::unit_flags;
use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::Point;
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo, UnitListKind};
use crate::unit_values::ATTRIB_TURNS;
use crate::victory::cargo_raw_consumption_rate;
mod build_rules;
mod complex_cargo;
mod construction_orphan;
mod construction_site;
mod manager_production;
mod manager_queue;
mod site_geometry;

pub use self::build_rules::buildable_units;
pub use self::build_rules::builder_type;
pub use self::build_rules::can_build;
pub use self::build_rules::construction_acceleration_rate;
pub use self::build_rules::cost_per_turn;
pub use self::build_rules::is_builder;
pub use self::build_rules::is_construction_running;
pub use self::build_rules::is_factory;
pub use self::build_rules::is_mobile_builder;
pub use self::build_rules::max_possible_build_rate;
pub(crate) use self::build_rules::order_build_time;
pub(crate) use self::build_rules::pause_event_kind;
pub use self::build_rules::total_cost;
pub(crate) use self::build_rules::turns_and_consumption;
pub(crate) use self::build_rules::turns_to_build;
pub use self::build_rules::with_critical_threat;
pub use self::build_rules::BuildError;
pub use self::build_rules::BuildReport;
pub use self::build_rules::ProductionEvent;
pub use self::build_rules::ProductionEventKind;
pub use self::build_rules::ACCELERATION_PROFIT_2X;
pub use self::build_rules::ACCELERATION_PROFIT_4X;
pub use self::build_rules::ACCELERATION_STOCK_2X;
pub use self::build_rules::ACCELERATION_STOCK_4X;
pub use self::build_rules::BUILDABLE;
pub use self::build_rules::CHARGE_LIST_ORDER;
pub use self::build_rules::COUNTERMEASURE_THREAT_RATE;
pub use self::build_rules::FACTORIES;
pub use self::build_rules::MOBILE_BUILDERS;
pub use self::build_rules::PROGRESS_LIST_ORDER;
pub use self::build_rules::SITE_SEARCH_RADIUS;
pub(crate) use self::complex_cargo::complex_raw_profit;
pub(crate) use self::construction_orphan::clear_orphaned_construction_sites;
pub(crate) use self::construction_site::builder_awaiting_exit;
pub(crate) use self::construction_site::builder_exit_cell;
pub(crate) use self::construction_site::clear_abandoned_sites;
pub(crate) use self::construction_site::complex_raw_materials;
pub(crate) use self::construction_site::construction_site_decals_at;
pub use self::construction_site::construction_slab_type;
pub(crate) use self::construction_site::construction_tape_for_builder;
pub(crate) use self::construction_site::construction_utility;
pub(crate) use self::construction_site::construction_utility_for_builder;
pub(crate) use self::construction_site::construction_utility_for_builder_clearing;
pub use self::construction_site::construction_utility_types;
pub(crate) use self::construction_site::deploy_construction_site;
pub(crate) use self::construction_site::factory_exit_cell;
pub(crate) use self::construction_site::is_awaiting_builder_exit;
pub(crate) use self::construction_site::set_site_unit_orders;
pub(crate) use self::construction_site::spend_complex_raw_materials;
pub use self::construction_site::unit_bounds_contains;
pub use self::construction_site::ConstructionSite;
pub(crate) use self::manager_production::build_next;
pub(crate) use self::manager_production::progress_build_state;
pub(crate) use self::site_geometry::construction_utilities_at;
pub use self::site_geometry::engineer_site_covers;
pub(crate) use self::site_geometry::find_build_site;
pub use self::site_geometry::footprint;
pub(crate) use self::site_geometry::footprints_overlap;
pub(crate) use self::site_geometry::initial_build_site;
pub(crate) use self::site_geometry::is_site_accessible_ignoring;
pub(crate) use self::site_geometry::remove_connectors_on_footprint;
pub use self::site_geometry::site_anchor_for_cursor;
pub use self::site_geometry::site_covers;
pub use self::site_geometry::site_covers_builder;
pub(crate) use self::site_geometry::site_footprint_has_only_mobile_units;
pub(crate) use self::site_geometry::site_is_free_except;
pub(crate) use self::site_geometry::site_surface_allowed;

// ---------------------------------------------------------------------------
// ProductionManager
// ---------------------------------------------------------------------------

/// Team production manager — a port of the `ProductionManager`/`BuildMenu` part
/// `production_manager.cpp` + `unitinfo.cpp` (`BuildOrder`/`SpawnNewUnit`).
///
/// Holds `&mut GameState`: all changes (queue, `build_time`, unit
/// spawning) apply to the state immediately, so the network/local loop sees
/// the same result.
pub struct ProductionManager<'a> {
    state: &'a mut GameState,
    team: TeamId,
}

#[cfg(test)]
#[path = "production_tests.rs"]
mod tests;
