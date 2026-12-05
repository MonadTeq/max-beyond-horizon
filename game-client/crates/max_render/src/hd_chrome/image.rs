//! HD chrome images and their blitting: the RGBA8 texture of one interface
//! image, the logical → render-pixel rectangle translation and the equal-block
//! stretch.
//!
//! Split from `hd_chrome` under HR-2.2; behaviour-neutral.

use super::*;

/// A chrome image of [`HdChrome`]: RGBA8 texels, row-major.
///
/// Unlike the square [`HdTile`](crate::hd_terrain::HdTile), chrome images have
/// arbitrary dimensions (`FRAMEPIC` is 640×480, a button 67×18, …).
///
/// The remaster pre-bakes the window palette into the texels, so no
/// `ColorLut`/`BrightnessLut`/cycles are applied at draw time. Alpha is the
/// transparency of the original image (a `SimpleImage` transparent index is
/// baked as `A = 0`); [`stretch_into`] does not write fully transparent texels,
/// so an HD button composes over the HD frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl HdImage {
    /// Builds an image from RGBA8 bytes; `None` for an empty or truncated image
    /// (the caller then falls back to the original image).
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }

        if rgba.len() != width as usize * height as usize * 4 {
            return None;
        }

        Some(Self {
            width,
            height,
            rgba,
        })
    }

    /// Builds an image from an R1 decoded texture; `None` for an empty one.
    pub fn from_texture(texture: &RemasterTexture) -> Option<Self> {
        Self::from_rgba(texture.width(), texture.height(), texture.pixels().to_vec())
    }

    /// Width in texels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// `true` when the image has no texels (never the case for a constructed one).
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// RGBA8 texels, row-major.
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }

    /// Texel color; `None` outside the image.
    pub fn texel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 4;
        let pixel = &self.rgba[offset..offset + 4];

        Some(Rgba::from_rgba([pixel[0], pixel[1], pixel[2], pixel[3]]))
    }
}

/// Render-pixel rectangle of a logical 640×480 rectangle at `scale` (`×S`).
///
/// The logical side of the remaster: layout constants stay 640×480 (and
/// hit tests keep using them), and this is the only translation into render
/// pixels. In [`RenderScale::PixelPerfect`] it is the identity.
pub fn scaled_rect(rect: Rect, scale: RenderScale) -> PixelRect {
    scaled_rect_by(rect, scale.scale())
}

/// [`scaled_rect`] by a raw render factor.
///
/// The SSAA pass renders the frame at `S·aa`
/// (`docs/development/ssaa-design.md`), so the logical rectangle is
/// multiplied by the render factor, not by `S` alone: the HD assets of the
/// `×S` layers are then placed by their equal-block mapping, which expands every
/// texel to an `aa × aa` block (the nearest `×aa` of the HD picture).
pub fn scaled_rect_by(rect: Rect, factor: u32) -> PixelRect {
    let factor = factor.max(1) as i32;

    PixelRect::new(
        rect.x * factor,
        rect.y * factor,
        rect.width * factor,
        rect.height * factor,
    )
}

/// The same translation for a 640×480-space [`PixelRect`] (e.g. a `layout`
/// constant such as `MAIN_MAP`); identity in [`RenderScale::PixelPerfect`].
pub fn scaled_pixel_rect(rect: PixelRect, scale: RenderScale) -> PixelRect {
    scaled_pixel_rect_by(rect, scale.scale())
}

/// [`scaled_pixel_rect`] by a raw render factor (the SSAA pass, see
/// [`scaled_rect_by`]).
pub fn scaled_pixel_rect_by(rect: PixelRect, factor: u32) -> PixelRect {
    let factor = factor.max(1) as i32;

    PixelRect::new(
        rect.ulx * factor,
        rect.uly * factor,
        rect.width * factor,
        rect.height * factor,
    )
}

