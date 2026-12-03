//! AI: `AiPlayer`, `TaskManager`, tasks, threat maps вЂ” a port of `ai.cpp`.
//!
//! # Composition
//!
//! | Module | C++ oracle |
//! |---|---|
//! | [`attack`] | `aiattack.cpp` вЂ” attack decisions |
//! | [`build_orders`] | `aiplayer.cpp` вЂ” `GetWeightTable`, `GetExtendedWeightTable`, `Choose*BuildOrders` |
//! | [`reminders`] | `reminders.cpp` вЂ” deferred task calls |
//! | [`research`] | `aiplayer.cpp` вЂ” `DetermineResearchProjects`, `ChooseUpgrade`, `UpgradeUnitType` |
//! | [`strategy`] | `aiplayer.cpp` вЂ” `AiPlayer`, strategy, threat maps |
//! | [`supplies`] | `aiplayer.cpp` вЂ” `RollTeamMissionSupplies` (pre-deployment purchases) |
//! | [`task`] | `task.cpp` вЂ” task base, priorities, `Task_*` |
//! | [`task_manager`] | `task_manager.cpp` вЂ” queues, `FindTaskForUnit` |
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
//! (DESIGN В§1.4 item 5).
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
//! Inside the closure `world.ai.task_manager` is empty вЂ” all accesses to the manager
//! must go through the `tm` parameter (the same rule applies in task
//! handlers, see [`tasks::TaskCtx`]).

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

/// AI settings вЂ” `ResourceManager_GetSettings()` in the scope the AI reads.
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
    /// `proximity_range` вЂ” map-cell radius of the continent proximity checks
    /// (`Continent::IsCloseProximity`/`IsDangerousProximity`).
    pub proximity_range: i32,
    /// `menu_team_strategy_setting[team]` (`settings.cpp` keys
    /// `red_team_strategy` вЂ¦ `alien_team_strategy`) вЂ” a forced AI strategy per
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

// ---------------------------------------------------------------------------
// The "AI в‡„ game state" bridge (`ai.cpp`)
// ---------------------------------------------------------------------------

impl GameState {
    /// Temporary removal of the task manager (see the module documentation).
    pub fn with_task_manager<R>(
        &mut self,
        f: impl FnOnce(&mut TaskManager, &mut GameState) -> R,
    ) -> R {
        let mut task_manager = std::mem::take(&mut self.ai.task_manager);
        let result = f(&mut task_manager, self);
        self.ai.task_manager = task_manager;
        result
    }

    /// Registers a task in the manager (`TaskManager::AppendTask`).
    pub fn ai_append_task(
        &mut self,
        team: TeamId,
        parent: Option<u32>,
        priority: u16,
        kind: TaskKind,
    ) -> u32 {
        self.with_task_manager(|task_manager, world| {
            task_manager.append_task(world, Task::new(0, team, parent, priority, kind))
        })
    }

    /// Enqueues a reminder (`TaskManager::AppendReminder`).
    pub fn ai_append_reminder(&mut self, reminder: Reminder, priority: bool) {
        self.with_task_manager(|task_manager, world| {
            task_manager.append_reminder(world, reminder, priority);
        });
    }

    /// `Task_RemindMoveFinished`.
    pub fn ai_remind_move_finished(&mut self, unit: UnitId, priority: bool) {
        self.with_task_manager(|task_manager, world| {
            task_manager.remind_move_finished(world, unit, priority);
        });
    }

    /// `Task::RemoveSelf`.
    pub fn ai_task_remove_self(&mut self, task_id: u32) {
        self.with_task_manager(|task_manager, world| {
            task_manager.task_remove_self(world, task_id);
        });
    }

    /// `Ai_SetInfoMapPoint` (`ai.cpp:122`).
    pub fn ai_set_info_map_point(&mut self, team: TeamId, point: Point) {
        if self.teams[team.0 as usize].team_type == TeamKind::Computer {
            self.ai.players[team.0 as usize].set_info_map_point(point);
        }
    }

    /// `Ai_MarkMineMapPoint` (`ai.cpp:128`).
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub fn ai_mark_mine_map_point(&mut self, team: TeamId, point: Point) {
        if self.teams[team.0 as usize].team_type == TeamKind::Computer {
            self.ai.players[team.0 as usize].mark_mine_map_point(point);
        }
    }

