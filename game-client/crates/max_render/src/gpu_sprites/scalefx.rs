//! ScaleFX v1 on the palette-index channel
//! (`docs/graphics/pixelart-upscaling.md` §4.4, P0).
//!
//! This is the CPU golden of the shader's ScaleFX branch. The rule compares
//! palette indices, never RGB: a chamfered sub-texel copies the index of a
//! covered neighbour, and the palette LUT runs afterwards. Team colours,
//! brightness and palette cycles therefore stay untouched, and the upscaled
//! structure is independent of the LUT.
//!
//! The coverage gate is the silhouette guard. A corner is cut only when the
//! centre texel and the copied neighbour are covered (`coverage >=
//! [`SCALEFX_COVERAGE_THRESHOLD`]`), so a corner can never pull a transparent
//! neighbour's index into the picture. The output coverage is the exact
//! nearest upscale of the source coverage: the upscaler changes colour
//! structure, never the silhouette.
//!
//! Geometry (`scale = S`): every source texel becomes an `S × S` block. A
//! corner of the block is a right triangle of `cut = max(S / 2, 1)` sub-texels
//! along each side, and it takes the agreed neighbour index when the ScaleFX
//! corner rule holds (`up == left != down` and `up != right` for top-left and
//! its rotations). At `S = 2` the chamfer is one texel (the EPX/Scale2x rule);
//! at `S = 4` it is three texels. Out-of-map neighbours replicate the edge,
//! matching the clamp-to-edge sampler of the shader.

use crate::hd_sprites::HdIndexMap;

/// Smallest coverage byte of a texel that may take part in a corner cut.
/// The shader gates `u_index.A` at `0.5`; `128 / 255` crosses that threshold
/// and `127 / 255` does not, so both sides agree on every coverage byte.
pub const SCALEFX_COVERAGE_THRESHOLD: u8 = 128;

/// Smallest factor the block rule is defined for (`×1` is the source itself).
pub const SCALEFX_MIN_FACTOR: u32 = 2;

/// Upscales one index map by `factor` with the ScaleFX corner chamfer.
///
/// Returns `None` for a factor below [`SCALEFX_MIN_FACTOR`] or when the output
/// dimensions overflow. The output payload comes only from the centre or a
/// covered neighbour, and the output coverage is the exact nearest upscale of
/// the source coverage.
pub fn scalefx_index(map: &HdIndexMap, factor: u32) -> Option<HdIndexMap> {
    if factor < SCALEFX_MIN_FACTOR {
        return None;
    }

    let factor = factor as usize;
    let width = map.width() as usize;
    let height = map.height() as usize;
    let out_width = width.checked_mul(factor)?;
    let out_height = height.checked_mul(factor)?;
    let out_texels = out_width.checked_mul(out_height)?;
    let last_x = width as isize - 1;
    let last_y = height as isize - 1;
    let payload_at = |x: isize, y: isize| -> u8 {
        let x = x.clamp(0, last_x) as u32;
        let y = y.clamp(0, last_y) as u32;

        map.payload(x, y).unwrap_or(0)
    };
    let coverage_at = |x: isize, y: isize| -> u8 {
        let x = x.clamp(0, last_x) as u32;
        let y = y.clamp(0, last_y) as u32;

        map.coverage(x, y).unwrap_or(0)
    };
    let covered = |x: isize, y: isize| coverage_at(x, y) >= SCALEFX_COVERAGE_THRESHOLD;
    let cut = (factor / 2).max(1) as isize;
    let last_sub = factor as isize - 1;
    let mut payload = vec![0_u8; out_texels];
    let mut coverage = vec![0_u8; out_texels];

    for y in 0..height {
        for x in 0..width {
            let (xi, yi) = (x as isize, y as isize);
            let centre_payload = payload_at(xi, yi);
            let centre_coverage = coverage_at(xi, yi);
            let up = payload_at(xi, yi - 1);
            let right = payload_at(xi + 1, yi);
            let left = payload_at(xi - 1, yi);
            let down = payload_at(xi, yi + 1);
            // A corner may cut only when the centre and the copied neighbour
            // are covered. The rules are the four rotations of the EPX corner
            // rule, evaluated on raw palette indices.
            let corners = [
                (covered(xi, yi - 1) && left == up && left != down && up != right).then_some(up),
                (covered(xi + 1, yi) && up == right && up != left && right != down)
                    .then_some(right),
                (covered(xi - 1, yi) && down == left && down != right && left != up)
                    .then_some(left),
                (covered(xi + 1, yi) && right == down && right != up && down != left)
                    .then_some(right),
            ];
            let centre_covered = centre_coverage >= SCALEFX_COVERAGE_THRESHOLD;

            for sy in 0..factor {
                for sx in 0..factor {
                    let (sx, sy) = (sx as isize, sy as isize);
                    let corner = if sx + sy < cut {
                        0
                    } else if (last_sub - sx) + sy < cut {
                        1
                    } else if sx + (last_sub - sy) < cut {
                        2
                    } else if (last_sub - sx) + (last_sub - sy) < cut {
                        3
                    } else {
                        usize::MAX
                    };
                    let chosen = if centre_covered {
                        corners
                            .get(corner)
                            .copied()
                            .flatten()
                            .unwrap_or(centre_payload)
                    } else {
                        centre_payload
                    };
                    let at = (y * factor + sy as usize) * out_width + (x * factor + sx as usize);

                    payload[at] = chosen;
                    coverage[at] = centre_coverage;
                }
            }
        }
    }

    HdIndexMap::from_indices(out_width as u32, out_height as u32, payload, coverage)
}

#[cfg(test)]
#[path = "scalefx_tests.rs"]
mod tests;
