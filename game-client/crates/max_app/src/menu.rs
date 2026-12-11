//! Menu on the original `MAX.RES` resources (item E of `docs/visual-1to1-status.md`).
//!
//! The C++ port draws the menu not procedurally but with ready-made pictures and the raster
//! GNW font:
//!
//! * **main menu** (`menu.cpp::main_menu`) — `MAINPIC` background 640×480 (it already has
//!   the M.A.X. logo drawn), the `Main Menu` title in `FONT5` at
//!   (236,145) 172×15, the `P_*` "portrait" 300×240 at (16,182) in the
//!   `BGRSCRNL`/`BGRSCRNR` frames (6,173)/(166,173), six `BLANK_UP` 200×29 buttons at
//!   x=385 with a step of 35 from y=175 and `Exit` `SBLNK_UP` 100×30 at (435,420),
//!   the copyright at the bottom;
//! * **setup/planet selection menu** (`gamesetupmenu.cpp`,
//!   `planetselectmenu.cpp`) — `PLANETSE`/`MAINPIC` background, `MNUBTN4U`/
//!   `MNUBTN5U`/`MNUBTN6U` 109×40/48×40 buttons in the bottom row y=438;
//! * **game list** (`networkmenu.cpp`) — `MULTGAME` background, host rows
//!   (359,28) 209×160, 20 px each, `COLOR_GREEN` separators, `MNUBTN3U`/
//!   `MNUBTN4U`/`MNUBTN5U`/`MNUBTN6U` buttons at (243/354/465/514, 438).
//!
//! Button labels — `GNW_TEXT_FONT_1`, the colors `Fonts_GoldColor (165,175,199)` and
//! `Fonts_DarkOrageColor (5,56,199)`; simple images are indexed by the system
//! window palette, i.e. the `MAINPIC` palette (C++ loads it with
//! `palette_from_image=true`).
//!
//! # Differences from C++
//!
//! * The main menu shows all seven buttons of the original; every one of them acts:
//!   `Load Game` opens the load-only `SaveLoadMenu` for the `Custom` category
//!   (`menu.cpp:2603-2619`), the other screens are ported as described in
//!   `ui/menu_ids.rs`.
//! * Mouse hover does **not** switch the button to `*D`: the pressed picture
//!   remains only for the selected radio/toggle buttons (like `Button::SetRestState`
//!   in C++); for regular buttons `*D` — only while actually pressed.
//! * The 8×3 planet grid is kept from the Rust client (the original has 3×2 on the
//!   `PLANETSE` screen), but is fitted into the 3×2 slot area of `PLANETSE` (192,51) 388×249.
//! * `BTNHIDE` is not used in the C++ port (checked with `grep`); here it is
//!   the "hide list" button in the top-right corner of the game list frame.

use max_assets::image::{BigImage, SimpleImage};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::hd_ui::{record_big, record_simple};
use max_render::text::{
    draw_text_gnw, draw_text_gnw_centered, draw_text_gnw_centered_shadowed, draw_text_gnw_shadowed,
    GnwFontId,
};
use max_render::ui::Rect;

use crate::panels::UiPalette;
use crate::ui::{planet_name, CreateField, CreateForm, PLANET_COUNT};
use crate::Assets;

// The `menu` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::menu::*` paths are unchanged.
mod assets;
mod draw;
mod hit;
mod screens;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::MenuAssets;
pub(crate) use self::draw::blit_big_scaled;
pub use self::draw::blit_simple;
pub use self::draw::blit_simple_anchored;
pub use self::draw::clean_status;
pub use self::draw::draw_big_image;
pub use self::draw::draw_big_image_at;
pub(crate) use self::draw::draw_border;
pub use self::draw::draw_image_button;
pub use self::draw::draw_image_button_with_font;
pub(crate) use self::draw::draw_menu_portrait;
pub(crate) use self::draw::draw_menu_portrait_frame;
pub use self::draw::draw_title;
pub use self::draw::truncate_to_width;
pub use self::draw::wrap_gnw_text;
pub use self::hit::create_button_at;
pub use self::hit::create_field_at;
pub use self::hit::join_button_at;
pub use self::hit::join_row_at;
pub use self::hit::join_row_rect;
pub use self::hit::join_scroll;
pub use self::hit::main_menu_at;
pub use self::hit::main_menu_rect;
pub use self::hit::multiplayer_button_at;
pub(crate) use self::hit::planet_for_world;
pub use self::screens::copyright_line;
pub use self::screens::draw_create_form;
pub use self::screens::draw_join_list;
pub use self::screens::draw_main_menu;
pub use self::screens::draw_multiplayer_menu;
pub use self::screens::planet_cell;
pub use self::screens::planet_grid_rect;
pub use self::screens::planet_picture_crop;

