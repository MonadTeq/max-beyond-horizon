//! Network frame sinks of the window and the UI session.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// Status line of the confirmed start screen while the peers' packet 12 is pending.
///
/// The phase stays on this screen until every playing team's landing record is in
/// (`net/landing.rs`), so the player sees why the match has not started yet.
const MISSION_SETUP_WAITING_STATUS: &str = "Waiting for the other players' landing sites...";

/// SDL3 window: library frame → texture → screen.
#[cfg(feature = "sdl")]
pub(crate) struct WindowSink {
    pub(crate) window: max_render::SdlWindow,
}

#[cfg(feature = "sdl")]
impl max_app::session::SessionFrame<NetworkDispatcher> for WindowSink {
    /// The window-only sink has no input: `--connect --sdl` without the HUD.
    fn poll_input(&mut self, _app: &mut App<NetworkDispatcher>, _dt: f32) -> bool {
        true
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        app.update_visual_units(1.0 / 60.0);
        let buffer = app.render_frame();
        // One drawn frame of the press feedback: this sink bypasses `Screen::render`.
        app.advance_button_press();

        // Presentation only: a hidden window is not drawn, the lockstep loop
        // keeps running (barriers/timers are not tied to focus).
        if self.window.should_present() {
            self.window
                .set_bloom_regions(bloom_regions_for_session(app));
            if let Err(error) = self.window.present(&buffer) {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        // One Tracy frame per drawn loop iteration (no-op without `profile-tracy`).
        tracy_frame!();

        self.window.poll()
    }
}

/// Session frames: input (mouse/keys) → HUD, map + HUD → window.
///
/// The two hooks are the phases of the shared session step (SDL/UI Stage C1):
/// [`max_app::session::SessionFrame::poll_input`] and
/// [`max_app::session::SessionFrame::render`], run by `net::run_game_loop` around the one
/// tick. Input is handled by [`handle_session_input`]: a click on an own unit —
/// selection (a repeated click opens its menu), LMB on a cell — a move order
/// (packet 38), a click on an enemy — attack (08), RMB — select/inspect or cancel
/// the order modes, the buttons End Turn/Menu. The session channel decides what
/// happens to the orders (SDL/UI Stage C2): the network loop collects them itself
/// (`net::flush_hud_orders`) — no `online` flag is passed.
///
/// The window shows the game frame itself: there is no in-window menu bar, and
/// the `Setup` dialog's video rows belong to the menu client, so a session only
/// forwards input to the HUD.
#[cfg(feature = "sdl")]
pub(crate) struct UiSessionSink<'a> {
    /// Window and HD layers; presentation only.
    pub(crate) presentation: &'a mut WindowPresentation,
    pub(crate) screen: Screen,
    pub(crate) buffer: max_render::buffer::RgbaBuffer,
    pub(crate) status: String,
    pub(crate) game_id: String,
    /// Where to connect: the lobby screen is replaced by the session screen on
    /// the first match frame.
    pub(crate) request: SessionRequest,
    /// Menu resources for the `Ready`/lobby frames: the guest waits on the
    /// Multiplayer Setup Menu, not on an empty black window (F4).
    pub(crate) menu: Option<max_app::menu::MenuAssets>,
    /// `.WRL` directory of the lobby screen's planet minimap.
    pub(crate) world_dir: Option<std::path::PathBuf>,
    /// QA layer 2.5: the same event stream that goes to the HUD.
    pub(crate) recorder: Option<&'a mut Recorder>,
    /// `Transition::LeaveSession` is waiting for the panel cover halves to close
    /// (`MenuLandingSequence::ClosePanel`, `menulandingsequence.cpp:141`).
    pub(crate) leaving: bool,
    /// The match's first frame: `GameManager_LandingSequence.OpenPanel()`
    /// (`game_manager.cpp:1953`) runs once, on the frame that starts the session.
    pub(crate) started: bool,
    /// Last pointer position in frame pixels.
    ///
    /// The session keeps its own pointer (the menu loop keeps one too): the
    /// window cursor is rebuilt from it every frame (`update_window_cursor`),
    /// and the HUD is not the owner of the last mouse position.
    pub(crate) mouse: Option<(i32, i32)>,
    /// The start-phase screen that was drawn last.
    ///
    /// The phase advances to `Finished` the moment the player confirms the landing
    /// site, but the match starts only after the peers' packet 12; until then the
    /// confirmed screen is repainted from this copy, so the window neither freezes
    /// nor falls back to a black frame (`SessionFrame::mission_setup_wait_frame`).
    pub(crate) last_stage: Option<max_app::PreGameStage>,
}

#[cfg(feature = "sdl")]
impl UiSessionSink<'_> {
    /// First drawn frame of the match: the lobby screen becomes the session
    /// screen and the panel covers slide apart (`OpenPanel`,
    /// `menulandingsequence.cpp:112`). A barrier wait may open the match before
    /// the first session step, so both paths call this.
    fn begin_match_frame(&mut self, app: &mut App<NetworkDispatcher>) {
        if self.started {
            return;
        }

        self.started = true;
        self.screen = Screen::InSession {
            request: self.request.clone(),
        };
        app.begin_match_landing_sequence();
    }

