//! AI: `AiPlayer`, `TaskManager`, tasks, threat maps — a port of `ai.cpp`.
//!
//! # Composition
//!
//! | Module | C++ oracle |
//! |---|---|
//! | [`attack`] | `aiattack.cpp` — attack decisions |
//! | [`build_orders`] | `aiplayer.cpp` — `GetWeightTable`, `GetExtendedWeightTable`, `Choose*BuildOrders` |
//! | [`reminders`] | `reminders.cpp` — deferred task calls |
//! | [`research`] | `aiplayer.cpp` — `DetermineResearchProjects`, `ChooseUpgrade`, `UpgradeUnitType` |
//! | [`strategy`] | `aiplayer.cpp` — `AiPlayer`, strategy, threat maps |
//! | [`supplies`] | `aiplayer.cpp` — `RollTeamMissionSupplies` (pre-deployment purchases) |
//! | [`task`] | `task.cpp` — task base, priorities, `Task_*` |
//! | [`task_manager`] | `task_manager.cpp` — queues, `FindTaskForUnit` |
//! | [`tasks`] | 49 `task*.cpp` classes |
//! | [`threat`] | `heatmap.cpp`, `threatmap.cpp`, `zonewalker.cpp` |
//! | [`weight`] | `weighttable.cpp` |
//!
//! This module is `ai.cpp` itself: [`ai_init`], [`ai_setup_strategy`],
//! [`ai_begin_turn`], [`ai_check_reactions`], [`ai_check_end_turn`],
//! [`ai_check_mines`], [`ai_evaluate_attack_targets`], [`ai_remove_unit`],
//! [`ai_unit_spotted`], [`ai_is_dangerous_location`],
//! [`task_manager_need_to_reserve_raw_materials`] and the [`AiState`] state.
//!
//! # Where the AI state lives
//!
//! `GameState.ai: AiState` is the analog of the C++ globals (`AiPlayer_Teams`,
//! `TaskManager`, `Ai_AiReactionState`, team heat maps,
//! `ResourceManager_GetSettings()`). Thus the state enters the game digest and
//! does not require changing `TeamInfo` (P3) or introducing global mutation
//! (DESIGN §1.4 item 5).
//!
//! # The `with_task_manager` idiom
//!
//! Task handlers receive `&mut TaskManager` and
//! `&mut GameState` at the same time. Since the manager lives **inside** `GameState`, it is
//! temporarily taken out:
//!
//! ```text
//! // Crate-internal idiom: `GameState` is `pub(crate)`, so this example is not a doctest.
//! let mut world = GameState::new();
//! world.with_task_manager(|tm, world| {
//!     let _ = tm.task_count();
//!     // `world` is the rest of the state; only read-only methods are public.
//!     let _ = world.unit_count();
//! });
//! ```
//!
//! Inside the closure `world.ai.task_manager` is empty — all accesses to the manager
//! must go through the `tm` parameter (the same rule applies in task
//! handlers, see [`tasks::TaskCtx`]).
//!
//! # Module layout
//!
//! The `ai.cpp` body itself lives in three private child modules split by concern
//! (behaviour-neutral, HR-2.2): `setup` (init, file load, strategy setup and
//! starting positions), `turn` (the `GameState` bridge, turn scheduling and
//! reactions) and `units` (spotting, mines, danger estimates, reaction state).
//! Their items are re-exported here, so the `crate::ai::*` paths are unchanged.

pub mod attack;
pub mod build_orders;
pub mod reminders;
pub mod research;
pub mod strategy;
pub mod supplies;
pub mod task;
pub mod task_manager;
pub mod tasks;
pub mod threat;
pub mod weight;
pub mod weight_tables;

