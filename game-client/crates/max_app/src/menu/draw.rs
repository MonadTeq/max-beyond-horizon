//! Drawing primitives of the menus: blits, text wrapping and buttons.
//!
//! Split from `menu` under HR-2.2; behaviour-neutral.

use super::*;

/// Draws a big image into the frame taking the picture's `ulx/uly` into account.
pub fn draw_big_image(frame: &mut RgbaBuffer, image: &BigImage) -> u32 {
    let offset_x = i32::from(image.ulx);
    let offset_y = i32::from(image.uly);
    let mut painted = 0;

    for y in 0..image.height as u32 {
        for x in 0..image.width as u32 {
            let Some([r, g, b]) = image.rgb(x, y) else {
                continue;
            };

            if frame.set(offset_x + x as i32, offset_y + y as i32, Rgba::rgb(r, g, b)) {
                painted += 1;
            }
        }
    }

    let bounds = frame.bounds();
    record_big(
        image,
        offset_x,
        offset_y,
        Rect::new(bounds.ulx, bounds.uly, bounds.width, bounds.height),
    );

    painted
}

/// Copies a simple image into the frame with the window palette.
///
/// `transparent` — skip pixels of the `image.transparent` index (C++
/// `WindowManager_LoadSimpleImage(..., has_transparency)`).
pub fn blit_simple(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    x: i32,
    y: i32,
    transparent: bool,
) -> u32 {
    let mut painted = 0;

    for py in 0..image.height as u32 {
        for px in 0..image.width as u32 {
            let Some(index) = image.pixel(px, py) else {
                continue;
            };

            if transparent && index == image.transparent {
                continue;
            }

            if frame.set(x + px as i32, y + py as i32, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    let bounds = frame.bounds();
    record_simple(
        image,
        x,
        y,
        transparent,
        palette.colors(),
        Rect::new(bounds.ulx, bounds.uly, bounds.width, bounds.height),
    );

    painted
}

/// Copies a simple image taking its own `ulx/uly` into account — the "anchor" point.
///
/// This is `WindowManager_DecodeSimpleImage` (`window_manager.cpp:784`) verbatim:
///
/// ```c
/// ulx -= image->ulx;
/// uly -= image->uly;
/// ```
///
/// This is how clan emblems are drawn: `Button::Copy(CLNnLOGO, 41, 40)` puts
/// the picture at the **anchor** point `(41,40)`, and the resource's own `ulx/uly`
/// (`CLN0LOGO` — 21,32; `CLN1LOGO` — 37,28; …) shift it so that the logo
/// ends up in the center of the button. Without this correction the picture drifts right-down.
pub fn blit_simple_anchored(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    anchor_x: i32,
    anchor_y: i32,
    transparent: bool,
) -> u32 {
    blit_simple(
        frame,
        palette,
        image,
        anchor_x - i32::from(image.ulx),
        anchor_y - i32::from(image.uly),
        transparent,
    )
}

/// Word wrapping by the width of the GNW `FONT5` font (`Text_SplitText`).
///
/// Used by the setup screens (`GameConfigMenu`/`PlanetSelectMenu`) and
/// the M-HS turn-transition window (`DialogMenu::DrawText`): the promised width is in
/// pixels, wrapping is by spaces, `\n` — a hard line break.
pub fn wrap_gnw_text(text: &str, width: i32) -> Vec<String> {
    let font = GnwFontId::Font5.font();
    let mut lines = Vec::new();

    for paragraph in text.split('\n') {
        let mut line = String::new();

        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };

            if font.text_width(&candidate) > width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }

        lines.push(line);
    }

    lines
}

/// Replaces typographic characters that the GNW fonts do not have (`—`, `…`) with
/// ASCII: otherwise `draw_text_gnw` draws `?` instead of them.
pub fn clean_status(text: &str) -> String {
    let mut output = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '—' | '–' | '·' => output.push('-'),
            '…' => output.push_str("..."),
            '’' | '‘' => output.push('\''),
            '“' | '”' => output.push('"'),
            other => output.push(other),
        }
    }

    output
}

