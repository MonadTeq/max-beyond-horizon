//! HD unit sprites: index-domain textures recolored by a CPU palette LUT
//! (`docs/development/remaster-hd.md` §R4, fork 1).
//!
//! # Why index-domain
//!
//! A unit sprite is not a picture: the palette index of every pixel is
//! recolored at draw time — team slots 32–39/48–63 through [`ColorLut`],
//! brightness levels 0..=7 through [`BrightnessLut`], and the palette cycles
//! (`ColorCycles`/`rotate_palette`) rotate the DAC slots 2–10 times per second
//! so that beacons and the drill indicator blink. Baking RGBA would freeze
//! all of that, so an HD sprite ships as a **high-resolution index map**: one
//! palette index per texel, recolored on the CPU into RGBA8 exactly like
//! [`SpriteRenderer::color_for`] does
//! (`color = palette[brightness[team[index]]]`).
//!
//! # Transport convention
//!
//! The R1 loader ([`max_assets::remaster::RemasterCache::resolve`]) hands out a
//! decoded RGBA8 texture; for an index map the channels carry:
//!
//! | channel | meaning |
//! |---|---|
//! | `R` ([`PAYLOAD_CHANNEL`]) | palette index of the texel (sprite) or the darkening mask level (shadow) |
//! | `A` ([`COVERAGE_CHANNEL`]) | texel coverage: `0` — transparent, `255` — opaque |
//!
//! `G`/`B` are unused. The payload must be encoded **losslessly** (UASTC or
//! uncompressed): a lossy ETC1S payload would shift palette indices and hence
//! colors.
//!
//! # What this module provides
//!
//! * [`HdIndexMap`] — the index texture itself (`from_rgba`/`from_texture`),
//!   [`HdIndexFrame`] — an index map with a hot spot (a body frame),
//!   [`HdShadowFrame`] — an index map used as a darkening mask;
//! * [`IndexPaletteLut`] — the 256-entry CPU palette LUT
//!   (`team → brightness → palette`), including the cycle-rotated snapshot;
//! * [`HdSpriteTexture`] + [`HdSpriteCache`] — the recolored RGBA8 texture and
//!   its cache, keyed by `(sprite, team, brightness, cycle frame)`;
//! * [`HdSpriteBank`] — the HD frames of one `MAX.RES` sprite resource with the
//!   original sheet as the **per-asset fallback**;
//! * [`HdSpriteRenderer`] — the drawer: HD geometry when a frame has an HD
//!   asset, the original [`SpriteRenderer`] path otherwise; HD shadows darken
//!   the already drawn pixels (`Rgba::darken`, level 5) through the mask.
//!
//! # Geometry
//!
//! `zoom` keeps the [`SpriteRenderer`] unit — render-frame pixels per 64-texel
//! tile, where `64` is 1:1. An HD source of `L` texels drawn at
//! `zoom` in a frame of scale `S` covers `L · zoom / (64 · S)` render pixels
//! and its hot spot is shifted by the same formula, so at the world scale of
//! `SpriteRenderer` (logical `zoom = 64`, i.e. `zoom = 64 · S` in the HD frame)
//! the picture is exactly the `×S` nearest-neighbour upscale of the original
//! 1:1 render. A frame without an HD asset is drawn by [`SpriteRenderer`] with
//! the HD `zoom`, which produces the same `×S` upscale from the low-res source.
//!
//! This is presentation only. Nothing here is imported by `max_core`, and the
//! original 640×480 path ([`RenderScale::PixelPerfect`]) never calls this
//! module: `S = 1` stays byte for byte the output of [`SpriteRenderer`].

use std::collections::{HashMap, VecDeque};

use max_assets::remaster::{
    sdf_sprite_tag, sprite_frame_tag, sprite_shadow_tag, RemasterCache, RemasterTexture, SdfField,
};
use max_assets::sprite::{ShadowSheet, SpriteFrame, SpriteSheet};

