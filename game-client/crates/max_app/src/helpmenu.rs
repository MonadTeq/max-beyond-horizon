//! Help screen `HelpMenu` — C++ `helpmenu.cpp` + `help.json`/`language.json`.
//!
//! # Oracle
//!
//! * `HELPFRAM` window 301×231: `Window(HELPFRAM, GameManager_GetDialogWindowCenterMode())`,
//!   i.e. in game/`CargoMenu` — centered in the map area `(253,126)`, in the setup
//!   menu (`GameConfigMenu`/`PlanetSelectMenu`/`ChoosePlayerMenu`) — centered
//!   in the window `(169,124)`;
//! * text — `GNW_TEXT_FONT_5` (height 10), `GNW_TEXT_OUTLINE | 0xFF` in the area
//!   `Image(20, 20, 265, 160)`; `rows_per_page = 160 / 10 = 16`; if the text
//!   is shorter than a page, the block is centered vertically (`DrawText`);
//! * scrolling — `PageUp`/`PageDown` and the `BLDUP__U`/`BLDDWN_U` buttons 18×17 at
//!   (20,197)/(40,197) with a step of `rows_per_page` lines; the buttons are created only
//!   if there are more lines than a page;
//! * `Done` — `HELPOK_U/D` 65×24 at (120,193), label `_(4bfa)`, the keys
//!   `Enter`/`Esc` close the window; for the `GAME_SCREEN_SETUP` section C++ has
//!   a second `Keys` button (`_(f0d6)`) at (155,193), and `Done` is shifted to (85,193):
//!   it switches the text to the key hint `_(ceb6)`;
//! * C++ enters the "help mode" (`HelpMenu_Menu`): the player clicks an element
//!   of the screen, and the window shows **one** paragraph bound to the coordinates.
//!
//! # What the Rust client does
//!
//! The C++ mode is ported (`HelpMenu_Menu`): the `?`/`Help` button enables the
//! element selection mode (`HelpMode`), a click on an element converts the point
//! `HelpMenu_ScaleCursor` (`helpmenu.cpp:412`) and takes the `help.json` entry
//! (`Help::GetEntry`, `help.cpp:140`) — the window shows **one** paragraph, as in
//! the original (not the whole section text). Scrolling, the `BLDUP__/BLDDWN` buttons,
//! `Done`/`Keys` — 1:1; `Esc` closes the window and returns to the mode, a repeated
//! `Esc`/RMB/`?` disables the mode. Details — §33
//! `docs/analysis/visual-1to1-status.md`.
//!
//! The window palette is the `HELPFRAM` own palette (like the other big images
//! of the Rust client); the C++ port draws `HELPFRAM` with the system palette, but the indices
//! of the UI colors are the same in it.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use max_assets::image::{BigImage, SimpleImage};
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{
    draw_text_gnw, draw_text_gnw_centered_shadowed, draw_text_gnw_shadowed, GnwFontId,
};
use serde::Deserialize;

use crate::menu::{
    blit_simple, clean_status, draw_big_image_at, draw_image_button, wrap_gnw_text, MenuButtonPair,
};
use crate::panels::UiPalette;
use crate::ui::{InputEvent, Key};

// The `helpmenu` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::helpmenu::*` paths are unchanged.
mod assets;
mod content;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::HelpMenuAssets;
pub use self::content::entry_at;
pub use self::content::entry_by_name;
pub use self::content::entry_name;
pub use self::content::entry_text;
pub use self::content::keys_text;
pub use self::content::section_entries;
pub use self::content::section_line_count;
pub use self::content::section_text;

/// JSON with the help texts (generator `game-client/tools/gen_help_data.py`).
pub const HELP_JSON: &str = include_str!("../data/help.json");

