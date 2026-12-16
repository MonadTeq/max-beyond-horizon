//! Frame composition: HD and 1:1 frames, chrome and modal covers.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Draws a frame at the HD presentation scale of `hd`
    /// (`docs/development/remaster-hd.md` §R7).
    ///
    /// Presentation only: the camera, the simulation and every UI coordinate
    /// stay in 640×480. The frame is `640·S × 480·S`:
    ///
    /// * the map is drawn with the `×S` camera ([`Viewport::scaled`]) — terrain
    ///   tiles from [`max_render::hd_terrain`] and unit sprites from
    ///   [`max_render::hd_sprites`] where the remaster has an asset, the
    ///   original data otherwise (per-asset fallback);
    /// * the terrain layer **follows the loaded map**: the `terrain_tile_*` tags
    ///   carry the planet resource name, and a V70 load swaps the map under the
    ///   presenter, so [`HdPresenter::sync_terrain`] re-resolves the atlas before
    ///   the tiles are drawn;
    /// * the window background is the **original palette `FRAMEPIC`** as the
    ///   exact nearest `×S` upscale (`remaster-hd.md` §R5): the HD chrome and the
    ///   HD interface pictures are not applied to the in-game frame, so the baked
    ///   button captions, the palette dither and the bevels of the original
    ///   survive unchanged (see `App::composite_foreground`);
    /// * the layers that are laid out in 640×480 (panels, dialogs) are drawn at
    ///   1:1 and composited as the nearest `×S` upscale;
    /// * the message box is laid out natively at `×S` with the HD `Font5`
    ///   atlas ([`max_render::hd_text`]).
    ///
    /// In [`RenderScale::PixelPerfect`] the presenter cannot be HD and this
    /// method returns the historical frame: `S = 1` stays byte-for-byte
    /// [`App::render_frame_with_stats`].
    ///
    /// Anti-aliasing is **not** part of the render frame
    /// (`docs/development/gpu-aa-design.md`): `S` is the only render
    /// scale, and `aa` is applied by the output layer
    /// ([`max_render::GpuPresenter`]) after this frame is finished. Two frames
    /// of the same scene are therefore byte-identical whatever `aa` is — the
    /// snapshot/CRC and the golden frames cannot see the setting.
    pub fn render_frame_hd(&self, hd: &mut HdPresenter) -> RgbaBuffer {
        self.render_frame_hd_with_stats(hd).0
    }
    /// [`App::render_frame_hd`] plus drawing statistics.
    pub fn render_frame_hd_with_stats(&self, hd: &mut HdPresenter) -> (RgbaBuffer, RenderStats) {
        let scale = hd.scale();

        if !scale.is_hd() {
            return self.render_frame_with_stats();
        }

        // The map is part of the game data, not of the match state
        // (`Assets::world`), and a V70 load swaps it through
        // `install_save_planet`. The HD terrain tags are keyed by that planet, so
        // the layer has to follow the assets instead of the launch planet;
        // otherwise `S > 1` draws another planet's tiles for the same ids.
        if let Some(assets) = self.assets() {
            hd.sync_terrain(assets);
        }

        tracy_zone!("render_frame_hd");

        // `S` is both the asset scale of the HD layers and the render factor of
        // this frame: `aa` never changes it (it belongs to the output layer).
        let factor = scale.scale();
        let (width, height) = self.viewport().screen();
        let style = TileStyle::default();
        let mut stats = RenderStats::default();
        let mut frame = RgbaBuffer::filled(width * factor, height * factor, style.unknown);

        if self.chrome_active() {
            // The window background: the original palette `FRAMEPIC` as the
            // exact nearest `×S` upscale (§R5). The HD chrome/interface textures
            // are deliberately not applied in the in-game frame: see
            // `App::composite_foreground`. A wide frame composes the re-placed
            // 1:1 chrome first and upscales it by the same nearest rule.
            let wide = *self.wide_layout();

            if wide.is_native() {
                hd.draw_chrome_frame_identity_at(&mut frame, factor);
            } else if let Some(chrome) = self
                .assets()
                .and_then(|assets| assets.chrome.as_ref())
                .filter(|chrome| chrome.is_ready())
            {
                let (frame_width, frame_height) = wide.frame_size();
                let mut base = RgbaBuffer::filled(frame_width, frame_height, style.unknown);
                chrome.draw_wide(&mut base, &wide);
                let upscaled =
                    max_render::upscale_nearest(&base, frame_width * factor, frame_height * factor);
                frame.pixels_mut().copy_from_slice(upscaled.pixels());
            }

            let area = wide.map_rect();
            let scaled_area = scaled_pixel_rect_by(area, factor);
            let mut map = RgbaBuffer::filled(
                scaled_area.width.max(1) as u32,
                scaled_area.height.max(1) as u32,
                style.unknown,
            );
            let viewport = self.map_viewport().scaled(factor);

            self.draw_map_hd(&mut map, &viewport, &mut stats, hd, true);
            blit_at(&mut frame, &map, scaled_area.ulx, scaled_area.uly);

            // Interface layers, bottom to top: panels, the message box over
            // the map, then the modal windows.
            self.composite_foreground(&mut frame, factor, Foreground::Panels);
            self.draw_status_message_hd(&mut frame, scaled_area, hd.fonts());
            self.composite_foreground(&mut frame, factor, Foreground::Modals);
        } else {
            // Full-screen mode: the whole frame is the map.
            let viewport = self.viewport().scaled(factor);

            self.draw_map_hd(&mut frame, &viewport, &mut stats, hd, false);
            self.composite_foreground(&mut frame, factor, Foreground::Modals);
            let whole =
                scaled_pixel_rect_by(PixelRect::new(0, 0, width as i32, height as i32), factor);
            self.draw_status_message_hd(&mut frame, whole, hd.fonts());
        }

        (frame, stats)
    }
    /// The map of the HD frame, drawn with the `×S` camera.
    ///
    /// The draw order is the one of the 1:1 windowed renderer; every overlay
    /// takes its geometry from the camera ([`Viewport::tile_rect`],
    /// [`Viewport::world_to_screen`]), so passing the scaled camera places it at
    /// `×S` without touching the drawing code.
    pub(crate) fn draw_map_hd(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &Viewport,
        stats: &mut RenderStats,
        hd: &mut HdPresenter,
        selected_path: bool,
    ) {
        self.draw_map_under_hd(frame, viewport, stats, hd);
        self.draw_units(frame, viewport, stats, Some(hd), None);
        self.draw_toggle_overlays(frame, viewport, stats);
        self.draw_resource_icons(frame, viewport, stats);
        self.draw_build_markers(frame, viewport, stats);
        self.draw_build_site_ghost(frame, viewport, stats);

        if selected_path {
            self.draw_selected_unit_path(frame, viewport, stats);
        }
    }
    /// The `under` layer of the GPU sprite pass (D7): terrain tiles + cell grid.
    ///
    /// Shared with [`Self::draw_map_hd`], so the CPU HD frame and the GPU map
    /// bottom layer cannot diverge.
    pub(crate) fn draw_map_under_hd(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &Viewport,
        stats: &mut RenderStats,
        hd: &HdPresenter,
    ) {
        let style = TileStyle::default();
        let has_hd_terrain = hd
            .terrain()
            .is_some_and(|terrain| terrain.hd_tile_count() > 0);

        let terrain_palette = self.terrain_palette();

        if has_hd_terrain {
            if let Some(terrain) = hd.terrain() {
                stats.map_tiles = match terrain_palette.as_ref() {
                    Some(palette) => terrain.render_into_with_palette(frame, viewport, palette),
                    None => terrain.render_into(frame, viewport),
                };
            }
        } else if let Some(assets) = self.assets().filter(|assets| !assets.terrain.is_empty()) {
            stats.map_tiles = match terrain_palette.as_ref() {
                Some(palette) => assets
                    .terrain
                    .render_into_with_palette(frame, viewport, palette),
                None => assets.terrain.render_into(frame, viewport),
            };
        } else {
            stats.map_tiles = render_map_into(frame, self.state_ref().map(), viewport, &style);
        }

        self.draw_grid_overlay(frame, viewport, stats);
    }
    /// Draws the cover halves of the left panel while the `MenuLandingSequence`
    /// animation runs (`App::panel_cover_offset`).
    ///
    /// `None` — the animation is over (or never started): nothing is drawn, which
    /// is what keeps every static frame byte-identical. The halves come from the
    /// chrome (`PANELTOP`/`PANELBTM`, `max_assets::image::SimpleImage`) and are
    /// blitted with the `FRAMEPIC` window palette, like the C++
    /// `WindowManager_LoadSimpleImage(..., has_transparency = true)`.
    pub(crate) fn draw_panel_cover(&self, frame: &mut RgbaBuffer) -> u32 {
        let Some(offset) = self.panel_cover_offset() else {
            return 0;
        };
        let Some(assets) = self.assets() else {
            return 0;
        };
        let Some(chrome) = assets.chrome.as_ref() else {
            return 0;
        };
        let (Some(top), Some(bottom)) = (chrome.panel_top.as_ref(), chrome.panel_bottom.as_ref())
        else {
            return 0;
        };
        let Some(palette) = UiPalette::from_assets(assets) else {
            return 0;
        };

        crate::panels::draw_panel_cover(frame, &palette, top, bottom, offset)
    }
    /// The modal windows over the map, in the original draw order.
    pub(crate) fn draw_modals(&self, frame: &mut RgbaBuffer) {
        self.draw_build_menu(frame);
        self.draw_save_load(frame);
        self.draw_exit_dialog(frame);
        self.draw_save_confirm(frame);
        self.draw_upgrade_menu(frame);
        self.draw_research_menu(frame);
        self.draw_alloc_menu(frame);
        self.draw_transfer_menu(frame);
        self.draw_unit_menu(frame);
        self.draw_chat_menu(frame);
        // Debug quick-build panel (`QWKBUILD`) over the map.
        self.draw_quick_build(frame);
        self.draw_repair_shop(frame);
        self.draw_reports(frame);
        self.draw_unit_stats(frame);
        self.draw_preferences(frame);
        self.draw_help(frame);
        self.draw_self_destruct(frame);
        self.draw_pause_dialog(frame);
        self.draw_goal_dialog(frame);
        self.draw_desync_menu(frame);
    }
    /// Draws one 1:1 UI layer into an empty buffer and composites it over the
    /// HD frame as the **nearest `×S` upscale**.
    ///
    /// The layer is drawn by the historical code at 640×480; an untouched pixel
    /// stays transparent and keeps the HD frame visible. Drawings that read the
    /// destination back ([`crate::panels::draw_status_message`]) are not part of
    /// these layers — the message box is redrawn natively at `×S` by
    /// [`App::draw_status_message_hd`].
    ///
    /// # Why the interface pictures are not substituted here
    ///
    /// The `MAX.RES` interface pictures of the in-game layers (panels, buttons,
    /// fields, dialogs) are **not** replaced by their HD texture. §R5 of
    /// `remaster-hd.md` has always said the 640×480 interface enters the HD frame
    /// as the nearest `×S` upscale, and the in-game frame has to keep it:
    ///
    /// * the button captions are baked into the button pictures by the original
    ///   (`Button::SetCaption`, `button.cpp:412-449`), so a filtered upscale of
    ///   the picture is a filtered upscale of the label — the xBRZ branch rounds
    ///   the glyph relief and the external-AI branch of the hybrid interface
    ///   pipeline (`hd-art-production.md` §R5 Phase 5) redraws it;
    /// * the rest of the picture is requantized to the picture's own palette, so
    ///   every flat interface texel moves by 1–4 levels and the flat bevels get
    ///   the AI's bright fringes. Measured on the 2026-12-01 in-game frame: the
    ///   panel border went `#736753` → `#968E75` (+35), and only 21 % of the
    ///   frame's device pixels were still the exact `×2` of the 1:1 frame; with
    ///   the per-asset identity rule below the whole interface layer is 100 %
    ///   exact, which is the owner gate of that review.
    ///
    /// The HD interface art is still used where the whole screen *is* an
    /// interface picture: the menu/dialog screens outside a match go through
    /// [`App::render_hd`] and its capture-based substitution. Inside a match the
    /// layer stays pixel-exact and the HD layers that remain are the map content
    /// (terrain, unit sprites) and the natively drawn message box.
    pub(crate) fn composite_foreground(
        &self,
        frame: &mut RgbaBuffer,
        factor: u32,
        layer: Foreground,
    ) {
        let (width, height) = self.viewport().screen();
        let mut foreground = RgbaBuffer::filled(width, height, Rgba::TRANSPARENT);

        match layer {
            Foreground::Panels => {
                if let Some(panels) = self.assets().and_then(|assets| assets.panels.as_ref()) {
                    // The same rule as the 1:1 frame: the live controls appear only
                    // after `OpenPanel` (`App::panel_opening`).
                    if !self.panel_opening() {
                        panels.draw(&mut foreground, self);
                    }
                }

                // The `MenuLandingSequence` cover halves, in the same layer.
                self.draw_panel_cover(&mut foreground);
            }
            Foreground::Modals => self.draw_modals(&mut foreground),
        }

        composite_upscaled(frame, &foreground, factor);
    }
    /// Draws a frame of the current state into the `screen_width Р“вЂ” screen_height` buffer.
    pub fn render_frame(&self) -> RgbaBuffer {
        self.render_frame_with_stats().0
    }
    /// The same as [`App::render_frame`], plus drawing statistics.
    ///
    /// If the window chrome (`FRAMEPIC`) is loaded and the frame size is 640×480, the
    /// 1:1 window is drawn as in the original: background panels from `MAX.RES`, and the map — in the
    /// [`max_render::layout::MAIN_MAP`] area (7×7 cells). Otherwise — the former
    /// full-screen mode.
    pub fn render_frame_with_stats(&self) -> (RgbaBuffer, RenderStats) {
        tracy_zone!("render_frame_1_1");

        let (width, height) = self.viewport().screen();

        if self.chrome_active() {
            if let Some(chrome) = self.assets().and_then(|assets| assets.chrome.as_ref()) {
                if chrome.is_ready() {
                    return self.render_with_chrome(chrome);
                }
            }
        }

        let style = TileStyle::default();
        let mut frame = RgbaBuffer::filled(width, height, style.unknown);
        let mut stats = RenderStats::default();

        // Surface: if the planet data is loaded — real 64×64 tiles from
        // `.WRL` (as in the original), otherwise the procedural `TileStyle` placeholder.
        match self.assets() {
            Some(assets) if !assets.terrain.is_empty() => {
                stats.map_tiles = match self.terrain_palette() {
                    Some(palette) => assets.terrain.render_into_with_palette(
                        &mut frame,
                        self.viewport(),
                        &palette,
                    ),
                    None => assets.terrain.render_into(&mut frame, self.viewport()),
                };
            }
            _ => {
                stats.map_tiles =
                    render_map_into(&mut frame, self.state_ref().map(), self.viewport(), &style);
            }
        }

        self.draw_grid_overlay(&mut frame, self.viewport(), &mut stats);
        self.draw_units(&mut frame, self.viewport(), &mut stats, None, None);
        // 3×3 buttons of the left panel (`game_manager.cpp`): COLORS/STATUS/HITS/
        // AMMO/NAMES — over the sprites, RANGE/SCAN — circles over everything.
        self.draw_toggle_overlays(&mut frame, self.viewport(), &mut stats);
        // Resource icons — over units/buildings (`GameManager_RenderSurveyIndicator`).
        self.draw_resource_icons(&mut frame, self.viewport(), &mut stats);
        // Construction markers — last, like `DrawMap_RedrawDirtyZones`.
        self.draw_build_markers(&mut frame, self.viewport(), &mut stats);
        // Construction site ghost (`ORDER_STATE_SELECT_SITE`) — over the units.
        self.draw_build_site_ghost(&mut frame, self.viewport(), &mut stats);

        // `BuildMenu` in full-screen mode (without `FRAMEPIC`).
        self.draw_build_menu(&mut frame);
        // Save/load window (P3) — modal, like `AbstractMenu` in C++.
        self.draw_save_load(&mut frame);
        // Quick save/load `OKCancelMenu` (S1.3) — over the game.
        self.draw_save_confirm(&mut frame);
        // Match-exit confirmation (`OKCancelMenu` on `Esc`).
        self.draw_exit_dialog(&mut frame);
        // Upgrades screen (P6).
        self.draw_upgrade_menu(&mut frame);
        // Research screen (P7) and the help window over it.
        self.draw_research_menu(&mut frame);
        // Mine extraction allocation dialog (`AllocMenu`, `ALLOCFRM`).
        self.draw_alloc_menu(&mut frame);
        // X-FER window (`TransferMenu`, `XFERPIC`) — over the map.
        self.draw_transfer_menu(&mut frame);
        // Selected unit command menu (`GameManager_PopupButtons`).
        self.draw_unit_menu(&mut frame);
        // In-game chat window (`ChatMenu`, `CHATWNDO`).
        self.draw_chat_menu(&mut frame);
        // Debug quick-build panel (`QWKBUILD`) — the debug/cheat screen.
        self.draw_quick_build(&mut frame);
        // Unit statistics window (`UnitStats_Menu`) — the full-screen `STATS`.
        self.draw_unit_stats(&mut frame);
        // Reports screen (`ReportMenu`) — the full-screen `REP_FRME`.
        self.draw_reports(&mut frame);
        // `Preferences`/`Setup` dialog (`OptionsMenu`, `PREFSPIC`).
        self.draw_preferences(&mut frame);
        self.draw_help(&mut frame);
        // Building self-destruct dialog (UnitsManager_SelfDestructMenu).
        self.draw_self_destruct(&mut frame);
        // Pause dialog (PauseMenu_Menu -> DialogMenu, Alt+P) — over everything.
        self.draw_pause_dialog(&mut frame);
        // Mission-goal modal (`MessageManager_DrawMessage` → `DialogMenu`).
        self.draw_goal_dialog(&mut frame);
        // Desync popup (`DesyncMenu`) — the topmost modal on a CRC-45 mismatch.
        self.draw_desync_menu(&mut frame);

        if self.hud().hint.is_some() {
            let whole = PixelRect::new(0, 0, frame.width() as i32, frame.height() as i32);
            self.draw_status_message(&mut frame, whole);
        }

        (frame, stats)
    }
    /// Frame in the 1:1 window: `FRAMEPIC` + the map in the map area.
    pub(crate) fn render_with_chrome(
        &self,
        chrome: &crate::chrome::Chrome,
    ) -> (RgbaBuffer, RenderStats) {
        let style = TileStyle::default();
        let wide = *self.wide_layout();
        let (frame_width, frame_height) = wide.frame_size();
        let mut frame = RgbaBuffer::filled(frame_width, frame_height, style.unknown);

        if wide.is_native() {
            chrome.draw(&mut frame);
        } else {
            chrome.draw_wide(&mut frame, &wide);
        }

        // The map is drawn into its own buffer the size of the map area: this way it
        // clips itself by the resolved map edges (as in the original), while the camera
        // and zoom remain shared with the application. `map_viewport` — the same camera
        // that mouse input uses (`App::map_viewport`), otherwise the clicks drift.
        let area = wide.map_rect();
        let viewport = self.map_viewport();
        let mut map = RgbaBuffer::filled(area.width as u32, area.height as u32, style.unknown);
        let mut stats = RenderStats::default();

        match self.assets() {
            Some(assets) if !assets.terrain.is_empty() => {
                stats.map_tiles = match self.terrain_palette() {
                    Some(palette) => assets
                        .terrain
                        .render_into_with_palette(&mut map, &viewport, &palette),
                    None => assets.terrain.render_into(&mut map, &viewport),
                };
            }
            _ => {
                stats.map_tiles =
                    render_map_into(&mut map, self.state_ref().map(), &viewport, &style);
            }
        }

        self.draw_grid_overlay(&mut map, &viewport, &mut stats);
        self.draw_units(&mut map, &viewport, &mut stats, None, None);
        // 3×3 buttons of the left panel: overlays over the sprites, like
        // `DrawMap_RenderUnitDisplays`/`GameManager_RenderScanRangeIndicators`.
        self.draw_toggle_overlays(&mut map, &viewport, &mut stats);
        // `GameManager_RenderSurveyIndicator` (`game_manager.cpp:991-995`) —
        // **after** the units, so the resource icons lie over buildings.
        self.draw_resource_icons(&mut map, &viewport, &mut stats);
        // Construction markers — around the selected builder/building
        // (`DrawMap_RenderBuildMarker`); C++ draws them in
        // `DrawMap_RedrawDirtyZones` last, over the resource icons.
        self.draw_build_markers(&mut map, &viewport, &mut stats);
        // Construction site ghost — into the map area, like `GameManager_TempTape`
        // (`ORDER_STATE_SELECT_SITE`), before the cell is confirmed.
        self.draw_build_site_ghost(&mut map, &viewport, &mut stats);
        // Route preview — over the units, like `GameManager_RenderScanRangeIndicators`
        // (`game_manager.cpp:936-951`): `path->Draw()` of the selected unit. In
        // windowed mode `render_hud` is not called (the panels are drawn by
        // `FRAMEPIC`), so without this the arrows were visible only in the
        // full-screen fallback.
        self.draw_selected_unit_path(&mut map, &viewport, &mut stats);
        crate::chrome::blit_map_at(&mut frame, &map, area);

        // Panels over the map: buttons, portrait, statistics, grid, zoom,
        // coordinates — like `GameManager_Draw*` in the original.
        if let Some(panels) = self.assets().and_then(|assets| assets.panels.as_ref()) {
            // While `OpenPanel` runs the live controls are not drawn yet
            // (`GameManager_MenuAnimateDisplayControls` is called after the
            // animation, `game_manager.cpp:1907/1970`): the strip the cover plates
            // uncover shows the static `FRAMEPIC` chrome, exactly like the snapshot
            // C++ restores under them (`image_1->Write(panel_top)`,
            // `menulandingsequence.cpp:118`).
            if !self.panel_opening() {
                panels.draw(&mut frame, self);
            }
        }

        // The `MenuLandingSequence` cover halves over the panel.
        self.draw_panel_cover(&mut frame);

        // Selected builder hint — the `MESSAGE_BOX_INFO` message window
        // at the start of the map area (`MessageManager_DrawMessage`).
        self.draw_status_message(&mut frame, area);

        // `BuildMenu` — a modal screen over the frame (C++ `AbstractMenu`
        // closes the main menu: `GameManager_DisableMainMenu`).
        self.draw_build_menu(&mut frame);
        // Save/load window (P3).
        self.draw_save_load(&mut frame);
        // Quick save/load `OKCancelMenu` (S1.3).
        self.draw_save_confirm(&mut frame);
        // Match-exit confirmation (`OKCancelMenu` on `Esc`).
        self.draw_exit_dialog(&mut frame);
        // Upgrades screen (P6).
        self.draw_upgrade_menu(&mut frame);
        // Research screen (P7) and the help window over it.
        self.draw_research_menu(&mut frame);
        // Mine extraction allocation dialog — the full-screen `ALLOCFRM`.
        self.draw_alloc_menu(&mut frame);
        // X-FER window (`XFERPIC`) — over the map and panels.
        self.draw_transfer_menu(&mut frame);
        // Selected unit command menu — over the map and panels.
        self.draw_unit_menu(&mut frame);
        // In-game chat window (`ChatMenu`, `CHATWNDO`).
        self.draw_chat_menu(&mut frame);
        // Debug quick-build panel (`QWKBUILD`) — the debug/cheat screen.
        self.draw_quick_build(&mut frame);
        // Repair shop slot list (`RepairShopMenu`) — the full-screen `DEPOTFRM`/`HANGRFRM`.
        self.draw_repair_shop(&mut frame);
        // Unit statistics window (`UnitStats_Menu`) — the full-screen `STATS`.
        self.draw_unit_stats(&mut frame);
        // Reports screen (`ReportMenu`) — the full-screen `REP_FRME`.
        self.draw_reports(&mut frame);
        // `Preferences`/`Setup` dialog (`OptionsMenu`, `PREFSPIC`).
        self.draw_preferences(&mut frame);
        self.draw_help(&mut frame);
        // Building self-destruct dialog (UnitsManager_SelfDestructMenu).
        self.draw_self_destruct(&mut frame);
        // Pause dialog (PauseMenu_Menu -> DialogMenu, Alt+P) — over everything.
        self.draw_pause_dialog(&mut frame);
        // Mission-goal modal (`MessageManager_DrawMessage` → `DialogMenu`).
        self.draw_goal_dialog(&mut frame);
        // Desync popup (`DesyncMenu`) — the topmost modal on a CRC-45 mismatch.
        self.draw_desync_menu(&mut frame);

        (frame, stats)
    }
}
