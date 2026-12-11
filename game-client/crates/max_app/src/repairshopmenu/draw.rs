//! Repair shop drawing: the slots, their buttons and the material stock.
//!
//! Split from `repairshopmenu` under HR-2.2; behaviour-neutral.

use super::*;
use max_core::victory::cargo_type_of;
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw_centered, draw_text_gnw_centered_shadowed, GnwFontId};

use crate::menu::{blit_simple, draw_big_image};
use crate::panels::{
    cargo_stat_icon, draw_report_stat_row, StatIcon, StatIcons, StatLabel, StatRow, UiPalette,
};

impl RepairShopMenu {
    /// `RepairShopMenu::Draw`: the background, the visible slots and the buttons.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: Option<&RepairShopAssets>,
        palette: &UiPalette,
        state: StateRef<'_>,
        icons: &StatIcons,
    ) -> u32 {
        let Some(assets) = assets else {
            return 0;
        };
        let Some(background) = assets.background(self.is_hangar) else {
            return 0;
        };

        let mut painted = draw_big_image(frame, background);
        let font = GnwFontId::Font5.font();

        for slot in 0..self.slots_per_screen {
            let image = self.slot_image_rect(slot);

            // `RepairShopMenu::RepairShopMenu` (`:412-415`) blits `E_DOCK` behind
            // every slot of a DOCK, before the slot background is captured; an
            // empty slot therefore shows the dock frame and a stored ship its
            // armory portrait over it (`:243-251`).
            if self.is_dock {
                if let Some(dock) = assets.dock_frame.as_ref() {
                    painted += draw_big_picture(frame, dock, (image.ulx, image.uly), image);
                }
            }

            let Some(id) = self.visible_unit(slot) else {
                continue;
            };
            let Some(unit) = state.unit(id) else {
                continue;
            };
            let stats = self.slot_stats_rect(slot);

            // `RepairShopSlot::Draw` (`repairshopmenu.cpp:236-251`): the armory
            // portrait `A_*`, taken at the slot's top-left corner. Aircraft are
            // 200×128, land/sea units 128×128 — exactly the slot picture size, so
            // no scaling is needed. C++ indexes the picture through the window
            // palette; the port draws big images with their own palette, which for
            // `A_*` is the `DEPOTFRM`/`HANGRFRM` one. A type without `A_*` is a
            // building (`INVALID_ID` for all non-holdable types), never a slot unit.
            if let Some(picture) = assets.armory_portrait(unit.unit_type) {
                painted += draw_big_picture(frame, picture, (image.ulx, image.uly), image);
            }

            // `RepairShopSlot::Draw` writes the display name into the picture area
            // (`Text_TextBox(..., 10, 3, width - 20, height - 6, GNW_TEXT_OUTLINE)`);
            // the C++ text is `unit->GetDisplayName()` (`repairshopmenu.cpp:253`).
            let name = crate::unit_names::unit_display_name(unit);
            let name_rect = PixelRect::new(image.ulx + 10, image.uly + 4, image.width - 20, 12);
            painted += draw_text_gnw_centered(
                frame,
                name_rect,
                font,
                &name,
                palette.rgba(crate::panels::GREEN),
            )
            .max(0) as u32;

            // `RepairShopSlot::DrawStats` (`repairshopmenu.cpp:290-329`): the
            // `ReportStats_DrawRow` primitive into the two halves of the stats box —
            // hits in the upper half (with the `0x3C` rule under it), ammo of an
            // armed unit or the cargo of the player's own storage unit in the lower
            // one. The cargo row keeps the player-team guard of the oracle
            // (`GameManager_PlayerTeam == client->team`, `:313`).
            let hits_base = unit.base_values.get_attribute(ATTRIB_HITS);
            let hits = StatRow {
                label: StatLabel::Hits,
                icon: StatIcon::Hits,
                current: i32::from(unit.hits),
                base: hits_base,
                factor: 4,
            };

            painted += draw_report_stat_row(
                frame,
                PixelRect::new(stats.ulx, stats.uly, stats.width, stats.height / 2),
                &hits,
                true,
                palette,
                icons,
            );

            let lower = PixelRect::new(
                stats.ulx,
                stats.uly + stats.height / 2,
                stats.width,
                stats.height / 2,
            );
            let ammo_base = unit.base_values.get_attribute(ATTRIB_AMMO);
            let storage_base = unit.base_values.get_attribute(ATTRIB_STORAGE);

            if ammo_base > 0 {
                let ammo = StatRow {
                    label: StatLabel::Ammo,
                    icon: StatIcon::Ammo,
                    current: i32::from(unit.ammo),
                    base: ammo_base,
                    factor: 1,
                };

                painted += draw_report_stat_row(frame, lower, &ammo, false, palette, icons);
            } else if unit.team == state.player_team() && storage_base > 0 {
                let cargo = StatRow {
                    label: StatLabel::Cargo,
                    icon: cargo_stat_icon(cargo_type_of(unit.unit_type)),
                    current: i32::from(unit.storage),
                    base: storage_base,
                    factor: 10,
                };

                painted += draw_report_stat_row(frame, lower, &cargo, false, palette, icons);
            }

            // `RepairShopSlot::UpdateButtons` (`:331-361`): the button keeps its
            // `SetCaption` label; enabled draws the up picture, disabled the
            // `CopyUpDisabled(DPTBAYDN)` one (`repairshopmenu.cpp:166-196`).
            painted += draw_slot_button(
                frame,
                assets.activate.as_ref(),
                palette,
                self.activate_rect(slot),
                CAPTION_ACTIVATE,
                activate_viable(unit),
            );

            if self.is_shop {
                painted += draw_slot_button(
                    frame,
                    assets.activate.as_ref(),
                    palette,
                    self.reload_rect(slot),
                    CAPTION_RELOAD,
                    self.is_reload_viable(state, id),
                );
                painted += draw_slot_button(
                    frame,
                    assets.activate.as_ref(),
                    palette,
                    self.repair_rect(slot),
                    CAPTION_REPAIR,
                    self.is_repair_viable(state, id),
                );
                painted += draw_slot_button(
                    frame,
                    assets.activate.as_ref(),
                    palette,
                    self.upgrade_rect(slot),
                    CAPTION_UPGRADE,
                    self.is_upgrade_viable(state, id),
                );
            }
        }

        // The material stock of the shop complex and the `… All` column
        // (`repairshopmenu.cpp:474-524`, `:1065-1103`): only a stationary repair
        // shop owns raw materials; a transport has neither the bar nor the column.
        if self.is_shop {
            let materials = self.complex_raw(state);

            painted += crate::mobilize::draw_wrapped(
                frame,
                RAW_LABEL_RECT,
                font,
                CAPTION_MATERIAL_IN_COMPLEX,
                palette.rgba(crate::panels::TEXT),
                2,
            );
            painted += draw_text_gnw_centered(
                frame,
                RAW_VALUE_RECT,
                font,
                &materials.to_string(),
                palette.rgba(crate::panels::TEXT),
            )
            .max(0) as u32;

            if let Some(bar) = assets.raw_bar.as_ref() {
                let fill = if self.raw_in_complex > 0 {
                    materials * RAW_BAR_RECT.height / self.raw_in_complex
                } else {
                    0
                };

                painted += crate::mobilize::draw_vertical_bar(
                    frame,
                    palette,
                    bar,
                    RAW_BAR_RECT.ulx,
                    RAW_BAR_RECT.uly,
                    RAW_BAR_RECT.width,
                    RAW_BAR_RECT.height,
                    fill,
                );
            }

            painted += draw_all_button(
                frame,
                assets.done.as_ref(),
                palette,
                RELOAD_ALL_RECT,
                CAPTION_RELOAD_ALL,
                self.any_reload_viable(state),
            );
            painted += draw_all_button(
                frame,
                assets.done.as_ref(),
                palette,
                REPAIR_ALL_RECT,
                CAPTION_REPAIR_ALL,
                self.any_repair_viable(state),
            );
            painted += draw_all_button(
                frame,
                assets.done.as_ref(),
                palette,
                UPGRADE_ALL_RECT,
                CAPTION_UPGRADE_ALL,
                self.any_upgrade_viable(state),
            );
        }

        if let Some(pair) = assets.page_up.as_ref() {
            let image = if self.can_page_up() {
                pair.image(false)
            } else {
                assets
                    .page_up_disabled
                    .as_ref()
                    .unwrap_or(pair.image(false))
            };
            painted += blit_simple(
                frame,
                palette,
                image,
                PAGE_UP_RECT.ulx,
                PAGE_UP_RECT.uly,
                true,
            );
        }

        if let Some(pair) = assets.page_down.as_ref() {
            let image = if self.can_page_down() {
                pair.image(false)
            } else {
                assets
                    .page_down_disabled
                    .as_ref()
                    .unwrap_or(pair.image(false))
            };
            painted += blit_simple(
                frame,
                palette,
                image,
                PAGE_DOWN_RECT.ulx,
                PAGE_DOWN_RECT.uly,
                true,
            );
        }

        if let Some(pair) = assets.done.as_ref() {
            // `Done` is a `DPTMNUUP/DN` button captioned in `GNW_TEXT_FONT_5`
            // (`Text_SetFont(GNW_TEXT_FONT_5)`, `repairshopmenu.cpp:438`), so it is
            // drawn by the same helper as the `… All` column.
            painted += draw_all_button(frame, Some(pair), palette, DONE_RECT, CAPTION_DONE, true);
        }

        if let Some(pair) = assets.help.as_ref() {
            painted += blit_simple(
                frame,
                palette,
                pair.image(false),
                HELP_RECT.ulx,
                HELP_RECT.uly,
                true,
            );
        }

        painted
    }
}