/// `HELPFRAM` 301×231 (`Window(HELPFRAM, …)`).
pub const HELPFRAM_SIZE: (i32, i32) = (301, 231);
/// Help window in the setup menu: `((639-301)/2, (479-231)/2)`.
pub const MENU_RECT: PixelRect = PixelRect::new(169, 124, 301, 231);
/// Help window in game/mobilization: center of `WINDOW_MAIN_MAP` (180,18,448,448).
pub const GAME_RECT: PixelRect = PixelRect::new(253, 126, 301, 231);
/// Text area: `Image(20, 20, 265, 160)` (`HelpMenu` constructor).
pub const TEXT_RECT: PixelRect = PixelRect::new(20, 20, 265, 160);
/// `rows_per_page = 160 / Text_GetHeight()`; the `FONT5` height is 10.
pub const ROWS_PER_PAGE: usize = 16;
/// Text color: `GNW_TEXT_OUTLINE | 0xFF`.
pub const TEXT_COLOR: u8 = 0xFF;
/// Outline/shadow color of `Text_Blit` with outline — black (index 0).
pub const OUTLINE_COLOR: u8 = 0x00;
/// `Done` (not `GAME_SCREEN_SETUP`): `Button(HELPOK_U, HELPOK_D, 120, 193)`.
pub const DONE_RECT: PixelRect = PixelRect::new(120, 193, 65, 24);
/// `Done` for `GAME_SCREEN_SETUP`: (85,193).
pub const DONE_KEYS_RECT: PixelRect = PixelRect::new(85, 193, 65, 24);
/// `Keys` for `GAME_SCREEN_SETUP`: `Button(HELPOK_U, HELPOK_D, 155, 193)`.
pub const KEYS_RECT: PixelRect = PixelRect::new(155, 193, 65, 24);
/// Scroll up: `Button(BLDUP__U, BLDUP__D, 20, 197)`.
pub const SCROLL_UP_RECT: PixelRect = PixelRect::new(20, 197, 18, 17);
/// Scroll down: `Button(BLDDWN_U, BLDDWN_D, 40, 197)`.
pub const SCROLL_DOWN_RECT: PixelRect = PixelRect::new(40, 197, 18, 17);

/// Help section (the `section` value in `HelpMenu_Menu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HelpSection {
    /// `CARGO_SETUP` (`CargoMenu::ProcessKey`, the `?` key).
    Cargo,
    /// `PLANET_SETUP` (`PlanetSelectMenu::EventHelp`).
    Planet,
    /// `NEW_GAME_SETUP` (`ChoosePlayerMenu::EventHelp`, single game).
    NewGame,
    /// `HOT_SEAT_SETUP` (`ChoosePlayerMenu::EventHelp`, hot-seat).
    HotSeat,
    /// `OPTIONS_SETUP` (`GameConfigMenu::EventHelp`).
    Options,
    /// `CLAN_SETUP` (`ClanSelectMenu::EventHelp`).
    Clan,
    /// `RESEARCH_SETUP` (`ResearchMenu::OnClick_Help`).
    Research,
    /// `UPGRADES_SETUP` (`UpgradeMenu::ProcessKey`).
    Upgrades,
    /// `GAME_SCREEN_SETUP` (the `HELP_OF` panel, `GameManager_MenuClickHelpButton`).
    GameScreen,
    /// `ALLOCATE_SETUP` (`AllocMenu::Run`, the `?`/`Shift-/` button).
    Allocate,
    /// `TRANSFER_SETUP` (`TransferMenu::ProcessKey`, `Shift-/`).
    Transfer,
    /// `STATS_SETUP` (`UnitStatsMenu::Run`, the `?`/`Help` button).
    Stats,
    /// `REPORTS_SETUP` (`ReportMenu::Run`, the `?`/`Help` button).
    Reports,
    /// `PREFS_MENU_SETUP` (`OptionsMenu::ProcessKeyPress`, the `PREFSPIC` variant).
    Preferences,
    /// `SAVELOAD_SETUP` (`saveloadmenu.cpp:452-453`, the `?` button in save mode).
    SaveLoad,
    /// `LOAD_SETUP` (`saveloadmenu.cpp:454-456`, the `?` button in load mode).
    LoadMenu,
    /// `CHAT_MENU_SETUP` (`chatmenu.cpp:172-174`, the `?`/`Help` button).
    Chat,
    /// `SETUP_MENU_SETUP` (`OptionsMenu::ProcessKeyPress`, the `SETUPPIC` variant).
    Setup,
    /// `TRAINING_MENU_SETUP` (`GameSetupMenu::EventHelp`, training missions).
    TrainingMenu,
    /// `STAND_ALONE_MENU_SETUP` (`GameSetupMenu::EventHelp`, scenarios).
    StandAloneMenu,
    /// `CAMPAIGN_MENU` (`GameSetupMenu::EventHelp`, campaign).
    CampaignMenu,
    /// `MULTI_SCENARIO_MENU` (`GameSetupMenu::EventHelp`, scenarios/multiplayer).
    MultiScenarioMenu,
    /// `MULTI_PLAYER_SETUP` (`NetworkMenu::EventHelp`, the host lobby).
    MultiPlayerSetup,
    /// `MULTI_PLAYER_SETUP_CLIENT` (`NetworkMenu::EventHelp`, the join lobby).
    MultiPlayerSetupClient,
}

