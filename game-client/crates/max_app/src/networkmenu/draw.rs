//! Drawing of the Multiplayer Setup Menu (`MULTGAME`, `networkmenu.cpp`).
//!
//! Split from `networkmenu` under HR-2.2; behaviour-neutral.

use std::path::Path;

use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, GnwFontId};

use super::*;
use crate::menu::{
    blit_simple, blit_simple_anchored, clean_status, draw_big_image, draw_image_button,
    truncate_to_width, MenuAssets, GREEN, TEXT,
};
use crate::panels::UiPalette;

/// The chat message bar is `COLOR_GREEN` (`menu_draw_menu_title(..., 0x2)`).
const CHAT_MESSAGE_COLOR: u8 = GREEN;

/// Draws the whole screen of `form`.
///
/// `world_dir` is the `.WRL` directory for the planet minimap; when it is `None` or
/// the map is missing the minimap area keeps the `MULTGAME` background.
pub fn draw_network_menu(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    form: &NetworkMenuForm,
    world_dir: Option<&Path>,
    status: &str,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_big_image(frame, menu.join_background());

    painted += draw_player_panel(frame, menu, form);

    if form.shows_party() {
        painted += draw_party(frame, menu, form, world_dir);
    } else {
        painted += draw_host_list(frame, palette, form);
    }

    painted += draw_bottom_row(frame, menu, form);

    // The status line is Rust-client chrome (`networkmenu.cpp` has no such row), so it
    // is drawn only with the explicit `--debug-text` switch.
    let status = if form.status.is_empty() {
        status
    } else {
        form.status.as_str()
    };
    let status = crate::debug_text::status(status);

    if !status.is_empty() {
        let text = truncate_to_width(&clean_status(status), STATUS.width, GnwFontId::Font5.font());

        draw_text_gnw(
            frame,
            STATUS.ulx,
            STATUS.uly,
            GnwFontId::Font5.font(),
            &text,
            palette.rgba(GREEN),
        );
    }

    painted
}

/// `NetworkMenu::InitPlayerPanel` (`networkmenu.cpp:630-648`): the name label, the name
/// field and the clan emblem.
fn draw_player_panel(frame: &mut RgbaBuffer, menu: &MenuAssets, form: &NetworkMenuForm) -> u32 {
    let palette = &menu.palette;
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    draw_aligned(
        frame,
        NAME_LABEL,
        font,
        NAME_LABEL_TEXT,
        palette.rgba(TEXT),
        false,
    );

    let name = form.name_text();
    let mut text = name.to_string();

    if form.field == Some(NetworkField::Name) {
        text.push('_');
    }
    painted += draw_aligned(
        frame,
        NAME_FIELD,
        font,
        &truncate_to_width(&text, NAME_FIELD.width, font),
        palette.rgba(TEXT),
        true,
    ) as u32;

    if let Some(pair) = &menu.clan_button {
        painted += blit_simple(
            frame,
            palette,
            pair.image(false),
            CLAN_BUTTON.ulx,
            CLAN_BUTTON.uly,
            true,
        );
    }

    // `Button::Copy(CLNnLOGO, 41, 40)` (`networkmenu.cpp:226`): the emblem is anchored
    // inside the button, the picture shifts by its own `ulx/uly`.
    if let Some(logo) = menu
        .clan_logos
        .get(usize::from(form.clan))
        .and_then(Option::as_ref)
    {
        painted += blit_simple_anchored(
            frame,
            palette,
            logo,
            CLAN_BUTTON.ulx + CLAN_LOGO_ANCHOR.0,
            CLAN_BUTTON.uly + CLAN_LOGO_ANCHOR.1,
            true,
        );
    }

    painted
}

/// The party view: the settings window, the party buttons, the jars and the chat.
fn draw_party(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    form: &NetworkMenuForm,
    world_dir: Option<&Path>,
) -> u32 {
    let palette = &menu.palette;
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    // `DrawTextWindow` (`networkmenu.cpp:1026-1106`): 10 px lines inside (359,28) 209×160.
    for (index, line) in form.settings_lines().iter().enumerate() {
        let y = TEXT_WINDOW.uly
            + index as i32 * TEXT_LINE_HEIGHT
            + (TEXT_LINE_HEIGHT - font.height()).max(0) / 2;
        let text = truncate_to_width(line, TEXT_WINDOW.width - TEXT_LINE_INSET, font);
        let x = if index == 0 {
            TEXT_WINDOW.ulx
                + TEXT_LINE_INSET
                + (TEXT_WINDOW.width - TEXT_LINE_INSET - font.text_width(&text)).max(0) / 2
        } else {
            TEXT_WINDOW.ulx + TEXT_LINE_INSET
        };

        draw_text_gnw(frame, x, y, font, &text, palette.rgba(GREEN));
    }

    if form.mode == NetworkMenuMode::Host {
        painted += draw_small_button(frame, menu, MAP_BUTTON, MAP_LABEL);
        painted += draw_small_button(frame, menu, LOAD_BUTTON, LOAD_LABEL);
        painted += draw_small_button(frame, menu, SCENARIO_BUTTON, SCENARIOS_LABEL);
    }

    // The planet minimap (`Menu_LoadPlanetMinimap`, `networkmenu.cpp:601-611`).
    if let Some(dir) = world_dir {
        if let Some(minimap) =
            crate::setup::load_minimap(dir, usize::from(form.planet() as u8), palette)
        {
            painted += crate::setup::blit_minimap(frame, MINIMAP, &minimap);
        }
    }

    painted += draw_jars(frame, menu, form);
    painted += draw_chat(frame, menu, form);

    painted
}

