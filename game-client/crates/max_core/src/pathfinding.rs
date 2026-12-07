//! Pathfinding: ground/air/builder paths, the request queue, PathFill.
//!
//! Oracle: `origins/max-cpp-port/src/` — `paths.cpp` (`Paths_RequestPath`,
//! `Paths_GetAirPath`, `Paths_GetAngle`, `Paths_UpdateAngle`,
//! `Paths_CalculateStep`, `Paths_IsOccupied`, `Paths_IsAccessible` semantics),
//! `groundpath.cpp` (`GroundPath::Execute`, `AppendLinearSteps`,
//! `GetPosition`, `GetMovementCost`), `airpath.cpp` (`AirPath`), `builderpath.cpp`,
//! `searcher.cpp`/`paths_manager.cpp` (`Searcher` — search over the cost map),
//! `pathrequest.cpp` (`PathRequest::Finish`, `AssignGroundPath`),
//! `accessmap.cpp` (`AccessMap::Init` — the cost map),
//! `pathfill.cpp` (`PathFill`), `maxfloodfill.cpp`, DESIGN.md §1.4 item 2
//! (**synchronous, without threads**) and risk 2 (results are applied in
//! request submission order).
//!
//! # Synchronous model
//!
//! C++ puts `PathRequest`s into `PathsManager` and processes them in worker
//! threads. `max_core` does not use threads: [`request_path`] puts a request into
//! the [`crate::game::GameState::path_requests`] queue, [`poll_results`] computes and
//! applies **all** requests in queue order (`PushFront` for humans,
//! `PushBack` for computers — as in `Paths_RequestPath`). The application order
//! therefore matches submission order rather than worker completion
//! order (DESIGN risk 2).
//!
//! # Search
//!
//! C++ `Searcher` is a bidirectional A* over `AccessMap` initialized with
//! a straight route. Here a deterministic A* search over the same
//! cost map is ported: directions are iterated strictly `0..8`
//! (`DIRECTION_OFFSETS`), the queue is by `(cost, insertion sequence number)`,
//! so equally valid paths always resolve identically. A diagonal costs
//! `cost * 3 / 2`, as in `Searcher::ForwardSearch`. Air paths are a straight
//! segment (`Paths_GetAirPath`) without obstacle avoidance.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::access;
use crate::enums::unit_flags::HOVERING;
use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::geo::{PathStep, Point, DIRECTION_OFFSETS, MAP_HEIGHT, MAP_TILES, MAP_WIDTH};
use crate::unit::{AirPath, GroundPath, UnitId, UnitInfo, UnitListKind, UnitPath};
use crate::unit_order;
use crate::unit_values::ATTRIB_RANGE;
mod air;
mod costs;
mod fill;
mod request;
mod search;

pub use self::air::air_path_movement_cost;
pub use self::air::air_path_position;
pub use self::air::get_missile_path;
pub use self::air::isqrt;
pub use self::air::missile_path;
pub(crate) use self::air::paths_get_air_path;
pub use self::air::scaled_distance4;
pub(crate) use self::costs::block_building;
pub(crate) use self::costs::block_cell;
pub(crate) use self::costs::build_access_costs;
#[cfg(test)]
pub(crate) use self::costs::ground_path_position;
pub(crate) use self::costs::tile_index;
pub(crate) use self::costs::ReachableMap;
pub(crate) use self::fill::builder_path_step;
pub use self::fill::is_processed;
pub use self::fill::path_fill;
pub(crate) use self::request::dispatch_jobs;
pub(crate) use self::request::poll_results;
pub(crate) use self::request::request_path;
pub use self::request::PathRequest;
pub use self::request::CAUTION_LEVEL_NONE;
pub(crate) use self::request::SHRT_MAX;
pub use self::search::append_linear_steps;
pub(crate) use self::search::find_ground_path;
pub(crate) use self::search::find_ground_path_inner;
pub use self::search::ground_path_is_end_step;
#[cfg(test)]
pub(crate) use self::search::ground_path_movement_cost;

/// `Paths_CalculateStep` (see [`crate::unit_order::paths_calculate_step`]) —
/// re-exported for path-calling modules.
pub use crate::unit_order::paths_calculate_step;

#[cfg(test)]
#[path = "pathfinding_tests.rs"]
mod tests;
