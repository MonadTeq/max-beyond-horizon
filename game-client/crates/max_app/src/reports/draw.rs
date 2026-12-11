//! Reports drawing: tabs, tables, filters and the score graphs.
//!
//! Split from `reports` under HR-2.2; behaviour-neutral.

use super::*;

impl ReportsMenu {
    /// Draws the screen into a 640×480 frame.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        selected: Option<UnitId>,
    ) -> u32 {
        let Some(reports) = assets.reports.as_ref() else {
            return 0;
        };
        let Some(background) = reports.background.as_ref() else {
            return 0;
        };
        let palette = UiPalette::from_assets(assets)
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));
        let Some(palette) = palette else {
            return 0;
        };

        let whole = PixelRect::new(0, 0, frame.width() as i32, frame.height() as i32);
        let mut painted = draw_big_image_at(frame, background, &palette, (0, 0), whole);

        painted += self.draw_tabs(frame, reports, &palette);
        painted += draw_filters(frame, reports, &palette, &self.filters);
        painted += self.draw_arrows(frame, reports, &palette);
        painted += draw_report_button(frame, &palette, reports.radio.as_ref(), DONE, "Done", false);
        painted += draw_help(frame, &palette, reports);

        match self.tab {
            ReportTab::Units => {
                painted += self.draw_units(frame, assets, state, &palette, selected);
            }
            ReportTab::Casualties => {
                painted += self.draw_casualties(frame, assets, state, &palette);
            }
            ReportTab::Score => {
                painted += self.draw_scores(frame, state, &palette);
            }
        }

        painted
    }
    pub(crate) fn draw_tabs(
        &self,
        frame: &mut RgbaBuffer,
        reports: &ReportsAssets,
        palette: &UiPalette,
    ) -> u32 {
        let mut painted = 0;

        for tab in [ReportTab::Units, ReportTab::Casualties, ReportTab::Score] {
            painted += draw_report_button(
                frame,
                palette,
                reports.radio.as_ref(),
                tab.rect(),
                tab.caption(),
                self.tab == tab,
            );
        }

        painted
    }
    pub(crate) fn draw_arrows(
        &self,
        frame: &mut RgbaBuffer,
        reports: &ReportsAssets,
        palette: &UiPalette,
    ) -> u32 {
        let mut painted = 0;

        if let Some(pair) = reports.page_up.as_ref() {
            let pressed = crate::press::pressed(PAGE_UP);
            let image = if self.can_page_up() {
                pair.image(pressed)
            } else if let Some(disabled) = reports.page_up_disabled.as_ref() {
                disabled
            } else {
                pair.image(false)
            };

            painted += blit_simple(frame, palette, image, PAGE_UP.ulx, PAGE_UP.uly, true);
        }

        if let Some(pair) = reports.page_down.as_ref() {
            let pressed = crate::press::pressed(PAGE_DOWN);
            let image = if self.can_page_down() {
                pair.image(pressed)
            } else if let Some(disabled) = reports.page_down_disabled.as_ref() {
                disabled
            } else {
                pair.image(false)
            };

            painted += blit_simple(frame, palette, image, PAGE_DOWN.ulx, PAGE_DOWN.uly, true);
        }

        painted
    }
    /// `ReportMenu::DrawUnits` (`reportmenu.cpp:674-730`).
    pub(crate) fn draw_units(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        palette: &UiPalette,
        selected: Option<UnitId>,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let top = CONTENT.uly + (UNIT_ROW_HEIGHT - 50) / 2;
        let end = (self.row_index() + UNIT_ROWS).min(self.unit_rows.len());

        // `SI_*`/`EI_*` pips of the statistics rows (`GameManager_DrawInfoDisplayRowIcons`);
        // without the 1:1 chrome panels the rows are drawn without pips.
        let empty_icons = crate::panels::StatIcons::default();
        let icons = assets
            .panels
            .as_ref()
            .map_or(&empty_icons, |panels| &panels.stat_icons);

        for (slot, id) in self.unit_rows[self.row_index()..end].iter().enumerate() {
            let Some(unit) = state.unit(*id) else {
                continue;
            };
            let uly = top + slot as i32 * UNIT_ROW_HEIGHT;

            // `ReportStats_DrawListItemIcon` at (x+16, y+25); buildings are scaled
            // 1:4 (`divisor = 2`), mobile units 1:2.
            if let Some(cargo) = assets.cargo.as_ref() {
                if let Some(icon) = cargo.icon(unit.unit_type) {
                    let zoom = if max_core::access::unit_type_flags(unit.unit_type)
                        & unit_flags::STATIONARY
                        != 0
                    {
                        16
                    } else {
                        32
                    };

                    painted += crate::mobilize::draw_icon(
                        frame,
                        palette,
                        unit.unit_type,
                        icon,
                        (CONTENT.ulx + 16, uly + 25),
                        zoom,
                        &crate::mobilize::team_lut(self.team),
                    );
                }
            }

            // The display name (`GetDisplayName`), clipped to the 80 px column.
            let name = crate::panels::unit_display_name(unit);
            let name = crate::menu::truncate_to_width(&name, 80, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 35,
                uly + (50 - font.height()) / 2,
                font,
                &name,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // Cell `(grid_x + 1, grid_y + 1)` (`reportmenu.cpp:712-714`).
            let cell = format!("{},{}", unit.grid.x + 1, unit.grid.y + 1);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 265,
                uly + (50 - font.height()) / 2,
                font,
                &cell,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // `ReportStats_Draw` (`reportstats.cpp:508-612`, called from
            // `ReportMenu::DrawUnits`, `reportmenu.cpp:703-708`): the four statistics
            // rows of the unit — `Hits`, `Ammo`/`Cargo`, `Speed`, `Shots` — overlaid
            // by the rows of its category: the power demand/production of a factory,
            // a mine or a generator (`ReportStats_DrawCommonUnit`, `:360-418`), the
            // workers/life support (`ReportStats_DrawStorageUnit`, `:420-477`), the
            // greenhouse match points (`ReportStats_DrawPointsUnit`, `:479-506`) and
            // the complex stock of a mine/storage (`:564-610`).
            //
            // The rows are the corner statistics window's data
            // ([`crate::panels::report_rows_for`], the oracle's `ReportStats_Draw`
            // rows), so the report and the panel never show different numbers.
            let rows = crate::panels::report_rows_for(state, unit, self.team);
            let bounds = PixelRect::new(UNIT_STATS.ulx, uly, UNIT_STATS.width, UNIT_STATS.height);

            // The bottom rules of the base rows 0–2 (`ReportStats_DrawRow` with
            // `drawline = true`, `reportstats.cpp:230-232`); the category rows are
            // drawn over rows 1–3 with `drawline = false` and keep them.
            painted += draw_stats_rules(frame, bounds, palette);
            painted += crate::panels::draw_stat_rows(frame, bounds, &rows, palette, icons);

            // Status message (`UpdateSelectedUnitStatus`, `:1103-1146`).
            let status = status_line(state, unit);
            let status = crate::menu::truncate_to_width(&status, CONTENT.width - 310, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 310,
                uly + (50 - font.height()) / 2,
                font,
                &status,
                palette.rgba(0x04),
            )
            .max(0) as u32;

            // `GameManager_DrawUnitSelector`: the selected unit's row is marked.
            if selected == Some(*id) {
                painted += draw_row_selector(frame, uly, palette);
            }
        }

        painted
    }
    /// `ReportMenu::DrawCasualties` (`reportmenu.cpp:732-785`).
    pub(crate) fn draw_casualties(
        &self,
        frame: &mut RgbaBuffer,
        assets: &crate::assets::Assets,
        state: StateRef<'_>,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let mut x = CONTENT.ulx + 145;
        let width = (CONTENT.width - 145) / 4;

        // Team headers (`:754-760`).
        for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
            let Some(info) = state.team(team) else {
                continue;
            };

            if info.team_type != TeamKind::None {
                painted += draw_text_gnw_centered(
                    frame,
                    PixelRect::new(x, CONTENT.uly, width, font.height() + 1),
                    font,
                    team_name(team),
                    palette.rgba(TEAM_COLORS[team.0 as usize]),
                )
                .max(0) as u32;
                x += width;
            }
        }

        let top = CONTENT.uly + 20 + (CASUALTY_ROW_HEIGHT - 40) / 2;
        let end = (self.row_index() + CASUALTY_ROWS).min(self.casualty_types.len());

        for (slot, unit_type) in self.casualty_types[self.row_index()..end]
            .iter()
            .enumerate()
        {
            let uly = top + slot as i32 * CASUALTY_ROW_HEIGHT;
            let mut x = CONTENT.ulx + 145;

            // `ReportStats_DrawListItem(..., 140, 0xA2)` at (ulx, uly).
            if let Some(cargo) = assets.cargo.as_ref() {
                if let Some(icon) = cargo.icon(*unit_type) {
                    let zoom = if max_core::access::unit_type_flags(*unit_type)
                        & unit_flags::STATIONARY
                        != 0
                    {
                        16
                    } else {
                        32
                    };

                    painted += crate::mobilize::draw_icon(
                        frame,
                        palette,
                        *unit_type,
                        icon,
                        (CONTENT.ulx + 16, uly + 16),
                        zoom,
                        &crate::mobilize::team_lut(self.team),
                    );
                }
            }

            let name = crate::mobilize::unit_label(*unit_type);
            let name = crate::menu::truncate_to_width(name, 105, font);
            painted += draw_text_gnw(
                frame,
                CONTENT.ulx + 35,
                uly + (32 - font.height()) / 2,
                font,
                &name,
                palette.rgba(TEXT),
            )
            .max(0) as u32;

            // One number per active team (`:771-776`).
            for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
                let Some(info) = state.team(team) else {
                    continue;
                };

                if info.team_type == TeamKind::None {
                    continue;
                }

                let value = info.casualties_for(*unit_type as u16);
                let right = x + width / 2 + 15;
                let text = report_number(i64::from(value));
                let text_width = font.text_width(&text);

                painted += draw_text_gnw(
                    frame,
                    right - text_width,
                    uly + (32 - font.height()) / 2,
                    font,
                    &text,
                    palette.rgba(TEAM_COLORS[team.0 as usize]),
                )
                .max(0) as u32;
                x += width;
            }
        }

        painted
    }
    /// `ReportMenu::DrawScores` (`reportmenu.cpp:787-980`): the team lines at the
    /// top and the 50-turn graph below.
    pub(crate) fn draw_scores(
        &self,
        frame: &mut RgbaBuffer,
        state: StateRef<'_>,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let turn = state.turn_counter();
        let limit = state.victory_limit();
        let score_victory = state.victory_type() == VictoryType::Score;

        let x1 = CONTENT.ulx + 38;
        let y1 = CONTENT.uly + 60;
        let x2 = CONTENT.ulx + CONTENT.width;
        let y2 = CONTENT.uly + CONTENT.height - 22;

        let ecospheres: [i32; 5] =
            std::array::from_fn(|team| ecosphere_count(state, TeamId(team as u8)));
        let mut max_score: i64 = 0;
        let mut active_teams = Vec::new();

        for team in [TeamId::RED, TeamId::GREEN, TeamId::BLUE, TeamId::GRAY] {
            let Some(info) = state.team(team) else {
                continue;
            };

            if info.team_type == TeamKind::None {
                continue;
            }

            active_teams.push(team);

            let score = i64::from(ecospheres[team.0 as usize]) * 10 + i64::from(info.team_points);
            max_score = max_score.max(score);

            for value in info.score_graph {
                max_score = max_score.max(i64::from(value));
            }
        }

        let max_score = (max_score.max(20) + 9) / 10 * 10;
        let width = x2 - x1;
        let height = y2 - y1;
        let yellow = palette.rgba(GRAPH_AXIS);
        let marker = palette.rgba(GRAPH_MARKER);

        // Team summary lines (`:822-853`), one 12 px row each.
        let mut y = CONTENT.uly;
        for team in &active_teams {
            let info = state.team(*team).expect("the team was just read");
            let eco = ecospheres[team.0 as usize];
            let unit_name = if eco == 1 {
                "Eco-sphere"
            } else {
                "Eco-spheres"
            };
            let line = format!(
                "{}: {} points, {} {}",
                team_name(*team),
                info.team_points,
                eco,
                unit_name
            );

            painted += draw_text_gnw(
                frame,
                CONTENT.ulx,
                y,
                font,
                &line,
                palette.rgba(TEAM_COLORS[team.0 as usize]),
            )
            .max(0) as u32;
            y += 12;
        }

        // Axes (`:861-862`).
        painted += report_line(frame, (x1 - 2, y1), (x1 - 2, y2 + 2), yellow);
        painted += report_line(frame, (x1 - 2, y2 + 2), (x2 - 1, y2 + 2), yellow);

        // Y labels (`:867-871`): ten steps of `max_score / 10`.
        for step in 0..=10 {
            let value = max_score * step / 10;
            let value_y = y2 - ((value * i64::from(height)) / max_score) as i32 - 10;
            let text = report_number(value);
            let text_width = font.text_width(&text);

            painted += draw_text_gnw(frame, x1 - 4 - text_width, value_y, font, &text, yellow)
                .max(0) as u32;
        }

        // X labels (`:873-893`): every 10 turns of the 60-column window.
        let y_min = (turn - 49).max(1);
        let y_max = turn + 10;
        let first = ((y_min - turn) / 10) * 10 + turn;
        let mut index = first;
        while index <= y_max {
            let text = report_number(i64::from(index));
            let text_width = font.text_width(&text);
            let x = ((index - y_min) * width) / 60 + x1;

            painted +=
                draw_text_gnw(frame, x - text_width, y2 + 4, font, &text, yellow).max(0) as u32;
            index += 10;
        }

        // Current-turn vertical marker (`:895-899`).
        if y_min != turn {
            let x = ((turn - y_min) * width) / 60 + x1;
            painted += report_line(frame, (x, y1), (x, y2), marker);
        }

        // Victory limit line (`:901-921`).
        let limit_value = if score_victory {
            i64::from(limit)
        } else {
            let mut value = 10i64;

            for team in &active_teams {
                let info = state.team(*team).expect("active team");
                let planned = i64::from(ecospheres[team.0 as usize]) * i64::from(limit - turn)
                    + i64::from(info.team_points);
                value = value.max(planned);
            }

            value
        };

        if limit_value <= max_score {
            let y = y2 - ((limit_value * i64::from(height)) / max_score) as i32;
            painted += report_line(frame, (x1, y), (x2 - 1, y), marker);
        }

        // Team curves (`:923-976`).
        for team in &active_teams {
            let info = state.team(*team).expect("active team");
            let color = palette.rgba(TEAM_COLORS[team.0 as usize]);
            let offset = team.0 as i32;
            let graph = |value: i64| y2 - ((value * i64::from(height)) / max_score) as i32;

            let mut previous = match score_value(info, y_min, turn) {
                Some(value) => (x1 + offset, graph(i64::from(value)) + offset),
                None => (x1 + offset, graph(i64::from(info.team_points)) + offset),
            };

            for step in y_min + 1..turn {
                let current_x = ((step - y_min) * width) / 60 + x1 + offset;
                let current = (
                    current_x,
                    graph(i64::from(score_value(info, step, turn).unwrap_or(0))) + offset,
                );

                painted += report_line(
                    frame,
                    (previous.0, previous.1),
                    (current.0, current.1),
                    color,
                );
                previous = current;
            }

            if y_min < turn {
                let current_x = ((turn - y_min) * width) / 60 + x1 + offset;
                let current = (current_x, graph(i64::from(info.team_points)) + offset);

                painted += report_line(
                    frame,
                    (previous.0, previous.1),
                    (current.0, current.1),
                    color,
                );
                previous = current;
            }

            let future_x = ((y_max - y_min) * width) / 60 + x1 + offset;
            let future = (
                future_x,
                graph(i64::from(ecospheres[team.0 as usize]) * 10 + i64::from(info.team_points))
                    + offset,
            );

            painted += report_line(frame, (previous.0, previous.1), (future.0, future.1), color);
        }

        painted
    }
}

