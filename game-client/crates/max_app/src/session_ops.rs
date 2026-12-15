//! Story, session and cursor operations of the UI loop.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// Loads the `Introduction` captions (C3).
///
/// The oracle reads the `INTROSUB` resource (an ASCIIZ file name) and opens the JSON
/// document next to the game data (`moviesubtitle.cpp:74-100`). Game directories without
/// the resource fall back to `<mve stem>.json` next to `MAX.RES` (the port's asset layout,
/// e.g. `maxint.json`). Every failure is a note for the status line/log — the movie simply
/// plays without captions.
#[cfg(feature = "sdl")]
pub(crate) fn load_intro_subtitles(
    assets: &max_app::Assets,
    data_dir: &std::path::Path,
    notes: &mut Vec<String>,
) -> Option<SubtitleTrack> {
    let mut failure = match SubtitleTrack::load(&assets.max_res, data_dir, DEFAULT_LANGUAGE) {
        Ok(track) => {
            println!(
                "UI: субтитры: {} — {} реплик из {}",
                track.language(),
                track.len(),
                track
                    .source()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            );

            return Some(track);
        }
        Err(error) => error,
    };

    // Sidecar next to the movie (the oracle's asset directory layout): `maxint.json`.
    let sidecar = assets.intro_mve.as_ref().and_then(|path| {
        let candidate = path.with_extension("json");

        candidate.is_file().then_some(candidate)
    });

    if let Some(path) = sidecar {
        match SubtitleTrack::load_file(&path, DEFAULT_LANGUAGE) {
            Ok(track) => {
                println!(
                    "UI: субтитры: {} — {} реплик из {} (файл рядом с MAX.RES)",
                    track.language(),
                    track.len(),
                    path.display()
                );

                return Some(track);
            }
            Err(error) => failure = error,
        }
    }

    notes.push(format!("субтитры: {failure} — без субтитров"));

    None
}

/// Plays the story-screen music (`StoryBlock::music`, `menu.cpp:803-805`) and
/// returns the visible status line (fallback diagnostics or empty).
#[cfg(feature = "sdl")]
pub(crate) fn start_story_music(
    music: &mut MusicDirector,
    audio: &mut AudioPlayer,
    story: &mut StoryScreen,
) -> String {
    if let Some(tag) = story.music().map(str::to_string) {
        if !music.play_story(&tag, audio) {
            let reason = music
                .last_error()
                .map(str::to_string)
                .unwrap_or_else(|| "the track is unavailable".to_string());
            story.note_music_error(&tag, &reason);
            eprintln!("UI: story music: {tag} — {reason}");
        }
    }

    story.status_line()
}

/// Queued UI sounds ([`max_app::sfx::Sfx`]) → the audio player.
///
/// Voices follow `disable_voice`, effects `disable_fx`/volume — the split C++
/// `SoundManager::PlaySfx` makes for the two sound families. Called per input
/// event and once per frame: a sound queued by frame-level code (the panel
/// animation of `MenuLandingSequence`) is played in its own frame, not on the next
/// key press.
#[cfg(feature = "sdl")]
pub(crate) fn play_ui_sounds(app: &mut App, audio: &mut AudioPlayer) {
    for sfx in app.take_sounds() {
        let enabled = if sfx.is_voice() {
            app.preferences().voice_enabled()
        } else {
            app.sound_enabled()
        };

        if enabled {
            let _ = audio.play_once(sfx.tag());
        }
    }
}

/// Resumes the driver action kept aside when the story screen opened
/// (`menu.cpp:514-545`, `2096-2098`).
#[cfg(feature = "sdl")]
pub(crate) fn finish_story_screen(
    screen: &mut Screen,
    story_next: &mut Option<StoryContinuation>,
    active_mission: &mut Option<max_assets::MissionDescriptor>,
    app: &mut App,
    ctx: &mut UiContext,
    music: &mut MusicDirector,
) {
    music.end_story();

    match story_next.take() {
        Some(StoryContinuation::EnterSession) => {
            *screen = Screen::InSession {
                request: SessionRequest {
                    game_id: "local".to_string(),
                    password: None,
                    endpoint: None,
                },
            };
            // The scenario intro movie runs before the match interface in C++
            // (`GameManager_PlayScenarioIntro` → `GameManager_LandingSequence.OpenPanel()`
            // + the arrival zoom, `game_manager.cpp:1888-1927`), so the sequence
            // starts when the story ends.
            app.begin_match_landing_sequence();
            ctx.status.clear();
        }
        Some(StoryContinuation::LeaveSession) | None => {
            *screen = Screen::MainMenu;
            *active_mission = None;
            // `menu.cpp:518-545`: a won campaign mission advances the progression at
            // the point the oracle returns to the main menu (after the story).
            app.leave_local_game();
            ctx.preferences = app.preferences().clone();
            ctx.status = "Left the session".to_string();
        }
    }
}

