//! Allocation window drawing: the sections, bars and their captions.
//!
//! Split from `allocmenu` under HR-2.2; behaviour-neutral.

use super::*;

impl AllocMenu {
    /// Draws the dialog over the 640×480 frame (`AllocMenu::AllocMenu` + `win_draw`).
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &crate::Assets) -> u32 {
        // The full-screen modal is laid out on the native 640×480 area; a wide
        // frame keeps it anchored at the top-left (the wide map is a session
        // presentation, the modal still fits the original controls).
        if frame.width() < 640 || frame.height() < 480 {
            return 0;
        }

        let Some(menu_assets) = assets.alloc.as_ref() else {
            return 0;
        };
        let background = menu_assets.background.as_ref();
        let palette = background
            .map(UiPalette::from_big_image)
            .or_else(|| UiPalette::from_assets(assets))
            .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));
        let Some(palette) = palette else {
            return 0;
        };

        let mut painted = 0;

        match background {
            Some(background) => {
                painted += draw_big_image_at(
                    frame,
                    background,
                    &palette,
                    (WINDOW_RECT.ulx, WINDOW_RECT.uly),
                    WINDOW_RECT,
                );
            }
            None => {
                frame.fill_rect(WINDOW_RECT, palette.rgba(0x22));
                painted += 1;
            }
        }

        let title_font = GnwFontId::Font5.font();
        let green = palette.rgba(GREEN);

        // Title: `Text_TextBox(…, 230, 6, 180, 20, COLOR_GREEN, true, true)`
        // — vertical_align: `6 + ((20 + 1) − font_height·1) / 2`.
        painted += draw_text_gnw_centered(
            frame,
            PixelRect::new(
                WINDOW_RECT.ulx + TITLE_RECT.ulx,
                vertical_center(TITLE_RECT),
                TITLE_RECT.width,
                title_font.height(),
            ),
            title_font,
            "Allocation Menu",
            green,
        )
        .max(0) as u32;

        for (index, label) in LABELS.iter().enumerate() {
            let rect = LABEL_RECTS[index];

            painted += draw_text_gnw_centered(
                frame,
                PixelRect::new(
                    WINDOW_RECT.ulx + rect.ulx,
                    vertical_center(rect),
                    rect.width,
                    title_font.height(),
                ),
                title_font,
                label,
                green,
            )
            .max(0) as u32;
        }

        let intensity = palette.intensity_table(0, 0, 25, 1, 1);

        for (section, top) in SECTION_TOP.iter().enumerate() {
            let kind = MiningKind::ALL[section];

            // `LFARO_OF`/`RTARO_OF` arrows (pressed look — `*_ON`; hovering in
            // C++ does not change the look, so `OF` is drawn).
            if let Some(arrow) = menu_assets.left.as_ref() {
                painted += blit_simple(
                    frame,
                    &palette,
                    arrow.image(false),
                    LEFT_ARROW_X,
                    *top,
                    true,
                );
            }
            if let Some(arrow) = menu_assets.right.as_ref() {
                painted += blit_simple(
                    frame,
                    &palette,
                    arrow.image(false),
                    RIGHT_ARROW_X,
                    *top,
                    true,
                );
            }

            for row in 0..3 {
                let rect = PixelRect::new(
                    WINDOW_RECT.ulx + BAR_RECT.ulx,
                    top + row as i32 * BAR_STEP,
                    BAR_RECT.width,
                    BAR_RECT.height,
                );

                painted += self.draw_bar(frame, &palette, menu_assets, kind, rect, row, &intensity);
            }
        }

        if let Some(pair) = menu_assets.help.as_ref() {
            painted += draw_image_button(
                frame,
                &palette,
                pair.image(false),
                pair.image(true),
                HELP_RECT,
                "?",
                false,
            );
        }
        if let Some(pair) = menu_assets.done.as_ref() {
            painted += draw_image_button(
                frame,
                &palette,
                pair.image(false),
                pair.image(true),
                DONE_RECT,
                "Done",
                false,
            );
        }

        painted
    }
    /// One bar: `BAR*` fill, `BARTAPE` "tape", label with an outline.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_bar(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        assets: &AllocMenuAssets,
        kind: MiningKind,
        rect: PixelRect,
        row: usize,
        intensity: &[u8; 256],
    ) -> u32 {
        let mut painted = 0;
        let fill = self.bar_fill(kind.index(), row);
        let tape = self.bar_tape(kind.index(), row);

        // `LoadHorizontalBar`: right to left from the sprite edge — the
        // *right* piece of the texture `fill` wide is taken and placed at the left edge.
        if let Some(bar) = assets.bar(kind) {
            painted += blit_simple_slice(
                frame,
                palette,
                bar,
                i32::from(bar.width) - fill,
                rect.ulx,
                rect.uly,
                fill,
                rect.height,
                true,
            );
        }

        // `LoadHorizontalTape`: the left piece of `BARTAPE` `tape` wide — to the right
        // edge of the bar. `buf_to_buf` copies pixels as is (without transparency),
        // so the "tape" overlaps the bar texture entirely.
        if tape > 0 {
            if let Some(tape_image) = assets.tape.as_ref() {
                painted += blit_simple_slice(
                    frame,
                    palette,
                    tape_image,
                    0,
                    rect.lrx() - tape,
                    rect.uly,
                    tape,
                    rect.height,
                    false,
                );
            }
        }

        // Label: `CargoBarData::Draw` — centered on the bar, `FONT1`, outline.
        let caption = self.bar_caption(kind.index(), row);
        let font = GnwFontId::Font1.font();
        let width = font.text_width(&caption).min(BAR_RECT.width);
        let text_x = rect.ulx + (BAR_RECT.width - width) / 2;
        let text_y = rect.uly + (rect.height - font.height()) / 2;

        // `Color_RecolorPixels` — darkening of the backing under the text (box
        // `width+4` × `font height`, starting at `text_x − 2`).
        painted += recolor_box(
            frame,
            palette,
            PixelRect::new(text_x - 2, text_y, width + 4, font.height()),
            intensity,
        );

        // `Text_Blit(..., GNW_TEXT_OUTLINE | 0xFF)`: first the same line one
        // pixel below-right in black, then the main one.
        draw_text_gnw(
            frame,
            text_x + 1,
            text_y + 1,
            font,
            &caption,
            palette.rgba(CAPTION_OUTLINE),
        );
        draw_text_gnw(frame, text_x, text_y, font, &caption, palette.rgba(CAPTION));
        painted += 1;

        painted
    }
}

