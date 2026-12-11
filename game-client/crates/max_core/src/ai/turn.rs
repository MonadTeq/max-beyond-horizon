//! The AI bridge into `GameState`: task-manager access, turn begin/end and reaction scheduling (`ai.cpp`).
//! Split from `ai` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// The "AI ⇄ game state" bridge (`ai.cpp`)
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

    /// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2810`) — spotting a unit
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
            // personnel carrier on water is **surfaced** once spotted —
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
        // `if (team == GameManager_PlayerTeam) RadarPing();` — the radar ping
        // sound and the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.»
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
        // shot and every explosion produced «unit "explosion"/"bubbles" in radar
        // range» (the playtest defect — effects are not units).
        if team == self.player_team
            && self.player_team != TeamId::ALIEN
            && radar_ping_reports(&unit)
        {
            self.spotted_reports.push(id);
        } else if team != self.player_team
            && unit.unit_type == UnitType::Submarine
            && unit.team == self.player_team
        {
            // `unitinfo.cpp:2836-2837`: «our submarine has been spotted» (`V_M201`).
            self.submarine_spotted_reports.push(id);
        }
    }

    /// `Ai_CheckReactions` (`ai.cpp:407`) — the tick call site.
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
        // A turn-based match — local **and** network — runs one team at a time:
        // only the active team's AI may close its turn. A network Turn Based round
        // advances the active team through `GameState::start_next_team`, so the
        // install no longer forces `SimultaneousMoves` for a party with computer
        // seats. A simultaneous network round is `GameManager_TeamTurnConcurrent`
        // (`game_manager.cpp:500`), where the concurrent branch below runs every
        // computer team's `Ai_CheckEndTurn` exactly like C++.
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
    pub(crate) fn ai_check_player_end_turn(&mut self, team: TeamId) -> bool {
        let mut player =
            std::mem::replace(&mut self.ai.players[team.0 as usize], AiPlayer::new(team));

        let result = player.check_end_turn(self);

        self.ai.players[team.0 as usize] = player;
        result
    }

    /// Closes a computer team's turn by force — the owner rule that a network AI
    /// never holds the round past its budget.
    ///
    /// The oracle has no dedicated AI deadline: `AiPlayer::CheckEndTurn` closes
    /// when its tasks are done, and the `> 120` retry branch falls back to
    /// `GameManager_RefreshOrders(player_team, true)` (`aiplayer.cpp:2845-2848`).
    /// This method is that same forced close, called by the network loop when the
    /// 20 s budget expires: the end-of-turn economy/attack-order pass runs and
    /// `finished_turn` is set, so the team sequence advances exactly as after the
    /// AI's own close.
    ///
    /// Returns `false` when `team` is not a playing computer team or its turn is
    /// already closed (nothing to force).
    pub fn force_finish_ai_turn(&mut self, team: TeamId) -> bool {
        let Some(info) = self.teams.get(team.0 as usize) else {
            return false;
        };

        if info.team_type != TeamKind::Computer || info.finished_turn {
            return false;
        }

        // `GameManager_RefreshOrders(player_team, true)` — the forced close: the
        // AI's retry branch passes the turn through a shortage, exactly like the
        // oracle (`aiplayer.cpp:2845-2848`).
        self.refresh_orders(team, true);
        self.teams[team.0 as usize].finished_turn = true;

        // The same DEBUG evidence as `AiPlayer::CheckEndTurn`'s own network close:
        // a computer team has no client and no packet 06, so this line is the only
        // turn-close fact the playtest harness can count.
        if self.network_game {
            tracing::debug!("network AI: team {} closed its turn", team.0);
        }

        true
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
pub(crate) fn world_is_computer(world: &GameState, team: TeamId) -> bool {
    world.teams[team.0 as usize].team_type == TeamKind::Computer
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