impl HelpSection {
    /// Section name in `help.json`/C++.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cargo => "CARGO_SETUP",
            Self::Planet => "PLANET_SETUP",
            Self::NewGame => "NEW_GAME_SETUP",
            Self::HotSeat => "HOT_SEAT_SETUP",
            Self::Options => "OPTIONS_SETUP",
            Self::Clan => "CLAN_SETUP",
            Self::Research => "RESEARCH_SETUP",
            Self::Upgrades => "UPGRADES_SETUP",
            Self::GameScreen => "GAME_SCREEN_SETUP",
            Self::Allocate => "ALLOCATE_SETUP",
            Self::Transfer => "TRANSFER_SETUP",
            Self::Stats => "STATS_SETUP",
            Self::Reports => "REPORTS_SETUP",
            Self::Preferences => "PREFS_MENU_SETUP",
            Self::SaveLoad => "SAVELOAD_SETUP",
            Self::LoadMenu => "LOAD_SETUP",
            Self::Chat => "CHAT_MENU_SETUP",
            Self::Setup => "SETUP_MENU_SETUP",
            Self::TrainingMenu => "TRAINING_MENU_SETUP",
            Self::StandAloneMenu => "STAND_ALONE_MENU_SETUP",
            Self::CampaignMenu => "CAMPAIGN_MENU",
            Self::MultiScenarioMenu => "MULTI_SCENARIO_MENU",
            Self::MultiPlayerSetup => "MULTI_PLAYER_SETUP",
            Self::MultiPlayerSetupClient => "MULTI_PLAYER_SETUP_CLIENT",
        }
    }

    /// Parsing of the short name (QA/`help cargo`).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "cargo" | "cargo_setup" => Some(Self::Cargo),
            "planet" | "planet_setup" => Some(Self::Planet),
            "newgame" | "new_game" | "new_game_setup" | "players" => Some(Self::NewGame),
            "hotseat" | "hot_seat" | "hot_seat_setup" => Some(Self::HotSeat),
            "options" | "options_setup" => Some(Self::Options),
            "clan" | "clan_setup" => Some(Self::Clan),
            "research" | "research_setup" => Some(Self::Research),
            "upgrades" | "upgrades_setup" => Some(Self::Upgrades),
            "game" | "game_screen" | "game_screen_setup" => Some(Self::GameScreen),
            "allocate" | "allocate_setup" => Some(Self::Allocate),
            "transfer" | "transfer_setup" | "xfer" => Some(Self::Transfer),
            "stats" | "stats_setup" | "unit_stats" => Some(Self::Stats),
            "reports" | "reports_setup" => Some(Self::Reports),
            "preferences" | "prefs" | "prefs_menu_setup" => Some(Self::Preferences),
            "saveload" | "save_load" | "saveload_setup" => Some(Self::SaveLoad),
            "load" | "load_menu" | "load_setup" => Some(Self::LoadMenu),
            "setup_menu" | "setup_menu_setup" | "setuphelp" => Some(Self::Setup),
            "training" | "training_menu" | "training_menu_setup" => Some(Self::TrainingMenu),
            "stand_alone" | "standalone" | "stand_alone_menu_setup" => Some(Self::StandAloneMenu),
            "campaign" | "campaign_menu" => Some(Self::CampaignMenu),
            "multi_scenario" | "multi_scenario_menu" | "scenarios" => Some(Self::MultiScenarioMenu),
            "multi_player_setup" | "multiplayer_setup" | "network_host" => {
                Some(Self::MultiPlayerSetup)
            }
            "multi_player_setup_client" | "multiplayer_setup_client" | "network_join" => {
                Some(Self::MultiPlayerSetupClient)
            }
            _ => None,
        }
    }
}

