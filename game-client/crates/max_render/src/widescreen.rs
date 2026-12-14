//! Widescreen tactical map layout — model W1, aspect-fit
//! (`docs/graphics/widescreen-and-filter-design.md` §F1).
//!
//! The original window is a fixed 640×480 logical frame with the map in
//! [`crate::layout::MAIN_MAP`] `(180, 18) … (627, 465)` (7×7 cells of 64 px).
//! Widescreen replaces the fixed frame with a **wide logical frame** `(W, H)`:
//! the map window is the Klei leftover `(180, 18) … (W − 13, H − 15)` — width
//! `W − 192`, height `H − 32` (`window_manager.cpp:209-230` at `scale = 1`) —
//! while every chrome element is **anchored**, not stretched:
//!
//! * the left panel stays at the top-left (178 px wide);
//! * the right cluster (End Turn, turn counter, turn timer, the right scroll
//!   strip) and the top instruments strip move with the right frame edge;
//! * the bottom strip (coordinates + unit description) is centered under the
//!   wide map;
//! * the minimap and the panel controls stay in the left panel.
//!
//! W1 keeps `H = 480` and widens only: `W = ceil(480 · Ww / Hw)` for a window
//! target `Ww × Hw` (the design table: 16:10 → 768, 16:9 → 854, 21:9 → 1120).
//! The chrome height is exactly the original 480 rows, so nothing is stretched
//! and the 4:3 case is the identity. Model W2 (full-area, `H` grows with the
//! window) is documented in the design as a follow-up; [`WideLayout::for_frame`]
//! already computes the Klei map rect for any `(W, H) ≥ (640, 480)`, but the
//! application wires only W1.
//!
//! The graphics are never stretched: a wide frame copies the original chrome
//! pieces at 1:1 (`FRAMEPIC` panels, top strip, right strip) into their new
//! anchors; the gaps are filled by tiling the plain original background
//! (`Chrome::draw_wide` in `max_app`).

use crate::buffer::PixelRect;
use crate::layout::{
    COORDINATES, END_TURN_BUTTON, MAIN_MAP, MODAL_TURN_TIMER, TURN_COUNTER, TURN_TIMER,
    UNIT_DESCRIPTION, WINDOW_HEIGHT, WINDOW_WIDTH,
};

/// Left edge of the map window (`WINDOW_MAIN_MAP` ulx).
pub const MAP_LEFT: i32 = 180;
/// Top edge of the map window (`WINDOW_MAIN_MAP` uly).
pub const MAP_TOP: i32 = 18;
/// Gap between the map right edge and the right frame edge (`639 − 627`).
pub const MAP_RIGHT_MARGIN: i32 = 13;
/// Gap between the map bottom edge and the bottom frame edge (`479 − 465`).
pub const MAP_BOTTOM_MARGIN: i32 = 15;
/// Width of the original left panel (the left 178 columns, `FRAMEPIC`).
pub const LEFT_PANEL_WIDTH: i32 = 178;
/// Width of the original map window (7×64).
pub const NATIVE_MAP_WIDTH: i32 = MAIN_MAP.width;
/// Height of the original map window (7×64).
pub const NATIVE_MAP_HEIGHT: i32 = MAIN_MAP.height;
/// Width of the right cluster in the original frame (`640 − 384`).
pub const RIGHT_STRIP_SOURCE_WIDTH: i32 = 256;
/// Height of the right cluster / top instruments strip in the original frame.
pub const RIGHT_STRIP_SOURCE_HEIGHT: i32 = 24;
/// Width of the original right scroll strip (`FRAMEPIC` x 628..639).
pub const RIGHT_EDGE_WIDTH: i32 = 12;
/// Width of the plain top background tile (`FRAMEPIC` x 178..384).
pub const TOP_BACKGROUND_TILE_WIDTH: i32 = 206;
/// Width of the plain bottom background tile (`FRAMEPIC` x 178..242).
pub const BOTTOM_BACKGROUND_TILE_WIDTH: i32 = 64;
/// Height of the bottom band (coordinates/description strip): `480 − 456`.
pub const BOTTOM_BAND_HEIGHT: i32 = 24;
/// Top of the bottom band (`FRAMEPIC` y 456..479).
pub const BOTTOM_BAND_TOP: i32 = 456;

/// The resolved widescreen layout: the logical frame and the anchor positions
/// of the chrome elements of that frame.
///
/// [`Self::native`] is the historical 640×480 identity: every accessor returns
/// the constant of [`crate::layout`], so the pixel-perfect golden path draws
/// exactly the same frame. [`Self::for_aspect`] is the W1 rule (aspect-fit,
/// `H = 480`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WideLayout {
    frame_width: u32,
    frame_height: u32,
    map: PixelRect,
}

