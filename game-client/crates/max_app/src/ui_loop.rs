//! The SDL UI loop: window events, presentation and frame pacing.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// SDL UI loop: window events → [`InputEvent`] → [`Screen`] → frame.
#[cfg(feature = "sdl")]
pub(crate) fn run_ui(cli: &Cli) -> Result<()> {
    use max_render::buffer::RgbaBuffer;

    let config = &cli.config;
    let mut app = App::new(config.clone());

    match app.init_assets() {
        Ok(report) => {
            print_assets(Some(&report));
            println!("UI: ассеты загружены — карта рисуется настоящими цветами");
        }
        Err(error) => {
            tracing::warn!("UI: данные игры не загружены ({error:#}); карта будет упрощённой");
        }
    }
    // C++ `settings.json` (`FilePathGamePref`): the player settings survive
    // a restart. The QA driver does not read the file — there the values are default.
    if app.load_preferences_from_disk() {
        println!(
            "UI: настройки загружены из {}",
            app.preferences_path().display()
        );
    }
    // Debug observation of the AI (`--no-fow`): the fog of war is not drawn, so
    // the opponent plays "in peace" in front of the observer. Presentation only.
    if cli.no_fow {
        app.set_no_fow(true);
        println!("UI: режим отладки ИИ — туман войны отключён (--no-fow)");
    }

    // Port diagnostics on the screens (`--debug-text` / `MAXBRH_DEBUG_TEXT=1`):
    // the status line, the menu status rows and the HUD message log. Off by
    // default — the original screens carry none of them. Presentation only.
    max_app::debug_text::set_enabled(cli.debug_text || max_app::debug_text::env_enabled());
    if max_app::debug_text::enabled() {
        println!("UI: отладочный текст на экранах включён (--debug-text)");
    }

    // `settings.jsonc`: the window/display settings, `CLI > file > default`
    // (`max_app::settings`). It is read once at launch. The portable catalog's
    // file (next to the executable/game root) wins over the development
    // repository/CWD candidates; a missing file keeps the built-in defaults, while
    // an explicit `--settings` path or a malformed file must be visible instead of
    // silently ignored.
    let settings_path = match cli.settings.clone() {
        Some(path) => path,
        None => {
            let exe = std::env::current_exe().ok();
            let cwd = std::env::current_dir().ok();
            let exe_dir = exe.as_deref().and_then(std::path::Path::parent);
            let root = repository_root();

            max_app::settings::resolve_path(
                exe_dir,
                cli.config.game_root.as_deref(),
                cwd.as_deref(),
                root.as_deref(),
            )
        }
    };
    let settings = match Settings::load(&settings_path)? {
        Some(settings) => {
            println!(
                "UI: настройки окна загружены из {}",
                settings_path.display()
            );

            settings
        }
        None if cli.settings.is_some() => {
            bail!("--settings: файл {} не найден", settings_path.display())
        }
        None => Settings::default(),
    };
    // The `llm` section (`ai-plugin-design.md` §6.3, N11): the setup screen offers its
    // models and the match start resolves the `llm.*` slot id against it. It is match
    // configuration, not presentation: keep the same document in both places.
    app.set_slot_providers(settings.llm.clone());
    // Cycle 6: the training tree's settings (`drivers.bt_tree`). Match
    // configuration like the LLM document: the same profile in the menu and the match
    // (without an explicit strategy the slot derives it from its clan).
    app.set_bt_tree_settings(settings.drivers.bt_tree);
    if let Some(providers) = &settings.llm {
        let models = providers.models().join(", ");
        println!(
            "UI: LLM-провайдеры из {}: {models} (ключ — из api_key_env, TLS={})",
            settings_path.display(),
            max_ai_llm::config::tls_available()
        );
    }

    let resolved = cli.presentation_settings(&settings)?;
    let render_scale = resolved.render_scale;

    // Anti-aliasing is forced off at `S = 1` (`resolve`): a file/CLI value must
    // not silently look applied, so the reason is printed.
    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.aa.is_some_and(|aa| aa.is_on()) || settings.display.aa.is_some_and(|aa| aa.is_on()))
    {
        println!(
            "UI: сглаживание off — при разрешении 1:1 (S=1) GPU-сглаживание принудительно отключено"
        );
    }

    // The glow follows the same rule (`bloom-design.md` §4.3): it is off at
    // `S = 1`, whatever the CLI or the file asked for.
    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.bloom == Some(true) || settings.display.bloom == Some(true))
    {
        println!(
            "UI: свечение off — при разрешении 1:1 (S=1) свечение огней заводов принудительно \
             отключено (golden 1:1 байт-в-байт)"
        );
    }

    // Presentation switch (`remaster-hd.md` §R7). The window is sized on the
    // **render frame**: at HD the frame is `640·S × 480·S`, so the window opens
    // at least at the render frame size in points and the logical 640×480 frame
    // keeps its own coordinates. The constructor takes the **logical** frame
    // size and applies S itself, so S is never applied twice.
    //
    // The presentation owns the window and the HD layers: a video setting chosen
    // in the game's `Setup` dialog rebuilds only these resources and leaves the
    // `App`/session untouched.
    let mut presentation = WindowPresentation::new(
        &format!(
            "M.A.X. — Rust client (M4.2 HUD) v{}",
            max_app::version::DISPLAY_VERSION
        ),
        (config.screen_width, config.screen_height),
        resolved.resolution,
        render_scale,
        resolved.aa,
        resolved.bloom,
        resolved.gpu_adapter.clone(),
        resolved.window_scale,
        resolved.fullscreen,
        resolved.auto_scale,
        cli.remaster_dir.clone().unwrap_or_else(|| {
            let root = cli.config.game_root.clone().or_else(repository_root);
            max_app::default_remaster_root(root.as_deref())
        }),
        app.assets(),
    )?;
    let mut ctx = UiContext::new(
        Box::new(HorizonMenuClient::new(
            &config.horizon_host,
            config.horizon_port,
        )),
        config.screen_width,
        config.screen_height,
    );
    // `Introduction`: INTROFLC → maxint.mve next to MAX.RES (see Assets::load).
    ctx.intro_mve_path = app.assets().and_then(|assets| assets.intro_mve.clone());
    ctx.preferences = app.preferences().clone();
    // Live P2P host/join started from the Multiplayer Setup Menu: the handshake
    // data and the host port come from the same launch configuration as `--host`.
    ctx.config = cli.config.clone();
    ctx.host_address = ctx.preferences.host_address.clone();
    ctx.host_port = u16::try_from(ctx.preferences.host_port)
        .unwrap_or(max_net::DEFAULT_HOST_PORT)
        .max(1024);
    ctx.discovery_port = ctx.host_port.saturating_add(1);
    // The `Players` driver cycle: `builtin` → `plugin` → `bt-tree` → `llm.<model>`
    // for every model of the `llm` section (N11). `None` keeps the pre-LLM cycle.
    ctx.llm_providers = settings.llm.clone();
    // Cycle 6: the training tree's settings (`drivers.bt_tree`); the form shows the
    // slot's profile (explicit or clan-derived) on the badge and the match start
    // plays it.
    ctx.bt_tree = settings.drivers.bt_tree;
    // The `Setup` dialog's video rows show the presentation the window runs:
    // `CLI > settings.jsonc > default` at launch, then the dialog's own choice.
    ctx.video = presentation.video_choice();
    // The GPU adapter row shows the adapters SDL reported and the running choice.
    // The probe itself is lazy (first `Setup` open), so a pixel-perfect/`aa = Off`
    // run creates no GPU device; here only the requested adapter is known.
    ctx.gpu_adapters = Vec::new();
    ctx.gpu_adapter = presentation.gpu_adapter();
    if let Some(name) = presentation.gpu_adapter_name() {
        println!("UI: GPU-адаптер активен: {name}");
    }
    // M6.2: menu sound. `with_default_backend` behind the `sound` feature brings up
    // rodio/cpal; without the feature (or without a device) — a silent no-op. The references to
    // files are taken from MAX.RES, the files themselves — next to MAX.RES.
    ctx.audio = AudioPlayer::with_default_backend();
    if let Some(assets) = app.assets() {
        let sound_dir = config
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        ctx.audio.load_from(&assets.max_res, sound_dir);
    }
    println!(
        "UI: звук: backend={} файлов={} ссылок={}",
        ctx.audio.backend_name(),
        ctx.audio.file_count(),
        ctx.audio.reference_count()
    );
    if let Some(error) = ctx.audio.errors().first() {
        eprintln!("UI: звук: {error}");
    }
    // C3/D2: the presentation media layers. Each one is optional — a missing movie,
    // soundtrack or subtitle file never blocks the game (owner's fallback condition),
    // but the reason is printed and kept for the menu status line (no silent fallback).
    let mut media_notes: Vec<String> = Vec::new();
    let data_dir = config
        .max_res
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    if let Some(assets) = app.assets() {
        ctx.intro_subtitles = load_intro_subtitles(assets, &data_dir, &mut media_notes);
    }
    if ctx.intro_mve_path.is_none() {
        media_notes.push("видео: maxint.mve нет рядом с MAX.RES — заглушка".to_string());
    }
    // Campaign stage 2 (`GameSetupMenu`): mission descriptors come from
    // `PATCHES.RES` (`MissionRegistry`), and the mission files (`SAVE1.CAM`, …) are
    // game data next to `MAX.RES` — not the save directory. A descriptor whose file
    // is absent stays visible in the list with a `[missing]` marker (owner
    // condition 5), so the menu never starts an empty world.
    let mut campaign_mission_count: Option<usize> = None;
    if let Some(assets) = app.assets() {
        let mission_dir = config
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let registry = max_assets::MissionRegistry::from_archive(&assets.patches_res, &mission_dir);
        let missing: Vec<&String> = registry
            .warnings()
            .iter()
            .filter(|warning| warning.contains("not found") || warning.contains("cannot read"))
            .collect();

        for warning in &missing {
            eprintln!("UI: миссии: {warning}");
        }

        if !missing.is_empty() {
            let note = format!(
                "миссии: {} файл(ов) миссий не найдено — в списке помечены [missing]",
                missing.len()
            );
            // The mission list itself marks the rows `[missing]`; the note stays in
            // the client log and is not drawn over the menu (the status line is meant
            // for player-facing messages, not for launch diagnostics).
            eprintln!("UI: {note}");
        }

        // Campaign progression (stage 3a): the victory wrap-up needs the size of
        // the campaign mission list (`MissionManager::GetMissions(...).size()`).
        campaign_mission_count = Some(
            registry
                .missions(max_core::victory::MissionCategory::Campaign)
                .len(),
        );
        ctx.missions = Some(std::sync::Arc::new(registry));
    }
    if let Some(count) = campaign_mission_count {
        app.set_campaign_mission_count(count);
    }

    let mut music = MusicDirector::new();
    if ctx.audio.is_audible() {
        if ctx.audio.has_music(max_app::music::TRACK_MENU) {
            println!("UI: музыка: *.MSC найдены (disable_music учитывается)");
        } else {
            media_notes.push("музыка: файлы *.MSC не найдены — без музыки".to_string());
        }
    } else {
        media_notes.push(format!(
            "музыка: звуковой выход недоступен ({}) — без музыки",
            ctx.audio.backend_name()
        ));
    }
    if !media_notes.is_empty() {
        for note in &media_notes {
            eprintln!("UI: {note}");
        }

        // Launch diagnostics stay in the log: the GNW menu font has no Cyrillic and
        // draws `?`, and the original main screen has no technical status line.
    }
    let mut reported_music_errors = 0usize;
    // `main.cpp:39-46`: the intro movie is the first screen when the data is present.
    let mut screen =
        max_app::ui::startup_screen(ctx.intro_mve_path.clone(), ctx.intro_subtitles.clone());

    if let Screen::Introduction(intro) = &screen {
        println!(
            "UI: интро при старте — кадр {} (Esc — в меню)",
            intro.frame_index()
        );
    }
    let mut buffer = RgbaBuffer::new(config.screen_width, config.screen_height);
    let mut mouse: Option<(i32, i32)> = None;
    let mut runtime: Option<tokio::runtime::Runtime> = None;
    let mut pending: Option<SessionRequest> = None;
    // Campaign stage 3b: the descriptor of the loaded mission (presentation memory,
    // `MissionManager::GetMission`) and the driver action the story screen returns
    // to (`menu.cpp:497-512`, `2065-2071`).
    let mut active_mission: Option<max_assets::MissionDescriptor> = None;
    let mut story_next: Option<StoryContinuation> = None;
    // M-SP: the player name and the map directory for setup and planet minimaps.
    // `player_name` — from `settings` (`preferences.ini`), like C++ `OptionsMenu`
    // `SETUP`; the CLI `--player` remains the network client name (`config`).
    ctx.player_name = app.preferences().player_name.clone();
    ctx.world_dir = config
        .world_dir
        .clone()
        .or_else(|| config.max_res.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_default();
    let mut last_frame = std::time::Instant::now();
    // 1.4.2: presentation clock. The simulation advances in fixed 60 Hz steps
    // (`FixedStepClock`), the loop draws one frame per `FramePacer` period. A
    // 144 Hz display therefore still ticks the simulation at exactly 60 Hz;
    // `snapshot_bytes` does not depend on the refresh rate.
    let mut step_clock = max_app::presentation::FixedStepClock::new();
    let mut pacer = max_app::presentation::FramePacer::at_60hz();
    // Hard ceiling of the drawn frame rate (200 fps): an independent render wait
    // **after** the pacer, so no loop path can present faster. Render-only — the
    // simulation steps still come from `FixedStepClock`.
    let mut limiter = max_app::presentation::FrameLimiter::at_max_fps();
    let mut frame_stats = max_app::presentation::FrameStats::default();
    // The first interval of a run and the one after a cadence resync have no
    // real period (`last_frame` is (re)set to `now`), so they are not ceiling
    // samples: the first frame starts `true`, a focus regain sets it again.
    let mut skip_interval = true;
    let mut was_focused = presentation.window.is_focused();
    let mut logged_frames = 0u64;
    // `Transition::LeaveSession` arrived while the panel cover halves are still
    // down: the driver plays `MenuLandingSequence::ClosePanel`
    // (`menulandingsequence.cpp:141-157`) and leaves when it is over.
    let mut leaving_after_panel_close = false;
    // The reconnect policy shared by `--connect` and `--ui`.
    let mut reconnect = ReconnectPolicy::default();
    if let Some(attempts) = cli.reconnect_attempts {
        reconnect.attempts = attempts;
    }
    if let Some(seconds) = cli.reconnect_timeout_secs {
        reconnect.timeout = Duration::from_secs(u64::from(seconds));
    }
    // Create game → InSession: the headless session warms up for 10–15 s, so the first
    // `SessionHandle::start` is repeated with backoff instead of failing into the menu.
    let join_retry = join_retry_policy(cli);

    println!(
        "UI: кадр {}x{}, окно {}x{} точек / {}x{} пикселей (DPI×{:.2}, масштаб {}, \
         дисплей {:.0} Гц, fullscreen={}); меню — мышь/стрелки, Enter; \
         в игре — LMB выбор/движение/меню, RMB выбор/контекст, клик по врагу — атака, End Turn; Esc — выход",
        render_scale.render_size().0,
        render_scale.render_size().1,
        presentation.window.size().0,
        presentation.window.size().1,
        presentation.window.output_size().0,
        presentation.window.output_size().1,
        presentation.window.dpi_scale(),
        presentation.window.frame_scale().scale(),
        presentation.window.display_refresh_rate(),
        presentation.window.is_fullscreen()
    );
    if let Some(target) = resolved.resolution {
        let content = presentation.window.geometry().content_rect();

        println!(
            "UI: целевое разрешение {} (S={}): контент {}x{}, поля {} px слева/справа",
            target.label(),
            render_scale.label(),
            content.width,
            content.height,
            (target.width() as i32 - content.width) / 2
        );
    }
    if resolved.auto_scale {
        let (frame_w, frame_h) = presentation.render_scale.render_size();

        println!(
            "UI: S адаптивный ({} — кадр {frame_w}x{frame_h}) — по контент-области окна; \
             пересчёт на ресайзе/полноэкранном режиме, HD-слои перезагружаются",
            presentation.render_scale.label()
        );
    }

    // QA layer 2.5: recording a manual game into a `.qa` script. We write the same
    // `InputEvent` (already in 640×480 frame pixels) that the screens receive;
    // the start — immediately, from the main menu, the finish — on exit.
    let mut recorder = match cli.record.as_ref() {
        Some(path) => {
            let recorder = Recorder::new(path.as_path())
                .with_context(|| format!("запись {}", path.display()))?;
            let actual = recorder
                .path()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            println!("RECORD: {actual} (кадр 640x480; ассерты/shot добавить вручную)");
            Some(recorder)
        }
        None => None,
    };

    // The local match feeds the same frame probe as the lockstep driver, so the
    // `NETPROF:` line carries `mode=local` (`MAX_NET_PROFILE=1`, log only).
    max_app::net::perf::set_mode(max_app::net::perf::SessionMode::Local);

    loop {
        let frame_started = std::time::Instant::now();

        if let Some(recorder) = recorder.as_mut() {
            recorder.begin_frame();
        }

        let (running, events) = presentation.window.poll_input();

        if !running {
            break;
        }

        // A resize or a fullscreen transition may have changed the drawable:
        // in auto mode the render scale follows it before the frame is drawn
        // (`adaptive-scale.md`). Explicit mode is a no-op.
        presentation.sync_auto_scale(app.assets());

        // 1.4.2 alt-tab gate: focus is presentation only. On regain the step
        // clock and the frame cadence restart from "now", so the time spent
        // away neither resets the match nor turns into a burst of ticks.
        let focused = presentation.window.is_focused();

        if focused && !was_focused {
            step_clock.reset();
            last_frame = std::time::Instant::now();
            pacer.resync(last_frame);
            limiter.resync(last_frame);
            skip_interval = true;
        }

        was_focused = focused;

        if handle_window_events(
            events,
            &mut app,
            &mut ctx,
            &mut screen,
            &mut presentation,
            &mut mouse,
            &mut pending,
            &mut active_mission,
            &mut story_next,
            &mut music,
            &mut recorder,
            &settings_path,
            &mut leaving_after_panel_close,
        )? {
            return Ok(());
        }

        // Live P2P host lobby (`NetworkMenu`): the ENet server and the packet-28
        // discovery beacon are driven between frames, and the screen shows the
        // roster/settings the lobby advertises in packet 30. The join list repeats
        // its discovery round every 3 s while it is open (`networkmenu.cpp:79-84`).
        if let Some(host) = ctx.live_host.as_mut() {
            host.pump();
        }
        if let Screen::NetworkMenu(form) = &mut screen {
            if let Some(host) = ctx.live_host.as_ref() {
                host.sync_form(form);
            }
            ctx.refresh_join_list(form);
        }

        // The host pressed `Start` on a live lobby: the lobby reached packet 34 and
        // the ENet server is handed to the match loop. The host plays its own team
        // through the same session sink as a guest.
        if run_pending_host_game(
            &mut ctx,
            &app,
            &mut presentation,
            &mut screen,
            recorder.as_mut(),
        ) {
            continue;
        }
        // UI sounds queued by frame-level code — the panel animation of
        // `MenuLandingSequence` starts inside the transition handling above, and C++
        // plays `IOPEN0`/`ICLOS0` in the frame that starts the animation
        // (`menulandingsequence.cpp:114/148`), not on the next input event.
        play_ui_sounds(&mut app, &mut ctx.audio);

        // M-SP: local match tick, turn timer and AI turns.
        //
        // 1.4.2: `frame_dt` is presentation time (credits, camera, visible
        // movement); the simulation runs a whole number of fixed 60 Hz steps.
        // The same scenario therefore yields the same `snapshot_bytes` at 60 Hz,
        // 144 Hz or after a DPI change.
        let frame_seconds = last_frame.elapsed().as_secs_f64().clamp(0.0, 0.25);
        last_frame = std::time::Instant::now();
        // FPS evidence of the hard ceiling (`MAX_RENDER_FPS`): the wall-clock
        // period between two drawn frames, not the work time recorded below. The
        // first frame after a cadence resync has no real period and is skipped.
        if std::mem::take(&mut skip_interval) {
            // The synthetic period of a resync frame: not a ceiling sample.
        } else {
            frame_stats.record_interval(std::time::Duration::from_secs_f64(frame_seconds));
        }
        let frame_dt = frame_seconds as f32;
        let simulation_steps = step_clock.plan(frame_seconds);

        // The panel opening/closing animation (`MenuLandingSequence`) runs on the
        // presentation clock: `dt` is the real frame time, and `dt = 0` keeps its
        // frame, so no static 1:1 frame ever shows a half-open panel.
        app.advance_panel_animation(frame_dt);
        // The arrival zoom of the match start (`game_manager.cpp:1909-1927`).
        app.advance_landing_animation(frame_dt);

        // `MenuLandingSequence::ClosePanel` is the last frame of a match: the leave
        // requested on the session screen (`Transition::LeaveSession`) happens here,
        // once the cover halves are back over the interface with no animation
        // running any more.
        if leaving_after_panel_close && !app.panel_closing() {
            leaving_after_panel_close = false;
            leave_session(
                &mut app,
                &mut ctx,
                &mut music,
                &mut screen,
                &mut story_next,
                &mut active_mission,
            );
        }

        // Menu/story screen animation (`Credits`, `Introduction`, campaign story
        // videos): `dt` is the real frame time, `dt = 0` keeps a freeze-frame.
        if matches!(screen, Screen::MissionStory(_)) {
            if screen.advance(frame_dt) {
                finish_story_screen(
                    &mut screen,
                    &mut story_next,
                    &mut active_mission,
                    &mut app,
                    &mut ctx,
                    &mut music,
                );
            }
        } else if screen.advance(frame_dt) {
            let was_intro = matches!(screen, Screen::Introduction(_));

            screen = Screen::MainMenu;
            // The original main menu has no status line; a technical line must not
            // remain after the movie (and the GNW font would draw `?` for Cyrillic).
            if was_intro {
                ctx.status.clear();
            } else {
                ctx.status = "Credits ended".to_string();
            }
        }

        // C3: the audio track of the `Introduction` movie and of the story video.
        // The chunks were decoded together with the frames; queue them in order (the
        // oracle's `sndAdd`), gated by `disable_movie`/`movie_level`.
        let movie_chunks = match &mut screen {
            Screen::Introduction(screen) => Some(screen.take_audio()),
            Screen::MissionStory(story) => Some(story.take_audio()),
            _ => {
                ctx.audio.stop_movie_audio();
                None
            }
        };

        if let Some(chunks) = movie_chunks {
            let enabled = app.preferences().movie_enabled() && ctx.audio.is_audible();
            let gain = app.preferences().movie_volume();

            for chunk in chunks {
                if enabled {
                    ctx.audio
                        .play_pcm(&chunk.samples, chunk.channels, chunk.sample_rate, gain);
                }
            }
        }

        // The match is frozen while the panel covers close: the oracle runs
        // `MenuLandingSequence::ClosePanel` from `GameManager_GameLoopCleanup`
        // (`game_manager.cpp:2013`) after the game loop has stopped, so the last
        // half second of the match shows the interface sliding shut, not a tick.
        step_local_session(
            &mut app,
            &mut screen,
            &mut ctx,
            simulation_steps,
            leaving_after_panel_close,
        );

        // Planet minimaps for the setup screen (`.WRL` is loaded once).
        // The help window can be open over the setup screen.
        let setup_screen = match &mut screen {
            Screen::Help { screen, .. } => screen.as_mut(),
            other => other,
        };

        if let Screen::LocalSetup(form) = setup_screen {
            let palette = app
                .assets()
                .and_then(|assets| assets.menu.as_ref())
                .map(|menu| menu.palette);
            form.ensure_minimaps(palette.as_ref());
        }

        // Mouse cursor: menu/panels — HANDPTR, map — MAP_PTR/orders/units
        // (`Cursor_SetCursor` + `GameManager_GetWindowCursor`). Without SDL cursors
        // (or without loaded resources) the system cursor remains.
        update_window_cursor(&mut presentation.window, &app, &screen, mouse);

        // C++ `settings["disable_fx"]`/`fx_sound_level`: the flag reaches
        // the audio layer in the same frame in which it was changed in Preferences.
        ctx.audio.set_enabled(app.sound_enabled());
        ctx.audio.set_volume(app.preferences().sound_volume());

        // Combat sounds of this frame (`UnitInfo::PrepareFire` → `SFX_TYPE_FIRE`,
        // `UnitsManager_StartExplosion` → `SFX_TYPE_HIT`/`SFX_TYPE_EXPLOAD`; the
        // tag and volume come from `SC_UNITS`, the switch from `disable_fx`).
        //
        // The drain is frame-level, right after the fixed-step ticks and before the
        // frame is drawn, because that is when C++ plays the shot: `PlaySfx` runs
        // synchronously inside `PrepareFire` (`unitinfo.cpp:4725`) just before the
        // firing frame is set, and `process_bk`/`ProcessJobs` started the job on the
        // same frame (`sound_manager.cpp:646`). Draining the queue from the
        // input-event loop above delayed every shot until the next mouse/key event
        // and turned everything queued meanwhile into one late volley.
        app.present_combat_audio(&mut ctx.audio);

        // D2: the background music follows the screen (`MAIN_MSC` in the menu, the planet
        // shuffle track in a match) and the facade event stream (win/lose). The director
        // only sees `GameEvent`s — it can neither read nor mutate the simulation state.
        let scene = match &screen {
            Screen::InSession { .. } | Screen::GameOver => MusicScene::InGame,
            // `Movie_PlayIntro` runs before `PlayMusic(MAIN_MSC)` (`main.cpp:39-43`):
            // no scene track over the movie audio.
            Screen::Introduction(_) => MusicScene::Intro,
            // The victory/defeat story belongs to the finished match; the intro one
            // still runs in the menu (the oracle keeps the menu track there).
            Screen::MissionStory(story) if story.kind() != StoryKind::Intro => MusicScene::InGame,
            _ => MusicScene::Menu,
        };
        music.set_enabled(app.preferences().music_enabled(), &mut ctx.audio);
        music.set_volume(app.preferences().music_volume(), &mut ctx.audio);

        let events = app.take_music_events();
        let planet = app.config().planet;
        let player_team = app.state_ref().player_team();
        music.sync(scene, &events, player_team, planet, &mut ctx.audio);
        music.advance_if_finished(&mut ctx.audio, planet);

        if music.messages().len() > reported_music_errors {
            for message in &music.messages()[reported_music_errors..] {
                eprintln!("UI: {message}");
            }

            reported_music_errors = music.messages().len();
        }

        if let Some(request) = pending.take() {
            if runtime.is_none() {
                runtime = Some(build_ui_runtime()?);
            }
            let runtime = runtime.as_mut().expect("runtime создан выше");

            // "Connecting" frame: while Horizon/the lobby run, the window is not empty.
            ctx.status = format!("Connecting to {}...", request.game_id);
            presentation.begin_ui_capture();
            screen.render(&mut buffer, ctx.view(Some(&app)));
            presentation.end_ui_capture();
            presentation.render_hd(&screen, ctx.view(Some(&app)), &buffer);
            presentation.present(&buffer, max_render::BloomRegions::none())?;

            // A windowed session is interactive by construction: with no
            // `--turn-wait` the turn stays open until the player presses End Turn
            // (F1/F2). The headless `--connect`/`--host` paths keep the zero wait.
            let turn_wait = cli
                .turn_wait_secs
                .map_or(max_app::net::TURN_WAIT_UNTIL_END_TURN, |seconds| {
                    Duration::from_secs(u64::from(seconds))
                });
            let status = match run_ui_session(
                runtime,
                &mut app,
                &mut presentation,
                &screen,
                &request,
                ctx.player_name.clone(),
                cli.turns.unwrap_or(0),
                reconnect,
                join_retry,
                turn_wait,
                recorder.as_mut(),
            ) {
                Ok(report) => {
                    print_network(&report);
                    format!(
                        "Session {} finished: turns={} ticks={}",
                        report.game_id, report.turns_finished, report.ticks
                    )
                }
                Err(error) => {
                    eprintln!("maxgame: UI session: {error:#}");
                    format!("Session failed: {error:#}")
                }
            };

            screen = Screen::MainMenu;
            ctx.status = status;
            continue;
        }

        // The `Setup` dialog lists the GPU adapters: probe them on its first
        // open (not at launch — an `aa = Off` run stays free of GPU devices until
        // the player asks for the list) and seed the open dialog in the same
        // frame, before it is drawn.
        if matches!(screen, Screen::Preferences(_))
            && ctx.gpu_adapters.is_empty()
            && !presentation.gpu_adapters_known()
        {
            ctx.gpu_adapters = presentation.gpu_adapter_names();
            ctx.gpu_adapter = presentation.gpu_adapter();
            if let Screen::Preferences(dialog) = &mut screen {
                dialog.set_adapters(ctx.gpu_adapters.clone(), ctx.gpu_adapter.clone());
            }
        }

        // In the HD mode the session frame is rendered at `640·S × 480·S` by
        // `render_session_hd`; the 1:1 frame would be discarded, so it is not
        // built (that halves the CPU cost of an HD frame). `Screen::render` has
        // exactly one side effect — it steps the button-press pulse
        // (`press::advance`) — which is kept here so the interface timing is
        // identical to the pixel-perfect path.
        let hd_session = presentation.is_hd() && matches!(screen, Screen::InSession { .. });

        {
            // Local phase probe (`MAX_NET_PROFILE=1`): the drawing phase of this
            // frame, the network driver's `render` counterpart. Observation only.
            let _render = max_app::net::perf::phase(max_app::net::perf::Phase::Render);

            if hd_session {
                max_app::press::advance();
            } else {
                presentation.begin_ui_capture();
                screen.render(&mut buffer, ctx.view(Some(&app)));
                presentation.end_ui_capture();
            }

            let presented = {
                presentation.render_hd(&screen, ctx.view(Some(&app)), &buffer);

                // Nested in `render`: `render - present` is the drawing cost.
                let _present = max_app::net::perf::phase(max_app::net::perf::Phase::Present);
                presentation.present(&buffer, bloom_regions_for(&screen, &app))
            };

            presented?;
        }

        // `MAX_NET_PROFILE=1`: the same cumulative `NETPROF:` line the lockstep
        // driver writes, one every five seconds of a 60 Hz session; the final line
        // is written when the loop exits.
        let profiled_frame = max_app::net::perf::note_frame();
        if profiled_frame > 0 && profiled_frame.is_multiple_of(300) {
            tracing::info!("{}", max_app::net::perf::summary());
        }

        // Tracy frame graph (`--tracy` in a `profile-tracy` build): one
        // continuous frame per drawn iteration of the main loop. No-op otherwise.
        tracy_frame!();

        // 1.4.2: 60 Hz frame budget evidence. The pacer sleeps one period after
        // the frame; the stats count how many frames exceeded 16.67 ms, and
        // (via `record_interval`) how many were drawn faster than the 200 fps
        // hard ceiling.
        frame_stats.record(frame_started.elapsed());

        // `--fps` is the interactive 60 Hz probe: a line per second is useful for
        // a manual run; the profile environment keeps the 10-second cadence.
        let stats_interval = if cli.fps_stats { 60 } else { 600 };

        if (cli.fps_stats || max_app::profile::enabled())
            && frame_stats.frames - logged_frames >= stats_interval
        {
            logged_frames = frame_stats.frames;
            eprintln!(
                "UI: {} dropped_steps={} steps_now={}",
                frame_stats.summary(),
                step_clock.dropped_steps(),
                simulation_steps
            );
        }

        // Rendering waits (presentation only): the 60 Hz cadence, then the
        // independent 200 fps ceiling. Neither wait advances the simulation — the
        // steps of the next frame come from `FixedStepClock`.
        {
            // Local phase probe (`MAX_NET_PROFILE=1`): the pacer wait is the local
            // match's `pump` counterpart (mostly an idle sleep). Observation only.
            let _pump = max_app::net::perf::phase(max_app::net::perf::Phase::Pump);
            pacer.wait();
            limiter.wait();
        }
    }

    // `MAX_NET_PROFILE=1`: the final cumulative line of the run.
    if max_app::net::perf::enabled() {
        tracing::info!("{}", max_app::net::perf::summary());
    }

    finish_recording(&mut recorder)?;

    Ok(())
}

/// GUI (launch without flags or `--ui`) without the `sdl` feature (a build with
/// `--no-default-features`): a clear error instead of "no window".
#[cfg(not(feature = "sdl"))]
pub(crate) fn run_ui(_cli: &Cli) -> Result<()> {
    bail!(
        "GUI-режим (запуск без флагов или --ui) требует сборки с feature sdl \
         (входит в default-features): cargo run -p max_app; \
         консольная сборка клиента — с --no-default-features"
    )
}
