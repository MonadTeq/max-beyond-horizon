//! Game window layout, 1:1 with the original (`origins/max-cpp-port/src/window_manager.cpp`).
//!
//! The original draws a 640×480 window: the background is the `FRAMEPIC` image (the
//! panels and buttons are drawn in it too), the match map is the [`MAIN_MAP`] rectangle (7×7 cells of
//! 64 px), on the left a panel with portrait/stats/minimap, on top the Files/Preferences
//! buttons and the timers, on the right End Turn.
//!
//! The coordinates below come from the `windows[]` table of the C++ port (`WINDOW_ITEM`), including
//! `WINDOW_MAIN_MAP` = (180, 18) … (180 + 7·64 − 1, 18 + 7·64 − 1).

use crate::buffer::PixelRect;

/// Width of the original window (`WINDOW_WIDTH`).
pub const WINDOW_WIDTH: i32 = 640;
/// Height of the original window (`WINDOW_HEIGHT`).
pub const WINDOW_HEIGHT: i32 = 480;

/// Map area in the window: 7×7 cells of 64 px (`WINDOW_MAIN_MAP`).
pub const MAIN_MAP: PixelRect = PixelRect::new(180, 18, 7 * 64, 7 * 64);

/// Extraction allocation dialog bar (`CargoBarData::Draw`): x 174, 240×30.
///
/// The same rectangle is used for the raw/fuel/gold sections; the vertical
/// offset of a section comes from [`ALLOC_SECTION_TOP`], the rows inside a
/// section are [`ALLOC_BAR_STEP`] apart. The glow of the fuel strip is allowed
/// only on the three fuel rows ([`ALLOC_FUEL_BARS`], `bloom-design.md` §2.5).
pub const ALLOC_BAR: PixelRect = PixelRect::new(174, 0, 240, 30);
/// Top `y` of the three allocation sections (Raw / Fuel / Gold).
pub const ALLOC_SECTION_TOP: [i32; 3] = [70, 190, 310];
/// Step between the three bars of one allocation section.
pub const ALLOC_BAR_STEP: i32 = 37;
/// The three `BARFUEL` rows of the allocation dialog (section index 1).
pub const ALLOC_FUEL_BARS: [PixelRect; 3] =
    [alloc_fuel_bar(0), alloc_fuel_bar(1), alloc_fuel_bar(2)];

/// One `BARFUEL` row: the bar rectangle of the fuel section, `row` 0..2.
const fn alloc_fuel_bar(row: i32) -> PixelRect {
    PixelRect::new(
        ALLOC_BAR.ulx,
        ALLOC_SECTION_TOP[1] + row * ALLOC_BAR_STEP,
        ALLOC_BAR.width,
        ALLOC_BAR.height,
    )
}

/// Cargo/mobilize dialog bar (`VERTFUEL`/`VERTRAW`/`VERTGOLD`): 20×115.
///
/// The bar material depends on the cargo kind, so only the fuel truck's
/// `VERTFUEL` fill is a glow target (`bloom-design.md` §2.5).
pub const CARGO_BAR: PixelRect = PixelRect::new(421, 301, 20, 115);

/// X-FER transfer dialog size (`Window(ResourceID, WINDOW_MAIN_MAP)`: 308×162).
pub const XFER_WINDOW_SIZE: (i32, i32) = (308, 162);
/// X-FER bar inside its window (`Scrollbar` 44,89 — 267,105): 223×16.
pub const XFER_BAR: PixelRect = PixelRect::new(44, 89, 223, 16);
/// The `SMBRFUEL` bar of the X-FER dialog in frame coordinates.
///
/// The window is centred on [`MAIN_MAP`], so the bar is (293,249,223,16); only
/// the fuel cargo draws `SMBRFUEL` there, which is the third fuel-strip target
/// (`bloom-design.md` §2.5).
pub const XFER_FUEL_BAR: PixelRect = xfer_fuel_bar();

/// The X-FER window rectangle in the frame (`TransferMenu::layout`).
const fn xfer_window_rect() -> PixelRect {
    let ulx = MAIN_MAP.ulx + (MAIN_MAP.width - 1 - XFER_WINDOW_SIZE.0) / 2;
    let uly = MAIN_MAP.uly + (MAIN_MAP.height - 1 - XFER_WINDOW_SIZE.1) / 2;

    PixelRect::new(ulx, uly, XFER_WINDOW_SIZE.0, XFER_WINDOW_SIZE.1)
}