/// Where the window is opened: changes only the position (`GameManager_GetDialogWindowCenterMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpPlacement {
    /// Setup/main menu — `(169,124)`.
    Menu,
    /// Game/`CargoMenu` — `(253,126)`.
    Game,
}

/// The `HELPFRAM` window centered in an explicit map area — the in-game
/// placement of the dialogs (native `MAIN_MAP` gives the historical
/// [`GAME_RECT`]; the wide map rect in widescreen W1).
pub fn centered_help_rect(area: PixelRect) -> PixelRect {
    PixelRect::new(
        area.ulx + (area.width - 1 - HELPFRAM_SIZE.0) / 2,
        area.uly + (area.height - 1 - HELPFRAM_SIZE.1) / 2,
        HELPFRAM_SIZE.0,
        HELPFRAM_SIZE.1,
    )
}

impl HelpPlacement {
    /// Window rectangle in the 640×480 frame.
    pub const fn rect(self) -> PixelRect {
        match self {
            Self::Menu => MENU_RECT,
            Self::Game => GAME_RECT,
        }
    }

    /// Position for `Screen::LocalSetup`/`CargoMenu`/the game.
    pub const fn for_screen(in_game: bool) -> Self {
        if in_game {
            Self::Game
        } else {
            Self::Menu
        }
    }
}

/// Help window action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpAction {
    /// The window stays open.
    None,
    /// `Done`/`Enter`/`Esc` — close.
    Close,
}

// ---------------------------------------------------------------------------
// help.json data
// ---------------------------------------------------------------------------

/// One help paragraph/entry from `help.json`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct HelpEntry {
    /// Entry name (`UNIT_PICT`, `CANCEL_BUTTON`, …).
    pub name: String,
    /// `coordinates.ux` (C++ help cursor hit test; needed by the Rust client for tests).
    pub ux: i32,
    /// `coordinates.uy`.
    pub uy: i32,
    /// `coordinates.lx`.
    pub lx: i32,
    /// `coordinates.ly`.
    pub ly: i32,
    /// Text `en-US`.
    pub text: String,
}

#[derive(Debug, Deserialize)]
struct HelpFile {
    keys: String,
    sections: BTreeMap<String, Vec<HelpEntry>>,
}

/// Help mode — C++ `HelpMenu_Menu` (`helpmenu.cpp:315`): the cursor `CURSOR_HELP`,
/// a click on an element opens the window with the entry under the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpMode {
    /// Section.
    pub section: HelpSection,
    /// Where the mode is opened (menu/game) — for the window position.
    pub placement: HelpPlacement,
}

impl HelpMode {
    /// Mode for a section.
    pub const fn new(section: HelpSection, placement: HelpPlacement) -> Self {
        Self { section, placement }
    }

    /// Click on an element: `None` — no entry (the mode stays, as in C++).
    pub fn click(&self, x: i32, y: i32) -> Option<HelpScreen> {
        let index = entry_at(self.section, x, y)?;

        Some(HelpScreen::for_entry(self.section, self.placement, index))
    }
}

// ---------------------------------------------------------------------------
// Screen
// ---------------------------------------------------------------------------