/// Leaves the match screen: the victory/defeat story after a game over
/// (`menu.cpp:495-512`), otherwise straight back to the main menu.
///
/// The driver calls it either at once or — for a match whose panel is open — after
/// the `MenuLandingSequence::ClosePanel` animation
/// (`game_manager.cpp:2013`, `menulandingsequence.cpp:141`).
#[cfg(feature = "sdl")]
pub(crate) fn leave_session(
    app: &mut App,
    ctx: &mut UiContext,
    music: &mut MusicDirector,
    screen: &mut Screen,
    story_next: &mut Option<StoryContinuation>,
    active_mission: &mut Option<max_assets::MissionDescriptor>,
) {
    // `menu.cpp:495-512`: after the game-over screen the mission's
    // victory/defeat story is shown before the wrap-up returns to
    // the main menu. Any other `LeaveSession` stays immediate.
    let story = if matches!(screen, Screen::GameOver) {
        let descriptor = active_mission.clone().or_else(|| {
            let category = app.state_ref().mission_category();
            let index = usize::from(app.state_ref().mission_index()).checked_sub(1)?;
            ctx.missions
                .as_deref()?
                .missions(category)
                .get(index)
                .cloned()
        });
        let victory = app
            .local()
            .and_then(|local| local.outcome.as_ref())
            .is_some_and(|outcome| outcome.victory);
        let kind = if victory {
            StoryKind::Victory
        } else {
            StoryKind::Defeat
        };
        let data_dir = app
            .config()
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();

        StoryScreen::for_mission(
            descriptor.as_ref(),
            kind,
            usize::from(app.state_ref().mission_index()),
            app.assets().map(|assets| &assets.max_res),
            &data_dir,
        )
    } else {
        None
    };

    match story {
        Some(mut story_screen) => {
            ctx.status = start_story_music(music, &mut ctx.audio, &mut story_screen);
            *screen = Screen::MissionStory(Box::new(story_screen));
            *story_next = Some(StoryContinuation::LeaveSession);
        }
        None => {
            *story_next = None;
            *active_mission = None;
            *screen = Screen::MainMenu;
            // `menu.cpp:518-545`: the wrap-up of a won campaign mission
            // advances `last_campaign` in `App::preferences`; the menu reads
            // the mirror, so it must follow the application.
            app.leave_local_game();
            ctx.preferences = app.preferences().clone();
            ctx.status = "Left the session".to_string();
        }
    }
}

/// Appends to the `.qa` file on exit (trailing `type`/`wait`, final
/// comment) and prints the resulting path. Without `--record` — no-op.
#[cfg(feature = "sdl")]
pub(crate) fn finish_recording(recorder: &mut Option<Recorder>) -> Result<()> {
    let Some(recorder) = recorder.as_mut() else {
        return Ok(());
    };

    if let Some(path) = recorder.finish().context("финализация записи")? {
        println!("RECORD: сохранено {}", path.display());
    }

    Ok(())
}