/// The X-FER fuel bar: the window origin plus the local bar rectangle.
const fn xfer_fuel_bar() -> PixelRect {
    let window = xfer_window_rect();

    PixelRect::new(
        window.ulx + XFER_BAR.ulx,
        window.uly + XFER_BAR.uly,
        XFER_BAR.width,
        XFER_BAR.height,
    )
}

/// Minimap in the panel (`WINDOW_MINIMAP`).
pub const MINIMAP: PixelRect = PixelRect::new(15, 356, 112, 112);

/// End Turn button (`WINDOW_ENDTURN_BUTTON`).
pub const END_TURN_BUTTON: PixelRect = PixelRect::new(390, 2, 72, 21);
/// Files button (`WINDOW_FILES_BUTTON`).
pub const FILES_BUTTON: PixelRect = PixelRect::new(17, 4, 67, 18);
/// Preferences button (`WINDOW_PREFS_BUTTON`).
pub const PREFS_BUTTON: PixelRect = PixelRect::new(86, 4, 67, 18);

/// Turn number (`WINDOW_TURN_COUNTER_DISPLAY`), resource `TURNS` 61×21.
pub const TURN_COUNTER: PixelRect = PixelRect::new(468, 2, 61, 21);
/// Turn timer (`WINDOW_TURN_TIMER_DISPLAY`), resource `TIMER` 61×21.
pub const TURN_TIMER: PixelRect = PixelRect::new(534, 2, 61, 21);
/// Turn-timer countdown drawn over the topmost modal window — the
/// `GameManager_DrawTimer` bounds `(524,10)…(586,34)` (`game_manager.cpp:2141-2191`).
///
/// The main HUD timer sits at [`TURN_TIMER`]; the modal overlay uses the wider
/// 62×24 box the oracle re-blits on every countdown tick.
pub const MODAL_TURN_TIMER: PixelRect = PixelRect::new(524, 10, 62, 24);

/// Zoom `+` button (`WINDOW_ZOOM_PLUS_BUTTON`).
pub const ZOOM_PLUS: PixelRect = PixelRect::new(2, 275, 18, 14);
/// Zoom slider button (`WINDOW_ZOOM_SLIDER_BUTTON`) — the click area.
pub const ZOOM_SLIDER_BUTTON: PixelRect = PixelRect::new(20, 275, 130, 14);
/// Zoom slider window (`WINDOW_ZOOM_SLIDER_WINDOW` / `ZOOMPNL1` 130×19).
pub const ZOOM_SLIDER: PixelRect = PixelRect::new(20, 275, 130, 19);
/// Zoom `−` button (`WINDOW_ZOOM_MINUS_BUTTON`).
pub const ZOOM_MINUS: PixelRect = PixelRect::new(150, 275, 20, 14);

/// Unit stats row 1 (`WINDOW_STAT_ROW_1`).
pub const STAT_ROW_1: PixelRect = PixelRect::new(10, 173, 153, 12);
/// Unit stats row 2.
pub const STAT_ROW_2: PixelRect = PixelRect::new(10, 185, 153, 12);
/// Unit stats row 3.
pub const STAT_ROW_3: PixelRect = PixelRect::new(10, 197, 153, 12);
/// Unit stats row 4.
pub const STAT_ROW_4: PixelRect = PixelRect::new(10, 209, 153, 12);

/// Cell coordinates (`WINDOW_COORDINATES_DISPLAY`), `XYPOS` 90×21.
pub const COORDINATES: PixelRect = PixelRect::new(242, 456, 90, 21);
/// Unit description (`WINDOW_UNIT_DESCRIPTION_DISPLAY`), `UNITNAME` 222×21.
pub const UNIT_DESCRIPTION: PixelRect = PixelRect::new(338, 456, 222, 21);