impl Default for WideLayout {
    fn default() -> Self {
        Self::native()
    }
}

impl WideLayout {
    /// The historical 640×480 layout (the identity of every accessor).
    pub const fn native() -> Self {
        Self {
            frame_width: WINDOW_WIDTH as u32,
            frame_height: WINDOW_HEIGHT as u32,
            map: MAIN_MAP,
        }
    }

    /// W1 (aspect-fit): the wide frame for a window target `window_width ×
    /// window_height`.
    ///
    /// `H = 480` stays fixed, `W = ceil(480 · Ww / Hw)` (never below 640), so
    /// the table of the design is `4:3 → 640`, `16:10 → 768`,
    /// `16:9 → 854`, `21:9 → 1120`. A degenerate target (zero width or height)
    /// falls back to the native 4:3 frame.
    pub const fn for_aspect(window_width: u32, window_height: u32) -> Self {
        if window_width == 0 || window_height == 0 {
            return Self::native();
        }

        let width = (window_width as u64 * WINDOW_HEIGHT as u64).div_ceil(window_height as u64);
        let width = if width < WINDOW_WIDTH as u64 {
            WINDOW_WIDTH as u32
        } else {
            width as u32
        };

        Self::for_frame(width, WINDOW_HEIGHT as u32)
    }

    /// The layout of an explicit wide logical frame `(W, H)` (`W ≥ 640`,
    /// `H ≥ 480`): the map is the Klei leftover `(180, 18) … (W − 13, H − 15)`.
    ///
    /// The application wires the W1 `H = 480` frames today; the formula already
    /// matches the W2 map rect so a follow-up can enable it.
    pub const fn for_frame(width: u32, height: u32) -> Self {
        let frame_width = if width < WINDOW_WIDTH as u32 {
            WINDOW_WIDTH as u32
        } else {
            width
        };
        let frame_height = if height < WINDOW_HEIGHT as u32 {
            WINDOW_HEIGHT as u32
        } else {
            height
        };
        let map_width = frame_width as i32 - MAP_LEFT - (MAP_RIGHT_MARGIN - 1);
        let map_height = frame_height as i32 - MAP_TOP - (MAP_BOTTOM_MARGIN - 1);

        Self {
            frame_width,
            frame_height,
            map: PixelRect::new(MAP_LEFT, MAP_TOP, map_width, map_height),
        }
    }

