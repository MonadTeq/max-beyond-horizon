//! Screen rendering and the menu control hit testing.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

impl Screen {
    /// Draws the screen into the frame.
    ///
    /// For [`Screen::InSession`] the map is taken from [`crate::App::render_frame`]
    /// (which draws `max_render::map_render`), with the status line on top.
    ///
    /// `D` is the dispatcher of the session application: after the lobby the
    /// network sink renders `App<NetworkDispatcher>` (stage C §4.2).
    pub fn render<D: Dispatcher>(&self, buffer: &mut RgbaBuffer, view: ScreenView<'_, D>)
    where
        App<D>: SessionLocal,
    {
        self.render_inner(buffer, view);
        // One drawn frame of the press feedback (manual-run defect 4): the release
        // pulse shrinks; a held button stays pressed until `MouseRelease`.
        crate::press::advance();
    }
    pub(crate) fn render_inner<D: Dispatcher>(
        &self,
        buffer: &mut RgbaBuffer,
        view: ScreenView<'_, D>,
    ) where
        App<D>: SessionLocal,
    {
        // The menu on the original resources (item E) — only in a 640×480 frame:
        // all coordinates and pictures are taken from the C++ port for the original window.
        let menu_assets = view
            .app
            .and_then(|app| app.assets())
            .and_then(|assets| assets.menu.as_ref());
        let native_frame =
            view.width as i32 == menu::MENU_WIDTH && view.height as i32 == menu::MENU_HEIGHT;
        let mouse = view.mouse.map(|point| (point.x, point.y));

        match self {
            Self::Help { screen, help, .. } => {
                // The help window is modal: first the screen under it, then `HELPFRAM`.
                screen.render_inner(buffer, view);

                let assets = view.app.and_then(|app| app.assets());
                let fallback = assets.and_then(|assets| {
                    assets
                        .menu
                        .as_ref()
                        .map(|menu| menu.palette)
                        .or_else(|| panels::UiPalette::from_assets(assets))
                });

                if let Some(help) = help {
                    help.draw(
                        buffer,
                        assets.and_then(|assets| assets.help.as_ref()),
                        fallback,
                    );
                }
            }
            Self::MainMenu => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    menu::draw_main_menu(buffer, menu_assets, view.status, mouse);
                    return;
                }

                let ui =
                    build_main_menu(view.width, view.height, view.status, view.mouse, view.focus);
                render_ui(buffer, &ui);
            }
            Self::JoinList { games, selected } => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    menu::draw_join_list(buffer, menu_assets, games, *selected, view.status, mouse);
                    return;
                }