/// Play button (`WINDOW_PLAY_BUTTON`), `PLAY_OF` 19×18.
pub const PLAY_BUTTON: PixelRect = PixelRect::new(146, 123, 19, 18);
/// Pause button (`WINDOW_PAUSE_BUTTON`), `PAUSE_OF` 19×19.
pub const PAUSE_BUTTON: PixelRect = PixelRect::new(146, 143, 19, 19);

/// Center button (`WINDOW_CENTER_BUTTON`), `FIND_OFF` 20×23.
pub const CENTER_BUTTON: PixelRect = PixelRect::new(4, 227, 20, 23);
/// Lock button (`WINDOW_LOCK_BUTTON`), `LOCK_OF` 20×22.
pub const LOCK_BUTTON: PixelRect = PixelRect::new(32, 227, 20, 22);
/// Prev button (`WINDOW_PRE_BUTTON`), `PREV_OF` 38×22.
pub const PREV_BUTTON: PixelRect = PixelRect::new(60, 228, 38, 22);
/// Done button (`WINDOW_DONE_BUTTON`), `UDONE_OF` 26×23.
pub const DONE_BUTTON: PixelRect = PixelRect::new(99, 228, 26, 22);
/// Next button (`WINDOW_NXT_BUTTON`), `NEXT_OF` 38×22.
pub const NEXT_BUTTON: PixelRect = PixelRect::new(125, 228, 38, 22);

/// Help button (`WINDOW_HELP_BUTTON`), `HELP_OF` 25×24.
pub const HELP_BUTTON: PixelRect = PixelRect::new(21, 250, 25, 24);
/// Reports button (`WINDOW_REPORTS_BUTTON`), `REPT_OFF` 48×19.
pub const REPORTS_BUTTON: PixelRect = PixelRect::new(51, 252, 48, 19);
/// Chat button (`WINDOW_CHAT_BUTTON`), `CHAT_OFF` 48×19.
pub const CHAT_BUTTON: PixelRect = PixelRect::new(102, 252, 48, 19);

/// Minimap `2x` button (`WINDOW_2X_MINIMAP`), `MIN2X_OF` 27×26.
pub const MINIMAP_2X: PixelRect = PixelRect::new(136, 387, 27, 26);
/// Minimap `TNT` button (`WINDOW_TNT_MINIMAP`), `MINFL_OF` 27×27.
pub const MINIMAP_TNT: PixelRect = PixelRect::new(136, 413, 27, 27);

/// Statistics window (4 rows) in the left panel (`WINDOW_STAT_WINDOW`).
pub const STAT_WINDOW: PixelRect = PixelRect::new(10, 173, 153, 48);
/// Portrait/unit animation window (`WINDOW_CORNER_FLIC`).
pub const CORNER_FLIC: PixelRect = PixelRect::new(10, 29, 128, 128);

/// SURVEY/STATUS/COLORS buttons (`WINDOW_*_BUTTON`).
pub const SURVEY_BUTTON: PixelRect = PixelRect::new(4, 298, 55, 16);
/// STATUS button.
pub const STATUS_BUTTON: PixelRect = PixelRect::new(4, 314, 55, 16);
/// COLORS button.
pub const COLORS_BUTTON: PixelRect = PixelRect::new(4, 330, 55, 18);

/// HITS/AMMO/RANGE buttons.
pub const HITS_BUTTON: PixelRect = PixelRect::new(59, 298, 55, 16);
/// AMMO button.
pub const AMMO_BUTTON: PixelRect = PixelRect::new(59, 314, 55, 16);
/// RANGE button.
pub const RANGE_BUTTON: PixelRect = PixelRect::new(59, 330, 55, 18);

/// SCAN/GRID/NAME buttons.
pub const SCAN_BUTTON: PixelRect = PixelRect::new(114, 298, 55, 16);
/// GRID button.
pub const GRID_BUTTON: PixelRect = PixelRect::new(114, 314, 55, 16);
/// NAME button.
pub const NAME_BUTTON: PixelRect = PixelRect::new(114, 330, 55, 18);

/// Halves of the left panel (`PANELTOP`/`PANELBTM`): 171 px wide.
pub const SIDE_PANEL_WIDTH: i32 = 171;
/// Height of `PANELTOP`.
pub const SIDE_PANEL_TOP_HEIGHT: i32 = 239;

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