    /// `Ai_UpdateMineMap` (`ai.cpp:134`).
    pub fn ai_update_mine_map(&mut self, team: TeamId, point: Point) {
        if world_is_computer(self, team) {
            self.ai.players[team.0 as usize].update_mine_map(point);
        }
    }

    /// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2810`) вЂ” spotting a unit
    /// by a team: visibility, marking as spotted, notifying the AI.
    pub fn spot_by_team(&mut self, id: UnitId, team: TeamId) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };

        if unit.team == team || unit.orders == UnitOrder::Idle || unit.is_visible_to_team(team) {
            return;
        }

        if let Some(mut info) = self.unit(id).cloned() {
            info.set_visible_to_team(team, true);
            info.spot_by_team(team);

            // `UnitInfo::SpotByTeam` (`unitinfo.cpp:2825-2829`): a submarine or a
            // personnel carrier on water is **surfaced** once spotted вЂ”
            // `image_base = 8`, the second block of eight hull frames of `S_SUBMAR`
            // / the carrier sprite. The renderer draws the surfaced block while the
            // field holds 8.
            if matches!(
                info.unit_type,
                UnitType::Submarine | UnitType::ArmouredPersonnelCarrier
            ) {
                info.image_base = 8;
            }

            self.write_unit(id, info);
        }

        // The C++ slot `PLAYER_TEAM_ALIEN` has `team_type = TEAM_TYPE_NONE`:
        // it has no `AiPlayer`, so no reaction tracker is created for it.
        // The spotting team's notification (`Ai_UnitSpotted`) below remains, as in
        // `UnitInfo::SpotByTeam`.
        if unit.team != TeamId::ALIEN
            && self.teams[unit.team.0 as usize].team_type == TeamKind::Computer
        {
            self.ai_add_unit_to_tracker_list(id);
        }

        ai_unit_spotted(self, id, team);

        // `UnitInfo::SpotByTeam` (`unitinfo.cpp:2833-2834`):
        // `if (team == GameManager_PlayerTeam) RadarPing();` вЂ” the radar ping
        // sound and the `MESSAGE_BOX_NOTICE` В«Enemy %s in radar range.В»
        // (`GameManager_NotifyEvent(this, 0)`, `game_manager.cpp:3458`). The
        // client drains these reports from the facade event stream; they are a
        // UI report, not simulation state.
        //
        // `UnitInfo::RadarPing` (`unitinfo.cpp:3711-3717`) filters the report:
        // `orders != ORDER_BUILD && orders != ORDER_CLEAR &&
        //  (!(flags & STATIONARY) || unit_type == LANDMINE || unit_type == SEAMINE) &&
        //  (flags & SELECTABLE)`.
        // Effects (`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD`,
        // `RKTSMOKE`, `TRPBUBLE`, rubble) are `STATIONARY` without `SELECTABLE` in
        // `SC_UNITS`, so the oracle never announced them: without this guard every
        // shot and every explosion produced В«unit "explosion"/"bubbles" in radar
        // rangeВ» (the playtest defect вЂ” effects are not units).
        if team == self.player_team
            && self.player_team != TeamId::ALIEN
            && radar_ping_reports(&unit)
        {
            self.spotted_reports.push(id);
        }
    }

    /// `Ai_CheckReactions` (`ai.cpp:407`) вЂ” the tick call site.
    pub fn ai_check_reactions(&mut self) {
        if self.play_mode == PlayMode::Unknown {
            return;
        }

        if ai_are_there_active_combat_effects(self) {
            self.ai.reaction_state = AiReactionState::AnimationsActive;
            return;
        }

        if self.ai.reaction_state == AiReactionState::AnimationsActive {
            self.ai.reaction_state = AiReactionState::Processing;
            self.ai_check_computer_reactions();
            return;
        }

        if ai_are_there_moving_units(self) {
            self.ai.reaction_state = AiReactionState::Processing;
        } else if self.ai.reaction_state != AiReactionState::Idle {
            self.ai.reaction_state = AiReactionState::Idle;
            self.ai_check_computer_reactions();
            return;
        }

        self.execute_reminders();
    }

    /// `TaskManager::ExecuteReminders` via `with_task_manager`.
    pub fn execute_reminders(&mut self) -> bool {
        self.with_task_manager(|task_manager, world| task_manager.execute_reminders(world))
    }

    /// `Ai_CheckComputerReactions`.
    pub fn ai_check_computer_reactions(&mut self) {
        self.with_task_manager(|task_manager, world| {
            task_manager.check_computer_reactions(world);
        });
    }

    /// `Ai_EvaluateAttackTargets` (`ai.cpp:361`).
    pub fn ai_evaluate_attack_targets(&mut self, unit: UnitId) {
        self.with_task_manager(|task_manager, world| {
            task_manager.collect_potential_attack_targets(world, unit);
        });
    }

    /// `Ai_AddUnitToTrackerList` (`ai.cpp:182`).
    pub fn ai_add_unit_to_tracker_list(&mut self, unit: UnitId) {
        self.with_task_manager(|task_manager, world| {
            task_manager.enqueue_unit_for_reaction_check(world, unit);
        });
    }

    /// `Ai_CheckEndTurn` (`ai.cpp:239`).
    ///
    /// A slot led by an external driver (`SlotDriver::External`, `ai-plugin-design.md`
    /// §3.3) is skipped: `AiPlayer::CheckEndTurn` would run `Ai_BeginTurn` for a slot
    /// that never began a built-in turn (`need_init`), i.e. the port's own AI would
    /// take the driver's turn over on the first tick. The driver closes its turn
    /// through the host (`DriverHost`), not through this trigger.
    ///
    /// The exception is a slot the fallback ladder handed to the built-in AI for this
    /// turn (`GameState::begin_builtin_fallback`, `ai-plugin-design.md` §4.5,
    /// `BuiltinForTurn`): there the built-in AI **is** running, so it must be allowed
    /// to close the turn.
    pub fn ai_check_end_turn(&mut self) {
        if self.play_mode == PlayMode::TurnBased {
            if self.game_state == crate::enums::GameStateType::InGame {
                let team = self.active_turn_team;
                if self.teams[team.0 as usize].team_type == TeamKind::Computer
                    && self.builtin_drives_turn(team)
                    && !self.teams[team.0 as usize].finished_turn
                {
                    self.ai_check_player_end_turn(team);
                }
            }

            return;
        }

        if self.game_state == crate::enums::GameStateType::EndTurn
            || self.game_state == crate::enums::GameStateType::InGame
        {
            for team_index in 0..PLAYER_TEAM_COUNT {
                let team = TeamId(team_index as u8);
                if self.teams[team_index].team_type == TeamKind::Computer
                    && self.builtin_drives_turn(team)
                    && !self.teams[team_index].finished_turn
                    && self.ai_check_player_end_turn(team)
                {
                    return;
                }
            }

            if self.game_state == crate::enums::GameStateType::InGame {
                let team = self.active_turn_team;
                if self.teams[team.0 as usize].team_type == TeamKind::Computer
                    && self.teams[team.0 as usize].finished_turn
                {
                    self.game_state = crate::enums::GameStateType::EndTurn;
                }
            }
        }
    }

    /// `AiPlayer::CheckEndTurn` for a team (the player is removed to obtain `&mut`).
    fn ai_check_player_end_turn(&mut self, team: TeamId) -> bool {
        let mut player =
            std::mem::replace(&mut self.ai.players[team.0 as usize], AiPlayer::new(team));

        let result = player.check_end_turn(self);

        self.ai.players[team.0 as usize] = player;
        result
    }

    /// `Ai_BeginTurn` (`ai.cpp:148`).
    pub fn ai_begin_turn(&mut self, team: TeamId) {
        if self.teams[team.0 as usize].team_type != TeamKind::Computer {
            return;
        }

        let mut player =
            std::mem::replace(&mut self.ai.players[team.0 as usize], AiPlayer::new(team));

        player.begin_turn(self);

        self.ai.players[team.0 as usize] = player;
    }
}

