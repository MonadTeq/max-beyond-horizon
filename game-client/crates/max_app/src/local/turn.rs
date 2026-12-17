//! The local turn loop: start, human/AI/driver turns and round close.
//!
//! Split from `local` under HR-2.2; behaviour-neutral.

use super::*;

// The `turn` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::turn::*` paths are unchanged.
mod driver;

// Re-exports of the moved items keep the crate paths unchanged.

impl App {
    /// Starts a local match (`menu_custom_game_menu` → `GameManager_InitGame`).
    ///
    /// Sets `team_types` from the settings (`TeamKind`), `network_game = false`
    /// (`Remote_IsNetworkGame`), the game mode, timers and the victory condition, then
    /// chooses AI strategies (`Ai_SetupStrategy` for each computer
    /// team — `GameManager_InitGame`) and passes the first turn.
    pub fn start_local_game(&mut self, setup: &LocalSetup) -> Result<(), String> {
        self.start_local_game_inner(setup, None)
    }
    /// [`Self::start_local_game`] with an injected transport for the LLM adapters.
    ///
    /// The integration gate and the smoke run inject a mock/replayable transport here;
    /// a regular launch uses the built-in one (`None`). Everything else — providers,
    /// fallback, budgeting — is the ordinary match start.
    pub fn start_local_game_with_llm_transport(
        &mut self,
        setup: &LocalSetup,
        transport: std::sync::Arc<dyn max_ai_llm::HttpTransport>,
    ) -> Result<(), String> {
        self.start_local_game_inner(setup, Some(transport))
    }
    pub(crate) fn start_local_game_inner(
        &mut self,
        setup: &LocalSetup,
        llm_transport: Option<std::sync::Arc<dyn max_ai_llm::HttpTransport>>,
    ) -> Result<(), String> {
        setup.validate()?;

        // `GameConfigMenu` `Done` writes the same `settings["timer"]`/`["endturn"]`
        // (`gameconfigmenu.cpp:134-141,273-274`) that `OptionsMenu` shows and edits;
        // afterwards the match reads them at every turn start
        // (`GameManager_UpdateGui`, `game_manager.cpp:2416-2471`).
        self.preferences.turn_timer = setup.timer.min(i32::MAX as u32) as i32;
        self.preferences.endturn = setup.endturn.min(i32::MAX as u32) as i32;
        // The name also comes from the settings (`settings["player_name"]`,
        // `menu.cpp:1944`): the field on the setup screen writes it back the same
        // way as `GameConfigMenu` — into `settings`.
        if !setup.player_name.is_empty() {
            self.preferences.player_name = setup.player_name.clone();
        }

        let human = setup.human_team().unwrap_or(TeamId::RED);
        let mut config = setup.new_game_config();
        let surface = self
            .ensure_surface(config.planet)
            .map_err(|error| format!("local game: {error:#}"))?;
        driver::force_bt_tree_starting_strategies(setup, &mut config, &surface);

        let report = self.new_game_on_surface(&config, &surface);
        // Write the resolved clans back into the match settings.
        let mut setup = setup.clone();
        setup.team_clans = report.clans;

        let universe = &mut self.universe;

        // Install tail of the local match (Stage C3): the world was already installed
        // by `new_game` → `App::install_world` → `App::adopt_universe`, which applies
        // the live `enemy_halt` setting; the fields below are the match configuration
        // (install code, not UI — no command is routed here).
        // `Remote_IsNetworkGame = false` — a local match, not lockstep.
        universe.set_network_game(false);
        // `GameManager_UpdateHumanPlayerCount`: hot-seat is always turn-based.
        universe.set_play_mode(setup.effective_play_mode());
        universe.set_victory_type(setup.victory_type);
        universe.set_victory_limit(setup.victory_limit);
        // `menu_custom_game_menu`: `MISSION_CATEGORY_CUSTOM` / `MISSION_CATEGORY_HOT_SEAT`.
        universe.set_mission_category(if setup.is_hot_seat() {
            MissionCategory::HotSeat
        } else {
            MissionCategory::Custom
        });
        universe.set_mission_index(0);
        universe.set_player_team(human);
        // `GameManager_InitGame`: `GameManager_PlayerTeam = PLAYER_TEAM_ALIEN`
        // (or the first computer team). In hot-seat it follows that the
        // «Begin turn» window is shown to the first human team too —
        // `GameManager_PlayerTeam != team` (`game_manager.cpp:3076`, `:2440`).
        if setup.is_hot_seat() {
            universe.set_player_team(TeamId::ALIEN);
        }
        universe.set_active_turn_team(human);
        universe.set_game_state(GameStateType::InGame);
        universe.set_turn_counter(1);
        // `new_game` sets `Player` only for the first team; in hot-seat there are
        // several humans (`GameManager_InitGame`: each team's type from the settings).
        for team in setup.human_teams() {
            if let Some(info) = universe.team_mut(team) {
                info.team_type = TeamKind::Player;
            }
        }
        if let Some(info) = universe.team_mut(human) {
            info.team_type = TeamKind::Player;
        }
        for index in 0..LOCAL_TEAM_COUNT {
            if let Some(info) = universe.team_mut(TeamId(index as u8)) {
                info.team_clan = setup.team_clans[index];
            }
        }
        universe.ai_mut().settings.opponent = setup.opponent;
        universe.ai_mut().all_visible = false;

        // M-AI (F1): install the slot drivers before the first turn starts. A slot
        // without a driver (or with a refused one) keeps `SlotDriver::Builtin`, so a
        // default match is the previous port bit for bit (gate G1).
        self.driver_host.shutdown_all();
        let providers = self.slot_providers.clone();
        let driver_thread_mode = self.config.driver_thread_mode;
        let installations = crate::drivers::install_local_drivers_with_mode(
            universe,
            &mut self.driver_host,
            &setup,
            providers.as_ref(),
            llm_transport,
            driver_thread_mode,
        );
        let mut refused: Vec<(TeamId, max_drivers::DriverId, max_drivers::DriverError)> =
            Vec::new();
        for (team, outcome) in installations {
            if let Err(error) = outcome {
                if let Some(driver) = setup.driver_for(team) {
                    refused.push((team, driver.clone(), error));
                }
            }
        }
        let installed_log = crate::drivers::installation_log_line(&setup);

        // `Ai_Init` + `Ai_SetupStrategy` no longer run here: the world generator does
        // it before the landing (`build_world_into`), because
        // `RollTeamMissionSupplies` (`aiplayer.cpp:1305`) spends the starting deposit
        // on the pre-deployment purchases. `Ai_SetupStrategy` is idempotent, so the
        // application cannot roll a second strategy over the already landed units.

        let local = LocalGame::new(setup.clone());

        tracing::info!(
            "local game: planet={:?} teams={} aliens={} units={} player={:?} humans={:?} ai={:?} mode={:?} hot_seat={}",
            report.planet,
            report.teams,
            report.aliens,
            report.units,
            human,
            setup.human_teams(),
            setup.ai_teams(),
            setup.play_mode,
            setup.is_hot_seat()
        );

        self.local = Some(local);
        // P3: match settings for the V70 write (`SaveFormatHeader`/`IniOptions`),
        // plus the player's current `IniPreferences` (7 × `signed int`).
        let meta =
            crate::saveload::save_meta_for_local_game_with(&setup, &self.preferences.to_ini());
        self.universe.set_save_meta(meta);
        self.hud.clear();
        self.close_unit_menu();
        if setup.is_hot_seat() {
            self.hud.push_log(format!(
                "Hot seat: {} human players, {} computer(s)",
                setup.human_count(),
                setup.ai_teams().len()
            ));
        } else {
            self.hud.push_log(format!(
                "Local game: {} vs {} computer(s)",
                setup.player_name,
                setup.ai_teams().len()
            ));
        }
        // M-AI (F1): the driver report of the match start (§4.5: a refused/fallen-back
        // driver is a visible event, not a silent substitution).
        if let Some(line) = installed_log {
            self.hud.push_log(line);
        }
        for (team, driver, error) in refused {
            self.hud
                .push_log(crate::drivers::refusal_log_line(team, &driver, &error));
        }
        self.local_begin_round();

        Ok(())
    }
    /// Continues a local match from a save container (see
    /// [`max_app::session_save`]).
    pub fn set_local_game(&mut self, local: LocalGame) {
        self.local = Some(local);
    }
    /// Exit to the menu: the local match is forgotten.
    ///
    /// `menu.cpp:518-545`: the C++ wrap-up runs the campaign progression after the
    /// victory/story screens and before the main menu returns, so a won campaign
    /// mission is advanced here, while the match result is still available
    /// ([`crate::campaign`]).
    pub fn leave_local_game(&mut self) {
        self.advance_campaign_after_victory();
        self.local = None;
        // M-AI (F1): release the drivers of the finished match (an adapter may hold
        // threads/connections — `PlayerDriver::shutdown`, `ai-plugin-design.md` §4.1).
        self.driver_host.shutdown_all();
        self.close_build_menu();
        self.close_build_site();
        self.close_research_menu();
        self.close_unit_menu();
        self.close_help();
        self.hud.clear();
        // The persistent unit sound belongs to the finished match
        // (`SoundManager::FreeAllSamples`, `sound_manager.cpp:613-628`); the next
        // `present_combat_audio` stops the loop voice.
        self.unit_sfx.reset();
        self.unit_loop = None;
        self.unit_loop_restart = false;
    }
    /// `GameManager_TeamTurnTurnBased` round entry: the deterministic round
    /// cursor is reset and the machine advances to the first playing team — both
    /// inside the facade ([`max_core::universe::GameUniverse::begin_local_round`]).
    /// The application only sets the [`LocalPhase`] and consumes the notices.
    pub(crate) fn local_begin_round(&mut self) {
        {
            let mut local = self.local.take().expect("local game must exist");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }
        self.universe.begin_local_round();
        self.local_next_team(true);
    }
    /// Round entry of a **loaded** match — `GAME_STATE_10_LOAD_GAME`
    /// (`game_manager.cpp:458-480`).
    ///
    /// The facade resumes at the saved `active_turn_team` and skips the economy of
    /// that team ([`max_core::universe::GameUniverse::resume_local_round`]): it was
    /// already applied before the save. C++ starts exactly one team here and breaks
    /// out of the turn loop (`:476-480`), so the application does not run the round
    /// machine beyond that first notice.
    ///
    /// If the saved active slot is not a playing team any more (a team
    /// `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`, or a slot after the last playing
    /// one), C++ never enters the loop body and the game loop falls through; a local
    /// match in the port cannot exit that way, so it falls back to the normal round
    /// entry — the only path that can make progress (economy applied once, there is
    /// no saved turn to duplicate).
    pub(crate) fn local_resume_round(&mut self) {
        {
            let mut local = self.local.take().expect("local game must exist");
            local.phase = LocalPhase::Advancing;
            self.local = Some(local);
        }
        if !self.universe.resume_local_round() {
            self.universe.begin_local_round();
        }
        // `GameManager_UpdateGui` skips `GameManager_ProgressBuildState` for
        // `GAME_STATE_10_LOAD_GAME` (`game_manager.cpp:2450`), so the loaded turn
        // has no `GameManager_ReportNewUnitsMessage` window.
        self.local_next_team(false);
    }
    /// Consumes [`max_core::universe::GameEvent::Turn`] notices until a team has to
    /// act (a human turn or a computer turn) or the match is over.
    ///
    /// The deterministic transitions are performed by the facade
    /// (`GameUniverse::end_local_turn` / `begin_local_round`); this layer only
    /// reacts to the notices: the hot-seat «Begin turn» window, the autosave, the
    /// HUD log, the camera focus, the turn timer and [`LocalPhase`].
    ///
    /// The two values the UI needs *before* the step (`previous_player_team`,
    /// `WinLoss_Status`) are peeked by the facade and carried in
    /// [`max_core::universe::TurnNotice`] — in C++ `GameLoop` evaluates
    /// `WinLoss_Status` before `GameManager_TeamTurnFinish`, and
    /// `GameManager_UpdateGui` compares `GameManager_PlayerTeam` before switching
    /// it to the new human team (`local.rs:790-804` before the move).
    ///
    /// The cursor is the dedicated [`App::turn_events`] position in the shared
    /// event buffer (owner decision 6): draining turn notices does not consume the
    /// combat sounds of the other cursor.
    pub(crate) fn local_next_team(&mut self, announce: bool) {
        if self.local.is_none() {
            return;
        }

        // Separate field borrows: the cursor and the facade are disjoint fields.
        let events = self.turn_events.drain(&mut self.universe);

        for event in events {
            let GameEvent::Turn(notice) = event else {
                // Stage A: the local match still reads its UI reports from the
                // state (`local_finish_round`); other stream events have no
                // application-side consumer here.
                continue;
            };

            match notice.event {
                TurnEvent::Human(team) => {
                    self.local_start_human_turn(team, notice.previous_player_team, announce);
                    return;
                }
                TurnEvent::Computer(team) => {
                    self.local_start_ai_turn(team);
                    return;
                }
                TurnEvent::Driver(team) => {
                    self.local_start_driver_turn(team);
                    return;
                }
                TurnEvent::RoundClosed => self.local_finish_round(),
                TurnEvent::GameOver => {
                    // `GameOver` is only reported by the closing step, so the
                    // pre-step status is the one C++ passes to the screen.
                    let status = notice
                        .status
                        .unwrap_or_else(|| self.state_ref().evaluate_status());
                    self.local_game_over(status);
                    return;
                }
            }
        }
    }
    /// Closes `team`'s turn through the facade and consumes the resulting notices.
    ///
    /// The whole transition — `06` (immediately), `enter_end_turn`, the team-turn
    /// machine and the next-turn entry — is one facade operation
    /// ([`max_core::universe::GameUniverse::end_local_turn_with`]); `next_team` is not
    /// called from the application any more (stage-A task §6 item 3).
    ///
    /// `check_production` is the forced flag of `GameManager_RefreshOrders(team,
    /// check_production)` (`game_manager.cpp:838-891`): `false` on the human's End
    /// Turn — a complex with a negative balance **interrupts** the transfer, the
    /// factories are stopped, the WARN is shown and the turn stays open; `true` for
    /// the turn timer and the computer/driver closes, which pass the turn through a
    /// deficit exactly like the oracle's `GameManager_RequestMenuExit` and the AI
    /// `> 120` retry.
    ///
    /// Returns `true` when the turn was transferred (or the match ended), `false`
    /// when the shortage interrupted it.
    ///
    /// P4 profiling: `GameManager_TeamTurnFinish` runs inside the facade, so the
    /// `finish_turn` scope covers the whole facade transition. The peek that only
    /// the closing step is measured is exact: `upcoming_team()` does not change
    /// before the machine runs (the 06 apply does not move the round cursor).
    pub(crate) fn local_close_turn(&mut self, team: TeamId, check_production: bool) -> bool {
        let closing = self.state_ref().upcoming_team().is_none();
        let turn_counter = self.state_ref().turn_counter();
        let _profile = closing.then(|| crate::profile::finish_turn_scope(turn_counter));

        // `GameManager_GuiSwitchTeam` (`game_manager.cpp:5220-5240`), called by
        // `GameManager_TeamTurnTurnBased` after the human turn (`:492`): the view is
        // stored per team, so a hot-seat player returns to the same place. A single
        // human never reads it back — the camera simply stays where the player left it,
        // exactly like C++ (a normal turn start does not call `UpdatePanelButtons`).
        if self
            .local
            .as_ref()
            .is_some_and(|local| local.human_teams.contains(&team))
        {
            let center = self.viewport.center();
            let selected = self.hud.selected;

            if let Some(local) = self.local.as_mut() {
                local.remember_camera(team, center);
                local.remember_selection(team, selected);
            }
        }

        // `GameManager_TurnTimerValue == 0` at the close: the turn limit is off
        // (`settings["timer"] == 0`) or the clock has run out. It is the one clock
        // fact the simulation reads (`GroundPath::Execute`, `groundpath.cpp:415-423`):
        // at a blocked route cell a unit re-routes while the clock runs and drops the
        // route once it is zero.
        let timer_zero = self
            .local
            .as_ref()
            .is_some_and(|local| local.setup.timer == 0 || local.timer_left <= 0.0);

        let close = self
            .universe
            .end_local_turn_with(team, timer_zero, check_production);

        if let max_core::universe::LocalTurnClose::Interrupted { message } = &close {
            // `ProductionManager::DrawResourceMessage` (`production_manager.cpp:792-804`):
            // «Adjustments made: …» over the map — the white WARN over the red tint
            // (`MESSAGE_BOX_WARNING`), the same style as the turn-start shortage.
            if let Some(message) = message {
                self.hud.push_log(message.replace('\n', " "));
                self.hud
                    .set_notice(message.clone(), crate::hud::NoticeKind::ProductionShortage);
            }

            return false;
        }

        self.local_next_team(true);

        true
    }
    /// Reports the production/research events of the team turn start —
    /// `GameManager_ReportNewUnitsMessage` (`game_manager.cpp:8103-8181`) and
    /// `ResearchMenu_NewTurn` (`ProgressBuildState`). Only the local player's
    /// events are reported, so the journal is not flooded with foreign factories.
    ///
    /// `announce` — the `GameManager_ProgressBuildState` step ran for this turn
    /// (it is skipped for `GAME_STATE_10_LOAD_GAME`); when it did, the original
    /// shows the «Begin turn N.» window over the map, even with no production.
    pub(crate) fn report_turn_start_events(&mut self, team: TeamId, announce: bool) {
        let player = self.state_ref().player_team();
        let mut production = self.universe.take_production_events();
        let mut research = self.universe.take_research_events();

        // `GameUniverse::tick` moves the state's production/research reports into the
        // shared event buffer after the rules phase. A turn close that waits for the
        // closing team's movement runs `start_team_turn` **inside** that tick, so its
        // reports are already on the bus when the application reports the new team:
        // the state lists are empty in that path. Merge the dedicated cursor (owner
        // decision 6) so a tick-driven turn start reports exactly like a close that
        // ran between ticks (`production.qa` — the finished Training Hall / Infantry).
        for event in self.turn_report_events.drain(&mut self.universe) {
            match event {
                GameEvent::Production(event) => production.push(event),
                GameEvent::Research(event) => research.push(event),
                _ => {}
            }
        }

        if team != player {
            // Foreign team's economy: drop the reports (C++ messages only for the
            // local player), the state has already advanced.
            return;
        }

        if announce {
            // `GameManager_ReportNewUnitsMessage`: the modeless `MESSAGE_BOX_INFO`
            // window at the top of the map area (`MessageManager_DrawMessage`).
            let message = new_units_message(self.state_ref().turn_counter(), &production);
            // `save_to_log = true` (`game_manager.cpp:8180`): the same text also
            // lands in the team message log.
            self.hud.push_log(message.replace('\n', " "));
            self.hud
                .set_notice(message, crate::hud::NoticeKind::UnitBuilt);

            // The announcement is voiced only when a reported unit has a build time
            // above one turn (`flag`, `game_manager.cpp:8116-8118`): `V_M215..V_F217`
            // for a single unit (`:8158-8164`), `V_M206..V_F207` for several
            // (`:8166-8172`). Without such a unit the oracle stays silent.
            if let Some(voice) = turn_announcement_voice(self.state_ref(), player, &production) {
                self.play_sfx(voice);
            }
        }

        // The first shortage of the turn also goes to the top message window as a
        // `MESSAGE_BOX_WARNING` (white text on the red tint, `MESSAGE_BOX_WARNING`,
        // `message_manager.cpp:50-54`): it names exactly what is missing for the
        // disabled building/construction.
        let mut warning: Option<String> = None;

        for event in &production {
            let name = crate::buildmenu::unit_name(event.unit_type);

            let shortage = match event.kind {
                max_core::ProductionEventKind::Spawned => {
                    self.hud.push_log(format!("{name} ready"));
                    None
                }
                max_core::ProductionEventKind::BuildingDone => {
                    self.hud.push_log(format!("{name} built"));
                    None
                }
                max_core::ProductionEventKind::PausedNoMaterials
                | max_core::ProductionEventKind::PausedNoResources => {
                    self.hud
                        .push_log("Production paused: not enough raw materials");
                    Some("raw materials")
                }
                max_core::ProductionEventKind::PausedNoPower => {
                    self.hud.push_log("Production paused: not enough power");
                    Some("power")
                }
                max_core::ProductionEventKind::PausedNoFuel => {
                    self.hud.push_log("Production paused: not enough fuel");
                    Some("fuel")
                }
                max_core::ProductionEventKind::PausedNoWorkers => {
                    self.hud.push_log("Production paused: not enough workers");
                    Some("workers")
                }
                max_core::ProductionEventKind::PausedNoGold => {
                    self.hud.push_log("Production paused: not enough gold");
                    Some("gold")
                }
                max_core::ProductionEventKind::NoSpawnCell => {
                    self.hud
                        .push_log("Production: no free cell near the factory");
                    None
                }
                max_core::ProductionEventKind::RubbleCleared => {
                    self.hud.push_log("Rubble cleared");
                    None
                }
            };

            if let Some(missing) = shortage {
                // `ComposeIndustryMessage`/`DrawResourceMessage` wording
                // (`_(b441)` + `_(b215)`): what is missing and which building stopped.
                warning.get_or_insert_with(|| {
                    format!("Adjustments made:\nMore {missing} needed, {name} turned off.")
                });
            }
        }

        if let Some(warning) = warning {
            self.hud
                .set_notice(warning, crate::hud::NoticeKind::ProductionShortage);
        }

        for event in research {
            if event.team == player {
                self.hud.push_log(format!(
                    "Research complete: {:?} level {}",
                    event.topic, event.level
                ));
            }
        }
    }
    /// Human team turn start (`GameManager_UpdateGui`, `TEAM_TYPE_PLAYER`): the
    /// timer, the hot-seat «Begin turn» window, the per-team selection and
    /// camera restore, and the HUD log.
    pub(crate) fn local_start_human_turn(
        &mut self,
        team: TeamId,
        previous_player_team: TeamId,
        announce: bool,
    ) {
        let (setup_timer, hot_seat) = self
            .local
            .as_ref()
            .map(|local| (local.setup.timer, local.is_hot_seat()))
            .unwrap_or((0, false));
        let timer_left = if setup_timer == 0 {
            0.0
        } else {
            // C++: `ini_timer_setting == 0 && player is computer → 45`,
            // for a human 0 means "no timer".
            setup_timer as f32
        };

        // `GameManager_UpdateGui`: the «Begin turn» window is shown if
        // the human team changed (`GameManager_PlayerTeam != team`)
        // and there is more than one human (`GameManager_HumanPlayerCount`).
        let notice = (hot_seat && previous_player_team != team).then(|| TurnNotice::new(team));

        {
            let mut local = self.local.take().expect("local game");
            local.phase = LocalPhase::PlayerTurn;
            local.active_team = team;
            local.timer_left = timer_left;
            local.ai_ticks = 0;
            local.ai_window_ticks = 0;
            local.notice = notice;
            self.local = Some(local);
        }

        // `GameManager_GuiSwitchTeam` stores the selection per human team and
        // `GameManager_UpdatePanelButtons` restores it when that team plays again
        // (`game_manager.cpp:5225`, `:3752-3753`). A single human therefore keeps
        // the selected unit across the AI turn; a hot-seat player returns to
        // their own selection, never to the previous player's.
        if previous_player_team != team {
            self.hud.clear_interaction();

            let restored = self
                .local
                .as_ref()
                .and_then(|local| local.selection(team))
                .filter(|selected| {
                    self.state_ref()
                        .unit(*selected)
                        .is_some_and(|unit| unit.hits > 0)
                });

            if let Some(selected) = restored {
                self.select_unit(Some(selected));
            }

            // The power message (`ProductionManager::DrawResourceMessage`)
            // is re-established after the turn change: `clear_interaction`
            // removes `hint` together with the selection.
            if let Some(message) = self.state_ref().industry_message().map(str::to_owned) {
                self.hud
                    .set_notice(message, crate::hud::NoticeKind::ResourceAllocation);
            }
            // The command popup belongs to the previous selection
            // (`GameManager_DeinitPopupButtons` on the turn change).
            self.close_unit_menu();
        }

        // A unit that did not survive the other teams' turns cannot stay
        // selected (the oracle's pointer would be null).
        if self
            .hud
            .selected
            .is_some_and(|selected| self.state_ref().unit(selected).is_none())
        {
            self.select_unit(None);
        }
        // The camera is **not** re-centred on a turn start. C++ calls
        // `GameManager_UpdatePanelButtons` only for `GAME_STATE_10_LOAD_GAME`
        // (`game_manager.cpp:2415-2419`) and, for a human team change, from
        // `GameManager_UpdateGuiControl` (`:2312`) — which restores the team's saved
        // `camera_position` (`:3750`). The previous port called `focus_player()` on
        // every human turn, so the view jumped to the mine at the start of each turn
        // (manual-run defect 1). In hot-seat the incoming player's stored view is
        // restored; a single human keeps the current camera untouched.
        if previous_player_team != team {
            if let Some(center) = self
                .local
                .as_ref()
                .and_then(|local| local.camera_position(team))
            {
                self.viewport.center_on_world(center.0, center.1);
            } else {
                // The first turn of this hot-seat human: C++ restores the team's
                // site-select `camera_position` (`game_manager.cpp:6721-6723`) — for
                // this port the same place is the team's own base
                // (`GameManager_GetFirstRelevantUnit`). Never the previous player's view.
                self.focus_team(team);
            }
        }

        if let Some(notice) = notice {
            self.hud.push_log(crate::hotseat::notice_log_line(&notice));
        } else {
            self.hud.push_log(if hot_seat {
                format!(
                    "Turn {}: {} moves",
                    self.state_ref().turn_counter(),
                    team_name(team)
                )
            } else {
                format!("Turn {}: your move", self.state_ref().turn_counter())
            });
        }

        self.report_turn_start_events(team, announce);
    }
    /// The AI turn window in seconds — `settings["endturn"]`, read live from the
    /// same source as the oracle.
    ///
    /// The oracle reads `ResourceManager_GetSettings()->GetNumericValue("endturn")`
    /// (`game_manager.cpp:894`, `:2470`); that object is the settings file the
    /// `Preferences`/`Options` dialogs edit, so here it is [`Preferences`]
    /// (default 45, `settings.cpp:118`). Two oracle floors apply:
    ///
    /// * real time (`Simultaneous Moves`/`Unknown`) — `GameManager_HandleTurnTimer`
    ///   (`game_manager.cpp:897-905`): at least 15 s while a computer team has not
    ///   finished its turn;
    /// * `Turn Based` — `GameManager_UpdateGui` for `TEAM_TYPE_COMPUTER`
    ///   (`game_manager.cpp:2470-2474`): at least 45 s.
    ///
    /// `None` — the setting is absent (`End Turn: None`, `endturn <= 0`): the
    /// caller must not invent a timer and keeps the oracle
    /// `end_turn_retry_counter` trigger instead (the documented fallback).
    ///
    /// [`Preferences`]: crate::preferences::Preferences
    pub(crate) fn local_endturn_seconds(&self) -> Option<u32> {
        let setting = self.preferences.endturn;

        if setting <= 0 {
            return None;
        }

        let floor = if self.state_ref().play_mode() == PlayMode::TurnBased {
            ENDTURN_TURN_BASED_MIN_SECONDS
        } else {
            ENDTURN_MIN_SECONDS
        };

        Some((setting as u32).max(floor))
    }
    /// Human End Turn: packet `06` (`GameManager_RefreshOrders` →
    /// `Remote_SendNetPacket_06`) and the transition to the next team of the round.
    ///
    /// While the turn-transition window is open (`notice`), the turn is not closed: first
    /// the player confirms «Begin turn» (`DialogMenu::Run` in C++ loops).
    ///
    /// A complex with a negative balance **interrupts** the close
    /// (`game_manager.cpp:854-856`): the factories stop, the WARN is shown, the button
    /// is released (`finished_turn` stays unset) and the player keeps the turn to
    /// reallocate; the next click passes once the balance is covered.
    pub fn local_end_turn(&mut self) {
        self.local_end_turn_with(false);
    }
    /// Human End Turn that always passes the turn — the forced
    /// `GameManager_RefreshOrders(team, true)`.
    ///
    /// The oracle's timer raises `GameManager_RequestMenuExit`, and
    /// `GameManager_ProcessInput` synthesizes the End Turn click with
    /// `check_production = true` (`game_manager.cpp:5033-5064`, `:5393-5413`), so the
    /// shortage does not interrupt the clock: the end-of-turn optimizer still stops
    /// the factories and composes the WARN, but the turn is passed unconditionally.
    ///
    /// The headless harnesses (soak, UAT, frame generators) close the human turn with
    /// this entry for the same reason — no player is there to reallocate a deficit,
    /// and a match driven by them must still make progress (the timer's rule).
    pub fn local_end_turn_forced(&mut self) {
        self.local_end_turn_with(true);
    }
    /// Shared body of the human End Turn entries (`check_production` — see
    /// [`Self::local_close_turn`]).
    fn local_end_turn_with(&mut self, check_production: bool) {
        let Some(local) = self.local.as_ref() else {
            return;
        };

        if local.phase != LocalPhase::PlayerTurn || local.notice.is_some() {
            return;
        }

        let team = local.active_team;

        if let Some(local) = self.local.as_mut() {
            local.phase = LocalPhase::Advancing;
        }

        // `GameManager_RefreshOrders`: the team's turn is over, the phase becomes
        // `GAME_STATE_9_END_TURN` and the machine advances. Both happen inside the
        // facade: `06` is applied immediately (not queued — the simultaneous mode
        // needs a synchronous `finished_turn`), then `enter_end_turn` + the turn
        // machine (stage-A task §6 item 2/3).
        if self.local_close_turn(team, check_production) {
            self.hud.push_log(format!("{} ended turn", team_name(team)));
        } else if let Some(local) = self.local.as_mut() {
            // The shortage interrupted the transfer: the turn is still the player's,
            // and the End Turn button is released because the local `finished_turn`
            // stayed unset (`panels::buttons::end_turn_turn_passed`).
            local.phase = LocalPhase::PlayerTurn;
        }
    }
    /// Confirmation of the M-HS turn-transition window (`DialogMenu`: a click on `OK`,
    /// Enter or Esc). Returns `true` if the window was open.
    ///
    /// After closing, the real team turn begins: the timer
    /// (`GameManager_UpdateTurnTimer`) starts only now — exactly as in
    /// `GameManager_UpdateGui`, where the window is shown before `IsTurnTimerActive`.
    pub fn local_acknowledge_turn(&mut self) -> bool {
        let Some(local) = self.local.as_mut() else {
            return false;
        };

        if !local.dismiss_notice() {
            return false;
        }

        let team = local.active_team;
        self.hud
            .push_log(format!("{}: begin turn", team_name(team)));
        true
    }
    /// The turn-transition window, if it is open.
    pub fn local_notice(&self) -> Option<&TurnNotice> {
        self.local.as_ref().and_then(|local| local.notice())
    }
    /// Orders/selection are blocked (AI turn, transition, transition window).
    pub fn local_input_blocked(&self) -> bool {
        self.local
            .as_ref()
            .is_some_and(|local| local.input_blocked())
    }
    /// Pause/resume. Returns the new state (`true` — paused).
    pub fn local_toggle_pause(&mut self) -> bool {
        let Some(local) = self.local.as_mut() else {
            return false;
        };
        local.paused = !local.paused;
        let paused = local.paused;
        self.hud.push_log(if paused { "Paused" } else { "Resumed" });
        paused
    }
    /// One frame of the local match: the shared session step with the local clock.
    ///
    /// SDL/UI Stage C1: a local match runs the same `poll input → order → tick →
    /// render` skeleton as the lockstep driver ([`crate::session::session_step`]).
    /// The SDL screen owns the frame around this call (`run_ui` polls the window
    /// input before — menus and the session share one event queue — and draws
    /// after), so the step runs with the headless frame; the order stage is
    /// [`SessionLocal::session_orders`] and the clock is [`Self::local_clock`].
    /// The return value is the local-match report of the clock.
    pub fn local_update(&mut self, dt: f32) -> LocalUpdate {
        match crate::session::session_step(self, dt, &mut crate::session::HeadlessFrame) {
            crate::session::StepOutcome::Continue(update) => update,
            // A headless frame never asks to leave; kept exhaustive for the step.
            crate::session::StepOutcome::Leave => LocalUpdate::default(),
        }
    }
}