/// Sets the window cursor by context (`Cursor_SetCursor`).
///
/// Menu/form/game list — `HANDPTR`; in a match — [`max_app::cursor::session_cursor`]
/// (map/panel/unit/order). Cursor resources are loaded from `MAX.RES`
/// (`CursorSet`), the palette — the window system palette (`FRAMEPIC`).
///
/// Dispatcher-generic: the menu loop passes `App<LocalDispatcher>`, the network
/// session sink `App<NetworkDispatcher>` — both drive the same table.
#[cfg(feature = "sdl")]
pub(crate) fn update_window_cursor<D: Dispatcher>(
    window: &mut max_render::sdl_window::SdlWindow,
    app: &App<D>,
    screen: &Screen,
    mouse: Option<(i32, i32)>,
) {
    let Some(assets) = app.assets() else {
        return;
    };
    let Some(cursors) = assets.cursors.as_ref() else {
        return;
    };

    let (cursor, frame) = if app.help_screen().is_some() {
        // `Cursor_SetCursor(CURSOR_HELP)` in `HelpMenu_Menu`.
        (max_app::CursorId::Help, 0)
    } else if app.research_menu().is_some() {
        // `ResearchMenu::ResearchMenu`: `Cursor_SetCursor(CURSOR_HAND)`.
        (max_app::CursorId::Hand, 0)
    } else if app.preferences_dialog().is_some() {
        // `OptionsMenu::OptionsMenu`: `Cursor_SetCursor(CURSOR_HAND)`.
        (max_app::CursorId::Hand, 0)
    } else {
        match screen {
            Screen::InSession { .. } => max_app::cursor::session_cursor(app, mouse),
            // `Cursor_SetCursor(CURSOR_HELP)` in `HelpMenu_Menu`.
            Screen::Help { .. } => (max_app::CursorId::Help, 0),
            // `GameManager_GetWindowCursor` on the landing screen: UNIT_GO over
            // a valid cell, UNIT_NO_GO over an invalid one, HANDPTR outside the map.
            Screen::PreGame(flow) => match &flow.stage {
                max_app::PreGameStage::Landing(landing) => match mouse {
                    Some((x, y)) => {
                        match max_app::landing::cursor_for_screen_point(landing, x, y) {
                            Some(cursor) => (cursor, 0),
                            None => (max_app::CursorId::Hand, 0),
                        }
                    }
                    None => (max_app::CursorId::Hand, 0),
                },
                _ => (max_app::CursorId::Hand, 0),
            },
            _ => (max_app::CursorId::Hand, 0),
        }
    };
    let palette = max_app::render::window_palette(assets);
    // `Cursor_DrawAttackPowerCursor` (`cursor.cpp:520-531`) and
    // `Cursor_DrawStealthActionChanceCursor` (`cursor.cpp:533-552`): the attack
    // cursor carries the expected damage bar of the shot at the unit under the
    // cursor, the steal/disable cursor the capture/disable success chance.
    // `GameManager_GetMilitaryCursor` (`game_manager.cpp:6216-6218`) draws the
    // attack bar for every `CURSOR_ENEMY`/`CURSOR_FAR_TARGET` result;
    // `GameManager_IsValidStealTarget`/`IsValidDisableTarget` (`:6125-6142`) draw
    // the chance bar before returning their cursor.
    let bar = match cursor {
        max_app::CursorId::Enemy | max_app::CursorId::FarTarget => {
            max_app::cursor::cursor_grid(app, mouse)
                .and_then(|grid| max_app::cursor::attack_power_under_cursor(app, grid))
                .map(max_app::cursor::CursorBar::AttackPower)
        }
        max_app::CursorId::Steal | max_app::CursorId::Disable => {
            max_app::cursor::cursor_grid(app, mouse)
                .and_then(|grid| max_app::cursor::stealth_chance_under_cursor(app, grid, cursor))
                .map(max_app::cursor::CursorBar::StealthChance)
        }
        _ => None,
    };
    let Some(image) = max_app::cursor::cursor_image_with_bar(cursors, &palette, cursor, frame, bar)
    else {
        return;
    };
    // The cache key carries the bar segments: the preview changes the image even
    // when the cursor id and its frame do not (`Cursor_RegenerateHardwareCursor`,
    // `cursor.cpp:486-518`, regenerates the SDL cursor after the indexed edit).
    let key = cursor.index() as u32
        | ((frame as u32) << 8)
        | (bar.map_or(0, max_app::cursor::CursorBar::cache_key) << 16);

    if let Err(error) = window.set_cursor_rgba(
        key,
        &image.rgba,
        image.width,
        image.height,
        image.hot_x,
        image.hot_y,
    ) {
        tracing::debug!("SDL-курсор: {error}");
    }
}