/// Menu logical size (the original window).
pub const MENU_WIDTH: i32 = 640;
/// Menu logical size (the original window).
pub const MENU_HEIGHT: i32 = 480;

/// Regular text index in the `MAINPIC` palette (`0xA2`).
pub const TEXT: u8 = 0xA2;
/// Green text/line index (`COLOR_GREEN`).
pub const GREEN: u8 = 0x02;
/// Copyright — black (`COLOR_BLACK`).
pub const BLACK: u8 = 0x00;

/// The "released/pressed" pair.
#[derive(Debug, Clone)]
pub struct MenuButtonPair {
    up: SimpleImage,
    down: SimpleImage,
}

impl MenuButtonPair {
    /// A pair of ready-made pictures (for screens that load their own resources —
    /// e.g. `BuildMenu` with `BLDBLD_U`/`BLD2X_U`/`BLD4X_U`).
    pub fn new(up: SimpleImage, down: SimpleImage) -> Self {
        Self { up, down }
    }

    pub fn image(&self, down: bool) -> &SimpleImage {
        if down {
            &self.down
        } else {
            &self.up
        }
    }

    /// Picture size (width, height).
    pub fn size(&self) -> (i32, i32) {
        (self.up.width as i32, self.up.height as i32)
    }

    /// Pixel of the released/pressed picture (for tests).
    pub fn pixel(&self, down: bool, x: u32, y: u32) -> Option<u8> {
        self.image(down).pixel(x, y)
    }
}

/// Main menu button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainMenuAction {
    /// Create a game (`New Game`).
    Create,
    /// Load a saved game (`Load Game` — `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM,
    /// false)`, `menu.cpp:2603-2619`).
    Load,
    /// Game list (`Multiplayer Game`).
    Join,
    /// Exit (`Exit`).
    Quit,
    /// Credits screen (`Credits` → `menu_credits_menu_loop`).
    Credits,
    /// Introduction (`Introduction` → `Movie_PlayIntro`, MVE `maxint.mve`).
    Introduction,
    /// Setup screen (`menu_setup_window` → `OptionsMenu(SETUPPIC)`).
    Setup,
}

/// One main menu button in C++ coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MainMenuButton {
    /// Rectangle in the 640×480 window.
    pub rect: PixelRect,
    /// Label from `language.json` (en-US).
    pub label: &'static str,
    /// Action.
    pub action: MainMenuAction,
    /// Big (`BLANK_UP` 200×29) or small (`SBLNK_UP` 100×30).
    pub big: bool,
}

/// Main menu buttons (`menu.cpp::main_menu`, `MENU_BUTTON_DEF`).
pub const MAIN_MENU_BUTTONS: [MainMenuButton; 7] = [
    MainMenuButton {
        rect: PixelRect::new(385, 175, 200, 29),
        label: "New Game",
        action: MainMenuAction::Create,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(385, 210, 200, 29),
        label: "Load Game",
        action: MainMenuAction::Load,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(385, 245, 200, 29),
        label: "Multiplayer Game",
        action: MainMenuAction::Join,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(385, 280, 200, 29),
        label: "Setup",
        action: MainMenuAction::Setup,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(385, 315, 200, 29),
        label: "Introduction",
        action: MainMenuAction::Introduction,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(385, 350, 200, 29),
        label: "Credits",
        action: MainMenuAction::Credits,
        big: true,
    },
    MainMenuButton {
        rect: PixelRect::new(435, 420, 100, 30),
        label: "Exit",
        action: MainMenuAction::Quit,
        big: false,
    },
];

