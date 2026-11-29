//! Unit tests of the raster font atlases (`art-bank::fonts`).

use super::*;

#[test]
fn the_atlas_is_the_canonical_one_row_layout_of_the_original_metrics() {
    for scale in [2u32, 4] {
        for id in GnwFontId::ALL {
            let (width, height, rgba) = atlas(id, scale);
            let source = id.font();
            let expected_width: u32 = (0..GLYPH_COUNT)
                .map(|code| source.char_width(char::from(code as u8)).max(0) as u32 * scale)
                .sum();

            assert_eq!(width, expected_width, "{} sum of advances", id.file_stem());
            assert_eq!(
                height,
                source.height().max(0) as u32 * scale,
                "{} cell height",
                id.file_stem()
            );
            assert_eq!(rgba.len(), (width * height * 4) as usize);

            // `R`/`G`/`B` are unused: the atlas is a mask.
            assert!(
                rgba.chunks_exact(4).all(|texel| texel[..3] == [0, 0, 0]),
                "{} must not carry colour",
                id.file_stem()
            );
            // An atlas of a font with glyphs has ink.
            assert!(
                rgba.chunks_exact(4).any(|texel| texel[3] == 255),
                "{} has no ink",
                id.file_stem()
            );
        }
    }
}

#[test]
fn every_ink_texel_is_the_exact_nearest_upscale_of_the_glyph_bitmap() {
    let scale = 2;
    let (width, height, rgba) = atlas(GnwFontId::Font5, scale);
    let source = GnwFontId::Font5.font();

    // Spot-check a few glyphs through the canonical layout: every texel of a cell
    // must be the glyph pixel at `(x / S, y / S)`.
    for code in [b'M' as usize, b'A' as usize, b'0' as usize, b'?' as usize] {
        let (start, advance, cell_height) = glyph_cell(GnwFontId::Font5, code, scale);

        assert_eq!(cell_height, height);

        for row in 0..height {
            for column in 0..advance {
                let at = ((row * width + start + column) * 4) as usize;
                let expected = source.glyph_ink(
                    char::from(code as u8),
                    (column / scale) as i32,
                    (row / scale) as i32,
                );

                assert_eq!(
                    rgba[at + 3] == 255,
                    expected,
                    "glyph {code} at ({column}, {row})"
                );
            }
        }
    }
}

#[test]
fn the_glyph_cells_are_contiguous_and_cover_the_whole_atlas() {
    let scale = 2;
    let (width, _, _) = atlas(GnwFontId::Font1, scale);
    let mut cursor = 0;

    for code in 0..GLYPH_COUNT {
        let (start, advance, _) = glyph_cell(GnwFontId::Font1, code, scale);

        assert_eq!(
            start, cursor,
            "glyph {code} starts where the previous ended"
        );
        cursor += advance;
    }

    assert_eq!(cursor, width, "the last cell ends at the atlas width");
}

#[test]
fn the_three_portable_fonts_are_banked() {
    let mut assets = Vec::new();

    extract(2, &mut assets).unwrap();

    let tags: Vec<&str> = assets.iter().map(|asset| asset.tag.as_str()).collect();

    assert_eq!(tags, ["font_FONT1_x2", "font_FONT2_x2", "font_FONT5_x2"]);
}
