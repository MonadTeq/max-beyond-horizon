//! The deterministic signed-distance transform (G1 of
//! `docs/graphics/sdf-pipeline-design.md`).
//!
//! The field is the signed distance of the binary coverage mask: `inside > 0`,
//! `outside < 0`, `0` at the contour midpoint. The implementation is the
//! two-pass 8SSEDT / Felzenszwalb–Huttenlocher squared-Euclidean distance
//! transform, single-threaded, in `f64`; the quantized R8 value is
//! `round_ties_even(((sd + SPREAD) / (2 * SPREAD)) * 255)`, clamped to
//! `[0, 255]`. `0.5` (the R8 value `128/255` at the nearest, `127.5/255` at the
//! exact midpoint) is the contour.

/// Spread in source pixels; the field normalizes `[-SPREAD, +SPREAD]` to
/// `[0, 1]`.
pub const SPREAD: f64 = 8.0;

/// Large finite non-site cost. It must be finite: with `f64::INFINITY` the
/// parabola-intersection step computes `INF - INF = NaN` for two consecutive
/// non-sites and corrupts the lower envelope. Any real squared distance is
/// `<= (W-1)^2 + (H-1)^2`, far below `1e20`, so the sentinel never wins a
/// genuine minimum.
pub const SITE: f64 = 1e20;

/// One-pixel (4-neighbour) squared-Euclidean distance transform, lower-envelope
/// form of Felzenszwalb–Huttenlocher (2012). `src[i] == 0.0` marks a site,
/// `src[i] == SITE` marks a non-site; `dst[i]` receives the squared distance to
/// the nearest site.
pub fn edt_1d(src: &[f64], dst: &mut [f64]) {
    let n = src.len();
    assert_eq!(
        dst.len(),
        n,
        "edt_1d: source and destination lengths differ"
    );
    if n == 0 {
        return;
    }

    let mut v = vec![0_usize; n];
    let mut z = vec![0.0_f64; n + 1];
    let mut k = 0;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;

    for q in 1..n {
        let fq = src[q] + (q * q) as f64;
        let mut s = (fq - (src[v[k]] + (v[k] * v[k]) as f64)) / (2.0 * (q - v[k]) as f64);
        while s <= z[k] {
            k -= 1;
            s = (fq - (src[v[k]] + (v[k] * v[k]) as f64)) / (2.0 * (q - v[k]) as f64);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }

    k = 0;
    for (q, out) in dst.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let d = q as f64 - v[k] as f64;
        *out = d * d + src[v[k]];
    }
}

/// Signed distance of a binary coverage mask: `> 0` inside, `< 0` outside,
/// `0` at the contour midpoint. Returns the **quantized** R8 field.
pub fn sdf_field(coverage: &[bool], w: u32, h: u32) -> Vec<u8> {
    let width = w as usize;
    let height = h as usize;
    let n = width * height;
    assert_eq!(
        coverage.len(),
        n,
        "sdf_field: coverage has {} pixels, expected {n} for {w}x{h}",
        coverage.len()
    );
    if n == 0 {
        return Vec::new();
    }

    let inf = SITE;

    // Site cost arrays: g_in[i] == 0 on covered pixels, g_out[i] == 0 outside.
    let mut g_in = vec![inf; n];
    let mut g_out = vec![inf; n];
    for (i, &covered) in coverage.iter().enumerate() {
        if covered {
            g_in[i] = 0.0;
        } else {
            g_out[i] = 0.0;
        }
    }

    // Pass 1: rows. Pass 2: columns (transposed). The squared EDT is separable.
    let mut r_in = vec![inf; n];
    let mut r_out = vec![inf; n];
    let mut c_in = vec![inf; n];
    let mut c_out = vec![inf; n];
    for y in 0..height {
        let start = y * width;
        edt_1d(&g_in[start..start + width], &mut r_in[start..start + width]);
        edt_1d(
            &g_out[start..start + width],
            &mut r_out[start..start + width],
        );
    }
    for x in 0..width {
        let (mut col_in, mut col_out) = (vec![inf; height], vec![inf; height]);
        for y in 0..height {
            col_in[y] = r_in[y * width + x];
            col_out[y] = r_out[y * width + x];
        }
        let (mut d_in, mut d_out) = (vec![0.0; height], vec![0.0; height]);
        edt_1d(&col_in, &mut d_in);
        edt_1d(&col_out, &mut d_out);
        for y in 0..height {
            c_in[y * width + x] = d_in[y];
            c_out[y * width + x] = d_out[y];
        }
    }

    // Signed: inside positive (distance to the nearest outside), outside
    // negative (distance to the nearest inside).
    let mut field = vec![0_u8; n];
    for i in 0..n {
        let sd = c_out[i].sqrt() - c_in[i].sqrt();
        let v = ((sd + SPREAD) / (2.0 * SPREAD)) * 255.0;
        field[i] = (v.round_ties_even() as i64).clamp(0, 255) as u8;
    }
    field
}

