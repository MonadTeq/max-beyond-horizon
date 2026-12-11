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

/// Draws the game creation/planet selection screen (`planetselectmenu.cpp` +
/// the 8×3 grid of the Rust client).
pub fn draw_create_form(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    assets: Option<&Assets>,
    form: &CreateForm,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_big_image(frame, menu.planet_background());

    draw_title(frame, palette, PLANET_TITLE, "Planet Select Menu");
    let selected_planet = planet_for_world(form.world);
    draw_title(frame, palette, PLANET_NAME, planet_name(selected_planet));

    // A big picture of the selected planet — exactly like
    // `WindowManager_LoadBigImage(SNOW_PIC + world/6, ..., ulx, uly)`:
    // `SNOW_PIC`/`CRTR_PIC`/`GREN_PIC`/`DSRT_PIC` have `ulx=26, uly=98`.
    if let Some(picture) = assets.and_then(|a| a.planet_picture(selected_planet)) {
        let picture_rect = PixelRect::new(26, 98, 128, 128);
        painted += draw_big_image_at(frame, picture, palette, (26, 98), picture_rect);
    }

    // The 8×3 grid inside the 3×2 slot area of PLANETSE.
    let name_font = GnwFontId::Font5.font();

    for index in 0..PLANET_COUNT {
        let cell = planet_cell(index as i32);
        let size = (cell.width - 6).min(cell.height - 24).max(1);
        let content_height = size + 2 + name_font.height();
        let top = cell.uly + ((cell.height - content_height) / 2).max(0);
        let image_rect = PixelRect::new(cell.ulx + (cell.width - size) / 2, top, size, size);
        let planet = crate::ui::planet_from_index(index);
        let picture = planet.and_then(|planet| assets.and_then(|a| a.planet_picture(planet)));
        let selected = form.world == index as i64;

        // Dark backing of the cell: the 8×3 grid lies on the 3×2 black slots
        // of `PLANETSE` as an even "canvas" rather than ragged pieces of the background.
        frame.fill_rect(cell, palette.rgba(BLACK));

        if let (Some(picture), Some(planet)) = (picture, planet) {
            painted += blit_big_scaled(frame, picture, image_rect, planet_picture_crop(planet));
        }

        if let Some(planet) = planet {
            let max_width = (cell.width - 2).max(1);
            let mut name = planet_name(planet).to_string();

            while name_font.text_width(&name) > max_width && name.pop().is_some() {}

            let x = cell.ulx + (cell.width - name_font.text_width(&name)).max(0) / 2;
            let y = top + size + 2;
            let color = if selected { GREEN } else { TEXT };

            draw_text_gnw(frame, x, y, name_font, &name, palette.rgba(color));
        }

        let border = if selected {
            Rgba::rgb(252, 0, 0)
        } else {
            palette.rgba(TEXT).darken(3)
        };
        draw_border(frame, cell, border, if selected { 2 } else { 1 });
    }

    // Form fields inside the PLANETSE description.
    for (field, rect) in CREATE_FIELD_RECTS {
        let focused = form.focus == field;
        let mut line = format!("{}: {}", field.label(), form.value(field));

        if focused {
            line.push('_');
        }

        let text = truncate_to_width(line.as_str(), rect.width - 4, GnwFontId::Font5.font());
        let color = if focused { GREEN } else { TEXT };

        draw_text_gnw(
            frame,
            rect.ulx + 2,
            rect.uly + (rect.height - GnwFontId::Font5.font().height()).max(0) / 2,
            GnwFontId::Font5.font(),
            &text,
            palette.rgba(color),
        );
    }

    for button in &PLANET_BUTTONS {
        let Some(pair) = menu.mnubtn_pair(button.resource) else {
            continue;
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
        draw_text_gnw_shadowed(
            frame,
            PLANET_STATUS.ulx,
            PLANET_STATUS.uly,
            GnwFontId::Font5.font(),
            &status,
            palette.rgba(GREEN),
            palette.rgba(0xA7),
            palette.rgba(0xE6),
        );
    }

    painted
}

/// Draws the game list (`networkmenu.cpp::DrawJoinScreen`).
pub fn draw_join_list(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    games: &[max_net::GameInfo],
    selected: usize,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_big_image(frame, menu.join_background());

    // List frame: a black panel with a beige outline (host rows on `MULTGAME`
    // lie on a dark window; the panel makes them readable on the light
    // part of the background too).
    frame.fill_rect(JOIN_PANEL, Rgba::BLACK);
    draw_border(frame, JOIN_PANEL, palette.rgba(TEXT), 1);
    // The title — on a black plate: on the beige part of `MULTGAME` the green
    // GNW text is almost unreadable.
    frame.fill_rect(
        PixelRect::new(
            JOIN_TITLE.ulx,
            JOIN_TITLE.uly - 2,
            JOIN_TITLE.width,
            JOIN_TITLE.height + 4,
        ),
        Rgba::BLACK,
    );
    draw_title(frame, palette, JOIN_TITLE, "JOIN GAME");

    if let Some(ref btnhide) = menu.btnhide {
        let hovered = mouse.is_some_and(|(x, y)| JOIN_HIDE.contains(x, y));
        painted += blit_simple(frame, palette, btnhide, JOIN_HIDE.ulx, JOIN_HIDE.uly, true);
        if hovered {
            // `BTNHIDE` frame highlight: the C++ resource does not use it, the behavior
            // (hide/back) is ours.
            draw_border(frame, JOIN_HIDE, palette.rgba(GREEN), 1);
        }
    }

    let scroll = join_scroll(selected);

    if games.is_empty() {
        draw_text_gnw(
            frame,
            JOIN_LIST.ulx + 5,
            JOIN_LIST.uly + 6,
            GnwFontId::Font5.font(),
            "(no games — press Options to refresh)",
            palette.rgba(TEXT),
        );
    }

    for row in 0..JOIN_VISIBLE_ROWS {
        let index = scroll + row;
        let Some(game) = games.get(index) else {
            break;
        };
        let rect = join_row_rect(row);
        let lock = if game.password_protected { " *" } else { "" };
        let line = format!(
            "{}  [{}/{}]{}",
            game.name, game.players, game.min_players, lock
        );
        let text = truncate_to_width(&line, JOIN_LIST.width - 14, GnwFontId::Font5.font());
        let y = rect.uly + (JOIN_ROW_HEIGHT - GnwFontId::Font5.font().height()).max(0) / 2;

        if index == selected {
            draw_text_gnw(
                frame,
                JOIN_LIST.ulx + 1,
                y,
                GnwFontId::Font5.font(),
                ">",
                palette.rgba(GREEN),
            );
        }

        draw_text_gnw(
            frame,
            JOIN_LIST.ulx + 6,
            y,
            GnwFontId::Font5.font(),
            &text,
            palette.rgba(GREEN),
        );

        // Row separator — `draw_line(..., COLOR_GREEN)` as in C++.
        if row + 1 < JOIN_VISIBLE_ROWS {
            let line_y = rect.uly + JOIN_ROW_HEIGHT - 1;
            for x in JOIN_LIST.ulx..JOIN_LIST.ulx + JOIN_LIST.width {
                frame.set(x, line_y, palette.rgba(GREEN));
            }
        }

        if index == selected {
            let line_y = rect.uly + JOIN_ROW_HEIGHT - 2;
            for x in JOIN_LIST.ulx..JOIN_LIST.ulx + JOIN_LIST.width {
                frame.set(x, line_y, palette.rgba(GREEN));
            }
        }
    }

    for button in &JOIN_BUTTONS {
        let Some(pair) = menu.mnubtn_pair(button.resource) else {
            continue;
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
        draw_text_gnw_shadowed(
            frame,
            JOIN_STATUS.ulx,
            JOIN_STATUS.uly,
            GnwFontId::Font5.font(),
            &status,
            palette.rgba(GREEN),
            palette.rgba(0xA7),
            palette.rgba(0xE6),
        );
    }

    painted
}

/// 8×3 planet grid in `PLANETSE` coordinates.
pub fn planet_cell(index: i32) -> PixelRect {
    let columns = 8;
    let rows = 3;
    let cell_width = PLANET_GRID.width / columns;
    let cell_height = PLANET_GRID.height / rows;

    PixelRect::new(
        PLANET_GRID.ulx + (index % columns) * cell_width,
        PLANET_GRID.uly + (index / columns) * cell_height,
        cell_width,
        cell_height,
    )
}

/// Top service strip of the planet group picture.
///
/// Measurement on `MAX.RES`: `SNOW_PIC` — 10 rows, `CRTR_PIC` — 3, `GREN_PIC` — 2,
/// `DSRT_PIC` — 9 (the planet itself starts after that).
pub fn planet_picture_crop(planet: max_core::enums::Planet) -> u32 {
    match planet as usize / 6 {
        0 => 10,
        1 => 3,
        2 => 2,
        3 => 9,
        _ => 0,
    }
}

/// Planet grid rectangle in `max_render::ui::Rect` terms.
pub const fn planet_grid_rect() -> Rect {
    Rect::new(
        PLANET_GRID.ulx,
        PLANET_GRID.uly,
        PLANET_GRID.width,
        PLANET_GRID.height,
    )
}
