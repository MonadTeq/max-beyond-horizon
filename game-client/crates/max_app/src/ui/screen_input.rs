//! The screen input dispatcher: main menu, join list and create form.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

impl Screen {
    /// Handles input and advances the state machine.
    ///
    /// Returns [`Transition::StartSession`] when the game is created/selected:
    /// the caller (`main.rs`) executes the network loop, not the UI core. Network
    /// errors remain in [`UiContext::status`], the screen does not change.
    pub fn handle_input(&mut self, ctx: &mut UiContext, event: InputEvent) -> Transition {
        if let InputEvent::MouseMove(x, y) = event {
            ctx.mouse = Some(Point::new(x, y));
            crate::press::track(x, y);
        }
        if let InputEvent::MouseClick(x, y) = event {
            ctx.mouse = Some(Point::new(x, y));
            crate::press::arm(x, y);
        }
        if let InputEvent::MouseRelease(x, y) = event {
            crate::press::release(x, y);
        }

        // GNW button semantics of the menu screens: a press over a button only arms
        // the `*D` picture, the action runs on the release over the same button
        // (`button.c:478-503`, `:670-760`). List rows are not GNW buttons and keep
        // their press handling; the `OptionsMenu` sliders are the press exception
        // (`optionsmenu.cpp:663-667`).
        let event = match event {
            InputEvent::MouseClick(x, y) => {
                if self.menu_control_at(ctx, x, y).is_some()
                    && !self.menu_control_acts_on_press(x, y)
                {
                    return Transition::None;
                }

                event
            }
            InputEvent::MouseRelease(x, y) => match self.menu_control_at(ctx, x, y) {
                Some(release) => {
                    let same = crate::press::origin().is_some_and(|(origin_x, origin_y)| {
                        self.menu_control_at(ctx, origin_x, origin_y) == Some(release)
                    });

                    if same {
                        InputEvent::MouseClick(x, y)
                    } else {
                        return Transition::None;
                    }
                }
                // A screen without registered buttons (setup/start phases): the
                // release still reaches it, the screen itself decides.
                None => event,
            },
            other => other,
        };

        // Help mode/window (`HelpMenu_Menu` + `HelpMenu`): only it receives
        // input. A click on an element with a `help.json` entry opens the window;
        // `Esc`/RMB/`?` close the window (return to the mode) or the mode itself.
        if matches!(self, Self::Help { .. }) {
            let mut exit = false;

            if let Self::Help { help, mode, .. } = self {
                match event {
                    InputEvent::MouseMove(..)
                    | InputEvent::MouseRelease(..)
                    | InputEvent::MouseDoubleClick(..)
                    | InputEvent::MouseWheel(..) => {}
                    InputEvent::MouseClick(x, y) => {
                        if let Some(window) = help.as_mut() {
                            if window.input(InputEvent::MouseClick(x, y)) == HelpAction::Close {
                                *help = None;
                            }
                        } else if let Some(window) = mode.click(x, y) {
                            *help = Some(window);
                            ctx.click();
                        }
                    }
                    InputEvent::RightClick(..) => {
                        if help.is_some() {
                            *help = None;
                        } else {
                            exit = true;
                        }
                    }
                    InputEvent::Key(Key::Escape) | InputEvent::Key(Key::Char('?')) => {
                        if help.is_some() {
                            *help = None;
                        } else {
                            exit = true;
                        }
                    }
                    InputEvent::Key(key) => {
                        if let Some(window) = help.as_mut() {
                            if window.input(InputEvent::Key(key)) == HelpAction::Close {
                                *help = None;
                            }
                        }
                    }
                }
            }

            if exit {
                if let Self::Help { screen, .. } = std::mem::replace(self, Self::MainMenu) {
                    *self = *screen;
                }
            }

            return Transition::None;
        }

        if matches!(self, Self::MainMenu) {
            return self.handle_main_menu(ctx, event);
        }
        if matches!(self, Self::Preferences(_)) {
            return self.handle_preferences(ctx, event);
        }
        if matches!(self, Self::MultiplayerMenu) {
            return self.handle_multiplayer_menu(ctx, event);
        }
        if matches!(self, Self::SaveLoad { .. }) {
            return self.handle_save_load_menu(ctx, event);
        }
        if matches!(self, Self::NetworkMenu(_)) {
            return self.handle_network_menu(ctx, event);
        }
        if matches!(self, Self::NetworkOptions { .. }) {
            return self.handle_network_options(ctx, event);
        }
        if matches!(self, Self::ClanSelect { .. }) {
            return self.handle_clan_select(ctx, event);
        }
        if matches!(self, Self::NewGameMenu { .. }) {
            return self.handle_new_game_menu(ctx, event);
        }
        if matches!(self, Self::MissionSelect(_)) {
            return self.handle_mission_select(ctx, event);
        }
        if matches!(self, Self::NetworkScenario { .. }) {
            return self.handle_network_scenario(ctx, event);
        }
        if matches!(self, Self::LocalSetup(_)) {
            return self.handle_local_setup(ctx, event);
        }
        if matches!(self, Self::PreGame(_)) {
            return self.handle_pregame(ctx, event);
        }
        if matches!(self, Self::GameOver) {
            return match event {
                InputEvent::Key(Key::Enter) | InputEvent::Key(Key::Escape) => {
                    Transition::LeaveSession
                }
                InputEvent::MouseClick(x, y) if winloss::ok_at(x, y) => Transition::LeaveSession,
                _ => Transition::None,
            };
        }
        if matches!(self, Self::MissionStory(_)) {
            // `menu_draw_mission_story_screen`: Enter/Esc close the text window, the
            // videos play, any key/click aborts a movie. The driver resumes its own
            // action (enter the match / leave to the menu) on `StoryFinished`.
            if let Self::MissionStory(screen) = self {
                return match screen.input(event) {
                    StoryAction::None => Transition::None,
                    StoryAction::Finished => Transition::StoryFinished,
                };
            }
        }
        if matches!(self, Self::Introduction(_)) {
            // MVE: like `mve_cb_ctl` in the original — any key or left/right *press*
            // interrupts and returns to the main menu (`movie.cpp:64-72`:
            // `input > 0 || (mouse_get_buttons() & (MOUSE_PRESS_LEFT | MOUSE_PRESS_RIGHT))`).
            // A left-button **release** is not an interrupt: it is the tail of the
            // click/Enter that started the movie, and closing on it made the
            // introduction flash by.
            return match event {
                InputEvent::MouseMove(..) | InputEvent::MouseRelease(..) => Transition::None,
                _ => {
                    *self = Self::MainMenu;
                    ctx.status = "Introduction closed".to_string();
                    Transition::None
                }
            };
        }
        if matches!(self, Self::Credits(_)) {
            return self.handle_credits(ctx, event);
        }

        match event {
            InputEvent::Key(Key::Escape) => Transition::LeaveSession,
            _ => Transition::None,
        }
    }
    /// One screen animation step (`dt` seconds; `dt <= 0` — the screen stands still).
    ///
    /// [`Screen::Credits`] scrolls, [`Screen::Introduction`] and
    /// [`Screen::MissionStory`] advance their MVE movies. Returns `true` if the show
    /// is over and the screen should close (in C++ `menu_credits_menu_loop` exits on
    /// `height_offset <= bounds.uly`; `Movie_Play` returns when the movie ends).
    pub fn advance(&mut self, dt: f32) -> bool {
        if let Self::Credits(screen) = self {
            screen.advance(dt);

            return screen.finished();
        }

        if let Self::Introduction(screen) = self {
            return screen.advance(dt);
        }

        if let Self::MissionStory(screen) = self {
            // `true` — the last `Movie_Play` of the story has ended.
            return screen.advance(dt);
        }

        false
    }
    pub(crate) fn handle_main_menu(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let ui = build_main_menu(ctx.width, ctx.height, &ctx.status, ctx.mouse, ctx.focus);
        let mut activate: Option<usize> = None;

        match event {
            InputEvent::MouseMove(..) => {}
            InputEvent::MouseRelease(..) => {}
            InputEvent::MouseDoubleClick(..) => {}
            InputEvent::RightClick(..) => {}
            InputEvent::MouseWheel(..) => {}
            InputEvent::MouseClick(x, y) => {
                let point = Point::new(x, y);

                if let Some(index) = hit_test(&ui, point) {
                    if let Some(action_index) = MAIN_ACTIONS.iter().position(|&item| item == index)
                    {
                        ctx.focus = action_index;
                        activate = Some(index);
                    }
                }
            }
            InputEvent::Key(key) => match key {
                Key::Up => {
                    let count = MAIN_ACTIONS.len();
                    ctx.focus = (ctx.focus + count - 1) % count;
                }
                Key::Down | Key::Tab => ctx.focus = (ctx.focus + 1) % MAIN_ACTIONS.len(),
                Key::Enter => {
                    activate = Some(MAIN_ACTIONS[ctx.focus.min(MAIN_ACTIONS.len() - 1)]);
                }
                Key::Escape => return Transition::Quit,
                Key::Char(character) => match character.to_ascii_lowercase() {
                    'c' => activate = Some(MAIN_CREATE),
                    'l' => activate = Some(MAIN_LOAD),
                    'j' => activate = Some(MAIN_JOIN),
                    's' => activate = Some(MAIN_SETUP),
                    'i' => activate = Some(MAIN_INTRO),
                    'r' => activate = Some(MAIN_CREDITS),
                    'q' => return Transition::Quit,
                    _ => {}
                },
                _ => {}
            },
        }

        if activate.is_some() {
            ctx.click();
        }

        match activate {
            Some(MAIN_CREATE) => {
                // M-SP: `New Game` opens the submenu (`menu_new_game_menu_loop`,
                // `menu.cpp:2171`) — Training/Scenario/Custom/Multiplayer
                // Scenario/Campaign/Tips/Cancel. `Custom` leads to the local match
                // setup (`menu_custom_game_menu`: Options → Planet → Players).
                *self = Self::NewGameMenu { tips: None };
                ctx.status = "New game: choose a mission category".to_string();
                Transition::None
            }
            Some(MAIN_LOAD) => {
                // `GNW_KB_KEY_SHIFT_L` (`menu.cpp:2603-2619`):
                // `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM, false)` — the
                // load-only `LOADPIC` window over the single-player slots. A pick
                // sets `game_file_number` and starts the match through
                // `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`; the driver does
                // that on `Transition::LoadSave`, the window itself never touches
                // the match.
                let menu = crate::saveload::SaveLoadMenu::new(
                    crate::saveload::SaveLoadMode::Load,
                    MissionCategory::Custom,
                    ctx.save_dir.clone(),
                );
                let origin = Box::new(std::mem::replace(self, Self::MainMenu));

                *self = Self::SaveLoad {
                    menu: Box::new(menu),
                    origin,
                    purpose: SaveLoadPurpose::LoadGame(Box::default()),
                };
                ctx.status = "Load Game: choose a slot (Enter/Esc)".to_string();
                Transition::None
            }
            Some(MAIN_JOIN) => {
                // `Multiplayer Game` → `Multiplayer Menu` (`menu.cpp:2361`):
                // Host/Join/Hot Seat Game/Hot Seat Scenarios/Load Hot Seat/Cancel.
                *self = Self::MultiplayerMenu;
                ctx.status = "Multiplayer: Host, Join or Hot Seat Game".to_string();
                Transition::None
            }
            Some(MAIN_SETUP) => {
                // `menu_setup_window()` (`menu.cpp:2331`) → `OptionsMenu(SETUPPIC)`:
                // only the `setup` section (sound/video/autosave/network/name), over
                // the main menu, as a separate `PREFSPIC` window. The video rows get
                // the presentation the window currently runs and the adapters the
                // GPU probe reported.
                let dialog = PreferencesDialog::new(
                    PreferencesVariant::Setup,
                    ctx.preferences.clone(),
                    preferences::PreferencesInfo::default(),
                )
                .with_video(ctx.video)
                .with_adapters(ctx.gpu_adapters.clone(), ctx.gpu_adapter.clone());
                *self = Self::Preferences(Box::new(dialog));
                ctx.status = "Setup: Done saves, Cancel reverts".to_string();
                Transition::None
            }
            Some(MAIN_INTRO) => {
                // `Movie_PlayIntro` (`menu.cpp:2666`): the MVE video `INTROFLC`
                // (file `maxint.mve`). Frame 0 is decoded immediately so that
                // `shot`/`dt = 0` are deterministic; Esc/click — back to the menu.
                // C3: the audio track and the `INTROSUB` captions are optional layers.
                let screen = intro::IntroScreen::with_media(
                    ctx.intro_mve_path.clone(),
                    ctx.intro_subtitles.clone(),
                );
                let subtitles = match screen.subtitles() {
                    Some(track) => format!(", субтитры {} ({} шт.)", track.language(), track.len()),
                    None => ", субтитров нет".to_string(),
                };
                let audio = match screen.audio_format() {
                    Some(format) => format!(
                        ", звук {} Гц/{}/{} бит",
                        format.sample_rate,
                        if format.channels == 2 {
                            "стерео"
                        } else {
                            "моно"
                        },
                        format.bits
                    ),
                    None => ", без звука".to_string(),
                };
                ctx.status = if screen.is_loaded() {
                    format!(
                        "Introduction: maxint.mve — кадр {}{subtitles}{audio} (Esc)",
                        screen.frame_index()
                    )
                } else if let Some(error) = screen.error() {
                    format!("Introduction: {error} — Esc returns")
                } else {
                    "Introduction: maxint.mve не найден — Esc returns".to_string()
                };
                *self = Self::Introduction(screen);
                Transition::None
            }
            Some(MAIN_CREDITS) => {
                // `menu_credits_menu_loop` (`menu.cpp:1332`) — credits scrolling
                // over `CREDITS` 640×480; Esc/any key closes the screen.
                *self = Self::Credits(credits::CreditsScreen::new());
                ctx.status = "Credits: Esc returns to the menu".to_string();
                Transition::None
            }
            Some(MAIN_QUIT) => Transition::Quit,
            _ => Transition::None,
        }
    }
}