pub use build_orders::BuildOrder;
pub use reminders::Reminder;
pub use research::INVALID_UPGRADE_COST;
pub use strategy::{parse_team_strategy, AiPlayer, SpottedUnit, TEAM_STRATEGY_NAMES};
pub use task::{
    Task, TaskHeader, TASK_PRIORITY_ATTACK_DEFAULT, TASK_PRIORITY_EMERGENCY, TASK_PRIORITY_MOVE,
    TASK_TYPE_ATTACK, TASK_TYPE_CREATE_BUILDING, TASK_TYPE_CREATE_UNIT, TASK_TYPE_MOVE,
    TASK_TYPE_OBTAIN_UNITS, TASK_TYPE_TRANSPORT,
};
pub use task_manager::TaskManager;
pub use tasks::{TaskCtx, TaskKind};
pub use threat::{HeatMap, ThreatMap, ZoneWalker};
pub use weight::WeightTable;

use crate::enums::unit_flags::{SELECTABLE, STATIONARY};
use crate::enums::{AiStrategy, CautionLevel, Opponent, PlayMode, UnitOrder, UnitType};
use crate::game::{GameState, PLAYER_TEAM_COUNT};
use crate::geo::Point;
use crate::team::{TeamId, TeamKind};
use crate::unit::{UnitId, UnitInfo, UnitListKind};

// The `ai.cpp` body is split by concern into private child modules (HR-2.2).
mod setup;
mod turn;
mod units;

pub(crate) use self::setup::ai_clear_tasks_pending_flags;
pub(crate) use self::setup::ai_file_load;
pub(crate) use self::setup::ai_init;
#[cfg(test)]
pub(crate) use self::setup::ai_select_starting_position;
pub(crate) use self::setup::ai_set_tasks_pending_flag;
pub(crate) use self::setup::ai_setup_strategy;
#[cfg(test)]
pub(crate) use self::setup::is_safe_starting_position;
#[cfg(test)]
pub(crate) use self::setup::is_valid_starting_position;
pub use self::setup::AI_SAFE_ENEMY_DISTANCE;
pub(crate) use self::turn::ai_add_unit_to_tracker_list;
#[cfg(test)]
pub(crate) use self::turn::ai_begin_turn;
pub(crate) use self::turn::ai_check_end_turn;
pub(crate) use self::units::ai_are_there_active_combat_effects;
pub(crate) use self::units::ai_are_there_moving_units;
pub(crate) use self::units::ai_check_mines;
pub(crate) use self::units::ai_check_reactions;
pub(crate) use self::units::ai_determine_caution_level;
pub(crate) use self::units::ai_is_dangerous_location;
pub(crate) use self::units::ai_remove_unit;
pub(crate) use self::units::ai_unit_spotted;
pub(crate) use self::units::radar_ping_reports;
pub(crate) use self::units::task_manager_need_to_reserve_raw_materials;

/// `AiReactionStateType` (`ai.hpp:27`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum AiReactionState {
    /// Ready to process reactions.
    #[default]
    Idle = 0,
    /// Waiting for movements/processing to finish.
    Processing = 1,
    /// Particles/attacks in progress.
    AnimationsActive = 2,
}

/// AI settings — `ResourceManager_GetSettings()` in the scope the AI reads.
///
/// Default values come from `settings.cpp`: `max_percent` = 90,
/// `opponent` = 1 (`OPPONENT_TYPE_APPRENTICE`), `proximity_range` = 14,
/// `menu_team_strategy_setting[*]` = `random`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiSettings {
    /// `opponent` (`OpponentType`).
    pub opponent: u8,
    /// `max_percent` (stealth action threshold).
    pub max_percent: i32,
    /// `proximity_range` — map-cell radius of the continent proximity checks
    /// (`Continent::IsCloseProximity`/`IsDangerousProximity`).
    pub proximity_range: i32,
    /// `menu_team_strategy_setting[team]` (`settings.cpp` keys
    /// `red_team_strategy` … `alien_team_strategy`) — a forced AI strategy per
    /// team slot. `None` when the setting is empty, `random` or unknown: in all
    /// three cases C++ leaves the choice to the score-weighted roll.
    pub team_strategy: [Option<AiStrategy>; PLAYER_TEAM_COUNT],
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            opponent: Opponent::Apprentice as u8,
            max_percent: 90,
            proximity_range: 14,
            team_strategy: [None; PLAYER_TEAM_COUNT],
        }
    }
}

