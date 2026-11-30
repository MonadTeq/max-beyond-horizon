//! Saving and loading V70 in game — C++ `saveloadmenu.cpp` (P3).
//!
//! # Oracle
//!
//! * `saveload.cpp` — file names (`SaveLoad_GetSaveFileName`: `save<slot>.<ext>`,
//!   the extension depends on the mission category: `dta`/`tra`/`cam`/`hot`/`mlt`/`dmo`/
//!   `sce`/`mps`), the directory (`FilePathGamePref` for custom/hot-seat/multi,
//!   `FilePathGameData` for campaigns) and autosave (`game_manager.cpp:2500`:
//!   slot **10**, enabled by the `SETUP.auto_save` setting, the name — «(Turn N)»);
//! * `saveloadmenu.cpp` — the window: `LOADPIC` background 640×480, title
//!   `Text_TextBox(…, 229, 5, 181, 21)`; ten `FILE*_UP` slots 200×70 in two
//!   columns (`x = 402*(i/5)+16`, `y = 76*(i%5)+44`), each with the slot number
//!   centered in a 40×70 box (`FONT1`), the file name plate `FNAME_*` at (40,16)
//!   and the save type plate `FTYPE_*` at (145,16), and the editable save
//!   description at slot-local (45,42); up to 10 slots per page, page shifts by
//!   10 (`SaveLoadMenu_SaveSlotLimit` = 991 — the first slot of the last page);
//! * save-time policy of `SaveLoadMenu_Save` (`saveloadmenu.cpp:593-630`): the
//!   header seed, the `.bak` backup (`backup = true` — autosave only) and the
//!   quick save/load into the last slot (`GameManager_SaveLoadGame`,
//!   `game_manager.cpp:4032`) — S1 parity deltas, see the notes on
//!   [`save_seed`] and [`SaveConfirm`];
//! * buttons in the bottom row y=438 (`saveloadmenu.cpp:248-267`): page up/down
//!   (`MNUUAROU`/`MNUDAROU`, 33/63), `Save` (`MNUBTN2U`, 132, save mode),
//!   `Quit` (`MNUBTN3U`, 243, save mode → main menu), `Return`/`Cancel`
//!   (`MNUBTN4U`, 354), `?` (`MNUBTN5U`, 465 → `SAVELOAD_SETUP`/`LOAD_SETUP`)
//!   and `Load` (`MNUBTN6U`, 514);
//! * the save name — `char[30]` with a text edit in the selected slot.
//!
//! # What is implemented and what is not
//!
//! Implemented: the oracle slot grid with the file name/type plates, the slot
//! number, the editable description, pages, `Save`/`Load`/`Return`/`Quit`/`?`,
//! autosave. Not implemented: the `FILESFLC` window animation (it is decoration
//! only, and golden frames stay deterministic without it).
//!
//! # Network
//!
//! In the original saving in the network is **allowed**: `SaveLoadMenu_Save` broadcasts
//! packet 16 (`Remote_SendNetPacket_16`) and writes the file, while loading is forbidden
//! («Save/Load is not available in a network game», `saveloadmenu.cpp:461`).
//! In our protocol there is no packet 16 (`max-brh-docs/architecture/client/protocol.md`), so
//! the menu **does not open** in a network session and writes to the log that network
//! saving is not supported — otherwise the clients would diverge (see [`crate::App::open_save_menu`]).

use std::path::{Path, PathBuf};

use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::Planet;
use max_core::save::SaveFile;
use max_core::save_write::SaveMeta;
use max_core::team::TeamKind;
use max_core::victory::MissionCategory;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{
    draw_text_gnw, draw_text_gnw_centered, draw_text_gnw_shadowed, GnwFontId,
};

use crate::assets::Assets;
use crate::local::SessionChannel;
use crate::menu::{
    clean_status, draw_big_image_at, draw_image_button, wrap_gnw_text, MenuButtonPair,
};
use crate::panels::UiPalette;
use crate::ui::{InputEvent, Key};

/// Screen logical width (the original window).
pub const SCREEN_WIDTH: i32 = 640;
/// Screen logical height.
pub const SCREEN_HEIGHT: i32 = 480;

/// Slots per page (`SaveLoadMenu_SaveSlotsPerPage`).
pub const SLOTS_PER_PAGE: i32 = 10;
/// First slot (`SaveLoadMenu_FirstSaveSlot`).
pub const FIRST_SLOT: i32 = 1;
/// First slot of the last page (`SaveLoadMenu_SaveSlotLimit`).
pub const SLOT_LIMIT: i32 = 991;
/// Last reachable slot (`SaveLoadMenu_LastSaveSlot`).
pub const LAST_SLOT: i32 = SLOT_LIMIT + SLOTS_PER_PAGE - 1;
/// Autosave slot (`game_manager.cpp:2503`).
pub const AUTOSAVE_SLOT: i32 = 10;
/// Slot the quick save/load starts with — C++ `SaveLoadMenu_SaveSlot = 10`
/// (`game_manager.cpp:3053`); afterwards the slot last written or loaded.
pub const DEFAULT_SAVE_SLOT: i32 = AUTOSAVE_SLOT;

/// Title rectangle (`Text_TextBox(…, 229, 5, 181, 21, …)`).
pub const TITLE: PixelRect = PixelRect::new(229, 5, 181, 21);
/// Slot-local rectangle of the file name plate (`FNAME_UP/DN`, 100×18 at 40,16).
pub const SLOT_NAME_PLATE: PixelRect = PixelRect::new(40, 16, 100, 18);
/// Slot-local rectangle of the save type plate (`FTYPE_UP/DN`, 48×18 at 145,16).
pub const SLOT_TYPE_PLATE: PixelRect = PixelRect::new(145, 16, 48, 18);
/// Slot-local box of the slot number (`Text_TextBox(..., 0, 0, 40, 70)`).
pub const SLOT_NUMBER_BOX: PixelRect = PixelRect::new(0, 0, 40, 70);
/// Slot-local save-name edit line (`TextEdit(..., 45, 39, 143, 17, …)`).
pub const SLOT_NAME_EDIT: PixelRect = PixelRect::new(45, 42, 143, 10);
/// Slot grid: two columns of five rows (C++ `402*(i/5)+16`, `76*(i%5)+44`).
pub const SLOT_WIDTH: i32 = 200;
/// Slot height (the `FILE*_UP` picture is 200×70).
pub const SLOT_HEIGHT: i32 = 70;
/// `Save` button (`MNUBTN2U`, 109×40) — only in save mode.
pub const SAVE_BUTTON: PixelRect = PixelRect::new(132, 438, 109, 40);
/// `Quit` button (`MNUBTN3U`, 109×40): C++ `r_value = 1024` → main menu.
pub const QUIT_BUTTON: PixelRect = PixelRect::new(243, 438, 109, 40);
/// `Cancel`/`Return` button (`MNUBTN4U`, 109×40): C++ `r_value = 1000` →
/// exit without writing.
pub const CANCEL_BUTTON: PixelRect = PixelRect::new(354, 438, 109, 40);
/// `?` help button (`MNUBTN5U`, 48×40): `SAVELOAD_SETUP`/`LOAD_SETUP`.
pub const HELP_BUTTON: PixelRect = PixelRect::new(465, 438, 48, 40);
/// `Load` button (`MNUBTN6U`, 109×40) — available in both modes.
pub const LOAD_BUTTON: PixelRect = PixelRect::new(514, 438, 109, 40);
/// Page up (`MNUUAROU`, 28×29).
pub const PAGE_UP: PixelRect = PixelRect::new(33, 438, 28, 29);
/// Page down (`MNUDAROU`, 28×29).
pub const PAGE_DOWN: PixelRect = PixelRect::new(63, 438, 28, 29);
/// Diagnostic line for a write/read failure — the original has no such line, so
/// it is drawn only when non-empty (never on a normal frame/golden).
pub const STATUS: PixelRect = PixelRect::new(16, 422, 600, 14);

/// Slot rectangle on the page (`i` = 0..9).
pub fn slot_rect(index: usize) -> PixelRect {
    let i = index as i32;
    PixelRect::new(402 * (i / 5) + 16, 76 * (i % 5) + 44, SLOT_WIDTH, SLOT_HEIGHT)
}