use crate::buffer::{Rgba, RgbaBuffer};
use crate::palette::{
    rotate_palette, BrightnessLut, ColorCycles, ColorLut, Palette, TeamColors, COLOR_CYCLES,
    FULL_BRIGHTNESS_LEVEL, PALETTE_SIZE, SHADOW_BRIGHTNESS_LEVEL,
};
use crate::render_scale::RenderScale;
use crate::sprite_atlas::{scale_pixels, DrawStats, SpriteRenderer};

/// Channel of the payload byte in an index-map texel: the palette index of a
/// sprite texel, or the darkening mask level of a shadow texel.
pub const PAYLOAD_CHANNEL: usize = 0;
/// Channel of the texel coverage: `0` — transparent, `255` — opaque.
pub const COVERAGE_CHANNEL: usize = 3;
/// Render pixels covered by one tile at 1:1 (`Gfx_ZoomLevel` = 64).
const TILE_PIXELS: i64 = 64;
/// Largest `zoom` at which the original draws units as solid team-colour
/// silhouettes (`UnitInfo::RenderSprite`: `zoom_level < 8`, §5.2).
pub const SILHOUETTE_ZOOM: u32 = 8;
/// Entries [`HdSpriteCache::new`] keeps before evicting the oldest one.
///
/// The cache keys include the palette-cycle frame, so a blinking beacon or a
/// working drill would otherwise grow it without bound.
pub const DEFAULT_CACHE_LIMIT: usize = 64;

// The `hd_sprites` body is split by concern into private child modules
// (HR-2.2); their items are re-exported below, so the
// `crate::hd_sprites::*` paths are unchanged.
mod bank;
mod field;
mod index;
mod recolor;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::bank::HdSpriteBank;
pub use self::field::{
    sdf_coverage, sdf_hard_coverage, sdf_sample, sdf_smooth_coverage, HdSdfFrame, SdfEdgeMode,
    SDF_CONTOUR, SDF_MAX_WIDTH, SDF_MIN_WIDTH, SDF_SPREAD,
};
pub use self::index::{HdIndexFrame, HdIndexMap, HdShadowFrame};
pub use self::recolor::{
    HdRecolorState, HdSpriteCache, HdSpriteKey, HdSpriteTexture, IndexPaletteLut,
};

/// `true` when the original renders units as team-colour silhouettes.
///
/// `UnitInfo::RenderSprite` (`unitinfo.cpp:3111`) switches to
/// `Gfx_TeamColorIndexBase` while `zoom_level < 8`; with the port's 1:1
/// `scaling_factor` (`2`) `zoom_level` equals our `zoom`, so the threshold is
/// [`SILHOUETTE_ZOOM`].
pub const fn is_silhouette_zoom(zoom: u32) -> bool {
    zoom < SILHOUETTE_ZOOM
}

/// Render-space offset of a source-sprite offset at `zoom`: `offset · zoom / 64`.
///
/// The original scales the shadow (`RenderShadow`) and the turret
/// (`angle_offsets`) offsets together with the map scale, so both paths of the
/// HD renderer use this rule and never place a shadow differently from
/// [`SpriteRenderer`].
pub fn scaled_offset(offset: (i32, i32), zoom: u32) -> (i32, i32) {
    (scale_pixels(offset.0, zoom), scale_pixels(offset.1, zoom))
}

// ---------------------------------------------------------------------------
// Renderer
// ---------------------------------------------------------------------------

/// Draws HD unit sprites with the recolor semantics of [`SpriteRenderer`].
///
/// The renderer owns the palette snapshot with the palette cycles applied and
/// the resulting [`IndexPaletteLut`]; the [`SpriteRenderer`] used for fallback
/// is built from the same state, so an HD frame and an original frame of the
/// same unit differ only in resolution.
#[derive(Debug, Clone)]
pub struct HdSpriteRenderer<'a> {
    bank: &'a HdSpriteBank,
    brightness: &'a BrightnessLut,
    palette: Palette,
    team: ColorLut,
    state: HdRecolorState,
    lut: IndexPaletteLut,
}