/// "Team is a computer" check without borrowing.
fn world_is_computer(world: &GameState, team: TeamId) -> bool {
    world.teams[team.0 as usize].team_type == TeamKind::Computer
}

/// The radar-ping filter of `UnitInfo::RadarPing` (`unitinfo.cpp:3711-3717`).
///
/// C++:
///
/// ```text
/// if (orders != ORDER_BUILD && orders != ORDER_CLEAR &&
///     (!(flags & STATIONARY) || unit_type == LANDMINE || unit_type == SEAMINE) &&
///     (flags & SELECTABLE)) { PlaySfx(RADRPING); GameManager_NotifyEvent(this, 0); }
/// ```
///
/// `SpotByTeam` called it for **every** newly spotted unit of the player's team.
/// Effects (`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD`, `RKTSMOKE`,
/// `TRPBUBLE`, rubble) carry `STATIONARY` and no `SELECTABLE` in `SC_UNITS`
/// ([`crate::classification::EFFECT_UNIT_TYPES`] вЂ” effects are non-units), so the
/// oracle never showed the "enemy in radar range" message for them.
pub(crate) fn radar_ping_reports(unit: &UnitInfo) -> bool {
    unit.orders != UnitOrder::Build
        && unit.orders != UnitOrder::Clear
        && (unit.flags & STATIONARY == 0
            || matches!(unit.unit_type, UnitType::LandMine | UnitType::SeaMine))
        && unit.flags & SELECTABLE != 0
}

