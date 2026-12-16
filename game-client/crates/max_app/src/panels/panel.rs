//! The bottom panel: loading and drawing its buttons and portrait.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

impl Panels {
    /// Loads the panel pictures from `MAX.RES`.
    ///
    /// The pictures of the top buttons/counters, the bottom row, zoom and
    /// the nine toggles are mandatory. If something is missing, `None` is returned — the chrome
    /// keeps drawing only `FRAMEPIC`.
    pub fn load(max_res: &max_assets::ResArchive) -> Option<Self> {
        let simple = |name: &str| -> Option<SimpleImage> {
            let bytes = max_res.read(name).ok()?;
            SimpleImage::decode(bytes).ok()
        };
        let pair = |up: &str, down: &str| -> Option<ButtonPair> {
            Some(ButtonPair {
                up: simple(up)?,
                down: simple(down)?,
            })
        };

        let toggles = [
            pair("SURV_OFF", "SURV_ON")?,
            pair("STAT_OFF", "STAT_ON")?,
            pair("COLOR_OF", "COLOR_ON")?,
            pair("HITS_OF", "HITS_ON")?,
            pair("AMMO_OF", "AMMO_ON")?,
            pair("RANG_OFF", "RANG_ON")?,
            pair("VISN_OFF", "VISN_ON")?,
            pair("GRID_OFF", "GRID_ON")?,
            pair("NAMES_UP", "NAMES_DN")?,
        ];

        let mut aux = Vec::new();
        for (up, down, rect) in [
            ("PLAY_OF", "PLAY_ON", layout::PLAY_BUTTON),
            ("PAUSE_OF", "PAUSE_ON", layout::PAUSE_BUTTON),
            ("FIND_OFF", "FIND_ON", layout::CENTER_BUTTON),
            ("LOCK_OF", "LOCK_ON", layout::LOCK_BUTTON),
            ("PREV_OF", "PREV_ON", layout::PREV_BUTTON),
            ("UDONE_OF", "UDONE_ON", layout::DONE_BUTTON),
            ("NEXT_OF", "NEXT_ON", layout::NEXT_BUTTON),
            ("HELP_OF", "HELP_ON", layout::HELP_BUTTON),
            ("REPT_OFF", "REPT_ON", layout::REPORTS_BUTTON),
        ] {
            if let Some(pair) = pair(up, down) {
                aux.push((pair, rect));
            }
        }

        // The CHAT/GOAL slot: both pairs are loaded, the session picks one
        // (`GameManager_MenuInitButtons`, `game_manager.cpp:7794-7800`).
        let chat = pair("CHAT_OFF", "CHAT_ON");
        let goal = pair("GOAL_OFF", "GOAL_ON");

        Some(Self {
            files: pair("FILES_OF", "FILES_ON")?,
            preferences: pair("PREF_OFF", "PREF_ON")?,
            end_turn: simple("ENDTRN_U")?,
            end_turn_down: [
                simple("R_ENDT_D")?,
                simple("G_ENDT_D")?,
                simple("B_ENDT_D")?,
                simple("W_ENDT_D")?,
            ],
            turns: simple("TURNS")?,
            timer: simple("TIMER")?,
            coordinates: simple("XYPOS")?,
            unit_description: simple("UNITNAME")?,
            zoom_background: simple("ZOOMPNL1")?,
            zoom_pointer: simple("ZOOMPTR")?,
            toggles,
            minimap_2x: pair("MIN2X_OF", "MIN2X_ON")?,
            minimap_tnt: pair("MINFL_OF", "MINFL_ON")?,
            aux,
            chat,
            goal,
            // Optional (C++ loads them only with STATUS enabled).
            status_icons: StatusIcons {
                disabled: simple("IL_DSBLD"),
                speed: simple("IL_SPEED"),
                shots: simple("IL_SHOTS"),
            },
            stat_icons: StatIcons::load(max_res),
        })
    }