                let ui = build_join_list(
                    view.width,
                    view.height,
                    view.status,
                    view.mouse,
                    games,
                    *selected,
                );
                render_ui(buffer, &ui);
            }
            Self::CreateForm(form) => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    menu::draw_create_form(
                        buffer,
                        menu_assets,
                        view.app.and_then(|app| app.assets()),
                        form,
                        view.status,
                        mouse,
                    );
                    return;
                }

                let ui = build_create_form(view.width, view.height, view.status, view.mouse, form);
                render_ui(buffer, &ui);
                draw_planet_picker(
                    buffer,
                    view.app.and_then(|app| app.assets()),
                    form,
                    view.width,
                    view.height,
                );
            }
            Self::NewGameMenu { tips } => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    newgame::draw_new_game_menu(
                        buffer,
                        menu_assets,
                        tips.as_ref(),
                        view.status,
                        mouse,
                    );
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "New Game Menu uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::MissionSelect(form) | Self::NetworkScenario { form, .. } => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    gamesetupmenu::draw_mission_select(
                        buffer,
                        menu_assets,
                        view.missions,
                        form,
                        view.status,
                        mouse,
                    );
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Mission selection uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::MultiplayerMenu => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    menu::draw_multiplayer_menu(buffer, menu_assets, view.status, mouse);
                    return;
                }
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Multiplayer Menu uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::SaveLoad { menu, .. } => {
                // `LOADPIC` is the whole screen (`SaveLoadMenu_MenuLoop`): the window
                // paints its own background, so the screen under it is not drawn.
                if let (Some(assets), true) = (view.app.and_then(|app| app.assets()), native_frame)
                {
                    menu.draw(buffer, assets);
                    return;
                }
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "The save/load window uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::NetworkMenu(form) => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    // The minimap needs the `.WRL` directory of the game data, like the
                    // `Menu_LoadPlanetMinimap` call of the original.
                    let world_dir = view
                        .app
                        .map(|app| crate::assets::resolved_world_dir(app.config()));

                    crate::networkmenu::draw_network_menu(
                        buffer,
                        menu_assets,
                        form,
                        world_dir.as_deref(),
                        view.status,
                    );
                    return;
                }
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "The Multiplayer Setup Menu uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::ClanSelect { selection, .. } => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    // `ClanSelectMenu`: the setup clan screen; the team line is a
                    // `ChoosePlayerMenu` context line and is not drawn here.
                    crate::setup::draw_clan(
                        buffer,
                        menu_assets,
                        *selection,
                        None,
                        view.status,
                        mouse,
                    );
                    return;
                }
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Clan selection uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::Introduction(screen) => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    screen.draw(buffer, menu_assets);
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Introduction uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::Credits(screen) => {
                let background = menu_assets.and_then(|menu| menu.credits.as_ref());

                if let (Some(background), true) = (background, native_frame) {
                    screen.draw(buffer, background);
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Credits need the original 640x480 frame and the CREDITS image",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::PreGame(flow) => {
                if let (Some(_menu_assets), true) = (menu_assets, native_frame) {
                    // The one start-phase draw path: the network start-phase frame
                    // calls the same function (`crate::pregame::draw_stage`).
                    crate::pregame::draw_stage_with_cursor(
                        buffer,
                        &flow.stage,
                        view.app.and_then(|app| app.assets()),
                        view.status,
                        mouse,
                        view.frame_cursor,
                    );
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Start phases use the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::NetworkOptions { options, .. } => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    networkmenu::draw_network_options(
                        buffer,
                        menu_assets,
                        options,
                        view.status,
                        mouse,
                    );
                    return;
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Options uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::LocalSetup(form) => {
                if let (Some(menu_assets), true) = (menu_assets, native_frame) {
                    setup::draw_setup(buffer, menu_assets, form, view.status, mouse);
                    return;
                }

                // The frame is not 640×480: the setup screens are drawn in the original
                // coordinates, so we show an honest hint.
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Setup screens use the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::Preferences(dialog) => {
                // `OptionsMenu` — a separate window over the main menu: in C++
                // the menu background remains visible around `PREFSPIC`.
                if let (Some(menu_assets), Some(app), true) = (menu_assets, view.app, native_frame)
                {
                    menu::draw_main_menu(buffer, menu_assets, view.status, mouse);

                    if let Some(assets) = app.assets() {
                        dialog.draw(buffer, assets);
                        return;
                    }
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Preferences use the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::GameOver => {
                if let (Some(menu_assets), Some(app)) = (menu_assets, view.app) {
                    // The one result path for a local and a network match: the
                    // record is built from the local outcome or stored by the
                    // network session (`winloss::ResultRecord`).
                    if let Some(result) = app.result_record() {
                        winloss::draw_game_over(
                            buffer,
                            menu_assets,
                            app.state_ref(),
                            &result,
                            mouse,
                        );
                        return;
                    }

                    // No result yet: the background alone is what the oracle
                    // paints first (the pre-result frame of a local match).
                    if let Some(local) = app.local() {
                        winloss::draw_background(
                            buffer,
                            menu_assets,
                            winloss::background_index(local),
                        );
                        return;
                    }
                }

                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(buffer, 12, 12, view.status, Rgba::rgb(232, 236, 244));
            }
            Self::MissionStory(screen) => {
                if native_frame {
                    screen.draw(buffer, menu_assets, mouse);
                    return;
                }

                // The story layout is in the original 640×480 coordinates.
                buffer.fill(Rgba::rgb(12, 14, 18));
                draw_text_line(
                    buffer,
                    12,
                    12,
                    "Mission story uses the original 640x480 frame",
                    Rgba::rgb(232, 236, 244),
                );
            }
            Self::InSession { .. } => render_session(buffer, view),
        }
    }
    /// GNW button under the point in a menu screen (item 3 of the button state
    /// machine): the action runs on the release over the same control.
    ///
    /// The token only has to be stable between the press and the release; rows and
    /// text fields are not GNW buttons and return `None` (they keep press handling).
    pub(crate) fn menu_control_at(&self, ctx: &UiContext, x: i32, y: i32) -> Option<u32> {
        match self {
            Self::MainMenu => {
                let ui = build_main_menu(ctx.width, ctx.height, &ctx.status, ctx.mouse, ctx.focus);

                hit_test(&ui, Point::new(x, y)).map(|index| index as u32)
            }
            Self::MultiplayerMenu => menu::MULTIPLAYER_BUTTONS
                .iter()
                .position(|button| button.rect.contains(x, y))
                .map(|index| index as u32),
            Self::SaveLoad { menu, .. } => menu.button_at(x, y).map(|index| 6000 + index as u32),
            Self::NetworkMenu(_) => self.network_menu_control_at(x, y),
            Self::ClanSelect { .. } => crate::setup::clan_control_at(x, y)
                .map(|control| 5000 + crate::setup::clan_control_index(control) as u32),
            Self::JoinList { .. } => menu::join_button_at(x, y).map(|_| {
                1000 + menu::JOIN_BUTTONS
                    .iter()
                    .position(|candidate| candidate.rect.contains(x, y))
                    .unwrap_or(0) as u32
            }),
            Self::CreateForm(_) => menu::create_button_at(x, y).map(|button| {
                1000 + menu::PLANET_BUTTONS
                    .iter()
                    .position(|candidate| candidate.rect == button.rect)
                    .unwrap_or(0) as u32
            }),
            Self::NewGameMenu { tips } => {
                if tips.is_some() && newgame::tips_scroll_at(x, y).is_some() {
                    return Some(2000);
                }

                newgame::new_game_button_at(x, y).map(|action| {
                    newgame::NEW_GAME_BUTTONS
                        .iter()
                        .position(|button| button.action == action)
                        .unwrap_or(0) as u32
                })
            }
            Self::Preferences(dialog) => dialog.control_at(x, y).map(|index| index as u32),
            Self::MissionSelect(_) | Self::NetworkScenario { .. } => [
                gamesetupmenu::SCROLL_UP,
                gamesetupmenu::SCROLL_DOWN,
                gamesetupmenu::BRIEF_UP,
                gamesetupmenu::BRIEF_DOWN,
                gamesetupmenu::CANCEL,
                gamesetupmenu::HELP,
                gamesetupmenu::START,
            ]
            .iter()
            .position(|rect| rect.contains(x, y))
            .map(|index| 3000 + index as u32),
            Self::GameOver => winloss::ok_at(x, y).then_some(4000),
            _ => None,
        }
    }
    /// Controls that act on the **press**: the `OptionsMenu` sliders.
    ///
    /// The original sets a slider's value on the down event and follows the pointer
    /// while `MOUSE_PRESS_LEFT` is held (`optionsmenu.cpp:663-667`, `:486-498`); every
    /// other control of the dialog is a `GNW` button and acts on the release
    /// (`button.c:670-760`). A press on a slider must therefore reach the dialog.
    pub(crate) fn menu_control_acts_on_press(&self, x: i32, y: i32) -> bool {
        matches!(self, Self::Preferences(dialog) if dialog.slider_at(x, y).is_some())
    }
    /// Input in the `Preferences`/`Setup` dialog (`OptionsMenu`).
    ///
    /// `Done` saves the values and returns to the main menu; `Cancel` discards
    /// them; `?` opens the `SETUP_MENU_SETUP` help window over the dialog
    /// (`HelpMenu_Menu` in `OptionsMenu::ProcessKeyPress`).
    pub(crate) fn handle_preferences(
        &mut self,
        ctx: &mut UiContext,
        event: InputEvent,
    ) -> Transition {
        let Self::Preferences(dialog) = self else {
            return Transition::None;
        };

        match dialog.input(event) {
            preferences::PreferencesAction::None => Transition::None,
            preferences::PreferencesAction::Changed => {
                ctx.preferences = dialog.draft.clone();
                Transition::None
            }
            preferences::PreferencesAction::Help => {
                let section = dialog.variant().help_section();
                let inner = std::mem::replace(self, Self::MainMenu);
                *self = Self::Help {
                    screen: Box::new(inner),
                    help: None,
                    mode: helpmenu::HelpMode::new(section, HelpPlacement::Menu),
                };
                ctx.click();
                Transition::None
            }
            preferences::PreferencesAction::Done => {
                let prefs = dialog.draft.clone();
                ctx.preferences = prefs.clone();
                // The next match will start with this name (`menu.cpp:1944`).
                ctx.player_name = prefs.player_name.clone();
                ctx.status = "Preferences saved".to_string();
                *self = Self::MainMenu;
                ctx.click();
                Transition::ApplyPreferences(Box::new(prefs))
            }
            preferences::PreferencesAction::Cancel => {
                ctx.preferences = dialog.initial.clone();
                ctx.status = "Preferences cancelled".to_string();
                *self = Self::MainMenu;
                Transition::None
            }
            preferences::PreferencesAction::Video(video) => {
                // The `Setup` dialog's video rows: presentation only, applied at
                // once by the driver (`apply_resolution`/`set_aa`). The dialog
                // stays open on the choice; `Done`/`Cancel` do not touch it.
                ctx.status = format!(
                    "Video: {} [{}] / aa {}",
                    video.resolution.label(),
                    video.render_scale().label(),
                    video.aa.label()
                );
                ctx.video = video;
                Transition::SetVideo(video)
            }
            preferences::PreferencesAction::GpuAdapter(adapter) => {
                // The `GPU adapter` row: the driver recreates the AA device on
                // the chosen Vulkan adapter (or back to `Auto`) and persists the
                // choice in `settings.jsonc`. Presentation only.
                ctx.status = match &adapter {
                    Some(name) => format!("GPU adapter: {name}"),
                    None => "GPU adapter: Auto".to_string(),
                };
                ctx.gpu_adapter = adapter.clone();
                Transition::SetGpuAdapter(adapter)
            }
        }
    }
}
