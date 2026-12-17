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
//! In the original the `FILES` button always opens the `Save/Load Menu` with saving
//! allowed (`GameManager_MenuClickFileButton(true)`, `game_manager.cpp:3957-3965`),
//! in a network game too: `SaveLoadMenu_Save` broadcasts packet 16
//! (`Remote_SendNetPacket_16`) and writes the file, while loading is forbidden
//! («Save/Load is not available in a network game», `saveloadmenu.cpp:459-467`).
//! In our protocol there is no packet 16 (`docs/architecture/client/protocol.md`), so
//! a network save writes the local file from the local state (saving is not a
//! simulation mutation, so the peers cannot diverge) and the Load action keeps the
//! oracle's refusal (see [`crate::App::open_save_menu`]).

use std::path::{Path, PathBuf};

use max_assets::image::{BigImage, SimpleImage};
use max_core::enums::Planet;
use max_core::save::SaveFile;
use max_core::save_write::SaveMeta;
use max_core::team::TeamKind;
use max_core::victory::MissionCategory;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{draw_text_gnw, draw_text_gnw_centered, draw_text_gnw_shadowed, GnwFontId};

use crate::assets::Assets;
use crate::local::SessionChannel;
use crate::menu::{
    clean_status, draw_big_image_at, draw_image_button, wrap_gnw_text, MenuButtonPair,
};
use crate::panels::UiPalette;
use crate::ui::{InputEvent, Key};

// The `saveload` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::saveload::*` paths are unchanged.
mod assets;
mod confirm;
mod draw;
mod meta;
mod session;
mod uat;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::SaveLoadAssets;
pub(crate) use self::confirm::confirm_caption;
pub use self::confirm::ConfirmChoice;
pub use self::confirm::SaveConfirm;
pub use self::confirm::SaveConfirmAction;
pub use self::draw::save_type_title;
pub use self::meta::save_meta_for_local_game;
pub use self::meta::save_meta_for_local_game_with;
pub use self::meta::save_seed;
pub(crate) use self::meta::slot_save_name;
pub use self::uat::{UAT_DIR, UAT_SAVES_DIR, UAT_SAVE_EXTENSION};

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
    PixelRect::new(
        402 * (i / 5) + 16,
        76 * (i % 5) + 44,
        SLOT_WIDTH,
        SLOT_HEIGHT,
    )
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
            Key::Backspace if self.editing && self.mode == SaveLoadMode::Save => {
                self.name.pop();
            }
            Key::Enter => {
                return if self.mode == SaveLoadMode::Load {
                    self.load_action()
                } else {
                    self.save_action()
                }
            }
            Key::Char(character)
                if self.editing
                    && self.mode == SaveLoadMode::Save
                    && self.name.len() < 29
                    && (character.is_ascii_graphic() || character == ' ') =>
            {
                self.name.push(character);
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
            | InputEvent::MouseDoubleClick(..)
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
}

// ---------------------------------------------------------------------------
// S1.1 — save-time RNG seed
// ---------------------------------------------------------------------------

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

/// `OK` label of `OKCancelMenu` (`_(755f)`).
pub const CONFIRM_OK_LABEL: &str = "OK";
/// `Cancel` label of `OKCancelMenu` (`_(2879)`).
pub const CONFIRM_CANCEL_LABEL: &str = "Cancel";

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

// The save directory belongs to the `AppConfig`, not to the match: it is needed by
// every application type (the network application writes `preferences.ini` too).
impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// Player-data root (`distro-installers.md` §B): `--user-dir`/`--save-dir`,
    /// otherwise the portable catalog root (the install folder), otherwise the
    /// historical `MAX.RES` directory of a library/test configuration.
    ///
    /// `saves/`, `missions/`, `preferences.ini` and the UAT autosaves are derived
    /// from it; the game data directory (`MAX.RES`, the maps, the media) is never
    /// used for player data when the root is known.
    pub fn user_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .user_dir
            .clone()
            .or_else(|| config.game_root.clone())
            .or_else(|| config.max_res.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// `FilePathGamePref`: an explicit `AppConfig::save_dir`, otherwise
    /// `<user_dir>/saves`.
    ///
    /// In the portable layout (`distro-installers.md` §B) the install folder is the
    /// player-data root, so player saves never leave it. A library/test
    /// configuration without a catalog keeps the historical default
    /// ([`Self::save_data_dir`], next to `MAX.RES`).
    pub fn save_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .save_dir
            .clone()
            .or_else(|| {
                config
                    .user_dir
                    .clone()
                    .or_else(|| config.game_root.clone())
                    .map(|root| root.join(crate::layout::SAVES_DIR_NAME))
            })
            .unwrap_or_else(|| self.save_data_dir())
    }

    /// `FilePathGameData`: an explicit `AppConfig::save_data_dir`, otherwise
    /// `<user_dir>/missions`.
    ///
    /// Without a portable catalog or user root the path is the `MAX.RES` directory
    /// (the S1.4 simplification: the port has no SDL preference directory).
    pub fn save_data_dir(&self) -> PathBuf {
        let config = self.config();

        config
            .save_data_dir
            .clone()
            .or_else(|| {
                config
                    .user_dir
                    .clone()
                    .or_else(|| config.game_root.clone())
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

#[cfg(test)]
#[path = "saveload_tests.rs"]
mod tests;