    /// Draws the panels over the frame (after `FRAMEPIC` and the map).
    ///
    /// Returns the number of filled pixels.
    pub fn draw<D: max_core::universe::Dispatcher>(
        &self,
        frame: &mut RgbaBuffer,
        app: &crate::App<D>,
    ) -> u32 {
        let Some(assets) = app.assets() else {
            return 0;
        };
        let state = app.state_ref();
        let hud = app.hud();
        let viewport = app.viewport();
        let panel = &hud.panels;
        let Some(palette) = UiPalette::from_assets(assets) else {
            return 0;
        };
        let palette = &palette;
        let mut painted = 0;

        // Top buttons: the label colours follow the drawn picture
        // (`Button::SetCaption` bakes `color_up` into `*_OF`, `color_down` into
        // `*_ON` — `game_manager.cpp:7840-7845`).
        let files_pressed = self.draw_pair(
            frame,
            palette,
            &self.files,
            layout::FILES_BUTTON,
            false,
            &mut painted,
        );
        draw_panel_caption(frame, palette, PanelButton::Files, files_pressed);
        let prefs_pressed = self.draw_pair(
            frame,
            palette,
            &self.preferences,
            layout::PREFS_BUTTON,
            false,
            &mut painted,
        );
        draw_panel_caption(frame, palette, PanelButton::Preferences, prefs_pressed);

        // End Turn (extends onto the map — drawn over it).
        //
        // `GameManager_MenuClickEndTurnButton` (`game_manager.cpp:3977`):
        // `CopyDown(R_ENDT_D + ActiveTurnTeam)` + `SetRestState(!rest_state)`.
        // `GameManager_UpdateGui` releases it for `TEAM_TYPE_PLAYER`, presses it for
        // `TEAM_TYPE_COMPUTER` and leaves it untouched for `TEAM_TYPE_REMOTE`, so the
        // press of the local end-turn click stays for the whole peer wait
        // (`end_turn_shown_pressed` carries that latch from packet 06).
        // The pressed button label — `_(aeb0)` "End Turn", baked into the resource
        // in the team color: `FontColor(team + 1, team + 1, 0x3F)`
        // (`game_manager.cpp:7860-7883`; for GRAY — `0xFF`).
        //
        // Both the down image and the caption follow the **shown** team
        // (`end_turn_shown_team`): the active team while the local turn is open, and
        // the still playing peer once the local team has passed — an observer of a
        // foreign turn sees its button pressed in the acting team's colour
        // (`:3977-3983`).
        let active_team = end_turn_shown_team(state);
        // The right cluster follows the wide frame edge with the resolved
        // layout (`widescreen-and-filter-design.md` §F1.3).
        let wide = *app.wide_layout();
        let end_turn = wide.end_turn_button();
        let end_turn_dx = end_turn.ulx - layout::END_TURN_BUTTON.ulx;
        let pressed = end_turn_shown_pressed(state) || crate::press::pressed(end_turn);

        if pressed {
            let slot = usize::from(active_team.0).min(self.end_turn_down.len() - 1);
            let image = &self.end_turn_down[slot];

            painted += self.blit(frame, palette, image, end_turn.ulx, end_turn.uly, true);
        } else {
            painted += self.blit(
                frame,
                palette,
                &self.end_turn,
                end_turn.ulx,
                end_turn.uly,
                true,
            );
        }

        // The caption follows the oracle: the shown team's color only on the
        // pressed button (`R_ENDT_D + ActiveTurnTeam`), the yellowish raised
        // released label (`ENDTRN_U`, `FontColor(0xA0, 0xA2, 0xE6)`) otherwise
        // (`end_turn_caption_color_index`).
        match end_turn_caption_color_index(state, pressed) {
            Some(color) => draw_panel_caption_colored_shifted(
                frame,
                palette,
                PanelButton::EndTurn,
                color,
                color,
                TEAM_TEXT_SHADOW,
                end_turn_dx,
                0,
            ),
            None => {
                draw_panel_caption_shifted(
                    frame,
                    palette,
                    PanelButton::EndTurn,
                    false,
                    end_turn_dx,
                    0,
                );
            }
        }

        // Turn number and timer (right-anchored with the wide frame).
        let turn_counter = wide.turn_counter();
        let turn_timer = wide.turn_timer();
        painted += self.blit(
            frame,
            palette,
            &self.turns,
            turn_counter.ulx,
            turn_counter.uly,
            true,
        );
        draw_centered(
            frame,
            turn_counter,
            GnwFontId::Font5.font(),
            &format!("{}", state.turn_counter().max(0)),
            palette.rgba(TEXT),
        );
        painted += self.blit(
            frame,
            palette,
            &self.timer,
            turn_timer.ulx,
            turn_timer.uly,
            true,
        );
        // `GameManager_DrawTurnTimer` (`game_manager.cpp:2193`):
        // `color = (turn_time <= 20) ? COLOR_RED : 0xA2;`
        // `sprintf(text, "%2.2i:%2.2i", turn_time / 60, turn_time % 60);`
        // `%2.2i` — precision 2 digits (leading zeros: `1 → «01»`, `0 → «00»`),
        // so `{:02}` in Rust gives exactly the same string. Red is enabled also
        // at `turn_time == 0` (the timer is off), as in C++.
        let timer_seconds = app.turn_timer_seconds();
        let timer_color = palette.rgba(timer_color_index(timer_seconds));
        draw_centered(
            frame,
            turn_timer,
            GnwFontId::Font5.font(),
            &timer_text(timer_seconds),
            timer_color,
        );

        // Other buttons (Play/Pause/Center/Prev/Done/Next/Help/Reports/Chat): the
        // pressed picture of the held button (`GNW` `*D` — `button.c:479-531`) and
        // the pressed label colours baked into `*_ON` (`game_manager.cpp:7840-7845`).
        // LOCK is the one latched auxiliary button — `GameManager_MenuClickLockButton`
        // keeps `SetRestState` on it while `GameManager_DisplayButtonLock` is set.
        for (pair, rect) in &self.aux {
            let latched = *rect == layout::LOCK_BUTTON && panel.lock;
            let pressed = latched || crate::press::pressed(*rect);
            let image = if pressed { &pair.down } else { &pair.up };
            painted += self.blit(frame, palette, image, rect.ulx, rect.uly, true);
        }
        // CHAT/GOAL slot: the caption and the picture follow the same session rule
        // (`GameManager_MenuInitButtons`, `game_manager.cpp:7794-7800`).
        let goal_shown = app.shows_goal_button();
        let slot = if goal_shown {
            self.goal.as_ref()
        } else {
            self.chat.as_ref()
        };
        if let Some(pair) = slot {
            let pressed = crate::press::pressed(layout::CHAT_BUTTON);
            let image = if pressed { &pair.down } else { &pair.up };
            painted += self.blit(
                frame,
                palette,
                image,
                layout::CHAT_BUTTON.ulx,
                layout::CHAT_BUTTON.uly,
                true,
            );
        }
        for button in [
            PanelButton::Prev,
            PanelButton::Done,
            PanelButton::Next,
            PanelButton::Reports,
        ] {
            draw_panel_caption(frame, palette, button, crate::press::pressed(button.rect()));
        }
        draw_chat_goal_caption(
            frame,
            palette,
            goal_shown,
            crate::press::pressed(layout::CHAT_BUTTON),
        );

        // Toggle grid: the checked/pressed picture and its `FontColor(0xA2, 0xA3, 0x24)`
        // label (`GameManager_MenuClick*Button` → `SetRestState(rest_state)`).
        for (index, button) in PanelButton::TOGGLES.into_iter().enumerate() {
            let pair = &self.toggles[index];
            let active = panel.get(button);
            let pressed = self.draw_pair(frame, palette, pair, button.rect(), active, &mut painted);
            draw_panel_caption(frame, palette, button, pressed);
        }

        // Minimap buttons. In the original their released state is already drawn in
        // `FRAMEPIC` (like the whole chrome), and the `MIN2X_OF`/`MINFL_OF` resource lies
        // a few pixels lower — drawing it over would produce a duplicate.
        // Therefore `*_OF` is drawn only without chrome, `*_ON` — always.
        self.draw_minimap_button(
            frame,
            palette,
            &self.minimap_2x,
            layout::MINIMAP_2X,
            panel.minimap_2x,
            assets.chrome.is_none(),
            &mut painted,
        );
        self.draw_minimap_button(
            frame,
            palette,
            &self.minimap_tnt,
            layout::MINIMAP_TNT,
            panel.minimap_tnt,
            assets.chrome.is_none(),
            &mut painted,
        );

        // Zoom: background and pointer (the offset — `GameManager_UpdateZoomSlider`).
        painted += self.blit(
            frame,
            palette,
            &self.zoom_background,
            layout::ZOOM_SLIDER.ulx,
            layout::ZOOM_SLIDER.uly,
            false,
        );
        let (pointer_x, pointer_y) = zoom_pointer_position(
            viewport.zoom(),
            i32::from(self.zoom_pointer.ulx),
            i32::from(self.zoom_pointer.uly),
        );
        painted += self.blit_clipped(
            frame,
            palette,
            &self.zoom_pointer,
            pointer_x,
            pointer_y,
            true,
            layout::ZOOM_SLIDER,
        );

        // Minimap from the `minimap` layer of `.WRL`.
        painted += draw_minimap(frame, app, assets, palette);

        // Portrait and statistics.
        painted += self.draw_portrait(frame, app, assets, palette);
        painted += draw_stats(
            frame,
            state,
            app.selected_unit(),
            palette,
            &self.stat_icons,
            app.hud().selected.and_then(|id| app.displayed_speed(id)),
        );

        // Bottom row: coordinates and the unit description (centered under the
        // wide map in widescreen; the native layout is the identity).
        let coordinates = wide.coordinates();
        let unit_description = wide.unit_description();
        painted += self.blit(
            frame,
            palette,
            &self.coordinates,
            coordinates.ulx,
            coordinates.uly,
            true,
        );
        let grid = panel
            .cursor_grid
            .or_else(|| app.selected_unit().map(|unit| (unit.grid.x, unit.grid.y)))
            .unwrap_or_else(|| {
                let map = map_viewport_for(viewport, app.map_rect());
                let (width, height) = map.screen();
                map.screen_to_grid(width as i32 / 2, height as i32 / 2)
            });
        let coordinate_rect = PixelRect::new(
            coordinates.ulx + 21,
            coordinates.uly,
            coordinates.width - 21,
            coordinates.height,
        );
        draw_centered(
            frame,
            coordinate_rect,
            GnwFontId::Font5.font(),
            &coordinates_text(i32::from(grid.0), i32::from(grid.1)),
            palette.rgba(TEXT),
        );

        painted += self.blit(
            frame,
            palette,
            &self.unit_description,
            unit_description.ulx,
            unit_description.uly,
            true,
        );
        // `GameManager_GetWindowCursor` (`game_manager.cpp:4229`): the description
        // strip shows `UnitInfo::GetDisplayName` of the unit under the cursor.
        // The pick is the same `Access_GetTeamUnit`/`Access_GetEnemyUnit`
        // (`SELECTABLE`, `order != ORDER_IDLE`, tape → parent) as the hover
        // ([`crate::hud::unit_at_grid`]): rubble and effects are not units and
        // leave the strip empty. The selected unit is only the fallback while the
        // pointer is off the map.
        let described = match panel.cursor_grid {
            Some((x, y)) => crate::hud::unit_at_grid(
                state,
                max_core::geo::Point::new(x, y),
                state.player_team(),
            )
            .and_then(|id| state.unit(id))
            .map(unit_display_name),
            None => app.selected_unit().map(unit_display_name),
        };
        if let Some(name) = described {
            draw_centered(
                frame,
                unit_description,
                GnwFontId::Font5.font(),
                &name,
                palette.rgba(TEXT),
            );
        }

        painted
    }