/// `Button::SetCaption` colours of the reports buttons (`button.cpp:412-449`):
/// released `Fonts_GoldColor (165,175,199)`, pressed `Fonts_DarkOrageColor (5,56,199)`.
pub(crate) fn caption_colors(pressed: bool) -> (u8, u8, u8) {
    if pressed {
        (5, 56, 199)
    } else {
        (165, 175, 199)
    }
}

/// A `DPTMNUUP/DN` button with a `GNW_TEXT_FONT_5` caption, like `Button::SetCaption`
/// in the reports window (`Text_SetFont(GNW_TEXT_FONT_5)` is active there).
pub(crate) fn draw_report_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    caption: &str,
    latched: bool,
) -> u32 {
    let Some(pair) = pair else {
        return 0;
    };
    let pressed = latched || crate::press::pressed(rect);
    let mut painted = blit_simple(
        frame,
        palette,
        pair.image(pressed),
        rect.ulx,
        rect.uly,
        true,
    );

    if !caption.is_empty() {
        let (base, outline, shadow) = caption_colors(pressed);
        let font = GnwFontId::Font5.font();
        let text_width = font.text_width(caption) + 1;
        let x = rect.ulx + (rect.width - text_width) / 2;
        let y = rect.uly + (rect.height - font.height()) / 2;

        painted += max_render::text::draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            caption,
            palette.rgba(base),
            palette.rgba(outline),
            palette.rgba(shadow),
        )
        .max(0) as u32;
    }

    painted
}