/// Open help window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpScreen {
    section: HelpSection,
    placement: HelpPlacement,
    keys_mode: bool,
    lines: Vec<String>,
    row_index: usize,
    /// Index of the shown `help.json` entry.
    entry: usize,
    /// Map window the in-game window is centered in (`None` — the native
    /// placement of [`HelpPlacement::rect`]; the wide map rect in widescreen).
    area: Option<PixelRect>,
}

impl HelpScreen {
    /// Centers the in-game window in an explicit map window (widescreen W1).
    pub fn with_area(mut self, area: PixelRect) -> Self {
        self.area = Some(area);
        self
    }

    /// Window for the first section entry (a safeguard for calls without coordinates).
    pub fn new(section: HelpSection, placement: HelpPlacement) -> Self {
        Self::for_entry(section, placement, 0)
    }

    /// Window for entry `index` — C++ `HelpMenu(section, cursor_x, cursor_y)`
    /// shows **one** entry (`ResourceManager_GetHelpEntry`).
    pub fn for_entry(section: HelpSection, placement: HelpPlacement, index: usize) -> Self {
        let text = entry_text(section, index);

        Self {
            section,
            placement,
            keys_mode: false,
            lines: wrap_gnw_text(text, TEXT_RECT.width),
            row_index: 0,
            entry: index,
            area: None,
        }
    }

    /// Window for the entry under the point; `None` — no entry (C++ closes the window).
    pub fn for_point(
        section: HelpSection,
        placement: HelpPlacement,
        x: i32,
        y: i32,
    ) -> Option<Self> {
        let index = entry_at(section, x, y)?;

        Some(Self::for_entry(section, placement, index))
    }

    /// Section.
    pub const fn section(&self) -> HelpSection {
        self.section
    }

    /// Entry index.
    pub const fn entry(&self) -> usize {
        self.entry
    }