/// Window mode: save or load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveLoadMode {
    /// `is_saving_allowed = true` — the file can be written and the name edited.
    Save,
    /// Selection of an existing save only.
    Load,
}

impl SaveLoadMode {
    /// Window title (`_(5426)` "Save/Load Menu" / `_(63e7)` "Load Menu").
    pub const fn title(self) -> &'static str {
        match self {
            Self::Save => "Save/Load Menu",
            Self::Load => "Load Menu",
        }
    }
}

/// Slot preview: what C++ shows in `SaveSlot::DrawSaveSlot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotPreview {
    /// Save name (the header `save_name`).
    pub save_name: String,
    /// Turn number.
    pub turn: i32,
    /// Planet.
    pub world: Planet,
    /// How many units are in the save.
    pub units: usize,
    /// «Team names separated by commas» for the preview line.
    pub teams: String,
    /// Format version.
    pub version: u16,
}

/// One page slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotInfo {
    /// Slot number in C++ terms (from 1).
    pub slot: i32,
    /// File name (`save3.hot`).
    pub file_name: String,
    /// Full path.
    pub path: PathBuf,
    /// The file exists and parses.
    pub in_use: bool,
    /// Preview, if the file was read.
    pub preview: Option<SlotPreview>,
}

/// What was pressed in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveLoadAction {
    /// Nothing (redraw).
    None,
    /// Save into the slot with this name.
    Save {
        /// Slot number (from 1).
        slot: i32,
        /// Save name (≤ 29 characters).
        name: String,
    },
    /// Load the slot.
    Load {
        /// Slot number (from 1).
        slot: i32,
    },
    /// Open the screen's help (`MNUBTN5U`, C++ `r_value = 1021`):
    /// `SAVELOAD_SETUP` (`saveloadmenu.cpp:452-456`).
    Help,
    /// `Quit` (`MNUBTN3U`, C++ `r_value = 1024`): `GameManager_GameState =
    /// GAME_STATE_3_MAIN_MENU` (`saveloadmenu.cpp:525-529`).
    QuitToMainMenu,
    /// Close the window.
    Cancel,
}

/// Save/load screen.
#[derive(Debug, Clone)]
pub struct SaveLoadMenu {
    /// Mode.
    pub mode: SaveLoadMode,
    /// Match category (defines the file extension and directory).
    pub category: MissionCategory,
    /// Save directory.
    pub dir: PathBuf,
    /// First slot of the page.
    pub first_slot: i32,
    /// Slots of the current page (always [`SLOTS_PER_PAGE`]).
    pub slots: Vec<SlotInfo>,
    /// Selected page slot (0..9).
    pub selected: Option<usize>,
    /// Editable name (`char[30]`, as in V70).
    pub name: String,
    /// The name is being edited (in save mode).
    pub editing: bool,
    /// Status/error line.
    pub status: String,
}

impl SaveLoadMenu {
    /// Opens the window on the first page (C++ `SaveLoadMenu_MenuLoop`).
    pub fn new(mode: SaveLoadMode, category: MissionCategory, dir: impl Into<PathBuf>) -> Self {
        let mut menu = Self {
            mode,
            category,
            dir: dir.into(),
            first_slot: FIRST_SLOT,
            slots: Vec::new(),
            selected: None,
            name: String::new(),
            // C++ creates the slot text edits but does not enter one:
            // `SaveLoadMenu_MenuLoop` starts with `save_slot_index = -1`
            // (`saveloadmenu.cpp:323-329`), the field opens on a slot click.
            editing: false,
            status: String::new(),
        };
        menu.reload();
        menu
    }

