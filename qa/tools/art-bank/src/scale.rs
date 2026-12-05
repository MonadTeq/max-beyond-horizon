//! Index-domain scaling and quantization (Phase 1 of
//! `max-brh-docs/development/hd-art-production.md`).
//!
//! A unit sprite is not a picture: `R` is a palette index and `A` is coverage.
//! Upscaling it therefore cannot be a plain image resize:
//!
//! * **xBRZ** runs on a **preview** — every index expanded through the palette
//!   (identity LUT, full brightness) into an ordinary RGBA picture. xBRZ is an
//!   edge-directed algorithm: it preserves the block structure of pixel art, and
//!   its blend ratios are derived from the *existing* preview colours.
//! * The preview is mapped back to an index with **nearest-neighbour
//!   quantization over the source frame's own index set** (the plan's §3). xBRZ
//!   blends corner pixels, so a naive `R` channel upscale would invent indices;
//!   the quantizer is what makes gate G2 ("indices ⊆ source") hold by
//!   construction. The tie-break is deterministic: on equal RGB distance the
//!   candidate of the **same palette class as the texel's source anchor**
//!   (animated cycle slot or static slot) wins, and inside a class the smaller
//!   palette index. `FRAMEPIC` carries exact colour duplicates between body
//!   slots and the animated ranges (`19`/`23`/`25` and `207` are all
//!   `(12,12,12)`), so a plain smaller-index tie-break moved the whole factory
//!   body into the smoke cycles and the powered building "glowed" in HD
//!   (`analysis/glow-clan-landing.md` §1).
//! * **Coverage** (`A`) is not taken from xBRZ at all: it is the exact
//!   `×S` nearest upscale of the original frame's coverage (the plan's "силуэт без
//!   дрейфа"). Alpha blending at an edge cannot move the silhouette.
//!
//! The same quantizer serves an **external AI picture** (`art-bank quantize`):
//! Real-ESRGAN or any other non-deterministic upscaler may produce the RGBA
//! preview, but the bank only ever accepts indices of the source frame and the
//! original silhouette. Error diffusion is off by default; it is an explicit
//! option for an experiment, and it still cannot leave the index set.
//!
//! # Algorithmic (non-AI) scalers
//!
//! The owner rejected the trained-network upscalers (soft edges, invented
//! shading), so the tool also offers the classic deterministic pixel-art
//! algorithms behind `--sprite-mode`:
//!
//! * [`AlgorithmScaler::Epx`] — EPX / Scale2x (the 2× corner rule, also known as
//!   AdvMAME2x). ×4 is two passes of the same rule over the ×2 result, i.e. the
//!   published "Scale4x" composition.
//! * [`AlgorithmScaler::ScaleFx`] — the ScaleFX-family corner chamfer: the same
//!   corner rule applied over a triangular chamfer of the `S × S` output block
//!   instead of a single texel, so a diagonal edge is cut at 45° at any factor.
//! * [`AlgorithmScaler::Hqx`] — hq2x / hq4x (Maxim Stepin's rule tables, via the
//!   `hqx` crate: the port is checked against the reference C implementation and
//!   carries alpha through the blends).
//!
//! All three run on the same RGBA preview as xBRZ and are followed by the same
//! nearest-index quantizer, so an algorithmic mode is subject to the same gates
//! as xBRZ: indices come from the source frame, coverage is the exact nearest
//! silhouette. EPX and ScaleFX only ever copy an existing preview colour, so
//! their quantizer step is exact; HQx blends, so its output is approximated by
//! the nearest source index. No mode uses a random source or a clock, so every
//! run is bit-identical (the tests pin this).

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use max_assets::sprite::SpriteFrame;
use max_render::palette::{Palette, PALETTE_SIZE};

use crate::bank::{sprite_tag, Asset};

/// Palette used to render a preview of an index map, and to measure the RGB
/// distance of the quantizer.
///
/// It is the identity LUT at full brightness of the art plan: one RGB colour per
/// palette index, no team substitution, no palette cycles. Two indices that share
/// a colour are legitimate (the game palette has duplicates); the quantizer then
/// breaks the tie by the smaller index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPalette {
    rgb: [[u8; 3]; PALETTE_SIZE],
}

impl PreviewPalette {
    /// A preview palette from the client's palette snapshot.
    pub fn new(palette: &Palette) -> Self {
        let mut rgb = [[0_u8; 3]; PALETTE_SIZE];

        for (index, color) in rgb.iter_mut().enumerate() {
            *color = palette.rgb(index as u8);
        }

        Self { rgb }
    }

