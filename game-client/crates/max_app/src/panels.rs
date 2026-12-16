//! Filling the 1:1 game window panels (item A of `docs/visual-1to1-status.md`).
//!
//! Over `FRAMEPIC` the original (`game_manager.cpp`) draws the pictures of the
//! buttons/panels from `MAX.RES` and text with the GNW fonts. Here this is collected in
//! [`Panels`]:
//!
//! * top: `FILES_OF/ON` (17,4) 67×18, `PREF_OFF/ON` (86,4) 67×18,
//!   `ENDTRN_U` (390,2) 72×21, `TURNS` (468,2) 61×21, `TIMER` (534,2) 61×21;
//! * the `CORNER_FLIC` portrait (10,29) 128×128 — the unit FLC animation
//!   (`max_assets::flic`, 15 FPS, see [`crate::portrait`]); without FLC/selection —
//!   a black background (or a static sprite ×2 as a fallback);
//! * statistics `STAT_WINDOW` (10,173) 153×48 — four lines in
//!   `GNW_TEXT_FONT_2`, the composition depends on the unit ([`rows_for`], a port of
//!   `GameManager_UpdateInfoDisplay`): mobile — `Hits/Ammo/Speed/Shots`,
//!   buildings — `Hits/Cargo` and the `Usage`/`Power`/`Total` lines of the complex
//!   economy (no `Speed` for a mine);
//! * the toggle grid `SURV_OFF/ON`…`NAMES_UP/DN` (9 buttons 55×16/18);
//! * zoom `ZOOMPNL1` + `ZOOMPTR` at (20,275) 130×19;
//! * bottom: `XYPOS` (242,456) 90×21 and `UNITNAME` (338,456) 222×21;
//! * minimap `WINDOW_MINIMAP` (15,356) 112×112 from the `minimap` layer of `.WRL`.
//!
//! Coordinates — from `window_manager.cpp::windows[]` (see [`max_render::layout`]),
//! labels — from `language.json` (`Files`, `Preferences`, `End Turn`, `Survey`,
//! …), colors — palette indices exactly as in `game_manager.cpp`/`button.cpp`
//! (`FontColor(0xA2, 0xA7, 0xE6)` for labels, `(0xA0, 0xA2, 0xE6)` for
//! End Turn).
//!
//! ## Mouse coordinates
//!
//! The map occupies [`layout::MAIN_MAP`] = (180,18) 448×448. [`screen_to_map`]
//! converts a window point into local map coordinates, and [`panel_button_at`]
//! checks the panels (including End Turn, which deliberately extends onto the map).

use max_assets::image::SimpleImage;
use max_core::enums::{PlayMode, UnitOrder, UnitOrderState, UnitType, VictoryType};
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::{UnitInfo, UnitListKind};
use max_core::unit_values::{
    ATTRIB_AMMO, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_ROUNDS, ATTRIB_SPEED, ATTRIB_STORAGE,
};
use max_core::universe::StateRef;
use max_core::victory::{
    cargo_life_consumption_rate, cargo_power_consumption_rate, cargo_raw_consumption_rate,
    cargo_type_of, CargoType, NetProduction,
};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::hd_ui::record_simple;
use max_render::layout;
use max_render::text::{
    button_caption_position, draw_text_gnw, draw_text_gnw_outlined, draw_text_gnw_shadowed,
    GnwFont, GnwFontId,
};
use max_render::ui::Rect;
use max_render::viewport::Viewport;

use crate::assets::Assets;