/// `Text_TextBox(..., vertical_align = true)`: `uly + ((height + 1) − font) / 2`.
pub(crate) fn vertical_center(rect: PixelRect) -> i32 {
    let font = GnwFontId::Font5.font();
    rect.uly + ((rect.height + 1) - font.height()) / 2
}

/// Copies a `SimpleImage` piece (`width × height` from `(source_x, 0)`) into a frame
/// point, skipping the transparent index (`LoadHorizontalBar`/`LoadHorizontalTape`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn blit_simple_slice(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    source_x: i32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    skip_transparent: bool,
) -> u32 {
    let mut painted = 0;

    for row in 0..height {
        for column in 0..width {
            let sx = source_x + column;

            if sx < 0 || sx >= i32::from(image.width) {
                continue;
            }

            let Some(index) = image.pixel(sx as u32, row as u32) else {
                continue;
            };

            if skip_transparent && index == image.transparent {
                continue;
            }

            if frame.set(x + column, y + row, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}

/// `Color_RecolorPixels` — replace palette indices by the table.
pub(crate) fn recolor_box(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    rect: PixelRect,
    table: &[u8; 256],
) -> u32 {
    let mut painted = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            let Some(pixel) = frame.get(x, y) else {
                continue;
            };
            let Some(index) = palette.index_of(pixel) else {
                continue;
            };

            if frame.set(x, y, palette.rgba(table[usize::from(index)])) {
                painted += 1;
            }
        }
    }

    painted
}