impl<'a> HdSpriteRenderer<'a> {
    /// Renderer for `bank` in `state` (team, brightness, palette cycle frame).
    ///
    /// `palette` is the **static** game palette; the cycle snapshot is computed
    /// here with [`rotate_palette`], the brightness LUT (built once from the
    /// static palette) is applied on top, and the team LUT comes first — the
    /// `palette[brightness[team[index]]]` order of `Gfx_DecodeSprite`.
    pub fn new(
        bank: &'a HdSpriteBank,
        palette: &Palette,
        brightness: &'a BrightnessLut,
        state: HdRecolorState,
    ) -> Self {
        let snapshot = rotate_palette(palette, &state.clock());
        let team = state.team.lut();
        let lut = IndexPaletteLut::new(&snapshot, brightness, team, state.level());

        Self {
            bank,
            brightness,
            palette: snapshot,
            team,
            state,
            lut,
        }
    }

    /// The bank being drawn.
    pub fn bank(&self) -> &'a HdSpriteBank {
        self.bank
    }

    /// The recolor state (team, brightness, cycle frame).
    pub fn state(&self) -> HdRecolorState {
        self.state
    }

    /// The palette LUT of the state.
    pub fn lut(&self) -> &IndexPaletteLut {
        &self.lut
    }

    /// The palette snapshot with the palette cycles applied.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The original-path renderer used for frames without an HD asset.
    pub fn fallback(&self) -> SpriteRenderer<'_> {
        SpriteRenderer::new(
            &self.palette,
            self.brightness,
            self.team,
            self.state.level(),
        )
    }

    /// Cache key of frame `index` in the current state.
    pub fn key(&self, index: usize) -> HdSpriteKey {
        HdSpriteKey::new(
            self.bank.id(),
            u16::try_from(index).unwrap_or(u16::MAX),
            self.state,
        )
    }

    /// Recolored texture of frame `index`, or `None` when the bank has no HD
    /// asset for it (the caller then uses [`Self::fallback`]).
    pub fn recolor_frame<'c>(
        &self,
        cache: &'c mut HdSpriteCache,
        index: usize,
    ) -> Option<&'c HdSpriteTexture> {
        let frame = self.bank.hd_frame(index)?;
        let key = self.key(index);

        Some(cache.resolve(key, frame.map(), &self.lut))
    }

    /// Draws a body frame: the HD index frame when the bank has one, otherwise
    /// the original [`SpriteRenderer`] path.
    ///
    /// `anchor` is in render-frame pixels, `zoom` in the [`SpriteRenderer`]
    /// unit (render pixels per 64-texel tile).
    pub fn draw_frame_scaled(
        &self,
        dst: &mut RgbaBuffer,
        cache: &mut HdSpriteCache,
        index: usize,
        anchor: (i32, i32),
        zoom: u32,
    ) -> DrawStats {
        let scale = self.bank.scale().scale();

        if let Some(frame) = self.bank.hd_frame(index) {
            let key = self.key(index);
            let texture = cache.resolve(key, frame.map(), &self.lut);

            return draw_texture_scaled(dst, texture, frame.hot_spot(), anchor, zoom, scale);
        }

        match self.bank.source().frame(index) {
            Some(frame) => self.fallback().draw_frame_scaled(dst, frame, anchor, zoom),
            None => DrawStats::default(),
        }
    }

    /// Draws a body frame as a solid team-colour silhouette — the
    /// `zoom_level < 8` mode, see [`is_silhouette_zoom`].
    ///
    /// The HD path paints every covered texel in `color` without consulting the
    /// palette LUT at all; the fallback is
    /// [`SpriteRenderer::draw_frame_silhouette_scaled`].
    pub fn draw_frame_silhouette_scaled(
        &self,
        dst: &mut RgbaBuffer,
        index: usize,
        anchor: (i32, i32),
        zoom: u32,
        color: Rgba,
    ) -> DrawStats {
        let scale = self.bank.scale().scale();

        if let Some(frame) = self.bank.hd_frame(index) {
            return draw_mask_scaled(
                dst,
                frame.map(),
                frame.hot_spot(),
                anchor,
                zoom,
                scale,
                |_, _| color,
            );
        }

        match self.bank.source().frame(index) {
            Some(frame) => self
                .fallback()
                .draw_frame_silhouette_scaled(dst, frame, anchor, zoom, color),
            None => DrawStats::default(),
        }
    }

    /// Darkens the already drawn map by the shadow of frame `index`.
    ///
    /// The HD mask level scales the level-5 darkening
    /// (`Rgba::darken(SHADOW_BRIGHTNESS_LEVEL)`), so `255` is exactly the
    /// original `draw_shadow` and `0` leaves the pixel untouched; the fallback
    /// is [`SpriteRenderer::draw_shadow_scaled`].
    pub fn draw_shadow_scaled(
        &self,
        dst: &mut RgbaBuffer,
        index: usize,
        anchor: (i32, i32),
        zoom: u32,
    ) -> DrawStats {
        let scale = self.bank.scale().scale();

        if let Some(shadow) = self.bank.hd_shadow(index) {
            return draw_mask_scaled(
                dst,
                shadow.mask(),
                shadow.hot_spot(),
                anchor,
                zoom,
                scale,
                |level, color| color.mix(color.darken(SHADOW_BRIGHTNESS_LEVEL), level),
            );
        }

        match self
            .bank
            .source_shadow()
            .and_then(|sheet| sheet.frame(index))
        {
            Some(shadow) => self
                .fallback()
                .draw_shadow_scaled(dst, shadow, anchor, zoom),
            None => DrawStats::default(),
        }
    }

    /// Draws a unit in the original's order: shadow (shifted by
    /// `shadow_offset`), then the body — `UnitInfo::RenderWithConnectors`.
    ///
    /// `shadow_offset` is in **source sprite pixels**, exactly like
    /// [`SpriteRenderer::draw_unit_scaled`]: it is scaled by `zoom / 64`
    /// ([`scaled_offset`]) so the HD and the fallback path place the shadow
    /// identically.
    pub fn draw_unit_scaled(
        &self,
        dst: &mut RgbaBuffer,
        cache: &mut HdSpriteCache,
        index: usize,
        anchor: (i32, i32),
        shadow_offset: (i32, i32),
        zoom: u32,
    ) -> DrawStats {
        let offset = scaled_offset(shadow_offset, zoom);
        let shadow_anchor = (anchor.0 + offset.0, anchor.1 + offset.1);
        let shadow = self.draw_shadow_scaled(dst, index, shadow_anchor, zoom);

        shadow.merge(self.draw_frame_scaled(dst, cache, index, anchor, zoom))
    }
}