// ---------------------------------------------------------------------------
// `ai.cpp` functions
// ---------------------------------------------------------------------------

/// `Ai_Init` (`ai.cpp:154`).
pub(crate) fn ai_init(world: &mut GameState) {
    world.with_task_manager(|task_manager, world| {
        task_manager.clear(world);
    });

    let opponent = world.ai.settings.opponent;

    for team in 0..PLAYER_TEAM_COUNT {
        world.ai.players[team].init(opponent);
    }
}

/// `Ai_FileLoad` (`ai.cpp:164`) вЂ” the AI half of a V70 load.
///
/// The task lists are **not** serialized (`AiPlayer::FileSave`, `aiplayer.cpp:4091`),
/// so the file load starts with `Ai_Init`: the queue is empty and `need_init` is
/// set, which makes the first `Ai_BeginTurn` rebuild the tasks of the team
/// (`aiplayer.cpp:2242`). The `AiPlayer` fields (strategy, maps, spotted units,
/// target) come from [`crate::game::GameState::load_state`]; this function only
/// re-applies the part of `Ai_Init` that depends on the *settings* opponent вЂ”
/// the 18 weight tables (`aiplayer.cpp:2951-3305`).
///
/// C++ calls it at the end of `SaveLoad_Load` (`saveload.cpp:1046`), before the
/// `GAME_STATE_10_LOAD_GAME` turn loop starts; `Ai_SetupStrategy` is **not**
/// called on a load (`game_manager.cpp:3098` runs only in `GameManager_InitGame`).
pub(crate) fn ai_file_load(world: &mut GameState, opponent: u8) {
    world.with_task_manager(|task_manager, world| {
        task_manager.clear(world);
    });

    world.ai.settings.opponent = opponent;

    for team in 0..PLAYER_TEAM_COUNT {
        let player = &mut world.ai.players[team];

        // `AiPlayer::Init` (`aiplayer.cpp:2902`): the tables, `need_init` and the
        // "has work" flag. The loaded strategy/maps/spotted units are kept вЂ” C++
        // `AiPlayer::FileLoad` restores them right after `Ai_Init`.
        player.init_weight_tables(opponent);
        player.need_init = true;
        player.tasks_pending = true;
    }
}

/// `Ai_SetupStrategy` (`ai.cpp:116`) вЂ” strategy selection only, without
/// regenerating the map.
///
/// C++ calls it once per computer team in `GameManager_InitGame`
/// (`game_manager.cpp:3098`); the port runs it from the world generator, before the
/// landing, so the strategy is known when `RollTeamMissionSupplies` spends the
/// starting deposit (see [`crate::deploy`]). A repeated call is a no-op
/// ([`AiPlayer::strategy_selected`]) вЂ” otherwise the application setup would roll a
/// second strategy and spend the deposit twice.
pub(crate) fn ai_setup_strategy(world: &mut GameState, team: TeamId) -> bool {
    let index = team.0 as usize;

    if index >= PLAYER_TEAM_COUNT {
        return false;
    }

    if world.ai.players[index].strategy_selected {
        return true;
    }

    let mut player = std::mem::replace(&mut world.ai.players[index], AiPlayer::new(team));

    let result = player.select_strategy(world);
    player.strategy_selected = true;

    world.ai.players[index] = player;
    result
}

