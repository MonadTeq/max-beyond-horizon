//! The local clock: turn timers, AI ticks and the frame update loop.
//!
//! Split from `local` under HR-2.2; behaviour-neutral.

use super::*;

impl App {
    /// The clock of a local session — phase 3 of the shared session step.
    ///
    /// `dt` — seconds since the last frame (the turn timer and the visible unit movement).
    /// Simulation determinism does not depend on `dt`: ticks go one per frame,
    /// as in `GameManager_ProcessTick`.
    ///
    /// While the turn-transition window is open (M-HS), the simulation does not tick (in C++
    /// the loop sits in `DialogMenu::Run()`), but the visual route of the already moved units
    /// finishes — otherwise movement would break on the turn change.
    pub(crate) fn local_clock(&mut self, dt: f32) -> LocalUpdate {
        let mut update = LocalUpdate::default();

        let Some(local) = self.local.as_ref() else {
            return update;
        };
        // `OptionsMenu::Run` in C++ blocks the game loop: while the `Preferences`
        // dialog is open, the simulation and the turn timer are stopped.
        if self.preferences_dialog.is_some() {
            return update;
        }
        let paused = local.paused;
        let phase = local.phase;
        let notice_open = local.notice.is_some();

        if paused {
            return update;
        }
        if phase == LocalPhase::Finished || notice_open {
            self.update_visual_units(dt);
            return update;
        }
        // P4: frame time of the local match (`MAX_TICK_PROFILE=1`). `dt` does not
        // affect the simulation — still one tick per frame.
        let _profile = crate::profile::local_update_scope();

        // Edge camera scrolling (`Preferences`: `click_scroll`/`quick_scroll`)
        // goes in the same frame as the game: `GameManager_ProcessInput` →
        // `GameManager_ScrollMainMapView`.
        self.update_scroll(dt);

        match phase {
            LocalPhase::PlayerTurn => {
                // One simulation step through the single application clock
                // (`App::tick`): the facade tick, the combat sounds of this tick
                // (`UnitInfo::PrepareFire`/`StartExplosion`) and the
                // `AutoSelectNext` hook are shared with the network loop (SDL/UI
                // Stage B, B3 — no inline duplicate of the tick sequence).
                let _report = self.tick();
                self.follow_selected_unit();
                self.update_visual_units(dt);
                update.ticked = true;

                let timer = self
                    .local
                    .as_ref()
                    .map(|local| local.setup.timer)
                    .unwrap_or(0);
                if timer > 0 {
                    // `GameManager_DrawTurnTimer` (`game_manager.cpp:2195-2205`):
                    // `V_M272` at 20 s (only when the setting gives more than 20 s)
                    // and `V_M275` for the low-timer line; the countdown is the
                    // local `timer_left` clock.
                    const TIMER_WARNING_SECONDS: f32 = 20.0;

                    let mut warning = false;
                    let mut expired = false;

                    if let Some(local) = self.local.as_mut() {
                        let before = local.timer_left;
                        local.timer_left -= dt.max(0.0);
                        warning = before > TIMER_WARNING_SECONDS
                            && local.timer_left <= TIMER_WARNING_SECONDS;
                        expired = local.timer_left <= 0.0;
                    }

                    if warning {
                        self.play_sfx(crate::sfx::Sfx::TimerWarning);
                    }

                    if expired {
                        self.play_sfx(crate::sfx::Sfx::TimerExpired);
                        self.hud.push_log("Turn timer expired");
                        // `GameManager_RequestMenuExit` → `RefreshOrders(team, true)`:
                        // the timer passes the turn through a shortage unconditionally.
                        self.local_end_turn_forced();
                        update.turn_closed = true;
                    }
                }
            }
            LocalPhase::AiTurn(team) => {
                // M-AI (F1): a slot led by an external driver has its own frame —
                // orders from the driver, then the same tick and turn close.
                if self.driver_host.has_driver(team) {
                    return self.local_driver_clock(team, dt);
                }

                // The same `App::tick` clock as the human turn (B3).
                let _report = self.tick();
                self.follow_selected_unit();
                self.update_visual_units(dt);
                update.ticked = true;

                let timed_out = {
                    let local = self.local.as_ref().expect("local game");
                    local.ai_ticks + 1 >= LOCAL_AI_TICK_LIMIT
                };

                // The end-of-turn rule, 1:1 with the oracle:
                //
                // * Turn Based — the AI closes its own turn:
                //   `AiPlayer::CheckEndTurn` ticks `end_turn_retry_counter`
                //   (`GameState::tick` → `ai_check_end_turn`) and at `> 120`
                //   `GameManager_RefreshOrders` sets `finished_turn`
                //   (`aiplayer.cpp:2838-2848`). The timer (`max(endturn, 45)`) is
                //   displayed but never expires first: 121 ticks ≈ 2 s at the
                //   60 Hz step, far below 45 s.
                // * real time (`Simultaneous Moves`/`Unknown`) — the same
                //   `CheckEndTurn` does **not** close the turn: `RefreshOrders`
                //   runs only for `PLAY_MODE_TURN_BASED`, `GAME_STATE_9_END_TURN`
                //   or the demo (`aiplayer.cpp:2843-2848`), so the AI acts until
                //   the `settings["endturn"]` timer expires
                //   (`GameManager_HandleTurnTimer`, `game_manager.cpp:893-916`;
                //   min 15 s, default 45 s).
                // * no setting (`End Turn: None`, `endturn <= 0`) — the counter
                //   stays the **fallback** trigger in both modes.
                let play_mode = self.state_ref().play_mode();
                // The window was frozen at the turn start (`ai_window_ticks`), the
                // moment the oracle reads `settings["endturn"]`; `0` — no setting.
                let (ticks_done, window_ticks) = {
                    let local = self.local.as_ref().expect("local game");
                    (local.ai_ticks, local.ai_window_ticks)
                };
                let timer_armed = window_ticks > 0;
                // One `local_update` call is one simulation step (`dt = 1/60` in
                // the window, one step per QA frame): the window is measured in
                // ticks so that both clocks agree — `seconds × 60` ticks.
                let timer_expired = timer_armed && ticks_done + 1 >= window_ticks;

                let counter_finished = self
                    .state_ref()
                    .ai()
                    .players
                    .get(team.0 as usize)
                    .map(|player| player.end_turn_retry_counter > 120)
                    .unwrap_or(true)
                    || self.state_ref().teams()[team.0 as usize].finished_turn;

                let finished = if play_mode == PlayMode::TurnBased || !timer_armed {
                    // Turn Based: the oracle trigger; no setting: the fallback.
                    counter_finished
                } else {
                    // Real time with the setting: the timer is the only trigger.
                    timer_expired
                };

                if let Some(local) = self.local.as_mut() {
                    local.ai_ticks += 1;
                    // `GameManager_SyncTurnTimer` (`game_manager.cpp:5033-5063`):
                    // `GameManager_TurnTimerValue` decreases by whole seconds. The
                    // panel value is derived from the frozen tick budget, so the
                    // QA driver (one tick per frame, `dt = 0`) and the fixed-step
                    // window show the same clock.
                    local.timer_left = if timer_armed {
                        window_ticks.saturating_sub(local.ai_ticks) as f32 / SIMULATION_HZ as f32
                    } else {
                        0.0
                    };
                }

                if finished && timer_armed && play_mode != PlayMode::TurnBased {
                    tracing::debug!(
                        "AI turn closed by the endturn timer: team={team:?} ticks={} window={}",
                        ticks_done + 1,
                        window_ticks,
                    );
                }

                if timed_out {
                    self.hud.push_log(format!(
                        "{}: force end turn ({} ticks)",
                        team_name(team),
                        LOCAL_AI_TICK_LIMIT
                    ));
                    // Diagnostics of a "hung" turn: `orders_pending`/
                    // `tasks_pending` explain why `Ai_CheckEndTurn` was not
                    // called (a projectile/explosion in `Destroy`, a moving unit).
                    tracing::warn!(
                        "AI turn timeout: team={team:?} orders_pending={} \
                         tasks_pending={} counter={} finished_turn={}",
                        self.state_ref().orders_pending(),
                        self.state_ref().ai().players[team.0 as usize].tasks_pending,
                        self.state_ref().ai().players[team.0 as usize].end_turn_retry_counter,
                        self.state_ref().teams()[team.0 as usize].finished_turn,
                    );
                }

                if finished || timed_out {
                    update.turn_closed = true;

                    if let Some(local) = self.local.as_mut() {
                        local.phase = LocalPhase::Advancing;
                    }

                    // `GameManager_RefreshOrders` for the AI turn: `06` immediately,
                    // `GAME_STATE_9_END_TURN` and the machine — all inside the
                    // facade (same path as the human End Turn, stage-A task §6 item 3).
                    // A computer team never holds a shortage: its close is the forced
                    // `RefreshOrders(team, true)` (`aiplayer.cpp:2845-2848`).
                    self.local_close_turn(team, true);

                    let started_ai = matches!(
                        self.local.as_ref().map(|local| local.phase),
                        Some(LocalPhase::AiTurn(_))
                    );
                    update.ai_started = started_ai;
                }
            }
            LocalPhase::Advancing => {
                // The turn close (`max_core::ClosingTurn`): while the closing team's
                // units still walk, the simulation keeps ticking — the oracle's
                // `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
                // (`game_manager.cpp:488-490`). The movement budget already paces the
                // route in every phase (4-5 pixels per pass), so the walk is drawn
                // pixel by pixel and the team-turn machine advances the turn on the
                // tick the walk ends.
                if self.universe.turn_close_pending() {
                    let _report = self.tick();
                    update.ticked = true;
                }
                // The visual route also runs in the transition phase between
                // teams, until the turn-transition window opens.
                self.update_visual_units(dt);
                // A pure consumer in stage A: the machine has already run inside
                // the facade, so this only applies notices that are still unread.
                self.local_next_team(true);
                update.ai_started = matches!(
                    self.local.as_ref().map(|local| local.phase),
                    Some(LocalPhase::AiTurn(_))
                );
            }
            LocalPhase::Finished => {}
        }

        update.finished = self
            .local
            .as_ref()
            .is_some_and(|local| local.phase == LocalPhase::Finished);
        update
    }
}
