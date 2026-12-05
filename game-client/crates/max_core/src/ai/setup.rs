//! AI initialization, file load, strategy setup and starting-position selection (`ai.cpp`).
//! Split from `ai` under HR-2.2; behaviour-neutral.

use super::*;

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

/// `Ai_FileLoad` (`ai.cpp:164`) — the AI half of a V70 load.
///
/// The task lists are **not** serialized (`AiPlayer::FileSave`, `aiplayer.cpp:4091`),
/// so the file load starts with `Ai_Init`: the queue is empty and `need_init` is
/// set, which makes the first `Ai_BeginTurn` rebuild the tasks of the team
/// (`aiplayer.cpp:2242`). The `AiPlayer` fields (strategy, maps, spotted units,
/// target) come from [`crate::game::GameState::load_state`]; this function only
/// re-applies the part of `Ai_Init` that depends on the *settings* opponent —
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
        // "has work" flag. The loaded strategy/maps/spotted units are kept — C++
        // `AiPlayer::FileLoad` restores them right after `Ai_Init`.
        player.init_weight_tables(opponent);
        player.need_init = true;
        player.tasks_pending = true;
    }
}

/// `Ai_SetupStrategy` (`ai.cpp:116`) — strategy selection only, without
/// regenerating the map.
///
/// C++ calls it once per computer team in `GameManager_InitGame`
/// (`game_manager.cpp:3098`); the port runs it from the world generator, before the
/// landing, so the strategy is known when `RollTeamMissionSupplies` spends the
/// starting deposit (see [`crate::deploy`]). A repeated call is a no-op
/// ([`AiPlayer::strategy_selected`]) — otherwise the application setup would roll a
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

/// `Ai_SetTasksPendingFlag` (`ai.cpp:140`) — the "has work" flag for computers.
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

/// `Ai_EnableAutoSurvey` (`ai.cpp:184`) — create `TaskAutoSurvey`.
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
    /// `TaskAutoSurvey::TaskAutoSurvey` (`taskautosurvey.cpp:35-58`) — the task
    /// itself (`Ai_EnableAutoSurvey`, `ai.cpp:184`, only creates it).
    ///
    /// The survey spiral is centred on the team's **mining station** (the first
    /// `MININGST` in the stationary list), falling back to the unit's own cell —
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

/// `Ai_SelectStartingPosition` (`ai.cpp:105`).
///
/// Part of setup (P2), but entirely on RNG and `TeamMissionSupplies`: ported
/// 1:1 — up to 64 attempts to find a safe point in `[3, size-3]`.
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

/// `Ai_IsValidStartingPosition` (`ai.cpp:68`) — a 5×5 area around the point is land.
#[cfg(test)]
pub(crate) fn is_valid_starting_position(world: &GameState, bounds: (i32, i32, i32, i32)) -> bool {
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
pub(crate) fn is_safe_starting_position(world: &GameState, position: Point, team: TeamId) -> bool {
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
