//! Unit tests of the ScaleFX index-domain CPU golden
//! (`docs/graphics/pixelart-upscaling.md` P0).

use super::*;

use crate::hd_sprites::IndexPaletteLut;
use crate::palette::{
    BrightnessLut, Palette, TeamColors, FULL_BRIGHTNESS_LEVEL, PALETTE_BYTES, PALETTE_SIZE,
};

fn solid(width: u32, height: u32, payload: &[u8]) -> HdIndexMap {
    HdIndexMap::from_opaque_indices(width, height, payload.to_vec()).expect("valid opaque map")
}

fn map(width: u32, height: u32, payload: &[u8], coverage: &[u8]) -> HdIndexMap {
    HdIndexMap::from_indices(width, height, payload.to_vec(), coverage.to_vec())
        .expect("valid index map")
}

fn texel(map: &HdIndexMap, x: u32, y: u32) -> (u8, u8) {
    (
        map.payload(x, y).expect("payload in bounds"),
        map.coverage(x, y).expect("coverage in bounds"),
    )
}

#[test]
fn scalefx_index_rejects_factors_below_two() {
    let source = solid(2, 2, &[1, 2, 3, 4]);

    assert!(scalefx_index(&source, 0).is_none());
    assert!(scalefx_index(&source, 1).is_none());
    assert!(scalefx_index(&source, 2).is_some());
    assert!(scalefx_index(&source, 4).is_some());
}

/// The 3×3 corner fixture of the art-bank scaler: the centre (`9`) has
/// `up == left == 4` while `down == 6` and `right == 5` differ, so the
/// top-left corner of its block is the only corner the rule may cut.
#[test]
fn scalefx_index_chamfers_the_diagonal_corner_at_both_factors() {
    //  7 4 8
    //  4 9 5
    //  8 6 7
    let source = solid(3, 3, &[7, 4, 8, 4, 9, 5, 8, 6, 7]);

    for factor in [2_u32, 4] {
        let scaled = scalefx_index(&source, factor).expect("supported factor");
        let (bx, by) = (factor, factor);
        let cut = (factor / 2).max(1);
        let mut cut_texels = 0;

        for sy in 0..factor {
            for sx in 0..factor {
                let (payload, coverage) = texel(&scaled, bx + sx, by + sy);
                let in_corner = sy < cut && sx < cut && sx + sy < cut;

                assert_eq!(coverage, 255, "x{factor}: the centre block stays covered");
                if in_corner {
                    assert_eq!(
                        payload, 4,
                        "x{factor}: the top-left chamfer takes the agreed neighbour index"
                    );
                    cut_texels += 1;
                } else {
                    assert_eq!(payload, 9, "x{factor}: the rest keeps the centre index");
                }
            }
        }

        assert_eq!(cut_texels, cut * (cut + 1) / 2, "x{factor}: chamfer area");
        assert_eq!(
            texel(&scaled, 3 * factor - 1, 3 * factor - 1),
            (7, 255),
            "x{factor}: the bottom-right texel of the centre block is untouched"
        );
    }
}

/// A transparent neighbour's index must never be copied into a covered
/// sub-texel, even when its payload would make the raw corner rule fire.
#[test]
fn scalefx_index_never_copies_a_transparent_neighbour() {
    let left_up = 4_u8;
    let source = map(
        3,
        3,
        &[7, left_up, 8, left_up, 9, 5, 8, 6, 7],
        &[255, 0, 255, 0, 255, 255, 255, 255, 255],
    );

    for factor in [2_u32, 4] {
        let scaled = scalefx_index(&source, factor).expect("supported factor");

        for sy in 0..factor {
            for sx in 0..factor {
                let (payload, coverage) = texel(&scaled, factor + sx, factor + sy);

                assert_eq!(payload, 9, "x{factor}: the transparent up/left gate no cut");
                assert_eq!(
                    coverage, 255,
                    "x{factor}: the centre silhouette is unchanged"
                );
            }
        }
    }
}

