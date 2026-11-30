//! Pure geometry/parameters of the GPU anti-aliasing layer
//! (`max-brh-docs/development/gpu-aa-design.md`).
//!
//! The SDL3 GPU presentation (`crate::gpu_present`, feature `sdl`) needs two
//! values that are plain integer/`f32` arithmetic and must be correct without a
//! window, a device or a driver:
//!
//! * [`blit_regions`] — which part of the render frame is blitted to which part
//!   of the swapchain. The frame is centred with black bars and may be **cropped**
//!   when the window is smaller than the render frame, so the source and the
//!   destination rectangles are not the same size; an out-of-bounds blit region
//!   is a Vulkan validation error, hence the clipping here.
//! * [`fxaa_params`] — the uniform block of the FXAA fragment shader (one texel
//!   step in UV space and the luma threshold below which a neighbourhood counts
//!   as flat).
//!
//! Keeping them pure is what makes the layer testable in `nextest`
//! (`--no-default-features` has no SDL): `max_render::gpu_present` only feeds
//! these values to the API.

use crate::buffer::PixelRect;

/// Luma contrast below which the FXAA pass leaves a pixel untouched (default).
///
/// A `640·S × 480·S` frame is quantised to 8 bits per channel, so the luma step
/// of adjacent flat pixels is exactly `0`; `1/32` is far above that noise floor
/// and far below the contrast of any real edge (sprite outlines, tile borders,
/// glyph stems), so flat interiors are copied verbatim while edges are smoothed.
pub const FXAA_LUMA_THRESHOLD: f32 = 1.0 / 32.0;

/// Number of render passes of the SMAA chain (`gpu-aa-design.md`, phase 2).
///
/// `aa = Smaa` runs edge detection → blending weights → neighborhood blending,
/// each a fullscreen triangle at render resolution. The value is a public
/// constant so the performance documentation and the bench name the same number.
pub const SMAA_PASSES: u32 = 3;

/// Width of the SMAA area LUT (`AreaTex`, `R8G8_UNORM`).
pub const SMAA_AREA_TEX_WIDTH: u32 = 160;
/// Height of the SMAA area LUT.
pub const SMAA_AREA_TEX_HEIGHT: u32 = 560;
/// Bytes of the area LUT: two 8-bit channels per texel.
pub const SMAA_AREA_TEX_BYTES: usize =
    (SMAA_AREA_TEX_WIDTH * SMAA_AREA_TEX_HEIGHT * 2) as usize;
/// Width of the SMAA search LUT (`SearchTex`, `R8_UNORM`).
pub const SMAA_SEARCH_TEX_WIDTH: u32 = 64;
/// Height of the SMAA search LUT.
pub const SMAA_SEARCH_TEX_HEIGHT: u32 = 16;
/// Bytes of the search LUT: one 8-bit channel per texel.
pub const SMAA_SEARCH_TEX_BYTES: usize = (SMAA_SEARCH_TEX_WIDTH * SMAA_SEARCH_TEX_HEIGHT) as usize;

/// Uniform block of the three `shaders/smaa_*.frag` passes (std140-compatible).
///
/// SMAA works in render-target metrics: the texel step in UV space (first two
/// components) and the target size in pixels (last two). The block is filled by
/// `SDL_PushGPUFragmentUniformData(0, …)` for every pass; the algorithm's
/// thresholds/search lengths are compile-time constants of the preset
/// (`SMAA_PRESET_HIGH`), not uniforms.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmaaParams {
    /// `(1 / width, 1 / height, width, height)` of the render frame.
    pub metrics: [f32; 4],
}

impl SmaaParams {
    /// Parameters of a `width × height` render frame.
    pub fn for_size(width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);

        Self {
            metrics: [
                1.0 / width as f32,
                1.0 / height as f32,
                width as f32,
                height as f32,
            ],
        }
    }
}

/// Uniform block of `shaders/fxaa.frag` (std140-layout compatible).
///
/// The block carries **only** the flat-area threshold. The texel size — the
/// other thing the pass needs — is derived in the shader from the source
/// texture (`textureSize`), so a lost/zero uniform can never collapse the taps
/// into a copy: the worst case of a missing uniform is a more aggressive
/// anti-aliaser (threshold `0`), not a silent no-op.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxaaParams {
    /// Luma contrast below which the neighbourhood is flat; see
    /// [`FXAA_LUMA_THRESHOLD`].
    pub threshold: f32,
    /// Padding to the 16-byte std140 block size.
    pub padding: [f32; 3],
}

