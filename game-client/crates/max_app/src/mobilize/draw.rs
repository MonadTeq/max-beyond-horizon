//! Mobilization drawing: the type list, loadout, gold and cargo bars.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

impl Mobilization {
    /// Draws the screen (1:1 `cargomenu.cpp` coordinates) into the 640×480 frame.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: &Assets,
        status: &str,
        mouse: Option<(i32, i32)>,
    ) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }
        let Some(cargo) = assets.cargo.as_ref() else {
            return 0;
        };
        let Some(background) = cargo.background.as_ref() else {
            return 0;
        };

        let palette = UiPalette::from_big_image(background);
        let mut painted = draw_big_image(frame, background);

        let font = GnwFontId::Font5.font();
        let green = palette.rgba(crate::setup::GREEN);
        let text = palette.rgba(crate::setup::TEXT);
        let yellow = palette.rgba(0x04);
        let chrome = palette.rgba(0x05);
        let gold_font = palette.rgba(165);

        // Titles and labels.
        painted += draw_text_gnw_centered(frame, TITLE, font, "Purchase Menu", green).max(0) as u32;
        painted += draw_text_gnw(
            frame,
            AVAILABLE_HEADER.ulx,
            center_y(AVAILABLE_HEADER, font),
            font,
            "Available",
            text,
        )
        .max(0) as u32;
        painted += draw_text_right(
            frame,
            PRICE_COLUMN.lrx(),
            center_y(AVAILABLE_HEADER, font),
            font,
            "Cost",
            yellow,
        );
        draw_hline(frame, palette.rgba(0x05), 482, 625, AVAILABLE_LINE_Y);

        painted +=
            draw_text_gnw_centered(frame, PURCHASED_HEADER, font, "Purchased", text).max(0) as u32;
        draw_hline(frame, chrome, 337, 455, PURCHASED_LINE_Y);

        painted += draw_text_gnw(
            frame,
            DESCRIPTION_LABEL.ulx + 1,
            center_y(DESCRIPTION_LABEL, font),
            font,
            "Description",
            gold_font,
        )
        .max(0) as u32;
        for (rect, label) in [
            (COST_LABEL, "Cost"),
            (CREDIT_LABEL, "Credit"),
            (CARGO_LABEL, "Cargo"),
        ] {
            painted += draw_text_gnw_centered(frame, rect, font, label, gold_font).max(0) as u32;
        }

        // The Cost/Credit/Cargo values are not drawn in the C++ port (only the
        // labels remain); the credits counter — the number on the gold bar (`gold_background`),
        // the cargo counter — above the slider. Adding numbers over the labels is impossible:
        // they fall onto the gold bar (361,276) and the cargo counter (421,276).

        // Portrait/statistics of the selected type.
        painted += self.draw_info(frame, assets, cargo, &palette);

        // Lists.
        painted += self.draw_type_list(frame, cargo, &palette);
        painted += self.draw_loadout_list(frame, cargo, &palette);

        // Upgrades column: arrows + prices.
        painted += self.draw_controls(frame, cargo, &palette);

        // Cargo slider and gold bar.
        painted += self.draw_gold_bar(frame, cargo, &palette);
        painted += self.draw_cargo_bar(frame, cargo, &palette);

        // Buttons.
        painted += draw_button(
            frame,
            &palette,
            cargo.buy.as_ref(),
            cargo.buy_disabled.as_ref(),
            BUY_BUTTON,
            "Buy",
            mouse,
            self.can_buy(),
        );
        painted += draw_button(
            frame,
            &palette,
            cargo.delete.as_ref(),
            cargo.delete_disabled.as_ref(),
            DELETE_BUTTON,
            "Delete",
            mouse,
            self.can_delete(),
        );
        painted += draw_button(
            frame,
            &palette,
            cargo.cancel.as_ref(),
            None,
            CANCEL_BUTTON,
            "Cancel",
            mouse,
            true,
        );
        painted += draw_button(
            frame,
            &palette,
            cargo.done.as_ref(),
            None,
            DONE_BUTTON,
            "Done",
            mouse,
            true,
        );
        painted += draw_button(
            frame,
            &palette,
            cargo.help.as_ref(),
            None,
            HELP_BUTTON,
            "",
            mouse,
            true,
        );
        painted += draw_filter_button(
            frame,
            cargo.description.as_ref(),
            &palette,
            DESCRIPTION_BUTTON,
            self.description,
        );

        // Mode toggle: both labels, the color depends on the state
        // (`SetCaption(834a, 20,0,80,15, DarkOrange, Gold)` and
        // `SetCaption(e02a, 20,15,80,31)`).
        painted += self.draw_toggle(frame, cargo, &palette);

        // Domain filters.
        for (index, filter) in [
            UpgradeFilter::Ground,
            UpgradeFilter::Air,
            UpgradeFilter::Sea,
            UpgradeFilter::Building,
            UpgradeFilter::Combat,
        ]
        .into_iter()
        .enumerate()
        {
            painted += draw_filter(
                frame,
                cargo,
                &palette,
                filter,
                index,
                self.filters[index],
                self.mode,
            );
        }

        // List arrows.
        painted += draw_scroll(
            frame,
            cargo.scroll_up.as_ref(),
            cargo.scroll_up_disabled.as_ref(),
            &palette,
            LIST_UP,
            self.type_page > 0,
            mouse,
        );
        painted += draw_scroll(
            frame,
            cargo.scroll_down.as_ref(),
            cargo.scroll_down_disabled.as_ref(),
            &palette,
            LIST_DOWN,
            self.type_page + AVAILABLE_ROWS < self.types.len(),
            mouse,
        );
        painted += draw_scroll(
            frame,
            cargo.scroll_up.as_ref(),
            cargo.scroll_up_disabled.as_ref(),
            &palette,
            PURCHASE_UP,
            self.loadout_page > 0,
            mouse,
        );
        painted += draw_scroll(
            frame,
            cargo.scroll_down.as_ref(),
            cargo.scroll_down_disabled.as_ref(),
            &palette,
            PURCHASE_DOWN,
            self.loadout_page + PURCHASED_ROWS < self.loadout_rows().len(),
            mouse,
        );

        // Clan bonuses (our addition) and the status line. Both are port-only
        // chrome (`CargoMenu` draws neither), so they follow the explicit
        // `--debug-text` switch.
        let clan_line = clan_summary(self.clan);
        painted += draw_text_gnw(
            frame,
            11,
            466,
            font,
            crate::debug_text::status(&clan_line),
            green,
        )
        .max(0) as u32;

        let line = crate::debug_text::status(if status.is_empty() {
            self.status.as_str()
        } else {
            status
        });
        painted += draw_text_gnw(
            frame,
            11,
            451,
            font,
            &line.chars().take(44).collect::<String>(),
            text,
        )
        .max(0) as u32;

        painted
    }
    /// Portrait + description + statistics table (`AbstractUpgradeMenu::DrawUnitInfo`).
    pub(crate) fn draw_info(
        &self,
        frame: &mut RgbaBuffer,
        assets: &Assets,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let Some(unit) = self.info else {
            return 0;
        };
        let mut painted = 0;

        // Portrait: `WindowManager_LoadBigImage(GetPortrait(), ...)` — big image
        // `P_*` 300×240, `ulx/uly` = 0, scale 1:1, window palette (`CARGOPIC`).
        // The `unit_portrait_window` window 280×240 clips the right 20 px.
        if let Some(portrait) = cargo.portrait(&assets.max_res, unit) {
            painted += draw_big_image_at(
                frame,
                &portrait,
                palette,
                (PORTRAIT.ulx, PORTRAIT.uly),
                PORTRAIT,
            );
        } else {
            // C++ `buf_fill(unit_portrait_window.buffer, 300, 240, width, 0)`.
            frame.fill_rect(PORTRAIT, palette.rgba(STAT_COLOR_OUTLINE));
        }

        // Description — over the portrait, `button_description_rest_state`.
        if self.description {
            painted += draw_description(frame, palette, unit, DESCRIPTION);
        }

        painted += draw_stats(frame, cargo, palette, &self.stats_rows());

        painted
    }
    /// "Available" list with icons and prices.
    pub(crate) fn draw_type_list(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let text = palette.rgba(crate::setup::TEXT);
        let yellow = palette.rgba(0x04);
        let white = palette.rgba(0xFF);
        let lut = team_lut(self.team);
        let mut painted = 0;

        for row in 0..AVAILABLE_ROWS {
            let index = self.type_page + row;
            let Some(&unit) = self.types.get(index) else {
                break;
            };
            let y = AVAILABLE_AREA.uly + row as i32 * LIST_ROW;

            painted += draw_text_gnw(
                frame,
                AVAILABLE_AREA.ulx + 35,
                center_y(PixelRect::new(0, y, 0, LIST_ROW), font),
                font,
                &fit_label(unit_label(unit), 88, font),
                text,
            )
            .max(0) as u32;
            painted += draw_text_right(
                frame,
                PRICE_COLUMN.lrx(),
                center_y(PixelRect::new(0, y, 0, LIST_ROW), font),
                font,
                &self.list_price(unit).to_string(),
                yellow,
            );

            if let Some(icon) = cargo.icon(unit) {
                let stationary = !unit.is_mobile();
                let zoom = if stationary { 16 } else { 32 };
                painted += draw_icon(
                    frame,
                    palette,
                    unit,
                    icon,
                    (AVAILABLE_AREA.ulx + 16, y + 16),
                    zoom,
                    &lut,
                );
            }

            if index == self.type_selected {
                painted += draw_selection(
                    frame,
                    white,
                    AVAILABLE_AREA.ulx,
                    y,
                    AVAILABLE_AREA.width,
                    LIST_ROW,
                    1,
                );
            }
        }

        painted
    }
    /// "Purchased" list (`CargoSelector::Draw`).
    pub(crate) fn draw_loadout_list(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let text = palette.rgba(crate::setup::TEXT);
        let white = palette.rgba(0xFF);
        let lut = team_lut(self.team);
        let rows = self.loadout_rows();
        let mut painted = 0;

        for row in 0..PURCHASED_ROWS {
            let index = self.loadout_page + row;
            let Some(supply) = rows.get(index).copied() else {
                break;
            };
            let y = PURCHASED_AREA.uly + row as i32 * LIST_ROW;
            let mut count = 1;
            for earlier in rows.iter().take(index) {
                if earlier.unit_type == supply.unit_type {
                    count += 1;
                }
            }
            let mut label = format!("{} {count}", unit_label(supply.unit_type));
            let storage = self.actual[supply.unit_type as usize].get_attribute(ATTRIB_STORAGE);
            if storage > 0 {
                if supply.cargo == 0 {
                    label.push_str(" (Empty)");
                } else if i32::from(supply.cargo) < storage {
                    label.push_str(&match supply.unit_type {
                        UnitType::FuelTruck => format!(" ({} Fuel)", supply.cargo),
                        UnitType::GoldTruck => format!(" ({} Gold)", supply.cargo),
                        _ => format!(" ({} Mat.)", supply.cargo),
                    });
                } else {
                    label.push_str(" (Full)");
                }
            }

            painted += draw_wrapped(
                frame,
                PixelRect::new(
                    PURCHASED_AREA.ulx + 32,
                    y,
                    PURCHASED_AREA.width - 32,
                    LIST_ROW,
                ),
                font,
                &label,
                text,
                3,
            );

            if let Some(icon) = cargo.icon(supply.unit_type) {
                let stationary = !supply.unit_type.is_mobile();
                let zoom = if stationary { 16 } else { 32 };
                painted += draw_icon(
                    frame,
                    palette,
                    supply.unit_type,
                    icon,
                    (PURCHASED_AREA.ulx + 16, y + 16),
                    zoom,
                    &lut,
                );
            }

            if index == self.loadout_selected {
                painted += draw_selection(
                    frame,
                    white,
                    PURCHASED_AREA.ulx,
                    y,
                    PURCHASED_AREA.width,
                    LIST_ROW,
                    2,
                );
            }
        }

        painted
    }
    /// Upgrades column: arrows and prices (`AbstractUpgradeMenu::DrawUnitStats`).
    pub(crate) fn draw_controls(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let chrome = palette.rgba(0x05);
        let mut painted = 0;

        for row in 0..self.controls.len() {
            let (left, right) = match self.control_arrows(row) {
                Some(rects) => rects,
                None => break,
            };
            let quote = self.quote(row);
            let can_up = quote
                .as_ref()
                .is_some_and(|quote| quote.can_increase(self.credits));
            let can_down = quote.as_ref().is_some_and(UpgradeQuote::can_decrease);

            painted += draw_upgrade_arrow(
                frame,
                palette,
                cargo.left.as_ref(),
                cargo.left_disabled.as_ref(),
                left,
                can_down,
            );
            painted += draw_upgrade_arrow(
                frame,
                palette,
                cargo.right.as_ref(),
                cargo.right_disabled.as_ref(),
                right,
                can_up,
            );

            if let Some(quote) = quote {
                let cost = quote.cost();
                if cost > 0 && cost < UPGRADE_COST_LIMIT {
                    // `ReportStats_DrawNumber` in `cost_background`: the number
                    // is right-aligned at x=345, the icon — x=346.
                    painted += draw_text_right(
                        frame,
                        COST.ulx + 24,
                        left.uly + 5,
                        font,
                        &cost.to_string(),
                        chrome,
                    );
                    if let Some(icon) = cargo.gold_icon.as_ref() {
                        painted +=
                            blit_simple(frame, palette, icon, COST.ulx + 25, left.uly + 3, true);
                    }
                }
            }
        }

        painted
    }
    /// Gold bar (`gold_background` + `VERTGOLD`).
    pub(crate) fn draw_gold_bar(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let inner = GOLD_BAR.height - 25;
        let fill = if self.credits_start > 0 {
            ((i64::from(inner) * i64::from(self.credits)) / i64::from(self.credits_start))
                .clamp(0, i64::from(inner)) as i32
        } else {
            0
        };

        if let Some(bar) = cargo.bars[2].as_ref() {
            painted += draw_vertical_bar(
                frame,
                palette,
                bar,
                GOLD_BAR.ulx,
                GOLD_BAR.uly + 25,
                GOLD_BAR.width,
                inner,
                fill,
            );
        }

        painted += draw_text_gnw_centered(
            frame,
            PixelRect::new(GOLD_BAR.ulx, GOLD_BAR.uly, GOLD_BAR.width, font.height()),
            font,
            &self.credits.to_string(),
            palette.rgba(0x05),
        )
        .max(0) as u32;

        painted
    }
    /// Cargo slider (`LimitedScrollbar::RefreshScreen`).
    pub(crate) fn draw_cargo_bar(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let capacity = self.cargo_capacity();
        let value = self.cargo_value();
        let fill = if capacity != 0 {
            (value * CARGO_BAR.height) / capacity
        } else {
            0
        }
        .clamp(0, CARGO_BAR.height);
        let kind = self.cargo_bar_kind();
        let mut painted = 0;

        if let Some(bar) = cargo.bars[kind as usize].as_ref() {
            painted += draw_vertical_bar(
                frame,
                palette,
                bar,
                CARGO_BAR.ulx,
                CARGO_BAR.uly,
                CARGO_BAR.width,
                CARGO_BAR.height,
                fill,
            );
        }

        painted += draw_text_gnw_centered(
            frame,
            CARGO_AMOUNT,
            font,
            &(value * 5).to_string(),
            palette.rgba(0xFF),
        )
        .max(0) as u32;

        painted
    }
    /// `CRGTOG` toggle: both labels, the colors — like C++ `SetCaption`.
    pub(crate) fn draw_toggle(
        &self,
        frame: &mut RgbaBuffer,
        cargo: &CargoMenuAssets,
        palette: &UiPalette,
    ) -> u32 {
        let font = GnwFontId::Font5.font();
        let down = self.mode == CargoMode::Upgrade;
        let mut painted = 0;

        if let Some(pair) = cargo.toggle.as_ref() {
            painted += blit_simple(
                frame,
                palette,
                pair.image(down),
                TOGGLE_BUTTON.ulx,
                TOGGLE_BUTTON.uly,
                true,
            );
        }

        // up: Buy Units — DarkOrange (5), Upgrades — Gold (165);
        // down: the opposite.
        let (buy_color, upgrade_color) = if down {
            (palette.rgba(165), palette.rgba(0x05))
        } else {
            (palette.rgba(0x05), palette.rgba(165))
        };
        painted += draw_text_gnw_centered(
            frame,
            PixelRect::new(TOGGLE_BUTTON.ulx + 20, TOGGLE_BUTTON.uly, 80, 15),
            font,
            "Buy Units",
            buy_color,
        )
        .max(0) as u32;
        painted += draw_text_gnw_centered(
            frame,
            PixelRect::new(TOGGLE_BUTTON.ulx + 20, TOGGLE_BUTTON.uly + 15, 80, 16),
            font,
            "Upgrades",
            upgrade_color,
        )
        .max(0) as u32;

        painted
    }
}
