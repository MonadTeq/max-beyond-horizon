//! Pre-game screens: splash, credits, local setup and the join list.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Startup screen for `main.rs` and the startup tests (see [`Screen::startup`]).
pub fn startup_screen(intro: Option<PathBuf>, subtitles: Option<SubtitleTrack>) -> Screen {
    Screen::startup(intro, subtitles)
}

/// `V_M278` — «Select starting location.» (`GameManager_SelectStartingLocation`,
/// `game_manager.cpp:1341-1342`). The menu layer has no `Sfx` queue (it plays
/// directly), so the voice obeys `disable_voice` here.
fn announce_landing_site(ctx: &mut UiContext) {
    if ctx.preferences.voice_enabled() {
        let _ = ctx
            .audio
            .play_once(crate::sfx::Sfx::SelectStartingLocation.tag());
    }
}

impl Screen {
    /// Startup screen: the intro movie when it is readable, otherwise the main menu.
    ///
    /// Oracle `main.cpp:39-46` — `Movie_PlayIntro()` runs before the main menu loop;
    /// a missing/unreadable `INTROFLC` (`maxint.mve`) is skipped silently and the
    /// client opens on the menu. The startup path never shows the `Introduction`
    /// placeholder (`IntroScreen` with no data), so `Screen::MainMenu` is returned
    /// for both `None` and a non-existent path.
    pub fn startup(intro: Option<PathBuf>, subtitles: Option<SubtitleTrack>) -> Self {
        let Some(path) = intro else {
            return Self::MainMenu;
        };

        if !path.is_file() {
            return Self::MainMenu;
        }

        let screen = intro::IntroScreen::with_media(Some(path), subtitles);
        if screen.is_loaded() {
            Self::Introduction(screen)
        } else {
            Self::MainMenu
        }
    }
    /// Input on the credits screen: `KP-`/`KP+` change the speed (in the client — `-`/`+`),
    /// any other key or click closes the screen (`menu_credits_menu_loop`).
    ///
    /// A left-button **release** is the tail of the click that opened the screen: the
    /// oracle loop reads `get_input()` (`menu.cpp:1637-1652`), and a release without a
    /// registered button produces no input there; closing on it made the credits
    /// disappear immediately.
    pub(crate) fn handle_credits(&mut self, ctx: &mut UiContext, event: InputEvent) -> Transition {
        let Self::Credits(screen) = self else {
            return Transition::None;
        };
        let mut close = false;

        match event {
            InputEvent::MouseMove(..) | InputEvent::MouseRelease(..) => {}
            InputEvent::Key(Key::Char('+')) | InputEvent::Key(Key::Char('=')) => screen.faster(),
            InputEvent::Key(Key::Char('-')) | InputEvent::Key(Key::Char('_')) => screen.slower(),
            _ => close = true,
        }

        if close {
            // Return to the main menu (in C++ the credits loop simply ends).
            ctx.status = "Credits closed".to_string();
            *self = Self::MainMenu;
        }

        Transition::None
    }
    /// Input on the M-SP setup screen (`Options` → `Planet` → `Players`).
    pub(crate) fn handle_local_setup(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let Self::LocalSetup(form) = self else {
            return Transition::None;
        };

        let transition = form.handle_input(event, ctx.width, ctx.height);
        let hot_seat = form.hot_seat;
        // The chosen mission when these screens configure a scenario
        // (`GameSetupMenu_Menu`, `menu.cpp:2074-2093`).
        let scenario = form.mission.clone();

        match transition {
            SetupTransition::None => Transition::None,
            SetupTransition::Back => {
                // A scenario's screens return to its list (`GameSetupMenu_Menu`
                // continues after a cancelled `ChoosePlayerMenu`).
                if let Some(request) = &scenario {
                    let mut list =
                        MissionSelectForm::new_mode(request.category, request.single_player);
                    list.selected = request.index;
                    list.page = request.index / gamesetupmenu::MISSIONS_PER_PAGE
                        * gamesetupmenu::MISSIONS_PER_PAGE;
                    *self = Self::MissionSelect(list);
                    ctx.status = "Scenario: choose a mission, Enter starts".to_string();
                    return Transition::None;
                }

                // Esc/Cancel returns where it came from: to `Multiplayer
                // Menu` for hot-seat (`menu_custom_game_menu`), otherwise to the
                // `New Game` submenu — the custom game is opened from there
                // (`menu_new_game_menu_loop` continues after a cancelled custom game).
                let back = if hot_seat {
                    Self::MultiplayerMenu
                } else {
                    Self::NewGameMenu { tips: None }
                };
                *self = back;
                ctx.status = "New game cancelled".to_string();
                Transition::None
            }
            SetupTransition::Start(setup) => {
                // A mission already carries its world, its units and its start
                // position: no `CargoMenu`/`SelectSite` phases, the V70 load is the
                // start (`GAME_STATE_10_LOAD_GAME` → `GAME_STATE_11_TURN_ACTIVE`,
                // `game_manager.cpp:1929-1961`).
                if let Some(mut request) = scenario {
                    request.setup = Some(setup);
                    ctx.status.clear();

                    return Transition::StartMission(Box::new(request));
                }

                // Start phases: mobilization and landing point selection — before the match,
                // like `GameManager_PlayerMissionSetup` in C++.
                let flow = PreGameFlow::start(form.clone(), *setup, &ctx.world_dir);
                let finished = flow.finished();
                let ready = flow.setup.clone();

                // The queue may open directly on the landing screen (no `CargoMenu`
                // phase): the advisor line belongs to the first showing.
                if !finished && flow.stage_label() == "landing" {
                    announce_landing_site(ctx);
                }

                *self = Self::PreGame(flow);
                ctx.status.clear();

                if finished {
                    Transition::StartLocal(Box::new(ready))
                } else {
                    Transition::None
                }
            }
            SetupTransition::Help(section) => {
                // The setup menu `?` button: the `HELPFRAM` window over the screen
                // (`HelpMenu_Menu`); the position — the center of the 640×480 window.
                let inner = std::mem::replace(self, Self::MainMenu);
                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(section, HelpPlacement::Menu),
                };
                ctx.click();
                Transition::None
            }
        }
    }
    /// Input on the start phase screens (`CargoMenu` and landing point selection).
    pub(crate) fn handle_pregame(&mut self, ctx: &mut UiContext, event: InputEvent) -> Transition {
        let Self::PreGame(flow) = self else {
            return Transition::None;
        };

        // The input mapping is the shared start-phase function
        // (`pregame::apply_input`): the network start-phase frame runs the same
        // one, so the two drivers accept exactly the same keys and clicks.
        let armed = crate::press::origin().is_some();
        let previous_stage = flow.stage_label();
        let outcome = crate::pregame::apply_input(flow, event, armed);
        let back_to_form = outcome == crate::pregame::PreGameOutcome::Back;
        let confirmed = outcome == crate::pregame::PreGameOutcome::Confirmed;
        let open_help = outcome == crate::pregame::PreGameOutcome::Help;

        // `GameManager_SelectStartingLocation` (`game_manager.cpp:1341-1342`):
        // entering the landing screen plays the advisor's `V_M278`.
        if flow.stage_label() != previous_stage && flow.stage_label() == "landing" {
            announce_landing_site(ctx);
        }

        if back_to_form {
            *self = Self::LocalSetup(flow.form.clone());
            ctx.status = "Start cancelled".to_string();

            return Transition::None;
        }

        if confirmed && flow.finished() {
            return Transition::StartLocal(Box::new(flow.setup.clone()));
        }

        if open_help {
            // `CargoMenu` of the start phase — state `GAME_STATE_6_GAME_SETUP`:
            // `GameManager_GetDialogWindowCenterMode()` gives `WINDOW_MAIN_MAP`,
            // so the window stands at (253,126), like `HelpMenu` in game.
            let inner = std::mem::replace(self, Self::MainMenu);
            *self = Self::Help {
                screen: Box::new(inner),
                help: None,
                mode: helpmenu::HelpMode::new(HelpSection::Cargo, HelpPlacement::Game),
            };
            ctx.click();
        }

        Transition::None
    }
    /// One frame of the start-phase animations.
    ///
    /// The landing ring expansion runs on the real frame clock; a valid click
    /// confirms when it ends (the blocking `GameManager_DrawProximityZones` of the
    /// oracle). Returns `StartLocal` when that ends the last landing phase.
    pub fn advance_start_phases(&mut self, dt: f32) -> Transition {
        let Self::PreGame(flow) = self else {
            return Transition::None;
        };

        if flow.advance_landing_animation(dt) && flow.finished() {
            return Transition::StartLocal(Box::new(flow.setup.clone()));
        }

        Transition::None
    }
    /// `Multiplayer Menu` input (`menu_multiplayer_menu_loop`).
    ///
    /// Working: `Join Network Game` (Horizon game list), `Hot Seat Game`
    /// (M-HS — the same three setup screens, but `is_single_player = false`) and
    /// `Cancel`. `Host Network Game`, `Hot Seat Scenarios` and
    /// `Load Hot Seat Game` are not ported yet — they write a status line.
    pub(crate) fn handle_multiplayer_menu(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let mut action = None;

        match event {
            InputEvent::MouseMove(..) => {}
            InputEvent::RightClick(..) => {}
            InputEvent::MouseClick(x, y) => {
                action = menu::multiplayer_button_at(x, y);
            }
            InputEvent::Key(Key::Escape) => action = Some(menu::MultiplayerAction::Cancel),
            // Original hotkeys (`menu_multiplayer_menu_loop`):
            // Shift+H/J/O/T/L/C — host, join, hot seat, scenarios, load, cancel.
            InputEvent::Key(Key::Char('h' | 'H')) => action = Some(menu::MultiplayerAction::Host),
            InputEvent::Key(Key::Char('j' | 'J')) => action = Some(menu::MultiplayerAction::Join),
            InputEvent::Key(Key::Char('o' | 'O')) => {
                action = Some(menu::MultiplayerAction::HotSeat)
            }
            InputEvent::Key(Key::Char('t' | 'T')) => {
                action = Some(menu::MultiplayerAction::HotSeatScenarios)
            }
            InputEvent::Key(Key::Char('l' | 'L')) => {
                action = Some(menu::MultiplayerAction::LoadHotSeat)
            }
            InputEvent::Key(Key::Char('c' | 'C')) => action = Some(menu::MultiplayerAction::Cancel),
            _ => {}
        }

        if action.is_some() {
            ctx.click();
        }

        match action {
            Some(menu::MultiplayerAction::Host) => {
                // `menu_network_game_menu(true)` → `Remote_Lobby(true)` →
                // `NetworkMenu_MenuLoop(true)` (`remote.cpp:928-964`): the host lobby of
                // the original, over the party settings of this client.
                *self = network::open_network_menu(ctx, true);
                Transition::None
            }
            Some(menu::MultiplayerAction::Join) => {
                // `menu_network_game_menu(false)` → `NetworkMenu_MenuLoop(false)`: the
                // join lobby lists the hosts (packet 28 discovery; the Horizon
                // `ListGames` table is the same list on the port's primary transport).
                *self = network::open_network_menu(ctx, false);
                Transition::None
            }
            Some(menu::MultiplayerAction::HotSeat) => {
                let mut form = GameSetupForm::hot_seat();
                // C++ `menu_choose_player_menu_loop`: the human name is taken from
                // `settings["player_name"]` (`menu.cpp:1944`), not from the CLI.
                form.setup.player_name = ctx.preferences.player_name.clone();
                // The party `Turn Time`/`End Turn` start from the client `Options`
                // (the same `settings` block in the oracle), not from the compiled
                // defaults.
                form.setup.timer = ctx.preferences.turn_timer.max(0) as u32;
                form.setup.endturn = ctx.preferences.endturn.max(0) as u32;
                form.world_dir = ctx.world_dir.clone();
                *self = Self::LocalSetup(form);
                ctx.status = "Hot seat: 2-4 humans, Options -> Planet -> Players".to_string();
                Transition::None
            }
            Some(menu::MultiplayerAction::HotSeatScenarios) => {
                // `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, true, false)`
                // (`menu.cpp:2424`): the same scenario list in the hot-seat mode
                // (`is_single_player = false`) — the title is `Multiplayer Scenarios`
                // (`gamesetupmenu.cpp:115-121`).
                *self = Self::MissionSelect(MissionSelectForm::new_mode(
                    MissionCategory::MultiPlayerScenario,
                    false,
                ));
                ctx.status = "Hot Seat Scenarios: choose a mission, Enter starts".to_string();
                Transition::None
            }
            Some(menu::MultiplayerAction::LoadHotSeat) => {
                // `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_HOT_SEAT, false)`
                // (`menu.cpp:2407`): the load-only `LOADPIC` window over the hot-seat
                // slots. A chosen slot returns through `Transition::LoadSave`; the
                // driver then runs the existing V70 loader
                // (`state_10_LOAD_GAME`).
                let menu = crate::saveload::SaveLoadMenu::new(
                    crate::saveload::SaveLoadMode::Load,
                    MissionCategory::HotSeat,
                    ctx.save_dir.clone(),
                );
                let origin = Box::new(std::mem::replace(self, Self::MainMenu));
                let setup = LocalSetup {
                    hot_seat: true,
                    ..LocalSetup::default()
                };

                *self = Self::SaveLoad {
                    menu: Box::new(menu),
                    origin,
                    purpose: SaveLoadPurpose::LoadGame(Box::new(setup)),
                };
                ctx.status = "Load Hot Seat Game: choose a slot (Enter/Esc)".to_string();
                Transition::None
            }
            Some(menu::MultiplayerAction::Cancel) => {
                *self = Self::MainMenu;
                ctx.status.clear();
                Transition::None
            }
            _ => Transition::None,
        }
    }
    /// `SaveLoadMenu` input of the main-menu `Load Hot Seat Game`
    /// (`saveloadmenu.cpp:310-591`, load-only mode).
    ///
    /// `Load` (the button, `Enter` on an in-use slot) returns
    /// [`Transition::LoadSave`]; the driver loads the file with the hot-seat setup.
    /// `Cancel` returns to the `Multiplayer Menu`, `Quit` to the main menu and `?`
    /// opens the `LOAD_SETUP` help over the window — exactly the oracle's
    /// `SAVELOAD_SETUP`/`LOAD_SETUP` branch (`saveloadmenu.cpp:452-456`).
    pub(crate) fn handle_save_load_menu(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let action = match self {
            Self::SaveLoad { menu, .. } => menu.input(event),
            _ => return Transition::None,
        };

        match action {
            crate::saveload::SaveLoadAction::None => Transition::None,
            crate::saveload::SaveLoadAction::Save { .. } => Transition::None,
            crate::saveload::SaveLoadAction::Cancel => {
                let origin = match self {
                    Self::SaveLoad { origin, .. } => {
                        std::mem::replace(origin, Box::new(Self::MainMenu))
                    }
                    _ => return Transition::None,
                };
                *self = *origin;
                ctx.status.clear();
                Transition::None
            }
            crate::saveload::SaveLoadAction::QuitToMainMenu => {
                *self = Self::MainMenu;
                ctx.status.clear();
                Transition::None
            }
            crate::saveload::SaveLoadAction::Help => {
                let inner = std::mem::replace(self, Self::MainMenu);
                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(HelpSection::LoadMenu, HelpPlacement::Menu),
                };
                ctx.click();
                Transition::None
            }
            crate::saveload::SaveLoadAction::Load { slot } => {
                let (path, purpose) = match self {
                    Self::SaveLoad { menu, purpose, .. } => (
                        menu.slots
                            .iter()
                            .find(|info| info.slot == slot && info.in_use)
                            .map(|info| info.path.clone()),
                        purpose.clone(),
                    ),
                    _ => return Transition::None,
                };

                let Some(path) = path else {
                    ctx.status = "That slot is empty".to_string();
                    return Transition::None;
                };

                match purpose {
                    // `Load Game`/`Load Hot Seat Game`: `game_file_number` + the V70
                    // loader (`GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`); the
                    // driver starts the local match.
                    SaveLoadPurpose::LoadGame(setup) => Transition::LoadSave { path, setup },
                    // The lobby `Load`: the party of the network save replaces the
                    // party of the Multiplayer Setup Menu, no match is started.
                    SaveLoadPurpose::NetworkParty => self.apply_network_save(ctx, &path, slot),
                }
            }
        }
    }
    /// `New Game` submenu input (`menu_new_game_menu_loop`, `menu.cpp:2171`).
    ///
    /// The seven buttons of the oracle plus the original hotkeys
    /// (`Shift+T/S/U/M/A/I/C`). `Tips` toggles the tips window
    /// (`menu_draw_tips`), `Cancel` returns to the main menu; the mission
    /// categories only open [`Self::MissionSelect`] — no match is touched here.
    pub(crate) fn handle_new_game_menu(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let mut action = None;
        let mut scroll = None;

        if let Self::NewGameMenu { tips } = self {
            match event {
                InputEvent::MouseMove(..)
                | InputEvent::RightClick(..)
                | InputEvent::MouseRelease(..)
                | InputEvent::MouseDoubleClick(..)
                | InputEvent::MouseWheel(..) => {}
                InputEvent::MouseClick(x, y) => {
                    if tips.is_some() {
                        scroll = newgame::tips_scroll_at(x, y);
                    }

                    if scroll.is_none() {
                        action = newgame::new_game_button_at(x, y);
                    }
                }
                InputEvent::Key(Key::Escape) => action = Some(NewGameAction::Cancel),
                InputEvent::Key(Key::Char(character)) => {
                    action = match character.to_ascii_lowercase() {
                        't' => Some(NewGameAction::Training),
                        's' => Some(NewGameAction::Scenario),
                        'u' => Some(NewGameAction::Custom),
                        'm' => Some(NewGameAction::MultiplayerScenario),
                        'a' => Some(NewGameAction::Campaign),
                        'i' => Some(NewGameAction::Tips),
                        'c' => Some(NewGameAction::Cancel),
                        _ => None,
                    };
                }
                InputEvent::Key(_) => {}
            }
        }

        if let Some(down) = scroll {
            if let Self::NewGameMenu {
                tips: Some(window), ..
            } = self
            {
                window.scroll(down);
            }
            ctx.click();

            return Transition::None;
        }

        if action.is_some() {
            ctx.click();
        }

        match action {
            Some(NewGameAction::Training) => {
                *self = Self::MissionSelect(MissionSelectForm::new(MissionCategory::Training));
                ctx.status = "Training Missions: choose a mission, Enter starts".to_string();
                Transition::None
            }
            Some(NewGameAction::Scenario) => {
                *self = Self::MissionSelect(MissionSelectForm::new(MissionCategory::Scenario));
                ctx.status = "Stand Alone Missions: choose a mission, Enter starts".to_string();
                Transition::None
            }
            Some(NewGameAction::MultiplayerScenario) => {
                *self = Self::MissionSelect(MissionSelectForm::new(
                    MissionCategory::MultiPlayerScenario,
                ));
                ctx.status = "Custom Scenarios: choose a mission, Enter starts".to_string();
                Transition::None
            }
            Some(NewGameAction::Campaign) => {
                // `GameSetupMenu_Menu` (`menu.cpp:1968-1983`): the campaign list
                // opens on the persistent `last_campaign`, clamped to the mission
                // count. The clamp is only *reported* here — the driver writes it
                // back through `App::apply_campaign_clamp` (rule C3).
                let mut form = MissionSelectForm::new(MissionCategory::Campaign);

                if let Some(open) =
                    form.open_campaign(ctx.preferences.last_campaign, ctx.missions.as_deref())
                {
                    // `settings["game_file_number"] = last_campaign` (`menu.cpp:1979`).
                    ctx.preferences.game_file_number = open.last_campaign;

                    if open.clamped {
                        ctx.preferences.last_campaign = open.last_campaign;
                        ctx.campaign_clamp = Some(open.last_campaign);
                    }
                }

                *self = Self::MissionSelect(form);
                ctx.status = "Campaign Game: choose a mission, Enter starts".to_string();
                Transition::None
            }
            Some(NewGameAction::Custom) => {
                // `menu_custom_game_menu(true)` (`menu.cpp:2115`): the planet and
                // player setup screens, unchanged.
                let mut form = GameSetupForm::default();
                form.setup.player_name = ctx.preferences.player_name.clone();
                // The party timers come from the client `Options` (the oracle's
                // `GameConfigMenu` reads the same `settings["timer"]`/
                // `settings["endturn"]` block), not from `LocalSetup::default`.
                form.setup.timer = ctx.preferences.turn_timer.max(0) as u32;
                form.setup.endturn = ctx.preferences.endturn.max(0) as u32;
                form.world_dir = ctx.world_dir.clone();
                *self = Self::LocalSetup(form);
                ctx.status = "Custom game: options, Enter — next screen, Esc — back".to_string();
                Transition::None
            }
            Some(NewGameAction::Tips) => {
                let mut opened = false;

                if let Self::NewGameMenu { tips } = self {
                    if tips.is_some() {
                        *tips = None;
                    } else {
                        *tips = Some(TipsWindow::new());
                        opened = true;
                    }
                }

                ctx.status = if opened {
                    "Tips: page arrows, Tips closes the window".to_string()
                } else {
                    "New game: choose a mission category".to_string()
                };
                Transition::None
            }
            Some(NewGameAction::Cancel) => {
                *self = Self::MainMenu;
                ctx.status.clear();
                Transition::None
            }
            None => Transition::None,
        }
    }
    /// `GameSetupMenu` input (`gamesetupmenu.cpp`).
    ///
    /// Rows select a mission; a second click on the selected row (or `Start`/Enter)
    /// emits [`Transition::StartMission`]. `Start` on a mission whose file is missing
    /// stays on the screen and explains why — the visible fallback of owner
    /// condition 5 — instead of starting an empty world.
    pub(crate) fn handle_mission_select(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let native_frame =
            ctx.width == menu::MENU_WIDTH as u32 && ctx.height == menu::MENU_HEIGHT as u32;
        let mut action = MissionSelectAction::None;

        {
            let Self::MissionSelect(form) = self else {
                return Transition::None;
            };
            let registry = ctx.missions.as_deref();

            match event {
                InputEvent::MouseMove(..)
                | InputEvent::RightClick(..)
                | InputEvent::MouseRelease(..)
                | InputEvent::MouseDoubleClick(..)
                | InputEvent::MouseWheel(..) => {}
                InputEvent::MouseClick(x, y) if native_frame => {
                    action = gamesetupmenu::mission_select_at(x, y);

                    if let MissionSelectAction::Select(row) = action {
                        if form.select_row(registry, row) {
                            // `EventSelectItem`: a click on the selected row starts.
                            action = MissionSelectAction::Start;
                        }
                    }
                }
                InputEvent::Key(Key::Up) => form.step(registry, -1),
                InputEvent::Key(Key::Down) => form.step(registry, 1),
                InputEvent::Key(Key::PageUp) => action = MissionSelectAction::PageUp,
                InputEvent::Key(Key::PageDown) => action = MissionSelectAction::PageDown,
                InputEvent::Key(Key::Enter) => action = MissionSelectAction::Start,
                InputEvent::Key(Key::Escape) => action = MissionSelectAction::Cancel,
                InputEvent::Key(Key::Char('?')) => action = MissionSelectAction::Help,
                InputEvent::Key(_) => {}
                InputEvent::MouseClick(..) => {}
            }

            match action {
                MissionSelectAction::PageUp => form.scroll_page(registry, -1),
                MissionSelectAction::PageDown => form.scroll_page(registry, 1),
                MissionSelectAction::BriefUp => form.scroll_briefing(registry, -1),
                MissionSelectAction::BriefDown => form.scroll_briefing(registry, 1),
                _ => {}
            }
        }

        if action != MissionSelectAction::None {
            ctx.click();
        }
        match action {
            MissionSelectAction::Cancel => {
                *self = Self::NewGameMenu { tips: None };
                ctx.status = "New game: choose a mission category".to_string();
                Transition::None
            }
            MissionSelectAction::Help => {
                let section = match self {
                    Self::MissionSelect(form) => form.help_section(),
                    _ => HelpSection::NewGame,
                };
                let inner = std::mem::replace(self, Self::MainMenu);
                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(section, HelpPlacement::Menu),
                };
                Transition::None
            }
            MissionSelectAction::Start => {
                let Self::MissionSelect(form) = self else {
                    return Transition::None;
                };
                let registry = ctx.missions.as_deref();

                if !form.can_start(registry) {
                    ctx.status = form.start_error(registry);
                    return Transition::None;
                }

                let request = MissionStartRequest {
                    category: form.category,
                    index: form.selected,
                    single_player: form.single_player,
                    setup: None,
                };

                // `GameSetupMenu_Menu` (`menu.cpp:2074-2093`): a hot-seat scenario
                // opens the options and choose-player screens before the load, so the
                // team types come from the menu (`saveload.cpp:977-984`). The
                // single-player entry starts with the mode default (one human
                // against the computers), like `menu_choose_player_menu_loop` after
                // two `Done` presses.
                if form.category == MissionCategory::MultiPlayerScenario && !form.single_player {
                    let mut setup_form = GameSetupForm::scenario(request);
                    setup_form.setup.player_name = ctx.preferences.player_name.clone();
                    setup_form.world_dir = ctx.world_dir.clone();
                    *self = Self::LocalSetup(setup_form);
                    ctx.status = "Hot seat scenario: options, then players".to_string();

                    return Transition::None;
                }

                ctx.status = String::new();
                Transition::StartMission(Box::new(request))
            }
            _ => Transition::None,
        }
    }
}