    /// Remembers the pointer of one event — the source of the window cursor.
    fn track_mouse(&mut self, input: InputEvent) {
        match input {
            InputEvent::MouseMove(x, y)
            | InputEvent::MouseClick(x, y)
            | InputEvent::MouseRelease(x, y)
            | InputEvent::RightClick(x, y) => self.mouse = Some((x, y)),
            InputEvent::Key(_) | InputEvent::MouseWheel(_) => {}
        }
    }

    /// Sets the window cursor from this frame's pointer and HUD state.
    ///
    /// One call per frame, after the input: the oracle sets the cursor while it
    /// processes the input (`GameManager_ProcessInput` → `Cursor_SetCursor`), so
    /// the frame drawn right after a click already shows the new pointer. The
    /// table itself is the menu loop's (`update_window_cursor`).
    fn sync_cursor(&mut self, app: &App<NetworkDispatcher>) {
        update_window_cursor(&mut self.presentation.window, app, &self.screen, self.mouse);
    }

    /// Caches and draws the start-phase screen of this frame.
    ///
    /// `flow.stage` is advanced by the input of this very frame, so the frame that
    /// confirms the landing site already sees `Finished` — a state with no screen of
    /// its own. The picture the player is looking at is the one cached on the previous
    /// frame, and it must stay on screen (with the wait status) until the peers'
    /// packet 12 is in. Drawing the `Finished` stage instead would fill the dark
    /// fallback frame, which is the "black screen right after the landing click".
    fn render_mission_setup(
        &mut self,
        app: &mut App<NetworkDispatcher>,
        flow: &max_app::PreGameFlow,
    ) {
        if matches!(flow.stage, max_app::PreGameStage::Finished) {
            self.draw_wait_screen(app);
            return;
        }

        // Remember the screen the player is looking at: the phase repaints it while
        // it waits for the peers' packet 12. The landing screen owns the planet
        // surface and the `.WRL` atlas, so it is cached only when the stage changes,
        // never per frame.
        let changed = self.last_stage.as_ref().is_none_or(|cached| {
            std::mem::discriminant(cached) != std::mem::discriminant(&flow.stage)
        });
        if changed {
            self.last_stage = Some(flow.stage.clone());
        }

        self.draw_mission_setup(app, &flow.stage, &flow.status, false);
    }

    /// Repaints the confirmed start screen while the peers' packet 12 is pending.
    ///
    /// The cached screen is moved out and back so the wait frame never clones the
    /// planet surface and the `.WRL` atlas. Without a cached screen (a phase plan with
    /// no local screens: no planet data) nothing is presented — the window keeps its
    /// last frame instead of falling back to a dark one.
    fn draw_wait_screen(&mut self, app: &mut App<NetworkDispatcher>) {
        let Some(stage) = self.last_stage.take() else {
            return;
        };

        self.draw_mission_setup(app, &stage, MISSION_SETUP_WAITING_STATUS, true);
        self.last_stage = Some(stage);
    }