/// Hard-threshold coverage of a quantized field: the shader's
/// `step(0.5, byte / 255.0)` at integer zoom. `true` = covered.
pub fn hard_coverage(field: &[u8]) -> Vec<bool> {
    field
        .iter()
        .map(|&byte| f32::from(byte) / 255.0 >= 0.5)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_CENTRE: u8 = 143;
    const GOLDEN_ORTHOGONAL: u8 = 112;
    const GOLDEN_CORNER: u8 = 105;

    fn lone_pixel() -> ([bool; 9], Vec<u8>) {
        let mut mask = [false; 9];
        mask[4] = true;
        (mask, sdf_field(&mask, 3, 3))
    }

    #[test]
    fn the_contour_is_at_0_5_and_inside_is_above_outside_is_below() {
        let (mask, field) = lone_pixel();

        assert_eq!(field[4], GOLDEN_CENTRE, "centre (inside)");
        for index in [1, 3, 5, 7] {
            assert_eq!(field[index], GOLDEN_ORTHOGONAL, "4-neighbour {index}");
        }
        for index in [0, 2, 6, 8] {
            assert_eq!(field[index], GOLDEN_CORNER, "corner {index}");
        }
        assert!(f32::from(GOLDEN_CENTRE) / 255.0 > 0.5);
        assert!(f32::from(GOLDEN_ORTHOGONAL) / 255.0 < 0.5);
        assert!(f32::from(GOLDEN_CORNER) / 255.0 < 0.5);
        assert_eq!(hard_coverage(&field), mask);
    }

    #[test]
    fn the_field_is_zero_distance_at_the_contour_midpoint() {
        let (_, field) = lone_pixel();

        // Bilinear sample halfway between the centre and its right neighbour:
        // (143 + 112) / 2 / 255 = 0.5 — the AA band straddles the contour.
        let contour = (f32::from(field[4]) + f32::from(field[5])) / 2.0 / 255.0;

        assert!((contour - 0.5).abs() < 1e-6, "contour is {contour}");
    }

    #[test]
    fn sdf_is_translation_consistent() {
        let (mask, field) = lone_pixel();
        let (w, h) = (8_u32, 8_u32);
        let offset = (2_usize, 1_usize);
        let mut shifted = vec![false; (w * h) as usize];
        for y in 0..3 {
            for x in 0..3 {
                shifted[(y + offset.1) * w as usize + x + offset.0] = mask[y * 3 + x];
            }
        }
        let shifted_field = sdf_field(&shifted, w, h);

        for y in 0..3 {
            for x in 0..3 {
                assert_eq!(
                    field[y * 3 + x],
                    shifted_field[(y + offset.1) * w as usize + x + offset.0],
                    "pixel ({x},{y}) after the integer shift"
                );
            }
        }
    }

    #[test]
    fn quantization_is_deterministic() {
        let (mask, first) = lone_pixel();
        let second = sdf_field(&mask, 3, 3);

        assert_eq!(first, second);
    }

    #[test]
    fn empty_and_full_masks_are_the_field_extremes() {
        let empty = vec![false; 16];
        let full = vec![true; 16];

        assert_eq!(sdf_field(&empty, 4, 4), vec![0_u8; 16]);
        assert_eq!(sdf_field(&full, 4, 4), vec![255_u8; 16]);
    }

    #[test]
    fn edt_1d_is_the_squared_distance_to_the_nearest_site() {
        let src = [0.0, SITE, SITE, SITE, 0.0, SITE];
        let mut dst = [0.0; 6];

        edt_1d(&src, &mut dst);

        assert_eq!(dst, [0.0, 1.0, 4.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn the_hard_threshold_reproduces_a_binary_mask() {
        let mut mask = vec![false; 10 * 10];
        for y in 2..8 {
            for x in 3..7 {
                mask[y * 10 + x] = true;
            }
        }
        let field = sdf_field(&mask, 10, 10);

        assert_eq!(hard_coverage(&field), mask);
    }
}