#[cfg(feature = "sdl")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_ui_session(
    runtime: &tokio::runtime::Runtime,
    app: &mut App,
    presentation: &mut WindowPresentation,
    screen: &Screen,
    request: &SessionRequest,
    player_name: String,
    max_turns: u32,
    reconnect: ReconnectPolicy,
    join_retry: JoinRetryPolicy,
    turn_wait: Duration,
    recorder: Option<&mut Recorder>,
) -> Result<NetworkReport> {
    let options = NetworkOptions {
        game_id: request.game_id.clone(),
        password: request.password.clone(),
        // A host found by packet-28 discovery is entered through the direct P2P
        // transport; `None` keeps the Horizon path (the legacy `JoinList` screen).
        endpoint: request.endpoint.clone(),
        // The lobby advertises the name of the Multiplayer Setup Menu field
        // (packets 35/36), not the launch configuration (F-a).
        player_name: Some(player_name),
        max_turns,
        reconnect,
        join_retry,
        turn_wait,
        lobby_timeout: max_app::net::UI_LOBBY_TIMEOUT,
        ..NetworkOptions::default()
    };
    let (width, height) = (app.config().screen_width, app.config().screen_height);
    // The guest waits for packet 34 on the Multiplayer Setup Menu; its menu
    // resources have to outlive the menu application (`run_network_with_sink`
    // replaces it with the network one).
    let menu = app.assets().and_then(|assets| assets.menu.clone());
    let world_dir = app
        .assets()
        .map(|_| max_app::assets::resolved_world_dir(app.config()));
    let mut sink = UiSessionSink {
        presentation,
        screen: screen.clone(),
        buffer: max_render::buffer::RgbaBuffer::new(width, height),
        status: String::new(),
        game_id: request.game_id.clone(),
        request: request.clone(),
        menu,
        world_dir,
        recorder,
        leaving: false,
        started: false,
        mouse: None,
        last_stage: None,
        setup_frame_at: None,
    };

    runtime.block_on(run_network_with_sink(app, &options, Some(&mut sink)))
}

/// Enters the match of a live host lobby created on the Multiplayer Setup Menu.
///
/// The `LiveHostGame` owns the runtime the ENet server was bound on, so the host
/// plays its team through the same [`UiSessionSink`] a guest uses
/// (`run_host_game_with_sink` is the host side of `run_network_with_sink`).
#[cfg(feature = "sdl")]
pub(crate) fn run_ui_host_session(
    game: max_app::host::LiveHostGame,
    presentation: &mut WindowPresentation,
    screen: &Screen,
    app: &App,
    recorder: Option<&mut Recorder>,
) -> Result<max_app::host::HostGameReport> {
    let (width, height) = (app.config().screen_width, app.config().screen_height);
    let game_id = format!("host:{}", game.lobby().host_node);
    let request = SessionRequest {
        game_id: game_id.clone(),
        password: None,
        endpoint: None,
    };
    let mut sink = UiSessionSink {
        presentation,
        screen: screen.clone(),
        buffer: max_render::buffer::RgbaBuffer::new(width, height),
        status: String::new(),
        game_id,
        request,
        menu: None,
        world_dir: None,
        recorder,
        leaving: false,
        started: false,
        mouse: None,
        last_stage: None,
        setup_frame_at: None,
    };

    game.run(Some(&mut sink))
}

/// Runs the match of a live host lobby that reached packet 34.
///
/// Returns `true` when a host session was entered: the caller's frame loop then
/// redraws the main menu (the match loop already presented its own frames).
#[cfg(feature = "sdl")]
pub(crate) fn run_pending_host_game(
    ctx: &mut UiContext,
    app: &App,
    presentation: &mut WindowPresentation,
    screen: &mut Screen,
    recorder: Option<&mut Recorder>,
) -> bool {
    let Some(game) = ctx.host_game.take() else {
        return false;
    };

    let status = match run_ui_host_session(game, presentation, screen, app, recorder) {
        Ok(report) => {
            println!(
                "UI: хост-сессия завершена — ходов {}, тиков {}, рассинхронов {}",
                report.turns_finished, report.ticks, report.desyncs
            );
            format!(
                "Host session finished: turns={} ticks={}",
                report.turns_finished, report.ticks
            )
        }
        Err(error) => {
            eprintln!("maxgame: UI host session: {error:#}");
            format!("Host session failed: {error:#}")
        }
    };

    *screen = Screen::MainMenu;
    ctx.status = status;

    true
}