// The `panels` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::panels::*` paths are unchanged.
mod buttons;
mod caption;
mod minimap;
mod palette;
mod panel;
mod rows;
mod statdraw;
mod status;
mod zoom;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::buttons::coordinates_text;
pub use self::buttons::end_turn_caption_color;
pub(crate) use self::buttons::end_turn_caption_color_index;
pub use self::buttons::end_turn_pressed;
pub use self::buttons::end_turn_shown_pressed;
pub use self::buttons::end_turn_shown_team;
pub use self::buttons::end_turn_turn_passed;
pub use self::buttons::timer_color_index;
pub use self::buttons::timer_text;
pub use self::buttons::ButtonPair;
pub use self::buttons::PanelButton;
pub use self::buttons::PanelState;
pub use self::buttons::StatIcons;
pub use self::buttons::StatusIcons;
pub use self::caption::caption_pixels;
pub use self::caption::draw_chat_goal_caption;
pub use self::caption::draw_panel_caption;
pub use self::caption::draw_panel_caption_colored;
pub use self::caption::draw_panel_caption_colored_shifted;
pub use self::caption::draw_panel_caption_shifted;
pub use self::caption::CaptionPixelCounts;
pub use self::minimap::darkening_table;
pub(crate) use self::minimap::draw_centered;
pub(crate) use self::minimap::draw_minimap;
pub use self::minimap::minimap_center_offset;
pub use self::minimap::minimap_grid_at;
#[cfg(test)]
pub(crate) use self::minimap::minimap_unit_color;
pub use self::minimap::minimap_view;
#[cfg(test)]
pub(crate) use self::minimap::paint_minimap_units;
pub use self::minimap::MinimapView;
pub use self::palette::UiPalette;
pub use self::panel::draw_modal_turn_timer;
pub use self::panel::draw_modal_turn_timer_at;
pub(crate) use self::rows::cargo_stat_icon;
#[cfg(test)]
pub(crate) use self::rows::make_row;
pub use self::rows::report_rows_for;
pub use self::rows::rows_for;
pub use self::rows::rows_for_with_speed;
pub use self::statdraw::draw_panel_cover;
pub use self::statdraw::draw_report_stat_row;
#[cfg(test)]
pub(crate) use self::statdraw::draw_stat_row_icons;
pub use self::statdraw::draw_stat_rows;
pub(crate) use self::statdraw::draw_stats;
pub use self::statdraw::stat_row_rect;
pub use self::status::builder_status_message;
pub use self::status::draw_notification;
pub use self::status::draw_notification_hd;
pub use self::status::draw_status_message;
pub use self::status::draw_status_message_hd;
pub use self::status::enemy_spotted_message;
pub use self::status::unit_status_message;
pub use self::status::MessageBoxStyle;
pub use self::status::NotificationStyle;
pub use self::status::StatIcon;
pub use self::status::StatLabel;
pub use self::status::StatRow;
pub use self::zoom::map_viewport;
pub use self::zoom::map_viewport_for;
pub use self::zoom::panel_button_at;
pub use self::zoom::screen_to_map;
pub use self::zoom::unit_display_name;
pub use self::zoom::unit_name;
pub use self::zoom::zoom_from_slider_x;
pub use self::zoom::zoom_pointer_position;
pub use self::zoom::zoom_slider_offset;

/// Regular panel text color (`0xA2`).
pub const TEXT: u8 = 0xA2;
/// `COLOR_GREEN` (`0x02`) — the unit name in the portrait
/// (`GameManager_MenuUnitSelect`: `win_print(..., COLOR_GREEN)`).
pub const GREEN: u8 = 0x02;
/// `COLOR_RED` (`0x01`) — value ≤ 1/4 of the base (`GameManager_DrawInfoDisplayRow`).
pub const RED: u8 = 0x01;
/// `COLOR_YELLOW` (`0x04`) — value ≤ 1/2 of the base.
pub const YELLOW: u8 = 0x04;
/// Button label outline (`0xA7`).
pub const CAPTION_OUTLINE: u8 = 0xA7;
/// Shadow of button labels and text (`0xE6`).
pub const SHADOW: u8 = 0xE6;
/// Pressed/checked label outline — `FontColor(0xA2, 0xA3, 0x24)` of the down
/// image (`game_manager.cpp:7840-7845`, `Button::SetCaption`, `button.cpp:412-449`).
pub const CAPTION_OUTLINE_DOWN: u8 = 0xA3;
/// Pressed/checked label shadow — the `0x24` of the same `FontColor`.
pub const CAPTION_SHADOW_DOWN: u8 = 0x24;
/// End Turn light text (`0xA0`).
pub const END_TURN_TEXT: u8 = 0xA0;
/// End Turn button pressed (not used in a static frame).
pub const END_TURN_OUTLINE: u8 = 0xA2;
/// Shadow of the pressed End Turn label (`FontColor(color, color, 0x3F)`,
/// `game_manager.cpp:7882`).
pub const TEAM_TEXT_SHADOW: u8 = 0x3F;
/// Palette index of the gray team in the baked caption (`game_manager.cpp:7876`:
/// `if (i == PLAYER_TEAM_GRAY) color = 0xFF;`).
pub const GRAY_TEAM_TEXT: u8 = 0xFF;

