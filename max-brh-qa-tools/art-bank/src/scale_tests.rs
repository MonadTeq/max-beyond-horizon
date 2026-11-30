//! Unit tests of the Phase 1 index-domain scaler/quantizer (`art-bank::scale`).

use super::*;

fn frame(width: u16, height: u16, pixels: Vec<Option<u8>>) -> SpriteFrame {
    SpriteFrame {
        width,
        height,
        hotx: 0,
        hoty: 0,
        rows: Vec::new(),
        pixels,
    }
}

/// A palette whose entries are distinguishable (`i, 2i, 4i`), modulo 256.
fn palette() -> PreviewPalette {
    let mut rgb = [[0_u8; 3]; PALETTE_SIZE];

    for (index, entry) in rgb.iter_mut().enumerate() {
        let index = index as u8;
        *entry = [index, index.wrapping_mul(7), index.wrapping_mul(13)];
    }

    PreviewPalette::from_rgb(rgb)
}

#[test]
fn the_preview_uses_the_palette_and_leaves_transparency_alone() {
    let source = frame(2, 1, vec![Some(3), None]);
    let preview = preview_rgba(&source, &palette());

    assert_eq!(preview[0..4], palette().rgba(3));
    assert_eq!(preview[4..8], [0, 0, 0, 0]);
}

#[test]
fn xbrz_output_uses_only_source_indices_and_the_nearest_coverage() {
    // A 4×4 picture with four indices and a diagonal boundary.
    let mut pixels = Vec::new();

    for y in 0..4 {
        for x in 0..4 {
            pixels.push(Some(match (x < 2, y < 2) {
                (true, true) => 1,
                (false, true) => 2,
                (true, false) => 3,
                (false, false) => 4,
            }));
        }
    }

    let source = frame(4, 4, pixels);
    let origin = frame_index_set(&source);

    for scale in [2, 4] {
        let asset = xbrz_index_map("TANK", 0, &source, scale, &palette()).unwrap();

        assert_eq!(
            (asset.width, asset.height),
            (4 * scale, 4 * scale),
            "x{scale}"
        );
        assert_eq!(asset.origin_indices, Some(origin));
        assert_eq!(
            asset.tag,
            format!("unit_sprite_TANK_000_x{scale}"),
            "the tag carries the scale"
        );

        for (texel, pixel) in asset.rgba.chunks_exact(4).enumerate() {
            let x = texel as u32 % asset.width;
            let y = texel as u32 / asset.width;
            let inside = (x / scale) < 2 || (y / scale) < 2;
            let expected_coverage = if inside { 255 } else { 255 };

            assert_eq!(pixel[3], expected_coverage, "coverage at ({x}, {y})");
            assert!(
                origin[usize::from(pixel[0])],
                "index {} at ({x}, {y}) is not in the source frame",
                pixel[0]
            );
            assert_eq!(&pixel[1..3], &[0, 0], "G/B stay unused");
        }
    }
}

#[test]
fn coverage_is_the_exact_nearest_upscale_even_with_transparency() {
    let source = frame(2, 1, vec![Some(1), None]);
    let asset = xbrz_index_map("TANK", 0, &source, 2, &palette()).unwrap();

    assert_eq!((asset.width, asset.height), (4, 2));

    for y in 0..2 {
        for x in 0..4 {
            let at = ((y * 4 + x) * 4) as usize;
            let expected = if x < 2 { 255 } else { 0 };

            assert_eq!(asset.rgba[at + 3], expected, "coverage at ({x}, {y})");
        }
    }
}

#[test]
fn the_quantizer_breaks_a_colour_tie_by_the_smaller_index() {
    let mut rgb = palette();
    let mut entries = [[0_u8; 3]; PALETTE_SIZE];

    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = rgb.color(index as u8);
    }

    // Two distinct indices with the same preview colour.
    entries[1] = [10, 20, 30];
    entries[2] = [10, 20, 30];
    rgb = PreviewPalette::from_rgb(entries);

    let source = frame(2, 1, vec![Some(1), Some(2)]);
    let picture = vec![[10, 20, 30, 255], [10, 20, 30, 255]].concat();

    let asset = quantize_external("TANK", 0, &source, 1, &picture, &rgb, false).unwrap();

    assert_eq!(asset.rgba[0], 1, "the smaller index wins a colour tie");
    assert_eq!(asset.rgba[4], 1, "and it wins for every tied texel");
}

