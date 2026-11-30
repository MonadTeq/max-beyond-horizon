//! Unit tests of the frame-to-frame palette stability gate (`art-bank::stability`).

use std::collections::BTreeMap;

use max_render::palette::PALETTE_SIZE;

use super::*;

/// A palette whose every entry is distinct, so a changed index is a changed colour.
fn test_palette() -> PreviewPalette {
    let mut rgb = [[0_u8; 3]; PALETTE_SIZE];

    for (index, color) in rgb.iter_mut().enumerate() {
        *color = [index as u8, 255, 0];
    }

    PreviewPalette::from_rgb(rgb)
}

/// A synthetic frame of `painted` texels of one palette index.
fn frame(tag: &str, index: u8, painted: usize) -> FrameHistogram {
    let mut rgba = Vec::with_capacity(painted * 4);

    for _ in 0..painted {
        rgba.extend_from_slice(&[index, 0, 0, 255]);
    }

    FrameHistogram::from_index_map(tag, painted.max(1) as u32, 1, &rgba, &test_palette())
        .expect("the synthetic frame is an index map")
}

#[test]
fn the_histogram_normalises_over_painted_texels_only() {
    let mut rgba = Vec::new();

    for _ in 0..3 {
        rgba.extend_from_slice(&[5, 0, 0, 255]);
    }
    for _ in 0..2 {
        rgba.extend_from_slice(&[6, 0, 0, 255]);
    }
    rgba.extend_from_slice(&[9, 0, 0, 0]);

    let histogram =
        FrameHistogram::from_index_map("unit_sprite_TANK_000_x4", 6, 1, &rgba, &test_palette())
            .unwrap();

    assert_eq!(histogram.painted, 5, "transparent texels do not count");
    assert_eq!(histogram.distinct_indices, 2);
    assert!((histogram.indices[5] - 0.6).abs() < 1e-12);
    assert!((histogram.indices[6] - 0.4).abs() < 1e-12);
    assert_eq!(histogram.indices[9], 0.0, "an unpainted index has no share");
    assert_eq!(histogram.colors.len(), 2);
    assert!((histogram.colors.values().sum::<f64>() - 1.0).abs() < 1e-12);
}

#[test]
fn a_picture_that_is_not_an_index_map_is_rejected() {
    let rgba = [5, 7, 0, 255];

    let error =
        FrameHistogram::from_index_map("unit_sprite_TANK_000_x4", 1, 1, &rgba, &test_palette())
            .unwrap_err();

    assert!(error.to_string().contains("not an index map"));
}

#[test]
fn the_total_variation_distance_is_bounded_and_symmetric() {
    let left = frame("unit_sprite_TANK_000_x4", 1, 16);
    let right = frame("unit_sprite_TANK_001_x4", 2, 16);

    assert!(
        (left.index_tv(&left)).abs() < 1e-12,
        "identical mixes are 0"
    );
    assert!(
        (left.index_tv(&right) - 1.0).abs() < 1e-12,
        "disjoint mixes are 1"
    );
    assert!((left.index_tv(&right) - right.index_tv(&left)).abs() < 1e-12);
    assert!((left.color_tv(&right) - 1.0).abs() < 1e-12);
}

#[test]
fn an_ai_series_that_flips_its_palette_between_frames_is_rejected() {
    // The identity animation does not change at all: every frame is one colour.
    let reference = BTreeMap::from([
        (0, frame("unit_sprite_BOMBER_000_x4", 1, 16)),
        (1, frame("unit_sprite_BOMBER_001_x4", 1, 16)),
        (2, frame("unit_sprite_BOMBER_002_x4", 1, 16)),
    ]);
    // The AI output alternates two indices on an otherwise unchanged frame.
    let ai = BTreeMap::from([
        (0, frame("unit_sprite_BOMBER_000_x4", 1, 16)),
        (1, frame("unit_sprite_BOMBER_001_x4", 2, 16)),
        (2, frame("unit_sprite_BOMBER_002_x4", 1, 16)),
    ]);

    let report = assess("BOMBER", 4, &reference, &ai, DEFAULT_FACTOR, DEFAULT_FLOOR);

    assert_eq!(report.pairs.len(), 2);
    assert!((report.identity_max).abs() < 1e-12);
    assert!((report.ai_max - 1.0).abs() < 1e-12);
    assert_eq!(report.over_limit_pairs(), 2);
    assert!(!report.passed(), "{:?}", report.failures);
}

#[test]
fn an_ai_series_that_follows_the_identity_baseline_passes() {
    // The identity animation itself changes colour on every frame, so its own
    // drift is the full distance 1.0; the identical AI series is inside 2x.
    let reference = BTreeMap::from([
        (0, frame("unit_sprite_BOMBER_000_x4", 1, 16)),
        (1, frame("unit_sprite_BOMBER_001_x4", 2, 16)),
        (2, frame("unit_sprite_BOMBER_002_x4", 3, 16)),
    ]);
    let ai = reference.clone();

    let report = assess("BOMBER", 4, &reference, &ai, DEFAULT_FACTOR, DEFAULT_FLOOR);

    assert_eq!(report.pairs.len(), 2);
    assert!((report.ai_max - 1.0).abs() < 1e-12);
    assert!(report.allowed_max >= 2.0);
    assert_eq!(report.over_limit_pairs(), 0);
    assert!(report.passed(), "{:?}", report.failures);
    assert!(
        (report.same_frame_max).abs() < 1e-12,
        "the AI is the identity"
    );
}

#[test]
fn missing_frames_are_reported() {
    let reference = BTreeMap::from([
        (0, frame("unit_sprite_BOMBER_000_x4", 1, 16)),
        (1, frame("unit_sprite_BOMBER_001_x4", 1, 16)),
    ]);
    let ai = BTreeMap::from([(0, frame("unit_sprite_BOMBER_000_x4", 1, 16))]);

    let report = assess("BOMBER", 4, &reference, &ai, DEFAULT_FACTOR, DEFAULT_FLOOR);

    assert_eq!(report.missing, vec!["unit_sprite_BOMBER_001_x4"]);
    assert!(!report.passed());
}

#[test]
fn a_frame_without_the_original_coverage_is_rejected() {
    let reference = BTreeMap::from([(0, frame("unit_sprite_BOMBER_000_x4", 1, 16))]);

    // Same size, but one texel is transparent: the painted count no longer equals
    // the original coverage.
    let mut rgba = Vec::new();

    for _ in 0..15 {
        rgba.extend_from_slice(&[1, 0, 0, 255]);
    }
    rgba.extend_from_slice(&[1, 0, 0, 0]);
    let ai = BTreeMap::from([(
        0,
        FrameHistogram::from_index_map("unit_sprite_BOMBER_000_x4", 16, 1, &rgba, &test_palette())
            .unwrap(),
    )]);

    let report = assess("BOMBER", 4, &reference, &ai, DEFAULT_FACTOR, DEFAULT_FLOOR);

    assert_eq!(report.coverage_mismatch.len(), 1);
    assert!(!report.passed());
}
