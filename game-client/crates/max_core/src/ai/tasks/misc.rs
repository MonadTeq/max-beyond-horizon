//! Economy, repair and clearing: `TaskGetResource`/`TaskGetMaterials`,
//! `TaskRepair`/`TaskReload`/`TaskUpgrade`, `TaskRemoveRubble`/
//! `TaskRemoveMines`, `TaskPlaceMines`, `TaskScavenge`, `TaskClearZone`,
//! `TaskCheckAssaults`.
//!
//! Oracle: `taskgetresource.cpp/.hpp`, `taskgetmaterials.cpp/.hpp`,
//! `taskrepair.cpp/.hpp`, `taskreload.cpp/.hpp`, `taskupgrade.cpp/.hpp`,
//! `taskremoverubble.cpp/.hpp`, `taskremovemines.cpp/.hpp`,
//! `taskplacemines.cpp/.hpp`, `taskscavenge.cpp/.hpp`,
//! `taskclearzone.cpp/.hpp`, `taskcheckassaults.cpp/.hpp`.
//!
//! # P6 simplifications (P3 economy and P5 zone marking)
//!
//! * cargo transfer (`TaskGetMaterials::DoTransfer`) is performed by the
//!   `ORDER_TRANSFER` order — the transfer itself is implemented by complex
//!   economy (P3), so here only the route and the order;
//! * repair/reload/upgrade issue `ORDER_REPAIR`/`ORDER_RELOAD`/
//!   `ORDER_UPGRADE` to the repair shop (P3 production);
//! * `TaskClearZone` walks the claimed sites and issues `ORDER_CLEAR` to
//!   the bulldozer; full `Zone` marking (P5/P7) is not ported;
//! * `TaskCheckAssaults` monitors assault groups by `ORDER_MOVE_TO_ATTACK`
//!   orders (full air assault checks — P7).

use crate::classification::UnitTypeClassify;
use crate::enums::{CautionLevel, UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::unit::{UnitId, UnitListKind};

use super::super::task::{
    task_is_repair_due, TaskHeader, TASK_PRIORITY_AUTO_SURVEY, TASK_PRIORITY_CHECK_ASSAULTS,
    TASK_PRIORITY_EMERGENCY, TASK_PRIORITY_GET_RESOURCE, TASK_PRIORITY_REMOVE_RUBBLE,
    TASK_PRIORITY_REMOVE_RUBBLE_LOW, TASK_PRIORITY_REPAIR, TASK_PRIORITY_SCAVENGE,
};
use super::{TaskCtx, TaskKind};
mod clearance;
mod common;
mod dispatch;
mod supply;

pub(crate) use self::clearance::clear_zone_end_turn;
pub(crate) use self::clearance::place_mines_end_turn;
pub(crate) use self::clearance::place_mines_is_unit_usable;
pub(crate) use self::clearance::remove_rubble_end_turn;
pub(crate) use self::clearance::scavenge_end_turn;
pub(crate) use self::clearance::scavenge_is_unit_usable;
pub(crate) use self::common::distance_squared;
pub(crate) use self::common::find_closest_unit_of_type;
pub(crate) use self::common::find_source_building;
pub(crate) use self::common::find_truck;
pub(crate) use self::common::repair_shop_type;
pub use self::dispatch::add_unit;
pub use self::dispatch::begin_turn;
pub use self::dispatch::check_reactions;
pub use self::dispatch::child_complete;
pub use self::dispatch::end_turn;
pub use self::dispatch::event_cargo_transfer;
pub use self::dispatch::event_enemy_unit_spotted;
pub use self::dispatch::event_unit_destroyed;
pub use self::dispatch::event_unit_loaded;
pub use self::dispatch::event_unit_unloaded;
pub use self::dispatch::exchange_operator;
pub use self::dispatch::execute;
pub use self::dispatch::init;
pub use self::dispatch::move_finished;
pub use self::dispatch::remove_self;
pub use self::dispatch::remove_unit;
pub use self::dispatch::MISC_PRIORITIES;
pub(crate) use self::supply::get_resource_end_turn;
pub(crate) use self::supply::repair_end_turn;

// ---------------------------------------------------------------------------
// TaskClearZone
// ---------------------------------------------------------------------------

/// `CLEARZONE_STATE_*` (`taskclearzone.hpp`).
pub mod clear_zone_state {
    /// `CLEARZONE_STATE_WAITING`.
    pub const WAITING: u8 = 0;
    /// `CLEARZONE_STATE_EXAMINING_ZONES`.
    pub const EXAMINING_ZONES: u8 = 1;
    /// `CLEARZONE_STATE_SEARCHING_MAP`.
    pub const SEARCHING_MAP: u8 = 2;
    /// `CLEARZONE_STATE_WAITING_FOR_PATH`.
    pub const WAITING_FOR_PATH: u8 = 3;
    /// `CLEARZONE_STATE_MOVING_UNIT`.
    pub const MOVING_UNIT: u8 = 4;
}
