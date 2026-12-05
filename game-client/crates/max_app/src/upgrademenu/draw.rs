//! Upgrade window drawing: the unit list, stats, arrows and labels.
//!
//! Split from `upgrademenu` under HR-2.2; behaviour-neutral.

use super::*;

impl UpgradeMenu {
    /// Draws the screen over the frame (C++ `DrawUnitStats` + `win_draw`).
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets, state: StateRef<'_>) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }

        let Some(menu_assets) = assets.upgrade.as_ref() else {
            return 0;
        };
        let background = menu_assets.background.as_ref();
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
        let dim = palette.rgba(0x5A);

        // Title.
        painted += draw_text_gnw_centered(frame, TITLE, font, "Unit Upgrades", green).max(0) as u32;
        painted += draw_text_gnw(frame, COST.ulx - 1, 283, font, "Cost", text).max(0) as u32;
        painted += draw_text_gnw(frame, GOLD_BAR.ulx - 3, 284, font, "Gold", text).max(0) as u32;

        // Portrait 2× (C++ `GetPortrait`, FLIC not ported).
        if let Some(unit_type) = self.selected_type() {
            if let Some(sprite) = assets.sprite(unit_type) {
                if let Some(sprite_frame) = sprite.frame_for(0, 0) {
                    let colors = max_render::TeamColors::ALL
                        .get(self.team.0 as usize)
                        .copied()
                        .unwrap_or(max_render::TeamColors::Derelict);
                    let renderer = max_render::SpriteRenderer::new(
                        &assets.palette,
                        &assets.brightness,
                        max_render::ColorLut::for_team(colors),
                        max_render::FULL_BRIGHTNESS_LEVEL,
                    );
                    renderer.draw_unit_scaled(
                        frame,
                        sprite_frame,
                        None,
                        (PORTRAIT.ulx + 140, PORTRAIT.uly + 120),
                        (0, 0),
                        128,
                    );

                    // Turret/gun as a separate frame (as on the map): C++
                    // `GetPortrait()` — a big image where the vehicle already has the turret.
                    if let Some(turret) = sprite.turret_frame(0) {
                        renderer.draw_turret_scaled(
                            frame,
                            turret,
                            None,
                            (PORTRAIT.ulx + 140, PORTRAIT.uly + 120),
                            (0, 0),
                            sprite.turret_offset(0),
                            128,
                        );
                    }

                    painted += 1;
                }
            }

            painted += draw_text_gnw(
                frame,
                STATS.ulx + 2,
                STATS.uly + 2,
                font,
                unit_name(unit_type),
                green,
            )
            .max(0) as u32;

            // Attribute table (C++ `UnitStats_DrawStats`, here as text).
            let values = &self.actual[unit_type as usize];
            let labels: [(u8, &str); 13] = [
                (ATTRIB_ATTACK, "Attack"),
                (ATTRIB_ROUNDS, "Rounds"),
                (ATTRIB_RANGE, "Range"),
                (ATTRIB_AMMO, "Ammo"),
                (ATTRIB_ARMOR, "Armor"),
                (ATTRIB_HITS, "Hits"),
                (ATTRIB_SPEED, "Speed"),
                (ATTRIB_SCAN, "Scan"),
                (ATTRIB_TURNS, "Turns"),
                (ATTRIB_STORAGE, "Storage"),
                (ATTRIB_FUEL, "Fuel"),
                (ATTRIB_ATTACK_RADIUS, "Blast"),
                (ATTRIB_AGENT_ADJUST, "Agent"),
            ];
            for (row, (attribute, label)) in labels.iter().enumerate() {
                let y = STATS.uly + 16 + row as i32 * 12;
                if y + 12 > STATS.lry() {
                    break;
                }
                painted += draw_text_gnw(frame, STATS.ulx + 2, y, font, label, text).max(0) as u32;
                let value = values.get_attribute(*attribute).to_string();
                let width = font.text_width(&value);
                painted += draw_text_gnw(frame, STATS.ulx + 120 - width, y, font, &value, yellow)
                    .max(0) as u32;
            }
        }

        // Upgrade rows: arrows, price.
        for (row, (attribute, uly)) in self.controls.iter().enumerate() {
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

            if let Some(quote) = quote {
                let cost = quote.cost();
                if cost > 0 && cost < UPGRADE_COST_LIMIT {
                    if let Some(icon) = menu_assets.gold_icon.as_ref() {
                        painted += blit_simple(frame, &palette, icon, COST.ulx + 2, *uly + 4, true);
                    }
                    let label = cost.to_string();
                    let width = font.text_width(&label);
                    painted += draw_text_gnw(
                        frame,
                        COST.ulx + COST.width - width - 2,
                        *uly + 4,
                        font,
                        &label,
                        if !can_up { dim } else { yellow },
                    )
                    .max(0) as u32;
                } else if cost >= UPGRADE_COST_LIMIT {
                    painted += draw_text_gnw(frame, COST.ulx + 2, *uly + 4, font, "max", dim).max(0)
                        as u32;
                }
            }

            // Attribute label (in C++ the column already does it; here it helps
            // navigate between the table and the price rows).
            let label = match *attribute {
                ATTRIB_ATTACK => "ATK",
                ATTRIB_ROUNDS => "RND",
                ATTRIB_RANGE => "RNG",
                ATTRIB_AMMO => "AMMO",
                ATTRIB_ARMOR => "ARM",
                ATTRIB_HITS => "HITS",
                ATTRIB_SCAN => "SCAN",
                ATTRIB_SPEED => "SPD",
                _ => "",
            };
            painted +=
                draw_text_gnw(frame, STATS.ulx + 140, *uly + 4, font, label, dim).max(0) as u32;
        }

