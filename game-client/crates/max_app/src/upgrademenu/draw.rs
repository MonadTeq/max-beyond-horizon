//! Upgrade window drawing: portrait, statistics, upgrade rows and the type list.
//!
//! Oracle: `AbstractUpgradeMenu::DrawUnitInfo`/`DrawUnitStats`
//! (`abstractupgrademenu.cpp:347-510`), `UnitTypeSelector::Draw`
//! (`unittypeselector.cpp:269-308`) and `ReportStats_DrawListItem`
//! (`reportstats.cpp:323-328`). The mobilization screen already ports the shared
//! blocks 1:1 (`mobilize::draw_stats`, `mobilize::draw_icon`,
//! `mobilize::draw_vertical_bar`, `mobilize::draw_scroll`); this screen reuses
//! them instead of its former text reconstruction.
//!
//! Split from `upgrademenu` under HR-2.2; behaviour-neutral.

use super::*;
use crate::menu::draw_big_image_at;
use crate::mobilize::{
    draw_description, draw_filter_button, draw_icon, draw_scroll, draw_selection, draw_stats,
    draw_text_right, draw_upgrade_arrow, draw_vertical_bar, team_lut,
};

impl UpgradeMenu {
    /// Draws the screen over the frame (C++ `DrawUnitInfo` + `DrawUnitStats`).
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets, state: StateRef<'_>) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }

        let Some(menu_assets) = assets.upgrade.as_ref() else {
            return 0;
        };
        let Some(background) = menu_assets.background.as_ref() else {
            return 0;
        };
        // The portrait, the `I_*` pips, the type icons and the `VERTGOLD` bar come
        // from the mobilization asset set — the same `MAX.RES` resources the C++
        // screen loads.
        let Some(cargo) = assets.cargo.as_ref() else {
            return 0;
        };

        let mut painted = crate::menu::draw_big_image(frame, background);
        let palette = UiPalette::from_big_image(background);
        let font = GnwFontId::Font5.font();
        let green = palette.rgba(crate::setup::GREEN);
        let text = palette.rgba(crate::setup::TEXT);
        let gold = palette.rgba(crate::setup::GOLD.0);
        let chrome = palette.rgba(0x05);

        // Captions (`upgrademenu.cpp:73-78`; the en-US strings of the `_(...)` ids).
        painted += draw_text_gnw_centered(frame, TITLE, font, TITLE_TEXT, green).max(0) as u32;
        painted += draw_text_gnw_centered(frame, DESCRIPTION_LABEL, font, DESCRIPTION_TEXT, gold)
            .max(0) as u32;
        painted += draw_text_gnw_centered(frame, COST_LABEL, font, COST_TEXT, gold).max(0) as u32;
        painted +=
            draw_text_gnw_centered(frame, CREDIT_LABEL, font, CREDIT_TEXT, gold).max(0) as u32;

        // Selected unit: the `P_*` portrait, the optional description over it and
        // the `UnitStats_DrawStats` table (`abstractupgrademenu.cpp:347-388`).
        if let Some(unit_type) = self.selected_type() {
            match cargo.portrait(&assets.max_res, unit_type) {
                Some(portrait) => {
                    painted += draw_big_image_at(
                        frame,
                        &portrait,
                        &palette,
                        (PORTRAIT.ulx, PORTRAIT.uly),
                        PORTRAIT,
                    );
                }
                // C++ clears the portrait window and falls back to the FLIC
                // animation; the FLIC path is not ported (see the module docs), so
                // the window stays empty.
                None => {
                    frame.fill_rect(PORTRAIT, palette.rgba(0x00));
                    painted += 1;
                }
            }

            if self.description {
                painted += draw_description(frame, &palette, unit_type, DESCRIPTION_AREA);
            }

            painted += draw_stats(frame, cargo, &palette, &self.stats_rows(state));
        }