    fn draw_portrait<D: max_core::universe::Dispatcher>(
        &self,
        frame: &mut RgbaBuffer,
        app: &crate::App<D>,
        assets: &Assets,
        palette: &UiPalette,
    ) -> u32 {
        let mut painted = 0u32;
        let area = layout::CORNER_FLIC;

        // Black background of the portrait window (like `FillOrRestoreWindow(CORNER_FLIC, BLACK)`).
        frame.fill_rect(area, Rgba::BLACK);
        painted += (area.width * area.height) as u32;

        let Some(unit) = app.selected_unit() else {
            return painted;
        };

        // `WINDOW_CORNER_FLIC` is filled by `GameManager_MenuUnitSelect` for a
        // unit that reached the selection only if visible to the player team
        // (`Access_GetEnemyUnit` → `IsVisibleToTeam`); the port re-checks it every
        // frame, so a hidden enemy does not keep its portrait.
        if !unit.is_visible_to_team(app.player_team()) {
            return painted;
        }

        // The main path — FLC animation (`GameManager_MenuCreateFlic` +
        // `AdvanceFlic`): the frame 1:1 into the 128×128 window, indices — by the window
        // palette (`FRAMEPIC`), like C++ (`load_flic_palette = 0`).
        let animation = app
            .portrait()
            .filter(|portrait| portrait.unit() == unit.id && !portrait.frames().is_empty());

        if let Some(animation) = animation {
            let frame_pixels = animation.frame();
            let width = frame_pixels.width.min(area.width as usize);
            let height = frame_pixels.height.min(area.height as usize);

            for y in 0..height {
                for x in 0..width {
                    let index = frame_pixels.pixels[y * frame_pixels.width + x];

                    frame.set(
                        area.ulx + x as i32,
                        area.uly + y as i32,
                        palette.rgba(index),
                    );
                }
            }

            painted += (width * height) as u32;
        } else {
            // Fallback: no FLC (22 types) or the file did not load — sprite ×2.
            let mut portrait =
                RgbaBuffer::filled(area.width as u32, area.height as u32, Rgba::BLACK);
            let anchor = (area.width / 2, area.height / 2);

            let image_base = crate::render::image_base_for(
                unit,
                app.state_ref()
                    .teams()
                    .get(unit.team.0 as usize)
                    .map(|team| team.team_clan),
            );

            // Presentation fields (shadow/brightness) — the `GameState` table
            // (phase 5.3/B), not `UnitInfo`.
            let presentation = app
                .state_ref()
                .presentation(unit.id)
                .cloned()
                .unwrap_or_default();

            if crate::render::draw_unit_sprites_with_base(
                assets,
                unit,
                &presentation,
                image_base,
                &mut portrait,
                anchor,
                64,
            )
            .is_none()
            {
                return painted;
            }

            let center_x = area.width / 2;
            let center_y = area.height / 2;

            for y in 0..area.height {
                for x in 0..area.width {
                    let source_x = center_x + (x - center_x) / 2;
                    let source_y = center_y + (y - center_y) / 2;

                    if let Some(color) = portrait.get(source_x, source_y) {
                        frame.set(area.ulx + x, area.uly + y, color);
                    }
                }
            }
        }

        // Name and status in the upper part of the portrait (`GameManager_MenuUnitSelect`:
        // `win_print` with the name in `COLOR_GREEN`, then `GameManager_UpdateInfoDisplay`
        // — the status `0xA2` one line lower). The original draws them over the FLC frame and
        // during animation repaints only the lines below `text_height` — here
        // the panel is drawn entirely, so the text is simply applied last.
        //
        // The text is `UnitInfo::GetDisplayName` (`game_manager.cpp:7179`):
        // `"Mk I Tank 7"`. While the in-place rename is open the `Mk <roman> `
        // prefix stays and the rest of the line is the editable field —
        // `GameManager_FlicButtonRFunction` (`game_manager.cpp:4004-4023`): the
        // edit box starts at `Text_GetWidth(display) - Text_GetWidth(name)`,
        // i.e. right after the prefix.
        let font = GnwFontId::Font2.font();
        let editing = app
            .hud()
            .rename
            .as_ref()
            .filter(|editor| editor.unit == unit.id);

        match editing {
            Some(editor) => {
                let prefix = format!(
                    "Mk {} ",
                    crate::unit_names::roman_version(u32::from(unit.base_values.version))
                );

                draw_text_gnw(
                    frame,
                    area.ulx,
                    area.uly,
                    font,
                    &prefix,
                    palette.rgba(GREEN),
                );
                // C++ `TextEdit` keeps the field text white while it is fully
                // selected (`DrawFullText`: `is_selected` → color `0xFF`), then the
                // window color (green) once the player types; the blinking cursor
                // `|` (`DrawTillCursor`) is drawn statically at the end of the text.
                let field = if editor.selected {
                    editor.text.clone()
                } else {
                    format!("{}|", editor.text)
                };

                draw_text_gnw(
                    frame,
                    area.ulx + font.text_width(&prefix),
                    area.uly,
                    font,
                    &field,
                    palette.rgba(if editor.selected { 0xFF } else { GREEN }),
                );
            }
            None => {
                draw_text_gnw(
                    frame,
                    area.ulx,
                    area.uly,
                    font,
                    &unit_display_name(unit),
                    palette.rgba(GREEN),
                );
            }
        }
        // `GameManager_UpdateInfoDisplay` (`game_manager.cpp:7677-7678`): the
        // status line is `GameManager_GetUnitStatusMessage(unit)` — one text line
        // under the display name, `GNW_TEXT_FONT_2`, color `0xA2`, truncated to the
        // 128 px window. Previously the port drew a hard-coded "Awaiting"/
        // "Destroyed" there, so the current order (Moving, Building, Disabled, …)
        // was never shown.
        draw_text_gnw(
            frame,
            area.ulx,
            area.uly + font.height(),
            font,
            &unit_status_message(unit, app.player_team()),
            palette.rgba(TEXT),
        );

        // The infiltrator rank line — `GameManager_MenuUnitSelect`
        // (`game_manager.cpp:7186-7220`): for `COMMANDO` only, one more text row
        // (`uly + Text_GetHeight() * 2`) with the derived rank word and the
        // ` (+N)` suffix, in `COLOR_GREEN` like the name.
        if let Some(rank) = crate::unit_names::rank_line(unit) {
            draw_text_gnw(
                frame,
                area.ulx,
                area.uly + font.height() * 2,
                font,
                &rank,
                palette.rgba(GREEN),
            );
        }

        painted
    }