    /// The logical frame size `(W, H)`.
    pub const fn frame_size(self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    /// The map window `(180, 18) … (W − 13, H − 15)`.
    pub const fn map_rect(self) -> PixelRect {
        self.map
    }

    /// Whether this is the 640×480 identity layout.
    pub const fn is_native(self) -> bool {
        self.frame_width == WINDOW_WIDTH as u32
            && self.frame_height == WINDOW_HEIGHT as u32
            && self.map.ulx == MAIN_MAP.ulx
            && self.map.uly == MAIN_MAP.uly
            && self.map.width == MAIN_MAP.width
            && self.map.height == MAIN_MAP.height
    }

    /// Full tiles visible in the map window: `⌊map_width / 64⌋ ×
    /// ⌊map_height / 64⌋` (the §F1.2 table: 16:9 → 10×7, 21:9 → 14×7). A
    /// partial edge tile is still visible but is not counted here.
    pub const fn full_tiles(self) -> (i32, i32) {
        (
            self.map.width / crate::viewport::MAP_TILE_PIXELS,
            self.map.height / crate::viewport::MAP_TILE_PIXELS,
        )
    }

    /// Horizontal shift of the right-anchored chrome (`W − 640`).
    pub const fn right_shift(self) -> i32 {
        self.frame_width as i32 - WINDOW_WIDTH
    }

    /// Horizontal shift of the bottom strip: the block stays centered under the
    /// wide map (`(map_width − 448) / 2`); zero at 4:3, so the native layout is
    /// the identity.
    pub const fn bottom_shift(self) -> i32 {
        (self.map.width - NATIVE_MAP_WIDTH) / 2
    }

    /// A right-anchored rectangle: the original rect moved by [`Self::right_shift`].
    pub const fn anchored_right(self, rect: PixelRect) -> PixelRect {
        PixelRect::new(
            rect.ulx + self.right_shift(),
            rect.uly,
            rect.width,
            rect.height,
        )
    }

    /// A bottom-strip rectangle: the original rect moved by [`Self::bottom_shift`].
    pub const fn anchored_bottom(self, rect: PixelRect) -> PixelRect {
        PixelRect::new(
            rect.ulx + self.bottom_shift(),
            rect.uly,
            rect.width,
            rect.height,
        )
    }

    /// End Turn button (right-anchored; extends onto the map).
    pub const fn end_turn_button(self) -> PixelRect {
        self.anchored_right(END_TURN_BUTTON)
    }

    /// Turn counter display (right-anchored).
    pub const fn turn_counter(self) -> PixelRect {
        self.anchored_right(TURN_COUNTER)
    }

    /// Turn timer display (right-anchored).
    pub const fn turn_timer(self) -> PixelRect {
        self.anchored_right(TURN_TIMER)
    }

    /// Turn-timer countdown over a modal window (right-anchored).
    pub const fn modal_turn_timer(self) -> PixelRect {
        self.anchored_right(MODAL_TURN_TIMER)
    }

    /// Coordinates display (bottom strip, centered under the map).
    pub const fn coordinates(self) -> PixelRect {
        self.anchored_bottom(COORDINATES)
    }

    /// Unit description (bottom strip, centered under the map).
    pub const fn unit_description(self) -> PixelRect {
        self.anchored_bottom(UNIT_DESCRIPTION)
    }

    /// Left panel (`FRAMEPIC` x 0..178, full height) — unchanged top-left.
    pub const fn left_panel(self) -> PixelRect {
        PixelRect::new(0, 0, LEFT_PANEL_WIDTH, WINDOW_HEIGHT)
    }

    /// Source rectangle of the right cluster in `FRAMEPIC`: `(384, 0) 256×24`
    /// (End Turn, turn counter, timer and the top instruments).
    pub const fn top_strip_source(self) -> PixelRect {
        PixelRect::new(
            WINDOW_WIDTH - RIGHT_STRIP_SOURCE_WIDTH,
            0,
            RIGHT_STRIP_SOURCE_WIDTH,
            RIGHT_STRIP_SOURCE_HEIGHT,
        )
    }

    /// Destination of the top instruments strip: anchored to the right edge.
    pub const fn top_strip_dest(self) -> PixelRect {
        PixelRect::new(
            self.frame_width as i32 - RIGHT_STRIP_SOURCE_WIDTH,
            0,
            RIGHT_STRIP_SOURCE_WIDTH,
            RIGHT_STRIP_SOURCE_HEIGHT,
        )
    }

    /// Source rectangle of the right scroll strip in `FRAMEPIC`: `(628, 0) 12×480`.
    pub const fn right_strip_source(self) -> PixelRect {
        PixelRect::new(
            WINDOW_WIDTH - RIGHT_EDGE_WIDTH,
            0,
            RIGHT_EDGE_WIDTH,
            WINDOW_HEIGHT,
        )
    }

    /// Destination of the right scroll strip: the right frame edge.
    pub const fn right_strip_dest(self) -> PixelRect {
        PixelRect::new(
            self.frame_width as i32 - RIGHT_EDGE_WIDTH,
            0,
            RIGHT_EDGE_WIDTH,
            self.frame_height as i32,
        )
    }

    /// Source tile of the plain top background (`FRAMEPIC` x 178..384, y 0..24).
    pub const fn top_background_source(self) -> PixelRect {
        PixelRect::new(
            LEFT_PANEL_WIDTH,
            0,
            TOP_BACKGROUND_TILE_WIDTH,
            RIGHT_STRIP_SOURCE_HEIGHT,
        )
    }

    /// Region of the top band that the tiles must fill: between the left panel
    /// and the right-anchored top strip, `x = 178 … W − 256`, rows `0…23`.
    pub const fn top_background_region(self) -> PixelRect {
        let width = self.frame_width as i32 - RIGHT_STRIP_SOURCE_WIDTH - LEFT_PANEL_WIDTH;

        PixelRect::new(
            LEFT_PANEL_WIDTH,
            0,
            if width < 0 { 0 } else { width },
            RIGHT_STRIP_SOURCE_HEIGHT,
        )
    }

    /// Source tile of the plain bottom background (`FRAMEPIC` x 178..242, y
    /// 456..480).
    pub const fn bottom_background_source(self) -> PixelRect {
        PixelRect::new(
            LEFT_PANEL_WIDTH,
            BOTTOM_BAND_TOP,
            BOTTOM_BACKGROUND_TILE_WIDTH,
            BOTTOM_BAND_HEIGHT,
        )
    }

    /// Region of the bottom band that the tiles must fill: `x = 178 … W`,
    /// rows `456…479`.
    pub const fn bottom_background_region(self) -> PixelRect {
        let width = self.frame_width as i32 - LEFT_PANEL_WIDTH;

        PixelRect::new(
            LEFT_PANEL_WIDTH,
            BOTTOM_BAND_TOP,
            if width < 0 { 0 } else { width },
            BOTTOM_BAND_HEIGHT,
        )
    }
}

/// The historical 640×480 layout as a constant, for call sites that need the
/// identity without constructing the type.
pub const NATIVE: WideLayout = WideLayout::native();

#[cfg(test)]
#[path = "widescreen_tests.rs"]
mod tests;
