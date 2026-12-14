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

/// The cycle groups of the sprite gate are the game's own ranges below slot 32
/// (`World::InitColorCycles`): the light/beacon `9..16` and smoke `17..31` slots.
#[test]
fn the_sprite_cycle_groups_are_the_light_and_smoke_ranges() {
    let expected: Vec<(u8, u8)> = max_render::palette::COLOR_CYCLES
        .iter()
        .filter(|cycle| cycle.end_index < 32)
        .map(|cycle| (cycle.start_index, cycle.end_index))
        .collect();

    assert_eq!(expected, SPRITE_CYCLE_RANGES.to_vec());
}

/// Painted pixels are counted per cycle group; transparent texels and indices
/// outside the cycle ranges do not contribute.
#[test]
fn frame_cycle_groups_count_only_the_cycle_slots() {
    let source = frame(
        6,
        1,
        vec![Some(9), Some(25), Some(23), Some(200), Some(20), Some(9)],
    );

    assert_eq!(frame_cycle_groups(&source), [2, 0, 1, 1, 1, 0]);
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

/// A palette whose animated slot and body slot share an exact colour — the
/// `(12,12,12)` duplicate of `FRAMEPIC` (`19`/`23`/`25` vs `207`).
fn duplicate_tie_palette(body: u8, cycles: &[u8], colour: [u8; 3]) -> PreviewPalette {
    let mut entries = [[0_u8; 3]; PALETTE_SIZE];

    for (index, entry) in entries.iter_mut().enumerate() {
        *entry = [index as u8, 0, 0];
    }

    entries[usize::from(body)] = colour;

    for index in cycles {
        entries[usize::from(*index)] = colour;
    }

    PreviewPalette::from_rgb(entries)
}

/// The exact `×2` nearest upscale of a frame's preview (no blend, so every
/// texel keeps its anchor's colour). The quantizer's tie-break alone decides.
fn nearest_x2(frame: &SpriteFrame, palette: &PreviewPalette) -> Vec<u8> {
    let preview = preview_rgba(frame, palette);
    let width = usize::from(frame.width);
    let mut out = Vec::with_capacity(preview.len() * 4);

    for y in 0..usize::from(frame.height) * 2 {
        for x in 0..width * 2 {
            let at = ((y / 2) * width + x / 2) * 4;

            out.extend_from_slice(&preview[at..at + 4]);
        }
    }

    out
}

/// `glow-clan-landing.md` §1.2/§1.4: on a colour tie the **anchor's** class wins.
/// A body texel stays static even though a cycle slot carries the same colour,
/// and a light texel stays in its cycle range; without the class tie-break the
/// entire factory body landed in the animated range and "glowed" in HD.
#[test]
fn a_colour_tie_keeps_the_body_static_and_the_lights_animated() {
    let palette = duplicate_tie_palette(207, &[19, 23, 25], [12, 12, 12]);
    let source = frame(2, 1, vec![Some(207), Some(19)]);
    let picture = nearest_x2(&source, &palette);

    let quantized = quantize_rgba(&picture, 4, 2, &source, 2, &palette, false).unwrap();

    for (texel, pixel) in quantized.chunks_exact(4).enumerate() {
        let anchor = if texel % 4 < 2 { 207 } else { 19 };

        assert_eq!(
            pixel[0], anchor,
            "texel {texel} must stay in the class of its source anchor"
        );
        assert_eq!(pixel[3], 255, "coverage");
    }
}

/// `glow-clan-landing.md` §1.4: two cyclic candidates still break the tie by the
/// smaller index — the class rule only separates a cycle candidate from a static
/// one, it does not reorder the cycle ranges.
#[test]
fn a_tie_between_two_cycle_slots_keeps_the_smaller_index() {
    let palette = duplicate_tie_palette(207, &[19, 23], [12, 12, 12]);
    let source = frame(2, 1, vec![Some(23), Some(19)]);
    let picture = nearest_x2(&source, &palette);

    let quantized = quantize_rgba(&picture, 4, 2, &source, 2, &palette, false).unwrap();

    for pixel in quantized.chunks_exact(4) {
        assert_eq!(
            pixel[0], 19,
            "both candidates are cyclic, so the smaller index wins as before"
        );
    }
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

/// The 3×3 frame of the corner tests: the centre pixel sits on a top-left
/// corner, its up and left neighbours agree (`4`) while right (`5`) and down
/// (`6`) differ, so the EPX top-left rule has to fire.
fn corner_frame() -> SpriteFrame {
    frame(
        3,
        3,
        vec![
            Some(7),
            Some(4),
            Some(8),
            Some(4),
            Some(9),
            Some(5),
            Some(8),
            Some(6),
            Some(7),
        ],
    )
}

#[test]
fn epx_and_scalefx_cut_the_diagonal_corner_at_both_factors() {
    let palette = palette();
    let source = corner_frame();
    let pixels = pack_rgba(&preview_rgba(&source, &palette));

    for (scaler, factor) in [
        (AlgorithmScaler::Epx, 2),
        (AlgorithmScaler::Epx, 4),
        (AlgorithmScaler::ScaleFx, 2),
        (AlgorithmScaler::ScaleFx, 4),
    ] {
        let rgba =
            algorithm_upscale(scaler, &preview_rgba(&source, &palette), 3, 3, factor).unwrap();
        let width = (3 * factor) as usize;
        let texel = |x: usize, y: usize| -> [u8; 4] {
            let at = (y * width + x) * 4;

            [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
        };

        // The centre pixel is block (1, 1): at the top-left corner of the block
        // the up neighbour's colour wins, the rest of the block stays the centre.
        assert_eq!(
            texel(factor as usize, factor as usize),
            palette.rgba(4),
            "{scaler:?} x{factor}: top-left texel of the centre block"
        );
        assert_eq!(
            texel(2 * factor as usize - 1, 2 * factor as usize - 1),
            palette.rgba(9),
            "{scaler:?} x{factor}: bottom-right texel of the centre block"
        );

        // The upscale never invents a colour: every texel is a preview colour
        // (both scalers only copy a neighbour, they never blend).
        let known: Vec<u32> = pixels.clone();
        let produced: Vec<u32> = pack_rgba(&rgba);

        assert!(
            produced.iter().all(|pixel| known.contains(pixel)),
            "{scaler:?} x{factor} produced a colour the preview never had"
        );
    }
}

#[test]
fn a_flat_picture_survives_every_algorithmic_scaler_unchanged() {
    let palette = palette();
    let source = frame(4, 3, vec![Some(6); 12]);
    let preview = preview_rgba(&source, &palette);

    for scaler in AlgorithmScaler::ALL {
        for factor in [2, 4] {
            let rgba = algorithm_upscale(scaler, &preview, 4, 3, factor).unwrap();

            for texel in rgba.chunks_exact(4) {
                assert_eq!(
                    texel,
                    palette.rgba(6),
                    "{scaler:?} x{factor} changed a flat colour"
                );
            }
        }
    }
}

#[test]
fn the_algorithmic_scalers_are_deterministic() {
    // A deterministic pseudo-pattern (index = (x * 5 + y * 11) % 17): no clock,
    // no random source — the same call must return the same bytes twice.
    let palette = palette();
    let mut pixels = Vec::new();

    for y in 0..6 {
        for x in 0..7 {
            pixels.push(Some(((x * 5 + y * 11) % 17) as u8));
        }
    }

    let source = frame(7, 6, pixels);
    let preview = preview_rgba(&source, &palette);

    for scaler in AlgorithmScaler::ALL {
        for factor in [2, 4] {
            let first = algorithm_upscale(scaler, &preview, 7, 6, factor).unwrap();
            let second = algorithm_upscale(scaler, &preview, 7, 6, factor).unwrap();

            assert_eq!(first, second, "{scaler:?} x{factor} is not deterministic");
            assert_eq!(first.len(), 7 * 6 * 4 * (factor * factor) as usize);
        }
    }
}

#[test]
fn algorithmic_modes_keep_the_source_indices_and_the_exact_coverage() {
    // A 6×6 frame with a transparent border and four indices: the accepted map
    // must use only `frame_index_set` and the exact nearest silhouette.
    let mut pixels = Vec::new();

    for y in 0..6 {
        for x in 0..6 {
            let painted = (1..5).contains(&x) && (1..5).contains(&y);

            pixels.push(painted.then(|| match (x < 3, y < 3) {
                (true, true) => 1,
                (false, true) => 2,
                (true, false) => 3,
                (false, false) => 4,
            }));
        }
    }

    let source = frame(6, 6, pixels);
    let origin = frame_index_set(&source);

    for scaler in AlgorithmScaler::ALL {
        for factor in [2, 4] {
            let asset =
                algorithm_index_map("BOMBER", 0, &source, factor, &palette(), scaler).unwrap();

            assert_eq!(
                (asset.width, asset.height),
                (6 * factor, 6 * factor),
                "{scaler:?} x{factor}"
            );
            assert_eq!(asset.origin_indices, Some(origin));
            assert_eq!(asset.tag, format!("unit_sprite_BOMBER_000_x{factor}"));

            for (texel, pixel) in asset.rgba.chunks_exact(4).enumerate() {
                let x = texel as u32 % asset.width;
                let y = texel as u32 / asset.width;
                let source_x = x / factor;
                let source_y = y / factor;
                let painted = (1..5).contains(&source_x) && (1..5).contains(&source_y);

                if !painted {
                    assert_eq!(pixel, &[0, 0, 0, 0], "{scaler:?} x{factor} ({x}, {y})");
                    continue;
                }

                assert_eq!(pixel[3], 255, "coverage at ({x}, {y})");
                assert!(
                    origin[usize::from(pixel[0])],
                    "{scaler:?} x{factor}: index {} at ({x}, {y}) is outside the source set",
                    pixel[0]
                );
                assert_eq!(&pixel[1..3], &[0, 0], "G/B stay unused");
            }
        }
    }
}

/// P0 of `docs/graphics/pixelart-upscaling.md`: the runtime index-domain
/// `scalefx_index` must agree with the art-bank RGBA `scalefx_upscale` on an
/// opaque fixture (all five texels of the rule are covered there).
fn source_index_map(frame: &SpriteFrame) -> max_render::hd_sprites::HdIndexMap {
    let mut payload = Vec::new();
    let mut coverage = Vec::new();

    for pixel in &frame.pixels {
        match pixel {
            Some(index) => {
                payload.push(*index);
                coverage.push(255_u8);
            }
            None => {
                payload.push(0);
                coverage.push(0);
            }
        }
    }

    max_render::hd_sprites::HdIndexMap::from_indices(
        u32::from(frame.width),
        u32::from(frame.height),
        payload,
        coverage,
    )
    .expect("valid index map")
}

#[test]
fn the_runtime_scalefx_index_matches_the_art_bank_rgba_rule_on_an_opaque_fixture() {
    // The class-A corner fixture (`TANK`) frame 0 plus its preview palette.
    let sheet = max_assets::sprite::decode_sprite(include_bytes!(
        "../../../../game-client/crates/max_assets/tests/data/sprite_TANK.bin"
    ))
    .expect("decode the TANK fixture");
    let source = sheet.frame(0).expect("TANK frame 0");
    let palette = palette();
    let index_map = source_index_map(source);
    let preview = preview_rgba(source, &palette);

    // A fully opaque 3x3 frame: the RGBA rule and the index rule must agree
    // texel for texel, including the chamfer triangles.
    let opaque = frame(
        3,
        3,
        vec![
            Some(7),
            Some(4),
            Some(8),
            Some(4),
            Some(9),
            Some(5),
            Some(8),
            Some(6),
            Some(7),
        ],
    );
    let opaque_preview = preview_rgba(&opaque, &palette);

    for factor in [2_u32, 4] {
        let rgba = scalefx_upscale(&opaque_preview, 3, 3, factor).expect("x2/x4");
        let index_scaled =
            max_render::gpu_sprites::scalefx_index(&source_index_map(&opaque), factor)
                .expect("x2/x4");
        let width = 3 * factor;

        for y in 0..3 * factor {
            for x in 0..width {
                let at = ((y * width + x) * 4) as usize;
                let index = index_scaled
                    .payload(x, y)
                    .expect("scaled payload in bounds");

                assert_eq!(
                    &rgba[at..at + 4],
                    palette.rgba(index),
                    "x{factor} opaque frame at ({x}, {y})"
                );
            }
        }

        // The real class-A frame has a transparent background, so the RGBA
        // reference may copy a transparent neighbour into an edge corner. The
        // runtime rule is coverage-gated; it must still equal the reference
        // wherever the centre and all four neighbours are painted.
        let preview_width = usize::from(source.width);
        let preview_height = usize::from(source.height);
        let rgba = scalefx_upscale(
            &preview,
            preview_width as u32,
            preview_height as u32,
            factor,
        )
        .expect("x2/x4");
        let index_scaled =
            max_render::gpu_sprites::scalefx_index(&index_map, factor).expect("x2/x4");
        let output_width = preview_width * factor as usize;

        for y in 0..preview_height {
            for x in 0..preview_width {
                let opaque_interior = (y.saturating_sub(1)..=y + 1).all(|ny| {
                    (x.saturating_sub(1)..=x + 1)
                        .all(|nx| source.pixel(nx as u32, ny as u32).is_some())
                });

                if !opaque_interior {
                    continue;
                }

                for sy in 0..factor as usize {
                    for sx in 0..factor as usize {
                        let ox = x * factor as usize + sx;
                        let oy = y * factor as usize + sy;
                        let at = (oy * output_width + ox) * 4;
                        let index = index_scaled
                            .payload(ox as u32, oy as u32)
                            .expect("scaled payload in bounds");

                        assert_eq!(
                            &rgba[at..at + 4],
                            palette.rgba(index),
                            "x{factor} TANK interior at ({ox}, {oy})"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn each_scaler_declares_its_supported_factors() {
    let preview = vec![0_u8; 4 * 4 * 4];

    for factor in [2, 4] {
        assert!(epx_upscale(&preview, 4, 4, factor).is_ok());
        assert!(scalefx_upscale(&preview, 4, 4, factor).is_ok());
        assert!(hqx_upscale(&preview, 4, 4, factor).is_ok());
    }

    assert!(epx_upscale(&preview, 4, 4, 3).is_err());
    assert!(scalefx_upscale(&preview, 4, 4, 3).is_err());
    assert!(hqx_upscale(&preview, 4, 4, 3).is_ok(), "hq3x exists");
    assert!(hqx_upscale(&preview, 4, 4, 5).is_err());
    assert!(hqx_upscale(&preview, 4, 4, 2).unwrap().len() == 4 * 4 * 4 * 4);
}