/// A slot button: the `DPTBAYUP/DN` picture in the enabled/disabled state
/// (`CopyUpDisabled(DPTBAYDN)`, `repairshopmenu.cpp:166-196`) and its
/// `GNW_TEXT_FONT_5` caption (`Text_SetFont(GNW_TEXT_FONT_5)` before `SetCaption`,
/// `:161-163`).
fn draw_slot_button(
    frame: &mut RgbaBuffer,
    pair: Option<&MenuButtonPair>,
    palette: &UiPalette,
    rect: PixelRect,
    caption: &str,
    enabled: bool,
) -> u32 {
    let Some(pair) = pair else {
        return 0;
    };
    let image = if enabled {
        pair.image(false)
    } else {
        pair.image(true)
    };
    let mut painted = blit_simple(frame, palette, image, rect.ulx, rect.uly, true);

    painted += draw_text_gnw_centered(
        frame,
        rect,
        GnwFontId::Font5.font(),
        caption,
        palette.rgba(crate::panels::TEXT),
    )
    .max(0) as u32;

    painted
}

/// A `… All` button (`DPTMNUUP/DN`, 90×23): enabled when at least one stored unit
/// is viable (`UpdateButtons`, `:1058-1062`), caption in `Fonts_GoldColor` and
/// `GNW_TEXT_FONT_5` (`Text_SetFont(GNW_TEXT_FONT_5)`, `:438`), like `Done`.
fn draw_all_button(
    frame: &mut RgbaBuffer,
    pair: Option<&MenuButtonPair>,
    palette: &UiPalette,
    rect: PixelRect,
    caption: &str,
    enabled: bool,
) -> u32 {
    let Some(pair) = pair else {
        return 0;
    };
    // `Button::Run`: the pressed picture (`DPTMNUDN`) and the
    // `Fonts_DarkOrageColor` label while the pointer is held; a disabled button
    // always shows the down picture (`CopyUpDisabled(DPTMNUDN)`).
    let pressed = enabled && crate::press::pressed(rect);
    let image = if enabled && !pressed {
        pair.image(false)
    } else {
        pair.image(true)
    };
    let mut painted = blit_simple(frame, palette, image, rect.ulx, rect.uly, true);
    let (base, outline, shadow) = if pressed {
        (5u8, 56u8, 199u8)
    } else {
        crate::setup::GOLD
    };

    painted += draw_text_gnw_centered_shadowed(
        frame,
        rect,
        GnwFontId::Font5.font(),
        caption,
        palette.rgba(base),
        palette.rgba(outline),
        palette.rgba(shadow),
    )
    .max(0) as u32;

    painted
}

/// Copies a big image with its own palette at `origin`, clipped by `clip`.
///
/// The `RepairShopMenu` backgrounds (`DEPOTFRM`/`HANGRFRM`) are decoded with their
/// own palettes too ([`crate::menu::draw_big_image`]); the `A_*` armory portraits
/// share the depot palette, so the slot picture stays consistent with the window.
fn draw_big_picture(
    frame: &mut RgbaBuffer,
    image: &BigImage,
    origin: (i32, i32),
    clip: PixelRect,
) -> u32 {
    let mut painted = 0;

    for y in 0..image.height as u32 {
        for x in 0..image.width as u32 {
            let px = origin.0 + x as i32;
            let py = origin.1 + y as i32;

            if !clip.contains(px, py) {
                continue;
            }

            let Some(index) = image.pixel(x, y) else {
                continue;
            };

            if frame.set(px, py, Rgba::from_rgb(image.color(index))) {
                painted += 1;
            }
        }
    }

    painted
}