    fn draw_pair(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        pair: &ButtonPair,
        rect: PixelRect,
        active: bool,
        painted: &mut u32,
    ) -> bool {
        // `Button::Run` draws `*D` while the pointer is held over the button
        // (`button.c:479-531`); `active` is the toggle rest state.
        let pressed = active || crate::press::pressed(rect);
        let image = if pressed { &pair.down } else { &pair.up };

        *painted += self.blit(frame, palette, image, rect.ulx, rect.uly, true);

        pressed
    }

    /// Minimap button: `*_ON` always, `*_OF` — only if there is no chrome
    /// (the released state is already drawn in `FRAMEPIC`).
    #[allow(clippy::too_many_arguments)]
    fn draw_minimap_button(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        pair: &ButtonPair,
        rect: PixelRect,
        active: bool,
        draw_up: bool,
        painted: &mut u32,
    ) {
        // A pressed minimap button shows `*_ON` even when the mode is off.
        let pressed = crate::press::pressed(rect);

        if !active && !pressed && !draw_up {
            return;
        }

        let image = if active || pressed {
            &pair.down
        } else {
            &pair.up
        };

        *painted += self.blit(frame, palette, image, rect.ulx, rect.uly, true);
    }

    /// Copies a `SimpleImage` with transparency (the `image.transparent` index).
    fn blit(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        image: &SimpleImage,
        ulx: i32,
        uly: i32,
        transparent: bool,
    ) -> u32 {
        self.blit_clipped(frame, palette, image, ulx, uly, transparent, frame.bounds())
    }

