//! 1:1 game window chrome: `FRAMEPIC` (640×480 background with its own palette) and the halves
//! of the left panel `PANELTOP`/`PANELBTM` (171×239/241, system palette).
//!
//! The original (`ResourceManager_InitInGameAssets`) does
//! `WindowManager_LoadBigImage(FRAMEPIC, window, …, palette_from_image=true)` —
//! that is, the whole in-game UI (panels, buttons, frames) is already drawn in
//! `FRAMEPIC`, and the map is rendered into the [`crate::layout::MAIN_MAP`] rectangle.
//! This is reproduced here: [`Chrome::draw`] fills the background, [`blit_map`]
//! puts the map into the map area.

use max_assets::image::{BigImage, SimpleImage};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::layout;
use max_render::widescreen::WideLayout;

/// Loaded window chrome.
#[derive(Debug, Clone)]
pub struct Chrome {
    /// 640×480 window background (own palette, RLE).
    pub frame: BigImage,
    /// Top half of the left panel (for reporting/checks).
    pub panel_top: Option<SimpleImage>,
    /// Bottom half of the left panel.
    pub panel_bottom: Option<SimpleImage>,
}

impl Chrome {
    /// Assembles the chrome from the `MAX.RES` archive.
    ///
    /// `FRAMEPIC` is mandatory (without it there is no 1:1 window), the panels are optional:
    /// they are needed only for the landing screens; in-game everything is already in `FRAMEPIC`.
    pub fn load(max_res: &max_assets::ResArchive) -> Option<Self> {
        let frame = max_res
            .read("FRAMEPIC")
            .ok()
            .and_then(|bytes| BigImage::decode(bytes).ok())?;

        let read_simple = |name: &str| {
            max_res
                .read(name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
        };

        Some(Self {
            frame,
            panel_top: read_simple("PANELTOP"),
            panel_bottom: read_simple("PANELBTM"),
        })
    }

    /// `true` if the window background is suitable for 1:1 (640×480).
    pub fn is_ready(&self) -> bool {
        self.frame.width as i32 == layout::WINDOW_WIDTH
            && self.frame.height as i32 == layout::WINDOW_HEIGHT
    }

    /// Fills `dst` with the window background (the palette is taken from the picture itself).
    ///
    /// Returns the number of filled pixels.
    pub fn draw(&self, dst: &mut RgbaBuffer) -> u32 {
        if !self.is_ready() {
            return 0;
        }

        let mut painted = 0;

        for y in 0..self.frame.height as u32 {
            for x in 0..self.frame.width as u32 {
                let Some([r, g, b]) = self.frame.rgb(x, y) else {
                    continue;
                };

                if dst.set(x as i32, y as i32, Rgba::rgb(r, g, b)) {
                    painted += 1;
                }
            }
        }

        painted
    }

    /// Background pixel (for tests/diagnostics).
    pub fn frame_rgb(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        self.frame.rgb(x, y)
    }

    /// Fills the **wide** logical frame with the original chrome, re-placed per
    /// element at 1:1 size (`widescreen-and-filter-design.md` §F1.3): no art is
    /// stretched. The left panel and the right scroll strip stay at their
    /// edges, the top instruments strip (End Turn, turn counter, timer) moves
    /// with the right frame edge, and the gaps are filled by tiling the plain
    /// original background (the top band, the bottom band and the 2-px border
    /// between the panel and the map).
    ///
    /// The native 640×480 layout does not go through here: [`Self::draw`] keeps
    /// the byte-for-byte golden frame. Returns the number of filled pixels.
    pub fn draw_wide(&self, dst: &mut RgbaBuffer, layout: &WideLayout) -> u32 {
        if !self.is_ready() || (dst.width(), dst.height()) != layout.frame_size() {
            return 0;
        }

        let mut painted = 0;

        // Vertical border between the left panel and the map (2 px, 1:1).
        let border = PixelRect::new(
            max_render::widescreen::LEFT_PANEL_WIDTH,
            0,
            2,
            layout::WINDOW_HEIGHT,
        );
        painted += self.copy_region(dst, border, border.ulx, border.uly);

        // Plain background tiles of the top and bottom bands.
        painted += self.tile_region(
            dst,
            layout.top_background_source(),
            layout.top_background_region(),
        );
        painted += self.tile_region(
            dst,
            layout.bottom_background_source(),
            layout.bottom_background_region(),
        );

        // Left panel (top-left, unchanged) and the right scroll strip (right
        // edge): both copied 1:1.
        let left = layout.left_panel();
        painted += self.copy_region(dst, left, left.ulx, left.uly);
        let right_dest = layout.right_strip_dest();
        painted += self.copy_region(
            dst,
            layout.right_strip_source(),
            right_dest.ulx,
            right_dest.uly,
        );

        // Top instruments strip: End Turn, turn counter, timer, right-aligned.
        let top_dest = layout.top_strip_dest();
        painted += self.copy_region(dst, layout.top_strip_source(), top_dest.ulx, top_dest.uly);

        painted
    }

    /// Copies one `FRAMEPIC` region to `(dest_x, dest_y)` of `dst`, clipped by
    /// both rectangles.
    fn copy_region(
        &self,
        dst: &mut RgbaBuffer,
        source: PixelRect,
        dest_x: i32,
        dest_y: i32,
    ) -> u32 {
        let mut painted = 0;

        for y in 0..source.height {
            for x in 0..source.width {
                let src_x = source.ulx + x;
                let src_y = source.uly + y;

                if src_x < 0
                    || src_y < 0
                    || src_x >= self.frame.width as i32
                    || src_y >= self.frame.height as i32
                {
                    continue;
                }

                let Some([r, g, b]) = self.frame.rgb(src_x as u32, src_y as u32) else {
                    continue;
                };

                if dst.set(dest_x + x, dest_y + y, Rgba::rgb(r, g, b)) {
                    painted += 1;
                }
            }
        }

        painted
    }

    /// Tiles the `tile` region of `FRAMEPIC` over `region` of `dst` at 1:1.
    fn tile_region(&self, dst: &mut RgbaBuffer, tile: PixelRect, region: PixelRect) -> u32 {
        if tile.width <= 0 || tile.height <= 0 || region.width <= 0 || region.height <= 0 {
            return 0;
        }

        let mut painted = 0;
        let mut y = 0;

        while y < region.height {
            let row_height = tile.height.min(region.height - y);
            let mut x = 0;

            while x < region.width {
                let column_width = tile.width.min(region.width - x);
                let source = PixelRect::new(tile.ulx, tile.uly, column_width, row_height);

                painted += self.copy_region(dst, source, region.ulx + x, region.uly + y);
                x += column_width;
            }

            y += row_height;
        }

        painted
    }
}

/// Copies the map buffer into the [`layout::MAIN_MAP`] area of the window.
///
/// The map is drawn into its own 448×448 buffer (7×7 cells), so
/// it is clipped automatically by the area edges — like `WINDOW_MAIN_MAP` in
/// the original. Returns the number of copied pixels.
pub fn blit_map(dst: &mut RgbaBuffer, map: &RgbaBuffer) -> u32 {
    blit_map_at(dst, map, layout::MAIN_MAP)
}

/// Copies the map buffer into an explicit map window `area` of the frame
/// (the native [`layout::MAIN_MAP`] or the wide `WideLayout` map rect).
pub fn blit_map_at(dst: &mut RgbaBuffer, map: &RgbaBuffer, area: PixelRect) -> u32 {
    let mut painted = 0;

    for y in 0..area.height.min(map.height() as i32) {
        for x in 0..area.width.min(map.width() as i32) {
            let Some(color) = map.get(x, y) else {
                continue;
            };

            if dst.set(area.ulx + x, area.uly + y, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Map area rectangle (for translating mouse coordinates).
pub fn map_area() -> PixelRect {
    layout::MAIN_MAP
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
