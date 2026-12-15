//! Window event handling of the SDL UI loop.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// Starts a local match with the given setup and enters its session screen.
///
/// The same entry is used by the input transitions and by the start-phase frame
/// clock when a deferred landing click completes its ring expansion.
pub(crate) fn start_local_match(
    app: &mut App<max_core::universe::LocalDispatcher>,
    ctx: &mut UiContext,
    screen: &mut Screen,
    setup: &max_app::local::LocalSetup,
) {
    // M-SP: start of a local match (Options → Planet → Players).
    match app.start_local_game(setup) {
        Ok(()) => {
            ctx.status = String::new();
            *screen = Screen::InSession {
                request: SessionRequest {
                    game_id: "local".to_string(),
                    password: None,
                    endpoint: None,
                },
            };
            // `GameManager_LandingSequence.OpenPanel()`
            // (`game_manager.cpp:1907`): the first frame of the match
            // uncovers the left panel with `IOPEN0` and starts the
            // arrival zoom 4 → 64.
            app.begin_match_landing_sequence();
        }
        Err(error) => {
            eprintln!("maxgame: local game: {error}");
            ctx.status = format!("Local game: {error}");
            // The start failed (e.g., no planet data for the
            // phases) — we return to the menu instead of staying on the
            // empty PreGame screen.
            *screen = Screen::MainMenu;
        }
    }
}

/// Advances the start-phase presentation clock (the landing ring expansion) and
/// applies the resulting transition.
pub(crate) fn advance_start_phases(
    app: &mut App<max_core::universe::LocalDispatcher>,
    ctx: &mut UiContext,
    screen: &mut Screen,
    dt: f32,
) {
    // A valid click confirms when the expansion ends
    // (`GameManager_DrawProximityZones`).
    let transition = screen.advance_start_phases(dt);
    if let Transition::StartLocal(setup) = transition {
        start_local_match(app, ctx, screen, &setup);
    }
}