/// Loaded panel pictures.
#[derive(Debug, Clone)]
pub struct Panels {
    files: ButtonPair,
    preferences: ButtonPair,
    end_turn: SimpleImage,
    /// Pressed End Turn button for the team `RED/GREEN/BLUE/GRAY` —
    /// `R_ENDT_D`/`G_ENDT_D`/`B_ENDT_D`/`W_ENDT_D`
    /// (`GameManager_MenuClickEndTurnButton`: `CopyDown(R_ENDT_D + team)`).
    end_turn_down: [SimpleImage; 4],
    turns: SimpleImage,
    timer: SimpleImage,
    coordinates: SimpleImage,
    unit_description: SimpleImage,
    zoom_background: SimpleImage,
    zoom_pointer: SimpleImage,
    toggles: [ButtonPair; 9],
    minimap_2x: ButtonPair,
    minimap_tnt: ButtonPair,
    /// Other buttons: the released/pressed pair and its position in the window.
    ///
    /// The pressed picture (`*_ON`) is the GNW `*D` look of `Button` while the
    /// pointer is held; the released state is already baked into `FRAMEPIC` for the
    /// `*_OF` pictures that lie exactly where the chrome draws them.
    aux: Vec<(ButtonPair, PixelRect)>,
    /// The chat/goal slot (`MENU_GUI_ITEM_CHAT_BUTTON`, index 10): the oracle
    /// swaps `CHAT_OFF/ON` for `GOAL_OFF/ON` per session
    /// (`GameManager_MenuInitButtons`, `game_manager.cpp:7794-7800`); both pairs
    /// are kept and [`crate::App::shows_goal_button`] picks one at draw time.
    chat: Option<ButtonPair>,
    /// `GOAL_OFF`/`GOAL_ON` — the same slot for a single-player mission with a
    /// description.
    goal: Option<ButtonPair>,
    /// `STATUS` overlay icons (`IL_DSBLD`/`IL_SPEED`/`IL_SHOTS`).
    pub status_icons: StatusIcons,
    /// Statistics row pips (`SI_*`/`EI_*`, `GameManager_DrawInfoDisplayRowIcons`).
    pub stat_icons: StatIcons,
}

/// Sentinel colours of the rebuilt glyph mask. They never reach the frame: the
/// mask is a scratch buffer and only its own pixels are classified by them.
const MASK_EMPTY: [u8; 3] = [0x0A, 0x0B, 0x0C];
const MASK_BASE: [u8; 3] = [0x01, 0x02, 0x03];
const MASK_OUTLINE: [u8; 3] = [0x04, 0x05, 0x06];
const MASK_SHADOW: [u8; 3] = [0x07, 0x08, 0x09];

/// Zoom slider travel — click `x` minus `window.ulx + 14`, clamped to
/// `window.lrx - window.ulx - 30` (`game_manager.cpp:6657-6667`; the inclusive
/// window rect (20,275)…(149,288) gives `149 - 20 - 30 = 99`).
pub const ZOOM_SLIDER_TRAVEL: i32 = 99;
/// Zoom slider knob offset from the window left edge — `width / 2` with
/// `width = (25 + 3) * scale` (`game_manager.cpp:1734`).
pub const ZOOM_SLIDER_KNOB_OFFSET: i32 = 14;
/// Zoom slider knob span — `window.lrx - window.ulx - width`
/// (`game_manager.cpp:1734-1736`: `149 - 20 - 28 = 101`).
pub const ZOOM_SLIDER_KNOB_SPAN: i32 = 101;
/// Zoom range of the original slider — `64 - 4` (`game_manager.cpp:1669`).
pub const ZOOM_RANGE: i32 = 60;
/// Zoom increment of the `+`/`−` panel buttons — `Gfx_ZoomLevel ± 10`
/// (`game_manager.cpp:6645-6679`).
pub const ZOOM_BUTTON_STEP: u32 = 10;
/// Mouse-wheel zoom sensitivity — `mouse_wheel_sensitivity` (`settings.cpp:109`):
/// one wheel notch changes `Gfx_ZoomLevel` by 3 (`mouse_get_wheel_delta`,
/// `mouse.c:323-325`; `GameManager_ProcessInput`, `game_manager.cpp:6412`).
pub const WHEEL_ZOOM_STEP: i32 = 3;
/// Keyboard zoom step — `Gfx_ZoomLevel ± 1` on `KP+`/`KP-` and `=`
/// (`GameManager_ProcessInput`, `game_manager.cpp:5489-5500`). The panel pair
/// steps by [`ZOOM_BUTTON_STEP`] (10) and a wheel notch by [`WHEEL_ZOOM_STEP`]
/// (3); the keys change the level by exactly one.
pub const KEY_ZOOM_STEP: u32 = 1;

