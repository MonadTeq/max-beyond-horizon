//! Scripted menu navigation: preferences, main menu, setup and help.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// Current `Preferences` dialog (in the menu — `Screen::Preferences`, in game —
    /// the modal window `App::preferences_dialog`).
    pub(crate) fn prefs_dialog(&self) -> Option<&crate::preferences::PreferencesDialog> {
        match &self.screen {
            Screen::Preferences(dialog) => Some(dialog),
            Screen::InSession { .. } => self.app.preferences_dialog(),
            _ => None,
        }
    }
    pub(crate) fn require_prefs(&self, what: &str) -> Result<(), String> {
        if self.prefs_dialog().is_some() {
            Ok(())
        } else {
            Err(format!(
                "prefs {what}: диалог не открыт (сейчас {})",
                self.screen_label()
            ))
        }
    }
    /// `prefs …` — the `Preferences`/`Setup` dialog (C++ `OptionsMenu`).
    pub(crate) fn prefs(&mut self, action: PrefsCommand) -> Result<Flow, String> {
        use crate::preferences::{
            PrefKey, CANCEL_BUTTON, DONE_BUTTON, HELP_BUTTON, WINDOW_ULX, WINDOW_ULY,
        };

        let detail = match action {
            PrefsCommand::Open => {
                if self.prefs_dialog().is_some() {
                    return Err("prefs open: диалог уже открыт".to_string());
                }

                match &self.screen {
                    Screen::InSession { .. } => {
                        let rect = crate::panels::PanelButton::Preferences.rect();
                        self.send(InputEvent::MouseClick(
                            rect.ulx + rect.width / 2,
                            rect.uly + rect.height / 2,
                        ))?;

                        if self.app.preferences_dialog().is_none() {
                            return Err("prefs open: кнопка Preferences панели не открыла диалог"
                                .to_string());
                        }
                        "Preferences (PREFSPIC)".to_string()
                    }
                    Screen::MainMenu => {
                        self.click_main_menu_button(3, "prefs open")?;
                        if !matches!(self.screen, Screen::Preferences(_)) {
                            return Err(format!(
                                "prefs open: Setup открыл {} вместо диалога",
                                self.screen_label()
                            ));
                        }
                        "Setup (SETUPPIC)".to_string()
                    }
                    _ => {
                        return Err(format!(
                            "prefs open: нужен MainMenu или InGame, сейчас {}",
                            self.screen_label()
                        ))
                    }
                }
            }
            PrefsCommand::Toggle(name) => {
                self.require_prefs("toggle")?;
                let key = PrefKey::parse(&name)
                    .ok_or_else(|| format!("prefs toggle: неизвестная опция «{name}»"))?;
                let dialog = self.prefs_dialog().expect("prefs открыт");
                let rect = dialog.screen_rect(key).ok_or_else(|| {
                    format!("prefs toggle {name}: контрол не виден в этом варианте")
                })?;
                let before = dialog.value(key);
                let (x, y) = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

                self.send(InputEvent::MouseClick(x, y))?;

                let dialog = self.prefs_dialog().expect("prefs остаётся открытым");
                let after = dialog.value(key);
                if before == after {
                    return Err(format!(
                        "prefs toggle {name}: значение не изменилось ({before:?})"
                    ));
                }
                format!("{name} = {after:?}")
            }
            PrefsCommand::Set { name, value } => {
                self.require_prefs("set")?;
                let key = PrefKey::parse(&name)
                    .ok_or_else(|| format!("prefs set: неизвестная опция «{name}»"))?;

                if key.is_edit() {
                    // Input field: a click on it starts editing,
                    // Backspace clears the current value, printable characters
                    // type a new one, `Enter` commits (like
                    // `ProcessTextEditKeyPress`).
                    let dialog = self.prefs_dialog().expect("prefs открыт");
                    let old = dialog.edit_text(key).ok_or_else(|| {
                        format!("prefs set {name}: контрол не виден в этом варианте")
                    })?;
                    let rect = dialog
                        .screen_rect(key)
                        .ok_or_else(|| format!("prefs set {name}: нет области клика"))?;
                    let (x, y) = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

                    self.send(InputEvent::MouseClick(x, y))?;

                    for _ in 0..old.chars().count() {
                        self.send(InputEvent::Key(Key::Backspace))?;
                    }
                    for character in value.chars() {
                        self.send(InputEvent::Key(Key::Char(character)))?;
                    }
                    self.send(InputEvent::Key(Key::Enter))?;

                    let dialog = self.prefs_dialog().expect("prefs остаётся открытым");
                    let actual = dialog
                        .string_value(key)
                        .or_else(|| dialog.value(key).map(|value| value.to_string()));
                    let expected = value.trim().to_string();

                    if actual.as_deref() != Some(expected.as_str()) {
                        return Err(format!(
                            "prefs set {name}: после ввода «{expected}» получено {actual:?}"
                        ));
                    }

                    format!("{name} = {expected}")
                } else {
                    let value = crate::qa::script::parse_i32(&value, "prefs set: значение")?;
                    let dialog = self.prefs_dialog().expect("prefs открыт");
                    let x = dialog.slider_screen_x(key, value).ok_or_else(|| {
                        format!("prefs set {name}: контрол не виден в этом варианте")
                    })?;
                    let expected = dialog
                        .slider_value_at(key, x)
                        .ok_or_else(|| format!("prefs set {name}: нет жёлоба слайдера"))?;
                    let rect = dialog
                        .screen_rect(key)
                        .ok_or_else(|| format!("prefs set {name}: нет области клика"))?;
                    let y = rect.uly + rect.height / 2;
                    let (min, max) = key.range();
                    let target = value.clamp(min, max);

                    self.send(InputEvent::MouseClick(x, y))?;

                    let dialog = self.prefs_dialog().expect("prefs остаётся открытым");
                    let actual = dialog.value(key);
                    if actual != Some(expected) {
                        return Err(format!(
                            "prefs set {name}: клик в {x} дал {actual:?}, ожидалось {expected}"
                        ));
                    }
                    if (actual.unwrap_or(min) - target).abs() > 1 {
                        return Err(format!(
                            "prefs set {name}: значение {target} недостижимо кликом (дали {actual:?})"
                        ));
                    }
                    format!("{name} = {}", actual.unwrap_or(target))
                }
            }
            action @ (PrefsCommand::Done | PrefsCommand::Cancel) => {
                self.require_prefs("done")?;
                let dialog = self.prefs_dialog().expect("prefs открыт");
                let variant = dialog.variant();
                let rect = if matches!(action, PrefsCommand::Done) {
                    DONE_BUTTON
                } else {
                    CANCEL_BUTTON
                };
                let (x, y) = (
                    WINDOW_ULX + rect.ulx + rect.width / 2,
                    WINDOW_ULY + rect.uly + rect.height / 2,
                );

                self.send(InputEvent::MouseClick(x, y))?;

                if self.prefs_dialog().is_some() {
                    return Err("prefs done/cancel: диалог не закрылся".to_string());
                }
                format!("{:?} ({variant:?})", action)
            }
            PrefsCommand::Help => {
                self.require_prefs("help")?;
                let (x, y) = (
                    WINDOW_ULX + HELP_BUTTON.ulx + HELP_BUTTON.width / 2,
                    WINDOW_ULY + HELP_BUTTON.uly + HELP_BUTTON.height / 2,
                );

                self.send(InputEvent::MouseClick(x, y))?;

                // C++ `OptionsMenu` -> `HelpMenu_Menu`: **help mode** is enabled
                // (`_HelpMode`), the window opens on a click on an element.
                if self.app.help_mode().is_none()
                    && !matches!(self.screen, Screen::Help { .. })
                    && self.app.help_screen().is_none()
                {
                    return Err("prefs help: режим помощи не включился".to_string());
                }
                "Help (режим)".to_string()
            }
        };

        self.detail = Some(detail);
        Ok(Flow::Continue)
    }
    /// `help …`: the help window (`HelpMenu`) — four menu/mobilization screens,
    /// `GAME_SCREEN_SETUP`, `RESEARCH_SETUP`, `UPGRADES_SETUP`.
    pub(crate) fn help(&mut self, action: HelpCommand) -> Result<Flow, String> {
        let detail = match action {
            HelpCommand::Open(section) => {
                if self.current_help_section().is_some() {
                    return Err(format!(
                        "help {}: окно уже открыто ({:?})",
                        section.as_str(),
                        self.current_help_section()
                    ));
                }

                if matches!(self.screen, Screen::InSession { .. }) {
                    match section {
                        crate::helpmenu::HelpSection::Research => {
                            if self.app.research_menu().is_none() {
                                return Err("help research: сначала research open".to_string());
                            }
                            let rect = crate::researchmenu::HELP_RECT;
                            self.send(InputEvent::MouseClick(
                                crate::researchmenu::WINDOW_RECT.ulx + rect.ulx + rect.width / 2,
                                crate::researchmenu::WINDOW_RECT.uly + rect.uly + rect.height / 2,
                            ))?;
                        }
                        crate::helpmenu::HelpSection::Upgrades => {
                            if self.app.upgrade_menu().is_none() {
                                return Err("help upgrades: сначала upgrade open".to_string());
                            }
                            let rect = crate::upgrademenu::HELP;
                            self.send(InputEvent::MouseClick(
                                rect.ulx + rect.width / 2,
                                rect.uly + rect.height / 2,
                            ))?;
                        }
                        crate::helpmenu::HelpSection::GameScreen => {
                            // The `HELP_OF` panel (`GameManager_MenuClickHelpButton`).
                            // Without the panel chrome there is no panel — we open it like `?`.
                            if self.app.chrome_active() {
                                let rect = max_render::layout::HELP_BUTTON;
                                self.send(InputEvent::MouseClick(
                                    rect.ulx + rect.width / 2,
                                    rect.uly + rect.height / 2,
                                ))?;
                            } else {
                                self.app.open_help(section);
                            }
                        }
                        _ => {
                            return Err(format!(
                                "help {}: секция доступна только в меню/мобилизации",
                                section.as_str()
                            ))
                        }
                    }
                } else {
                    match &self.screen {
                        Screen::LocalSetup(form) => {
                            let expected = match form.screen {
                                SetupScreen::Options => crate::helpmenu::HelpSection::Options,
                                SetupScreen::Planet => crate::helpmenu::HelpSection::Planet,
                                SetupScreen::Players if form.hot_seat => {
                                    crate::helpmenu::HelpSection::HotSeat
                                }
                                SetupScreen::Players => crate::helpmenu::HelpSection::NewGame,
                                SetupScreen::Clan => crate::helpmenu::HelpSection::Clan,
                            };
                            if expected != section {
                                return Err(format!(
                                    "help {}: текущий экран — {:?} ({expected:?})",
                                    section.as_str(),
                                    form.screen
                                ));
                            }
                            // `?` in the bottom row of all setup screens.
                            self.send(InputEvent::MouseClick(489, 458))?;
                        }
                        Screen::ClanSelect { .. } => {
                            if section != crate::helpmenu::HelpSection::Clan {
                                return Err(format!(
                                    "help {}: на экране выбора клана только CLAN_SETUP",
                                    section.as_str()
                                ));
                            }
                            // `?` in the bottom row of `ClanSelectMenu`.
                            self.send(InputEvent::MouseClick(489, 458))?;
                        }
                        Screen::PreGame(flow) => {
                            if !matches!(flow.stage, crate::pregame::PreGameStage::Mobilize(_))
                                || section != crate::helpmenu::HelpSection::Cargo
                            {
                                return Err(format!(
                                    "help {}: доступно только на мобилизации (CargoMenu)",
                                    section.as_str()
                                ));
                            }
                            let rect = crate::mobilize::HELP_BUTTON;
                            self.send(InputEvent::MouseClick(
                                rect.ulx + rect.width / 2,
                                rect.uly + rect.height / 2,
                            ))?;
                        }
                        _ => {
                            return Err(format!(
                                "help {}: текущий экран {} не открывает помощь",
                                section.as_str(),
                                self.screen_label()
                            ))
                        }
                    }
                }

                if self.current_help_section() != Some(section) {
                    return Err(format!(
                        "help {}: режим помощи не включился (сейчас {:?})",
                        section.as_str(),
                        self.current_help_section()
                    ));
                }

                format!(
                    "{}: режим помощи — клик по элементу (help entry NAME)",
                    section.as_str()
                )
            }
            HelpCommand::Entry(name) => {
                let section = self
                    .current_help_section()
                    .ok_or_else(|| format!("help entry {name}: режим помощи не открыт"))?;
                let index = crate::helpmenu::entry_by_name(section, &name).ok_or_else(|| {
                    format!("help entry {name}: в {} нет такой записи", section.as_str())
                })?;
                let entry = &crate::helpmenu::section_entries(section)[index];
                let (x, y) = ((entry.ux + entry.lx) / 2, (entry.uy + entry.ly) / 2);

                self.send(InputEvent::MouseClick(x, y))?;

                if self.current_help_window_section() != Some(section) {
                    return Err(format!(
                        "help entry {name}: клик ({x},{y}) не открыл окно (запись перекрыта?)"
                    ));
                }

                let actual = self.current_help_entry();

                if actual != Some(entry.name.as_str()) {
                    return Err(format!(
                        "help entry {name}: клик ({x},{y}) выбрал {:?}",
                        actual
                    ));
                }

                format!(
                    "{name}: строк {}, страница {}",
                    self.current_help_lines(),
                    crate::helpmenu::ROWS_PER_PAGE
                )
            }
            HelpCommand::Click(x, y) => {
                if self.current_help_section().is_none() {
                    return Err("help click: режим помощи не открыт".to_string());
                }

                self.send(InputEvent::MouseClick(x, y))?;

                format!(
                    "клик ({x},{y}): {}",
                    match self.current_help_entry() {
                        Some(entry) => format!("запись {entry}"),
                        None => "записи нет (режим помощи)".to_string(),
                    }
                )
            }
            HelpCommand::PageUp => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::PageUp))?;
                format!("help row {}", self.current_help_row())
            }
            HelpCommand::PageDown => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::PageDown))?;
                format!("help row {}", self.current_help_row())
            }
            HelpCommand::Up => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::Up))?;
                format!("help row {}", self.current_help_row())
            }
            HelpCommand::Down => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::Down))?;
                format!("help row {}", self.current_help_row())
            }
            HelpCommand::Keys => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::Char('k')))?;
                let mode = self
                    .app
                    .help_screen()
                    .map(|help| help.keys_mode())
                    .unwrap_or(false);
                format!("keys mode {}", if mode { "on" } else { "off" })
            }
            HelpCommand::Done => {
                self.require_help()?;
                self.send(InputEvent::Key(Key::Enter))?;
                if self.current_help_window_section().is_some() {
                    return Err("help done: окно не закрылось".to_string());
                }
                "окно закрыто (режим помощи активен)".to_string()
            }
            HelpCommand::Close => {
                // Exiting the mode: in game — directly, in the menu — `Esc` in the mode.
                if matches!(self.screen, Screen::InSession { .. }) {
                    if self.app.help_mode().is_none() {
                        return Err("help close: режим помощи не открыт".to_string());
                    }
                    self.app.exit_help_mode();
                } else {
                    if !matches!(self.screen, Screen::Help { .. }) {
                        return Err("help close: режим помощи не открыт".to_string());
                    }
                    self.send(InputEvent::Key(Key::Escape))?;
                }

                if self.current_help_section().is_some() {
                    return Err("help close: режим помощи не выключился".to_string());
                }
                "режим помощи выключен".to_string()
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// Section of the open help window (in game — `App::help_screen`, in the menu —
    /// `Screen::Help`).
    pub(crate) fn current_help_section(&self) -> Option<crate::helpmenu::HelpSection> {
        if let Some(help) = self.app.help_screen() {
            return Some(help.section());
        }
        if let Some(mode) = self.app.help_mode() {
            return Some(mode.section);
        }
        match &self.screen {
            Screen::Help { help, mode, .. } => help
                .as_ref()
                .map(|help| help.section())
                .or(Some(mode.section)),
            _ => None,
        }
    }
    /// Whether the help **window** is open (and not only the element selection mode).
    pub(crate) fn current_help_window_section(&self) -> Option<crate::helpmenu::HelpSection> {
        if let Some(help) = self.app.help_screen() {
            return Some(help.section());
        }
        match &self.screen {
            Screen::Help {
                help: Some(help), ..
            } => Some(help.section()),
            _ => None,
        }
    }
    /// Name of the entry shown in the window.
    pub(crate) fn current_help_entry(&self) -> Option<&'static str> {
        self.app
            .help_screen()
            .and_then(|help| help.entry_name())
            .or_else(|| match &self.screen {
                Screen::Help {
                    help: Some(help), ..
                } => help.entry_name(),
                _ => None,
            })
    }
    pub(crate) fn current_help_row(&self) -> usize {
        self.app
            .help_screen()
            .map(|help| help.row_index())
            .or_else(|| match &self.screen {
                Screen::Help { help, .. } => help.as_ref().map(|help| help.row_index()),
                _ => None,
            })
            .unwrap_or(0)
    }
    pub(crate) fn current_help_lines(&self) -> usize {
        self.app
            .help_screen()
            .map(|help| help.line_count())
            .or_else(|| match &self.screen {
                Screen::Help { help, .. } => help.as_ref().map(|help| help.line_count()),
                _ => None,
            })
            .unwrap_or(0)
    }
    pub(crate) fn require_help(&self) -> Result<(), String> {
        if self.current_help_window_section().is_some() {
            Ok(())
        } else {
            Err("help: окно не открыто".to_string())
        }
    }
    pub(crate) fn menu(&mut self, target: MenuTarget) -> Result<Flow, String> {
        match target {
            MenuTarget::NewGame => {
                if !matches!(self.screen, Screen::MainMenu) {
                    return Err(format!(
                        "menu new_game: нужен MainMenu, сейчас {}",
                        self.screen_label()
                    ));
                }

                // `menu_new_game_menu_loop` → `Custom Game` (`menu.cpp:2235`):
                // the script command keeps its old meaning — the local match setup.
                self.click_main_menu_button(0, "menu new_game")?;
                self.require_screen(ScreenName::NewGameMenu, "menu new_game")?;

                let rect = crate::newgame::new_game_rect(crate::newgame::NewGameAction::Custom)
                    .ok_or_else(|| "menu new_game: нет кнопки Custom Game".to_string())?;
                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))?;
                self.require_screen(ScreenName::LocalSetup, "menu new_game")
            }
            MenuTarget::Multiplayer => {
                self.enter_multiplayer_menu()?;
                self.require_screen(ScreenName::MultiplayerMenu, "menu multiplayer")
            }
            MenuTarget::HotSeat => {
                self.enter_multiplayer_menu()?;

                let rect = menu::MULTIPLAYER_BUTTONS[2].rect;
                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))?;

                let hot_seat = matches!(&self.screen, Screen::LocalSetup(form) if form.hot_seat);

                if hot_seat {
                    self.detail = Some("Hot Seat Menu".to_string());
                    Ok(Flow::Continue)
                } else {
                    Err(format!(
                        "menu hot_seat: открылся {} вместо настройки hot-seat",
                        self.screen_label()
                    ))
                }
            }
            MenuTarget::Join => {
                self.enter_multiplayer_menu()?;

                let rect = menu::MULTIPLAYER_BUTTONS[1].rect;
                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))?;
                self.require_screen(ScreenName::NetworkMenu, "menu join")
            }
            MenuTarget::Host => {
                self.enter_multiplayer_menu()?;

                let rect = menu::MULTIPLAYER_BUTTONS[0].rect;
                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))?;
                self.require_screen(ScreenName::NetworkMenu, "menu host")
            }
            MenuTarget::Introduction => {
                self.click_main_menu_button(4, "menu intro")?;
                self.require_screen(ScreenName::Introduction, "menu intro")
            }
            MenuTarget::Credits => {
                self.click_main_menu_button(5, "menu credits")?;
                self.require_screen(ScreenName::Credits, "menu credits")
            }
            MenuTarget::Setup => {
                self.click_main_menu_button(3, "menu setup")?;
                self.require_screen(ScreenName::Preferences, "menu setup")
            }
        }
    }
    /// Click on main menu button `index` (0..=6) checking that the screen
    /// actually changed (for `menu intro`/`menu credits`).
    pub(crate) fn click_main_menu_button(
        &mut self,
        index: usize,
        what: &str,
    ) -> Result<(), String> {
        if !matches!(self.screen, Screen::MainMenu) {
            return Err(format!(
                "{what}: нужен MainMenu, сейчас {}",
                self.screen_label()
            ));
        }

        let Some(button) = menu::MAIN_MENU_BUTTONS.get(index) else {
            return Err(format!("{what}: нет кнопки {index}"));
        };
        let rect = button.rect;

        self.send(InputEvent::MouseClick(
            rect.ulx + rect.width / 2,
            rect.uly + rect.height / 2,
        ))?;

        Ok(())
    }
    pub(crate) fn enter_multiplayer_menu(&mut self) -> Result<(), String> {
        match &self.screen {
            Screen::MultiplayerMenu => Ok(()),
            Screen::MainMenu => {
                let rect = menu::MAIN_MENU_BUTTONS[2].rect;
                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))?;

                if matches!(self.screen, Screen::MultiplayerMenu) {
                    Ok(())
                } else {
                    Err(format!(
                        "menu: ожидался MultiplayerMenu, сейчас {}",
                        self.screen_label()
                    ))
                }
            }
            _ => Err(format!(
                "menu: перейти в MultiplayerMenu можно только из MainMenu (сейчас {})",
                self.screen_label()
            )),
        }
    }
    pub(crate) fn setup(&mut self, action: SetupAction) -> Result<Flow, String> {
        let Some(current) = self.setup_screen() else {
            return Err(format!(
                "setup: нужен экран настройки, сейчас {}",
                self.screen_label()
            ));
        };

        let (x, y, what) = match action {
            SetupAction::Done => (514 + 2, 438 + 2, "Done"),
            SetupAction::Cancel => (354 + 2, 438 + 2, "Cancel"),
            SetupAction::Random => {
                if current != SetupScreen::Planet {
                    return Err(format!(
                        "setup random: кнопка Random есть только на экране планет (сейчас {:?})",
                        current
                    ));
                }
                (243 + 2, 438 + 2, "Random")
            }
        };

        self.send(InputEvent::MouseClick(x, y))?;

        let after = self.setup_screen();

        match (action, after) {
            (_, None) => {
                self.detail = Some(format!("{what} → {}", self.screen_label()));
                Ok(Flow::Continue)
            }
            (_, Some(screen)) if screen != current => {
                self.detail = Some(format!("{what} → {:?}", screen));
                Ok(Flow::Continue)
            }
            _ => {
                let status = match &self.screen {
                    Screen::LocalSetup(form) => form.status.clone(),
                    _ => String::new(),
                };

                Err(format!(
                    "setup {what}: экран не сменился (статус: «{status}»)"
                ))
            }
        }
    }
    pub(crate) fn players(&mut self, slot: u8, kind: TeamKind) -> Result<Flow, String> {
        if self.setup_screen() != Some(SetupScreen::Players) {
            return Err(format!(
                "players: нужен экран Players, сейчас {}",
                self.screen_label()
            ));
        }

        let column = match kind {
            TeamKind::Player => 0,
            TeamKind::Computer => 1,
            _ => 2,
        };
        let rect = setup::player_type_button_rect(slot as usize, column);

        self.send(InputEvent::MouseClick(
            rect.ulx + rect.width / 2,
            rect.uly + rect.height / 2,
        ))?;

        let actual = match &self.screen {
            Screen::LocalSetup(form) => form.setup.team_types.get(slot as usize).copied(),
            _ => None,
        };

        match actual {
            Some(actual) if actual == kind => {
                self.detail = Some(format!("слот {slot}: {kind:?}"));
                Ok(Flow::Continue)
            }
            Some(actual) => Err(format!(
                "players {slot} {kind:?}: в слоте {actual:?} (кнопку перекрыло правило режима?)"
            )),
            None => Err("players: форма настройки закрылась".to_string()),
        }
    }

    /// `ai_only on|off` — QA-only: allow a match with no human slots.
    ///
    /// The Players screen has no such control; the command sets the QA flag of the
    /// setup form after the slots are placed. `setup done` then validates the match
    /// as an all-AI match and skips the human start phases.
    pub(crate) fn ai_only(&mut self, enabled: bool) -> Result<Flow, String> {
        if self.setup_screen() != Some(SetupScreen::Players) {
            return Err(format!(
                "ai_only: the Players screen is required, now {}",
                self.screen_label()
            ));
        }

        let Screen::LocalSetup(form) = &mut self.screen else {
            return Err("ai_only: the setup form closed".to_string());
        };

        form.setup.qa_all_ai = enabled;
        self.detail = Some(format!(
            "all-AI QA match: {}",
            if enabled { "on" } else { "off" }
        ));

        Ok(Flow::Continue)
    }

    /// `builtin_ai SLOT` — QA-only: put the built-in AI back on a `Computer` slot.
    ///
    /// The setup screen no longer offers a driver choice (every AI slot is
    /// `plugin.bt-tree`), but the engine fallback (`SlotDriver::Builtin`) is still a
    /// supported path and several scenarios pin its timing/roster. The command mutates
    /// the form after `players ... computer`; it is not reachable from the UI.
    pub(crate) fn builtin_ai(&mut self, slot: u8) -> Result<Flow, String> {
        if self.setup_screen() != Some(SetupScreen::Players) {
            return Err(format!(
                "builtin_ai: the Players screen is required, now {}",
                self.screen_label()
            ));
        }

        let Screen::LocalSetup(form) = &mut self.screen else {
            return Err("builtin_ai: the setup form closed".to_string());
        };

        form.setup.set_team_driver(TeamId(slot), None);
        self.detail = Some(format!("slot {slot}: builtin"));

        Ok(Flow::Continue)
    }
}