    /// File extension of the category (`SaveLoad_GetSaveFileName`).
    pub fn extension(category: MissionCategory) -> &'static str {
        match category {
            MissionCategory::Custom => "dta",
            MissionCategory::Training => "tra",
            MissionCategory::Campaign => "cam",
            MissionCategory::HotSeat => "hot",
            MissionCategory::Multiplayer => "mlt",
            MissionCategory::Demo => "dmo",
            MissionCategory::Scenario => "sce",
            MissionCategory::MultiPlayerScenario => "mps",
        }
    }

    /// Slot file name (`save<slot>.<ext>`).
    pub fn file_name(category: MissionCategory, slot: i32) -> String {
        format!("save{slot}.{}", Self::extension(category))
    }

    /// Full path of the slot (lowercase first, like `SaveLoad_GetFilePath`).
    pub fn file_path(dir: &Path, category: MissionCategory, slot: i32) -> PathBuf {
        dir.join(Self::file_name(category, slot))
    }

    /// Backup next to the save: `save1.dta` → `save1.bak`
    /// (C++ `std::filesystem::path::replace_extension(".bak")`,
    /// `saveloadmenu.cpp:763`).
    pub fn backup_path(path: &Path) -> PathBuf {
        path.with_extension("bak")
    }

    /// `SaveLoadMenu_CreateBackup` (`saveloadmenu.cpp:734`) for one slot.
    ///
    /// The oracle rotates `.bak` → `.ba1` … `.ba4` → `.ba5` before the rename. The
    /// owner decision for S1.2 keeps a **single** `.bak` (no rotation): an existing
    /// `.bak` is replaced by the previous slot. Like C++, a failed backup is only
    /// logged and never fails the save; the caller receives `None`.
    pub fn create_backup(path: &Path) -> Option<PathBuf> {
        if !path.exists() {
            return None;
        }
        let backup = Self::backup_path(path);
        // `std::filesystem::rename` over an existing file fails on Windows and
        // replaces it on POSIX; the original saves run on both, so remove first.
        match std::fs::remove_file(&backup) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!("save backup: cannot remove {}: {error}", backup.display());
                return None;
            }
        }
        match std::fs::rename(path, &backup) {
            Ok(()) => Some(backup),
            Err(error) => {
                tracing::warn!(
                    "save backup: cannot rename {} to {}: {error}",
                    path.display(),
                    backup.display()
                );
                None
            }
        }
    }

    /// Re-reads the page slots.
    pub fn reload(&mut self) {
        self.slots.clear();
        for index in 0..SLOTS_PER_PAGE {
            let slot = self.first_slot + index;
            let path = Self::file_path(&self.dir, self.category, slot);
            let mut info = SlotInfo {
                slot,
                file_name: Self::file_name(self.category, slot),
                path: path.clone(),
                in_use: false,
                preview: None,
            };
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(save) = SaveFile::parse(&bytes) {
                    let teams = save
                        .header
                        .team_names
                        .iter()
                        .enumerate()
                        .filter(|(team, name)| {
                            save.header.team_type[*team] != TeamKind::None
                                && !name.iter().all(|byte| *byte == 0)
                        })
                        .map(|(team, _)| save.header.team_name(team))
                        .collect::<Vec<_>>()
                        .join(", ");
                    info.in_use = true;
                    info.preview = Some(SlotPreview {
                        save_name: save.header.save_name(),
                        turn: save.game.turn_counter,
                        world: save.header.world,
                        units: save.units.len(),
                        teams,
                        version: save.header.version,
                    });
                }
            }
            self.slots.push(info);
        }
        if self.selected.is_none() {
            // C++ does not select a slot itself (`save_slot_index = -1`); for the keyboard
            // we choose a useful default: a free slot when saving and
            // the first occupied one when loading.
            self.selected = if self.mode == SaveLoadMode::Save {
                self.slots.iter().position(|slot| !slot.in_use)
            } else {
                self.slots.iter().position(|slot| slot.in_use)
            }
            .or(Some(0));
        }
    }

    /// The selected slot as a whole.
    pub fn selected_slot(&self) -> Option<&SlotInfo> {
        self.selected.and_then(|index| self.slots.get(index))
    }

    /// Changes the page (`GNW_KB_KEY_PAGEUP`/`PAGEDOWN`); `false` — already at the edge.
    pub fn page(&mut self, delta: i32) -> bool {
        if delta < 0 {
            if self.first_slot <= FIRST_SLOT {
                return false;
            }
            self.first_slot = (self.first_slot - SLOTS_PER_PAGE).max(FIRST_SLOT);
        } else {
            if self.first_slot >= SLOT_LIMIT {
                return false;
            }
            self.first_slot = (self.first_slot + SLOTS_PER_PAGE).min(SLOT_LIMIT);
        }
        self.selected = Some(0);
        self.reload();
        true
    }

    /// Selects a slot by page index; when saving, substitutes the name of the
    /// existing save (overwrite), and leaves the name of an empty slot alone.
    ///
    /// C++ `SaveLoadMenu_EventLoadSlotClick` (`saveloadmenu.cpp:279-299`) also
    /// enters the slot's text edit in save mode.
    pub fn select(&mut self, index: usize) {
        if index >= self.slots.len() {
            return;
        }
        self.selected = Some(index);
        if self.mode == SaveLoadMode::Save {
            self.editing = true;
            if let Some(preview) = self.slots[index].preview.as_ref() {
                self.name = preview.save_name.clone();
            }
        }
    }

    /// The "Save" action for the current slot.
    pub fn save_action(&mut self) -> SaveLoadAction {
        let Some(index) = self.selected else {
            self.status = "Select a save slot first".to_string();
            return SaveLoadAction::None;
        };
        let name = self.name.trim();
        if name.is_empty() {
            self.status = "Enter a name for the save".to_string();
            return SaveLoadAction::None;
        }
        let slot = self.slots[index].slot;
        SaveLoadAction::Save {
            slot,
            name: name.to_string(),
        }
    }

    /// The "Load" action for the current slot.
    pub fn load_action(&mut self) -> SaveLoadAction {
        let Some(index) = self.selected else {
            self.status = "Select a save slot first".to_string();
            return SaveLoadAction::None;
        };
        let slot = &self.slots[index];
        if !slot.in_use {
            self.status = format!("Slot {} is empty", slot.slot);
            return SaveLoadAction::None;
        }
        SaveLoadAction::Load { slot: slot.slot }
    }

    /// GNW control under the frame point: the page arrows, the buttons and the slot
    /// pictures. Used by the input layer to act on the **release** over the pressed
    /// control (`button.c:670-760`).
    ///
    /// The ids follow the C++ button array (`saveloadmenu.cpp:248-267`):
    /// `1` page up, `2` page down, `3` load, `4` help, `5` cancel/return,
    /// `6` quit (save mode), `7` save (save mode), `10 + i` slot `i`.
    pub fn button_at(&self, x: i32, y: i32) -> Option<usize> {
        if PAGE_UP.contains(x, y) {
            return Some(1);
        }
        if PAGE_DOWN.contains(x, y) {
            return Some(2);
        }
        if CANCEL_BUTTON.contains(x, y) {
            return Some(5);
        }
        if LOAD_BUTTON.contains(x, y) {
            return Some(3);
        }
        if HELP_BUTTON.contains(x, y) {
            return Some(4);
        }
        if self.mode == SaveLoadMode::Save {
            if QUIT_BUTTON.contains(x, y) {
                return Some(6);
            }
            if SAVE_BUTTON.contains(x, y) {
                return Some(7);
            }
        }

        for index in 0..self.slots.len() {
            if slot_rect(index).contains(x, y) {
                return Some(10 + index);
            }
        }

        None
    }

    /// Handles a mouse click in frame pixels.
    pub fn click(&mut self, x: i32, y: i32) -> SaveLoadAction {
        if PAGE_UP.contains(x, y) {
            self.page(-1);
            return SaveLoadAction::None;
        }
        if PAGE_DOWN.contains(x, y) {
            self.page(1);
            return SaveLoadAction::None;
        }
        if CANCEL_BUTTON.contains(x, y) {
            return SaveLoadAction::Cancel;
        }
        if LOAD_BUTTON.contains(x, y) {
            return self.load_action();
        }
        if HELP_BUTTON.contains(x, y) {
            return SaveLoadAction::Help;
        }
        if self.mode == SaveLoadMode::Save {
            if QUIT_BUTTON.contains(x, y) {
                return SaveLoadAction::QuitToMainMenu;
            }
            if SAVE_BUTTON.contains(x, y) {
                return self.save_action();
            }
        }

        for index in 0..self.slots.len() {
            if slot_rect(index).contains(x, y) {
                self.select(index);
                if self.mode == SaveLoadMode::Load {
                    return self.load_action();
                }
                return SaveLoadAction::None;
            }
        }

        SaveLoadAction::None
    }

    /// Handles a key.
    pub fn key(&mut self, key: Key) -> SaveLoadAction {
        match key {
            Key::Escape => return SaveLoadAction::Cancel,
            Key::PageUp => {
                self.page(-1);
            }
            Key::PageDown => {
                self.page(1);
            }
            Key::Up => self.step_selection(-1, 0),
            Key::Down => self.step_selection(1, 0),
            Key::Left => self.step_selection(0, -1),
            Key::Right => self.step_selection(0, 1),
            Key::Tab => self.editing = !self.editing,
            Key::Backspace => {
                if self.editing && self.mode == SaveLoadMode::Save {
                    self.name.pop();
                }
            }
            Key::Enter => {
                return if self.mode == SaveLoadMode::Load {
                    self.load_action()
                } else {
                    self.save_action()
                }
            }
            Key::Char(character) if self.editing && self.mode == SaveLoadMode::Save => {
                if self.name.len() < 29 && (character.is_ascii_graphic() || character == ' ') {
                    self.name.push(character);
                }
            }
            _ => {}
        }
        SaveLoadAction::None
    }

    /// Handles an input event as a whole.
    pub fn input(&mut self, event: InputEvent) -> SaveLoadAction {
        match event {
            InputEvent::Key(key) => self.key(key),
            InputEvent::MouseClick(x, y) => self.click(x, y),
            InputEvent::RightClick(_, _)
            | InputEvent::MouseMove(_, _)
            | InputEvent::MouseRelease(_, _)
            | InputEvent::MouseWheel(..) => SaveLoadAction::None,
        }
    }

    fn step_selection(&mut self, rows: i32, columns: i32) {
        let Some(current) = self.selected else {
            self.selected = Some(0);
            return;
        };
        let row = (current as i32 % 5 + rows).clamp(0, 4);
        let column = (current as i32 / 5 + columns).clamp(0, 1);
        let index = (column * 5 + row) as usize;
        self.select(index.min(self.slots.len().saturating_sub(1)));
    }

    /// Draws the window over the frame.
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }

        // The frame under the window is black: in C++ the transparent pixels of `LOADPIC`
        // show the game, but it is simpler (and more stable for golden frames) to fill black.
        frame.fill_rect(
            PixelRect::new(0, 0, SCREEN_WIDTH, SCREEN_HEIGHT),
            max_render::buffer::Rgba::rgb(0, 0, 0),
        );

        let menu_assets = assets.save_load.as_ref();
        let background = menu_assets.and_then(|menu| menu.background.as_ref());
        let mut painted = match background {
            Some(background) => crate::menu::draw_big_image(frame, background),
            None => 0,
        };
        let palette = background
            .map(UiPalette::from_big_image)
            .or_else(|| UiPalette::from_assets(assets))
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));
        let Some(palette) = palette else {
            return painted;
        };
        let font5 = GnwFontId::Font5.font();
        let font1 = GnwFontId::Font1.font();
        let font2 = GnwFontId::Font2.font();
        let green = palette.rgba(crate::setup::GREEN);
        let red = palette.rgba(0x01);
        let white = palette.rgba(0xFF);
        let yellow = palette.rgba(crate::setup::YELLOW.0);

        // Title — `Text_TextBox(window->buffer, …, 229, 5, 181, 21, COLOR_GREEN,
        // true)` (`saveloadmenu.cpp:174-175`): FONT5, horizontally centered in
        // 181 px, top at y = 5 (the buffer overload does not center vertically,
        // `text.cpp:700-743`).
        painted += draw_slot_title(frame, TITLE, font5, self.mode.title(), green);

        // Ten slots (`FILE1_UP`…`FILE10UP`), two columns of five rows.
        for index in 0..self.slots.len() {
            let rect = slot_rect(index);
            let slot = &self.slots[index];
            let selected = self.selected == Some(index);
            let pair = menu_assets.and_then(|menu| menu.slot_pair(index));

            match pair {
                Some(pair) => {
                    crate::menu::blit_simple(
                        frame,
                        &palette,
                        pair.image(selected),
                        rect.ulx,
                        rect.uly,
                        false,
                    );
                    painted += 1;
                }
                None => {
                    frame.fill_rect(rect, palette.rgba(0x18));
                    frame.fill_rect(
                        PixelRect::new(rect.ulx, rect.uly, rect.width, 1),
                        palette.rgba(0x5A),
                    );
                    painted += 1;
                }
            }

            // `FNAME_UP/DN` (40,16) and `FTYPE_UP/DN` (145,16) — the plates the
            // C++ blits into the slot picture (`SaveLoadMenu_DrawSaveSlotResource`,
            // `saveloadmenu.cpp:122-152`).
            if let Some(menu) = menu_assets {
                for (plate, offset) in [
                    (menu.name_plate.as_ref(), SLOT_NAME_PLATE),
                    (menu.type_plate.as_ref(), SLOT_TYPE_PLATE),
                ] {
                    if let Some(plate) = plate {
                        crate::menu::blit_simple(
                            frame,
                            &palette,
                            plate.image(selected),
                            rect.ulx + offset.ulx,
                            rect.uly + offset.uly,
                            false,
                        );
                        painted += 1;
                    }
                }
            }

            // Slot number — `Text_TextBox(..., 0, 0, 40, 70, true, true,
            // FontColor(165,177,199))` (`saveloadmenu.cpp:216-224`): FONT1,
            // centered in the whole 40×70 box, down `FontColor(5,58,199)`.
            let number_colors = if selected {
                (0x05, 0x3A, 0xC7)
            } else {
                (0xA5, 0xB1, 0xC7)
            };
            painted += draw_slot_number(
                frame,
                &palette,
                rect,
                font1,
                &slot.slot.to_string(),
                number_colors,
            );

            // Top line: `file_name` (`FNAME_*`) and the save type (`FTYPE_*`).
            // The up picture of an empty slot is blank; the down picture always
            // carries `file_name` and the category title (`SaveSlot::DrawSaveSlot`,
            // `saveloadmenu.cpp:714-732`).
            if selected || slot.in_use {
                let name = fit_label(&slot.file_name, SLOT_NAME_PLATE.width - 10, font5);
                painted += draw_plate_text(frame, rect, SLOT_NAME_PLATE, font5, &name, green);
                let title = save_type_title(self.category, slot.in_use);
                let title = fit_label(title, SLOT_TYPE_PLATE.width - 10, font2);
                painted += draw_plate_text(frame, rect, SLOT_TYPE_PLATE, font2, &title, green);
            }

            // Lower line: the editable save description (`TextEdit` at slot-local
            // 45,42, FONT5). White while the field is open, red otherwise
            // (`textedit.cpp:141-160`).
            let description = if selected {
                self.name.as_str()
            } else {
                slot.preview
                    .as_ref()
                    .map(|preview| preview.save_name.as_str())
                    .unwrap_or("")
            };

            if !description.is_empty() {
                let description = fit_label(description, SLOT_NAME_EDIT.width, font5);
                let color = if selected && self.editing { white } else { red };
                painted += draw_text_gnw(
                    frame,
                    rect.ulx + SLOT_NAME_EDIT.ulx,
                    rect.uly + SLOT_NAME_EDIT.uly,
                    font5,
                    &description,
                    color,
                )
                .max(0) as u32;
            }
        }

        // Buttons in C++ order (`saveloadmenu.cpp:248-267`): pages at 33/63;
        // `Save` (`MNUBTN2U`, 132) and `Quit` (`MNUBTN3U`, 243) in save mode;
        // `Return`/`Cancel` (`MNUBTN4U`, 354), `?` (`MNUBTN5U`, 465) and
        // `Load` (`MNUBTN6U`, 514).
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.page_up.as_ref()),
            PAGE_UP,
            "",
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.page_down.as_ref()),
            PAGE_DOWN,
            "",
            None,
            false,
        );
        if self.mode == SaveLoadMode::Save {
            painted += draw_button(
                frame,
                &palette,
                menu_assets.and_then(|menu| menu.save.as_ref()),
                SAVE_BUTTON,
                "Save",
                None,
                false,
            );
            painted += draw_button(
                frame,
                &palette,
                menu_assets.and_then(|menu| menu.quit.as_ref()),
                QUIT_BUTTON,
                "Quit",
                None,
                false,
            );
        }
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.cancel.as_ref()),
            CANCEL_BUTTON,
            if self.mode == SaveLoadMode::Save {
                "Return"
            } else {
                "Cancel"
            },
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.help.as_ref()),
            HELP_BUTTON,
            "?",
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.load.as_ref()),
            LOAD_BUTTON,
            "Load",
            None,
            false,
        );

        // Port-only diagnostic line for a failed write/read; the original window
        // has no status line, so nothing is drawn on a normal frame.
        if !self.status.is_empty() {
            painted += draw_text_gnw(
                frame,
                STATUS.ulx,
                STATUS.uly,
                font5,
                &clean_status(&self.status),
                yellow,
            )
            .max(0) as u32;
        }

        painted
    }
}