/// `Ai_SetTasksPendingFlag` (`ai.cpp:140`) вЂ” the "has work" flag for computers.
pub(crate) fn ai_set_tasks_pending_flag(world: &mut GameState) {
    for team in 0..PLAYER_TEAM_COUNT {
        if world.teams[team].team_type == TeamKind::Computer {
            world.ai.players[team].change_tasks_pending_flag(true);
        }
    }
}

/// `Ai_ClearTasksPendingFlags` (`ai.cpp:273`).
pub(crate) fn ai_clear_tasks_pending_flags(world: &mut GameState) {
    for player in &mut world.ai.players {
        player.change_tasks_pending_flag(false);
    }
}

/// `Ai_BeginTurn` (`ai.cpp:148`).
#[cfg(test)]
pub(crate) fn ai_begin_turn(world: &mut GameState, team: TeamId) {
    world.ai_begin_turn(team);
}

/// `Ai_CheckEndTurn` (`ai.cpp:239`).
pub(crate) fn ai_check_end_turn(world: &mut GameState) {
    world.ai_check_end_turn();
}

/// `Ai_AddUnitToTrackerList` (`ai.cpp:182`).
pub(crate) fn ai_add_unit_to_tracker_list(world: &mut GameState, unit: UnitId) {
    world.ai_add_unit_to_tracker_list(unit);
}

/// `Ai_EnableAutoSurvey` (`ai.cpp:184`) вЂ” create `TaskAutoSurvey`.
#[allow(dead_code)] // Oracle trace: keeps the C++ `tasks_enabled` guard; no caller yet.
pub(crate) fn ai_enable_auto_survey(world: &mut GameState, unit: UnitId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    if info.tasks_enabled {
        world.ai_enable_auto_survey(unit);
    }
}

impl GameState {
    /// `TaskAutoSurvey::TaskAutoSurvey` (`taskautosurvey.cpp:35-58`) вЂ” the task
    /// itself (`Ai_EnableAutoSurvey`, `ai.cpp:184`, only creates it).
    ///
    /// The survey spiral is centred on the team's **mining station** (the first
    /// `MININGST` in the stationary list), falling back to the unit's own cell вЂ”
    /// that is how the original keeps the scout working around the deposit instead
    /// of walking off in one direction. All spiral cursors start empty:
    /// `radius = 0` (the "look for a known deposit first" mode), `direction = 0`,
    /// `current_radius = 0`, `continue_search = false`, `location_found = false`.
    /// Previously the port started in the spiral mode with `radius = 6` and
    /// `current_radius = 1`, which made the surveyor hop over ring corners.
    pub fn ai_enable_auto_survey(&mut self, unit: UnitId) {
        let Some(info) = self.unit(unit).cloned() else {
            return;
        };

        let mut central_site = info.grid;

        for id in self
            .unit_list(crate::unit::UnitListKind::Stationary)
            .to_vec()
        {
            let Some(other) = self.unit(id) else { continue };

            if other.team == info.team && other.unit_type == UnitType::MiningStation {
                central_site = other.grid;
                break;
            }
        }

        let kind = TaskKind::AutoSurvey {
            central_site,
            unit: Some(unit),
            radius: 0,
            direction: 0,
            position: info.grid,
            destination: info.grid,
            direction2: 0,
            continue_search: false,
            location_found: false,
            current_radius: 0,
        };

        self.ai_append_task(info.team, None, task::TASK_PRIORITY_AUTO_SURVEY, kind);
    }
}

/// `Ai_IsDangerousLocation` (`ai.cpp:190`).
pub(crate) fn ai_is_dangerous_location(
    world: &GameState,
    unit: &UnitInfo,
    destination: Point,
    caution_level: CautionLevel,
) -> bool {
    if world.teams[unit.team.0 as usize].team_type != TeamKind::Computer
        || caution_level == CautionLevel::None
    {
        return false;
    }

    let mut unit_hits = i32::from(unit.hits);

    if caution_level == CautionLevel::AvoidAllDamage {
        unit_hits = 1;
    }

    strategy::get_damage_potential(world, unit.team, unit, destination, caution_level) >= unit_hits
}

