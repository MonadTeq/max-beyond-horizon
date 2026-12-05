//! Raster font atlases (`remaster-hd.md` §R6).
//!
//! The game text is drawn with the GNW raster fonts `FONT1`/`FONT2`/`FONT5`, and
//! the remaster keeps them raster: the per-glyph advance, the cell height and the
//! `Text_TextLine` relief are properties of those bitmaps. An HD asset is one
//! **coverage atlas** per font and scale:
//!
//! * all 256 glyphs (`0..=255`) in character order, **row-major in one row**;
//! * the cell of character `c` starts at `sum(advance(0..c))·S` and is
//!   `advance(c)·S × height·S` texels (`max_render::hd_text` derives the layout
//!   from the original `.FON` metrics, so nothing but the mask is stored);
//! * `A` = ink coverage (`255` — ink, `0` — empty), `R`/`G`/`B` unused.
//!
//! The identity atlas is the exact `×S` nearest upscale of the original bitmap,
//! which is what makes HD text byte-identical to the `×S` upscale of the 1:1 text
//! (the R6 golden invariant).

use anyhow::Result;

use max_render::text::GnwFontId;

use crate::bank::{font_tag_of, Asset, AssetSink};

/// Glyph cells in a GNW table (`0..=255`, including the empty glyph zero).
pub const GLYPH_COUNT: usize = 256;

/// Extracts the three GNW fonts at `scale`.
pub fn extract(scale: u32, sink: &mut impl AssetSink) -> Result<usize> {
    for id in GnwFontId::ALL {
        let (width, height, rgba) = atlas(id, scale);

        sink.asset(Asset::new(
            font_tag_of(id.file_stem(), scale),
            width,
            height,
            rgba,
        )?)?;
    }

    Ok(GnwFontId::ALL.len())
}

/// The identity coverage atlas of `id` at `scale`: `(width, height, RGBA8)`.
pub fn atlas(id: GnwFontId, scale: u32) -> (u32, u32, Vec<u8>) {
    let source = id.font();
    let advances: Vec<u32> = (0..GLYPH_COUNT)
        .map(|code| {
            let ch = char::from(code as u8);

            source.char_width(ch).max(0) as u32 * scale
        })
        .collect();
    let width: u32 = advances.iter().sum();
    let height = source.height().max(0) as u32 * scale;
    let mut rgba = vec![0_u8; (width * height * 4) as usize];
    let mut cursor = 0_u32;

    for (code, advance) in advances.iter().enumerate() {
        let ch = char::from(code as u8);

        for row in 0..height {
            for column in 0..*advance {
                if !source.glyph_ink(ch, (column / scale) as i32, (row / scale) as i32) {
                    continue;
                }

                let at = ((row * width + cursor + column) * 4) as usize;

                // `A` is the ink coverage; `R`/`G`/`B` stay zero.
                rgba[at + 3] = u8::MAX;
            }
        }

        cursor += advance;
    }

    (width, height, rgba)
}

/// The glyph cell of `code` in the canonical layout, in atlas texels:
/// `(start_x, advance, height)`.
///
/// Used by `check` to compare an atlas cell with the original bitmap without
/// re-deriving the layout by hand.
pub fn glyph_cell(id: GnwFontId, code: usize, scale: u32) -> (u32, u32, u32) {
    let source = id.font();
    let advance_of = |index: usize| -> u32 {
        let width = source.char_width(char::from(index as u8));

        width.max(0) as u32 * scale
    };
    let start: u32 = (0..code.min(GLYPH_COUNT)).map(advance_of).sum();

    (
        start,
        advance_of(code),
        source.height().max(0) as u32 * scale,
    )
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;
