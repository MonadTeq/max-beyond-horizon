//! Free drawing helpers of the transfer window.
//!
//! Split from `transfermenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Vertical offset of `Text_TextBox` with the default `vertical_align = true`:
/// `uly += ((height + 1) - font_height * row_count) / 2` (`text.cpp:716-718`).
pub(crate) fn text_box_y_offset(height: i32, font_height: i32, rows: i32) -> i32 {
    ((height + 1) - font_height * rows) / 2
}

/// `Text_TextBox(..., horizontal_align = true)` with the default
/// `vertical_align = true` (`text.hpp:34-35`, `text.cpp:716-718`): the line is
/// centered within `width` and its line box is centered within `height`.
///
/// The earlier port passed the rectangle's `uly` straight to the blit, so every
/// label sat 3-10 px above its centred position and the unit names overlapped
/// the item icons. All transfer labels are one row (`Text_SplitText` keeps a
/// singular unit name within the 110 px name box).
pub(crate) fn draw_text_hcentered(
    frame: &mut RgbaBuffer,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    font: &max_render::text::GnwFont,
    text: &str,
    color: Rgba,
) -> u32 {
    let (x, y) = text_hcentered_origin(x, y, width, height, font, text);

    draw_text_gnw(frame, x, y, font, text, color).max(0) as u32
}

/// The same box-centred origin as [`draw_text_hcentered`], but drawn with the
/// `Text_TextLine` relief (`draw_text_gnw_shadowed`): the fill plus the
/// lower-right outline/shadow of the original button captions.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_text_hcentered_shadowed(
    frame: &mut RgbaBuffer,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    font: &max_render::text::GnwFont,
    text: &str,
    base: Rgba,
    outline: Rgba,
    shadow: Rgba,
) -> u32 {
    let (x, y) = text_hcentered_origin(x, y, width, height, font, text);

    draw_text_gnw_shadowed(frame, x, y, font, text, base, outline, shadow).max(0) as u32
}

/// Top-left corner shared by the centred transfer labels: horizontal
/// `Text_TextBox` centring and the default `vertical_align` offset.
pub(crate) fn text_hcentered_origin(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    font: &max_render::text::GnwFont,
    text: &str,
) -> (i32, i32) {
    let text_width = font.text_width(text) + 1;
    let spacing = (width - text_width).max(0) / 2;

    (x + spacing, y + text_box_y_offset(height, font.height(), 1))
}

/// `Button::SetCaption(caption, 1, 2)`: rectangle `{0,0,w-1,h-2}` with
/// `Fonts_GoldColor` (palette indices 165/175/199).
///
/// The offsets only **shrink** the centering area (`button.cpp:412-450`,
/// `text.cpp:772-783`): the label is centered in `w - 1` × `h - 2`, not shifted
/// by `(1, 2)` — the former implementation applied both as a shift.
pub(crate) fn draw_caption(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::text::GnwFont,
    caption: &str,
    base: Rgba,
    outline: Rgba,
    shadow: Rgba,
) -> u32 {
    let (x, y) = button_caption_position(rect, 1, 2, font, caption);

    if x < frame.width() as i32 && y < frame.height() as i32 {
        draw_text_gnw_shadowed(frame, x, y, font, caption, base, outline, shadow).max(0) as u32
    } else {
        0
    }
}

/// `LoadHorizontalBar` (`scrollbar.cpp:36`): `height` rows, each — the right
/// `fill` pixels of the texture (`src_x = width - fill + column`), transparent
/// pixels are skipped.
pub(crate) fn draw_horizontal_bar(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    bar: &SimpleImage,
    x: i32,
    y: i32,
    fill: i32,
    height: i32,
) -> u32 {
    let width = i32::from(bar.width);
    let fill = fill.clamp(0, width);
    let mut painted = 0;

    for row in 0..height {
        for column in 0..fill {
            let src_x = (width - fill + column) as u32;
            let src_y = row as u32;

            let Some(index) = bar.pixel(src_x, src_y) else {
                continue;
            };
            if index == bar.transparent {
                continue;
            }

            if frame.set(x + column, y + row, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}
