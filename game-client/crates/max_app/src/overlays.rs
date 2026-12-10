//! 3×3 button overlays in the left panel — 1:1 per the C++ oracle.
//!
//! Each button of the row enables its own map rendering layer (`game_manager.cpp`):
//!
//! | Button | C++ flag | Where it is drawn |
//! |---|---|---|
//! | SURVEY | `GameManager_DisplayButtonSurvey` | `GameManager_RenderSurveyIndicator` → `DrawMap_RenderSurveyDisplay` (`survey.cpp`) — already ported in [`crate::render`] |
//! | STATUS | `GameManager_DisplayButtonStatus` | `DrawMap_RenderUnitDisplays` → `DrawMap_RenderStatusDisplay` (`drawmap.cpp:444`): `IL_DSBLD`/`IL_SPEED`/`IL_SHOTS` icons |
//! | COLORS | `GameManager_DisplayButtonColors` | `DrawMap_RenderUnitDisplays` (`drawmap.cpp:581`): team color frame around **non**-stationary units |
//! | HITS | `GameManager_DisplayButtonHits` | `DrawMap_RenderUnitDisplays` (`drawmap.cpp:605-669`): a `hits` bar under the unit |
//! | AMMO | `GameManager_DisplayButtonAmmo` | the same place: a second `ammo` bar only for own team |
//! | RANGE | `GameManager_DisplayButtonRange` | `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:947`): a circle of radius `ATTRIB_RANGE` |
//! | SCAN | `GameManager_DisplayButtonScan` | the same place (`:956`): a circle of radius `ATTRIB_SCAN` |
//! | GRID | `GameManager_DisplayButtonGrid` | `DrawMap_RenderMapTiles(..., display_button_grid)` → `DrawMap_RenderSimpleGridOverlay` / `DrawMap_RenderComplexGridOverlay` (`drawmap.cpp:922/956`) |
//! | NAME | `GameManager_DisplayButtonNames` | `DrawMap_RenderNamesDisplay` (`drawmap.cpp:747`): the unit name above it |
//!
//! `DrawMap_RenderNamesDisplay` also has two branches that are **not** part of the
//! NAME button: the finished-research text and the blinking green
//! «New … available» label of a factory/builder that waits for a player action
//! ([`unit_ready_label`], palette slot `0x1F` with the blinking green cycle).
//!
//! All flags are regular `CTInfo::display_button_*` toggles
//! (`GameManager_MenuClick*Button`, `game_manager.cpp:3800-3990`): a press
//! changes the flag and toggles the `*_ON` picture (`SetRestState`), and
//! `UpdateDrawBounds` redraws the map. In the port the flags live in
//! [`crate::panels::PanelState`], a button click already toggles them
//! ([`crate::ui`]) — here there is only drawing.

use max_core::enums::{unit_flags, Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::unit::UnitInfo;
use max_core::universe::StateRef;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw_outlined, GnwFont, GnwFontId};
use max_render::viewport::{Viewport, MAP_TILE_PIXELS};

use crate::panels::UiPalette;
use crate::App;
use max_core::universe::Dispatcher;

// The `overlays` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::overlays::*` paths are unchanged.
mod bars;
mod frames;
mod grid;
mod labels;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::bars::draw_hit_ammo_bars;
pub(crate) use self::bars::draw_status_icons;
#[cfg(test)]
pub(crate) use self::bars::fill_bar;
pub(crate) use self::frames::draw_circle;
pub(crate) use self::frames::draw_circle_in;
pub(crate) use self::frames::draw_color_frame;
pub use self::frames::draw_group_member_frame;
pub use self::frames::draw_multi_select_frame;
pub use self::frames::team_color_index;
pub use self::frames::team_frame_color;
pub(crate) use self::frames::unit_screen_rect;
pub(crate) use self::grid::blit_simple;
pub use self::grid::draw_grid;
pub use self::grid::draw_range_scan;
pub use self::labels::draw_unit_overlays;
pub use self::labels::ready_label_color;
pub use self::labels::unit_ready_label;

/// Window palette indices (`color.h:36-43`).
pub const COLOR_BLACK: u8 = 0x00;
/// `COLOR_RED`.
pub const COLOR_RED: u8 = 0x01;
/// `COLOR_GREEN`.
pub const COLOR_GREEN: u8 = 0x02;
/// `COLOR_BLUE`.
pub const COLOR_BLUE: u8 = 0x03;
/// `COLOR_YELLOW`.
pub const COLOR_YELLOW: u8 = 0x04;
/// `COLOR_CHROME_YELLOW`.
pub const COLOR_CHROME_YELLOW: u8 = 0x05;
/// «derelict» color (`drawmap.cpp:595`).
pub const COLOR_DERELICT: u8 = 0xA9;
/// Gray team color (`drawmap.cpp:592`).
pub const COLOR_GRAY: u8 = 0xFF;

/// Grid colors by surface type — `World::Init`
/// (`world.cpp:536-539`): RGB **divided by 4**, then `Color_MapColor`.
pub const GRID_RGB_LAND: [u8; 3] = [49 / 4, 97 / 4, 8 / 4];
/// Water grid (`world.cpp:537`).
pub const GRID_RGB_WATER: [u8; 3] = [58 / 4, 81 / 4, 173 / 4];
/// Coast grid (`world.cpp:538`).
pub const GRID_RGB_COAST: [u8; 3] = [82 / 4, 158 / 4, 20 / 4];
/// Air grid (`world.cpp:539`).
pub const GRID_RGB_AIR: [u8; 3] = [206 / 4, 32 / 4, 0];

/// `World::GetGridOverlayColor(surface_type)` (`world.cpp:1040`).
pub fn grid_color(palette: &UiPalette, surface: Surface) -> Rgba {
    let rgb = if surface.contains(Surface::AIR) {
        GRID_RGB_AIR
    } else if surface.contains(Surface::COAST) {
        GRID_RGB_COAST
    } else if surface.contains(Surface::WATER) {
        GRID_RGB_WATER
    } else {
        GRID_RGB_LAND
    };

    palette.map_color(rgb)
}

/// `DrawMap_UnitCompletionLabels` / `DrawMap_UnitCompletionLabels`
/// (`_(d7d0)`, `_(2ec0)`, `_(7c23)` — selected by `Unit::GetGender`, all equal in
/// en-US).
const NEW_UNIT_AVAILABLE: &str = "New {} available";

/// `_(e3a4)` — the finished research topic of a powered-on `RESEARCH`.
const RESEARCH_COMPLETED: &str = "{} research completed";

/// Palette slot of the completion labels — `GNW_TEXT_OUTLINE | 0x1F`
/// (`drawmap.cpp:756`/`:769`).
pub const COMPLETION_LABEL_COLOR: u8 = 0x1F;

#[cfg(test)]
#[path = "overlays_tests.rs"]
mod tests;