/// `Ai_UpdateTerrainDistanceField` (`ai.cpp:215`) вЂ” in max_core
/// `TerrainDistanceField` is not set up (P5 вЂ” only `pathfinding::TerrainDistanceField`
/// within path search), so the second half is ported: accounting for military strength.
#[allow(dead_code)] // Oracle trace: partial C++ port kept for the future full port.
pub(crate) fn ai_update_terrain_distance_field(world: &mut GameState, unit: UnitId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    // `PLAYER_TEAM_ALIEN` has no `AiPlayer` (C++ `team_type == TEAM_TYPE_NONE`).
    if info.team.0 as usize >= PLAYER_TEAM_COUNT {
        return;
    }

    if world.teams[info.team.0 as usize].team_type == TeamKind::Computer
        && info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_AMMO)
            > 0
    {
        let team = info.team;
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.add_military_unit(world, unit);

        world.ai.players[team.0 as usize] = player;
    }
}

/// `Ai_DetermineCautionLevel` (`ai.cpp:279`).
pub(crate) fn ai_determine_caution_level(world: &GameState, unit: UnitId) -> CautionLevel {
    let Some(info) = world.unit(unit) else {
        return CautionLevel::AvoidNextTurnsFire;
    };

    if info.ai_state_bits & crate::enums::AI_STATE_NO_RETREAT != 0 {
        return CautionLevel::None;
    }

    if let Some(task_id) = world.ai.task_manager.unit_task(unit) {
        if let Some(task) = world.ai.task_manager.task(task_id) {
            return task.get_caution_level(world, info);
        }
    }

    CautionLevel::AvoidNextTurnsFire
}

/// `Ai_RemoveUnit` (`ai.cpp:295`).
pub(crate) fn ai_remove_unit(world: &mut GameState, unit: UnitId) {
    for team in 0..PLAYER_TEAM_COUNT {
        world.ai.players[team].remove_unit(unit);
    }

    world.with_task_manager(|task_manager, world| {
        task_manager.remove_destroyed_unit(world, unit);
    });
}

/// `Ai_UnitSpotted` (`ai.cpp:347`).
pub(crate) fn ai_unit_spotted(world: &mut GameState, unit: UnitId, team: TeamId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    let is_computer = (team.0 as usize) < PLAYER_TEAM_COUNT
        && world.teams[team.0 as usize].team_type == TeamKind::Computer;

    if is_computer && info.flags & crate::enums::unit_flags::SELECTABLE != 0 {
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.unit_spotted(world, unit);

        world.ai.players[team.0 as usize] = player;
    }

    world.with_task_manager(|task_manager, world| {
        task_manager.add_spotted_unit(world, unit);
    });
}

/// `Ai_UnitHidden` (`ai.cpp:355`).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_unit_hidden(world: &mut GameState, unit: UnitId, team: TeamId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    let is_computer = (team.0 as usize) < PLAYER_TEAM_COUNT
        && world.teams[team.0 as usize].team_type == TeamKind::Computer;

    if is_computer && info.flags & crate::enums::unit_flags::SELECTABLE != 0 {
        let mut player =
            std::mem::replace(&mut world.ai.players[team.0 as usize], AiPlayer::new(team));

        player.unit_hidden(world, unit);

        world.ai.players[team.0 as usize] = player;
    }
}

/// `Ai_CheckMines` (`ai.cpp:365`) вЂ” the minelayer reports mines to teams.
pub(crate) fn ai_check_mines(world: &mut GameState, unit: UnitId) {
    let Some(info) = world.unit(unit).cloned() else {
        return;
    };

    for team in 0..PLAYER_TEAM_COUNT {
        let team_id = TeamId(team as u8);

        if info.team != team_id
            && world.teams[team].team_type == TeamKind::Computer
            && info.is_visible_to_team(team_id)
        {
            let mut player = std::mem::replace(&mut world.ai.players[team], AiPlayer::new(team_id));

            player.find_mines(world, unit);

            world.ai.players[team] = player;
        }
    }
}

/// `Ai_AreThereActiveCombatEffects` (`ai.cpp:374`).
pub(crate) fn ai_are_there_active_combat_effects(world: &GameState) -> bool {
    world.unit_list(UnitListKind::Particle).is_empty() == false
        || !world.pending_attacks.is_empty()
        || world.combat_effects_active
}