        // Team type list.
        for row in 0..LIST_ROWS as usize {
            let index = self.page_min + row;
            let Some(unit_type) = self.unit_types.get(index).copied() else {
                break;
            };
            let y = LIST_AREA.uly + row as i32 * LIST_ROW + 8;
            let selected = index == self.selected;
            let color = if selected { green } else { text };
            let name = fit_label(unit_name(unit_type), LIST_AREA.width - 6, font);
            painted += draw_text_gnw(frame, LIST_AREA.ulx + 3, y, font, &name, color).max(0) as u32;
        }

        // Filters.
        for (filter, pair) in [
            (UpgradeFilter::Ground, menu_assets.filter_ground.as_ref()),
            (UpgradeFilter::Air, menu_assets.filter_air.as_ref()),
            (UpgradeFilter::Sea, menu_assets.filter_sea.as_ref()),
            (
                UpgradeFilter::Building,
                menu_assets.filter_building.as_ref(),
            ),
            (UpgradeFilter::Combat, menu_assets.filter_combat.as_ref()),
        ] {
            let active = self.filters[filter as usize];
            if let Some(pair) = pair {
                painted += blit_simple(
                    frame,
                    &palette,
                    pair.image(!active),
                    filter.rect().ulx,
                    filter.rect().uly,
                    true,
                );
            }
        }

        // Description button.
        if let Some(pair) = menu_assets.description.as_ref() {
            painted += blit_simple(
                frame,
                &palette,
                pair.image(!self.description),
                DESCRIPTION.ulx,
                DESCRIPTION.uly,
                true,
            );
        }

        // Done/Help/Cancel buttons.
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

        // List arrows.
        if let Some(pair) = menu_assets.scroll_up.as_ref() {
            painted += blit_simple(
                frame,
                &palette,
                pair.image(false),
                SCROLL_UP.ulx,
                SCROLL_UP.uly,
                true,
            );
        }
        if let Some(pair) = menu_assets.scroll_down.as_ref() {
            painted += blit_simple(
                frame,
                &palette,
                pair.image(false),
                SCROLL_DOWN.ulx,
                SCROLL_DOWN.uly,
                true,
            );
        }

        // Gold bar: C++ `LoadVerticalBar(..., VERTGOLD)`.
        let bar_top = GOLD_BAR.uly + 25;
        let bar_height = GOLD_BAR.height - 25;
        let fill = if self.start_gold > 0 {
            ((bar_height as i64 * i64::from(self.gold)) / i64::from(self.start_gold))
                .clamp(0, i64::from(bar_height)) as i32
        } else {
            0
        };
        frame.fill_rect(
            PixelRect::new(GOLD_BAR.ulx, bar_top, GOLD_BAR.width, bar_height),
            palette.rgba(0x18),
        );
        frame.fill_rect(
            PixelRect::new(
                GOLD_BAR.ulx,
                bar_top + (bar_height - fill),
                GOLD_BAR.width,
                fill,
            ),
            yellow,
        );
        painted += 1;

        let gold_label = self.gold.to_string();
        let width = font.text_width(&gold_label);
        painted += draw_text_gnw(
            frame,
            GOLD_BAR.ulx + (GOLD_BAR.width - width) / 2,
            GOLD_BAR.uly,
            font,
            &gold_label,
            yellow,
        )
        .max(0) as u32;

        if !self.status.is_empty() {
            painted += draw_text_gnw(
                frame,
                STATS.ulx + 2,
                STATS.lry() - 12,
                font,
                &fit_label(&self.status, STATS.width - 4, font),
                green,
            )
            .max(0) as u32;
        }

        painted
    }
}

/// `UPGLFT`/`UPGRGT` arrow (disabled variant `UPGLFT_X`/`UPGRGT_X`).
pub(crate) fn draw_upgrade_arrow(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: Option<&SimpleImage>,
    disabled: Option<&SimpleImage>,
    rect: PixelRect,
    enabled: bool,
) -> u32 {
    let chosen = if enabled { image } else { disabled.or(image) };
    match chosen {
        Some(chosen) => blit_simple(frame, palette, chosen, rect.ulx, rect.uly, true),
        None => 0,
    }
}

/// Clipping of a long label (like `buildmenu::fit_label`).
pub(crate) fn fit_label(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }
    let mut result = String::new();
    for character in text.chars() {
        let mut candidate = result.clone();
        candidate.push(character);
        if font.text_width(&candidate) > max_width {
            break;
        }
        result = candidate;
    }
    result
}

pub(crate) fn in_builder_lists(unit_type: UnitType) -> bool {
    BUILDABLE
        .iter()
        .any(|(_, units)| units.contains(&unit_type))
}