#[test]
fn external_quantization_requires_the_exact_xs_size() {
    let source = frame(2, 1, vec![Some(1), Some(2)]);
    let picture = vec![0_u8; 2 * 1 * 4];

    assert!(quantize_external("TANK", 0, &source, 2, &picture, &palette(), false).is_err());
    assert!(quantize_external("TANK", 0, &source, 1, &picture, &palette(), false).is_ok());
}

#[test]
fn error_diffusion_never_leaves_the_source_index_set() {
    let mut pixels = Vec::new();

    for y in 0..4 {
        for x in 0..4 {
            pixels.push(Some(if (x + y) % 2 == 0 { 5 } else { 9 }));
        }
    }

    let source = frame(4, 4, pixels);
    let origin = frame_index_set(&source);
    let preview = preview_rgba(&source, &palette());
    let upscaled = xbrz_upscale(&preview, 4, 4, 2).unwrap();
    let width = 8;
    let height = 8;

    let plain = quantize_rgba(&upscaled, width, height, &source, 2, &palette(), false).unwrap();
    let diffused = quantize_rgba(&upscaled, width, height, &source, 2, &palette(), true).unwrap();

    assert_eq!(plain.len(), diffused.len());

    for (texel, (left, right)) in plain
        .chunks_exact(4)
        .zip(diffused.chunks_exact(4))
        .enumerate()
    {
        assert_eq!(
            left[3], right[3],
            "diffusion must not move coverage ({texel})"
        );
        assert!(
            origin[usize::from(right[0])],
            "diffused index {} at texel {texel} is outside the source set",
            right[0]
        );
    }

    // The checkerboard is exactly representable, so the diffusion variant is
    // allowed to stay identical; the property under test is containment.
}

#[test]
fn the_background_outside_the_original_silhouette_never_becomes_an_index() {
    // Source: 2x1, only the left texel painted (index 5). At x2 the accepted map
    // is 4x2: the left block is covered, the right block is not.
    let source = frame(2, 1, vec![Some(5), None]);
    let palette = palette();
    let inside = palette.rgba(5);

    // Two AI pictures that agree inside the silhouette but use completely
    // different fills outside it: opaque magenta (the default preview) and an
    // arbitrary hidden colour. The fill must not reach the index map.
    let mut magenta = Vec::new();
    let mut hidden = Vec::new();

    for _y in 0..2 {
        for x in 0..4 {
            if x < 2 {
                magenta.extend_from_slice(&inside);
                hidden.extend_from_slice(&inside);
            } else {
                magenta.extend_from_slice(&[255, 0, 255, 255]);
                hidden.extend_from_slice(&[17, 200, 31, 255]);
            }
        }
    }

    let from_magenta = quantize_rgba(&magenta, 4, 2, &source, 2, &palette, false).unwrap();
    let from_hidden = quantize_rgba(&hidden, 4, 2, &source, 2, &palette, false).unwrap();

    assert_eq!(
        from_magenta, from_hidden,
        "the fill outside the original silhouette must not influence the result"
    );

    for (texel, pixel) in from_magenta.chunks_exact(4).enumerate() {
        let x = texel % 4;

        if x < 2 {
            assert_eq!(pixel[0], 5, "the painted block keeps the source index");
            assert_eq!(pixel[3], 255, "and the original coverage");
        } else {
            assert_eq!(pixel, &[0, 0, 0, 0], "the transparent block is zeroed");
        }
    }
}

#[test]
fn xbrz_only_runs_at_x2_or_x4() {
    let rgba = vec![0_u8; 2 * 2 * 4];

    assert!(xbrz_upscale(&rgba, 2, 2, 2).is_ok());
    assert!(xbrz_upscale(&rgba, 2, 2, 4).is_ok());
    assert!(xbrz_upscale(&rgba, 2, 2, 3).is_err());
}
