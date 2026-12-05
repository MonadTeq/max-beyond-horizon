//! Map search: `TaskAbstractSearch`, `TaskSurvey`, `TaskExplore`,
//! `TaskAutoSurvey`, `TaskFindMines`.
//!
//! Oracle: `taskabstractsearch.cpp/.hpp`, `tasksearchdestination.cpp/.hpp`,
//! `tasksurvey.cpp/.hpp`, `taskexplore.cpp/.hpp`, `taskautosurvey.cpp/.hpp`,
//! `taskfindmines.cpp/.hpp`.
//!
//! # Model
//!
//! C++ `TaskAbstractSearch` holds the point of interest, a unit list and the
//! number of "requesters". Its `EndTurn` reminds every ready unit about the
//! finished move, sends damaged units to `TaskRepair` and — when the unit list is
//! empty and no request is pending — creates a `TaskObtainUnits` child. The owner
//! unit's `Execute` then calls `FindDestination`, which hands the unit over to
//! `TaskSearchDestination`: a spiral around the unit that stops at the nearest
//! cell the subclass does not consider `IsVisited`, then extends the site away
//! from the task point by the search radius and issues `TaskMove`.
//!
//! Here the same search runs synchronously inside the owner's `Execute`
//! (`find_search_destination`): the nearest ring around the unit is scanned first,
//! cells are filtered by [`SearchClass::is_visited`], accessibility
//! (`Access_IsAccessible` with `AccessModifier_EnemySameClassBlocks`) and the
//! damage-potential map, and the found cell is extended in the direction away from
//! the task point. The ring scan replaces the C++ spiral cursors (the candidate
//! set and the nearest-radius order are identical), see the deviation note in
//! `docs/analysis/ai-port-status.md`.
//!
//! Subclasses:
//!
//! * `TaskSurvey` — resource survey (`IsVisited` — the team's cargo map bit);
//! * `TaskExplore` — map reconnaissance (`IsVisited` — surface type and
//!   `AiPlayer::info_map` `INFO_MAP_EXPLORED`, exactly `taskexplore.cpp:108`);
//!   its constructor flags request `SCOUT`/`AWAC`/`FASTBOAT`/`SUBMARNE`/`COMMANDO`;
//! * `TaskFindMines` — sweeping spotted minefields (`AiPlayer::mine_map`);
//! * `TaskAutoSurvey` — survey around the center in expanding circles.

use crate::access::{surface_type, SURFACE_TYPE_LAND, SURFACE_TYPE_WATER};
use crate::enums::{CautionLevel, Opponent, UnitType};
use crate::geo::{Point, DIRECTION_OFFSETS, MAP_HEIGHT, MAP_WIDTH};
use crate::team::TeamId;
use crate::unit::{UnitId, UnitInfo};
use crate::unit_values::{ATTRIB_HITS, ATTRIB_SCAN};

use super::super::task::{
    task_retreat_from_danger, TaskHeader, TASK_PRIORITY_AUTO_SURVEY, TASK_PRIORITY_EXPLORE,
    TASK_PRIORITY_FIND_MINES, TASK_PRIORITY_REPAIR, TASK_TYPE_OBTAIN_UNITS,
};
use super::{TaskCtx, TaskKind};
mod abstract_search;
mod auto_survey;
mod dispatch;
mod search_destination;

pub(crate) use self::abstract_search::abstract_search_end_turn;
pub(crate) use self::abstract_search::explore_init_obtain_requests;
pub(crate) use self::abstract_search::explore_is_unit_usable;
pub(crate) use self::abstract_search::find_mines_request_sweepers;
pub(crate) use self::abstract_search::search_add_unit;
pub(crate) use self::abstract_search::search_execute;
pub(crate) use self::auto_survey::auto_survey_execute;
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
pub use self::dispatch::SEARCH_PRIORITIES;
pub(crate) use self::search_destination::damage_map;
pub(crate) use self::search_destination::find_search_destination;
pub(crate) use self::search_destination::is_inside_map;
pub(crate) use self::search_destination::is_ready_for_task;
pub(crate) use self::search_destination::is_safe;
pub(crate) use self::search_destination::search_class;
pub(crate) use self::search_destination::search_point;
pub(crate) use self::search_destination::search_radius;
pub(crate) use self::search_destination::search_units;
pub(crate) use self::search_destination::search_units_mut;