/// Stretches an HD image into `rect` with the R3 equal-block mapping.
///
/// The coordinate mapping is exactly that of
/// [`HdTerrainAtlas::render_tile_into`](crate::hd_terrain::HdTerrainAtlas::render_tile_into):
/// every destination pixel takes the start of an equal source block
/// (`local · source / rect`). At a matching resolution (a texture authored `×S`
/// into a `×S` destination) this is the identity.
///
/// Fully transparent texels (`A = 0`) are **not** written: the pre-baked chrome
/// keeps the transparent cut-outs of the original interface images, so a button
/// or a panel composes over what was drawn below it. Returns the number of
/// destination pixels actually written (clipped by the buffer bounds).
pub fn stretch_into(dst: &mut RgbaBuffer, image: &HdImage, rect: PixelRect) -> u32 {
    if rect.is_empty() || image.is_empty() {
        return 0;
    }

    let source_width = image.width() as usize;
    let source_height = image.height() as usize;
    let rows: Vec<usize> = (0..rect.height as usize)
        .map(|local_y| (local_y * source_height / rect.height as usize) * source_width)
        .collect();
    let columns: Vec<usize> = (0..rect.width as usize)
        .map(|local_x| local_x * source_width / rect.width as usize)
        .collect();
    let mut painted = 0;

    for (local_y, row) in rows.iter().enumerate() {
        for (local_x, column) in columns.iter().enumerate() {
            let offset = (*row + *column) * 4;

            let Some(pixel) = image.pixels().get(offset..offset + 4) else {
                continue;
            };

            if pixel[3] == 0 {
                continue;
            }

            if dst.set(
                rect.ulx + local_x as i32,
                rect.uly + local_y as i32,
                Rgba::from_rgba([pixel[0], pixel[1], pixel[2], pixel[3]]),
            ) {
                painted += 1;
            }
        }
    }

    painted
}

/// [`stretch_into`] clipped to `clip` (render-pixel space).
///
/// An interface picture may be partially off-screen or clipped by the panel
/// window; the equal-block mapping stays the same, only the destination pixels
/// outside `clip` are left untouched.
pub fn stretch_into_clipped(
    dst: &mut RgbaBuffer,
    image: &HdImage,
    rect: PixelRect,
    clip: PixelRect,
) -> u32 {
    if rect.is_empty() || image.is_empty() {
        return 0;
    }

    let source_width = image.width() as usize;
    let source_height = image.height() as usize;
    let mut painted = 0;

    for local_y in 0..rect.height {
        let source_y = (local_y as usize * source_height / rect.height as usize) * source_width;
        let y = rect.uly + local_y;

        if y < clip.uly || y >= clip.uly + clip.height {
            continue;
        }

        for local_x in 0..rect.width {
            let x = rect.ulx + local_x;

            if x < clip.ulx || x >= clip.ulx + clip.width {
                continue;
            }

            let source_x = local_x as usize * source_width / rect.width as usize;
            let offset = (source_y + source_x) * 4;

            let Some(pixel) = image.pixels().get(offset..offset + 4) else {
                continue;
            };

            if pixel[3] == 0 {
                continue;
            }

            if dst.set(
                x,
                y,
                Rgba::from_rgba([pixel[0], pixel[1], pixel[2], pixel[3]]),
            ) {
                painted += 1;
            }
        }
    }

    painted
}

/// Stretches a sampled source into `rect` with the same equal-block mapping.
///
/// The generic form of [`stretch_into`] over a sampler: [`ChromeSource`] uses it
/// to draw the original palette images (`BigImage`/`SimpleImage`) when an asset
/// has no HD texture. `None` from `sample` leaves the destination pixel
/// untouched (a transparent `SimpleImage` index).
pub(crate) fn stretch_sampled(
    dst: &mut RgbaBuffer,
    rect: PixelRect,
    source_width: u32,
    source_height: u32,
    sample: impl Fn(u32, u32) -> Option<Rgba>,
) -> u32 {
    if rect.is_empty() || source_width == 0 || source_height == 0 {
        return 0;
    }

    let source_width_usize = source_width as usize;
    let source_height_usize = source_height as usize;
    let rows: Vec<usize> = (0..rect.height as usize)
        .map(|local_y| local_y * source_height_usize / rect.height as usize)
        .collect();
    let columns: Vec<usize> = (0..rect.width as usize)
        .map(|local_x| local_x * source_width_usize / rect.width as usize)
        .collect();
    let mut painted = 0;

    for (local_y, source_y) in rows.iter().enumerate() {
        for (local_x, source_x) in columns.iter().enumerate() {
            let Some(color) = sample(*source_x as u32, *source_y as u32) else {
                continue;
            };

            if dst.set(rect.ulx + local_x as i32, rect.uly + local_y as i32, color) {
                painted += 1;
            }
        }
    }

    painted
}
