//! The runner session model: frames, ticks, saves and the event pump.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// Prepares the application with real assets (`MAX.RES`, `PATCHES.RES`).
    pub fn new(config: QaConfig) -> Result<Self, String> {
        std::fs::create_dir_all(&config.out_dir)
            .map_err(|error| format!("каталог {}: {error}", config.out_dir.display()))?;

        let app_config = qa_app_config(&config);
        let mut app = App::new(app_config);
        app.init_assets()
            .map_err(|error| format!("ассеты: {error:#}"))?;

        let mut ctx = UiContext::new(640, 480);
        ctx.player_name = "Commander".to_string();
        // Headless captures have no SDL hardware cursor: the frame carries the
        // software copy (`Cursor_RenderToBuffer`), so the QA goldens show it.
        ctx.frame_cursor = true;
        // The QA driver is transport-free: the packet-28 discovery round is
        // disabled (port 0) and the join list is the deterministic fixture roster,
        // so a host running on the developer machine cannot change a golden frame
        // or a script assertion.
        ctx.discovery_port = 0;
        ctx.fixture_hosts = crate::qa::fixture_hosts();
        // The offline driver does not bind the live host lobby either: a host on
        // the developer machine must not change a golden frame or a script
        // assertion, and the host screen keeps the pure party form
        // (`UiContext::live_transport`).
        ctx.live_transport = false;
        // Golden 1:1: the headless driver has no window, so the presentation is
        // pinned explicitly to pixel-perfect (`S = 1`) instead of the HD launch
        // default. The Setup dialog screenshots (`preferences.qa`) therefore keep
        // the 640×480 / AA-off presentation they were captured with.
        ctx.video = VideoChoice::new_target(TargetResolution::R640x480, AaMode::Off);
        // `Settings`: the player name in Preferences — the same that the scenario sees
        // (`App` and `ctx` must match, otherwise the setup form takes
        // `player_name` from the defaults and the frames change).
        ctx.preferences.player_name = "Commander".to_string();
        // `Load Hot Seat Game`: the window reads `save<slot>.hot` from
        // `FilePathGamePref` (`App::save_dir`, here the QA output directory).
        ctx.save_dir = app.save_dir();
        ctx.world_dir = config.data_dir.clone();
        ctx.intro_mve_path = app.assets().and_then(|assets| assets.intro_mve.clone());
        // Campaign stage 2: the mission list comes from `PATCHES.RES`; mission files
        // are the game data of `--data-dir` (not the QA save directory).
        ctx.missions = app.assets().map(|assets| {
            Arc::new(MissionRegistry::from_archive(
                &assets.patches_res,
                &config.data_dir,
            ))
        });
        // Campaign stage 3a: the victory wrap-up bounds the progression by the size
        // of the campaign mission list (`MissionManager::GetMissions(...).size()`).
        if let Some(registry) = &ctx.missions {
            app.set_campaign_mission_count(
                registry
                    .missions(max_core::victory::MissionCategory::Campaign)
                    .len(),
            );
        }
        ctx.status = String::new();

        Ok(Self {
            app,
            ctx,
            screen: Screen::MainMenu,
            config,
            buffer: RgbaBuffer::new(640, 480),
            log: String::new(),
            shots: Vec::new(),
            frames: 0,
            detail: None,
            last_end_turn_frames: 0,
            burst_serial: 0,
            active_mission: None,
            story_next: None,
            ai_observation: None,
        })
    }
    /// Application (for tests and diagnostics).
    pub fn app(&self) -> &App {
        &self.app
    }
    /// Current screen.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }
    /// Recorded frames.
    pub fn shots(&self) -> &[PathBuf] {
        &self.shots
    }
    /// Game loop frames run.
    pub fn frames(&self) -> usize {
        self.frames
    }
    /// Sends one input event.
    ///
    /// A `MouseClick` is a **complete** click for the driver: the press feedback is
    /// released right after it, so the next `shot` captures the up picture and the
    /// activation window is only the release event itself (manual-run defect 4). The
    /// matching `MouseRelease` is delivered to the screen as well — the live client
    /// gets it from SDL, and the original chrome acts on `MOUSE_RELEASE_LEFT` for the
    /// zoom buttons (`game_manager.cpp:6645-6679`).
    pub(crate) fn send(&mut self, event: InputEvent) -> Result<Flow, String> {
        let result = self.send_inner(event);

        if let InputEvent::MouseClick(x, y) = event {
            self.app.release_button_press();

            if matches!(self.send_inner(InputEvent::MouseRelease(x, y))?, Flow::Exit) {
                return Ok(Flow::Exit);
            }
        }

        result
    }
    /// Starts a local match from the start-phase result.
    ///
    /// Determinism of the QA/golden lane: a live "Start" draws a fresh match seed
    /// (`owner-bugs-2026-12-07.md` §3), so the headless driver pins the historical
    /// seed 0 the scenario bank and the golden frames were recorded with.
    pub(crate) fn start_local(&mut self, setup: Box<LocalSetup>) -> Result<Flow, String> {
        let mut setup = setup;
        setup.seed = 0;
        let all_ai = setup.qa_all_ai;
        self.app
            .start_local_game(&setup)
            .map_err(|error| format!("start_local_game: {error}"))?;

        if all_ai {
            // The driver trace starts before the first round so no early order is
            // lost. The observation baseline is created lazily by the first
            // `snapshot`/`ai_rounds`, after any QA fixture spawns.
            self.app.enable_qa_driver_trace();
        }

        self.screen = Screen::InSession {
            request: SessionRequest { endpoint: None },
        };
        self.ctx.status = String::new();

        Ok(Flow::Continue)
    }
    /// Sends an event to the current screen and executes the transition.
    pub(crate) fn send_inner(&mut self, event: InputEvent) -> Result<Flow, String> {
        if matches!(self.screen, Screen::InSession { .. }) {
            return match handle_session_input(&mut self.app, event) {
                Transition::None => Ok(Flow::Continue),
                Transition::LeaveSession => {
                    self.screen = Screen::MainMenu;
                    self.app.leave_local_game();
                    self.ctx.preferences = self.app.preferences().clone();
                    self.ctx.status = "Left the session".to_string();
                    Ok(Flow::Continue)
                }
                Transition::Quit => Ok(Flow::Exit),
                Transition::ApplyPreferences(preferences) => {
                    self.app.set_preferences(*preferences);
                    self.app.persist_preferences();
                    self.ctx.preferences = self.app.preferences().clone();
                    Ok(Flow::Continue)
                }
                Transition::StartLocal(_) => {
                    Err("ввод в сессии не может начать локальную партию".to_string())
                }
                Transition::LoadSave { .. } => {
                    Err("ввод в сессии не может загрузить файл".to_string())
                }
                Transition::StartMission(_) => {
                    Err("ввод в сессии не может начать миссию".to_string())
                }
                Transition::StoryFinished => {
                    Err("стори-экран не открывается из партии".to_string())
                }
                Transition::StartSession(request) => Err(format!(
                    "сетевая сессия «{}» в QA-драйвере не поддерживается",
                    request
                        .endpoint
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default()
                )),
                // The video rows of the `Setup` dialog are presentation only: the
                // driver has no window, so the choice is recorded in the context
                // (`self.ctx.video`) and nothing is rebuilt.
                Transition::SetVideo(video) => {
                    self.ctx.video = video;
                    Ok(Flow::Continue)
                }
                // The GPU adapter row is presentation only as well: the QA
                // driver has no GPU device, so the choice is recorded only.
                Transition::SetGpuAdapter(adapter) => {
                    self.ctx.gpu_adapter = adapter;
                    Ok(Flow::Continue)
                }
            };
        }

        // A menu/start-phase click: arm the same press/release state the live client
        // arms (`main.rs`); the action itself runs on the release over the button.
        match event {
            InputEvent::MouseClick(x, y) => self.app.note_button_press(x, y),
            InputEvent::MouseMove(x, y) => self.app.track_button_pointer(x, y),
            InputEvent::MouseRelease(x, y) => self.app.release_button_press_at(x, y),
            _ => {}
        }

        let screen_before = std::mem::discriminant(&self.screen);
        let transition = self.screen.handle_input(&mut self.ctx, event);

        if std::mem::discriminant(&self.screen) != screen_before {
            self.app.clear_button_press();
        }

        // Campaign stage 3a: the campaign list reports the `GameSetupMenu_Menu` clamp
        // of `last_campaign` (`menu.cpp:1972-1977`); the driver writes it back.
        if let Some(last_campaign) = self.ctx.campaign_clamp.take() {
            self.app.apply_campaign_clamp(last_campaign);
        }

        match transition {
            Transition::None => Ok(Flow::Continue),
            Transition::StartLocal(setup) => self.start_local(setup),
            Transition::LoadSave { path, setup } => {
                // `Load Game`/`Load Hot Seat Game` →
                // `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)` (`menu.cpp:2409-2411`,
                // `:2606-2611`): the existing V70 loader with the setup of the window;
                // the saved team types decide the turn machine
                // (`App::start_local_game_from_save`).
                let bytes = std::fs::read(&path)
                    .map_err(|error| format!("load {}: {error}", path.display()))?;
                self.app
                    .start_local_game_from_save(&setup, &bytes)
                    .map_err(|error| format!("load {}: {error}", path.display()))?;
                self.screen = Screen::InSession {
                    request: SessionRequest { endpoint: None },
                };
                self.ctx.status = format!("Loaded {}", path.display());
                Ok(Flow::Continue)
            }
            Transition::StartMission(request) => {
                let registry = self
                    .ctx
                    .missions
                    .clone()
                    .ok_or_else(|| "start_mission: нет реестра миссий".to_string())?;
                let setup = request.setup_for(&self.ctx.player_name);

                let start = self
                    .app
                    .start_mission_from_registry(&registry, request.category, request.index, &setup)
                    .map_err(|error| format!("start_mission_from_registry: {error}"))?;

                // `GameSetupMenu_Menu` (`menu.cpp:2058`): the chosen mission is the
                // persistent `game_file_number`.
                self.app.persist_preferences();
                self.ctx.status = format!("Mission: {}", start.title);
                // Campaign stage 3b: keep the descriptor for the victory/defeat
                // story (`MissionManager::GetMission`).
                self.active_mission = self.ctx.missions.as_deref().and_then(|registry| {
                    registry
                        .missions(request.category)
                        .get(request.index)
                        .cloned()
                });

                // `menu.cpp:2065-2071`: the intro story is a presentation screen
                // before the session; the mission is already loaded, so a missing
                // story file can never block the start.
                let story = StoryScreen::for_mission(
                    self.active_mission.as_ref(),
                    StoryKind::Intro,
                    usize::from(start.mission_index),
                    self.app.assets().map(|assets| &assets.max_res),
                    &self.config.data_dir,
                );

                match story {
                    Some(story) => {
                        self.ctx.status = story.status_line();
                        self.screen = Screen::MissionStory(Box::new(story));
                        self.story_next = Some(StoryContinuation::EnterSession);
                    }
                    None => {
                        self.story_next = None;
                        self.screen = Screen::InSession {
                            request: SessionRequest { endpoint: None },
                        };
                    }
                }

                Ok(Flow::Continue)
            }
            Transition::LeaveSession => {
                // `menu.cpp:495-512`: the victory/defeat story of the finished
                // mission comes before the return to the main menu.
                let story = if matches!(self.screen, Screen::GameOver) {
                    let victory = self
                        .app
                        .local()
                        .and_then(|local| local.outcome.as_ref())
                        .is_some_and(|outcome| outcome.victory);
                    let kind = if victory {
                        StoryKind::Victory
                    } else {
                        StoryKind::Defeat
                    };
                    let seed = usize::from(self.app.state_ref().mission_index());

                    self.open_mission_story(kind, seed)
                } else {
                    None
                };

                match story {
                    Some(story) => {
                        self.ctx.status = story.status_line();
                        self.screen = Screen::MissionStory(Box::new(story));
                        self.story_next = Some(StoryContinuation::LeaveSession);
                    }
                    None => {
                        self.story_next = None;
                        self.active_mission = None;
                        self.screen = Screen::MainMenu;
                        self.app.leave_local_game();
                        // `menu.cpp:518-545`: a won campaign mission advances
                        // `last_campaign`; the menu reads the mirror of the settings.
                        self.ctx.preferences = self.app.preferences().clone();
                    }
                }

                Ok(Flow::Continue)
            }
            Transition::StoryFinished => {
                self.finish_story();

                Ok(Flow::Continue)
            }
            Transition::Quit => Ok(Flow::Exit),
            Transition::ApplyPreferences(preferences) => {
                self.app.set_preferences(*preferences);
                self.app.persist_preferences();
                self.ctx.preferences = self.app.preferences().clone();
                Ok(Flow::Continue)
            }
            Transition::StartSession(request) => Err(format!(
                "сетевая сессия «{}» в QA-драйвере не поддерживается",
                request
                    .endpoint
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default()
            )),
            // Presentation only and window-less: the QA driver records the choice
            // in the context (`self.ctx.video`) instead of rebuilding a window.
            Transition::SetVideo(video) => {
                self.ctx.video = video;
                Ok(Flow::Continue)
            }
            // Presentation only and window-less, like `SetVideo`.
            Transition::SetGpuAdapter(adapter) => {
                self.ctx.gpu_adapter = adapter;
                Ok(Flow::Continue)
            }
        }
    }
    /// One game loop frame — like the `main.rs` block after input processing.
    ///
    /// Fails once the scenario exceeds [`QaConfig::max_frames`], so a runaway
    /// turn or loop ends the run instead of keeping the test alive forever.
    pub(crate) fn frame(&mut self) -> Result<(), String> {
        // Menu screen animation (`Credits`): a fixed `dt = 1/60`, so the
        // frame is a pure function of the scenario step count. When the scrolling
        // reaches the top of the area, the original exits the loop — we return
        // to the main menu.
        if matches!(self.screen, Screen::MissionStory(_)) {
            // `Movie_Play` returns when the video ends; a fixed step keeps the
            // scenario deterministic.
            if self.screen.advance(1.0 / 60.0) {
                self.finish_story();
            }
        } else if self.screen.advance(1.0 / 60.0) {
            let was_intro = matches!(self.screen, Screen::Introduction(_));

            self.screen = Screen::MainMenu;
            if was_intro {
                self.ctx.status.clear();
            } else {
                self.ctx.status = "Credits ended".to_string();
            }
        }

        if matches!(self.screen, Screen::InSession { .. }) && self.app.local_active() {
            let update = self.app.local_update(0.0);

            if let Some(local) = self.app.local() {
                self.ctx.status = local.status_line(self.app.state_ref().turn_counter());
            }

            if update.finished || self.app.local().is_some_and(|local| local.finished()) {
                self.screen = Screen::GameOver;
                self.ctx.status = "Game over — Enter/Esc returns to the menu".to_string();
            }
        }

        // The landing proximity ring expansion of the start phases runs on the
        // same fixed 1/60 s frame clock; a valid click confirms when it ends.
        if let Transition::StartLocal(setup) = self.screen.advance_start_phases(1.0 / 60.0) {
            self.start_local(setup)?;
        }

        self.prepare();
        self.frames += 1;

        if self.config.max_frames > 0 && self.frames > self.config.max_frames {
            return Err(format!(
                "frame budget exceeded: {} > {} frames (--max-frames); the scenario is aborted",
                self.frames, self.config.max_frames
            ));
        }

        Ok(())
    }
    /// Frame preparation for drawing (planet minimaps are loaded once).
    pub(crate) fn prepare(&mut self) {
        // `CORNER_FLIC` portrait: synchronization with the selection without advancing
        // the animation (`dt = 0`) — the `shot` frame does not depend on the number of frames before it.
        self.app.update_portrait(0.0);

        let palette = self
            .app
            .assets()
            .and_then(|assets| assets.menu.as_ref())
            .map(|menu| menu.palette);

        // The help window can be open over the setup screen: the planet
        // minimaps must still be ready for the frame.
        let screen = match &mut self.screen {
            Screen::Help { screen, .. } => screen.as_mut(),
            screen => screen,
        };

        if let Screen::LocalSetup(form) = screen {
            form.ensure_minimaps(palette.as_ref());
        }
    }
    /// The game is ready to accept input (or already over / shows the transition window).
    pub(crate) fn ready(&self) -> bool {
        match self.app.local() {
            None => true,
            Some(local) => local.finished() || local.notice.is_some() || !local.input_blocked(),
        }
    }
    /// `wait N`: up to N frames until the game is ready for input.
    pub(crate) fn wait(&mut self, limit: usize) -> Result<Flow, String> {
        let mut frames = 0usize;

        while !self.ready() {
            if frames >= limit {
                return Err(format!(
                    "wait: игра не пришла в готовность за {limit} кадров (phase={}, notice={})",
                    self.phase_label(),
                    self.notice_label()
                ));
            }

            self.frame()?;
            frames += 1;
        }

        self.detail = Some(format!("{frames} кадров"));
        Ok(Flow::Continue)
    }
    /// `wait firing`: frames until the firing frame of the selected unit.
    ///
    /// `UnitInfo::PrepareFire` keeps recoil for only 3 frames
    /// (`firing_recoil_frames`), so a fixed `tick N` hits it
    /// only with an unchanged number of aiming ticks (`AimAtTarget`). The command
    /// removes this fragility: it runs frames until `firing_frame_active`
    /// (`firing_recoil_frames > 0` and `HAS_FIRING_SPRITE`) becomes true.
    pub(crate) fn wait_firing(&mut self) -> Result<Flow, String> {
        const LIMIT: usize = 240;

        for frames in 0..LIMIT {
            if self.firing_frame_drawn() {
                self.detail = Some(format!("кадр выстрела через {frames} кадров"));

                return Ok(Flow::Continue);
            }

            self.frame()?;
        }

        let unit = self
            .app
            .hud()
            .selected
            .and_then(|id| self.app.state_ref().unit(id));

        Err(format!(
            "wait firing: выделенный юнит не показал кадр выстрела за {LIMIT} кадров (unit={:?} orders={:?}/{:?})",
            unit.map(|unit| unit.unit_type),
            unit.map(|unit| unit.orders),
            unit.map(|unit| unit.state)
        ))
    }
    /// `mem`: the current process RSS into the step log (P4 soak, TC-1108).
    pub(crate) fn mem(&mut self) -> Result<Flow, String> {
        self.detail = Some(crate::mem::memory_line());

        Ok(Flow::Continue)
    }
    /// `anim N`: advance the visual clock by `N` ms of real `dt`.
    ///
    /// The simulation does not tick (`GameState::tick` is not called), so the animation
    /// frames are deterministic: `anim` goes in fixed 1/60 s steps
    /// exactly like `main.rs` in interactive mode. `dt = 0` in `tick`/`wait`, on the contrary,
    /// gives a static frame (the working pose `+16`, the full building size).
    pub(crate) fn anim(&mut self, millis: u32) -> Result<Flow, String> {
        let total = f64::from(millis) / 1000.0;
        let step = 1.0f64 / 60.0;
        let mut elapsed = 0.0f64;

        while elapsed + f64::EPSILON < total {
            let dt = step.min(total - elapsed).max(f64::EPSILON) as f32;
            self.app.update_visual_units(dt);
            elapsed += f64::from(dt);
        }

        self.detail = Some(format!("{millis} мс визуального времени"));
        Ok(Flow::Continue)
    }
    pub(crate) fn shot(&mut self, name: &str) -> Result<Flow, String> {
        let image = self.render_image()?;
        let path = self.config.out_dir.join(format!("{name}.png"));

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("shot: каталог {}: {error}", parent.display()))?;
        }

        png::write(&path, &image)?;

        self.shots.push(path.clone());
        self.detail = Some(format!("{}", path.display()));

        Ok(Flow::Continue)
    }
    /// Renders the current screen into a frame image (the same path as `shot`).
    pub(crate) fn render_image(&mut self) -> Result<Image, String> {
        self.prepare();
        self.screen
            .render(&mut self.buffer, self.ctx.view(Some(&self.app)));

        let (width, height) = (self.buffer.width(), self.buffer.height());

        if (width, height) != (layout::WINDOW_WIDTH as u32, layout::WINDOW_HEIGHT as u32) {
            return Err(format!(
                "shot: кадр {width}×{height} вместо {}×{}",
                layout::WINDOW_WIDTH,
                layout::WINDOW_HEIGHT
            ));
        }

        Ok(Image::from_rgba(width, height, self.buffer.pixels()))
    }
    /// `burst NAME N` / `burst N` — N consecutive animation frames **inside the
    /// current simulation tick**.
    ///
    /// The simulation does not tick between the frames: only the visual clock
    /// advances by `1/60 s` (`App::update_visual_units`), exactly as `anim` does.
    /// That keeps the builder/factory animation frames deterministic and
    /// independent of the simulation speed. The first frame is captured before
    /// any advance; the names are `NAME-00.png` … `NAME-(N-1).png` (an unnamed
    /// burst is prefixed `burst-NN`).
    pub(crate) fn burst(&mut self, name: Option<&str>, frames: u32) -> Result<Flow, String> {
        if frames == 0 {
            return Err("burst: требуется хотя бы один кадр".to_string());
        }

        let prefix = match name {
            Some(name) => name.to_string(),
            None => {
                let prefix = format!("burst-{:02}", self.burst_serial);
                self.burst_serial += 1;
                prefix
            }
        };

        for index in 0..frames {
            self.shot(&format!("{prefix}-{index:02}"))?;

            if index + 1 < frames {
                // Visual clock only: no `GameState::tick` between the frames.
                self.app.update_visual_units(1.0f32 / 60.0);
            }
        }

        self.detail = Some(format!("{frames} кадров {prefix}-00..{:02}", frames - 1));

        Ok(Flow::Continue)
    }

    pub(crate) fn local_state_tuple(&self) -> (i32, Option<LocalPhase>, Option<u8>) {
        (
            self.app.state_ref().turn_counter(),
            self.app.local().map(|local| local.phase),
            self.app
                .local()
                .and_then(|local| local.notice.as_ref())
                .map(|notice| notice.team.0),
        )
    }
    pub(crate) fn save(&mut self, name: &str) -> Result<Flow, String> {
        let path = self.config.out_dir.join(name);
        let bytes = self
            .app
            .write_local_save(&path)
            .map_err(|error| format!("save {name}: {error}"))?;

        self.detail = Some(format!("{} ({bytes} байт)", path.display()));
        Ok(Flow::Continue)
    }
    /// `save_v70 FILE` — a real V70 save (P3, `GameState::to_save_bytes`).
    ///
    /// Unlike `save` (the `MXLS` container with settings and a snapshot) this is
    /// an original-format file: it can be loaded back with the `load` command
    /// (and opened in the C++ port).
    pub(crate) fn save_v70(&mut self, name: &str) -> Result<Flow, String> {
        let path = self.config.out_dir.join(name);
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "QA save".to_string());
        let bytes = self
            .app
            .save_v70_to(&path, &name)
            .map_err(|error| format!("save_v70 {name}: {error}"))?;

        self.detail = Some(format!("{} ({bytes} байт V70)", path.display()));
        Ok(Flow::Continue)
    }
    /// `save_v70 --recipe FILE` — a fixture of the `qa/saves/` bank.
    ///
    /// The destination is the manifest name, not the run's output directory: the
    /// file is written to `qa/saves/<FILE>`, its state digest is recomputed
    /// ([`crate::qa::saves::file_facts`]) and pinned back into
    /// `qa/saves/manifest.json` (schema v1). The header category must agree with
    /// the manifest entry, so a recipe that reaches the wrong kind of match
    /// fails instead of writing a mislabeled fixture.
    ///
    /// Writing the manifest back is deliberate: a drifted state is a reviewable
    /// diff, and `cicd/scripts/regenerate.sh` compares the recomputed digests
    /// with the committed ones (`mismatch` — red).
    pub(crate) fn save_v70_recipe(&mut self, file: &str) -> Result<Flow, String> {
        let manifest_path = crate::qa::saves::manifest_path();
        let mut manifest = crate::qa::saves::SavesManifest::load(&manifest_path)?;
        let fixture = manifest.fixture(file).cloned().ok_or_else(|| {
            format!(
                "save_v70 --recipe {file}: нет записи в {} (есть: {})",
                manifest_path.display(),
                manifest.files().join(", ")
            )
        })?;
        let path = crate::qa::saves::saves_dir().join(&fixture.file);
        let save_name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| fixture.file.clone());
        let bytes = self
            .app
            .save_v70_to(&path, &save_name)
            .map_err(|error| format!("save_v70 --recipe {file}: {error}"))?;
        let facts = crate::qa::saves::file_facts(&path)?;
        let declared = crate::qa::saves::category_from_name(&fixture.category)
            .ok_or_else(|| format!("save_v70 --recipe {file}: категория «{}»", fixture.category))?;

        if facts.category != declared {
            return Err(format!(
                "save_v70 --recipe {file}: заголовок сохранения — «{}», в манифесте — «{}»",
                crate::qa::saves::category_name(facts.category),
                fixture.category
            ));
        }

        manifest.set_digest(file, &facts.digest)?;
        manifest.save(&manifest_path)?;
        self.detail = Some(format!(
            "{} ({bytes} байт, {})",
            path.display(),
            facts.digest
        ));

        Ok(Flow::Continue)
    }
    /// `nofow on|off` — the debug `GameManager_AllVisible` observation mode:
    /// the renderer and the minimap draw every unit regardless of the fog of war.
    /// Presentation only; the saved state and the digest are untouched.
    pub(crate) fn no_fow(&mut self, enabled: bool) -> Result<Flow, String> {
        self.app.set_no_fow(enabled);
        self.detail = Some(if enabled {
            "fog of war off (debug observation)".to_string()
        } else {
            "fog of war on".to_string()
        });

        Ok(Flow::Continue)
    }
    pub(crate) fn load(&mut self, name: &str) -> Result<Flow, String> {
        let out_path = self.config.out_dir.join(name);
        let data_path = self.config.data_dir.join(name);
        // A recipe can also load a committed fixture: `qa/saves/` is the third
        // location, so a scenario in `qa/out/` can restart from the bank.
        let qa_path = crate::qa::saves::saves_dir().join(name);
        let path = if out_path.is_file() {
            out_path
        } else if data_path.is_file() {
            data_path
        } else if qa_path.is_file() {
            qa_path
        } else {
            return Err(format!(
                "load {name}: нет файла ни в каталоге вывода, ни в {}, ни в {}",
                self.config.data_dir.display(),
                crate::qa::saves::saves_dir().display()
            ));
        };

        let bytes =
            std::fs::read(&path).map_err(|error| format!("load {}: {error}", path.display()))?;

        let setup = match &self.screen {
            Screen::LocalSetup(form) => form.setup.clone(),
            _ => LocalSetup::default(),
        };

        self.app
            .start_local_game_from_save(&setup, &bytes)
            .map_err(|error| format!("load {}: {error}", path.display()))?;

        self.screen = Screen::InSession {
            request: SessionRequest { endpoint: None },
        };
        self.ctx.status = String::new();

        self.detail = Some(format!(
            "{}: ход {}, юнитов {}",
            path.display(),
            self.app.state_ref().turn_counter(),
            self.app.state_ref().unit_count()
        ));
        Ok(Flow::Continue)
    }
    /// `multiplayer setup` — QA-only: stamp the running two-human match as a
    /// `MISSION_CATEGORY_MULTI` (`.mlt`) host+guest fixture.
    ///
    /// The offline driver cannot open the network host (`QaRunner::send_inner`
    /// rejects a `StartSession`), so the `.mlt` fixture is produced from the
    /// same two-human setup the host advertises to `initialize_game`: both
    /// teams landed, turn based. The state, the map and the turn are played by
    /// the recipe; this command writes only the mission category and the save
    /// header type, which `save_v70 --recipe` then pins by digest.
    pub(crate) fn multiplayer_setup(&mut self) -> Result<Flow, String> {
        if self.app.local().is_none() {
            return Err("multiplayer setup: нет локальной партии".to_string());
        }

        let humans = self
            .app
            .state_ref()
            .teams()
            .iter()
            .filter(|team| team.team_type == TeamKind::Player)
            .count();

        if humans < 2 {
            return Err(format!(
                "multiplayer setup: нужны две человеческие команды (сейчас {humans})"
            ));
        }

        let universe = self.app.universe_mut();
        universe.set_mission_category(max_core::victory::MissionCategory::Multiplayer);
        universe.save_meta_mut().save_game_type = max_core::enums::FileType::Multiplayer;
        self.detail = Some("multiplayer: host+guest header (mlt)".to_string());

        Ok(Flow::Continue)
    }
}