    /// Draws and presents one start-phase screen.
    ///
    /// `waiting` is the state after the local screens are confirmed
    /// ([`Self::draw_wait_screen`]): the landing screen keeps its picture and gets the
    /// oracle's wait box (`WAITING_TEXT`, `Remote_SiteSelectMenu`).
    fn draw_mission_setup(
        &mut self,
        app: &mut App<NetworkDispatcher>,
        stage: &max_app::PreGameStage,
        status: &str,
        waiting: bool,
    ) {
        self.presentation.begin_ui_capture();

        match (stage, app.assets()) {
            (max_app::PreGameStage::Mobilize(mobilization), Some(assets)) => {
                mobilization.draw(&mut self.buffer, assets, status, self.mouse);
            }
            (max_app::PreGameStage::Landing(landing), Some(assets)) => match assets.menu.as_ref() {
                Some(menu) => {
                    landing.draw(
                        &mut self.buffer,
                        menu,
                        assets.cursors.as_ref(),
                        assets.chrome.as_ref(),
                        status,
                        self.mouse,
                    );

                    if waiting {
                        landing.draw_wait_message(&mut self.buffer, menu);
                    }
                }
                None => self
                    .buffer
                    .fill(max_render::buffer::Rgba::from_rgb([12, 14, 18])),
            },
            _ => self
                .buffer
                .fill(max_render::buffer::Rgba::from_rgb([12, 14, 18])),
        }

        self.presentation.end_ui_capture();

        let view = ScreenView {
            width: self.buffer.width(),
            height: self.buffer.height(),
            status,
            mouse: self.mouse.map(|(x, y)| max_render::ui::Point::new(x, y)),
            focus: 0,
            app: Some(app),
            missions: None,
        };
        self.presentation
            .render_hd(&self.screen, view, &self.buffer);

        if self.presentation.window.should_present() {
            if let Err(error) = self
                .presentation
                .present(&self.buffer, max_render::BloomRegions::none())
            {
                eprintln!("SDL: {error}");
            }
        }
    }
}

