//! Save/load drawing: slot plates, buttons and the page layout.
//!
//! Split from `saveload` under HR-2.2; behaviour-neutral.

use super::*;

impl SaveLoadMenu {
    /// Draws the window over the frame.
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets) -> u32 {
        if frame.width() != SCREEN_WIDTH as u32 || frame.height() != SCREEN_HEIGHT as u32 {
            return 0;
        }

        // The frame under the window is black: in C++ the transparent pixels of `LOADPIC`
        // show the game, but it is simpler (and more stable for golden frames) to fill black.
        frame.fill_rect(
            PixelRect::new(0, 0, SCREEN_WIDTH, SCREEN_HEIGHT),
            max_render::buffer::Rgba::rgb(0, 0, 0),
        );

        let menu_assets = assets.save_load.as_ref();
        let background = menu_assets.and_then(|menu| menu.background.as_ref());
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
        let font5 = GnwFontId::Font5.font();
        let font1 = GnwFontId::Font1.font();
        let font2 = GnwFontId::Font2.font();
        let green = palette.rgba(crate::setup::GREEN);
        let red = palette.rgba(0x01);
        let white = palette.rgba(0xFF);
        let yellow = palette.rgba(crate::setup::YELLOW.0);

        // Title — `Text_TextBox(window->buffer, …, 229, 5, 181, 21, COLOR_GREEN,
        // true)` (`saveloadmenu.cpp:174-175`): FONT5, horizontally centered in
        // 181 px, top at y = 5 (the buffer overload does not center vertically,
        // `text.cpp:700-743`).
        painted += draw_slot_title(frame, TITLE, font5, self.mode.title(), green);

        // Ten slots (`FILE1_UP`…`FILE10UP`), two columns of five rows.
        for index in 0..self.slots.len() {
            let rect = slot_rect(index);
            let slot = &self.slots[index];
            let selected = self.selected == Some(index);
            let pair = menu_assets.and_then(|menu| menu.slot_pair(index));

            match pair {
                Some(pair) => {
                    crate::menu::blit_simple(
                        frame,
                        &palette,
                        pair.image(selected),
                        rect.ulx,
                        rect.uly,
                        false,
                    );
                    painted += 1;
                }
                None => {
                    frame.fill_rect(rect, palette.rgba(0x18));
                    frame.fill_rect(
                        PixelRect::new(rect.ulx, rect.uly, rect.width, 1),
                        palette.rgba(0x5A),
                    );
                    painted += 1;
                }
            }

            // `FNAME_UP/DN` (40,16) and `FTYPE_UP/DN` (145,16) — the plates the
            // C++ blits into the slot picture (`SaveLoadMenu_DrawSaveSlotResource`,
            // `saveloadmenu.cpp:122-152`).
            if let Some(menu) = menu_assets {
                for (plate, offset) in [
                    (menu.name_plate.as_ref(), SLOT_NAME_PLATE),
                    (menu.type_plate.as_ref(), SLOT_TYPE_PLATE),
                ] {
                    if let Some(plate) = plate {
                        crate::menu::blit_simple(
                            frame,
                            &palette,
                            plate.image(selected),
                            rect.ulx + offset.ulx,
                            rect.uly + offset.uly,
                            false,
                        );
                        painted += 1;
                    }
                }
            }

            // Slot number — `Text_TextBox(..., 0, 0, 40, 70, true, true,
            // FontColor(165,177,199))` (`saveloadmenu.cpp:216-224`): FONT1,
            // centered in the whole 40×70 box, down `FontColor(5,58,199)`.
            let number_colors = if selected {
                (0x05, 0x3A, 0xC7)
            } else {
                (0xA5, 0xB1, 0xC7)
            };
            painted += draw_slot_number(
                frame,
                &palette,
                rect,
                font1,
                &slot.slot.to_string(),
                number_colors,
            );

            // Top line: `file_name` (`FNAME_*`) and the save type (`FTYPE_*`).
            // The up picture of an empty slot is blank; the down picture always
            // carries `file_name` and the category title (`SaveSlot::DrawSaveSlot`,
            // `saveloadmenu.cpp:714-732`).
            if selected || slot.in_use {
                let name = fit_label(&slot.file_name, SLOT_NAME_PLATE.width - 10, font5);
                painted += draw_plate_text(frame, rect, SLOT_NAME_PLATE, font5, &name, green);
                let title = save_type_title(self.category, slot.in_use);
                let title = fit_label(title, SLOT_TYPE_PLATE.width - 10, font2);
                painted += draw_plate_text(frame, rect, SLOT_TYPE_PLATE, font2, &title, green);
            }

            // Lower line: the editable save description (`TextEdit` at slot-local
            // 45,42, FONT5). White while the field is open, red otherwise
            // (`textedit.cpp:141-160`).
            let description = if selected {
                self.name.as_str()
            } else {
                slot.preview
                    .as_ref()
                    .map(|preview| preview.save_name.as_str())
                    .unwrap_or("")
            };

            if !description.is_empty() {
                let description = fit_label(description, SLOT_NAME_EDIT.width, font5);
                let color = if selected && self.editing { white } else { red };
                painted += draw_text_gnw(
                    frame,
                    rect.ulx + SLOT_NAME_EDIT.ulx,
                    rect.uly + SLOT_NAME_EDIT.uly,
                    font5,
                    &description,
                    color,
                )
                .max(0) as u32;
            }
        }

        // Buttons in C++ order (`saveloadmenu.cpp:248-267`): pages at 33/63;
        // `Save` (`MNUBTN2U`, 132) and `Quit` (`MNUBTN3U`, 243) in save mode;
        // `Return`/`Cancel` (`MNUBTN4U`, 354), `?` (`MNUBTN5U`, 465) and
        // `Load` (`MNUBTN6U`, 514).
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.page_up.as_ref()),
            PAGE_UP,
            "",
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.page_down.as_ref()),
            PAGE_DOWN,
            "",
            None,
            false,
        );
        if self.mode == SaveLoadMode::Save {
            painted += draw_button(
                frame,
                &palette,
                menu_assets.and_then(|menu| menu.save.as_ref()),
                SAVE_BUTTON,
                "Save",
                None,
                false,
            );
            painted += draw_button(
                frame,
                &palette,
                menu_assets.and_then(|menu| menu.quit.as_ref()),
                QUIT_BUTTON,
                "Quit",
                None,
                false,
            );
        }
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.cancel.as_ref()),
            CANCEL_BUTTON,
            if self.mode == SaveLoadMode::Save {
                "Return"
            } else {
                "Cancel"
            },
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.help.as_ref()),
            HELP_BUTTON,
            "?",
            None,
            false,
        );
        painted += draw_button(
            frame,
            &palette,
            menu_assets.and_then(|menu| menu.load.as_ref()),
            LOAD_BUTTON,
            "Load",
            None,
            false,
        );

        // Port-only diagnostic line for a failed write/read; the original window
        // has no status line, so nothing is drawn on a normal frame.
        if !self.status.is_empty() {
            painted += draw_text_gnw(
                frame,
                STATUS.ulx,
                STATUS.uly,
                font5,
                &clean_status(&self.status),
                yellow,
            )
            .max(0) as u32;
        }

        painted
    }
}

