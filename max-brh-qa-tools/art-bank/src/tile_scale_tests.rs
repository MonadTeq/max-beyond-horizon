//! Unit tests of the Phase 2 tile pipeline (`art-bank::tile_scale`).

use super::*;
use crate::tiles::TILE_SIDE;

/// A palette whose entry `i` is the grey `i`, so distances are easy to reason about.
fn grey_palette() -> MapPalette {
    let mut rgb = [[0_u8; 3]; PALETTE_COLORS];

    for (index, entry) in rgb.iter_mut().enumerate() {
        *entry = [index as u8, index as u8, index as u8];
    }

    MapPalette::from_rgb(rgb)
}

#[test]
fn the_palette_tie_break_is_the_lower_index() {
    let mut rgb = [[0_u8; 3]; PALETTE_COLORS];
    rgb[3] = [10, 20, 30];
    rgb[7] = [10, 20, 30];
    rgb[9] = [200, 200, 200];
    let palette = MapPalette::from_rgb(rgb);

    assert_eq!(palette.nearest([10, 20, 30]), 3);
    assert_eq!(palette.nearest([9, 20, 30]), 3);
    assert_eq!(palette.nearest([11, 21, 30]), 3, "3 is closer than 7");
    assert_eq!(palette.nearest([190, 190, 190]), 9);
    assert_eq!(palette.color(3), [10, 20, 30]);
    assert_eq!(palette.rgba(3), [10, 20, 30, 255]);
    assert!(palette.contains([10, 20, 30]));
    assert!(!palette.contains([10, 20, 31]));
}

#[test]
fn the_colour_mask_matches_the_palette_entries() {
    let mut rgb = [[0_u8; 3]; PALETTE_COLORS];
    rgb[1] = [1, 2, 3];
    rgb[2] = [255, 0, 128];
    let palette = MapPalette::from_rgb(rgb);
    let mask = palette.color_mask();

    assert!(mask_contains(&mask, [1, 2, 3]));
    assert!(mask_contains(&mask, [255, 0, 128]));
    assert!(!mask_contains(&mask, [1, 2, 4]));
    assert!(mask_contains(&mask, [0, 0, 0]), "entry zero is present");
}

#[test]
fn quantization_uses_only_palette_colours_and_keeps_alpha_opaque() {
    let palette = grey_palette();
    let source = vec![
        0_u8, 0, 0, 10, // alpha from the input must not survive
        10, 10, 10, 0, 200, 200, 200, 255, 250, 250, 250, 255,
    ];

    let quantized = quantize_tile(&source, &palette);

    assert_eq!(quantized.len(), source.len());

    for (texel, expected) in quantized.chunks_exact(4).zip([0_u8, 10, 200, 250]) {
        assert_eq!(texel[0], expected);
        assert_eq!(texel[1], expected);
        assert_eq!(texel[2], expected);
        assert_eq!(texel[3], 255);
    }
}

#[test]
fn the_identity_mode_is_the_exact_nearest_upscale() {
    let palette = grey_palette();
    let mut source = vec![0_u8; (TILE_SIDE * TILE_SIDE * 4) as usize];

    for texel in 0..(TILE_SIDE * TILE_SIDE) as usize {
        let value = ((texel / 7) % 256) as u8;
        source[texel * 4] = value;
        source[texel * 4 + 1] = value;
        source[texel * 4 + 2] = value;
        source[texel * 4 + 3] = 255;
    }

    let scaled = scale_tile(&source, 2, &palette, TileMode::Identity).unwrap();
    let nearest = png::nearest_upscale(TILE_SIDE, TILE_SIDE, &source, 2);

    assert_eq!(scaled, nearest);
}

#[test]
fn the_seam_lock_overwrites_the_outer_band_with_the_source_edge() {
    let mut source = vec![0_u8; 4 * 4 * 4];

    for y in 0..4_u32 {
        for x in 0..4_u32 {
            let at = ((y * 4 + x) * 4) as usize;
            let value = (x + y * 10) as u8;

            source[at] = value;
            source[at + 1] = value;
            source[at + 2] = value;
            source[at + 3] = 255;
        }
    }

    let mut output = vec![9_u8; 8 * 8 * 4];
    lock_seams(&mut output, 8, &source, 4).unwrap();

    for y in 0..8_u32 {
        let row = (y / 2) as usize;

        for offset in 0..SEAM_BAND {
            let left = ((y * 8 + offset) * 4) as usize;
            let right = ((y * 8 + 7 - offset) * 4) as usize;
            let left_value = (row * 10) as u8;
            let right_value = (3 + row * 10) as u8;

            assert_eq!(output[left], left_value, "left edge at y={y}");
            assert_eq!(output[right], right_value, "right edge at y={y}");
        }
    }

    for x in 0..8_u32 {
        let column = (x / 2) as usize;

        for offset in 0..SEAM_BAND {
            let top = ((offset * 8 + x) * 4) as usize;
            let bottom = (((7 - offset) * 8 + x) * 4) as usize;
            let top_value = column as u8;
            let bottom_value = (30 + column) as u8;

            assert_eq!(output[top], top_value, "top edge at x={x}");
            assert_eq!(output[bottom], bottom_value, "bottom edge at x={x}");
        }
    }
}