/// Main menu title (`draw_menu_title(window, _(35f9))`).
pub const MAIN_TITLE: PixelRect = PixelRect::new(236, 145, 172, 15);
/// Main menu "portrait" (`P_*` 300×240).
pub const MAIN_PORTRAIT: PixelRect = PixelRect::new(16, 182, 300, 240);
/// Left portrait frame `BGRSCRNL`.
pub const MAIN_PORTRAIT_LEFT: (i32, i32) = (6, 173);
/// Right portrait frame `BGRSCRNR`.
pub const MAIN_PORTRAIT_RIGHT: (i32, i32) = (166, 173);
/// Copyright: (10,469) 620×10 (`draw_copyright_label`).
pub const COPYRIGHT: PixelRect = PixelRect::new(10, 469, 620, 10);
/// Rust client status line (the original does not have it).
pub const MAIN_STATUS: PixelRect = PixelRect::new(10, 452, 370, 12);

// ---------------------------------------------------------------------------
// Multiplayer Menu (`menu_multiplayer_menu_loop`, `menu.cpp:2361`)
// ---------------------------------------------------------------------------

/// `Multiplayer Menu` button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplayerAction {
    /// `Host Network Game` (`_(c7a9)`).
    Host,
    /// `Join Network Game` (`_(7064)`).
    Join,
    /// `Hot Seat Game` (`_(f731)`) — M-HS.
    HotSeat,
    /// `Hot Seat Scenarios` (`_(bf00)`).
    HotSeatScenarios,
    /// `Load Hot Seat Game` (`_(847e)`).
    LoadHotSeat,
    /// `Cancel` (`_(e13e)`).
    Cancel,
}

/// `Multiplayer Menu` button in C++ coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MultiplayerButton {
    /// Rectangle (200×29 `BLANK_UP`, or 100×30 `SBLNK_UP` for `Cancel`).
    pub rect: PixelRect,
    /// Label (`language.json`, en-US).
    pub label: &'static str,
    /// Action.
    pub action: MultiplayerAction,
    /// Big button (`BLANK_*`) or small (`SBLNK_*`).
    pub big: bool,
}

/// `Multiplayer Menu` title (`draw_menu_title(window, _(f2b3))`).
pub const MULTIPLAYER_TITLE: PixelRect = PixelRect::new(236, 145, 172, 15);

/// Six `network_game_menu_buttons` buttons (`menu.cpp:2372`).
pub const MULTIPLAYER_BUTTONS: [MultiplayerButton; 6] = [
    MultiplayerButton {
        rect: PixelRect::new(385, 175, 200, 29),
        label: "Host Network Game",
        action: MultiplayerAction::Host,
        big: true,
    },
    MultiplayerButton {
        rect: PixelRect::new(385, 210, 200, 29),
        label: "Join Network Game",
        action: MultiplayerAction::Join,
        big: true,
    },
    MultiplayerButton {
        rect: PixelRect::new(385, 280, 200, 29),
        label: "Hot Seat Game",
        action: MultiplayerAction::HotSeat,
        big: true,
    },
    MultiplayerButton {
        rect: PixelRect::new(385, 315, 200, 29),
        label: "Hot Seat Scenarios",
        action: MultiplayerAction::HotSeatScenarios,
        big: true,
    },
    MultiplayerButton {
        rect: PixelRect::new(385, 350, 200, 29),
        label: "Load Hot Seat Game",
        action: MultiplayerAction::LoadHotSeat,
        big: true,
    },
    MultiplayerButton {
        rect: PixelRect::new(435, 420, 100, 30),
        label: "Cancel",
        action: MultiplayerAction::Cancel,
        big: false,
    },
];

/// Bottom row button of the setup/planets menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuButtonAction {
    /// Random planet.
    Random,
    /// Back/cancel.
    Cancel,
    /// Help (screen not ported).
    Help,
    /// Done/create.
    Done,
}

/// Bottom row button in screen coordinates.
#[derive(Debug, Clone, Copy)]
pub struct ActionButton {
    /// Rectangle.
    pub rect: PixelRect,
    /// Label.
    pub label: &'static str,
    /// Action.
    pub action: MenuButtonAction,
    /// `MNUBTNnU` resource number (1..=6).
    pub resource: usize,
}