/// Save type title shown in a slot — `SaveLoadMenu_SaveTypeTitles` indexed by
/// `save_file_type` (`saveloadmenu.cpp:53-55`, `:714-732`).
///
/// For an existing file the index is the save file category
/// (`SaveLoad_GetSaveFileCategory`, `saveload.cpp:1741-1784`): custom/training/
/// campaign/demo/scenario saves are all shown as `Custom`. An empty slot keeps the
/// **mission** category (`saveloadmenu.cpp:197`), so a training slot shows
/// `Learning`. `MultiPlayerScenario` resolves at runtime (network — `Multi`, with
/// human players — `Hot seat`, otherwise `Custom`); the window does not know the
/// remote flag, so the port takes the single-player `Custom` case and documents it.
pub fn save_type_title(category: MissionCategory, in_use: bool) -> &'static str {
    let index = if in_use {
        match category {
            MissionCategory::HotSeat => MissionCategory::HotSeat,
            MissionCategory::Multiplayer => MissionCategory::Multiplayer,
            MissionCategory::MultiPlayerScenario => MissionCategory::Custom,
            MissionCategory::Custom
            | MissionCategory::Training
            | MissionCategory::Campaign
            | MissionCategory::Demo
            | MissionCategory::Scenario => MissionCategory::Custom,
        }
    } else {
        category
    };

    match index {
        MissionCategory::Custom => "Custom",
        MissionCategory::Training => "Learning",
        MissionCategory::Campaign => "Campaign",
        MissionCategory::HotSeat => "Hot seat",
        MissionCategory::Multiplayer => "Multi",
        MissionCategory::Demo => "Demo",
        MissionCategory::Scenario => "Scenario",
        MissionCategory::MultiPlayerScenario => "MPS",
    }
}

