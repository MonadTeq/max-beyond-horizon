use super::*;

#[test]
fn grid_colors_follow_the_world_overlay_table() {
    // `world.cpp:536-539`: RGB / 4 (integer), then `Color_MapColor`.
    assert_eq!(GRID_RGB_LAND, [12, 24, 2]);
    assert_eq!(GRID_RGB_WATER, [14, 20, 43]);
    assert_eq!(GRID_RGB_COAST, [20, 39, 5]);
    assert_eq!(GRID_RGB_AIR, [51, 8, 0]);
}

#[test]
fn circle_is_drawn_on_the_border_only() {
    let mut frame = RgbaBuffer::filled(64, 64, Rgba::BLACK);
    let color = Rgba::from_rgb([255, 0, 0]);
    let painted = draw_circle(&mut frame, 32, 32, 10, color);

    assert!(painted > 0, "круг нарисован");
    assert_eq!(frame.get(32, 22), Some(color), "верхняя точка радиуса");
    assert_eq!(frame.get(32, 42), Some(color), "нижняя точка радиуса");
    assert_eq!(frame.get(22, 32), Some(color), "левая точка радиуса");
    assert_eq!(frame.get(42, 32), Some(color), "правая точка радиуса");
    assert_eq!(frame.get(32, 32), Some(Rgba::BLACK), "внутри пусто");
}

#[test]
fn bar_display_fills_inclusive_rectangle() {
    let mut frame = RgbaBuffer::filled(64, 64, Rgba::BLACK);
    let color = Rgba::from_rgb([1, 2, 3]);
    let painted = fill_bar(&mut frame, 10, 10, 20, 12, color);

    assert_eq!(painted, 11 * 3);
    assert_eq!(frame.get(10, 10), Some(color));
    assert_eq!(frame.get(20, 12), Some(color));
    assert_eq!(frame.get(21, 10), Some(Rgba::BLACK));
}

/// The map label is `Text_Blit` with `GNW_TEXT_OUTLINE` (`text.cpp:492-495`):
/// the black copy at `(+1,+1)` and the **solid** fill on top (`:521-523`), the
/// `GNW_TEXT_OUTLINE | 0x1F` of `DrawMap_RenderNamesDisplay` (`drawmap.cpp:769`).
///
/// Every glyph ink pixel must therefore be a filled pixel. The old relief
/// primitive (`draw_text_gnw_shadowed`, `Text_TextLine`) repaints the lower-right
/// diagonal of every stroke when `outline == shadow == black`, leaving only a
/// one-pixel outline of each glyph — the owner bug of 2026-12-07, item 5.
#[test]
fn the_map_label_keeps_the_solid_text_fill() {
    use crate::overlays::labels::draw_map_label;
    use max_render::text::GnwFontId;

    let mut colors = [[0u8; 3]; 256];
    colors[COLOR_BLACK as usize] = [0, 0, 0];
    colors[COMPLETION_LABEL_COLOR as usize] = [0, 252, 0];
    let palette = UiPalette::from_colors(colors);
    let green = palette.rgba(COMPLETION_LABEL_COLOR);

    let text = "New";
    let rect = PixelRect::new(0, 0, 200, 40);
    // A unit label (`building = false`) at zoom 64 picks `FONT_5`
    // (`zoom / 2 >= 24`, `draw_map_label`).
    let mut frame = RgbaBuffer::filled(rect.width as u32, rect.height as u32, Rgba::TRANSPARENT);
    draw_map_label(&mut frame, text, rect, 64, false, green, &palette);

    let font = GnwFontId::Font5.font();
    let mut ink = 0usize;

    for ch in text.chars() {
        let glyph = font.glyph(ch);

        for row in 0..i32::from(glyph.height) {
            for column in 0..i32::from(glyph.width) {
                if font.glyph_ink(ch, column, row) {
                    ink += 1;
                }
            }
        }
    }

    let painted = frame
        .pixels()
        .chunks_exact(4)
        .filter(|pixel| (pixel[0], pixel[1], pixel[2]) == (green.r, green.g, green.b))
        .count();

    assert_eq!(
        painted, ink,
        "every glyph ink pixel is a solid fill pixel, not a hollowed outline"
    );
    assert!(
        frame
            .pixels()
            .chunks_exact(4)
            .any(|pixel| (pixel[0], pixel[1], pixel[2]) == (0, 0, 0)),
        "the black outline copy at (+1, +1) is drawn"
    );
}