/// Menu title: `GNW_TEXT_FONT_5`, `COLOR_GREEN`, centered in the rectangle.
pub fn draw_title(frame: &mut RgbaBuffer, palette: &UiPalette, rect: PixelRect, text: &str) -> i32 {
    draw_text_gnw_centered(
        frame,
        rect,
        GnwFontId::Font5.font(),
        text,
        palette.rgba(GREEN),
    )
}

/// Menu button with an `up/down` picture and a `GNW_TEXT_FONT_1` label.
///
/// In the original `*D` is shown only while the button is **pressed** (`Button` in
/// `GNW`/`Button::Run`); mouse hover is not a press. The pressed picture and the
/// `Fonts_DarkOrageColor (5,56,199)` label are taken from the press feedback
/// ([`crate::press`]) — manual-run defect 4. `_down_image` and `_pressed` are kept
/// in the signature so as not to change all calls; the pressed state itself is the
/// global (per-frame) press point, because the callers are free functions without
/// an `App` at hand.
pub fn draw_image_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    down_image: &SimpleImage,
    rect: PixelRect,
    label: &str,
    _pressed: bool,
) -> u32 {
    draw_image_button_with_font(
        frame,
        palette,
        image,
        down_image,
        rect,
        label,
        _pressed,
        GnwFontId::Font1.font(),
    )
}

/// [`draw_image_button`] with an explicit caption font.
///
/// The original button caption uses the font current at `SetCaption`
/// (`button.cpp:433` → `Text_TextLine`): the build-menu captions are authored at
/// `GNW_TEXT_FONT_5` (`buildmenu.cpp:824/839/1001`), while the menu framework
/// default is `GNW_TEXT_FONT_1`.
#[allow(clippy::too_many_arguments)]
pub fn draw_image_button_with_font(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    down_image: &SimpleImage,
    rect: PixelRect,
    label: &str,
    _pressed: bool,
    font: &max_render::text::GnwFont,
) -> u32 {
    let pressed = crate::press::pressed(rect);
    let image = if pressed { down_image } else { image };
    let mut painted = blit_simple(frame, palette, image, rect.ulx, rect.uly, true);

    if !label.is_empty() {
        // `Button::SetCaption` defaults (`button.hpp:91-96`): released —
        // `Fonts_GoldColor`, pressed — `Fonts_DarkOrageColor`.
        let (base, outline, shadow) = if pressed {
            (5u8, 56u8, 199u8)
        } else {
            (165u8, 175u8, 199u8)
        };

        painted += draw_text_gnw_centered_shadowed(
            frame,
            rect,
            font,
            label,
            palette.rgba(base),
            palette.rgba(outline),
            palette.rgba(shadow),
        )
        .max(0) as u32;
    }

    painted
}

/// "Portrait" with the `BGRSCRNL`/`BGRSCRNR` frames — shared by the main menu and
/// `Multiplayer Menu` (`menu_draw_menu_portrait`).
pub(crate) fn draw_menu_portrait(frame: &mut RgbaBuffer, menu: &MenuAssets) -> u32 {
    let palette = &menu.palette;
    let mut painted = draw_menu_portrait_frame(frame, menu);

    if let Some(ref portrait) = menu.portrait {
        painted += draw_big_image_at(
            frame,
            portrait,
            palette,
            (MAIN_PORTRAIT.ulx, MAIN_PORTRAIT.uly),
            MAIN_PORTRAIT,
        );
    }

    painted
}

/// Only the `BGRSCRNL`/`BGRSCRNR` frames (`menu_draw_menu_portrait_frame`).
///
/// `GameSetupMenu::DrawMissionList` and `menu_draw_tips_frame` draw the frames
/// without the `P_*` picture; the mission screen keeps the area for the list.
pub(crate) fn draw_menu_portrait_frame(frame: &mut RgbaBuffer, menu: &MenuAssets) -> u32 {
    let palette = &menu.palette;
    let mut painted = 0;

    if let Some(ref frame_left) = menu.portrait_frame_left {
        painted += blit_simple(
            frame,
            palette,
            frame_left,
            MAIN_PORTRAIT_LEFT.0,
            MAIN_PORTRAIT_LEFT.1,
            false,
        );
    }
    if let Some(ref frame_right) = menu.portrait_frame_right {
        painted += blit_simple(
            frame,
            palette,
            frame_right,
            MAIN_PORTRAIT_RIGHT.0,
            MAIN_PORTRAIT_RIGHT.1,
            false,
        );
    }

    painted
}

