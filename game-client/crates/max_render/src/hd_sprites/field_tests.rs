//! Unit tests of the SDF shader-contract reference and the frame type.

use super::*;

fn field(width: u32, height: u32, bytes: Vec<u8>) -> SdfField {
    SdfField::from_distance(width, height, bytes).expect("valid field")
}

/// The 3×3 lone-pixel field of the sdfgen golden vector: centre `143` (inside),
/// 4-neighbours `112`, corners `105`.
fn lone_pixel() -> SdfField {
    field(3, 3, vec![105, 112, 105, 112, 143, 112, 105, 112, 105])
}

#[test]
fn sampling_at_a_texel_centre_returns_the_texel_verbatim() {
    let field = lone_pixel();

    for y in 0..3 {
        for x in 0..3 {
            let u = (x as f32 + 0.5) / 3.0;
            let v = (y as f32 + 0.5) / 3.0;
            let expected = f32::from(field.sample(x, y).unwrap()) / 255.0;

            assert!(
                (sdf_sample(&field, u, v) - expected).abs() < 1e-6,
                "texel ({x},{y}) must be sampled verbatim"
            );
        }
    }
}

#[test]
fn the_bilinear_sample_is_the_contour_between_inside_and_outside() {
    let field = lone_pixel();
    let centre_row = 1.5 / 3.0;

    // Halfway between the covered centre (143) and the right neighbour (112):
    // (143 + 112) / 2 / 255 = 0.5.
    let sampled = sdf_sample(&field, 2.0 / 3.0, centre_row);

    assert!(
        (sampled - SDF_CONTOUR).abs() < 1e-6,
        "the contour is at 0.5, sampled {sampled}"
    );
    assert!(
        sdf_sample(&field, 0.5 / 3.0, centre_row) < SDF_CONTOUR,
        "the adjacent outside texel is below the contour"
    );
}

#[test]
fn clamping_keeps_the_edge_texels() {
    let field = lone_pixel();

    assert_eq!(sdf_sample(&field, -1.0, -1.0), 105.0 / 255.0);
    assert_eq!(sdf_sample(&field, 2.0, 2.0), 105.0 / 255.0);
    assert_eq!(sdf_sample(&field, 0.0, 0.0), 105.0 / 255.0);
    assert_eq!(sdf_sample(&field, 1.0, 1.0), 105.0 / 255.0);
}

#[test]
fn the_hard_threshold_reproduces_the_binary_mask() {
    let field = lone_pixel();

    for y in 0..3 {
        for x in 0..3 {
            let sd = f32::from(field.sample(x, y).unwrap()) / 255.0;
            let expected = if (x, y) == (1, 1) { 1.0 } else { 0.0 };

            assert_eq!(sdf_hard_coverage(sd), expected, "texel ({x},{y})");
        }
    }
}

#[test]
fn smooth_coverage_uses_the_contour_and_clamps_the_band_to_one_texel() {
    assert_eq!(sdf_smooth_coverage(SDF_CONTOUR, 0.0, SDF_MAX_WIDTH), 0.5);
    assert_eq!(
        sdf_smooth_coverage(SDF_CONTOUR + SDF_MAX_WIDTH, 1.0, SDF_MAX_WIDTH),
        1.0,
        "above the band the pixel is fully covered"
    );
    assert_eq!(
        sdf_smooth_coverage(SDF_CONTOUR - SDF_MAX_WIDTH, 1.0, SDF_MAX_WIDTH),
        0.0,
        "below the band the pixel is fully transparent"
    );

    // A huge screen-space derivative is capped at one source texel, not at
    // the derivative: the band stays SDF_MAX_WIDTH wide.
    let at_contour = sdf_smooth_coverage(SDF_CONTOUR, 10.0, SDF_MAX_WIDTH);
    assert!((at_contour - 0.5).abs() < 1e-6);
    let inside = sdf_smooth_coverage(SDF_CONTOUR + 0.375 * SDF_MAX_WIDTH, 10.0, SDF_MAX_WIDTH);
    assert!((inside - 0.875).abs() < 1e-6);
}

#[test]
fn the_edge_mode_selects_hard_or_smooth() {
    // 2×1 field: a covered texel (143) next to an outside one (112). At
    // texel-index coordinate x = 0.25 the bilinear sample is
    // (0.75 · 143 + 0.25 · 112) / 255 ≈ 0.5304, i.e. above the contour but
    // inside the smoothing band (1/16 normalized): hard = 1, smooth < 1.
    let field = field(2, 1, vec![143, 112]);
    let u = (0.25 + 0.5) / 2.0;

    assert_eq!(
        sdf_coverage(&field, u, 0.5, SdfEdgeMode::Hard, 0.0),
        1.0,
        "hard threshold snaps to the covered side"
    );
    let smooth = sdf_coverage(&field, u, 0.5, SdfEdgeMode::Smooth, 1.0);
    assert!(
        smooth > 0.9 && smooth < 1.0,
        "smooth coverage at the band edge is {smooth}"
    );
}

#[test]
fn an_hd_sdf_frame_keeps_the_original_hot_spot_and_size() {
    let frame = HdSdfFrame::new(lone_pixel(), -2, 7);

    assert_eq!(frame.hot_spot(), (-2, 7));
    assert_eq!((frame.width(), frame.height()), (3, 3));
    assert_eq!(
        frame.field().distance(),
        &[105, 112, 105, 112, 143, 112, 105, 112, 105]
    );
}
