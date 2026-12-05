//! The deterministic algorithmic scalers (EPX/Scale2x, ScaleFX, HQx) and their
//! index-map pipeline.
//!
//! Split from `scale` under HR-2.2; behaviour-neutral.

use super::quantize::quantized_asset;
use super::*;

/// A deterministic, non-AI pixel-art upscaler of the candidate sweep.
///
/// Each variant is a pure function of the preview pixels and the factor; none of
/// them reads a clock, a locale or a random source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlgorithmScaler {
    /// EPX / Scale2x (AdvMAME2x): the 2× corner rule; ×4 is two passes
    /// ("Scale4x").
    Epx,
    /// ScaleFX-family corner chamfer: the EPX corner rule over a triangular
    /// chamfer of the `S × S` block (its native 3×3 geometry generalised to the
    /// bank's ×2/×4).
    ScaleFx,
    /// hq2x / hq4x: Maxim Stepin's edge-directed rule tables (the `hqx` crate).
    Hqx,
}

impl AlgorithmScaler {
    /// Every scaler, in sweep order.
    pub const ALL: [Self; 3] = [Self::Epx, Self::ScaleFx, Self::Hqx];

    /// Stable name (`--sprite-mode`, report, `meta/recipe.json`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Epx => "epx",
            Self::ScaleFx => "scalefx",
            Self::Hqx => "hqx",
        }
    }
}

/// Packs an RGBA8 buffer into `0xAARRGGBB` words, the pixel form of both the
/// comparison test and the `hqx` crate.
pub(super) fn pack_rgba(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4)
        .map(|texel| u32::from_be_bytes([texel[3], texel[0], texel[1], texel[2]]))
        .collect()
}

/// Unpacks `0xAARRGGBB` words back into an RGBA8 buffer.
fn unpack_rgba(pixels: &[u32]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(pixels.len() * 4);

    for pixel in pixels {
        let [a, r, g, b] = pixel.to_be_bytes();

        rgba.extend_from_slice(&[r, g, b, a]);
    }

    rgba
}

/// One `2 ×` EPX / Scale2x pass over a packed picture.
///
/// The four sub-texels of a source pixel are the centre colour unless the two
/// neighbours of a corner agree and the pixel is not part of a straight line, in
/// which case the corner is cut to that neighbour colour (the classic Scale2x
/// rule). Out-of-image neighbours replicate the edge pixel, so the border of a
/// frame never picks up a colour from outside it.
fn epx_pass(src: &[u32], width: usize, height: usize) -> Vec<u32> {
    let stride = width * 2;
    let mut out = vec![0_u32; stride * height * 2];
    let at = |x: isize, y: isize| -> u32 {
        let x = x.clamp(0, width as isize - 1) as usize;
        let y = y.clamp(0, height as isize - 1) as usize;

        src[y * width + x]
    };

    for y in 0..height {
        for x in 0..width {
            let (xi, yi) = (x as isize, y as isize);
            let pixel = src[y * width + x];
            let (up, right, left, down) = (
                at(xi, yi - 1),
                at(xi + 1, yi),
                at(xi - 1, yi),
                at(xi, yi + 1),
            );

            // Top-left, top-right, bottom-left, bottom-right sub-texel.
            let mut block = [pixel; 4];

            if left == up && left != down && up != right {
                block[0] = up;
            }
            if up == right && up != left && right != down {
                block[1] = right;
            }
            if down == left && down != right && left != up {
                block[2] = left;
            }
            if right == down && right != up && down != left {
                block[3] = right;
            }

            let top = 2 * y * stride + 2 * x;
            out[top] = block[0];
            out[top + 1] = block[1];
            out[top + stride] = block[2];
            out[top + stride + 1] = block[3];
        }
    }

    out
}

/// EPX / Scale2x at ×2 and "Scale4x" (`epx_pass` twice) at ×4.
pub fn epx_upscale(rgba: &[u8], width: u32, height: u32, factor: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(
        factor == 2 || factor == 4,
        "EPX runs at x2 or x4, not x{factor}"
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );

    let mut pixels = pack_rgba(rgba);
    let (mut current_width, mut current_height) = (width as usize, height as usize);
    let passes = if factor == 4 { 2 } else { 1 };

    for _ in 0..passes {
        pixels = epx_pass(&pixels, current_width, current_height);
        current_width *= 2;
        current_height *= 2;
    }

    Ok(unpack_rgba(&pixels))
}