/// `PlanetSelectMenu` buttons (`planetselectmenu.hpp`, y=438).
pub const PLANET_BUTTONS: [ActionButton; 4] = [
    ActionButton {
        rect: PixelRect::new(243, 438, 109, 40),
        label: "Random",
        action: MenuButtonAction::Random,
        resource: 4,
    },
    ActionButton {
        rect: PixelRect::new(354, 438, 109, 40),
        label: "Cancel",
        action: MenuButtonAction::Cancel,
        resource: 4,
    },
    ActionButton {
        rect: PixelRect::new(465, 438, 48, 40),
        label: "?",
        action: MenuButtonAction::Help,
        resource: 5,
    },
    ActionButton {
        rect: PixelRect::new(514, 438, 109, 40),
        label: "Done",
        action: MenuButtonAction::Done,
        resource: 6,
    },
];

/// Planet screen title (`_(f7c8)` = "Planet Select Menu").
pub const PLANET_TITLE: PixelRect = PixelRect::new(230, 6, 180, 20);
/// Selected planet name (16,61) 149×19.
pub const PLANET_NAME: PixelRect = PixelRect::new(16, 61, 149, 19);
/// `PLANETSE` 3×2 slot area the 8×3 grid is fitted into.
pub const PLANET_GRID: PixelRect = PixelRect::new(192, 51, 388, 249);
/// Description/form fields (41,350) 559×59.
pub const PLANET_DESCRIPTION: PixelRect = PixelRect::new(41, 350, 559, 59);
/// Form status line.
pub const PLANET_STATUS: PixelRect = PixelRect::new(41, 412, 559, 12);

/// Rectangles of the six form fields (3×2 inside the `PLANETSE` description).
pub const CREATE_FIELD_RECTS: [(CreateField, PixelRect); 6] = [
    (CreateField::Name, PixelRect::new(48, 352, 180, 24)),
    (CreateField::Timer, PixelRect::new(237, 352, 180, 24)),
    (CreateField::EndTurn, PixelRect::new(426, 352, 174, 24)),
    (CreateField::Opponent, PixelRect::new(48, 378, 180, 24)),
    (CreateField::Password, PixelRect::new(237, 378, 180, 24)),
    (CreateField::World, PixelRect::new(426, 378, 174, 24)),
];

/// Game list button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinButton {
    /// Refresh the list (`Options` in C++).
    Refresh,
    /// Back (`Cancel`).
    Back,
    /// Help (not ported).
    Help,
    /// Enter (`Ready`).
    Join,
    /// Hide the list (`BTNHIDE`).
    Hide,
}

/// `NetworkMenu` buttons (243/354/465/514, 438).
pub const JOIN_BUTTONS: [ActionButton; 4] = [
    ActionButton {
        rect: PixelRect::new(243, 438, 109, 40),
        label: "Options",
        action: MenuButtonAction::Random,
        resource: 3,
    },
    ActionButton {
        rect: PixelRect::new(354, 438, 109, 40),
        label: "Cancel",
        action: MenuButtonAction::Cancel,
        resource: 4,
    },
    ActionButton {
        rect: PixelRect::new(465, 438, 48, 40),
        label: "?",
        action: MenuButtonAction::Help,
        resource: 5,
    },
    ActionButton {
        rect: PixelRect::new(514, 438, 109, 40),
        label: "Ready",
        action: MenuButtonAction::Done,
        resource: 6,
    },
];

/// Game list frame/area (`MENU_ITEM_JOIN_TEXT_WINDOW`, (359,28) 209×160).
pub const JOIN_LIST: PixelRect = PixelRect::new(359, 28, 209, 160);
/// List row height (20 px).
pub const JOIN_ROW_HEIGHT: i32 = 20;
/// Panel under the list (4 px wider — the "frame").
pub const JOIN_PANEL: PixelRect = PixelRect::new(355, 24, 217, 168);
/// `BTNHIDE` button in the top-right corner of the list.
pub const JOIN_HIDE: PixelRect = PixelRect::new(528, 4, 38, 21);
/// Game list title.
pub const JOIN_TITLE: PixelRect = PixelRect::new(359, 4, 190, 16);
/// List status line.
pub const JOIN_STATUS: PixelRect = PixelRect::new(150, 400, 462, 15);

/// How many list rows are visible at once.
pub const JOIN_VISIBLE_ROWS: usize = 8;

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
