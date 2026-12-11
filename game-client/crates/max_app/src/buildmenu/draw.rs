//! Build menu drawing: the unit list, queue, rates and description panel.
//!
//! Split from `buildmenu` under HR-2.2; behaviour-neutral.

use super::*;
use max_render::text::draw_text_gnw_centered_shadowed;

impl BuildMenu {
    /// Draws the screen over the 640×480 frame.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: &Assets,
        state: StateRef<'_>,
        mouse: Option<(i32, i32)>,
    ) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }

        let Some(menu) = assets.build_menu.as_ref() else {
            return 0;
        };
        let background = if self.factory {
            menu.facbuild.as_ref()
        } else {
            menu.conbuild.as_ref()
        };
        // The transparent pixels of the C++ background show the game; here under them
        // is a black frame — otherwise the match HUD line shows through the menu.
        frame.fill_rect(
            PixelRect::new(0, 0, SCREEN_WIDTH, SCREEN_HEIGHT),
            max_render::buffer::Rgba::rgb(0, 0, 0),
        );
        let mut painted = match background {
            Some(background) => crate::menu::draw_big_image(frame, background),
            None => 0,
        };
        let palette = background
            .map(UiPalette::from_big_image)
            .or_else(|| UiPalette::from_assets(assets))
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));
        let Some(palette) = palette else {
            return painted;
        };
        let font = GnwFontId::Font5.font();
        let green = palette.rgba(crate::setup::GREEN);
        let text = palette.rgba(crate::setup::TEXT);
        let yellow = palette.rgba(crate::setup::YELLOW.0);

        // Window title: `_(3a76)`/`_(faaf)` — "Build"/"Factory Build".
        painted += draw_text_gnw_centered(
            frame,
            HEADER,
            font,
            if self.factory {
                "Factory Build"
            } else {
                "Build"
            },
            green,
        )
        .max(0) as u32;

        // Portrait of the selected type (`AbstractBuildMenu::Draw(unit_type)`,
        // `buildmenu.cpp:509-529`): `base_unit.GetPortrait()` — big image `P_*`
        // 300×240 at (11,13), window palette (`CONBUILD`/`FACBUILD`). C++ takes
        // `selector->GetLast()` — the selected list row (for a factory — the active
        // selector: list or queue).
        let portrait_type = self.active_type();

        if let Some(unit_type) = portrait_type {
            if let Some(cargo) = assets.cargo.as_ref() {
                match cargo.portrait(&assets.max_res, unit_type) {
                    Some(portrait) => {
                        painted += crate::menu::draw_big_image_at(
                            frame,
                            &portrait,
                            &palette,
                            (PORTRAIT.ulx, PORTRAIT.uly),
                            PORTRAIT,
                        );
                    }
                    None => {
                        // C++ `buf_fill(local_window.buffer, 300, 240, width, COLOR_BLACK)`.
                        frame.fill_rect(PORTRAIT, palette.rgba(0));
                    }
                }
            }
        }

        // Available list (`BuildUnitTypeSelector::Draw` /
        // `UnitTypeSelector::Draw`): the `I_*` icon at the center (16,16) of the row,
        // the name from x=35 (width 80), the turns on the right (`ReportStats_DrawNumber`).
        let builder_unit = state.unit(self.unit);
        let builder_stationary = builder_unit
            .map(|unit| !unit.is_mobile())
            .unwrap_or(self.factory);
        let builder_storage = builder_unit.map(|unit| unit.storage).unwrap_or(0);
        let consumption_rate = cost_per_turn(self.builder_type, 1);
        let lut = team_lut(self.team);
        let cargo = assets.cargo.as_ref();
        let white = palette.rgba(0xFF);

        for row in 0..LIST_ROWS {
            let index = self.page_min + row;
            let Some(unit_type) = self.unit_types.get(index) else {
                break;
            };
            let y = LIST_AREA.uly + row as i32 * LIST_ROW;
            let text_y = center_y(
                PixelRect::new(LIST_AREA.ulx, y, LIST_AREA.width, LIST_ROW),
                font,
            );

            // `ReportStats_DrawListItemIcon`: buildings — 1:4 (`divisor = 2`),
            // mobile — 1:2; recoloring of team slots as in CargoMenu.
            if let Some(icon) = cargo.and_then(|cargo| cargo.icon(*unit_type)) {
                let stationary = !unit_type.is_mobile();
                let zoom = if stationary { 16 } else { 32 };

                painted += draw_icon(
                    frame,
                    &palette,
                    *unit_type,
                    icon,
                    (LIST_AREA.ulx + LIST_ICON, y + LIST_ICON),
                    zoom,
                    &lut,
                );
            }

            let name = fit_label(unit_name(*unit_type), LIST_AREA.width - LIST_TEXT_X, font);
            painted += draw_text_gnw(
                frame,
                LIST_AREA.ulx + LIST_TEXT_X,
                text_y,
                font,
                &name,
                text,
            )
            .max(0) as u32;

            // Turns color — `0xA2` if the builder is stationary or has enough
            // storage (`unit->storage >= turns * consumption_rate`), otherwise
            // `COLOR_RED` (C++ `BuildUnitTypeSelector::Draw`).
            let turns = self.turns_for(state, *unit_type);
            let affordable =
                builder_stationary || i32::from(builder_storage) >= turns * consumption_rate;
            painted += draw_text_right(
                frame,
                LIST_TURNS_RIGHT,
                text_y,
                font,
                &turns.to_string(),
                if affordable { text } else { palette.rgba(0x01) },
            );

            if index == self.selected {
                // `GameManager_DrawUnitSelector`: white 8 px corners around
                // the icon of the selected row (not a fill or text color).
                draw_item_selector(frame, white, LIST_AREA.ulx, y);
            }
        }

        // Factory queue — the same `UnitTypeSelector::Draw`: icon + name.
        if self.factory {
            for row in 0..QUEUE_ROWS {
                let index = self.queue_page + row;
                let Some(unit_type) = self.queue.get(index) else {
                    break;
                };
                let y = QUEUE_AREA.uly + row as i32 * LIST_ROW;
                let text_y = center_y(
                    PixelRect::new(QUEUE_AREA.ulx, y, QUEUE_AREA.width, LIST_ROW),
                    font,
                );

                if let Some(icon) = cargo.and_then(|cargo| cargo.icon(*unit_type)) {
                    let stationary = !unit_type.is_mobile();
                    let zoom = if stationary { 16 } else { 32 };

                    painted += draw_icon(
                        frame,
                        &palette,
                        *unit_type,
                        icon,
                        (QUEUE_AREA.ulx + LIST_ICON, y + LIST_ICON),
                        zoom,
                        &lut,
                    );
                }

                let name = fit_label(unit_name(*unit_type), QUEUE_AREA.width - LIST_TEXT_X, font);
                painted += draw_text_gnw(
                    frame,
                    QUEUE_AREA.ulx + LIST_TEXT_X,
                    text_y,
                    font,
                    &name,
                    text,
                )
                .max(0) as u32;

                if index == self.queue_selected {
                    draw_item_selector(frame, white, QUEUE_AREA.ulx, y);
                }
            }
        }

        // Characteristics of the selected type with icons — `UnitStats_DrawStats`
        // in `stats_background` (11,293,250,174), as in
        // `AbstractBuildMenu::Draw` (`buildmenu.cpp:531-536`): base/current
        // team values (clan modifiers and upgrades are already inside),
        // `I_RAW`/`I_RAWE` for the `Cost` row — production is paid in raw
        // materials (unlike `CargoMenu`, which passes `I_GOLD`/`I_GOLDE`).
        if let Some(unit_type) = portrait_type {
            if let (Some(cargo), Some(team_units)) = (
                assets.cargo.as_ref(),
                state.team_units().get(self.team.0 as usize),
            ) {
                let rows = crate::mobilize::Mobilization::stats_rows_for(
                    &team_units.base_values,
                    &team_units.current_values,
                    unit_type,
                    "I_RAW",
                    "I_RAWE",
                );
                painted += crate::mobilize::draw_stats(frame, cargo, &palette, &rows);
            }
        }

        // Description of the selected type — over the portrait, the build menu's
        // own box (16, 17, 290×230, `buildmenu.cpp:541`).
        if self.show_description {
            if let Some(unit_type) = portrait_type {
                painted += crate::mobilize::draw_description(
                    frame,
                    &palette,
                    unit_type,
                    BUILD_DESCRIPTION,
                );
            }
        }

        // Turns/price numbers under the list (C++ `turns_background_*`).
        let labels_y = if self.factory { 357 } else { 330 };
        let first_y = if self.factory { 376 } else { 349 };
        let max_rate = self.max_rate(state);
        let build_rate = self.build_rate.min(max_rate.max(1));

        // `Text_TextBox(&window, _(53cf)/_(2180), 368, <y>, 41, 13, true, true)` and
        // the `Cost` label at 409 — the `Fonts_GoldColor` labels of the oracle, not
        // the port's old magenta `0x5A` text.
        painted += draw_label(
            frame,
            &palette,
            PixelRect::new(368, labels_y, 41, 13),
            "Turns",
        );
        painted += draw_label(
            frame,
            &palette,
            PixelRect::new(409, labels_y, 41, 13),
            "Cost",
        );

        for (index, rate) in BUILD_RATES.iter().enumerate() {
            // C++ `AbstractBuildMenu::Draw`: the 2×/4× rows are not drawn if
            // the speed is unavailable (`max_build_rate < rate`) or this is a Training
            // Hall (the buttons are off unconditionally).
            if *rate > 1 && (self.builder_type == UnitType::TrainingHall || *rate > max_rate) {
                continue;
            }

            let y = first_y + index as i32 * 25;
            let (turns, cost) = self.rate_numbers(state, *rate);
            let active = build_rate == *rate;
            let color = if active { green } else { yellow };

            painted += draw_text_gnw(frame, 378, y, font, &turns.to_string(), color).max(0) as u32;
            painted += draw_text_gnw(frame, 414, y, font, &cost.to_string(), color).max(0) as u32;
        }

        if self.factory {
            // `Text_TextBox(&window, _(b6b7), 395, 322, 50, 17, true, true)`: the
            // `Repeat` caption; the on/off state is the button's rest state.
            painted += draw_label(frame, &palette, PixelRect::new(395, 322, 50, 17), "Repeat");
        }

        // A real build error — the port's own diagnostic, drawn only with
        // `--debug-text`. The `"Enter: build …"` hint is not an error and is not
        // part of the oracle screen (`buildmenu.cpp` has no status line); it is
        // removed for good and must not reappear under `--debug-text` either.
        if crate::debug_text::enabled() && !self.status.is_empty() {
            painted += draw_text_gnw(
                frame,
                11,
                466,
                font,
                &self.status.chars().take(38).collect::<String>(),
                yellow,
            )
            .max(0) as u32;
        }

        // Buttons.
        let rates = if self.factory {
            FACTORY_RATES
        } else {
            MOBILE_RATES
        };
        let rate_pairs = [&menu.build, &menu.build2x, &menu.build4x];
        let rate_labels = ["1x", "2x", "4x"];

        for (index, ((pair, rect), label)) in
            rate_pairs.iter().zip(rates).zip(rate_labels).enumerate()
        {
            painted += draw_button(
                frame,
                &palette,
                pair.as_ref(),
                rect,
                label,
                mouse,
                build_rate == BUILD_RATES[index],
            );
        }

        painted += draw_button(frame, &palette, menu.up.as_ref(), LIST_UP, "", mouse, false);
        painted += draw_button(
            frame,
            &palette,
            menu.down.as_ref(),
            LIST_DOWN,
            "",
            mouse,
            false,
        );

        if self.factory {
            painted += draw_button(
                frame,
                &palette,
                menu.up.as_ref(),
                QUEUE_UP,
                "",
                mouse,
                false,
            );
            painted += draw_button(
                frame,
                &palette,
                menu.down.as_ref(),
                QUEUE_DOWN,
                "",
                mouse,
                false,
            );
            painted += draw_button(
                frame,
                &palette,
                menu.delete.as_ref(),
                QUEUE_DELETE,
                "Del",
                mouse,
                false,
            );
            painted += draw_button(
                frame,
                &palette,
                menu.repeat.as_ref(),
                QUEUE_REPEAT,
                "",
                mouse,
                self.repeat,
            );
            painted += draw_button(
                frame,
                &palette,
                menu.build.as_ref(),
                FACTORY_ADD,
                "Build",
                mouse,
                false,
            );
        }

        painted += draw_button(
            frame,
            &palette,
            menu.description.as_ref(),
            DESCRIPTION,
            "",
            mouse,
            self.show_description,
        );
        painted += draw_button(
            frame,
            &palette,
            menu.done.as_ref(),
            DONE,
            "Done",
            mouse,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu.cancel.as_ref(),
            CANCEL,
            "Cancel",
            mouse,
            false,
        );
        // `Path` (`_(62fa)`) — only for the engineer (`buildmenu.cpp:836-839`).
        if self.builder_type == UnitType::Engineer {
            painted += draw_button(
                frame,
                &palette,
                menu.path_build.as_ref(),
                PATH_BUILD,
                "Path",
                mouse,
                false,
            );
        }

        painted
    }
}