/// ScaleFX-family corner chamfer at an arbitrary factor.
///
/// Each source pixel becomes an `S × S` block of the centre colour. A corner of
/// the block is chamfered (a right triangle of `S / 2` texels along each side)
/// when the EPX corner rule holds: the two neighbours of that corner agree and
/// the opposite neighbours differ, so the pixel sits on a convex corner of an
/// edge. The chamfer takes the agreed neighbour colour, which turns a staircase
/// diagonal into a 45° cut at every factor instead of the blocky corner a plain
/// nearest upscale leaves. At ×2 the chamfer is a single texel and the rule is
/// exactly the class EPX/Scale2x rule; at ×4 the triangle is three texels per
/// corner.
fn scalefx_block(src: &[u32], width: usize, height: usize, factor: usize) -> Vec<u32> {
    let stride = width * factor;
    let mut out = vec![0_u32; stride * height * factor];
    let cut = (factor / 2).max(1);
    let at = |x: isize, y: isize| -> u32 {
        let x = x.clamp(0, width as isize - 1) as usize;
        let y = y.clamp(0, height as isize - 1) as usize;

        src[y * width + x]
    };

    for y in 0..height {
        for x in 0..width {
            let (xi, yi) = (x as isize, y as isize);
            let pixel = src[y * width + x];
            let (up, right, left, down) = (
                at(xi, yi - 1),
                at(xi + 1, yi),
                at(xi - 1, yi),
                at(xi, yi + 1),
            );
            // Corner colours in order: top-left, top-right, bottom-left,
            // bottom-right; `None` keeps the centre colour.
            let corners = [
                if left == up && left != down && up != right {
                    Some(up)
                } else {
                    None
                },
                if up == right && up != left && right != down {
                    Some(right)
                } else {
                    None
                },
                if down == left && down != right && left != up {
                    Some(left)
                } else {
                    None
                },
                if right == down && right != up && down != left {
                    Some(right)
                } else {
                    None
                },
            ];

            for sy in 0..factor {
                for sx in 0..factor {
                    let corner = if sx + sy < cut {
                        corners[0]
                    } else if (factor - 1 - sx) + sy < cut {
                        corners[1]
                    } else if sx + (factor - 1 - sy) < cut {
                        corners[2]
                    } else if (factor - 1 - sx) + (factor - 1 - sy) < cut {
                        corners[3]
                    } else {
                        None
                    };

                    out[(y * factor + sy) * stride + x * factor + sx] = corner.unwrap_or(pixel);
                }
            }
        }
    }

    out
}

/// ScaleFX-family corner chamfer at ×2/×4 (see [`scalefx_block`]).
pub fn scalefx_upscale(rgba: &[u8], width: u32, height: u32, factor: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(
        factor == 2 || factor == 4,
        "ScaleFX runs at x2 or x4, not x{factor}"
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );

    let pixels = pack_rgba(rgba);
    let out = scalefx_block(&pixels, width as usize, height as usize, factor as usize);

    Ok(unpack_rgba(&out))
}

/// hq2x / hq3x / hq4x over the packed preview (`0xAARRGGBB`).
///
/// The crate compares colours in an approximate YUV space (alpha ignored) and
/// interpolates all four channels from the 256-entry rule table, so a texel of
/// the result is generally a blend that the quantizer then maps to the nearest
/// source index.
pub fn hqx_upscale(rgba: &[u8], width: u32, height: u32, factor: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(
        (2..=4).contains(&factor),
        "HQx runs at x2, x3 or x4, not x{factor}"
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );

    let src = pack_rgba(rgba);
    let mut dst = vec![0_u32; src.len() * (factor * factor) as usize];

    match factor {
        2 => hqx::hq2x(&src, &mut dst, width, height),
        3 => hqx::hq3x(&src, &mut dst, width, height),
        4 => hqx::hq4x(&src, &mut dst, width, height),
        other => anyhow::bail!("HQx runs at x2, x3 or x4, not x{other}"),
    }

    Ok(unpack_rgba(&dst))
}

/// Runs one algorithmic scaler over an RGBA picture.
pub fn algorithm_upscale(
    scaler: AlgorithmScaler,
    rgba: &[u8],
    width: u32,
    height: u32,
    factor: u32,
) -> Result<Vec<u8>> {
    match scaler {
        AlgorithmScaler::Epx => epx_upscale(rgba, width, height, factor),
        AlgorithmScaler::ScaleFx => scalefx_upscale(rgba, width, height, factor),
        AlgorithmScaler::Hqx => hqx_upscale(rgba, width, height, factor),
    }
}

/// Algorithmic scaler + nearest-index quantize for one body frame.
///
/// The pipeline mirrors [`xbrz_index_map`]: the index map is expanded through the
/// palette, the scaled picture is quantized back to the source frame's own index
/// set, and the coverage is the exact nearest upscale of the original silhouette.
pub fn algorithm_index_map(
    resource: &str,
    index: usize,
    frame: &SpriteFrame,
    scale: u32,
    palette: &PreviewPalette,
    scaler: AlgorithmScaler,
) -> Result<Asset> {
    let preview = preview_rgba(frame, palette);
    let upscaled = algorithm_upscale(
        scaler,
        &preview,
        u32::from(frame.width),
        u32::from(frame.height),
        scale,
    )?;
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let quantized = quantize_rgba(&upscaled, width, height, frame, scale, palette, false)?;

    quantized_asset(resource, index, frame, scale, quantized)
}