    /// Entry name (`UNIT_PICT`, …).
    pub fn entry_name(&self) -> Option<&'static str> {
        entry_name(self.section, self.entry)
    }

    /// Window position.
    pub const fn placement(&self) -> HelpPlacement {
        self.placement
    }

    /// Whether the key hint is shown (`GAME_SCREEN_SETUP`).
    pub const fn keys_mode(&self) -> bool {
        self.keys_mode
    }

    /// First visible line (0-based).
    pub const fn row_index(&self) -> usize {
        self.row_index
    }

    /// Total number of lines.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Text lines (for tests).
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Whether there is anything to scroll (`string_row_count > rows_per_page`).
    pub fn is_scrollable(&self) -> bool {
        self.lines.len() > ROWS_PER_PAGE
    }

    /// Window rectangle in the frame.
    pub fn window_rect(&self) -> PixelRect {
        match (self.placement, self.area) {
            (HelpPlacement::Game, Some(area)) => centered_help_rect(area),
            _ => self.placement.rect(),
        }
    }

    /// Text area in the frame.
    pub fn text_rect(&self) -> PixelRect {
        let window = self.window_rect();

        PixelRect::new(
            window.ulx + TEXT_RECT.ulx,
            window.uly + TEXT_RECT.uly,
            TEXT_RECT.width,
            TEXT_RECT.height,
        )
    }

    /// `Done` button in the frame (for `GAME_SCREEN_SETUP` — shifted left).
    pub fn done_rect(&self) -> PixelRect {
        let rect = if self.section == HelpSection::GameScreen {
            DONE_KEYS_RECT
        } else {
            DONE_RECT
        };
        let window = self.window_rect();

        PixelRect::new(
            window.ulx + rect.ulx,
            window.uly + rect.uly,
            rect.width,
            rect.height,
        )
    }

    /// `Keys` button in the frame (`GAME_SCREEN_SETUP`).
    pub fn keys_rect(&self) -> Option<PixelRect> {
        if self.section != HelpSection::GameScreen {
            return None;
        }
        let window = self.window_rect();

        Some(PixelRect::new(
            window.ulx + KEYS_RECT.ulx,
            window.uly + KEYS_RECT.uly,
            KEYS_RECT.width,
            KEYS_RECT.height,
        ))
    }

    /// Scroll buttons in the frame (if the text is longer than a page).
    pub fn scroll_rects(&self) -> Option<(PixelRect, PixelRect)> {
        if !self.is_scrollable() {
            return None;
        }
        let window = self.window_rect();

        Some((
            PixelRect::new(
                window.ulx + SCROLL_UP_RECT.ulx,
                window.uly + SCROLL_UP_RECT.uly,
                SCROLL_UP_RECT.width,
                SCROLL_UP_RECT.height,
            ),
            PixelRect::new(
                window.ulx + SCROLL_DOWN_RECT.ulx,
                window.uly + SCROLL_DOWN_RECT.uly,
                SCROLL_DOWN_RECT.width,
                SCROLL_DOWN_RECT.height,
            ),
        ))
    }

    /// Line `row` after `row_index` (within `rows_per_page`).
    pub fn visible_lines(&self) -> impl Iterator<Item = &String> {
        self.lines.iter().skip(self.row_index).take(ROWS_PER_PAGE)
    }

    /// Toggles the `Keys` text ↔ the section text — the `Keys` button
    /// (`HelpMenu::ProcessKey`, `case 1000`).
    pub fn toggle_keys(&mut self) {
        if self.section != HelpSection::GameScreen {
            return;
        }
        self.keys_mode = !self.keys_mode;
        let text = if self.keys_mode {
            keys_text().to_string()
        } else {
            entry_text(self.section, self.entry).to_string()
        };
        self.lines = wrap_gnw_text(&text, TEXT_RECT.width);
        self.row_index = 0;
    }

    /// `PageUp`: `row_index -= rows_per_page`, not below 0 (C++ animates line
    /// by line, the result is the same).
    pub fn page_up(&mut self) {
        if self.row_index == 0 {
            return;
        }
        self.row_index = self.row_index.saturating_sub(ROWS_PER_PAGE);
    }

    /// `PageDown`: C++ increases `row_index` by a page only while
    /// `row_index + rows_per_page < row_count`.
    pub fn page_down(&mut self) {
        if self.row_index + ROWS_PER_PAGE < self.lines.len() {
            self.row_index += ROWS_PER_PAGE;
        }
    }

    /// One line up/down (↑/↓ keys; in C++ only pages).
    pub fn scroll(&mut self, delta: i32) {
        let max = self.lines.len().saturating_sub(1);
        let next = (self.row_index as i64 + i64::from(delta)).clamp(0, max as i64);

        self.row_index = next as usize;
    }

    /// Window key (`HelpMenu::ProcessKey`).
    pub fn key(&mut self, key: Key) -> HelpAction {
        match key {
            Key::Escape | Key::Enter => HelpAction::Close,
            Key::PageUp => {
                self.page_up();
                HelpAction::None
            }
            Key::PageDown => {
                self.page_down();
                HelpAction::None
            }
            Key::Up => {
                self.scroll(-1);
                HelpAction::None
            }
            Key::Down => {
                self.scroll(1);
                HelpAction::None
            }
            Key::Char('k' | 'K') if self.section == HelpSection::GameScreen => {
                self.toggle_keys();
                HelpAction::None
            }
            Key::Char('?') => HelpAction::Close,
            _ => HelpAction::None,
        }
    }

    /// Input event (click/key). The mouse moves without effect.
    pub fn input(&mut self, event: InputEvent) -> HelpAction {
        match event {
            InputEvent::Key(key) => self.key(key),
            InputEvent::MouseClick(x, y) => self.click(x, y),
            _ => HelpAction::None,
        }
    }

    /// Click on the window in 640×480 frame coordinates.
    pub fn click(&mut self, x: i32, y: i32) -> HelpAction {
        if self.done_rect().contains(x, y) {
            return HelpAction::Close;
        }
        if self.keys_rect().is_some_and(|rect| rect.contains(x, y)) {
            self.toggle_keys();
            return HelpAction::None;
        }
        if let Some((up, down)) = self.scroll_rects() {
            if up.contains(x, y) {
                self.page_up();
            } else if down.contains(x, y) {
                self.page_down();
            }
        }

        HelpAction::None
    }

    /// Draws the window over the frame (C++ `HelpMenu::DrawText`).
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: Option<&HelpMenuAssets>,
        fallback: Option<UiPalette>,
    ) -> u32 {
        let window = self.window_rect();
        let palette = assets
            .and_then(|assets| assets.background.as_ref())
            .map(UiPalette::from_big_image)
            .or(fallback);

        let Some(palette) = palette else {
            return 0;
        };
        let font = GnwFontId::Font5.font();
        let mut painted = 0;

        if let Some(background) = assets.and_then(|assets| assets.background.as_ref()) {
            painted += draw_big_image_at(
                frame,
                background,
                &palette,
                (window.ulx, window.uly),
                window,
            );
        } else {
            frame.fill_rect(window, palette.rgba(0x22));
            painted += 1;
        }

        // An empty paragraph separator line (`\n\n`) takes space, as in C++.
        let text = self.text_rect();
        let block = font.height() * self.visible_lines().count() as i32;
        let mut y = text.uly;

        if self.line_count() <= ROWS_PER_PAGE {
            // C++: `if (text_full_height < 160) buffer += width * ((160 - height)/2)`.
            y += (TEXT_RECT.height - block).max(0) / 2;
        }

        for line in self.visible_lines() {
            painted += draw_text_gnw_shadowed(
                frame,
                text.ulx,
                y,
                font,
                line,
                palette.rgba(TEXT_COLOR),
                palette.rgba(OUTLINE_COLOR),
                palette.rgba(OUTLINE_COLOR),
            )
            .max(0) as u32;
            y += font.height();
        }

        // Scroll buttons — only when there are more lines than a page.
        if let Some((up, down)) = self.scroll_rects() {
            if let Some(pair) = assets.and_then(|assets| assets.up.as_ref()) {
                painted += blit_simple(frame, &palette, pair.image(false), up.ulx, up.uly, true);
            }
            if let Some(pair) = assets.and_then(|assets| assets.down.as_ref()) {
                painted +=
                    blit_simple(frame, &palette, pair.image(false), down.ulx, down.uly, true);
            }
        }

        // `Done` (`_(4bfa)` = "Done").
        let done = self.done_rect();
        if let Some(pair) = assets.and_then(|assets| assets.done.as_ref()) {
            painted += draw_image_button(
                frame,
                &palette,
                pair.image(false),
                pair.image(true),
                done,
                "Done",
                false,
            );
        } else {
            frame.fill_rect(done, palette.rgba(0x17));
            painted += 1;
            painted += draw_text_gnw_centered_shadowed(
                frame,
                done,
                font,
                "Done",
                palette.rgba(165),
                palette.rgba(175),
                palette.rgba(199),
            )
            .max(0) as u32;
        }

        // `Keys` (`_(f0d6)`) — only `GAME_SCREEN_SETUP`.
        if let Some(keys) = self.keys_rect() {
            if let Some(pair) = assets.and_then(|assets| assets.done.as_ref()) {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    keys,
                    "Keys",
                    false,
                );
            } else {
                frame.fill_rect(keys, palette.rgba(0x17));
                painted += 1;
                painted += draw_text_gnw_centered_shadowed(
                    frame,
                    keys,
                    font,
                    "Keys",
                    palette.rgba(165),
                    palette.rgba(175),
                    palette.rgba(199),
                )
                .max(0) as u32;
            }
        }

        // Status line of the Rust client: C++ does not have it, but it helps
        // distinguish "no text in help.json" from an empty window.
        if self.lines.is_empty() {
            painted += draw_text_gnw(
                frame,
                text.ulx,
                text.uly,
                font,
                &clean_status("No help text for this section"),
                palette.rgba(0x05),
            )
            .max(0) as u32;
        }

        painted
    }
}

#[cfg(test)]
#[path = "helpmenu_tests.rs"]
mod tests;