#[cfg(feature = "sdl")]
impl max_app::session::SessionFrame<NetworkDispatcher> for UiSessionSink<'_> {
    fn poll_input(&mut self, app: &mut App<NetworkDispatcher>, _dt: f32) -> bool {
        app.update_visual_units(1.0 / 60.0);
        self.begin_match_frame(app);

        // The panel opening/closing animation (`MenuLandingSequence`) on the fixed
        // 1/60 s frame clock of the network session.
        app.advance_panel_animation(1.0 / 60.0);
        // The arrival zoom of the same `GameManager_GameSetup`
        // (`game_manager.cpp:1909-1927`).
        app.advance_landing_animation(1.0 / 60.0);

        // 1. This frame's input → HUD (selection, orders, buttons).
        if let Some(recorder) = self.recorder.as_deref_mut() {
            recorder.begin_frame();
        }

        let (running, events) = self.presentation.window.poll_input();
        // Auto mode: a resize/fullscreen transition re-picks `S` before the
        // frame of this loop iteration is built (`adaptive-scale.md`).
        self.presentation.sync_auto_scale(app.assets());

        for event in events {
            let input = input_event(event);
            self.track_mouse(input);

            if let Some(recorder) = self.recorder.as_deref_mut() {
                recorder.record(
                    input,
                    RecordContext {
                        in_session: true,
                        text_open: app.hud().chat.is_active(),
                    },
                );
            }

            match handle_session_input(app, input) {
                Transition::None => {}
                Transition::LeaveSession => {
                    // `GameManager_GameLoopCleanup` (`game_manager.cpp:2013`):
                    // the panel covers go back over the interface (with `ICLOS0`)
                    // before the session window is left. A repeated request while the
                    // animation runs is the same leave, not a new one.
                    if !self.leaving && !app.close_panel() {
                        self.leaving = true;
                    }
                }
                Transition::Quit => self.leaving = true,
                Transition::ApplyPreferences(preferences) => {
                    app.set_preferences(*preferences);
                    app.persist_preferences();
                }
                // The video rows belong to the `Setup` dialog of the main menu;
                // an in-session `Preferences` window has no room for them.
                Transition::SetVideo(_) => {}
                // The GPU adapter row is likewise a main-menu `Setup` row.
                Transition::SetGpuAdapter(_) => {}
                Transition::StartSession(_)
                | Transition::StartLocal(_)
                | Transition::StartMission(_)
                | Transition::StoryFinished => {}
            }
        }

        if !running || (self.leaving && !app.panel_closing()) {
            return false;
        }

        // Preferences active in any match (including network):
        // edge scrolling (`click_scroll`/`quick_scroll`) and the camera following
        // the selection (`follow_unit`). Auto-selection (`auto_select`) is enabled
        // in `App::tick`, which the session step runs.
        app.update_scroll(1.0 / 60.0);
        app.follow_selected_unit();
        // The window cursor of this frame, from the pointer and the state the
        // input above produced (`Cursor_SetCursor` runs with the input).
        self.sync_cursor(app);

        true
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        // 2. Frame: map + HUD over it.
        self.status = format!(
            "IN SESSION · {} · tick={} turn={} · LMB select/move · RMB select/cancel · Esc cancel",
            self.game_id,
            app.ticks(),
            app.state_ref().turn_counter()
        );

        let view = ScreenView {
            width: self.buffer.width(),
            height: self.buffer.height(),
            status: &self.status,
            mouse: None,
            focus: 0,
            app: Some(app),
            missions: None,
        };
        // The 1:1 frame is always built: `Screen::render` steps the
        // button-press pulse (its only side effect), which the HD path keeps.
        self.screen.render(&mut self.buffer, view);

        // HD presentation: `640·S × 480·S` from the remaster layers, else the
        // nearest `×S` upscale of the 1:1 frame for the non-session screens.
        self.presentation
            .render_hd(&self.screen, view, &self.buffer);

        // 1.4.2 alt-tab gate: while the window is minimized/occluded the frame
        // is not uploaded, but the network loop keeps ticking — barrier
        // timeouts and turn timers are not affected by focus.
        if self.presentation.window.should_present() {
            let bloom_regions = bloom_regions_for(&self.screen, app);
            let presented = {
                // Network phase probe (`MAX_NET_PROFILE=1`): nested in the render
                // phase, so `render - present` is the drawing cost.
                let _present = max_app::net::perf::phase(max_app::net::perf::Phase::Present);
                self.presentation.present(&self.buffer, bloom_regions)
            };
            if let Err(error) = presented {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        // One Tracy frame per drawn loop iteration of a session: in `--ui` this
        // loop replaces the menu loop above while the match runs
        // (no-op without `profile-tracy`).
        tracy_frame!();

        true
    }

    /// One frame of a match start phase (`CargoMenu` → landing site).
    ///
    /// Input follows the local start phases (`Screen::handle_pregame`,
    /// `ui/pre_game.rs:124-255`): `Enter` confirms `CargoMenu`/the landing point,
    /// the arrows move the landing cursor, a click hits the real buttons. `Esc` is
    /// ignored: a network match has no players screen to return to (the lobby is
    /// already closed), so the only exit is closing the window.
    fn mission_setup_frame(
        &mut self,
        app: &mut App<NetworkDispatcher>,
        flow: &mut max_app::PreGameFlow,
    ) -> bool {
        let (running, events) = self.presentation.window.poll_input();

        // The screen the frame started on: a queued event must never activate the
        // screen that replaced it. One click is a press and a release, and a second
        // press that the window queue delivers in the same frame would otherwise
        // confirm the landing site before the player ever saw it (the landing point
        // is under the `CargoMenu` Done button on the 640x480 frame).
        let screen = flow.stage_label();

        for event in events {
            let input = input_event(event);
            self.track_mouse(input);

            match input {
                InputEvent::MouseClick(x, y) => match &mut flow.stage {
                    max_app::PreGameStage::Mobilize(mobilization) => {
                        if mobilization.handle_click(x, y) == max_app::mobilize::CargoAction::Done {
                            flow.commit_mobilization();
                        }
                    }
                    max_app::PreGameStage::Landing(landing) => {
                        if landing.click(x, y) == max_app::landing::LandingAction::Confirm {
                            flow.commit_landing();
                        }
                    }
                    max_app::PreGameStage::Finished => {}
                },
                InputEvent::Key(Key::Enter) => match &mut flow.stage {
                    max_app::PreGameStage::Mobilize(mobilization) => {
                        if mobilization.handle_key(Key::Enter)
                            == max_app::mobilize::CargoAction::Done
                        {
                            flow.commit_mobilization();
                        }
                    }
                    max_app::PreGameStage::Landing(landing) => {
                        if landing.confirm() == max_app::landing::LandingAction::Confirm {
                            flow.commit_landing();
                        }
                    }
                    max_app::PreGameStage::Finished => {}
                },
                InputEvent::Key(Key::Left) => {
                    if let max_app::PreGameStage::Landing(landing) = &mut flow.stage {
                        landing.step(-1, 0);
                    }
                }
                InputEvent::Key(Key::Right) => {
                    if let max_app::PreGameStage::Landing(landing) = &mut flow.stage {
                        landing.step(1, 0);
                    }
                }
                InputEvent::Key(Key::Up) => {
                    if let max_app::PreGameStage::Landing(landing) = &mut flow.stage {
                        landing.step(0, -1);
                    }
                }
                InputEvent::Key(Key::Down) => {
                    if let max_app::PreGameStage::Landing(landing) = &mut flow.stage {
                        landing.step(0, 1);
                    }
                }
                _ => {}
            }

            // The rest of the queue belongs to the screen this frame started on.
            if flow.stage_label() != screen {
                break;
            }
        }

        self.presentation.sync_auto_scale(app.assets());
        self.render_mission_setup(app, flow);

        running
    }

    /// One frame of the start phase while the peers' packet 12 is still missing.
    ///
    /// The local screens are already confirmed, so there is nothing left to decide —
    /// but the window must not freeze on the landing map until the other player
    /// confirms. The queue is pumped (the window stays closable/movable) and the
    /// confirmed screen is repainted with the wait status, while `run_mission_setup`
    /// polls the transport in its own loop; that is the "hung at the landing site"
    /// fix. The phase logs a liveness line per second, so the two-window playtest can
    /// tell a drawing client from a frozen one.
    fn mission_setup_wait_frame(
        &mut self,
        app: &mut App<NetworkDispatcher>,
        _flow: &max_app::PreGameFlow,
    ) -> bool {
        let (running, events) = self.presentation.window.poll_input();

        for event in events {
            let input = input_event(event);
            self.track_mouse(input);
        }

        if !running {
            return false;
        }

        self.presentation.sync_auto_scale(app.assets());

        // `_flow` is `Finished` here: repaint the screen the player confirmed, not a
        // dark fallback (`draw_wait_screen`).
        self.draw_wait_screen(app);

        true
    }

    /// Victory/defeat frame of a finished network match.
    ///
    /// The session loop has returned, so the result of the round that closed the match
    /// is in the state: this frame paints the same `menu_draw_game_over_screen` table a
    /// local match paints, with this client's own place (1st — a victory, the other
    /// places — a defeat), and stays until `OK`/`Enter`/`Esc` — exactly like the local
    /// `GameOver` screen. Without the menu assets there is nothing to paint.
    fn session_over(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        let Some(menu) = app.assets().and_then(|assets| assets.menu.clone()) else {
            return true;
        };

        let local = app.state_ref().player_team();
        let status = app.state_ref().evaluate_status();
        // `menu_draw_game_over_screen` prints `*_team_name`; a network party has the
        // lobby `team_names` (player names), a hot-seat/local match keeps the
        // canonical `Red Team`/`Green Team` labels of the same table.
        let names: [String; max_app::LOCAL_TEAM_COUNT] = std::array::from_fn(|team| {
            let lobby = &app.match_team_names()[team];

            if lobby.is_empty() {
                max_app::hotseat::team_display_name(max_core::team::TeamId(team as u8)).to_string()
            } else {
                lobby.clone()
            }
        });
        let view = max_app::winloss::ResultView {
            team: local,
            status: &status,
            names: &names,
            // `background_index`: the same deterministic pick a local match uses.
            background: (app.state_ref().turn_counter().max(0) as usize + usize::from(local.0))
                % max_app::winloss::BACKGROUND_COUNT,
        };

        loop {
            let (running, events) = self.presentation.window.poll_input();

            if !running {
                return false;
            }

            for event in events {
                let input = input_event(event);
                self.track_mouse(input);

                match input {
                    InputEvent::Key(Key::Enter) | InputEvent::Key(Key::Escape) => return true,
                    InputEvent::MouseClick(x, y) if max_app::winloss::ok_at(x, y) => return true,
                    _ => {}
                }
            }

            self.presentation.sync_auto_scale(app.assets());
            self.presentation.begin_ui_capture();
            max_app::winloss::draw_result(&mut self.buffer, &menu, app.state_ref(), &view);
            self.presentation.end_ui_capture();

            let frame_view = ScreenView {
                width: self.buffer.width(),
                height: self.buffer.height(),
                status: "Game over - Enter/Esc returns to the menu",
                mouse: self.mouse.map(|(x, y)| max_render::ui::Point::new(x, y)),
                focus: 0,
                app: Some(app),
                missions: None,
            };
            self.presentation
                .render_hd(&self.screen, frame_view, &self.buffer);

            if self.presentation.window.should_present() {
                if let Err(error) = self
                    .presentation
                    .present(&self.buffer, max_render::BloomRegions::none())
                {
                    eprintln!("SDL: {error}");
                    return false;
                }
            }

            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }

    /// Presentation while the lockstep driver waits at a barrier (F3).
    ///
    /// The window keeps its message queue running and its presentation clock
    /// advances, so the panel-open animation finishes and the HUD is drawn while
    /// the remote team plays. Input is **not** fed to the HUD: the barrier owns
    /// the turn and an order must not be queued for one that has already been
    /// closed. `false` — the window is gone.
    fn wait_frame(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        app.update_visual_units(1.0 / 60.0);
        self.begin_match_frame(app);
        app.advance_panel_animation(1.0 / 60.0);
        app.advance_landing_animation(1.0 / 60.0);

        let (running, events) = self.presentation.window.poll_input();
        // The pointer still moves while the remote team plays, and the cursor is
        // rebuilt from it on the frame below; the events themselves are not fed
        // to the HUD (the barrier owns the turn).
        for event in events {
            let input = input_event(event);
            self.track_mouse(input);
        }
        self.presentation.sync_auto_scale(app.assets());

        if !running {
            return false;
        }

        // A barrier frame is a frame of the session too: it keeps the cursor in
        // step with the pointer while the remote team plays.
        self.sync_cursor(app);

        self.render(app)
    }

    /// Lobby/connection status over the window, before the first match frame.
    ///
    /// A guest that pressed `Ready` stays on the Multiplayer Setup Menu: the
    /// party screen with the same jars and settings stays visible and the status
    /// line carries the lobby phase and the remaining time (F4/F5). Without a
    /// parsed menu form (a Horizon session, a first-connection retry) the
    /// historical dark frame with the status line remains the fallback.
    fn join_status(&mut self, message: &str) -> bool {
        self.status = message.to_string();

        // The lobby loop is not the menu loop: pump the window queue here, or the
        // window looks frozen (and cannot be closed) while it waits for packet 34.
        let (running, _events) = self.presentation.window.poll_input();
        if !running {
            return false;
        }
        self.presentation.sync_auto_scale(None);

        let lobby = match &mut self.screen {
            Screen::NetworkMenu(form) => {
                // The status line of a waiting lobby is not the port's optional
                // `--debug-text` chrome: the owner requires it on screen (F4/F5),
                // so it is drawn below unconditionally.
                form.status.clear();
                self.menu.as_ref().map(|menu| (form, menu))
            }
            _ => None,
        };

        self.presentation.begin_ui_capture();

        if let Some((form, menu)) = lobby {
            max_app::networkmenu::draw_network_menu(
                &mut self.buffer,
                menu,
                form,
                self.world_dir.as_deref(),
                "",
            );

            let font = max_render::text::GnwFontId::Font5.font();
            let text = max_app::menu::truncate_to_width(
                &max_app::menu::clean_status(&self.status),
                max_app::networkmenu::STATUS.width,
                font,
            );
            max_render::text::draw_text_gnw(
                &mut self.buffer,
                max_app::networkmenu::STATUS.ulx,
                max_app::networkmenu::STATUS.uly,
                font,
                &text,
                menu.palette.rgba(max_app::menu::GREEN),
            );
        } else {
            // No match yet — the menu application type (default dispatcher).
            let view: ScreenView<'_> = ScreenView {
                width: self.buffer.width(),
                height: self.buffer.height(),
                status: &self.status,
                mouse: None,
                focus: 0,
                app: None,
                missions: None,
            };
            self.screen.render(&mut self.buffer, view);
        }

        self.presentation.end_ui_capture();

        let view: ScreenView<'_> = ScreenView {
            width: self.buffer.width(),
            height: self.buffer.height(),
            status: &self.status,
            mouse: None,
            focus: 0,
            app: None,
            missions: None,
        };
        self.presentation
            .render_hd(&self.screen, view, &self.buffer);

        if self.presentation.window.should_present() {
            if let Err(error) = self
                .presentation
                .present(&self.buffer, max_render::BloomRegions::none())
            {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        true
    }
}