/// The "Finished building …" line — `language.json` `1200`/`276c` (three variants
/// by the building gender; in the original all three coincide in text).
const FINISHED_CONSTRUCTION: &str =
    "Finished building {building}.  To move the {builder} out of the construction site, click on a square with a symbol in it.";
/// `FinishedBuilding` (`1200`/`74d3`/`8c62`) — factory: the unit leaves the factory.
const FINISHED_FACTORY: &str =
    "Finished building {building}.  To move the {building} out of the factory, click on a square with a symbol in it.";

/// `GameManager_OrderStatusMessages` (`game_manager.cpp:7612-7615`) — the corner
/// portrait's status line, indexed by [`UnitOrder`] (`ORDER_COUNT_MAX` = 32).
///
/// The English strings are the `language.json` `en-US` values of the resource
/// ids in the oracle table, in the same order (`1f51`, `e96b`, …, `c331`). The
/// odd pairs are the original's own: `ORDER_UPGRADE` shows "Repairing"
/// (`85f8`) and `ORDER_LAY_MINE` shows "Transferring" (`1925`); both stay 1:1
/// because the player saw exactly those lines in the released game.
const ORDER_STATUS_MESSAGES: [&str; 32] = [
    "Awaiting",           // 0x00 ORDER_AWAIT              1f51
    "Transforming",       // 0x01 ORDER_TRANSFORM          e96b
    "Moving",             // 0x02 ORDER_MOVE               8dac
    "Firing",             // 0x03 ORDER_FIRE               1d99
    "Building",           // 0x04 ORDER_BUILD              87c5
    "Activate Order",     // 0x05 ORDER_ACTIVATE           0010
    "New Allocate Order", // 0x06 ORDER_NEW_ALLOCATE       2200
    "Power On",           // 0x07 ORDER_POWER_ON           feff
    "Power Off",          // 0x08 ORDER_POWER_OFF          2c8d
    "Exploding",          // 0x09 ORDER_EXPLODE            ce0f
    "Unloading",          // 0x0A ORDER_UNLOAD             dfe7
    "Clearing",           // 0x0B ORDER_CLEAR              0664
    "Sentry",             // 0x0C ORDER_SENTRY             5ece
    "Landing",            // 0x0D ORDER_LAND               68b7
    "Taking Off",         // 0x0E ORDER_TAKE_OFF           6553
    "Loading",            // 0x0F ORDER_LOAD               dc38
    "Idle",               // 0x10 ORDER_IDLE               ab01
    "Repairing",          // 0x11 ORDER_REPAIR             e2c5
    "Refueling",          // 0x12 ORDER_17                 1469
    "Reloading",          // 0x13 ORDER_RELOAD             a4b3
    "Transferring",       // 0x14 ORDER_TRANSFER           5e16
    "Awaiting",           // 0x15 ORDER_HALT_BUILDING      6172
    "Awaiting",           // 0x16 ORDER_AWAIT_SCALING      7bcd
    "Awaiting",           // 0x17 ORDER_AWAIT_TAPE_POSITIONING 5f83
    "Awaiting",           // 0x18 ORDER_AWAIT_STEAL_UNIT   8115
    "Awaiting",           // 0x19 ORDER_AWAIT_DISABLE_UNIT e843
    "Disabled",           // 0x1A ORDER_DISABLE           7508
    "Moving",             // 0x1B ORDER_MOVE_TO_UNIT       d80d
    "Repairing",          // 0x1C ORDER_UPGRADE            85f8
    "Transferring",       // 0x1D ORDER_LAY_MINE           1925
    "Attacking",          // 0x1E ORDER_MOVE_TO_ATTACK     bc06
    "Building Halted",    // 0x1F ORDER_HALT_BUILDING_2    c331
];

/// Minimap window size (`WINDOW_MINIMAP`, 112×112).
const MINIMAP_SLOT: i32 = layout::MINIMAP.width;

#[cfg(test)]
#[path = "panels_tests.rs"]
mod tests;
