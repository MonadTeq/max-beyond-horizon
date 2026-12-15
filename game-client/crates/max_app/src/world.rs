//! The world camera viewport and map hit testing.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;
use max_render::window_resolution::TargetResolution;

impl<D: Dispatcher> App<D> {
    /// Game assets (`None` before [`App::init_assets`]).
    pub fn assets(&self) -> Option<&Assets> {
        self.assets.as_ref()
    }
    /// Camera/frame scale.
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }
    /// The logical-frame layout of the presentation (the 640×480 identity by
    /// default; the wide W1 layout when `--widescreen`/`display.widescreen` is
    /// on). Presentation only — never part of the snapshot/CRC.
    pub fn wide_layout(&self) -> &WideLayout {
        &self.wide
    }
    /// The map window rectangle of the resolved layout
    /// (`(180, 18) … (640 − 13, 480 − 15)` natively, `(180, 18) … (W − 13, H − 15)`
    /// widescreen).
    pub fn map_rect(&self) -> max_render::buffer::PixelRect {
        self.wide.map_rect()
    }
    /// Applies a wide logical-frame layout (widescreen W1).
    ///
    /// Presentation only: the camera centre and zoom are kept, the frame
    /// (`viewport.screen`) becomes `(W, H)` and the map view size becomes the
    /// resolved map window. The simulation, the snapshot/CRC and the golden
    /// 1:1 frame (the native layout) are untouched.
    pub fn set_wide_layout(&mut self, layout: WideLayout) {
        self.wide = layout;
        let (width, height) = layout.frame_size();
        self.viewport.set_screen(width, height);

        if self.chrome_active() {
            let area = layout.map_rect();
            self.viewport
                .set_view_size(area.width as u32, area.height as u32);
        } else {
            self.viewport.set_view_size(width, height);
        }
    }
    /// Re-resolves the wide logical frame for `setting` at `target` and installs
    /// it on the application.
    ///
    /// The `Setup` dialog calls this when its `Resolution` row changes the
    /// target: the wide frame must follow the new target, not keep the launch
    /// target's frame (a launch at a 4:3 target with widescreen on must widen
    /// again when the player selects a 16:9 target). Presentation only — the
    /// camera centre/zoom, the simulation and the snapshot/CRC are untouched.
    pub fn apply_widescreen_layout(
        &mut self,
        setting: WidescreenSetting,
        target: Option<TargetResolution>,
    ) {
        let layout = setting.layout_for(target);

        if *self.wide_layout() != layout {
            self.set_wide_layout(layout);
        }
    }
    /// Whether the 1:1 window chrome is active (`FRAMEPIC` and the frame at the
    /// resolved logical frame size — 640×480 natively, `(W, 480)` widescreen).
    pub fn chrome_active(&self) -> bool {
        self.viewport.screen() == self.wide.frame_size()
            && self
                .assets
                .as_ref()
                .and_then(|assets| assets.chrome.as_ref())
                .is_some_and(|chrome| chrome.is_ready())
    }
    /// Camera of the window map area (448×448 natively, the wide map window in
    /// widescreen), the same center and zoom.
    ///
    /// With active chrome the map is drawn into its own buffer, so the mouse is
    /// also converted by this camera and not by the camera of the whole window.
    pub fn map_viewport(&self) -> Viewport {
        if self.chrome_active() {
            crate::panels::map_viewport_for(&self.viewport, self.wide.map_rect())
        } else {
            self.viewport
        }
    }
    /// Window point → local map coordinates of the resolved map window
    /// (`None` — over the panels, the chrome or a letterbox bar).
    pub fn screen_to_map(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let area = self.wide.map_rect();

        if !area.contains(x, y) {
            return None;
        }

        Some((x - area.ulx, y - area.uly))
    }
    /// Rectangle of a panel button in the resolved layout.
    pub fn panel_button_rect(
        &self,
        button: crate::panels::PanelButton,
    ) -> max_render::buffer::PixelRect {
        if button == crate::panels::PanelButton::EndTurn {
            self.wide.end_turn_button()
        } else {
            button.rect()
        }
    }
    /// Panel button under a window point of the resolved layout (the right
    /// cluster moves with the wide frame; the left panel stays).
    pub fn panel_button_at(&self, x: i32, y: i32) -> Option<crate::panels::PanelButton> {
        if self.wide.end_turn_button().contains(x, y) {
            return Some(crate::panels::PanelButton::EndTurn);
        }

        crate::panels::PanelButton::ALL
            .into_iter()
            .filter(|button| *button != crate::panels::PanelButton::EndTurn)
            .find(|button| button.rect().contains(x, y))
    }
    /// Editable camera.
    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }
    /// The pointer in map-view pixels, when it is over the map window and its
    /// cell is inside the map; `None` — beyond the frame, over the panels, or no
    /// pointer has been reported yet.
    ///
    /// With the 1:1 chrome the map window is [`max_render::layout::MAIN_MAP`], so
    /// the window point is converted by [`crate::panels::screen_to_map`]; without
    /// chrome the whole frame is the map view. The cell check matches the hover
    /// code that fills `Panels::cursor_grid`, so "the cell under the pointer"
    /// means the same cell here and in the coordinates line.
    pub(crate) fn cursor_map_point(&self) -> Option<(i32, i32)> {
        let (x, y) = self.scroll.pointer()?;

        let (map_x, map_y) = if self.chrome_active() {
            self.screen_to_map(x, y)?
        } else {
            let (width, height) = self.viewport.view_size();

            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                return None;
            }

            (x, y)
        };

        let (grid_x, grid_y) = self.map_viewport().screen_to_grid(map_x, map_y);
        let inside = grid_x >= 0 && grid_y >= 0 && grid_x < MAP_WIDTH && grid_y < MAP_HEIGHT;

        inside.then_some((map_x, map_y))
    }
    /// One zoom step; zooming **in** with the pointer over the map steers the
    /// camera to the centre of the cell under the pointer by 1:1.
    ///
    /// The step goes through [`Viewport::zoom_in_to_cell`], which covers the share
    /// of the remaining zoom path `k = (z' - z) / (64 - z)` of the distance to the
    /// cell centre; a step that reaches 1:1 has `k = 1` and stands exactly on that
    /// centre. The cell is latched for the whole series ([`App::zoom_anchor`]): the
    /// first step takes the cell under the pointer, the following ones keep it
    /// while the pointer and the camera have not moved. Re-reading the pointer cell
    /// every step would chase a moving target — the camera pan slides the world
    /// under the fixed pointer pixel, and the "cell under the pointer" drifts one
    /// cell ahead per few notches. With the latch the series ends on the centre of
    /// the cell the player pointed at (owner decision 2026-12-01).
    ///
    /// Zooming **out**, a pointer outside the map window and a pointer over a panel
    /// keep the standard [`Viewport::set_zoom`] behaviour: only the scale changes,
    /// and the zoom-in series ends.
    ///
    /// Presentation only: the camera is not part of the match state, so the
    /// snapshot and the CRC do not change (`state-model.md`).
    ///
    /// Returns the actual zoom.
    pub fn zoom_to(&mut self, target_zoom: u32) -> u32 {
        let target_zoom = target_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let before = self.viewport.zoom();

        if target_zoom <= before {
            self.zoom_anchor = None;

            return self.viewport.set_zoom(target_zoom);
        }

        let Some(screen) = self.cursor_map_point() else {
            self.zoom_anchor = None;

            return self.viewport.set_zoom(target_zoom);
        };

        // Continue the series only from exactly the state its previous step left:
        // the same zoom, the same camera centre and the same pointer pixel. Any
        // other step latches the cell under the pointer again.
        let cell = match self.zoom_anchor {
            Some(anchor)
                if anchor.zoom == before
                    && anchor.center == self.viewport.center()
                    && anchor.screen == screen =>
            {
                anchor.cell
            }
            _ => self.map_viewport().screen_to_grid(screen.0, screen.1),
        };

        let zoom = self.viewport.zoom_in_to_cell(target_zoom, cell);

        self.zoom_anchor = Some(ZoomAnchor {
            zoom,
            center: self.viewport.center(),
            screen,
            cell,
        });

        zoom
    }
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;