/// Save/load window resources from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct SaveLoadAssets {
    /// `LOADPIC` background 640×480.
    pub background: Option<BigImage>,
    /// `FILE1_UP/DN`…`FILE10UP/DN` pairs (index — page slot 0..9).
    pub slots: [Option<MenuButtonPair>; 10],
    /// `FNAME_UP/DN` — the file name plate inside a slot (40,16).
    pub name_plate: Option<MenuButtonPair>,
    /// `FTYPE_UP/DN` — the save type plate inside a slot (145,16).
    pub type_plate: Option<MenuButtonPair>,
    /// Page up (`MNUUAROU/D`).
    pub page_up: Option<MenuButtonPair>,
    /// Page down (`MNUDAROU/D`).
    pub page_down: Option<MenuButtonPair>,
    /// `Save` (`MNUBTN2U/D`, 132).
    pub save: Option<MenuButtonPair>,
    /// `Quit` (`MNUBTN3U/D`, 243).
    pub quit: Option<MenuButtonPair>,
    /// `Return`/`Cancel` (`MNUBTN4U/D`, 354).
    pub cancel: Option<MenuButtonPair>,
    /// `?` (`MNUBTN5U/D`, 465).
    pub help: Option<MenuButtonPair>,
    /// `Load` (`MNUBTN6U/D`, 514).
    pub load: Option<MenuButtonPair>,
}

impl SaveLoadAssets {
    /// Loads resources from the `MAX.RES` archive; a missing part is not an error.
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            let up = SimpleImage::decode(archive.read(up).ok()?).ok()?;
            let down = SimpleImage::decode(archive.read(down).ok()?).ok()?;
            Some(MenuButtonPair::new(up, down))
        };
        let mut slots: [Option<MenuButtonPair>; 10] = Default::default();
        for (index, slot) in slots.iter_mut().enumerate() {
            // C++ `FILE1_UP + i`: the tenth resource has no underscore in its name.
            *slot = if index < 9 {
                pair(
                    &format!("FILE{}_UP", index + 1),
                    &format!("FILE{}_DN", index + 1),
                )
            } else {
                pair("FILE10UP", "FILE10DN")
            };
        }
        Self {
            background: archive
                .read("LOADPIC")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            slots,
            name_plate: pair("FNAME_UP", "FNAME_DN"),
            type_plate: pair("FTYPE_UP", "FTYPE_DN"),
            page_up: pair("MNUUAROU", "MNUUAROD"),
            page_down: pair("MNUDAROU", "MNUDAROD"),
            save: pair("MNUBTN2U", "MNUBTN2D"),
            quit: pair("MNUBTN3U", "MNUBTN3D"),
            cancel: pair("MNUBTN4U", "MNUBTN4D"),
            help: pair("MNUBTN5U", "MNUBTN5D"),
            load: pair("MNUBTN6U", "MNUBTN6D"),
        }
    }

    /// Slot picture pair of a page.
    pub fn slot_pair(&self, index: usize) -> Option<&MenuButtonPair> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    /// Whether there is a background or slot pictures (otherwise the window is drawn with frames).
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.slots.iter().any(Option::is_some)
    }
}

