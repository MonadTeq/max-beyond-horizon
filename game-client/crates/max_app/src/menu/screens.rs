//! Full-screen menu drawing: main, multiplayer, create form and join list.
//!
//! Split from `menu` under HR-2.2; behaviour-neutral.

use super::*;

/// Draws `Multiplayer Menu` (`menu_multiplayer_menu_loop`): `MAINPIC`, title
/// `_(f2b3)`, portrait and six buttons (`Host/Join/Hot Seat/…/Cancel`).
pub fn draw_multiplayer_menu(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_big_image(frame, &menu.mainpic);

    draw_title(frame, palette, MULTIPLAYER_TITLE, "Multiplayer Menu");
    painted += draw_menu_portrait(frame, menu);

    for button in &MULTIPLAYER_BUTTONS {
        let pair = if button.big {
            &menu.blank
        } else {
            &menu.small_blank
        };
        let hovered = mouse.is_some_and(|(x, y)| button.rect.contains(x, y));

        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            button.rect,
            button.label,
            hovered,
        );
    }

    // The status line is Rust-client chrome (`MAIN_STATUS`/`PLANET_STATUS`/
    // `JOIN_STATUS`: "the original does not have it"), so it is drawn only with
    // the explicit `--debug-text` switch.
    let status = crate::debug_text::status(status);

    if !status.is_empty() {
        let status = clean_status(status);
        draw_text_gnw(
            frame,
            MAIN_STATUS.ulx,
            MAIN_STATUS.uly,
            GnwFontId::Font5.font(),
            &status,
            palette.rgba(BLACK),
        );
    }

    painted
}

/// Copyright line of the main menu (`draw_copyright_label`,
/// `menu.cpp:1040-1059`): `"Copyright 1996 Interplay Productions. v1.04"` plus
/// the build in parentheses.
///
/// The oracle appends `"(M.A.X. Port " GAME_VERSION_STRING ")"`; the port names
/// its own build (`BRH`) and the displayed version of this client
/// ([`crate::version::DISPLAY_VERSION`], e.g. `0.1.28a`), so the line reads
/// `Copyright 1996 Interplay Productions. v1.04  (BRH v0.1.28a)`.
pub fn copyright_line() -> String {
    format!(
        "Copyright 1996 Interplay Productions. v1.04  (BRH v{})",
        crate::version::DISPLAY_VERSION
    )
}

/// Draws the main menu (`menu.cpp::main_menu`).
pub fn draw_main_menu(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_big_image(frame, &menu.mainpic);

    draw_title(frame, palette, MAIN_TITLE, "Main Menu");
    painted += draw_menu_portrait(frame, menu);

    // The owner wants the bottom line to read as relief text like the button
    // captions: `Fonts_GoldColor` through `Text_TextLine`, not the oracle's
    // solid `COLOR_BLACK` blit. The size stays `GNW_TEXT_FONT_5`.
    let (base, outline, shadow) = crate::setup::GOLD;

    draw_text_gnw_centered_shadowed(
        frame,
        COPYRIGHT,
        GnwFontId::Font5.font(),
        &copyright_line(),
        palette.rgba(base),
        palette.rgba(outline),
        palette.rgba(shadow),
    );

    for button in &MAIN_MENU_BUTTONS {
        let pair = if button.big {
            &menu.blank
        } else {
            &menu.small_blank
        };
        let hovered = mouse.is_some_and(|(x, y)| button.rect.contains(x, y));

        painted += draw_image_button(
            frame,
            palette,
            pair.image(false),
            pair.image(true),
            button.rect,
            button.label,
            hovered,
        );
    }

    // The status line is Rust-client chrome (`MAIN_STATUS`/`PLANET_STATUS`/
    // `JOIN_STATUS`: "the original does not have it"), so it is drawn only with
    // the explicit `--debug-text` switch.
    let status = crate::debug_text::status(status);

    if !status.is_empty() {
        let status = clean_status(status);
        draw_text_gnw(
            frame,
            MAIN_STATUS.ulx,
            MAIN_STATUS.uly,
            GnwFontId::Font5.font(),
            &status,
            palette.rgba(BLACK),
        );
    }

    painted
}