/// `NetworkMenu::DrawJars` (`networkmenu.cpp:1108-1177`).
fn draw_jars(frame: &mut RgbaBuffer, menu: &MenuAssets, form: &NetworkMenuForm) -> u32 {
    let palette = &menu.palette;
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    for slot in 0..TEAM_SLOTS {
        let jar = JARS[slot];
        let pair = menu.team_kind_buttons[team_kind_index(form.slot_kind(slot))].as_ref();

        if let Some(pair) = pair {
            // An occupied jar is drawn pressed (`SetRestState(true)`), so its `*D`
            // picture carries the occupant type: human or computer.
            let down = form.slots[slot].occupied();

            painted += blit_simple(frame, palette, pair.image(down), jar.ulx, jar.uly, true);
        }

        let seat = &form.slots[slot];
        let caption = &seat.name;
        // The packet-35 READY flag (`team_jar_in_use[i]`) has no oracle caption,
        // but the gate needs it visible: a ready jar carries a green `READY` tag
        // in its name strip (`JAR_CAPTIONS`), a seated jar without the flag —
        // nothing yet.
        let ready = seat.occupied() && seat.ready;

        if !caption.is_empty() || ready {
            let caption_rect = JAR_CAPTIONS[slot];
            let tag = if ready { "READY" } else { "" };
            let tag_width = font.text_width(tag);
            // The name keeps the full caption width; the green tag goes to the
            // right edge only when the two fit together. A name that would be
            // truncated by the tag keeps its caption, and the roster block of the
            // settings window still carries the READY state.
            let text = truncate_to_width(caption, caption_rect.width, font);
            let tag_fits = ready && font.text_width(&text) + tag_width + 2 <= caption_rect.width;
            let y = caption_rect.uly + (caption_rect.height - font.height()).max(0) / 2;

            draw_text_gnw(frame, caption_rect.ulx, y, font, &text, palette.rgba(TEXT));

            if tag_fits {
                draw_text_gnw(
                    frame,
                    caption_rect.ulx + caption_rect.width - tag_width,
                    y,
                    font,
                    tag,
                    palette.rgba(GREEN),
                );
            }
        }
    }

    painted
}

/// `NetworkMenu::DrawJars` chat part (`networkmenu.cpp:1163-1176`).
fn draw_chat(frame: &mut RgbaBuffer, menu: &MenuAssets, form: &NetworkMenuForm) -> u32 {
    let palette = &menu.palette;
    let font = GnwFontId::Font5.font();
    let mut painted = draw_small_button(frame, menu, CHAT_BUTTON, CHAT_LABEL_TEXT);

    // `Messages:` above the message bar (`Text_TextBox(..., 28, 403, 106, 25, true)`,
    // `GNW_TEXT_FONT_1`).
    draw_aligned(
        frame,
        CHAT_LABEL,
        GnwFontId::Font1.font(),
        MESSAGES_TEXT,
        palette.rgba(TEXT),
        true,
    );

    let mut input = form.chat_text().to_string();

    if form.field == Some(NetworkField::Chat) {
        input.push('_');
    }
    painted += draw_aligned(
        frame,
        CHAT_INPUT,
        font,
        &truncate_to_width(&input, CHAT_INPUT.width, font),
        palette.rgba(TEXT),
        true,
    ) as u32;

    draw_text_gnw(
        frame,
        CHAT_MESSAGE.ulx,
        CHAT_MESSAGE.uly + (CHAT_MESSAGE.height - font.height()).max(0) / 2,
        font,
        &truncate_to_width(&form.chat_message, CHAT_MESSAGE.width, font),
        palette.rgba(CHAT_MESSAGE_COLOR),
    );

    painted
}