/// Save type title shown in a slot — `SaveLoadMenu_SaveTypeTitles` indexed by
/// `save_file_type` (`saveloadmenu.cpp:53-55`, `:714-732`).
///
/// For an existing file the index is the save file category
/// (`SaveLoad_GetSaveFileCategory`, `saveload.cpp:1741-1784`): custom/training/
/// campaign/demo/scenario saves are all shown as `Custom`. An empty slot keeps the
/// **mission** category (`saveloadmenu.cpp:197`), so a training slot shows
/// `Learning`. `MultiPlayerScenario` resolves at runtime (network — `Multi`, with
/// human players — `Hot seat`, otherwise `Custom`); the window does not know the
/// remote flag, so the port takes the single-player `Custom` case and documents it.
pub fn save_type_title(category: MissionCategory, in_use: bool) -> &'static str {
    let index = if in_use {
        match category {
            MissionCategory::HotSeat => MissionCategory::HotSeat,
            MissionCategory::Multiplayer => MissionCategory::Multiplayer,
            MissionCategory::MultiPlayerScenario => MissionCategory::Custom,
            MissionCategory::Custom
            | MissionCategory::Training
            | MissionCategory::Campaign
            | MissionCategory::Demo
            | MissionCategory::Scenario => MissionCategory::Custom,
        }
    } else {
        category
    };

    match index {
        MissionCategory::Custom => "Custom",
        MissionCategory::Training => "Learning",
        MissionCategory::Campaign => "Campaign",
        MissionCategory::HotSeat => "Hot seat",
        MissionCategory::Multiplayer => "Multi",
        MissionCategory::Demo => "Demo",
        MissionCategory::Scenario => "Scenario",
        MissionCategory::MultiPlayerScenario => "MPS",
    }
}

/// Window title — the buffer overload of `Text_TextBox`
/// (`text.cpp:700-743`): horizontally centered in `rect`, top at `rect.uly`
/// (the caller sets `height` only for the row count, without vertical centering).
fn draw_slot_title(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    color: max_render::buffer::Rgba,
) -> u32 {
    let text_width = font.text_width(text) + 1;
    let spacing = (rect.width - text_width).max(0) / 2;

    draw_text_gnw(frame, rect.ulx + spacing, rect.uly, font, text, color).max(0) as u32
}

/// Slot number — `Text_TextBox(&slot_window, "%d", 0, 0, 40, 70, true, true,
/// FontColor(…))` (`saveloadmenu.cpp:216-224`): `Text_TextLine` centers the line
/// in 40×70 and post-processes the relief with the three palette indices.
fn draw_slot_number(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    slot: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    colors: (u8, u8, u8),
) -> u32 {
    let text_width = font.text_width(text) + 1;
    let spacing = ((SLOT_NUMBER_BOX.width - text_width) / 2).max(0);
    let y = slot.uly + ((SLOT_NUMBER_BOX.height + 1) - font.height()) / 2;

    draw_text_gnw_shadowed(
        frame,
        slot.ulx + spacing,
        y,
        font,
        text,
        palette.rgba(colors.0),
        palette.rgba(colors.1),
        palette.rgba(colors.2),
    )    .max(0) as u32
}

/// Text over a `FNAME_*`/`FTYPE_*` plate — `SaveLoadMenu_DrawSaveSlotResource`
/// (`saveloadmenu.cpp:122-152`): centered in the plate if it is more than 5 px
/// away from the edge, otherwise 5 px in; vertically `(height - Text_GetHeight)/2`.
fn draw_plate_text(
    frame: &mut RgbaBuffer,
    slot: PixelRect,
    plate: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    color: max_render::buffer::Rgba,
) -> u32 {
    let offset = (plate.width - font.text_width(text)) / 2;
    let offset = if offset > 5 { offset } else { 5 };
    let y = slot.uly + plate.uly + (plate.height - font.height()) / 2;

    draw_text_gnw(
        frame,
        slot.ulx + plate.ulx + offset,
        y,
        font,
        text,
        color,
    )
    .max(0) as u32
}

/// Button: the C++ picture or an honest frame with a label (like `buildmenu`).
fn draw_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    label: &str,
    mouse: Option<(i32, i32)>,
    active: bool,
) -> u32 {
    let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));

    if let Some(pair) = pair {
        return draw_image_button(
            frame,
            palette,
            pair.image(active),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    frame.fill_rect(rect, palette.rgba(crate::setup::TEXT));
    let mut painted = 1;
    if !label.is_empty() {
        draw_text_gnw_centered(frame, rect, GnwFontId::Font1.font(), label, palette.rgba(crate::setup::GREEN));
        painted += 1;
    }
    painted
}

/// Clipping of a long name by width (like `mobilize::fit_label`).
fn fit_label(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }
    let mut out = text.to_string();
    while !out.is_empty() && font.text_width(&format!("{out}..")) > max_width {
        out.pop();
    }
    format!("{out}..")
}

// ---------------------------------------------------------------------------
// S1.1 — save-time RNG seed
// ---------------------------------------------------------------------------

/// V70 header seed of a save — C++ `SaveLoadMenu_Save`
/// (`saveloadmenu.cpp:611-619`).
///
/// C++ computes `rng_seed = time(nullptr)` (or `Remote_RngSeed` in a network
/// game) and adds the bytes of the slot's **file name**
/// (`for (i …) rng_seed += file_name[i];`), then writes the value into the header
/// (`saveload.cpp:495`). On load the value seeds the `Randomizer`
/// (`saveload.cpp:776`), so the seed is simulation state, not a cosmetic field.
///
/// **Divergence from C++ (owner decision S1.1).** The wall clock makes a save
/// irreproducible, so the port substitutes the low word of the live
/// `Randomizer` state ([`crate::App::state_ref`] → `rng().state()[0]`) for
/// `time(nullptr)`. The addition of the file-name bytes is unchanged, so two
/// saves of the same state into the same slot write the same seed (QA), while a
/// different game state or slot produces a different one, exactly like the
/// oracle's fresh seed. The value enters the state digest only through the RNG:
/// `SaveMeta::rng_seed` itself is not part of `snapshot_bytes`
/// (`state-model.md` §3.12), the loaded `Randomizer` state is.
pub fn save_seed(file_name: &str, base: u32) -> u32 {
    let mut seed = base;
    for byte in file_name.bytes() {
        seed = seed.wrapping_add(u32::from(byte));
    }
    seed
}

// ---------------------------------------------------------------------------
// S1.3 — quick save/load confirmation (`OKCancelMenu`)
// ---------------------------------------------------------------------------

/// `OKCancelMenu` caption for a quick save — `_(e285)`.
pub const CONFIRM_SAVE_CAPTION: &str = "OK to save file?";
/// `OKCancelMenu` caption for a quick load — `_(470e)`.
pub const CONFIRM_LOAD_CAPTION: &str = "OK to load file?";
/// `OK` (`HELPOK_U/D`, 65×24) at local (155, 193) — `okcancelmenu.cpp:30`.
pub const CONFIRM_OK: PixelRect = PixelRect::new(155, 193, 65, 24);
/// `Cancel` (`XFRCAN_U/D`, 64×24) at local (85, 193) — `okcancelmenu.cpp:31`.
pub const CONFIRM_CANCEL: PixelRect = PixelRect::new(85, 193, 64, 24);
/// Caption area of `HELPFRAM` (`PopupMenu_CaptionUlx/Uly`, 265×175).
pub const CONFIRM_TEXT: PixelRect = PixelRect::new(20, 14, 265, 175);

/// What the quick save/load confirmation will do after `OK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveConfirmAction {
    /// Write the current match into the slot under the existing save name
    /// (`GameManager_SaveLoadGame(true)`, `game_manager.cpp:4056`).
    Save {
        /// Slot number (from 1).
        slot: i32,
        /// The name already stored in the slot (`save_file_info.save_name`).
        name: String,
    },
    /// Load the slot (`GameManager_SaveLoadGame(false)`, `game_manager.cpp:4067`).
    Load {
        /// Slot number (from 1).
        slot: i32,
    },
}

/// Choice made in the `OKCancelMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    /// The window stays open.
    None,
    /// `OK`/`Enter`.
    Ok,
    /// `Cancel`/`Esc`.
    Cancel,
}