    /// A preview palette from explicit RGB entries (tests and synthetic subjects).
    pub fn from_rgb(rgb: [[u8; 3]; PALETTE_SIZE]) -> Self {
        Self { rgb }
    }

    /// RGB colour of one palette index.
    pub fn color(&self, index: u8) -> [u8; 3] {
        self.rgb[usize::from(index)]
    }

    /// RGBA colour of one palette index (alpha is the coverage, so a preview
    /// texel is opaque here and transparent by its absence).
    pub fn rgba(&self, index: u8) -> [u8; 4] {
        let [r, g, b] = self.color(index);

        [r, g, b, u8::MAX]
    }
}

/// The palette-cycle ranges of the original that a **unit sprite** frame can use:
/// the light/beacon (`9..=16`) and smoke (`17..=31`) slots of
/// `World::InitColorCycles` (`world.cpp:542-557`, `max_render::palette::COLOR_CYCLES`).
///
/// The water ranges `96..=127` are `.WRL` map-palette slots, not sprite colours, and
/// are not part of the sprite bank's colour contract.
pub const SPRITE_CYCLE_RANGES: [(u8, u8); 6] =
    [(9, 12), (13, 16), (17, 20), (21, 24), (25, 30), (31, 31)];

/// Painted source pixels of one frame inside each [`SPRITE_CYCLE_RANGES`] group.
///
/// The quantizer measures RGB distance, so two palette slots with the same preview
/// colour are interchangeable for it. When the preview is not the game's palette
/// (the `COLOR.PAL` magenta placeholder) every smoke shade ties and the lower index
/// wins — the source distribution over the cycle groups is then destroyed. This
/// count is the reference of gate G2''' (the bank keeps the group distribution).
pub fn frame_cycle_groups(frame: &SpriteFrame) -> [u32; SPRITE_CYCLE_RANGES.len()] {
    let mut counts = [0_u32; SPRITE_CYCLE_RANGES.len()];

    for index in frame.pixels.iter().flatten() {
        for (group, (start, end)) in SPRITE_CYCLE_RANGES.iter().enumerate() {
            if (*start..=*end).contains(index) {
                counts[group] += 1;
            }
        }
    }

    counts
}

/// The `A != 0` index set of a source frame.
///
/// Gate G2's reference. A quantized map may only use these indices — that is what
/// keeps team slots from "расползаться" (the plan's risk table).
pub fn frame_index_set(frame: &SpriteFrame) -> [bool; 256] {
    let mut present = [false; 256];

    for index in frame.pixels.iter().flatten() {
        present[usize::from(*index)] = true;
    }

    present
}

/// The colours of the source frame's index set, ascending by index.
///
/// Keeping the set sorted makes the nearest search and its tie-break
/// deterministic without an extra sort per texel: among candidates of the same
/// class the first one that reaches the minimum distance is always the smallest
/// index.
struct FrameColors {
    indices: Vec<u8>,
    colors: Vec<[u8; 3]>,
}

impl FrameColors {
    fn new(frame: &SpriteFrame, palette: &PreviewPalette) -> Self {
        let present = frame_index_set(frame);
        let mut indices = Vec::new();

        for (index, used) in present.iter().enumerate() {
            if *used {
                indices.push(index as u8);
            }
        }

        let colors = indices.iter().map(|index| palette.color(*index)).collect();

        Self { indices, colors }
    }

    /// `true` when the frame has no painted texel (an empty animation frame).
    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// The RGB preview of an index map: each painted texel takes its palette colour at
/// full alpha; a transparent texel stays `(0, 0, 0, 0)`.
pub fn preview_rgba(frame: &SpriteFrame, palette: &PreviewPalette) -> Vec<u8> {
    let width = usize::from(frame.width);
    let height = usize::from(frame.height);
    let mut rgba = vec![0_u8; width * height * 4];

    for y in 0..height {
        for x in 0..width {
            let Some(index) = frame.pixel(x as u32, y as u32) else {
                continue;
            };
            let at = (y * width + x) * 4;

            rgba[at..at + 4].copy_from_slice(&palette.rgba(index));
        }
    }

    rgba
}

/// xBRZ upscale of an RGBA picture by an integer factor (`2` or `4`).
///
/// The crate is the Rust port of xBRZ 1.8; it only reads the input, so the result
/// is a pure function of the pixels and the factor.
pub fn xbrz_upscale(rgba: &[u8], width: u32, height: u32, factor: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(
        factor == 2 || factor == 4,
        "xBRZ runs at x2 or x4, not x{factor}"
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );

    Ok(xbrz::scale_rgba(
        rgba,
        width as usize,
        height as usize,
        factor as usize,
    ))
}

/// The exact `×scale` nearest coverage of a source frame, as an alpha channel.
fn nearest_coverage(frame: &SpriteFrame, scale: u32) -> Vec<u8> {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let mut coverage = vec![0_u8; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            if frame.pixel(x / scale, y / scale).is_some() {
                coverage[(y * width + x) as usize] = u8::MAX;
            }
        }
    }