/// `NetworkMenu::DrawJoinScreen` (`networkmenu.cpp:1179-1213`): up to eight host rows
/// with `COLOR_GREEN` separators, or the "searching" placeholder.
fn draw_host_list(frame: &mut RgbaBuffer, palette: &UiPalette, form: &NetworkMenuForm) -> u32 {
    let font = GnwFontId::Font5.font();
    let mut painted = 0;

    if form.hosts.is_empty() {
        draw_aligned(
            frame,
            TEXT_WINDOW,
            font,
            SEARCHING_FOR_HOSTS,
            palette.rgba(TEXT),
            true,
        );

        return painted;
    }

    for row in 0..MAX_HOSTS_PER_PAGE.min(form.hosts.len()) {
        let host = &form.hosts[row];
        let top = TEXT_WINDOW.uly + row as i32 * HOST_ROW_HEIGHT;
        let y = top + (HOST_ROW_HEIGHT - font.height()).max(0) / 2;
        let lock = if host.locked { " *" } else { "" };
        let line = format!(
            "{}  [{}/{}]{}",
            host.name, host.players, host.min_players, lock
        );
        let text = truncate_to_width(&line, TEXT_WINDOW.width - TEXT_LINE_INSET, font);

        draw_text_gnw(
            frame,
            TEXT_WINDOW.ulx + TEXT_LINE_INSET,
            y,
            font,
            &text,
            palette.rgba(GREEN),
        );

        // `draw_line(..., COLOR_GREEN)` under every row but the last.
        if row + 1 < MAX_HOSTS_PER_PAGE && row + 1 < form.hosts.len() {
            let line_y = top + HOST_ROW_HEIGHT - 1;

            for x in TEXT_WINDOW.ulx..TEXT_WINDOW.ulx + TEXT_WINDOW.width {
                frame.set(x, line_y, palette.rgba(GREEN));
            }
            painted += u32::try_from(TEXT_WINDOW.width).unwrap_or(0);
        }
    }

    painted
}

/// The bottom row: `Options`, `Cancel`, `?` and the mode's action button.
///
/// `Start`/`Ready` is drawn only while it is enabled: the original copies the
/// background under a disabled button (`Button::CopyDisabled`,
/// `networkmenu.cpp:262-265`), so a disabled action button is invisible.
fn draw_bottom_row(frame: &mut RgbaBuffer, menu: &MenuAssets, form: &NetworkMenuForm) -> u32 {
    let mut painted = 0;

    painted += draw_bottom_button(frame, menu, OPTIONS_BUTTON, OPTIONS_LABEL, 3);
    painted += draw_bottom_button(frame, menu, CANCEL_BUTTON, CANCEL_LABEL, 4);
    painted += draw_bottom_button(frame, menu, HELP_BUTTON, HELP_LABEL, 5);

    match form.mode {
        NetworkMenuMode::Host if form.start_enabled() => {
            painted += draw_bottom_button(frame, menu, READY_OR_START, START_LABEL, 6);
        }
        NetworkMenuMode::Join if form.ready_enabled() => {
            painted += draw_bottom_button(frame, menu, READY_OR_START, READY_LABEL, 6);
        }
        _ => {}
    }

    painted
}

/// `SBLNK_UP` button with a `GNW_TEXT_FONT_5` caption.
fn draw_small_button(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    rect: PixelRect,
    label: &str,
) -> u32 {
    let mut painted = 0;
    let pair = &menu.small_blank;

    painted += blit_simple(
        frame,
        &menu.palette,
        pair.image(false),
        rect.ulx,
        rect.uly,
        true,
    );

    painted += draw_caption(frame, &menu.palette, rect, GnwFontId::Font5.font(), label) as u32;

    painted
}

/// `MNUBTNnU` bottom-row button (resource number 3..6) with a `GNW_TEXT_FONT_1` caption.
fn draw_bottom_button(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    rect: PixelRect,
    label: &str,
    resource: usize,
) -> u32 {
    let Some(pair) = menu.mnubtn_pair(resource) else {
        return draw_caption(frame, &menu.palette, rect, GnwFontId::Font1.font(), label) as u32;
    };

    draw_image_button(
        frame,
        &menu.palette,
        pair.image(false),
        pair.image(true),
        rect,
        label,
        false,
    )
}

/// Centered button caption (`Button::SetCaption` colours live in
/// [`draw_image_button`]; these are the plain plates without a text shadow).
fn draw_caption(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    rect: PixelRect,
    font: &max_render::GnwFont,
    label: &str,
) -> i32 {
    if label.is_empty() {
        return 0;
    }

    let width = font.text_width(label);
    let x = rect.ulx + (rect.width - width).max(0) / 2;
    let y = rect.uly + (rect.height - font.height()).max(0) / 2;

    draw_text_gnw(frame, x, y, font, label, palette.rgba(TEXT))
}

/// `Text_TextBox` in a rectangle: `horizontal` — centered, otherwise left-aligned;
/// the text is always vertically centered.
fn draw_aligned(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::GnwFont,
    text: &str,
    color: Rgba,
    horizontal: bool,
) -> i32 {
    if text.is_empty() {
        return 0;
    }

    let width = font.text_width(text);
    let x = if horizontal {
        rect.ulx + (rect.width - width).max(0) / 2
    } else {
        rect.ulx
    };
    let y = rect.uly + (rect.height - font.height()).max(0) / 2;

    draw_text_gnw(frame, x, y, font, text, color)
}

/// Index of the `CH_*` picture pair of a jar type (`menu.team_kind_buttons` order:
/// human, computer, closed).
pub const fn team_kind_index(kind: TeamSlotKind) -> usize {
    match kind {
        TeamSlotKind::Player | TeamSlotKind::Remote => 0,
        TeamSlotKind::Computer => 1,
        TeamSlotKind::Closed => 2,
    }
}