/// Modal `OKCancelMenu` of the quick save/load (`okcancelmenu.cpp`).
///
/// C++ `GameManager_SaveLoadGame` reads the last slot
/// (`SaveLoadMenu_SaveSlot`), takes the save name from the slot's file and asks
/// `OKCancelMenu_Menu("OK to save file?\n<file>\n\"<name>\"")`; `OK` writes into
/// the same slot, `Cancel` does nothing. The window is a `HELPFRAM` popup with
/// the caption area (20, 14, 265, 175), `Cancel` (85, 193) and `OK` (155, 193).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveConfirm {
    action: SaveConfirmAction,
    lines: Vec<String>,
}

impl SaveConfirm {
    /// Confirmation of `action` with the C++ caption `caption` (the lines are
    /// wrapped by [`CONFIRM_TEXT`] width, `\n` is a hard break).
    pub fn new(action: SaveConfirmAction, caption: &str) -> Self {
        Self {
            action,
            lines: wrap_gnw_text(caption, CONFIRM_TEXT.width),
        }
    }

    /// The action `OK` performs.
    pub const fn action(&self) -> &SaveConfirmAction {
        &self.action
    }

    /// Caption lines.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Window rectangle — `Window(HELPFRAM, GameManager_GetDialogWindowCenterMode())`.
    pub fn window_rect(&self) -> PixelRect {
        crate::helpmenu::HelpPlacement::Game.rect()
    }

    /// `OK` in the frame.
    pub fn ok_rect(&self) -> PixelRect {
        offset_rect(CONFIRM_OK, self.window_rect())
    }

    /// `Cancel` in the frame.
    pub fn cancel_rect(&self) -> PixelRect {
        offset_rect(CONFIRM_CANCEL, self.window_rect())
    }

    /// Keys/clicks: `Enter` — `OK`, `Esc` — `Cancel` (`okcancelmenu.cpp:53-57`).
    pub fn input(&self, event: InputEvent) -> ConfirmChoice {
        match event {
            InputEvent::Key(Key::Enter) => ConfirmChoice::Ok,
            InputEvent::Key(Key::Escape) => ConfirmChoice::Cancel,
            InputEvent::MouseClick(x, y) => {
                if self.ok_rect().contains(x, y) {
                    ConfirmChoice::Ok
                } else if self.cancel_rect().contains(x, y) {
                    ConfirmChoice::Cancel
                } else {
                    ConfirmChoice::None
                }
            }
            _ => ConfirmChoice::None,
        }
    }

    /// Draws the popup: `HELPFRAM`, the centered caption, `Cancel` and `OK`.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        help: Option<&crate::helpmenu::HelpMenuAssets>,
        transfer: Option<&crate::transfermenu::TransferMenuAssets>,
        fallback: Option<UiPalette>,
    ) -> u32 {
        let window = self.window_rect();
        let background = help.and_then(|assets| assets.background.as_ref());
        let Some(palette) = background.map(UiPalette::from_big_image).or(fallback) else {
            return 0;
        };
        let font = GnwFontId::Font5.font();
        let mut painted = 0;

        if let Some(background) = background {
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

        // `Text_TextBox(..., 265, 175, GNW_TEXT_OUTLINE | 0xFF, center)`: the block
        // is centered vertically while it is below a page and each line is centered.
        let block = font.height() * self.lines.len() as i32;
        let mut y = window.uly + CONFIRM_TEXT.uly;
        if block < CONFIRM_TEXT.height {
            y += (CONFIRM_TEXT.height - block) / 2;
        }
        for line in &self.lines {
            let width = font.text_width(line).min(CONFIRM_TEXT.width);
            let x = window.ulx + CONFIRM_TEXT.ulx + (CONFIRM_TEXT.width - width) / 2;
            painted += draw_text_gnw(frame, x, y, font, line, palette.rgba(0xFF)).max(0) as u32;
            y += font.height();
        }

        let cancel = self.cancel_rect();
        match transfer.and_then(|assets| assets.cancel.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    cancel,
                    CONFIRM_CANCEL_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(cancel, palette.rgba(0x17));
                painted += 1;
            }
        }

        let ok = self.ok_rect();
        match help.and_then(|assets| assets.done.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    ok,
                    CONFIRM_OK_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(ok, palette.rgba(0x17));
                painted += 1;
            }
        }

        painted
    }
}

/// `OK` label of `OKCancelMenu` (`_(755f)`).
pub const CONFIRM_OK_LABEL: &str = "OK";
/// `Cancel` label of `OKCancelMenu` (`_(2879)`).
pub const CONFIRM_CANCEL_LABEL: &str = "Cancel";

/// Local popup rectangle → frame coordinates.
fn offset_rect(rect: PixelRect, window: PixelRect) -> PixelRect {
    PixelRect::new(
        window.ulx + rect.ulx,
        window.uly + rect.uly,
        rect.width,
        rect.height,
    )
}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

// The save directory belongs to the `AppConfig`, not to the match: it is needed by
// every application type (the network application writes `preferences.ini` too).
impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// `FilePathGamePref`: `--save-dir`, otherwise `<game_root>/saves`.
    ///
    /// In the portable layout (`distro-installers.md` §B) the game root is the
    /// catalog the game was installed into, so player saves never leave it. A
    /// library/test configuration without a catalog keeps the historical default
    /// ([`Self::save_data_dir`], next to `MAX.RES`).
    pub fn save_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .save_dir
            .clone()
            .or_else(|| {
                config
                    .game_root
                    .as_ref()
                    .map(|root| root.join(crate::layout::SAVES_DIR_NAME))
            })
            .unwrap_or_else(|| self.save_data_dir())
    }

    /// `FilePathGameData`: `--save-data-dir`, otherwise `<game_root>/missions`.
    ///
    /// Without a portable catalog the path is the `MAX.RES` directory (the S1.4
    /// simplification: the port has no SDL preference directory).
    pub fn save_data_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .save_data_dir
            .clone()
            .or_else(|| {
                config
                    .game_root
                    .as_ref()
                    .map(|root| root.join(crate::layout::MISSIONS_DIR_NAME))
            })
            .or_else(|| config.max_res.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Root directory of a category's V70 saves — C++ `SaveLoad_GetFilePath`
    /// (`saveload.cpp:72-78`): `FilePathGamePref` for
    /// [`MissionCategory::uses_pref_dir`] categories, `FilePathGameData` otherwise.
    pub fn save_root(&self, category: MissionCategory) -> PathBuf {
        if category.uses_pref_dir() {
            self.save_dir()
        } else {
            self.save_data_dir()
        }
    }
}

impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// Match category for file/slot names.
    pub fn save_category(&self) -> MissionCategory {
        if self.local().is_some_and(|local| local.is_hot_seat()) {
            MissionCategory::HotSeat
        } else {
            self.state_ref().mission_category()
        }
    }

    /// Open save/load window.
    pub fn save_load(&self) -> Option<&SaveLoadMenu> {
        self.save_load.as_ref()
    }

    /// The editable window.
    pub fn save_load_mut(&mut self) -> Option<&mut SaveLoadMenu> {
        self.save_load.as_mut()
    }

    /// Closes the window.
    pub fn close_save_load(&mut self) {
        self.save_load = None;
    }

    /// Opens the save window (`File` button, `Alt+F` in C++).
    ///
    /// In a lockstep session returns `false` and writes the explanation to the log:
    /// in the original saving broadcasts packet 16, which does not exist in our
    /// protocol. The channel is the session capability (SDL/UI Stage C2).
    pub fn open_save_menu(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud
                .push_log("Save is not available in a network game (packet 16 is not ported)");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Save requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let dir = self.save_root(category);
        let default = self
            .local()
            .map(|local| local.setup.player_name.clone())
            .unwrap_or_else(|| "Save".to_string());
        let mut menu = SaveLoadMenu::new(SaveLoadMode::Save, category, dir);
        menu.name = default.chars().take(29).collect();
        // The keyboard scenario "S → Enter" writes into the first free slot.
        if let Some(index) = menu.slots.iter().position(|slot| !slot.in_use) {
            menu.selected = Some(index);
        }
        self.save_load = Some(menu);
        true
    }

    /// Opens the load window (C++ `Alt+L`).
    ///
    /// In the network loading is forbidden in the original too (`saveloadmenu.cpp:461`).
    pub fn open_load_menu(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud
                .push_log("Load is not available in a network game");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Load requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let dir = self.save_root(category);
        self.save_load = Some(SaveLoadMenu::new(SaveLoadMode::Load, category, dir));
        true
    }

    /// Saves the match into a slot (`save<slot>.<ext>`).
    ///
    /// The directory follows the category ([`Self::save_root`], S1.4); the write
    /// goes through [`Self::save_v70_to`], so the quick save (S1.3) and the window
    /// share one format.
    pub fn save_game_to_slot(&mut self, slot: i32, save_name: &str) -> Result<PathBuf, String> {
        let category = self.save_category();
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        self.save_v70_to(&path, save_name)?;
        Ok(path)
    }

    /// Writes the V70 save of the current match to the path (no backup — C++
    /// `SaveLoadMenu_Save(..., backup = false)`).
    pub fn save_v70_to(
        &mut self,
        path: impl AsRef<Path>,
        save_name: &str,
    ) -> Result<usize, String> {
        self.save_v70_to_backup(path.as_ref(), save_name, false)
    }

    /// Writes the V70 save and, when `backup`, moves the previous file to `.bak`
    /// first (C++ `SaveLoadMenu_Save(..., backup)`, `saveloadmenu.cpp:593-603`).
    ///
    /// `backup = true` is used by the autosave only (`game_manager.cpp:2507`);
    /// the menu and the quick save pass `false` exactly like the oracle.
    pub fn save_v70_to_backup(
        &mut self,
        path: &Path,
        save_name: &str,
        backup: bool,
    ) -> Result<usize, String> {
        // C++: `CreateBackup` runs before `SaveLoad_Save`, so the previous file is
        // already the `.bak` when the new one is written.
        if backup {
            SaveLoadMenu::create_backup(path);
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = self.save_v70_bytes_for(save_name, &file_name)?;
        std::fs::write(path, &bytes)
            .map_err(|error| format!("не удалось записать {}: {error}", path.display()))?;
        Ok(bytes.len())
    }

    /// V70 save bytes of the current match (with [`SaveMeta`] updated).
    ///
    /// No slot file name is known here, so the seed addition of
    /// [`save_seed`] gets an empty name; a real write path uses
    /// [`Self::save_v70_bytes_for`].
    pub fn save_v70_bytes(&mut self, save_name: &str) -> Result<Vec<u8>, String> {
        self.save_v70_bytes_for(save_name, "")
    }

    /// V70 save bytes with the slot's file name for the seed
    /// (C++ `SaveLoadMenu_Save` adds every byte of `file_name`).
    pub fn save_v70_bytes_for(
        &mut self,
        save_name: &str,
        file_name: &str,
    ) -> Result<Vec<u8>, String> {
        self.sync_save_meta(save_name, file_name);
        self.state_ref()
            .to_save_bytes()
            .map_err(|error| format!("V70-запись: {error}"))
    }

    /// Updates the "external" fields of the save before writing: name, RNG seed,
    /// turn timer, the player's UI fields and the team message log.
    fn sync_save_meta(&mut self, save_name: &str, file_name: &str) {
        let team = usize::from(self.state_ref().player_team().0).min(3);
        let rng_word = self.state_ref().rng().state()[0];
        let seed = save_seed(file_name, rng_word);
        let timer_left = self
            .local()
            .map(|local| local.timer_left.ceil().max(0.0) as u16)
            .unwrap_or(0);
        let (center_x, center_y) = self.viewport().center();
        let zoom = self.viewport().zoom();
        let messages: Vec<String> = self.hud().log.lines().to_vec();
        let camera_x = (center_x / 64).clamp(0, 111) as i16;
        let camera_y = (center_y / 64).clamp(0, 111) as i16;
        let existing = self.state_ref().save_meta().message_logs[team].len();
        let zoom_level = zoom.min(u32::from(u16::MAX)) as u16;

        let preferences = self.preferences().to_ini();
        // `SaveLoad_Save` (`saveload.cpp:426,502-511`): the team name —
        // `menu_team_name_setting` (edited by the in-game `OptionsMenu`), the timers —
        // the current `settings["timer"]`/`["endturn"]` (they could have been changed by
        // `Preferences` after the match started).
        let live_names: Vec<(usize, String)> = self
            .local()
            .map(|local| {
                (0..4)
                    .filter(|team| local.setup.team_types[*team] != TeamKind::None)
                    .map(|team| {
                        (
                            team,
                            local.display_name(max_core::TeamId(team as u8)),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (turn_timer, endturn) = (
            self.preferences().turn_timer.max(0),
            self.preferences().endturn.max(0),
        );
        // B2 audit — save/meta install, not a simulation mutation: `save_meta`
        // holds the V70 header/preferences/camera data written by `SaveLoad_Save`
        // and is not part of `GameState::snapshot_bytes`; no `Command` exists for
        // it, and it is written only while assembling a save file.
        let meta = self.universe.save_meta_mut();
        SaveMeta::set_name(&mut meta.save_name, save_name);
        // S1.1: the fresh save-time seed (deterministic replacement of C++ `time()`).
        meta.rng_seed = seed;
        meta.turn_timer = timer_left;
        meta.turn_timer_time = turn_timer.clamp(0, i32::from(u16::MAX)) as u16;
        meta.endturn_time = endturn.clamp(0, i32::from(u16::MAX)) as u16;
        meta.ini_options.turn_timer = turn_timer;
        meta.ini_options.endturn = endturn;
        for (team, name) in live_names {
            SaveMeta::set_name(&mut meta.team_names[team], &name);
        }
        // `IniPreferences` (7 × `signed int`): the current player settings, as
        // `SaveLoad_Save` (`saveload.cpp:547` — `settings->GetNumericValue`).
        meta.ini_preferences = preferences;
        // Camera/zoom of the player — like `GameManager_GuiSwitchTeam` + `CTInfo`.
        meta.team_ui[team].camera_position = max_core::geo::Point::new(camera_x, camera_y);
        meta.team_ui[team].zoom_level = zoom_level;
        // UI log → the team's `MessageLogList` (V70): only new lines.
        for line in messages.iter().skip(existing.min(messages.len())) {
            let mut text = line.chars().take(120).collect::<String>().into_bytes();
            text.push(0);
            meta.message_logs[team].push(max_core::save::MessageLogEntry {
                text,
                unit_object_index: 0,
                unit: None,
                point: max_core::geo::Point::new(camera_x, camera_y),
                is_alert_message: false,
                id: 0xFFFF,
            });
        }
    }

    /// End-of-turn autosave (C++ `SETUP.auto_save`, slot 10).
    ///
    /// C++ writes it on entering `GameManager_UpdateGui` of the round's first team
    /// (`game_manager.cpp:2500`) — see `local::local_finish_round`. The call passes
    /// `backup = true` (`game_manager.cpp:2507`), so an overwritten autosave keeps
    /// the previous file as `save10.bak` (S1.2).
    pub fn autosave(&mut self) -> Option<PathBuf> {
        if !self.config().autosave || !self.preferences().auto_save || !self.local_active() {
            return None;
        }
        let name = format!("(Turn {})", self.state_ref().turn_counter());
        let category = self.save_category();
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, AUTOSAVE_SLOT);
        if let Err(error) = self.save_v70_to_backup(&path, &name, true) {
            self.hud.push_log(format!("Autosave failed: {error}"));
            return None;
        }
        self.hud
            .push_log(format!("Autosave: {}", path.display()));
        Some(path)
    }

    // -----------------------------------------------------------------------
    // S1.3 — quick save/load into the last slot (`GameManager_SaveLoadGame`)
    // -----------------------------------------------------------------------

    /// The slot written or loaded last — C++ `SaveLoadMenu_SaveSlot`.
    pub const fn last_save_slot(&self) -> i32 {
        self.last_save_slot
    }

    /// Sets the quick save/load target (the window save handler does this after a
    /// successful write, `saveloadmenu.cpp:440`).
    pub fn set_last_save_slot(&mut self, slot: i32) {
        self.last_save_slot = slot;
    }

    /// Open `OKCancelMenu` of the quick save/load, if any.
    pub fn save_confirm(&self) -> Option<&SaveConfirm> {
        self.save_confirm.as_ref()
    }

    /// Forwards an input event to the open confirmation.
    pub fn save_confirm_input(&mut self, event: InputEvent) -> ConfirmChoice {
        self.save_confirm
            .as_ref()
            .map(|confirm| confirm.input(event))
            .unwrap_or(ConfirmChoice::None)
    }

    /// Closes the confirmation without an action (cancel/escape).
    pub fn close_save_confirm(&mut self) {
        self.save_confirm = None;
    }

    /// Takes the action of the confirmation and closes it.
    pub fn take_save_confirm_action(&mut self) -> Option<SaveConfirmAction> {
        self.save_confirm
            .take()
            .map(|confirm| confirm.action().clone())
    }

    /// `Alt+S` — C++ `GameManager_SaveLoadGame(true)` (`game_manager.cpp:4032`).
    ///
    /// If the last slot holds a valid save, opens the `OKCancelMenu` with the
    /// slot's existing name (`save_file_info.save_name`); otherwise falls back to
    /// the full save window (`GameManager_MenuClickFileButton`). In a network game
    /// the original broadcasts packet 16, which is not ported — same refusal as
    /// [`Self::open_save_menu`].
    pub fn quick_save(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud
                .push_log("Save is not available in a network game (packet 16 is not ported)");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Save requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let slot = self.last_save_slot;
        let file_name = SaveLoadMenu::file_name(category, slot);
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        let Some(save_name) = slot_save_name(&path) else {
            // `SaveLoad_GetSaveFileInfo` failed: C++ opens the full window.
            return self.open_save_menu(channel);
        };
        let caption = confirm_caption(CONFIRM_SAVE_CAPTION, &file_name, &save_name);
        self.save_confirm = Some(SaveConfirm::new(
            SaveConfirmAction::Save {
                slot,
                name: save_name,
            },
            &caption,
        ));
        true
    }

    /// `Alt+L` — C++ `GameManager_SaveLoadGame(false)` (`game_manager.cpp:4032`).
    ///
    /// The network refusal mirrors `saveloadmenu.cpp:461` («Save/Load is not
    /// available in a network game»); the fallback to the full window matches C++.
    pub fn quick_load(&mut self, channel: SessionChannel) -> bool {
        if channel.is_lockstep() {
            self.hud.push_log("Load is not available in a network game");
            return false;
        }
        if !self.local_active() {
            self.hud
                .push_log("Load requires a local game (Single Player or Hot Seat)");
            return false;
        }
        let category = self.save_category();
        let slot = self.last_save_slot;
        let file_name = SaveLoadMenu::file_name(category, slot);
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        let Some(save_name) = slot_save_name(&path) else {
            return self.open_load_menu(channel);
        };
        self.save_confirm = Some(SaveConfirm::new(
            SaveConfirmAction::Load { slot },
            &confirm_caption(CONFIRM_LOAD_CAPTION, &file_name, &save_name),
        ));
        true
    }
}

/// `SaveLoad_GetSaveFileInfo` (`saveload.cpp:141`): the slot file exists, parses,
/// and its header `save_name` is reused by the quick save and shown by the caption.
fn slot_save_name(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let save = SaveFile::parse(&bytes).ok()?;
    Some(save.header.save_name())
}

/// C++ caption `_(e285)`/`_(470e)`: `"OK to save file?\n%s\n\"%s\""`.
fn confirm_caption(prefix: &str, file_name: &str, save_name: &str) -> String {
    format!("{prefix}\n{file_name}\n\"{save_name}\"")
}

// Loading a V70 save starts a **local** match (`start_local_game_from_save`), so the
// two loaders stay on `App<LocalDispatcher>` (guardrail 6).
impl crate::App {
    /// Loads a V70 save into the current session: a local match restarts from
    /// the saved turn (C++ `GameManager_LoadGame`), otherwise the state is simply
    /// replaced.
    ///
    /// C++ `GameManager_LoadGame` remembers the loaded slot as the quick save target
    /// for every category except campaigns (`game_manager.cpp:3359-3361`).
    pub fn load_game_slot(&mut self, slot: i32) -> Result<PathBuf, String> {
        let category = self.save_category();
        let path = SaveLoadMenu::file_path(&self.save_root(category), category, slot);
        self.load_v70_path(&path)?;
        if category != MissionCategory::Campaign {
            self.last_save_slot = slot;
        }
        Ok(path)
    }

    /// Loads a V70 file by path.
    pub fn load_v70_path(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)
            .map_err(|error| format!("не удалось прочитать {}: {error}", path.display()))?;
        let setup = self
            .local()
            .map(|local| local.setup.clone())
            .unwrap_or_default();
        self.start_local_game_from_save(&setup, &bytes)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.hud.push_log(format!("Loaded {name}"));
        Ok(())
    }
}

/// Fills [`SaveMeta`] with the settings of a new local match.
///
/// `IniPreferences` defaults — from `SETUP` (as in `SAVE1.CAM`: effects=1,
/// quick_scroll=40, fast_movement=1, enemy_halt=1).
pub fn save_meta_for_local_game(setup: &crate::local::LocalSetup) -> SaveMeta {
    save_meta_for_local_game_with(
        setup,
        &max_core::save::IniPreferences {
            effects: 1,
            click_scroll: 0,
            quick_scroll: 40,
            fast_movement: 1,
            follow_unit: 0,
            auto_select: 0,
            enemy_halt: 1,
        },
    )
}

/// The same, but with the current player settings (`Preferences::to_ini`): they are
/// what goes into `SaveMeta::ini_preferences` of a new match, like `SaveLoad_Save`
/// (`saveload.cpp:547`).
pub fn save_meta_for_local_game_with(
    setup: &crate::local::LocalSetup,
    preferences: &max_core::save::IniPreferences,
) -> SaveMeta {
    let category = if setup.is_hot_seat() {
        MissionCategory::HotSeat
    } else {
        MissionCategory::Custom
    };
    let game_type = match category {
        MissionCategory::HotSeat => max_core::enums::FileType::HotSeat,
        _ => max_core::enums::FileType::Custom,
    };
    let opponent = max_core::enums::Opponent::try_from(setup.opponent)
        .unwrap_or(max_core::enums::Opponent::Average);
    let play_mode = setup.effective_play_mode();
    let mut meta = SaveMeta {
        save_game_type: game_type,
        world: crate::local::planet_for_world(setup.world),
        rng_seed: setup.seed,
        opponent,
        turn_timer_time: setup.timer.min(u32::from(u16::MAX)) as u16,
        endturn_time: setup.endturn.min(u32::from(u16::MAX)) as u16,
        ini_options: max_core::save::IniOptions {
            world: i32::try_from(setup.world.clamp(0, 23)).unwrap_or(0),
            turn_timer: setup.timer.min(i32::MAX as u32) as i32,
            endturn: setup.endturn.min(i32::MAX as u32) as i32,
            start_gold: setup.start_gold.min(i32::MAX as u32) as i32,
            play_mode,
            victory_type: setup.victory_type,
            victory_limit: setup.victory_limit,
            opponent,
            raw_resource: i32::from(setup.raw),
            fuel_resource: i32::from(setup.fuel),
            gold_resource: i32::from(setup.gold),
            alien_derelicts: i32::from(setup.derelicts),
        },
        ini_preferences: *preferences,
        ..SaveMeta::default()
    };

    SaveMeta::set_name(&mut meta.save_name, &setup.player_name);
    for team in 0..4 {
        if setup.team_types[team] == TeamKind::None {
            continue;
        }
        SaveMeta::set_name(&mut meta.team_names[team], &setup.display_name(max_core::TeamId(team as u8)));
    }
    // Our AI always keeps 112×112 maps (`AiPlayer::new`), so they get into the save —
    // unlike the V70 saves of the DOS original.
    meta.ai_has_info_map = [true; 4];
    meta.ai_has_mine_map = [true; 4];
    meta
}

#[cfg(test)]
#[path = "saveload_tests.rs"]
mod tests;
