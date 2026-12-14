//! The CPU layers of the GPU sprite pass for one HD match frame
//! (`docs/graphics/gpu-sprite-pass-design.md` §7, D7).
//!
//! `render_frame_hd` still builds the full CPU frame (the fallback and the
//! golden reference). With `--gpu-sprites` the application additionally builds
//! the three map layers the GPU composes:
//!
//! * `under` — terrain tiles + cell grid;
//! * `sprites` — the Z-ordered [`SpriteDrawList`] of the unit emitter;
//! * `over` — toggle/resource/build/ghost/path overlays, unit selection marks,
//!   and the foreground layers that fall inside the map area (panels, the HD
//!   message box, modal windows), clipped from the same ×S foreground the CPU
//!   frame uses.
//!
//! The base `frame` uploaded by the presenter stays the CPU frame: the GPU map
//! is blitted over the map rect, so only the map-area pixels are replaced.

use super::*;

use max_render::gpu_sprites::SpriteDrawList;

/// The map-area layers of one GPU sprite frame plus the map rect in frame
/// pixels `(ulx, uly, width, height)`.
pub struct SpriteLayers {
    /// Terrain + grid, map-area sized.
    pub under: RgbaBuffer,
    /// Overlays/foreground clipped to the map area, transparent elsewhere.
    pub over: RgbaBuffer,
    /// Z-ordered unit sprite draws in map-local pixels.
    pub sprites: SpriteDrawList,
    /// Map area in the full window frame.
    pub map_rect: (i32, i32, u32, u32),
}

impl<D: Dispatcher> App<D> {
    /// Builds the GPU sprite layers of the current HD frame.
    ///
    /// `None` when the frame is not HD or the assets are absent (the caller
    /// then presents the CPU frame). The current windowed chrome mode is the
    /// supported route: it keeps the panels outside the map area; the
    /// full-screen fallback keeps the CPU frame.
    pub fn sprite_layers_hd(&self, hd: &mut HdPresenter) -> Option<SpriteLayers> {
        let assets = self.assets()?;

        if !hd.is_hd() || !self.chrome_active() {
            return None;
        }

        let factor = hd.scale().scale().max(1);
        let (width, height) = self.viewport().screen();
        let area = max_render::layout::MAIN_MAP;
        let scaled_area = scaled_pixel_rect_by(area, factor);
        let map_w = scaled_area.width.max(1) as u32;
        let map_h = scaled_area.height.max(1) as u32;
        let viewport = self.map_viewport().scaled(factor);
        let style = TileStyle::default();
        let mut stats = RenderStats::default();

        let mut under = RgbaBuffer::filled(map_w, map_h, style.unknown);
        self.draw_map_under_hd(&mut under, &viewport, &mut stats, hd);

        let mut over = RgbaBuffer::filled(map_w, map_h, Rgba::TRANSPARENT);
        let mut sprites = SpriteDrawList::new();
        self.draw_units(
            &mut over,
            &viewport,
            &mut stats,
            Some(hd),
            Some(&mut sprites),
        );
        self.draw_toggle_overlays(&mut over, &viewport, &mut stats);
        self.draw_resource_icons(&mut over, &viewport, &mut stats);
        self.draw_build_markers(&mut over, &viewport, &mut stats);
        self.draw_build_site_ghost(&mut over, &viewport, &mut stats);
        self.draw_selected_unit_path(&mut over, &viewport, &mut stats);

        // Foreground that overlaps the map area: panels, the HD message box,
        // then modals — the same bottom-to-top order as `render_frame_hd`.
        let mut overlay = RgbaBuffer::filled(width * factor, height * factor, Rgba::TRANSPARENT);
        let mut layer = RgbaBuffer::filled(width, height, Rgba::TRANSPARENT);

        if let Some(panels) = assets.panels.as_ref() {
            if !self.panel_opening() {
                panels.draw(&mut layer, self);
            }
        }
        self.draw_panel_cover(&mut layer);
        composite_upscaled(&mut overlay, &layer, factor);

        self.draw_status_message_hd(&mut overlay, scaled_area, hd.fonts());

        let mut modals = RgbaBuffer::filled(width, height, Rgba::TRANSPARENT);
        self.draw_modals(&mut modals);
        composite_upscaled(&mut overlay, &modals, factor);

        for y in 0..map_h {
            for x in 0..map_w {
                if let Some(color) =
                    overlay.get(scaled_area.ulx + x as i32, scaled_area.uly + y as i32)
                {
                    if !color.is_transparent() {
                        over.set(x as i32, y as i32, color);
                    }
                }
            }
        }

        Some(SpriteLayers {
            under,
            over,
            sprites,
            map_rect: (scaled_area.ulx, scaled_area.uly, map_w, map_h),
        })
    }
}
