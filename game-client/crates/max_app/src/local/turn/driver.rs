//! AI and driver turns of the local game: turns, clock and round finish.
//!
//! Split from `turn` under HR-2.2; behaviour-neutral.

use super::*;

/// Marks the human team slots and applies the QA all-AI team typing.
///
/// In a normal match `new_game` sets `Player` only for the first team; in hot-seat
/// there are several humans (`GameManager_InitGame`: each team's type from the
/// settings). The QA all-AI lane has no human slot: `player_team` is then only the
/// UI's local reference team and must keep its `Computer` type.
pub(super) fn apply_start_team_types<D: max_core::universe::Dispatcher>(
    universe: &mut max_core::universe::GameUniverse<D>,
    setup: &LocalSetup,
) {
    for team in setup.human_teams() {
        if let Some(info) = universe.team_mut(team) {
            info.team_type = TeamKind::Player;
        }
    }

    if let Some(human_team) = setup.human_team() {
        if let Some(info) = universe.team_mut(human_team) {
            info.team_type = TeamKind::Player;
        }
    }
}

/// Applies the QA all-AI simulation-side visibility switch.
///
/// The simulation-side visibility must agree with the full-observation driver
/// projections (`Visibility::Full`, `dev-unfair-observer`).
pub(super) fn apply_all_ai_visibility<D: max_core::universe::Dispatcher>(
    universe: &mut max_core::universe::GameUniverse<D>,
    setup: &LocalSetup,
) {
    universe.ai_mut().all_visible = setup.qa_all_ai;
    if setup.qa_all_ai {
        universe.update_visibility_status(false);
    }
}

/// G3 of `build-strategy-oracle.md` §4: forces the starting posture of every
/// `bt-tree` slot so the pre-landing `RollTeamMissionSupplies` roll
/// (`aiplayer.cpp:1305-1645`) buys that posture's units and upgrades. The driver's
/// strategic layer derives the same posture from the planet surface and the match
/// difficulty on its first turn (`starting_strategy_for_surface`).
pub(crate) fn force_bt_tree_starting_strategies(
    setup: &LocalSetup,
    config: &mut NewGameConfig,
    surface: &max_core::map::SurfaceMap,
) {
    let opponent = max_core::enums::Opponent::try_from(setup.opponent)
        .unwrap_or(max_core::enums::Opponent::Average);
    let settings = max_drivers::StrategySettings::from_settings(
        &max_drivers::StrategySettings::slot_settings(opponent),
    );

    let mut first_bt_tree = true;

    for index in 0..crate::LOCAL_TEAM_COUNT {
        let is_bt_tree = setup.team_drivers[index]
            .as_ref()
            .is_some_and(|id| id.as_str() == max_drivers::BT_DRIVER_ID);

        if !is_bt_tree
            || setup.team_types[index] != crate::TeamKind::Computer
            || config.team_strategy.get(index).copied().flatten().is_some()
        {
            continue;
        }

        // The driver host refuses a second driver with the same manifest id
        // (`DriverHost::install`), so only the first `bt-tree` slot is led by the
        // driver in a normal match and gets its posture; a refused slot stays the
        // built-in AI. The QA all-AI lane gives every slot a unique manifest id, so
        // every slot gets the same starting posture.
        if !setup.qa_all_ai && !first_bt_tree {
            continue;
        }
        first_bt_tree = false;

        let strategy = max_drivers::strategy::starting_strategy_for_surface(surface, &settings);

        config.team_strategy[index] = Some(strategy.into());
    }
}