// ---------------------------------------------------------------------------
// Geometry and blitting
// ---------------------------------------------------------------------------

/// Render pixels covered by `length` HD texels at `zoom` in a frame of scale
/// `scale`: `length · zoom / (64 · S)`, rounded **up** like
/// [`crate::sprite_atlas::scale_length`] — a frame must reach its last
/// destination pixel.
fn hd_length(length: u32, zoom: u32, scale: u32) -> i32 {
    let divisor = TILE_PIXELS * i64::from(scale.max(1));
    let scaled = i64::from(length) * i64::from(zoom.max(1));

    (((scaled + divisor - 1) / divisor) as i32).max(1)
}

/// Render pixels of an HD offset (hot spot): `value · zoom / (64 · S)`, floored
/// like [`crate::sprite_atlas::scale_pixels`] — a negative hot spot is a source
/// coordinate offset and must round the same way at every path, otherwise the
/// HD connector frames tear away from the original geometry.
fn hd_pixels(value: i32, zoom: u32, scale: u32) -> i32 {
    let divisor = TILE_PIXELS * i64::from(scale.max(1));

    (i64::from(value) * i64::from(zoom.max(1))).div_euclid(divisor) as i32
}

/// HD source texel for a destination pixel (nearest neighbour):
/// `destination · 64 · S / zoom`.
fn hd_source_texel(destination: i32, zoom: u32, scale: u32, source_len: u32) -> i32 {
    let numerator = i64::from(destination) * TILE_PIXELS * i64::from(scale.max(1));
    let source = numerator / i64::from(zoom.max(1));
    let last = i64::from(source_len).saturating_sub(1);

    source.clamp(0, last) as i32
}

