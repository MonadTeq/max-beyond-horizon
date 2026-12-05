//! The index domain: RGBA preview, xBRZ pass and nearest-index quantization.
//!
//! Split from `scale` under HR-2.2; behaviour-neutral.

use super::*;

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
pub(super) fn quantized_asset(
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