impl FxaaParams {
    /// The default parameters of the pass.
    pub const fn new() -> Self {
        Self {
            threshold: FXAA_LUMA_THRESHOLD,
            padding: [0.0; 3],
        }
    }
}

impl Default for FxaaParams {
    fn default() -> Self {
        Self::new()
    }
}

/// Source and destination rectangles of the swapchain blit, in pixels.
///
/// Each tuple is `(x, y, width, height)`. Both are always inside their texture:
/// the destination inside the swapchain, the source inside the render frame. On
/// an integer window both regions have the same size; on a standard fractional
/// target (`800×600` from `640×480`) the source is the whole render frame and
/// the destination is the scaled content rectangle, and the sampler of the
/// presentation mode does the scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlitRegions {
    /// Region of the render frame to read.
    pub source: (u32, u32, u32, u32),
    /// Region of the swapchain to write.
    pub destination: (u32, u32, u32, u32),
}

/// Clips the frame layout `content` to the `swapchain` pixels.
///
/// `content` is [`crate::presentation::ScreenGeometry::content_rect`]: the
/// render frame in output pixels, centred, letterboxed and possibly negative
/// (cropped) when the window is smaller than the frame. `source` is the size of
/// the render-frame texture: at the standard window targets the content is a
/// **fractional** scale of the frame (`800×600` from `640×480`, `1440×1080` from
/// `1280×960`), so the source region is mapped back through the same ratio and
/// the blit scales it into the destination region. The result is the largest
/// whole-pixel overlap of the two, with the source offset adjusted by the
/// cropped part; `None` when nothing of the frame is visible.
///
/// Blitting exactly `content` without this clip would be out of bounds on the
/// swapchain (Vulkan rejects a region that leaves the image) and would shift the
/// picture when the frame is cropped. Reading `content` pixels from a smaller
/// render-frame texture would be out of bounds for the same reason, which is
/// why the source region is derived from `source` and not from the content size.
pub fn blit_regions(
    content: PixelRect,
    source: (u32, u32),
    swapchain: (u32, u32),
) -> Option<BlitRegions> {
    let source_width = i64::from(source.0);
    let source_height = i64::from(source.1);
    let swapchain_width = swapchain.0 as i64;
    let swapchain_height = swapchain.1 as i64;

    if source_width <= 0
        || source_height <= 0
        || swapchain_width <= 0
        || swapchain_height <= 0
        || content.is_empty()
    {
        return None;
    }

    let frame_right = i64::from(content.ulx) + i64::from(content.width);
    let frame_bottom = i64::from(content.uly) + i64::from(content.height);
    let left = i64::from(content.ulx).max(0);
    let top = i64::from(content.uly).max(0);
    let right = frame_right.min(swapchain_width);
    let bottom = frame_bottom.min(swapchain_height);

    if right <= left || bottom <= top {
        return None;
    }

    let content_width = i64::from(content.width);
    let content_height = i64::from(content.height);
    let content_x = i64::from(content.ulx);
    let content_y = i64::from(content.uly);

    // The visible destination strip back in source-texture pixels: the lower
    // bound is the floor, the upper bound the ceil, so the source region covers
    // every texel the strip touches and stays at least one pixel wide.
    let source_x = ((left - content_x) * source_width).div_euclid(content_width);
    let source_y = ((top - content_y) * source_height).div_euclid(content_height);
    let source_x1 = (((right - content_x) * source_width + content_width - 1)
        .div_euclid(content_width))
    .min(source_width);
    let source_y1 = (((bottom - content_y) * source_height + content_height - 1)
        .div_euclid(content_height))
    .min(source_height);

    if source_x1 <= source_x || source_y1 <= source_y {
        return None;
    }

    Some(BlitRegions {
        source: (
            source_x as u32,
            source_y as u32,
            (source_x1 - source_x) as u32,
            (source_y1 - source_y) as u32,
        ),
        destination: (
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        ),
    })
}

#[cfg(test)]
#[path = "gpu_aa_tests.rs"]
mod tests;