/// Game AI state (analog of the C++ globals).
#[derive(Debug, Clone)]
pub struct AiState {
    /// `AiPlayer_Teams[PLAYER_TEAM_MAX - 1]`.
    pub players: [AiPlayer; PLAYER_TEAM_COUNT],
    /// `TaskManager` (`task_manager.cpp:43`).
    pub task_manager: TaskManager,
    /// `Ai_AiReactionState` (`ai.cpp:43`).
    pub reaction_state: AiReactionState,
    /// `UnitsManager_TeamInfo[team].heat_map` (`heatmap.cpp`).
    pub heat_maps: [HeatMap; PLAYER_TEAM_COUNT],
    /// Game settings read by the AI.
    pub settings: AiSettings,
    /// `GameManager_AllVisible` (debug/tests: all units are visible).
    pub all_visible: bool,
}

impl Default for AiState {
    fn default() -> Self {
        Self::new()
    }
}

impl AiState {
    /// Empty state: one player per team, empty maps.
    pub fn new() -> Self {
        Self {
            players: std::array::from_fn(|team| AiPlayer::new(TeamId(team as u8))),
            task_manager: TaskManager::new(),
            reaction_state: AiReactionState::Idle,
            heat_maps: std::array::from_fn(|team| HeatMap::new(TeamId(team as u8))),
            settings: AiSettings::default(),
            all_visible: false,
        }
    }

    /// Canonical AI state digest (for determinism tests).
    pub fn digest_into(&self, out: &mut Vec<u8>) {
        self.task_manager.digest_into(out);
        out.push(self.reaction_state as u8);
        out.push(u8::from(self.all_visible));
        out.push(self.settings.opponent);
        out.extend_from_slice(&self.settings.max_percent.to_le_bytes());

        for (team, player) in self.players.iter().enumerate() {
            out.push(team as u8);
            out.push(player.strategy as u8);
            out.extend_from_slice(&player.greenhouse_ratio.to_le_bytes());
            out.extend_from_slice(&player.minefield_density.to_le_bytes());
            out.push(u8::from(player.need_init));
            out.push(u8::from(player.tasks_pending));
            out.push(player.end_turn_retry_counter);
            out.extend_from_slice(&player.attack_value_share.to_le_bytes());
            out.extend_from_slice(&(player.attack_tasks.len() as u32).to_le_bytes());
            for task in &player.attack_tasks {
                out.extend_from_slice(&task.unwrap_or(u32::MAX).to_le_bytes());
            }
            out.extend_from_slice(&player.target_location.x.to_le_bytes());
            out.extend_from_slice(&player.target_location.y.to_le_bytes());
            out.extend_from_slice(&(player.spotted_units.len() as u32).to_le_bytes());
            for spotted in &player.spotted_units {
                out.extend_from_slice(&spotted.unit.unwrap_or(UnitId::NO_ID).0.to_le_bytes());
                out.push(u8::from(spotted.visible_to_team));
                out.extend_from_slice(&spotted.last_position.x.to_le_bytes());
                out.extend_from_slice(&spotted.last_position.y.to_le_bytes());
                out.extend_from_slice(&spotted.task.unwrap_or(u32::MAX).to_le_bytes());
            }
            out.extend_from_slice(&(player.air_force.len() as u32).to_le_bytes());
            for unit in &player.air_force {
                out.extend_from_slice(&unit.0.to_le_bytes());
            }
            out.extend_from_slice(&(player.ground_forces.len() as u32).to_le_bytes());
            for unit in &player.ground_forces {
                out.extend_from_slice(&unit.0.to_le_bytes());
            }
            out.extend_from_slice(&player.info_map);
            out.extend(player.mine_map.iter().map(|value| *value as u8));
            out.extend_from_slice(&player.weight_table_generic.len().to_le_bytes());
            out.extend_from_slice(&player.weight_table_tanks.len().to_le_bytes());
        }

        for heat_map in &self.heat_maps {
            for cell in heat_map.cells() {
                out.extend_from_slice(&cell.complete.to_le_bytes());
                out.extend_from_slice(&cell.stealth_sea.to_le_bytes());
                out.extend_from_slice(&cell.stealth_land.to_le_bytes());
            }
        }
    }
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