/// `Ai_AreThereMovingUnits` (`ai.cpp:387`).
pub(crate) fn ai_are_there_moving_units(world: &GameState) -> bool {
    for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
        for id in world.unit_list(kind) {
            let Some(unit) = world.unit(*id) else {
                continue;
            };

            if unit.orders == UnitOrder::Move
                && matches!(
                    unit.state,
                    crate::enums::UnitOrderState::InProgress
                        | crate::enums::UnitOrderState::InTransition
                )
            {
                return true;
            }
        }
    }

    false
}

/// `Ai_CheckReactions` (`ai.cpp:407`).
pub(crate) fn ai_check_reactions(world: &mut GameState) {
    world.ai_check_reactions();
}

/// `Ai_GetReactionState`.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_get_reaction_state(world: &GameState) -> AiReactionState {
    world.ai.reaction_state
}

/// `Ai_SetReactionState`.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn ai_set_reaction_state(world: &mut GameState, state: AiReactionState) {
    world.ai.reaction_state = state;
}

/// `TaskManager_NeedToReserveRawMaterials` (`ai.cpp:434`).
pub(crate) fn task_manager_need_to_reserve_raw_materials(world: &GameState, team: TeamId) -> bool {
    tasks::create::need_to_reserve_raw_materials(world, team)
}

/// `Ai_SelectStartingPosition` (`ai.cpp:105`).
///
/// Part of setup (P2), but entirely on RNG and `TeamMissionSupplies`: ported
/// 1:1 вЂ” up to 64 attempts to find a safe point in `[3, size-3]`.
#[cfg(test)]
pub(crate) fn ai_select_starting_position(world: &mut GameState, team: TeamId) {
    let mut position = Point::ZERO;
    let mut attempts = 0;

    loop {
        position.x = world.rng.generate_i32(i32::from(crate::geo::MAP_WIDTH) - 6) as i16 + 3;
        position.y = world
            .rng
            .generate_i32(i32::from(crate::geo::MAP_HEIGHT) - 6) as i16
            + 3;

        attempts += 1;

        if is_safe_starting_position(world, position, team) || attempts >= 64 {
            break;
        }
    }

    if let Some(supplies) = world.mission_supplies[team.0 as usize].as_mut() {
        supplies.starting_position = position;
    }
}

/// `Ai_IsValidStartingPosition` (`ai.cpp:68`) вЂ” a 5Г—5 area around the point is land.
#[cfg(test)]
fn is_valid_starting_position(world: &GameState, bounds: (i32, i32, i32, i32)) -> bool {
    let (ulx, uly, lrx, lry) = bounds;

    let mut y = uly;
    while y <= lry {
        let mut x = ulx;
        while x <= lrx {
            if crate::access::modified_surface_type(world, Point::new(x as i16, y as i16), false)
                != crate::access::SURFACE_TYPE_LAND
            {
                return false;
            }
            x += 1;
        }
        y += 1;
    }

    true
}

/// `Ai_IsSafeStartingPosition` (`ai.cpp:80`).
#[cfg(test)]
fn is_safe_starting_position(world: &GameState, position: Point, team: TeamId) -> bool {
    let bounds = (
        i32::from(position.x) - 2,
        i32::from(position.y) - 2,
        i32::from(position.x) + 2,
        i32::from(position.y) + 2,
    );

    if !is_valid_starting_position(world, bounds) {
        return false;
    }

    for other in 0..PLAYER_TEAM_COUNT {
        if TeamId(other as u8) == team {
            continue;
        }

        let Some(supplies) = world.mission_supplies[other].as_ref() else {
            continue;
        };

        if supplies.units.is_empty() {
            continue;
        }

        let dx = i32::from(position.x) - i32::from(supplies.starting_position.x);
        let dy = i32::from(position.y) - i32::from(supplies.starting_position.y);

        if dx * dx + dy * dy < AI_SAFE_ENEMY_DISTANCE {
            return false;
        }
    }

    true
}

/// `AI_SAFE_ENEMY_DISTANCE` (`ai.cpp:41`).
pub const AI_SAFE_ENEMY_DISTANCE: i32 = 400;

#[cfg(test)]
#[path = "ai_tests.rs"]
mod tests;