    coverage
}

/// The deterministic nearest index of an RGB colour over the source frame's set.
///
/// `anchor_cyclic` is the class of the texel's source anchor pixel — whether the
/// original pixel index lies in an animated palette range. On an **equal** RGB
/// distance a candidate of the anchor's own class wins; inside a class the
/// smaller palette index wins, as before. The class matters because the system
/// palette has exact duplicates between body slots and cycle slots
/// (`(12,12,12)` at `19`/`23`/`25`/`207`): without it a body texel ties with the
/// smoke slot of the same colour, lands in the animated range and the whole
/// factory body starts rotating with the cycle (`glow-clan-landing.md` §1.2).
///
/// `cache` memoizes by the exact 24-bit colour plus the anchor class, because
/// xBRZ produces a small number of distinct blends per frame.
fn nearest_index(
    frame: &FrameColors,
    color: [u8; 3],
    anchor_cyclic: bool,
    cache: &mut BTreeMap<(bool, u32), (u8, [u8; 3])>,
) -> (u8, [u8; 3]) {
    if frame.is_empty() {
        return (0, [0, 0, 0]);
    }

    let key = (u32::from(color[0]) << 16) | (u32::from(color[1]) << 8) | u32::from(color[2]);

    if let Some(found) = cache.get(&(anchor_cyclic, key)) {
        return *found;
    }

    let mut best_index = frame.indices[0];
    let mut best_color = frame.colors[0];
    let mut best_distance = i32::MAX;

    for (index, candidate) in frame.indices.iter().zip(&frame.colors) {
        let dr = i32::from(color[0]) - i32::from(candidate[0]);
        let dg = i32::from(color[1]) - i32::from(candidate[1]);
        let db = i32::from(color[2]) - i32::from(candidate[2]);
        let distance = dr * dr + dg * dg + db * db;

        // Strictly smaller: a tie keeps the current best, unless the candidate
        // is of the anchor's class and the best is not (or the reverse). Inside
        // one class the earlier (smaller) index therefore still wins.
        let class_preferred =
            is_cycle_slot(*index) == anchor_cyclic && is_cycle_slot(best_index) != anchor_cyclic;

        if distance < best_distance || (distance == best_distance && class_preferred) {
            best_distance = distance;
            best_index = *index;
            best_color = *candidate;
        }
    }

    let found = (best_index, best_color);
    cache.insert((anchor_cyclic, key), found);

    found
}

/// Whether `index` is one of the original's **animated** palette slots.
///
/// `World::InitColorCycles` (`world.cpp:542-557`) rotates the ranges `9..=31`
/// (lights, beacons, smoke) and the water ranges `96..=127`; a texel that lands
/// there is recoloured every animation step. The static body of a building must
/// never be moved into them by a colour tie (`max_render::palette::is_cycled_index`
/// is the same reservation `Color_MapColor` uses, `color.cpp:240-241`).
fn is_cycle_slot(index: u8) -> bool {
    max_render::palette::is_cycled_index(index)
}

/// Floyd–Steinberg weights of the four forward neighbours.
const DIFFUSION: [(i32, i32, f32); 4] = [
    (1, 0, 7.0 / 16.0),
    (-1, 1, 3.0 / 16.0),
    (0, 1, 5.0 / 16.0),
    (1, 1, 1.0 / 16.0),
];