/// A 64×64 tile with a diagonal gradient and a contrasting border, as a plain RGBA.
fn test_tile(seed: u8) -> Vec<u8> {
    let mut tile = vec![0_u8; (TILE_SIDE * TILE_SIDE * 4) as usize];

    for y in 0..TILE_SIDE {
        for x in 0..TILE_SIDE {
            let at = ((y * TILE_SIDE + x) * 4) as usize;
            let value = (seed.wrapping_add((x / 3 + y / 5) as u8)).wrapping_mul(3);
            let border = x < 2 || y < 2 || x >= TILE_SIDE - 2 || y >= TILE_SIDE - 2;

            tile[at] = if border { value } else { value / 2 };
            tile[at + 1] = value;
            tile[at + 2] = value / 3;
            tile[at + 3] = 255;
        }
    }

    tile
}

#[test]
fn a_locked_upscale_has_no_seam_drift() {
    let palette = grey_palette();
    let first_source = test_tile(3);
    let second_source = test_tile(200);

    for scale in [2, 4] {
        let first = scale_tile(&first_source, scale, &palette, TileMode::XbrzLocked).unwrap();
        let second = scale_tile(&second_source, scale, &palette, TileMode::XbrzLocked).unwrap();

        let outcome = compare_pair(
            &first,
            &second,
            &first_source,
            &second_source,
            TILE_SIDE * scale,
            TILE_SIDE,
            SeamAxis::Horizontal,
            scale,
        )
        .unwrap();

        assert!(!outcome.drift, "x{scale}: the locked band must match");
        assert!(
            !outcome.relation_drift,
            "x{scale}: the locked band relation must match"
        );

        // The vertical direction is locked by the same function.
        let outcome = compare_pair(
            &first,
            &second,
            &first_source,
            &second_source,
            TILE_SIDE * scale,
            TILE_SIDE,
            SeamAxis::Vertical,
            scale,
        )
        .unwrap();

        assert!(!outcome.drift);
        assert!(!outcome.relation_drift);
    }
}

#[test]
fn an_identity_upscale_has_no_seam_drift() {
    let palette = grey_palette();
    let first_source = test_tile(5);
    let second_source = test_tile(120);

    let first = scale_tile(&first_source, 2, &palette, TileMode::Identity).unwrap();
    let second = scale_tile(&second_source, 2, &palette, TileMode::Identity).unwrap();
    let outcome = compare_pair(
        &first,
        &second,
        &first_source,
        &second_source,
        TILE_SIDE * 2,
        TILE_SIDE,
        SeamAxis::Horizontal,
        2,
    )
    .unwrap();

    assert!(!outcome.drift);
    assert!(!outcome.relation_drift);
}

#[test]
fn a_changed_seam_pixel_is_reported() {
    let palette = grey_palette();
    let first_source = test_tile(7);
    let second_source = test_tile(9);
    let mut first = scale_tile(&first_source, 2, &palette, TileMode::Identity).unwrap();
    let second = scale_tile(&second_source, 2, &palette, TileMode::Identity).unwrap();

    // Change the last column of the first tile: the two neighbours no longer meet
    // with the original colours.
    for y in 0..TILE_SIDE * 2 {
        let at = ((y * TILE_SIDE * 2 + TILE_SIDE * 2 - 1) * 4) as usize;
        first[at] = 255 - first[at];
    }

    let outcome = compare_pair(
        &first,
        &second,
        &first_source,
        &second_source,
        TILE_SIDE * 2,
        TILE_SIDE,
        SeamAxis::Horizontal,
        2,
    )
    .unwrap();

    assert!(outcome.drift);
    assert_eq!(outcome.drift_rows, u64::from(TILE_SIDE));
}

#[test]
fn the_centre_crop_of_an_upscaled_sheet_is_the_centre_tile() {
    let grid = 3;
    let scale = 2;
    let upscaled_side = TILE_SIDE * grid * scale;
    let tile_side = TILE_SIDE * scale;
    let mut sheet = vec![0_u8; (upscaled_side * upscaled_side * 4) as usize];

    for y in 0..upscaled_side {
        for x in 0..upscaled_side {
            let at = ((y * upscaled_side + x) * 4) as usize;
            let cell = (y / tile_side) * grid + (x / tile_side);

            sheet[at] = cell as u8;
            sheet[at + 3] = 255;
        }
    }

    let centre = crop_center(&sheet, upscaled_side, grid, tile_side).unwrap();

    assert_eq!(centre.len(), (tile_side * tile_side * 4) as usize);
    assert!(centre.chunks_exact(4).all(|texel| texel[0] == 4));
}

#[test]
fn the_tile_modes_round_trip_and_declare_their_properties() {
    for mode in TileMode::ALL {
        assert_eq!(TileMode::parse(mode.name()).unwrap(), mode);
    }

    assert!(TileMode::parse("nope").is_err());
    assert!(TileMode::default().locks_seams());
    assert_eq!(TileMode::default().name(), "xbrz-locked");
    assert!(TileMode::Sheet.uses_sheet());
    assert!(TileMode::SheetLocked.locks_seams());
    assert!(TileMode::XbrzLocked.scaler().contains("seam lock"));
    assert!(!TileMode::Xbrz.uses_sheet());
}

#[test]
fn the_context_grid_must_be_odd_and_at_least_three() {
    let palette = grey_palette();
    let sheet = vec![0_u8; (TILE_SIDE * 2 * TILE_SIDE * 2 * 4) as usize];

    assert!(scale_sheet_center(&sheet, 2, 2, &palette, TileMode::Sheet, &test_tile(1)).is_err());
    assert!(
        scale_sheet_center(&sheet, 3, 2, &palette, TileMode::Sheet, &test_tile(1)).is_err(),
        "the sheet buffer is for grid 2"
    );
}