        // Upgrade rows: the `UPGLFT`/`UPGRGT` arrows and the price column
        // (`abstractupgrademenu.cpp:455-473`).
        for (row, (_, uly)) in self.controls.iter().enumerate() {
            let quote = self.quote(state, row);
            let left_rect = PixelRect::new(CONTROL_BUTTONS.ulx, *uly, 18, 17);
            let right_rect = PixelRect::new(CONTROL_BUTTONS.ulx + 18, *uly, 18, 17);

            let can_up = quote
                .as_ref()
                .is_some_and(|quote| quote.can_increase(self.gold));
            let can_down = quote.as_ref().is_some_and(UpgradeQuote::can_decrease);

            painted += draw_upgrade_arrow(
                frame,
                &palette,
                menu_assets.left.as_ref(),
                menu_assets.left_disabled.as_ref(),
                left_rect,
                can_down,
            );
            painted += draw_upgrade_arrow(
                frame,
                &palette,
                menu_assets.right.as_ref(),
                menu_assets.right_disabled.as_ref(),
                right_rect,
                can_up,
            );

            // `ReportStats_DrawNumber(&buffer_text, cost, 24, ...)`: the number is
            // right-aligned at `cost_background.ulx + 24`, row offset 5; the
            // `I_GOLD` icon is at `+25`, row offset 3. A cost of 0 or one at or
            // above the limit draws nothing — the arrow is disabled instead.
            if let Some(quote) = quote {
                let cost = quote.cost();
                if cost > 0 && cost < UPGRADE_COST_LIMIT {
                    painted += draw_text_right(
                        frame,
                        COST.ulx + 24,
                        *uly + 5,
                        font,
                        &cost.to_string(),
                        chrome,
                    );
                    if let Some(icon) = menu_assets.gold_icon.as_ref() {
                        painted +=
                            blit_simple(frame, &palette, icon, COST.ulx + 25, *uly + 3, true);
                    }
                }
            }
        }

        // Type list (`UnitTypeSelector::Draw`): the unit icon and the singular
        // name (`ReportStats_DrawListItem`), then the selection frame.
        let white = palette.rgba(0xFF);
        let lut = team_lut(self.team);

        for row in 0..LIST_ROWS as usize {
            let index = self.page_min + row;
            let Some(unit_type) = self.unit_types.get(index).copied() else {
                break;
            };
            let y = LIST_AREA.uly + row as i32 * LIST_ROW;

            painted += draw_list_name(
                frame,
                PixelRect::new(LIST_AREA.ulx + 35, y, LIST_AREA.width - 35, LIST_ROW),
                font,
                unit_name(unit_type),
                text,
            );

            if let Some(icon) = cargo.icon(unit_type) {
                // `ReportStats_DrawListItemIcon`: stationary icons are drawn at
                // half scale (`divisor = 2`), mobile ones 1:1.
                let zoom = if unit_type.is_mobile() { 32 } else { 16 };
                painted += draw_icon(
                    frame,
                    &palette,
                    unit_type,
                    icon,
                    (LIST_AREA.ulx + 16, y + 16),
                    zoom,
                    &lut,
                );
            }

            if index == self.selected {
                painted +=
                    draw_selection(frame, white, LIST_AREA.ulx, y, LIST_AREA.width, LIST_ROW, 1);
            }
        }

