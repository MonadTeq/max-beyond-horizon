//! World layer drawing: units, corpses, overlays and build markers.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Units into the buffer through the camera: only those visible and known to the team.
    /// `DrawMap_RenderMapTiles(..., GameManager_DisplayButtonGrid)`
    /// (`game_manager.cpp:1177`): the cell grid over the tiles and **under** the units.
    ///
    /// `complex_grid_overlay` — the `settings` setting (`settings.cpp`), not ported
    /// in the port; the C++ default is taken (`0` — a simple grid
    /// in one color, `DrawMap_RenderSimpleGridOverlay`).
    pub(crate) fn draw_grid_overlay(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        if !self.hud().panels.grid {
            return;
        }

        let Some(palette) = self.assets().and_then(UiPalette::from_assets) else {
            return;
        };

        stats.overlay_pixels += crate::overlays::draw_grid(frame, self, viewport, &palette, false);
    }
    /// 3×3 button overlays (`DrawMap_RenderUnitDisplays`,
    /// `GameManager_RenderScanRangeIndicators`): COLORS/STATUS/HITS/AMMO/NAMES and
    /// the RANGE/SCAN circles.
    pub(crate) fn draw_toggle_overlays(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        let Some(palette) = self.assets().and_then(UiPalette::from_assets) else {
            return;
        };

        stats.overlay_pixels +=
            crate::overlays::draw_unit_overlays(frame, self, viewport, &palette);
        stats.overlay_pixels += crate::overlays::draw_range_scan(frame, self, viewport, &palette);
    }
    /// `COLOR_YELLOW` of the multi-selection overlays — the member frames
    /// (`DrawMap_RenderColorsDisplay`, `drawmap.cpp:674-690`) and the rectangle
    /// (`GameManager_RenderMultiSelectIndicator`, `game_manager.cpp:997-1035`).
    ///
    /// The palette index has no RGB of its own; without assets (headless/demo/tests)
    /// the DOS yellow is used so the selection stays visible.
    pub(crate) fn group_overlay_color(&self) -> max_render::buffer::Rgba {
        match self.assets().and_then(UiPalette::from_assets) {
            Some(palette) => palette.rgba(crate::overlays::COLOR_YELLOW),
            None => max_render::buffer::Rgba::from_rgb([255, 255, 0]),
        }
    }
    pub(crate) fn draw_units(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
        mut hd: Option<&mut HdPresenter>,
        mut sprites: Option<&mut max_render::gpu_sprites::SpriteDrawList>,
    ) {
        let mut positions = Vec::new();
        let mut layers = Vec::new();
        let mut visible = Vec::new();
        // A unit sprite may hang into the frame from the edge even if its cell
        // is already outside the visible range: we take a margin of 2 cells.
        let range = viewport.visible_tiles();
        let margin = 2;

        for id in self.state_ref().unit_ids_in_order() {
            let Some(unit) = self.state_ref().unit(id) else {
                stats.units_skipped += 1;
                continue;
            };
            // Visibility and drawing order — by the visual position: while
            // the sprite walks the route, the simulation cell may already be
            // ahead (`update_visual_units`).
            let (visual_x, visual_y) = self
                .visual_position(id)
                .unwrap_or_else(|| crate::visual_target(unit));
            let tile_x = visual_x.round() as i16;
            let tile_y = visual_y.round() as i16;
            let in_range = range.is_some_and(|range| {
                tile_x >= range.x0 - margin
                    && tile_y >= range.y0 - margin
                    && tile_x <= range.x1 + margin
                    && tile_y <= range.y1 + margin
            });
            if !in_range {
                continue;
            }
            // Visibility (fog of war); the debug `--no-fow` mode draws every unit
            // (`GameManager_AllVisible` observation mode). While the frame follows
            // the visual anchors, a foreign unit must also be inside the scan of an
            // own unit **at its visual cell** — the radar of a moving unit reveals
            // the enemy when the sprite arrives (`App::presented_visible`).
            if !self.no_fow() && !self.presented_visible(unit) {
                continue;
            }
            // `UnitInfoGroup::IsRelevant` (`unitinfogroup.cpp:59`): idle units
            // are not drawn, **except the QuickBuild preview** (`ORDER_IDLE` is set
            // so the AI ignores it, `quickbuild.cpp:309`); at a small scale
            // (`Gfx_ZoomLevel < 8`) `GROUND_COVER` is not drawn either.
            let quick_build_preview = self
                .quick_build_preview()
                .is_some_and(|preview| preview.unit == id);
            if (!quick_build_preview && unit.orders == max_core::enums::UnitOrder::Idle)
                || (unit.flags & unit_flags::GROUND_COVER != 0 && viewport.zoom() < 8)
            {
                stats.units_skipped += 1;
                continue;
            }
            // Death: a unit with `hits == 0` in `ORDER_STATE_DESTROY` is no longer
            // a sprite — only its death effect is drawn at the death pixel
            // (`hull_sprite_drawn`).
            if !hull_sprite_drawn(unit) {
                stats.units_skipped += 1;
                continue;
            }
            positions.push((tile_x, tile_y));
            layers.push(unit_draw_layer(unit));
            visible.push(id);
        }

        // Selection indicator palette: `0xFF`/`0x00` indices of the game window
        // (`GameManager_MarkerColor`). Without assets — white/black.
        let selector_palette = match self.assets() {
            Some(assets) => window_palette(assets),
            None => fallback_selector_palette(),
        };

        // `UnitInfoGroup::RenderGroups` (`unitinfogroup.cpp:181-237`): the group
        // layers first, then the cell order — so the aircraft groups are drawn
        // after every ground/sea/stationary sprite of the frame.
        //
        // Yellow frames of the multi-selection: every member of the selected
        // unit's group (`GameManager_SelectedUnit->GetUnitList()`,
        // `DrawMap_RenderColorsDisplay(unit)`, `drawmap.cpp:802-806/674-690`).
        let selected_group: Vec<max_core::unit::UnitId> = self
            .hud()
            .selected
            .and_then(|id| self.state_ref().group_members_of(id))
            .unwrap_or_default();
        let group_color = self.group_overlay_color();

        for index in draw_order_layered(&positions, &layers) {
            let Some(unit) = self.state_ref().unit(visible[index]) else {
                continue;
            };
            // Visual position — a fractional cell walking the route
            // (see `App::update_visual_units`). The anchor — the cell center in world
            // pixels (for `BUILDING` buildings — +31, like `UnitInfo::SetPosition`),
            // then the camera converts it to screen coordinates.
            let (grid_x, grid_y) = self
                .visual_position(visible[index])
                .unwrap_or_else(|| crate::visual_target(unit));
            // Rocket/torpedo trail particles (`Paths_DrawMissile`) and the
            // projectiles themselves (`AirPath::Execute` — pixel step): C++ spreads
            // only the draw zones, the port keeps this in pixel `x/y`.
            let (world_x, world_y) = effect_pixel_anchor(unit)
                .or_else(|| missile_pixel_anchor(unit))
                .or_else(|| {
                    // `explosion->OffsetDrawZones(unit->x - explosion->x,
                    // unit->y - explosion->y)` (`units_manager.cpp:3991-3994`): the
                    // blast sits on the dying unit's pixel, i.e. on the sprite the
                    // original draws. The port's sprite is the interpolated frame
                    // position, so the frame keeps the offset of the corpse
                    // (`App::explosion_draw_offset`, frozen when the effect releases
                    // its parent) instead of leaving the blast ahead of the corpse.
                    explosion_pixel_anchor(unit).map(|(x, y)| {
                        let (dx, dy) = self.explosion_draw_offset(visible[index]).unwrap_or((0, 0));
                        (x + dx, y + dy)
                    })
                })
                .or_else(|| air_pixel_anchor(unit, (grid_x, grid_y)))
                .unwrap_or_else(|| unit_anchor_world(unit, (grid_x, grid_y)));
            // Flight bob (`UnitInfo::ShakeAir`, `unitinfo.cpp:4636-4678`): a
            // hovering aircraft sways by up to two pixels along a rotating
            // direction, the shadow by three times as much (see `hover_offset`).
            // Water bob (`UnitInfo::ShakeWater`, `unitinfo.cpp:4592-4634`): a ship
            // on water rocks one pixel along the rotating direction, the shadow by
            // twice as much (see `sea_bob_offset`). A unit is never air and sea at
            // the same time, so the sum is the single active offset.
            // `dt = 0` (QA/headless) — zero, the goldens do not drift.
            let (hover_x, hover_y) = self.hover_offset(visible[index]);
            let (sea_x, sea_y) = self.sea_bob_offset(visible[index]);
            let (bob_x, bob_y) = (hover_x + sea_x, hover_y + sea_y);
            // `UnitInfo::PositionInTape` + `OffsetDrawZones` (`unitinfo.cpp:4478`):
            // the constructor shifts by 8 px per tick toward the 2×2 tape center, 32 px in total
            // (half a cell) — to the center of the construction site. This is a frame
            // shift of the sprite, the builder grid does not change.
            let (tape_offset_x, tape_offset_y) =
                crate::buildsite::tape_center_offset(self.state_ref(), unit);
            // Target shake of a capture/disable (`UnitInfo::ShakeSabotage`,
            // `unitinfo.cpp:4680-4700`): the simulation advances
            // `shake_effect_state`; the renderer turns it into the
            // `±DIRECTION_OFFSETS[state / 2]` sprite shift. Buildings never shake
            // (`:4685`), and state `0` is the resting state.
            let (shake_x, shake_y) = sabotage_shake_offset(
                unit.shake_effect_state,
                unit.flags & unit_flags::BUILDING != 0,
            );
            let anchor = viewport.world_to_screen(
                world_x + tape_offset_x + bob_x + shake_x,
                world_y + tape_offset_y + bob_y + shake_y,
            );

            let image_base = image_base_for(
                unit,
                self.state_ref()
                    .teams()
                    .get(unit.team.0 as usize)
                    .map(|team| team.team_clan),
            );
            // Body angle — of the current visual segment (`visual_angle`):
            // the simulation turns the unit at the route cell, while the sprite walks
            // it at the real speed; otherwise the frame would "run ahead" and the unit
            // would face sideways while moving straight.
            let body_angle = self.visual_angle(visible[index]).unwrap_or(unit.angle);
            // Frame-by-frame animation of the builder and `ANIMATED` buildings — the
            // visual clock of `App` (real `dt`), not part of the snapshot/CRC. Mines and
            // factories are **not** advanced by time (oracle `unitinfo.cpp:2768` holds
            // `image_base + 1`; DOS capture §7.2): their blinking comes from the palette
            // cycles. `dt = 0` (QA/headless) gives the static C++ frame (`+16` for the
            // builder, the base/powered-on building frame) — so the goldens do not drift.
            let animation = self.unit_animation(visible[index]);
            // Complex connectors (`UnitInfo::RenderWithConnectors`): the stored
            // mask from the save ∪ computed by neighbors (see [`drawn_connector_mask`]).
            let connectors = drawn_connector_mask(self.state_ref(), unit);
            // C++ `settings["effects"]` (`settings.cpp:128`): `effects = false`
            // disables frame-by-frame sprite animations (`UnitInfo::Animate`,
            // `units_manager.cpp:2857/3030`) — the frame is static.
            let effects = self.preferences.effects;
            let zoom = self.unit_render_zoom(visible[index], viewport.zoom());
            // Presentation fields (shadow/brightness) — a separate table
            // `GameState::presentation` (phase 5.3/B), not `UnitInfo`.
            let mut presentation = self
                .state_ref()
                .presentation(visible[index])
                .cloned()
                .unwrap_or_default();
            // `UnitInfo::ShakeAir` shifts `shadow_offset -= 2 * offset` on top of the
            // hull's `OffsetDrawZones(offset)`. The anchor above already carries
            // `offset`, so the stored value takes `-2 * offset` and the shadow ends
            // up three times as far from its base as the hull. `ShakeWater` subtracts
            // the offset once (`unitinfo.cpp:4622-4623`), i.e. the ship's shadow moves
            // twice the hull's pixel.
            if hover_x != 0 || hover_y != 0 {
                presentation.shadow_offset =
                    bobbed_shadow_offset(&presentation, (hover_x, hover_y));
            }
            if sea_x != 0 || sea_y != 0 {
                presentation.shadow_offset =
                    water_bobbed_shadow_offset(&presentation, (sea_x, sea_y));
            }
            let drawn = self.assets().and_then(|assets| {
                // GPU sprite pass: the same resolved frames/geometry go into the
                // Z-ordered draw list instead of pixels. No pixel is written; the
                // presenter draws the list below the overlay layer.
                if let Some(list) = sprites.as_deref_mut() {
                    let presenter = hd.as_deref()?;

                    return super::sprite_emit::emit_unit_sprite_draws(
                        assets,
                        unit,
                        &presentation,
                        image_base,
                        body_angle,
                        animation,
                        effects,
                        connectors,
                        anchor,
                        zoom,
                        presenter,
                        self.color_cycles(),
                        list,
                    );
                }

                // Frame palette: a snapshot with palette cycles or the original
                // system palette (`dt = 0` — no changes).
                let palette = self.animated_palette().unwrap_or(&assets.system_palette);

                // HD mode: the R4 sprite bank of the type, with the original
                // sprite renderer as the per-asset fallback of every frame. The HD
                // path rotates the palette ranges itself from the cycle frame — it
                // must not get the animated snapshot (see the function docs).
                if let Some(presenter) = hd.as_deref_mut() {
                    if presenter.has_sprite(unit.unit_type) {
                        return draw_unit_sprites_with_animation_hd(
                            assets,
                            unit,
                            &presentation,
                            image_base,
                            body_angle,
                            animation,
                            effects,
                            connectors,
                            frame,
                            anchor,
                            zoom,
                            presenter,
                            self.color_cycles(),
                        );
                    }
                }

                draw_unit_sprites_with_animation(
                    assets,
                    palette,
                    unit,
                    &presentation,
                    image_base,
                    body_angle,
                    animation,
                    effects,
                    connectors,
                    frame,
                    anchor,
                    zoom,
                )
            });

            match drawn {
                Some(_) => stats.units_drawn += 1,
                None => {
                    draw_marker(frame, anchor, unit.team.0, viewport.zoom());
                    stats.units_marker += 1;
                }
            }

            // `GameManager_DrawUnitSelector` (`game_manager.cpp:744`) from
            // `DrawMap_RenderUnit` (`drawmap.cpp:813-833`): for the selected unit —
            // three nested corner frames with the blinking `GameManager_MarkerColor` color.
            if self.hud().selected == Some(visible[index]) {
                if draw_unit_selector(
                    frame,
                    &selector_palette,
                    anchor,
                    unit.is_quad(),
                    viewport.zoom(),
                    self.marker_color_index(),
                ) > 0
                {
                    stats.selector_units += 1;
                }
            } else if selected_group.contains(&visible[index]) {
                // A group member: the 1-px yellow frame of
                // `DrawMap_RenderColorsDisplay(unit)` (`drawmap.cpp:674-690`).
                if crate::overlays::draw_group_member_frame(
                    frame,
                    viewport,
                    unit,
                    (grid_x, grid_y),
                    group_color,
                ) > 0
                {
                    stats.selector_units += 1;
                }
            }
        }

        // The rectangle selection frame over the sprites —
        // `GameManager_RenderMultiSelectIndicator` (`game_manager.cpp:997-1035`),
        // drawn by the frame loop while `GameManager_RenderState == 2`.
        if let Some(drag) = self.hud().multi_select_frame() {
            if let Some(bounds) = drag.bounds() {
                stats.overlay_pixels += crate::overlays::draw_multi_select_frame(
                    frame,
                    viewport,
                    bounds.0,
                    bounds.1,
                    group_color,
                );
            }
        }

        self.draw_presentation_corpses(frame, viewport, stats);
    }
    /// Presentation corpses ([`App::presentation_corpses`]) — the records of dead
    /// units whose frame route still walks to the pixel where the simulation killed
    /// them.
    ///
    /// The record itself is a fallback of an un-walked position write (save/load,
    /// transport/state synchronization): the simulation may delete a unit half-way
    /// through its blast while the frame still has several cells of the frame route
    /// to walk, and the blast must stay anchored to the death pixel.
    ///
    /// **The hull is not drawn.** From the death frame on the game shows only the
    /// death animation ([`hull_sprite_drawn`]); a dead unit's sprite never lingers
    /// under the blast. Only the own death animation of `INFANTRY`/`COMMANDO`
    /// ([`dead_unit_sprite_drawn`]) is the exception, because there the sprite *is*
    /// the animation.
    ///
    /// Frame only: the state, the snapshot and the CRC are untouched; `dt = 0`
    /// (headless/QA) has no corpses at all, so the golden frames do not change.
    pub(crate) fn draw_presentation_corpses(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        let Some(assets) = self.assets() else {
            return;
        };
        if self.presentation_corpses().is_empty() {
            return;
        }

        let range = viewport.visible_tiles();
        let margin = 2;
        let palette = self.animated_palette().unwrap_or(&assets.system_palette);
        let effects = self.preferences.effects;
        let zoom = viewport.zoom().max(1);

        for (id, corpse) in self.presentation_corpses() {
            let Some(visual) = self.visual_position(*id) else {
                continue;
            };
            let tile_x = visual.0.round() as i16;
            let tile_y = visual.1.round() as i16;
            let in_range = range.is_some_and(|range| {
                tile_x >= range.x0 - margin
                    && tile_y >= range.y0 - margin
                    && tile_x <= range.x1 + margin
                    && tile_y <= range.y1 + margin
            });
            if !in_range {
                continue;
            }
            if !self.no_fow() && !self.presented_visible(&corpse.unit) {
                continue;
            }
            // Death rule (`hull_sprite_drawn`): the hull of a killed unit is not a
            // sprite any more. The record keeps the walk and the blast anchor alive,
            // but it draws only the unit's own death animation
            // (`dead_unit_sprite_drawn`).
            if !dead_unit_sprite_drawn(&corpse.unit) {
                continue;
            }

            // The same pixel anchor the live unit uses: `UnitInfo::x/y` of the
            // sprite (the air-path pixel for an aircraft, the cell center
            // otherwise).
            let (world_x, world_y) = air_pixel_anchor(&corpse.unit, visual)
                .unwrap_or_else(|| unit_anchor_world(&corpse.unit, visual));
            let anchor = viewport.world_to_screen(world_x, world_y);

            let team_clan = self
                .state_ref()
                .teams()
                .get(corpse.unit.team.0 as usize)
                .map(|team| team.team_clan);
            let image_base = image_base_for(&corpse.unit, team_clan);
            let body_angle = self.visual_angle(*id).unwrap_or(corpse.unit.angle);

            if draw_unit_sprites_with_animation(
                assets,
                palette,
                &corpse.unit,
                &UnitPresentation::default(),
                image_base,
                body_angle,
                crate::render::FrameAnimation::default(),
                effects,
                0,
                frame,
                anchor,
                zoom,
            )
            .is_some()
            {
                stats.units_drawn += 1;
            }
        }
    }
    /// Construction site ghost (`GameManager_TempTape`) into the map buffer.
    ///
    /// C++ spawns a real `LRGTAPE`/`SMLTAPE` tape for the time of
    /// `ORDER_STATE_SELECT_SITE` and moves it after the cursor; the port draws **the same
    /// sprite** as a UI ghost: `Build` has already frozen the builder with the
    /// `SELECT_SITE` order, but the temporary tape still does not exist in the world,
    /// so the unit counter/CRC/save do not change.
    pub(crate) fn draw_build_site_ghost(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        let (Some(site), Some(assets)) = (self.build_site(), self.assets()) else {
            return;
        };

        // `GameManager_TempTape` is moved only onto a placeable anchor
        // (`UnitsManager_MoveUnitAndParent`/`game_manager.cpp:5904-5912`): the
        // committed anchor is the last valid cell, so the ghost never appears over an
        // occupied/water/out-of-reach cell even while the cursor is there.
        let anchor = site.anchor;

        if site.draw_ghost(frame, assets, viewport, anchor).is_some() {
            stats.units_drawn += 1;
        }
    }
    /// Route arrows of the selected unit — `GameManager_RenderScanRangeIndicators`
    /// (`game_manager.cpp:936-951`): `unit->path->Draw(unit, window)` for the own,
    /// visible, moving selected unit.
    ///
    /// Green markers are reachable this turn, blue ones in the following turns
    /// ([`draw_path_markers`]). This is the **only** route display of the original:
    /// between the click and the path of the order nothing is drawn, so the former
    /// `hud::draw_path_preview` polyline (a port invention) is gone.
    pub(crate) fn draw_selected_unit_path(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        let Some(assets) = self.assets() else {
            return;
        };

        let state = self.state_ref();
        let team = state.player_team();

        let Some(unit) = self.hud().selected.and_then(|id| state.unit(id)) else {
            return;
        };

        if !draws_unit_path(unit, team) {
            return;
        }

        let markers = state.path_markers(unit);

        if markers.is_empty() {
            return;
        }

        let palette = window_palette(assets);
        stats.route_markers = draw_path_markers(frame, viewport, &markers, &palette);
    }
    /// `Access_IsSurveyorOverlayActive` (`access.cpp:341-351`): the selected
    /// unit — own team, type `SURVEYOR` and order **not** `ORDER_IDLE`.
    ///
    /// In C++ this is cached in `GameManager_IsSurveyorSelected` on unit selection
    /// (`GameManager_MenuUnitSelect`, `game_manager.cpp:7165`); the port computes
    /// the value from the current state — the same thing, but without a "stuck" flag
    /// if the scout managed to become `ORDER_IDLE` while already selected.
    pub fn selected_surveyor_active(&self) -> bool {
        self.hud()
            .selected
            .and_then(|id| self.state_ref().unit(id))
            .is_some_and(|unit| {
                unit.team == self.state_ref().player_team()
                    && unit.unit_type == UnitType::Surveyor
                    && unit.orders != UnitOrder::Idle
            })
    }
    /// `GameManager_RenderSurveyIndicator` (`game_manager.cpp:991`):
    /// `GameManager_DisplayButtonSurvey || GameManager_IsSurveyorSelected`.
    ///
    /// The SURVEY button (`hud.panels.survey` — `GameManager_DisplayButtonSurvey`,
    /// `game_manager.cpp:3985`) and the selected scout enable showing resource
    /// icons; without them the icons are not drawn at all.
    pub fn survey_overlay_active(&self) -> bool {
        self.hud().panels.survey || self.selected_surveyor_active()
    }
    /// Current selection indicator color — `GameManager_MarkerColor`
    /// (`game_manager.cpp:222/1191`): `0xFF` (white) or `0x00` (black),
    /// toggled every [`UNIT_SELECTOR_BLINK_SECONDS`] (210 ms).
    pub fn marker_color_index(&self) -> u8 {
        self.marker_color_index
    }
    /// Survey markers — `DrawMap_RenderSurveyDisplay` (`drawmap.cpp:1065`) +
    /// `Survey_RenderMarkers` (`survey.cpp:123`).
    ///
    /// C++ (`game_manager.cpp:991-995`): `GameManager_RenderSurveyIndicator`
    /// calls the drawing only if `GameManager_DisplayButtonSurvey`
    /// (the panel **SURVEY** button) or `GameManager_IsSurveyorSelected`
    /// (`Access_IsSurveyorOverlayActive`, `access.cpp:341`: a selected
    /// `SURVEYOR` of own team not in `ORDER_IDLE`). Inside
    /// `Survey_RenderMarkers` the mask is the team `hash_team_id` (the `MAXSURVEY` cheat
    /// gives `0xFFFF` and is not enabled in the port), so a marker appears only on
    /// a **surveyed** cell (`Survey_SurveyArea` sets the bit when the scout
    /// passes by): the `*MK1..16` amount of a known deposit, or the `*MK0` circle
    /// of an explored cell **without** a resource (`Survey_RenderMarker`,
    /// `survey.cpp:52-73`).
    pub(crate) fn draw_resource_icons(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        if !self.survey_overlay_active() {
            return;
        }

        let Some(assets) = self.assets() else {
            return;
        };

        if assets.terrain.is_empty() {
            return;
        }

        let style = TileStyle::default();
        let (pixels, cells) = render_resources(
            frame,
            assets,
            self.state_ref().map(),
            viewport,
            &style,
            self.state_ref().player_team().0,
            // `GameManager_MaxSurvey` — a cheat (`CHEAT_CODE_MAXSURVEY`), not implemented
            // in the port: we show only surveyed cells.
            false,
        );

        stats.resource_icons += pixels;
        stats.resource_icon_cells += cells;
    }
    /// Blinking construction markers `BLDMRK1..5` — `DrawMap_RenderBuildMarker`
    /// (`drawmap.cpp:353`) + `DrawMap_RedrawUnit` (`drawmap.cpp:304`).
    ///
    /// Drawn when an own team unit is selected in `ORDER_IDLE` (a completed
    /// building waits for a manager) or a mobile builder in
    /// `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` (completed and waiting for the order to leave
    /// the site): the symbols are placed on the cells around the **parent** of the selected
    /// unit (`Access_IsAccessible` filters occupied ones), and a click on such a cell —
    /// a regular move order, which in this state gives
    /// `ORDER_ACTIVATE` (`game_manager.cpp:6879`). The hint `_(276c)` directly
    /// refers to these symbols.
    pub(crate) fn draw_build_markers(
        &self,
        frame: &mut RgbaBuffer,
        viewport: &max_render::viewport::Viewport,
        stats: &mut RenderStats,
    ) {
        let Some(selected) = self.hud().selected else {
            return;
        };
        let Some(unit) = self.state_ref().unit(selected) else {
            return;
        };
        let Some(assets) = self.assets() else {
            return;
        };

        let cells = build_marker_cells(self.state_ref(), unit);

        if cells.is_empty() {
            return;
        }

        let Some(image) = assets
            .build_markers
            .get(usize::from(self.build_marker_step))
        else {
            return;
        };
        let palette = window_palette(assets);
        let zoom = viewport.zoom() as i32;

        for cell in cells {
            let rect = viewport.tile_rect(cell.x, cell.y);

            if rect.width <= 0 || rect.height <= 0 {
                continue;
            }

            let centre = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

            // `WindowManager_RescaleSimpleImage(image, Gfx_MapScalingFactor)`:
            // 62×62 — the full 64 px cell frame, scale `zoom/64`.
            if max_render::map_render::blit_simple_image(frame, image, &palette, centre, zoom, 64)
                > 0
            {
                stats.build_markers += 1;
            }
        }
    }
}
