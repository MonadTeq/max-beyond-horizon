//! HD index maps: the high-resolution palette-index texture, the body frame
//! with its hot spot and the shadow mask.
//!
//! Split from `hd_sprites` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Index maps
// ---------------------------------------------------------------------------

/// A high-resolution index map: one payload byte plus one coverage byte per
/// texel, row-major.
///
/// The map carries **no colors**: it is the HD counterpart of the palette
/// indices of [`SpriteFrame`]. Colors appear only after [`Self::recolor`] with
/// an [`IndexPaletteLut`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdIndexMap {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) payload: Vec<u8>,
    pub(super) coverage: Vec<u8>,
}

impl HdIndexMap {
    /// Builds a map from separate payload/coverage arrays; `None` for an empty
    /// map or a length mismatch.
    pub fn from_indices(
        width: u32,
        height: u32,
        payload: Vec<u8>,
        coverage: Vec<u8>,
    ) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }

        let texels = width as usize * height as usize;

        if payload.len() != texels || coverage.len() != texels {
            return None;
        }

        Some(Self {
            width,
            height,
            payload,
            coverage,
        })
    }

    /// Builds a fully opaque map (coverage `255` everywhere).
    pub fn from_opaque_indices(width: u32, height: u32, payload: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }

        let texels = width as usize * height as usize;

        if payload.len() != texels {
            return None;
        }

        Some(Self {
            width,
            height,
            payload,
            coverage: vec![u8::MAX; texels],
        })
    }

    /// Decodes the transport convention ([`PAYLOAD_CHANNEL`] /
    /// [`COVERAGE_CHANNEL`]); `None` for an empty or truncated texture.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }

        let texels = width as usize * height as usize;

        if rgba.len() < texels * 4 {
            return None;
        }

        let mut payload = Vec::with_capacity(texels);
        let mut coverage = Vec::with_capacity(texels);

        for texel in rgba.chunks_exact(4).take(texels) {
            payload.push(texel[PAYLOAD_CHANNEL]);
            coverage.push(texel[COVERAGE_CHANNEL]);
        }

        Some(Self {
            width,
            height,
            payload,
            coverage,
        })
    }

    /// Decodes a texture resolved by the R1 loader.
    pub fn from_texture(texture: &RemasterTexture) -> Option<Self> {
        Self::from_rgba(texture.width(), texture.height(), texture.pixels())
    }

    /// Width in texels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Number of texels.
    pub fn len(&self) -> usize {
        self.payload.len()
    }

    /// No texels (impossible for a successfully built map).
    pub fn is_empty(&self) -> bool {
        self.payload.is_empty()
    }

    /// Payload byte of a texel: the palette index (sprite) or the darkening
    /// mask level (shadow); `None` outside the map.
    pub fn payload(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }

        Some(self.payload[y as usize * self.width as usize + x as usize])
    }

    /// Coverage of a texel (`0` — transparent); `None` outside the map.
    pub fn coverage(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }

        Some(self.coverage[y as usize * self.width as usize + x as usize])
    }

    /// The texel is painted at all.
    pub fn is_opaque(&self, x: u32, y: u32) -> bool {
        self.coverage(x, y).is_some_and(|coverage| coverage != 0)
    }

    /// Recolors the whole map through the palette LUT (CPU): `Rgba` of
    /// `palette[brightness[team[payload]]]` with the texel coverage as alpha.
    pub fn recolor(&self, lut: &IndexPaletteLut) -> HdSpriteTexture {
        HdSpriteTexture::from_index_map(self, lut)
    }

    /// RGBA8 upload payload of the GPU sprite pass: `R` = payload byte
    /// (palette index or shadow level), `A` = coverage, `G`/`B` = 0.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(self.len() * 4);

        for texel in 0..self.len() {
            rgba.extend_from_slice(&[self.payload[texel], 0, 0, self.coverage[texel]]);
        }

        rgba
    }
}

/// An HD sprite frame: an index map plus the hot spot (anchor) in HD texels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdIndexFrame {
    map: HdIndexMap,
    hotx: i16,
    hoty: i16,
}

impl HdIndexFrame {
    /// Frame from an index map and its hot spot.
    pub fn new(map: HdIndexMap, hotx: i16, hoty: i16) -> Self {
        Self { map, hotx, hoty }
    }

    /// The index map of the frame.
    pub fn map(&self) -> &HdIndexMap {
        &self.map
    }

    /// Width in HD texels.
    pub fn width(&self) -> u32 {
        self.map.width()
    }

    /// Height in HD texels.
    pub fn height(&self) -> u32 {
        self.map.height()
    }

    /// Hot spot `(x, y)` in HD texels.
    pub fn hot_spot(&self) -> (i16, i16) {
        (self.hotx, self.hoty)
    }

    /// Recolored RGBA8 texture of the frame.
    pub fn recolor(&self, lut: &IndexPaletteLut) -> HdSpriteTexture {
        self.map.recolor(lut)
    }

    /// Size the frame covers at `zoom` in a frame of scale `scale`.
    pub fn render_size(&self, zoom: u32, scale: u32) -> (i32, i32) {
        (
            hd_length(self.width(), zoom, scale),
            hd_length(self.height(), zoom, scale),
        )
    }

    /// Top-left corner the frame occupies for `anchor` at `zoom`.
    pub fn render_origin(&self, anchor: (i32, i32), zoom: u32, scale: u32) -> (i32, i32) {
        (
            anchor.0 - hd_pixels(i32::from(self.hotx), zoom, scale),
            anchor.1 - hd_pixels(i32::from(self.hoty), zoom, scale),
        )
    }
}

/// An HD shadow frame: an index map whose payload is the darkening mask level
/// (`0` — no shadow, `255` — the full [`SHADOW_BRIGHTNESS_LEVEL`] darkening)
/// plus the hot spot in HD texels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdShadowFrame {
    mask: HdIndexMap,
    hotx: i16,
    hoty: i16,
}

impl HdShadowFrame {
    /// Shadow from a mask map and its hot spot.
    pub fn new(mask: HdIndexMap, hotx: i16, hoty: i16) -> Self {
        Self { mask, hotx, hoty }
    }

    /// The mask map.
    pub fn mask(&self) -> &HdIndexMap {
        &self.mask
    }

    /// Width in HD texels.
    pub fn width(&self) -> u32 {
        self.mask.width()
    }

    /// Height in HD texels.
    pub fn height(&self) -> u32 {
        self.mask.height()
    }

    /// Hot spot `(x, y)` in HD texels.
    pub fn hot_spot(&self) -> (i16, i16) {
        (self.hotx, self.hoty)
    }

    /// Number of texels that darken the map at all.
    pub fn darkened_texels(&self) -> usize {
        self.mask
            .payload
            .iter()
            .filter(|&&level| level != 0)
            .count()
    }

    /// Size the mask covers at `zoom` in a frame of scale `scale`.
    pub fn render_size(&self, zoom: u32, scale: u32) -> (i32, i32) {
        (
            hd_length(self.width(), zoom, scale),
            hd_length(self.height(), zoom, scale),
        )
    }

    /// Top-left corner the mask occupies for `anchor` at `zoom`.
    pub fn render_origin(&self, anchor: (i32, i32), zoom: u32, scale: u32) -> (i32, i32) {
        (
            anchor.0 - hd_pixels(i32::from(self.hotx), zoom, scale),
            anchor.1 - hd_pixels(i32::from(self.hoty), zoom, scale),
        )
    }
}