/// One Bresenham segment with a pixel counter (`ReportStats`/score graph lines).
pub(crate) fn report_line(
    frame: &mut RgbaBuffer,
    from: (i32, i32),
    to: (i32, i32),
    color: Rgba,
) -> u32 {
    crate::hud::draw_line(frame, from, to, color);
    1
}

/// The bottom rules of the base statistics rows — `ReportStats_DrawRow`
/// (`reportstats.cpp:230-232`): `draw_line(…, 0, height, width - 1, height, 0x3C)`
/// under rows 0–2 of `ReportStats_Draw` (`:512-552`), drawn even when the row
/// itself stays empty (`base_value == 0`).
pub(crate) fn draw_stats_rules(
    frame: &mut RgbaBuffer,
    bounds: PixelRect,
    palette: &UiPalette,
) -> u32 {
    let mut painted = 0;

    for row_id in 0..3 {
        let y = crate::panels::stat_row_rect(bounds, row_id).lry();

        painted += report_line(
            frame,
            (bounds.ulx, y),
            (bounds.lrx() - 1, y),
            palette.rgba(STAT_RULE),
        );
    }

    painted
}

/// The eight filter checkboxes and their labels (`reportmenu.cpp:257-339`).
pub(crate) fn draw_filters(
    frame: &mut RgbaBuffer,
    reports: &ReportsAssets,
    palette: &UiPalette,
    filters: &ReportFilters,
) -> u32 {
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    // `Include:` / `Limit To:` headers (`Text_TextLine`, colour 0xA2).
    painted += draw_text_gnw(
        frame,
        INCLUDE_LABEL.0,
        INCLUDE_LABEL.1,
        font,
        "Include:",
        palette.rgba(TEXT),
    )
    .max(0) as u32;
    painted += draw_text_gnw(
        frame,
        LIMIT_LABEL.0,
        LIMIT_LABEL.1,
        font,
        "Limit To:",
        palette.rgba(TEXT),
    )
    .max(0) as u32;

    for (index, rect) in CHECKBOXES.iter().enumerate() {
        let checked = filters.get(index);
        let image = if checked {
            reports.checked.as_ref()
        } else {
            reports.unchecked.as_ref()
        };

        if let Some(image) = image {
            painted += blit_simple(frame, palette, image, rect.ulx, rect.uly, true);
        } else {
            painted += 1;
        }

        if let Some(label) = CHECKBOX_LABELS.get(index) {
            painted += draw_text_gnw(
                frame,
                rect.ulx + 21,
                rect.uly + (rect.height - font.height()) / 2,
                font,
                label,
                palette.rgba(TEXT),
            )
            .max(0) as u32;
        }
    }

    painted
}