/// Blits a recolored texture at `zoom`, skipping fully transparent texels.
fn draw_texture_scaled(
    dst: &mut RgbaBuffer,
    texture: &HdSpriteTexture,
    hot: (i16, i16),
    anchor: (i32, i32),
    zoom: u32,
    scale: u32,
) -> DrawStats {
    let zoom = zoom.max(1);
    let width = hd_length(texture.width(), zoom, scale);
    let height = hd_length(texture.height(), zoom, scale);
    let ulx = anchor.0 - hd_pixels(i32::from(hot.0), zoom, scale);
    let uly = anchor.1 - hd_pixels(i32::from(hot.1), zoom, scale);
    let mut stats = DrawStats::default();

    for y in 0..height {
        let source_y = hd_source_texel(y, zoom, scale, texture.height());

        for x in 0..width {
            let source_x = hd_source_texel(x, zoom, scale, texture.width());
            let Some(color) = texture.texel(source_x as u32, source_y as u32) else {
                continue;
            };

            if color.is_transparent() {
                continue;
            }

            if dst.set(ulx + x, uly + y, color) {
                stats.drawn += 1;
            } else {
                stats.clipped += 1;
            }
        }
    }

    stats
}

/// Samples a mask map and applies `effect(level, current)` to every texel with
/// a non-zero level: the shadow darkening and the silhouette use the same
/// sampling, only the effect differs.
fn draw_mask_scaled(
    dst: &mut RgbaBuffer,
    mask: &HdIndexMap,
    hot: (i16, i16),
    anchor: (i32, i32),
    zoom: u32,
    scale: u32,
    effect: impl Fn(u8, Rgba) -> Rgba,
) -> DrawStats {
    let zoom = zoom.max(1);
    let width = hd_length(mask.width(), zoom, scale);
    let height = hd_length(mask.height(), zoom, scale);
    let ulx = anchor.0 - hd_pixels(i32::from(hot.0), zoom, scale);
    let uly = anchor.1 - hd_pixels(i32::from(hot.1), zoom, scale);
    let mut stats = DrawStats::default();

    for y in 0..height {
        let source_y = hd_source_texel(y, zoom, scale, mask.height());

        for x in 0..width {
            let source_x = hd_source_texel(x, zoom, scale, mask.width());
            let Some(level) = mask.payload(source_x as u32, source_y as u32) else {
                continue;
            };

            if level == 0 {
                continue;
            }

            if dst.modify(ulx + x, uly + y, |color| effect(level, color)) {
                stats.drawn += 1;
            } else {
                stats.clipped += 1;
            }
        }
    }

    stats
}

/// Hot spot of an HD asset: the original hot spot scaled by the resolution
/// ratio of the asset (exactly `×S` for a correct asset), saturated to `i16`.
fn scaled_hot_spot(source: &impl HotSpot, width: u32, height: u32) -> (i16, i16) {
    (
        scaled_hot(source.hotx(), source.width(), width),
        scaled_hot(source.hoty(), source.height(), height),
    )
}

fn scaled_hot(hot: i16, source_len: u16, target_len: u32) -> i16 {
    if source_len == 0 {
        return hot;
    }

    let scaled = i64::from(hot) * i64::from(target_len) / i64::from(source_len);

    scaled.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

/// Hot spot and frame size of a source sheet frame (the loader scales the hot
/// spot of both body and shadow frames the same way).
trait HotSpot {
    fn hotx(&self) -> i16;
    fn hoty(&self) -> i16;
    fn width(&self) -> u16;
    fn height(&self) -> u16;
}

impl HotSpot for SpriteFrame {
    fn hotx(&self) -> i16 {
        self.hotx
    }

    fn hoty(&self) -> i16 {
        self.hoty
    }

    fn width(&self) -> u16 {
        self.width
    }

    fn height(&self) -> u16 {
        self.height
    }
}

impl HotSpot for max_assets::sprite::ShadowFrame {
    fn hotx(&self) -> i16 {
        self.hotx
    }

    fn hoty(&self) -> i16 {
        self.hoty
    }

    fn width(&self) -> u16 {
        self.width
    }

    fn height(&self) -> u16 {
        self.height
    }
}

#[cfg(test)]
#[path = "hd_sprites_tests.rs"]
mod tests;