    /// The same, but clipped by `clip` (the panel window).
    #[allow(clippy::too_many_arguments)]
    fn blit_clipped(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        image: &SimpleImage,
        ulx: i32,
        uly: i32,
        transparent: bool,
        clip: PixelRect,
    ) -> u32 {
        let mut painted = 0;

        for y in 0..image.height as u32 {
            for x in 0..image.width as u32 {
                let Some(index) = image.pixel(x, y) else {
                    continue;
                };

                if transparent && index == image.transparent {
                    continue;
                }

                let px = ulx + x as i32;
                let py = uly + y as i32;

                if !clip.contains(px, py) {
                    continue;
                }

                if frame.set(px, py, palette.rgba(index)) {
                    painted += 1;
                }
            }
        }

        // HD interface layer: record the picture for the per-asset substitution.
        // A layer drawn without an active capture (`S = 1`, golden frames) pays
        // only one content-key hash per picture.
        record_simple(
            image,
            ulx,
            uly,
            transparent,
            palette.colors(),
            Rect::new(clip.ulx, clip.uly, clip.width, clip.height),
        );

        painted
    }
}

/// The turn-timer countdown over the topmost modal window —
/// `GameManager_DrawTimer` (`game_manager.cpp:2141-2191`).
///
/// `GameManager_SyncTurnTimer` ticks the countdown inside `GameManager_ProcessState`
/// (which the repair-shop `Run` loop calls) and
/// `GameManager_DrawTurnTimer(value, true)` repaints it on the **top** window at
/// `(524,10)` 62×24 (`:2148-2165`), i.e. over a full-screen modal. The text is
/// `GNW_TEXT_FONT_5`, only horizontally centered
/// (`Text_TextBox(..., color, true)`), `COLOR_RED` at `≤ 20 s`.
pub fn draw_modal_turn_timer(frame: &mut RgbaBuffer, palette: &UiPalette, seconds: u32) -> u32 {
    draw_modal_turn_timer_at(frame, palette, seconds, layout::MODAL_TURN_TIMER)
}

/// [`draw_modal_turn_timer`] in the right-anchored modal timer box of the
/// resolved wide layout.
pub fn draw_modal_turn_timer_at(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    seconds: u32,
    rect: PixelRect,
) -> u32 {
    let font = GnwFontId::Font5.font();
    let text = timer_text(seconds);
    let width = font.text_width(&text) + 1;
    let x = rect.ulx + (rect.width - width).max(0) / 2;
    // `Text_TextBox(…, horizontal = true, vertical = true)` (`text.cpp:700-743`):
    // `uly += ((height + 1) - font_height * row_count) / 2` — (24 + 1 − 10) / 2 = 7,
    // so the text top is 17, not the box top 10 (`game_manager.cpp:2154-2188`).
    let y = rect.uly + ((rect.height + 1) - font.height()).max(0) / 2;

    draw_text_gnw(
        frame,
        x,
        y,
        font,
        &text,
        palette.rgba(timer_color_index(seconds)),
    )
    .max(0) as u32
}