/// Handles one batch of window events. `true` asks the caller to leave the loop.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_window_events(
    events: Vec<WindowInput>,
    app: &mut App<max_core::universe::LocalDispatcher>,
    ctx: &mut UiContext,
    screen: &mut Screen,
    presentation: &mut WindowPresentation,
    mouse: &mut Option<(i32, i32)>,
    pending: &mut Option<SessionRequest>,
    active_mission: &mut Option<max_assets::MissionDescriptor>,
    story_next: &mut Option<StoryContinuation>,
    music: &mut MusicDirector,
    recorder: &mut Option<Recorder>,
    settings_path: &std::path::Path,
    leaving_after_panel_close: &mut bool,
) -> Result<bool> {
    for event in events {
        let input = input_event(event);

        // The window now shows the game frame itself: no menu bar is drawn
        // above it, and an event goes to the screen in the original 640×480
        // coordinates unchanged. The video settings live in the game's
        // `Setup` dialog (`Transition::SetVideo`).

        if std::env::var_os("MAX_DEBUG_INPUT").is_some() {
            let name = match &*screen {
                Screen::MainMenu => "MainMenu",
                Screen::Preferences(_) => "Preferences",
                Screen::LocalSetup(_) => "LocalSetup",
                Screen::NewGameMenu { .. } => "NewGameMenu",
                Screen::MissionSelect(_) => "MissionSelect",
                Screen::NetworkScenario { .. } => "MissionSelect",
                Screen::InSession { .. } => "InSession",
                Screen::GameOver => "GameOver",
                Screen::MissionStory(_) => "MissionStory",
                Screen::Introduction(_) => "Introduction",
                Screen::Credits(_) => "Credits",
                Screen::Help { .. } => "Help",
                _ => "Other",
            };
            // Match modal windows: by these fields the live UI test
            // (`cicd/scripts/ui-test-allocate.ps1`) understands that the extraction
            // allocation dialog opened/closed.
            let alloc = if app.alloc_menu().is_some() {
                "alloc=open"
            } else {
                "alloc=closed"
            };
            // X-FER (`TransferMenu`, `XFERPIC`) — for the live UI test.
            let transfer = if app.transfer_menu().is_some() {
                "xfer=open"
            } else {
                "xfer=closed"
            };
            // `BuildMenu` (`buildmenu`): the live construction test uses it
            // (`cicd/scripts/ui-probe-build.ps1`) to see that the screen opened.
            let build = if app.build_menu().is_some() {
                "build=open"
            } else {
                "build=closed"
            };
            // Site selection mode (`ORDER_STATE_SELECT_SITE`): the live test
            // checks by this line that the ghost anchor always covers
            // the builder's cell (C++ `GameManager_GetBuilderUnitCursor`).
            let site = match app.build_site() {
                Some(site) => format!(
                    "site=open@{},{} cursor={},{} valid={}",
                    site.anchor.x,
                    site.anchor.y,
                    site.cursor.x,
                    site.cursor.y,
                    u8::from(site.valid(app.state_ref()))
                ),
                None => "site=closed".to_string(),
            };
            // `Preferences`/`Setup` (`OptionsMenu`): the live test
            // (`cicd/scripts/ui-test-prefs.ps1`) checks opening/closing.
            let preferences =
                if app.preferences_dialog().is_some() || matches!(screen, Screen::Preferences(_)) {
                    "prefs=open"
                } else {
                    "prefs=closed"
                };
            eprintln!(
                "[in] screen={name} event={input:?} {alloc} {transfer} {build} {site} {preferences} \
                 effects={} sound={}",
                u8::from(app.effects_enabled()),
                u8::from(app.sound_enabled())
            );
        }

        if let Some(recorder) = recorder.as_mut() {
            recorder.record(
                input,
                RecordContext {
                    in_session: matches!(screen, Screen::InSession { .. }),
                    text_open: app.hud().chat.is_active(),
                },
            );
        }

        if let InputEvent::MouseMove(x, y) = input {
            *mouse = Some((x, y));
            // The position is needed both for drawing (menu button and M-HS turn-transition
            // window highlighting) and not only for input.
            ctx.mouse = Some(max_render::ui::Point::new(x, y));
        }

        // Inside a session input goes to the HUD (`handle_session_input`): selection,
        // orders 38/08, End Turn/Menu buttons. In the menu — the screen machine.
        // The press feedback is armed for both paths (the menu screens draw the
        // same `*D` pictures through `menu::draw_image_button`).
        match input {
            InputEvent::MouseClick(x, y) => app.note_button_press(x, y),
            InputEvent::MouseMove(x, y) => app.track_button_pointer(x, y),
            InputEvent::MouseRelease(x, y) => app.release_button_press_at(x, y),
            _ => {}
        }

        let screen_before = std::mem::discriminant(&*screen);
        let in_session = matches!(screen, Screen::InSession { .. });
        let transition = if in_session {
            handle_session_input(app, input)
        } else {
            screen.handle_input(ctx, input)
        };

        // A menu click that changed the screen: the pressed picture belonged to
        // the old screen, do not light up a same-position button of the new one.
        if std::mem::discriminant(&*screen) != screen_before {
            app.clear_button_press();
        }

        // Campaign stage 3a: `GameSetupMenu_Menu` (`menu.cpp:1972-1977`) writes a
        // `last_campaign` above the mission list back to the settings. The menu
        // layer only reports the clamp, the driver applies it.
        if let Some(last_campaign) = ctx.campaign_clamp.take() {
            app.apply_campaign_clamp(last_campaign);
        }

        // UI sounds (`Sfx`): voices — by `disable_voice`, effects — by
        // `disable_fx`/volume (C++ `SoundManager::PlaySfx`).
        play_ui_sounds(app, &mut ctx.audio);

        // Combat sounds are **not** drained here: they belong to the frame of
        // the shot, not to an input event — see the frame-level
        // `App::present_combat_audio` call after the simulation steps below.

        match transition {
            Transition::None => {}
            Transition::Quit => {
                finish_recording(recorder)?;
                return Ok(true);
            }
            Transition::LeaveSession => {
                // `GameManager_GameLoopCleanup` (`game_manager.cpp:2013`) —
                // `MenuLandingSequence::ClosePanel()`: the panel cover halves
                // slide back over the interface (with `ICLOS0`) before the match
                // screen is left, so the leave is deferred until they are down.
                //
                // Only a visible match frame animates: on `GameOver` the panel
                // is not on screen any more, and a session whose panel never
                // opened (a failed network start, an already covered panel)
                // leaves at once — the oracle's
                // `GameManager_DisplayControlsInitialized` guard
                // (`menulandingsequence.cpp:142`). A repeated `LeaveSession`
                // while the animation runs is the same request, not a new one.
                if *leaving_after_panel_close {
                    // The close is already running: the frame loop leaves when it
                    // is over.
                } else if matches!(screen, Screen::InSession { .. }) && app.close_panel() {
                    *leaving_after_panel_close = true;
                } else {
                    leave_session(app, ctx, music, screen, story_next, active_mission);
                }
            }
            Transition::StoryFinished => {
                finish_story_screen(screen, story_next, active_mission, app, ctx, music);
            }
            Transition::ApplyPreferences(preferences) => {
                // `OptionsMenu` `Done`: the values are already saved in
                // `preferences.ini`; we apply them to the application and the audio layer.
                ctx.player_name = preferences.player_name.clone();
                app.set_preferences(*preferences);
                app.persist_preferences();
                ctx.preferences = app.preferences().clone();
                ctx.audio.set_enabled(app.sound_enabled());
                ctx.audio.set_volume(app.preferences().sound_volume());
            }
            Transition::SetVideo(video) => {
                // The `Setup` dialog's video rows: presentation only. The
                // chosen standard target reopens the window at its exact
                // size (and its `S`); `App`, the session and `screen` are
                // untouched.
                let target = video.resolution;
                let previous_target = presentation.video_choice().resolution;

                if previous_target != target {
                    if let Err(error) = presentation.apply_video(video, app.assets()) {
                        eprintln!("UI: смена разрешения: {error:#}");
                    }
                }
                presentation.set_aa(video.aa);
                presentation.set_bloom(video.bloom);
                presentation.set_filter(video.filter);
                // The wide frame follows the running presentation: re-resolve it
                // after every video choice (a resolution change, a filter-only
                // change or a fullscreen launch must not leave the App on the
                // native 640×480 frame).
                presentation.sync_widescreen(app);
                // The dialog keeps showing what the window really runs: a
                // refused reopen must not leave a lie on screen.
                ctx.video = presentation.video_choice();
                if let Screen::Preferences(dialog) = screen {
                    dialog.set_video(ctx.video);
                }
            }
            Transition::SetGpuAdapter(adapter) => {
                // The `Setup` dialog's `GPU adapter` row: presentation only.
                // The AA device is recreated on the chosen adapter
                // (`display.gpu_adapter`) and the choice is written back to
                // `settings.jsonc`, so it survives the restart.
                if let Err(error) = presentation.apply_gpu_adapter(adapter, Some(settings_path)) {
                    eprintln!("UI: GPU-адаптер: {error}");
                }
                ctx.gpu_adapters = presentation.gpu_adapter_names();
                ctx.gpu_adapter = presentation.gpu_adapter();
                if let Screen::Preferences(dialog) = screen {
                    dialog.set_adapters(ctx.gpu_adapters.clone(), ctx.gpu_adapter.clone());
                }
            }
            Transition::StartLocal(setup) => {
                start_local_match(app, ctx, screen, &setup);
            }
            Transition::LoadSave { path, setup } => {
                // `Load Game`/`Load Hot Seat Game` —
                // `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`
                // (`menu.cpp:2409-2411`, `:2606-2611`): the V70 loader with the setup
                // of the window (for `Custom`/`HotSeat` the saved team types decide
                // the turn machine).
                let loaded = std::fs::read(&path)
                    .map_err(|error| format!("load {}: {error}", path.display()))
                    .and_then(|bytes| app.start_local_game_from_save(&setup, &bytes));

                match loaded {
                    Ok(()) => {
                        ctx.status = String::new();
                        *screen = Screen::InSession {
                            request: SessionRequest {
                                game_id: "local".to_string(),
                                password: None,
                                endpoint: None,
                            },
                        };
                        app.begin_match_landing_sequence();
                    }
                    Err(error) => {
                        eprintln!("maxgame: load: {error}");
                        ctx.status = format!("Load: {error}");
                        *screen = Screen::MainMenu;
                    }
                }
            }
            Transition::StartMission(request) => {
                // Campaign stage 2: the `GameSetupMenu` chose a mission; the start
                // goes through the stage-1 flow (`start_mission_from_registry`),
                // never by mutating the match in the UI.
                let started = match ctx.missions.as_deref() {
                    None => Err(
                        "mission registry is unavailable (PATCHES.RES is not loaded)".to_string(),
                    ),
                    Some(registry) => {
                        let setup = request.setup_for(&ctx.player_name);

                        app.start_mission_from_registry(
                            registry,
                            request.category,
                            request.index,
                            &setup,
                        )
                    }
                };

                match started {
                    Ok(start) => {
                        ctx.status = String::new();
                        // `GameSetupMenu_Menu` (`menu.cpp:2058`): the chosen
                        // mission is the persistent `game_file_number`.
                        app.persist_preferences();
                        println!(
                            "UI: миссия {} — {} ({:?}), файл {}",
                            start.tag,
                            start.title,
                            start.category,
                            start.path.display()
                        );
                        // Campaign stage 3b: keep the descriptor of the loaded
                        // mission (`MissionManager::GetMission`) for the
                        // victory/defeat story after the match.
                        *active_mission = ctx.missions.as_deref().and_then(|registry| {
                            registry
                                .missions(request.category)
                                .get(request.index)
                                .cloned()
                        });

                        let data_dir = app
                            .config()
                            .max_res
                            .parent()
                            .map(std::path::Path::to_path_buf)
                            .unwrap_or_default();
                        let story = active_mission.as_ref().and_then(|descriptor| {
                            StoryScreen::for_mission(
                                Some(descriptor),
                                StoryKind::Intro,
                                usize::from(start.mission_index),
                                app.assets().map(|assets| &assets.max_res),
                                &data_dir,
                            )
                        });

                        match story {
                            Some(mut story_screen) => {
                                // The match is already loaded: the story is a
                                // presentation screen before the session, so a
                                // missing story file can never block the start.
                                ctx.status =
                                    start_story_music(music, &mut ctx.audio, &mut story_screen);
                                *screen = Screen::MissionStory(Box::new(story_screen));
                                *story_next = Some(StoryContinuation::EnterSession);
                            }
                            None => {
                                *story_next = None;
                                *screen = Screen::InSession {
                                    request: SessionRequest {
                                        game_id: "local".to_string(),
                                        password: None,
                                        endpoint: None,
                                    },
                                };
                                // `GameManager_LandingSequence.OpenPanel()`
                                // (`game_manager.cpp:1907`): the first frame of
                                // the loaded mission uncovers the left panel and
                                // starts the arrival zoom.
                                app.begin_match_landing_sequence();
                            }
                        }
                    }
                    Err(error) => {
                        // The list stays on screen with the reason (condition 5):
                        // a missing file is visible, not a silent menu reset.
                        eprintln!("maxgame: mission: {error}");
                        ctx.status = format!("Mission: {error}");
                    }
                }
            }
            Transition::StartSession(request) => {
                *pending = Some(request);
                break;
            }
        }
    }

    Ok(false)
}