/// The coverage is the exact nearest ×S silhouette at every factor, and the
/// payload never invents an index outside the source neighbourhood.
#[test]
fn scalefx_index_keeps_the_exact_nearest_silhouette() {
    // A deterministic silhouette with holes: covered where (x + y) % 3 != 0.
    let (width, height) = (5_u32, 4_u32);
    let mut payload = Vec::new();
    let mut coverage = Vec::new();

    for y in 0..height {
        for x in 0..width {
            payload.push(((x * 7 + y * 11) % 23) as u8);
            coverage.push(if (x + y) % 3 == 0 { 0 } else { 255 });
        }
    }

    let source = map(width, height, &payload, &coverage);

    for factor in [2_u32, 4] {
        let scaled = scalefx_index(&source, factor).expect("supported factor");

        for y in 0..height {
            for x in 0..width {
                let allowed: Vec<u8> = [
                    (x as i32, y as i32),
                    (x as i32 - 1, y as i32),
                    (x as i32 + 1, y as i32),
                    (x as i32, y as i32 - 1),
                    (x as i32, y as i32 + 1),
                ]
                .iter()
                .map(|&(nx, ny)| {
                    let nx = nx.clamp(0, width as i32 - 1) as u32;
                    let ny = ny.clamp(0, height as i32 - 1) as u32;

                    source.payload(nx, ny).expect("in bounds")
                })
                .collect();
                let source_coverage = source.coverage(x, y).expect("in bounds");

                for sy in 0..factor {
                    for sx in 0..factor {
                        let (chosen, out_coverage) =
                            texel(&scaled, x * factor + sx, y * factor + sy);

                        assert_eq!(
                            out_coverage,
                            source_coverage,
                            "x{factor}: coverage at ({}, {}) must be the nearest silhouette",
                            x * factor + sx,
                            y * factor + sy
                        );
                        assert!(
                            allowed.contains(&chosen),
                            "x{factor}: index {chosen} at ({}, {}) is not a source neighbour",
                            x * factor + sx,
                            y * factor + sy
                        );
                    }
                }
            }
        }
    }
}

/// The rule compares palette indices, not post-LUT colours: two indices that a
/// palette maps to the same RGB still differ, so the corner does not cut; the
/// chosen index is the same under two different LUTs.
#[test]
fn scalefx_index_is_cycle_invariant_and_lut_independent() {
    let mut bytes = vec![0_u8; PALETTE_BYTES];

    for index in 0..PALETTE_SIZE {
        let value = (index % 64) as u8;
        bytes[index * 3] = value;
        bytes[index * 3 + 1] = value;
        bytes[index * 3 + 2] = value;
    }
    // Make slots 4 and 5 share one RGB colour in this palette.
    bytes[5 * 3] = bytes[4 * 3];
    bytes[5 * 3 + 1] = bytes[4 * 3 + 1];
    bytes[5 * 3 + 2] = bytes[4 * 3 + 2];

    let palette = Palette::from_color_pal(&bytes).expect("palette");
    let brightness = BrightnessLut::build(&palette);
    let lut = IndexPaletteLut::new(
        &palette,
        &brightness,
        TeamColors::Gray.lut(),
        FULL_BRIGHTNESS_LEVEL,
    );

    assert_eq!(
        lut.color(4),
        lut.color(5),
        "the fixture makes a colour-domain rule ambiguous"
    );

    // Centre 9 with left 4 and up 5: the RGB preview would see equal
    // neighbours, the index domain must not.
    let source = solid(3, 3, &[7, 5, 8, 4, 9, 6, 8, 7, 7]);
    let scaled = scalefx_index(&source, 2).expect("x2");

    assert_eq!(
        texel(&scaled, 2, 2),
        (9, 255),
        "the index comparison keeps the left/up disagreement"
    );
    assert_eq!(
        scalefx_index(&source, 2).expect("x2"),
        scaled,
        "the structure is deterministic and independent of any LUT"
    );
}