/// Selected row marker — `GameManager_DrawUnitSelector`
/// (`game_manager.cpp`): white corners 8 px long around the 32×32 icon. In C++
/// `offsetx = 0`, `item_height = 32`, `scaled_size2 = 30`, so the corners
/// stand at x/y 0..8 and 22..30, not over the whole row.
pub(crate) fn draw_item_selector(frame: &mut RgbaBuffer, color: Rgba, x: i32, y: i32) {
    const SIZE: i32 = 8;
    const EDGE: i32 = 30;

    for offset in 0..SIZE {
        // Top left and top right.
        frame.set(x + offset, y, color);
        frame.set(x, y + offset, color);
        frame.set(x + EDGE - offset, y, color);
        frame.set(x + EDGE, y + offset, color);
        // Bottom left and bottom right.
        frame.set(x + offset, y + EDGE, color);
        frame.set(x, y + EDGE - offset, color);
        frame.set(x + EDGE - offset, y + EDGE, color);
        frame.set(x + EDGE, y + EDGE - offset, color);
    }
}

/// Button: the C++ picture or an honest frame with a label (like `mobilize.rs`).
///
/// The build-menu captions are authored with `GNW_TEXT_FONT_5` (10 px,
/// `buildmenu.cpp:824/839/1001` — `Text_SetFont` before `SetCaption`), unlike
/// the menu-framework default `GNW_TEXT_FONT_1` (16 px) that
/// [`crate::menu::draw_image_button`] uses.
pub(crate) fn draw_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    label: &str,
    mouse: Option<(i32, i32)>,
    active: bool,
) -> u32 {
    let hovered = mouse.is_some_and(|(x, y)| rect.contains(x, y));

    if let Some(pair) = pair {
        return crate::menu::draw_image_button_with_font(
            frame,
            palette,
            pair.image(active),
            pair.image(true),
            rect,
            label,
            hovered,
            GnwFontId::Font5.font(),
        );
    }

    frame.fill_rect(rect, palette.rgba(crate::setup::TEXT));
    let mut painted = 1;

    if !label.is_empty() {
        draw_text_gnw_centered(
            frame,
            rect,
            GnwFontId::Font5.font(),
            label,
            palette.rgba(crate::setup::GREEN),
        );
        painted += 1;
    }

    painted
}

/// A `Text_TextBox(&window, …, true, true)` label: `GNW_TEXT_FONT_5` in
/// `Fonts_GoldColor` (`fonts.cpp:24`), centered in the rectangle.
///
/// The build menu draws no such label with a palette color of its own; the oracle
/// passes the default `Text_TextBox` color (`text.hpp:38`).
pub(crate) fn draw_label(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    rect: PixelRect,
    label: &str,
) -> u32 {
    let (base, outline, shadow) = crate::setup::GOLD;

    draw_text_gnw_centered_shadowed(
        frame,
        rect,
        GnwFontId::Font5.font(),
        label,
        palette.rgba(base),
        palette.rgba(outline),
        palette.rgba(shadow),
    )
    .max(0) as u32
}

/// Clipping of a long name by width (like `mobilize::fit_label`).
pub(crate) fn fit_label(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }

    let mut out = text.to_string();

    while !out.is_empty() && font.text_width(&format!("{out}..")) > max_width {
        out.pop();
    }

    format!("{out}..")
}