/// Trims a string by width in pixels (GNW font).
pub fn truncate_to_width(text: &str, max_width: i32, font: &max_render::GnwFont) -> String {
    let mut out = text.to_string();

    while font.text_width(&out) > max_width && out.pop().is_some() {}

    out
}

/// `thickness` frame inside the rectangle.
pub(crate) fn draw_border(frame: &mut RgbaBuffer, rect: PixelRect, color: Rgba, thickness: i32) {
    for inset in 0..thickness.max(1) {
        let x = rect.ulx + inset;
        let y = rect.uly + inset;
        let width = rect.width - inset * 2;
        let height = rect.height - inset * 2;

        if width <= 0 || height <= 0 {
            break;
        }

        for dx in 0..width {
            frame.set(x + dx, y, color);
            frame.set(x + dx, y + height - 1, color);
        }
        for dy in 0..height {
            frame.set(x, y + dy, color);
            frame.set(x + width - 1, y + dy, color);
        }
    }
}

/// Draws a big image at `origin`, clipped by `clip`, with the **window palette**.
///
/// C++ `WindowManager_LoadBigImage(..., palette_from_image=false)` does not change
/// the system palette: `P_*` indices are interpreted by the `MAINPIC` palette. For
/// `P_TANK` its own palette differs (index 19 is magenta), so
/// drawing the portrait with its palette is impossible.
/// Draws a big image with the window palette at `origin` (clipped by `clip`).
///
/// This is how C++ draws pictures without their own palette: `palette_from_image =
/// false` → the indices are taken from the window palette (`WindowManager_LoadBigImage`).
/// Needed both by the menu (`PLANETSE`, portrait) and by the M-HS turn-transition window (`HELPFRAM`).
pub fn draw_big_image_at(
    frame: &mut RgbaBuffer,
    image: &BigImage,
    palette: &UiPalette,
    origin: (i32, i32),
    clip: PixelRect,
) -> u32 {
    let offset_x = origin.0;
    let offset_y = origin.1;
    let mut painted = 0;

    for y in 0..image.height as u32 {
        for x in 0..image.width as u32 {
            let px = offset_x + x as i32;
            let py = offset_y + y as i32;

            if !clip.contains(px, py) {
                continue;
            }

            if let Some(index) = image.pixel(x, y) {
                if frame.set(px, py, palette.rgba(index)) {
                    painted += 1;
                }
            }
        }
    }

    painted
}

/// Scales a big image into `rect` (nearest): planet pictures 128×128 into a cell.
///
/// `crop_top` — how many top rows of the picture to skip: for `SNOW_PIC` and
/// the neighboring groups the first 2–10 rows are the service color strip of the resource, not
/// the planet. In the big picture (26,98) it remains as in the original, but in the
/// 8×3 thumbnails it only gets in the way.
pub(crate) fn blit_big_scaled(
    frame: &mut RgbaBuffer,
    image: &BigImage,
    rect: PixelRect,
    crop_top: u32,
) -> u32 {
    if rect.is_empty() || image.width <= 0 || image.height as u32 <= crop_top {
        return 0;
    }

    let source_height = image.height as u32 - crop_top;
    let mut painted = 0;

    for y in 0..rect.height {
        let source_y = crop_top + (y as u32 * source_height / rect.height as u32);

        for x in 0..rect.width {
            let source_x = x as u32 * image.width as u32 / rect.width as u32;
            let Some(index) = image.pixel(source_x, source_y) else {
                continue;
            };

            if index == image.transparent {
                continue;
            }

            let [r, g, b] = image.color(index);

            if frame.set(rect.ulx + x, rect.uly + y, Rgba::rgb(r, g, b)) {
                painted += 1;
            }
        }
    }

    painted
}