/// Window title — the buffer overload of `Text_TextBox`
/// (`text.cpp:700-743`): horizontally centered in `rect`, top at `rect.uly`
/// (the caller sets `height` only for the row count, without vertical centering).
pub(crate) fn draw_slot_title(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    color: max_render::buffer::Rgba,
) -> u32 {
    let text_width = font.text_width(text) + 1;
    let spacing = (rect.width - text_width).max(0) / 2;

    draw_text_gnw(frame, rect.ulx + spacing, rect.uly, font, text, color).max(0) as u32
}

/// Slot number — `Text_TextBox(&slot_window, "%d", 0, 0, 40, 70, true, true,
/// FontColor(…))` (`saveloadmenu.cpp:216-224`): `Text_TextLine` centers the line
/// in 40×70 and post-processes the relief with the three palette indices.
pub(crate) fn draw_slot_number(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    slot: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    colors: (u8, u8, u8),
) -> u32 {
    let text_width = font.text_width(text) + 1;
    let spacing = ((SLOT_NUMBER_BOX.width - text_width) / 2).max(0);
    let y = slot.uly + ((SLOT_NUMBER_BOX.height + 1) - font.height()) / 2;

    draw_text_gnw_shadowed(
        frame,
        slot.ulx + spacing,
        y,
        font,
        text,
        palette.rgba(colors.0),
        palette.rgba(colors.1),
        palette.rgba(colors.2),
    )
    .max(0) as u32
}

/// Text over a `FNAME_*`/`FTYPE_*` plate — `SaveLoadMenu_DrawSaveSlotResource`
/// (`saveloadmenu.cpp:122-152`): centered in the plate if it is more than 5 px
/// away from the edge, otherwise 5 px in; vertically `(height - Text_GetHeight)/2`.
pub(crate) fn draw_plate_text(
    frame: &mut RgbaBuffer,
    slot: PixelRect,
    plate: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    color: max_render::buffer::Rgba,
) -> u32 {
    let offset = (plate.width - font.text_width(text)) / 2;
    let offset = if offset > 5 { offset } else { 5 };
    let y = slot.uly + plate.uly + (plate.height - font.height()) / 2;

    draw_text_gnw(frame, slot.ulx + plate.ulx + offset, y, font, text, color).max(0) as u32
}

/// Button: the C++ picture or an honest frame with a label (like `buildmenu`).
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
        return draw_image_button(
            frame,
            palette,
            pair.image(active),
            pair.image(true),
            rect,
            label,
            hovered,
        );
    }

    frame.fill_rect(rect, palette.rgba(crate::setup::TEXT));
    let mut painted = 1;
    if !label.is_empty() {
        draw_text_gnw_centered(
            frame,
            rect,
            GnwFontId::Font1.font(),
            label,
            palette.rgba(crate::setup::GREEN),
        );
        painted += 1;
    }
    painted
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