impl App {
    /// Computer team turn start (`GameManager_UpdateGui`, `TEAM_TYPE_COMPUTER`):
    /// the core already ran `Ai_BeginTurn(team)`, the application starts the AI
    /// timer and the [`LocalPhase::AiTurn`].
    pub(crate) fn local_start_ai_turn(&mut self, team: TeamId) {
        // `settings["endturn"]` from the live Preferences (not the frozen
        // `LocalSetup` copy): `GameManager_UpdateGui`/`GameManager_HandleTurnTimer`
        // read the settings object on every turn change.
        let endturn = self.local_endturn_seconds();
        let mut local = self.local.take().expect("local game");
        local.phase = LocalPhase::AiTurn(team);
        local.active_team = team;
        local.ai_ticks = 0;
        // `GameManager_UpdateGui` for `TEAM_TYPE_COMPUTER`:
        // `ini_timer_setting = settings["endturn"]; if (< 45) = 45;` — the AI turn
        // timer starts from this value (the panel shows it with the same
        // `GameManager_DrawTurnTimer`), so it is visible also during the
        // computer turn (in QA — 00:45). In real time the window is the
        // `GameManager_HandleTurnTimer` value (min 15 s) and it is the one that
        // closes the turn; `None` (no setting) leaves the window at 0 and the
        // counter fallback closes the turn.
        local.ai_window_ticks = endturn
            .map(|seconds| seconds.saturating_mul(SIMULATION_HZ))
            .unwrap_or(0);
        local.timer_left = endturn.unwrap_or(0) as f32;
        self.local = Some(local);
        self.hud.push_log(format!(
            "Turn {}: {} (computer)",
            self.state_ref().turn_counter(),
            team_name(team)
        ));

        self.report_turn_start_events(team, true);
    }
    /// Driver team turn start (`TurnEvent::Driver`, `ai-plugin-design.md` §4.3).
    ///
    /// The slot is a computer slot led from outside: the phase, the timer window and
    /// the production reports are exactly the computer turn's, and the driver is told
    /// that its turn started ([`crate::drivers::begin_driver_turn`] →
    /// `DriverPhase::TurnStart`) — the one point where a turn-based driver begins to
    /// think.
    pub(crate) fn local_start_driver_turn(&mut self, team: TeamId) {
        self.local_start_ai_turn(team);
        crate::drivers::begin_driver_turn(self, team);

        let name = self
            .local
            .as_ref()
            .map(|local| local.display_name(team))
            .unwrap_or_else(|| team_name(team).to_string());
        self.hud.push_log(crate::drivers::turn_log_line(
            &self.driver_host,
            team,
            &name,
        ));
    }
    /// One frame of a driver-led turn (`ai-plugin-design.md` §4.1–4.5).
    ///
    /// The order of the steps is the human turn's: orders first (the driver's batch
    /// enters the same `hud.pending` queue a click fills, then `flush_orders`), then
    /// the simulation step, then the turn close through the ordinary local machine
    /// (`local_close_turn` → packet 06 + the team-turn machine).
    pub(crate) fn local_driver_clock(&mut self, team: TeamId, dt: f32) -> LocalUpdate {
        let mut update = LocalUpdate::default();

        let step = crate::drivers::poll_driver_turn(self, team);
        let _ = self.flush_orders();

        if step.builtin_for_turn || step.builtin_for_match {
            // The fallback ladder (§4.5): the port's own AI plays this turn.
            if step.builtin_for_match {
                self.universe
                    .set_slot_driver(team, max_core::game::SlotDriver::Builtin);
                self.driver_host.retire(team);
                self.hud.push_log(format!(
                    "{}: driver failed — built-in AI plays the rest of the match",
                    team_name(team)
                ));
                // The slot is the port's own AI from now on: an ordinary computer turn.
                self.universe.ai_begin_turn(team);
            } else {
                self.hud.push_log(format!(
                    "{}: driver failed — built-in AI plays this turn",
                    team_name(team)
                ));
                // `BuiltinForTurn`: `Ai_BeginTurn` for this turn **and** the permission
                // for `Ai_CheckEndTurn` to close it; the next turn is the driver's
                // again (`GameState::begin_builtin_fallback`, §4.5 item 2).
                self.universe.begin_builtin_fallback(team);
            }
        }

        let _report = self.tick();
        self.follow_selected_unit();
        self.update_visual_units(dt);
        update.ticked = true;

        if let Some(local) = self.local.as_mut() {
            local.ai_ticks += 1;
        }

        if step.close_turn {
            update.turn_closed = true;
            crate::drivers::end_driver_turn(self, team);

            if let Some(local) = self.local.as_mut() {
                local.phase = LocalPhase::Advancing;
            }

            // `GameManager_RefreshOrders` for the driver's turn: `06` immediately, then
            // the team-turn machine — the same facade entry the human's End Turn and
            // the AI turn close use. The driver leads a computer slot, so its close is
            // forced (`RefreshOrders(team, true)`, `aiplayer.cpp:2845-2848`): a
            // shortage never holds a slot without a player to reallocate.
            self.local_close_turn(team, true);

            update.ai_started = matches!(
                self.local.as_ref().map(|local| local.phase),
                Some(LocalPhase::AiTurn(_))
            );
        }

        update
    }
    /// `GameManager_TeamTurnFinish`, non-final branch: the production/research
    /// reports of the closed round, the next round entry, the autosave.
    ///
    /// The core already ran `finish_turn` (victory check, `finished_turn` reset,
    /// score graph, `turn_counter += 1`, production/research turns) and entered
    /// the next round; the caller continues with [`Self::local_next_team`].
    ///
    /// The production/research event queues are UI/QA reports (they are not part
    /// of the snapshot/CRC): taking them is the application's consumption of the
    /// core's report, not a simulation transition.
    pub(crate) fn local_finish_round(&mut self) {
        // Production/research events are reported at the **team turn start**
        // (`GameManager_ProgressBuildState` → `GameManager_ReportNewUnitsMessage`),
        // i.e. in `local_start_human_turn`/`local_start_ai_turn`: the new round's
        // first team has already run its economy by the time `RoundClosed` is
        // consumed here, so draining the buffers now would misattribute them.

        // `ProductionManager::DrawResourceMessage` (`production_manager.cpp:792-804`):
        // «Adjustments made: …» over the map (`MESSAGE_BOX_NOTICE`).
        // The message lives in the state until the end of the round and is re-established
        // on entering the human turn (the turn change clears `hint`).
        if let Some(message) = self.state_ref().industry_message().map(str::to_owned) {
            self.hud
                .set_notice(message, crate::hud::NoticeKind::ResourceAllocation);
        }

        {
            let mut local = self.local.take().expect("local game");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }

        self.hud
            .push_log(format!("Turn {} begins", self.state_ref().turn_counter()));
        // C++ `GameManager_UpdateGui(team, …, enable_autosave = true)` for the first
        // team of the round: autosave (slot 10) with `SETUP.auto_save` enabled.
        self.autosave();
        // UAT (`--uat`/`--autosave-every-turn`): one additive `save<turn>.dta` per
        // completed turn next to slot 10, so a crash keeps the turn before it.
        self.uat_autosave();
    }
    /// `GameManager_TeamTurnFinish`, final branch: the round close reported the
    /// end of the match (`menu_check_end_game_conditions`); the screen data is
    /// assembled from the `WinLoss_Status` evaluated **before** the close.
    pub(crate) fn local_game_over(&mut self, status: WinLossStatus) {
        let player_team = self.state_ref().player_team();
        let is_winner = if status.team_status[player_team.0 as usize] == WinLossState::Generic {
            status.team_rank[player_team.0 as usize] == 1
        } else {
            status.team_status[player_team.0 as usize] == WinLossState::Won
        };
        let hot_seat = self.local.as_ref().is_some_and(|local| local.is_hot_seat());
        // `GameManager_AnnounceWinner` (`game_manager.cpp:2126-2129`): the winning
        // team's own `V_M118 + winner * 2` line, skipped when it is the local team.
        let winner = (0..status.team_rank.len())
            .find(|index| status.team_rank[*index] == 1)
            .map(|index| TeamId(index as u8));
        // `finish_turn` does not advance the counter when the game is over.
        let turn_counter = self.state_ref().turn_counter();

        let mut local = self.local.take().expect("local game");
        local.phase = LocalPhase::Finished;
        local.notice = None;
        local.outcome = Some(LocalOutcome {
            victory: is_winner,
            team: player_team,
            status,
            turn_counter,
            player_name: local.display_name(player_team),
        });
        self.local = Some(local);
        self.hud.push_log(if is_winner {
            "Game over: you win"
        } else {
            "Game over: you lose"
        });

        // `menu_draw_game_over_screen` (`menu.cpp:478-490`): a non-hot-seat match
        // voices the verdict (`V_M283`/`V_M010`); the winner's own line is the
        // separate `GameManager_AnnounceWinner` voice.
        if !hot_seat {
            self.play_sfx(if is_winner {
                crate::sfx::Sfx::Victory
            } else {
                crate::sfx::Sfx::Defeat
            });
        }

        if let Some(winner) = winner.filter(|winner| *winner != player_team) {
            self.play_sfx(crate::sfx::Sfx::TeamVoice {
                event: crate::sfx::TeamVoiceEvent::Winner,
                team: winner,
            });
        }
    }
}