pub(crate) fn draw_help(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    reports: &ReportsAssets,
) -> u32 {
    let Some(pair) = reports.help.as_ref() else {
        return 0;
    };
    let pressed = crate::press::pressed(HELP);

    blit_simple(
        frame,
        palette,
        pair.image(pressed),
        HELP.ulx,
        HELP.uly,
        true,
    )
}

/// The selected `Units` row mark — `GameManager_DrawUnitSelector` over the
/// **icon cell only** (`reportmenu.cpp:719-723`).
///
/// C++ calls `GameManager_DrawUnitSelector` (`game_manager.cpp:744-836`) with
/// `offsetx = window_ulx = CONTENT.ulx`, `height = uly + 9`, `offsety = window_ulx`,
/// `bottom = uly + 9`, `item_height = window_ulx + 32`, `top = uly + 41`,
/// `scaling_factor = 0x20000` for a mobile unit (`0x40000` for a building) and the
/// default `double_marker = false`. Both scale factors cancel against
/// `GFX_SCALE_DENOMINATOR` (`1 << 16`, `gfx.hpp:31`), so the loop yields
/// `scaled_size1 = 8` and `scaled_size2 = 30` for either type: a single pass of
/// four 8 px corner brackets in a 30×30 box at `(CONTENT.ulx, uly + 9)`, colour
/// `0xFF` (white). The mark ends at `CONTENT.ulx + 30`, far before the statistics
/// at `CONTENT.ulx + 117` — it must not become a full-row rectangle.
pub(crate) fn draw_row_selector(frame: &mut RgbaBuffer, uly: i32, palette: &UiPalette) -> u32 {
    /// `scaled_size1` — the corner length (`(16|32) * 0x10000 / (0x20000|0x40000)`).
    const CORNER: i32 = 8;
    /// `scaled_size2` — the corner-to-corner step (`(64|128) * 0x10000 / … − 2`).
    const STEP: i32 = 30;

    let color = palette.rgba(0xFF);
    let x0 = CONTENT.ulx;
    let y0 = uly + 9;
    let x1 = x0 + STEP;
    let y1 = y0 + STEP;
    let mut painted = 0;

    for (from, to) in [
        // Top-left bracket.
        ((x0, y0), (x0 + CORNER, y0)),
        ((x0, y0), (x0, y0 + CORNER)),
        // Top-right bracket.
        ((x1 - CORNER, y0), (x1, y0)),
        ((x1, y0), (x1, y0 + CORNER)),
        // Bottom-right bracket.
        ((x1 - CORNER, y1), (x1, y1)),
        ((x1, y1 - CORNER), (x1, y1)),
        // Bottom-left bracket.
        ((x0, y1), (x0 + CORNER, y1)),
        ((x0, y1 - CORNER), (x0, y1)),
    ] {
        painted += report_line(frame, from, to, color);
    }

    painted
}