        // Domain filters and the description toggle (GNW rest-state buttons).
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
            let pair = match filter {
                UpgradeFilter::Ground => menu_assets.filter_ground.as_ref(),
                UpgradeFilter::Air => menu_assets.filter_air.as_ref(),
                UpgradeFilter::Sea => menu_assets.filter_sea.as_ref(),
                UpgradeFilter::Building => menu_assets.filter_building.as_ref(),
                UpgradeFilter::Combat => menu_assets.filter_combat.as_ref(),
            };
            painted +=
                draw_filter_button(frame, pair, &palette, filter.rect(), self.filters[index]);
        }
        painted += draw_filter_button(
            frame,
            menu_assets.description.as_ref(),
            &palette,
            DESCRIPTION,
            self.description,
        );

        // Done/Help/Cancel.
        if let Some(pair) = menu_assets.done.as_ref() {
            painted += draw_image_button(
                frame,
                &palette,
                pair.image(false),
                pair.image(true),
                DONE,
                "Done",
                false,
            );
        }
        if let Some(pair) = menu_assets.cancel.as_ref() {
            painted += draw_image_button(
                frame,
                &palette,
                pair.image(false),
                pair.image(true),
                CANCEL,
                "Cancel",
                false,
            );
        }
        if let Some(pair) = menu_assets.help.as_ref() {
            painted += blit_simple(frame, &palette, pair.image(false), HELP.ulx, HELP.uly, true);
        }

        // List scroll arrows: the disabled `BLDUP__X`/`BLDDWN_X` frames at the
        // page bounds (`unittypeselector.cpp:295-305`).
        painted += draw_scroll(
            frame,
            menu_assets.scroll_up.as_ref(),
            menu_assets.scroll_up_disabled.as_ref(),
            &palette,
            SCROLL_UP,
            self.page_min > 0,
            None,
        );
        painted += draw_scroll(
            frame,
            menu_assets.scroll_down.as_ref(),
            menu_assets.scroll_down_disabled.as_ref(),
            &palette,
            SCROLL_DOWN,
            self.page_min + (LIST_ROWS as usize) < self.unit_types.len(),
            None,
        );

        // Gold bar (`LoadVerticalBar(..., VERTGOLD)`) and the treasury number in
        // `COLOR_CHROME_YELLOW` (`abstractupgrademenu.cpp:476-507`).
        let inner = GOLD_BAR.height - 25;
        let fill = if self.start_gold > 0 {
            ((i64::from(inner) * i64::from(self.gold)) / i64::from(self.start_gold))
                .clamp(0, i64::from(inner)) as i32
        } else {
            0
        };

        if let Some(bar) = cargo.bars[2].as_ref() {
            painted += draw_vertical_bar(
                frame,
                &palette,
                bar,
                GOLD_BAR.ulx,
                GOLD_BAR.uly + 25,
                GOLD_BAR.width,
                inner,
                fill,
            );
        }

        let gold_label = self.gold.to_string();
        let width = font.text_width(&gold_label);
        painted += draw_text_gnw(
            frame,
            GOLD_BAR.ulx + (GOLD_BAR.width - width) / 2,
            GOLD_BAR.uly,
            font,
            &gold_label,
            chrome,
        )
        .max(0) as u32;

        painted
    }
}

pub(crate) fn in_builder_lists(unit_type: UnitType) -> bool {
    BUILDABLE
        .iter()
        .any(|(_, units)| units.contains(&unit_type))
}

/// The singular name of a list row — `ReportStats_DrawListItem`:
/// `Text_TextBox(buffer, width, name, ulx + 35, uly, full - 35, 32, 0xA2)`.
///
/// `Text_SplitText` wraps the name to the row width, up to
/// `32 / (Text_GetHeight() + 1)` lines, and the block is vertically centered
/// (`uly += ((height + 1) - font_height * row_count) / 2`).
fn draw_list_name(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::text::GnwFont,
    name: &str,
    color: max_render::buffer::Rgba,
) -> u32 {
    let line_height = font.height() + 1;
    let max_rows = (rect.height / line_height).max(0) as usize;
    if max_rows == 0 {
        return 0;
    }

    let lines = crate::menu::wrap_gnw_text(name, rect.width);
    let rows = lines.len().min(max_rows) as i32;
    let mut y = rect.uly + ((rect.height + 1) - line_height * rows).max(0) / 2;
    let mut painted = 0;

    for line in lines.iter().take(max_rows) {
        painted += draw_text_gnw(frame, rect.ulx, y, font, line, color).max(0) as u32;
        y += line_height;
    }

    painted
}