/// Quantizes an external RGBA picture to an index map of `frame`'s index set.
///
/// `rgba` must be exactly the `×scale` size of the frame. Coverage is always the
/// exact nearest upscale of the original silhouette, so the picture may be an AI
/// upscale with a slightly different edge and the bank still never drifts. With
/// `error_diffusion` the quantization error is spread to the forward neighbours
/// (Floyd–Steinberg) inside the painted region only; the default is off.
///
/// Every texel's **anchor** is the source pixel `(x / scale, y / scale)` — the
/// same nearest binding [`nearest_coverage`] uses. The anchor's palette class
/// decides the colour tie-break (see [`nearest_index`]), so a static body texel
/// whose colour equals a cycle slot's stays static and the animated lights stay
/// in their own ranges.
pub fn quantize_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    frame: &SpriteFrame,
    scale: u32,
    palette: &PreviewPalette,
    error_diffusion: bool,
) -> Result<Vec<u8>> {
    anyhow::ensure!(
        width == u32::from(frame.width) * scale && height == u32::from(frame.height) * scale,
        "RGBA picture is {width}x{height}, expected the x{scale} size {}x{}",
        u32::from(frame.width) * scale,
        u32::from(frame.height) * scale
    );
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );

    let frame_colors = FrameColors::new(frame, palette);
    let coverage = nearest_coverage(frame, scale);
    let mut out = vec![0_u8; rgba.len()];
    let mut cache = BTreeMap::new();
    let mut errors = if error_diffusion {
        vec![[0.0_f32; 3]; (width * height) as usize]
    } else {
        Vec::new()
    };

    for y in 0..height {
        for x in 0..width {
            let texel = (y * width + x) as usize;

            if coverage[texel] == 0 {
                continue;
            }

            let at = texel * 4;
            let mut wanted = [
                f32::from(rgba[at]),
                f32::from(rgba[at + 1]),
                f32::from(rgba[at + 2]),
            ];

            if error_diffusion {
                for channel in 0..3 {
                    wanted[channel] = (wanted[channel] + errors[texel][channel]).clamp(0.0, 255.0);
                }
            }

            let rounded = [
                wanted[0].round() as u8,
                wanted[1].round() as u8,
                wanted[2].round() as u8,
            ];
            // The anchor class of the texel: the coverage is the exact nearest
            // upscale, so a painted texel always has a painted anchor.
            let anchor_cyclic = frame.pixel(x / scale, y / scale).is_some_and(is_cycle_slot);
            let (index, chosen) = nearest_index(&frame_colors, rounded, anchor_cyclic, &mut cache);

            // `R` = palette index, `G`/`B` unused, `A` = exact nearest coverage.
            out[at] = index;
            out[at + 3] = coverage[texel];

            if error_diffusion {
                let error = [
                    wanted[0] - f32::from(chosen[0]),
                    wanted[1] - f32::from(chosen[1]),
                    wanted[2] - f32::from(chosen[2]),
                ];

                for (dx, dy, weight) in DIFFUSION {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;

                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        continue;
                    }

                    let neighbour = (ny as u32 * width + nx as u32) as usize;

                    // Never diffuse across the silhouette: a transparent texel
                    // has no colour to correct.
                    if coverage[neighbour] == 0 {
                        continue;
                    }

                    for channel in 0..3 {
                        errors[neighbour][channel] += error[channel] * weight;
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Tags a quantized frame as the bank asset of `resource` frame `index`.
fn quantized_asset(
    resource: &str,
    index: usize,
    frame: &SpriteFrame,
    scale: u32,
    rgba: Vec<u8>,
) -> Result<Asset> {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let frame_index = u16::try_from(index).context("frame index does not fit in u16")?;

    Ok(Asset::new(
        sprite_tag(resource, frame_index, scale),
        width,
        height,
        rgba,
    )?
    .with_origin_indices(frame_index_set(frame))
    .with_origin_cycle_groups(frame_cycle_groups(frame)))
}

/// xBRZ + quantize one body frame into its `×scale` index map.
pub fn xbrz_index_map(
    resource: &str,
    index: usize,
    frame: &SpriteFrame,
    scale: u32,
    palette: &PreviewPalette,
) -> Result<Asset> {
    let preview = preview_rgba(frame, palette);
    let upscaled = xbrz_upscale(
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

/// Quantize an **external** RGBA upscale (an AI picture) into an index map.
///
/// The image must be exactly `×scale`; the index set and the coverage are the
/// source frame's, so the result is acceptable to the same gates as xBRZ output.
pub fn quantize_external(
    resource: &str,
    index: usize,
    frame: &SpriteFrame,
    scale: u32,
    rgba: &[u8],
    palette: &PreviewPalette,
    error_diffusion: bool,
) -> Result<Asset> {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let quantized = quantize_rgba(rgba, width, height, frame, scale, palette, error_diffusion)?;

    quantized_asset(resource, index, frame, scale, quantized)
}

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
fn pack_rgba(rgba: &[u8]) -> Vec<u32> {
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

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;
