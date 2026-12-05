//! Unit tests of the UI tag parser and of the external-AI UI quantizer.

use crate::chrome::{self, Picture, UiQuantizeStats};
use crate::tile_scale::MapPalette;
use crate::ui::{parse_tag, QuantizeSummary};

/// A sparse palette: entries 10, 20 and 30 are `(i, 0, 0)`; everything else is
/// white, so the nearest search cannot accidentally find the AI value itself.
fn palette() -> MapPalette {
    let mut rgb = [[255_u8; 3]; 256];

    for index in [10_u8, 20, 30] {
        rgb[usize::from(index)] = [index, 0, 0];
    }

    MapPalette::from_rgb(rgb)
}

/// A 2×2 picture: palette 10, 20, cut-out, palette 30.
fn picture() -> Picture {
    Picture {
        name: "TESTPIC".to_string(),
        kind: max_assets::interface::UiImageKind::Simple,
        width: 2,
        height: 2,
        rgba: vec![10, 0, 0, 255, 20, 0, 0, 255, 0, 0, 0, 0, 30, 0, 0, 255],
        palette: palette(),
    }
}

#[test]
fn the_chrome_tag_round_trips() {
    assert_eq!(parse_tag("chrome_TANK_x2"), Some(("TANK", 2)));
    assert_eq!(parse_tag("chrome_CNCT_4W_x4"), Some(("CNCT_4W", 4)));
    assert_eq!(parse_tag("chrome_FRAMEPIC_x4"), Some(("FRAMEPIC", 4)));
    assert_eq!(parse_tag("unit_sprite_TANK_000_x4"), None);
    assert_eq!(parse_tag("chrome_TANK_x3"), None);
    assert_eq!(parse_tag("chrome__x2"), None);
}

#[test]
fn quantization_keeps_the_palette_and_the_source_mask() {
    // AI output 4×4: every covered source texel repeated 2×2, plus invented RGB
    // values that must snap to the nearest palette entry. The cut-out is magenta
    // in the AI picture and must not become a colour.
    let source = picture();
    let mut ai = vec![0_u8; 4 * 4 * 4];

    for y in 0..4usize {
        for x in 0..4usize {
            let at = (y * 4 + x) * 4;
            let source_x = x / 2;
            let source_y = y / 2;
            let source_at = (source_y * 2 + source_x) * 4;
            let value = match (source_x, source_y) {
                (0, 0) => 19,  // source 10, nearest palette entry 20 (Δ 10)
                (1, 0) => 21,  // source 20 (Δ 1)
                (0, 1) => 128, // cut-out: magenta, skipped
                _ => 27,       // source 30 (Δ 3)
            };

            if source.rgba[source_at + 3] == 0 {
                ai[at..at + 4].copy_from_slice(&[255, 0, 255, 255]);
            } else {
                ai[at..at + 4].copy_from_slice(&[value, 0, 0, 255]);
            }
        }
    }

    let (out, stats) = chrome::quantize_external(&source, 2, &ai).unwrap();

    assert_eq!(stats.covered, 12);
    assert_eq!(
        stats.exact, 8,
        "the first quadrant snapped to another entry"
    );
    assert_eq!(stats.coverage_mismatch, 0);
    assert_eq!(stats.palette_escapes, 0);
    assert_eq!(stats.max_delta, 10);
    assert_eq!(stats.source_indices, 3);
    assert_eq!(
        stats.result_indices, 2,
        "entry 10 does not survive the snap"
    );

    // Every output texel is a palette colour; the cut-out stays transparent.
    for (texel, expected_alpha) in out.chunks_exact(4).zip([
        255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255,
    ]) {
        assert_eq!(texel[3], expected_alpha);

        if texel[3] != 0 {
            assert!(source.palette.contains([texel[0], texel[1], texel[2]]));
        }
    }

    // The covered colours are the palette entries, not the AI values.
    assert_eq!(&out[0..3], &[20, 0, 0], "19 snapped to the nearest entry");
    assert_eq!(&out[(2) * 4..(2) * 4 + 3], &[20, 0, 0]);
    assert_eq!(&out[(10) * 4..(10) * 4 + 3], &[30, 0, 0]);
}

#[test]
fn an_exact_ai_picture_is_fully_exact() {
    let source = picture();
    let mut ai = vec![0_u8; 4 * 4 * 4];

    for y in 0..4usize {
        for x in 0..4usize {
            let at = (y * 4 + x) * 4;
            let source_at = ((y / 2) * 2 + (x / 2)) * 4;

            ai[at..at + 4].copy_from_slice(&source.rgba[source_at..source_at + 4]);
        }
    }

    // The cut-out is transparent in the AI picture as well.
    let (out, stats) = chrome::quantize_external(&source, 2, &ai).unwrap();

    assert_eq!(stats.exact, stats.covered);
    assert_eq!(stats.max_delta, 0);
    assert_eq!(stats.sum_delta, 0);
    assert_eq!(out, ai);
}

#[test]
fn a_wrong_size_is_an_error() {
    let source = picture();
    let error = chrome::quantize_external(&source, 2, &[0_u8; 16]).unwrap_err();

    assert!(error.to_string().contains("expected 4x4"));
}

#[test]
fn the_summary_aggregates_the_picture_lines() {
    let summary = QuantizeSummary {
        pictures: vec![
            UiQuantizeStats {
                covered: 10,
                exact: 4,
                sum_delta: 60,
                max_delta: 5,
                ..UiQuantizeStats::default()
            },
            UiQuantizeStats {
                covered: 30,
                exact: 6,
                sum_delta: 120,
                max_delta: 11,
                ..UiQuantizeStats::default()
            },
        ],
        ..QuantizeSummary::default()
    };

    assert_eq!(summary.covered(), 40);
    assert_eq!(summary.exact(), 10);
    assert_eq!(summary.max_delta(), 11);
    assert!((summary.mean_delta() - 180.0 / 120.0).abs() < 1e-9);
}
