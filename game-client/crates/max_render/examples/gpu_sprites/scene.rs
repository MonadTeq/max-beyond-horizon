//! The deterministic unit scene of the GPU sprite-pass gate
//! (`docs/graphics/gpu-sprite-pass-design.md` P5/P6/P7).
//!
//! The scene uses the committed `TANK` sprite and shadow fixtures plus the
//! committed `sdf_sprite_TANK_000_x1` field. It deliberately contains two
//! asset variants and overlapping anchors:
//!
//! * frame 0 draws through the SDF field + HD index map (hard or smooth edge);
//! * frame 1 has no field, so it draws through the plain `Quad` pipeline and
//!   carries a shadow mask with intermediate levels (0/64/128/192/255), which
//!   exercises the exact `darken`/`mix` shadow formula where a modulate blend
//!   would round differently.
//!
//! Both the CPU reference (`HdSpriteRenderer`) and the GPU emitter draw list
//! come from the same `Scene`; the gate compares their pixels.

use std::path::Path;

use max_assets::remaster::{sdf_sprite_tag, RemasterCache, SdfField};
use max_assets::sprite::{decode_shadow, decode_sprite, ShadowFrame, SpriteFrame};
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::gpu_sprites::{
    scalefx_index, ColorSource, IndexTextureKey, IndexTextureKind, SdfTextureKey, SpriteDraw,
    SpriteDrawList, SpritePrim, SpriteSource, SpriteUpscale,
};
use max_render::hd_sprites::{
    scaled_offset, HdIndexFrame, HdIndexMap, HdRecolorState, HdShadowFrame, HdSpriteBank,
    HdSpriteCache, HdSpriteRenderer, IndexPaletteLut, SdfEdgeMode,
};
use max_render::palette::{
    BrightnessLut, ColorCycles, Palette, TeamColors, FULL_BRIGHTNESS_LEVEL, PALETTE_BYTES,
    PALETTE_SIZE,
};
use max_render::render_scale::RenderScale;
use max_render::sprite_atlas::{scale_length, scale_pixels};

/// Logical window size of the scene.
pub const LOGICAL_WIDTH: u32 = 640;
/// Logical window height of the scene.
pub const LOGICAL_HEIGHT: u32 = 480;
/// The shadow offset in source sprite pixels (the `draw_unit_scaled` geometry).
pub const SHADOW_OFFSET: (i32, i32) = (-12, -8);
/// The sprite id under which the scene resolves its GPU textures.
pub const SPRITE_ID: u16 = 7;
/// The two body frames: the SDF variant and the no-field (Quad) variant.
pub const SDF_FRAME: usize = 0;
/// Intermediate-level shadow frame index.
pub const QUAD_FRAME: usize = 1;

const TANK_SHEET: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../max_assets/tests/data/sprite_TANK.bin"
));
const TANK_SHADOW: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../max_assets/tests/data/sprite_S_TANK.bin"
));
const REMASTER_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../max_assets/tests/data/remaster"
);

/// One visible unit of the scene.
#[derive(Debug, Clone, Copy)]
pub struct Unit {
    /// Body frame index (0 = SDF variant, 1 = Quad variant).
    pub frame: usize,
    /// Anchor in map pixels.
    pub anchor: (i32, i32),
}

/// The whole gate scene: the GPU draw list, the CPU reference inputs and the
/// CPU-side texture source.
pub struct Scene {
    /// Presentation scale `S`.
    pub scale: RenderScale,
    /// Camera zoom (`64·k`; integer multiples of 64 are the hard path).
    pub zoom: u32,
    /// Map width in render pixels (`640·S`).
    pub width: u32,
    /// Map height in render pixels (`480·S`).
    pub height: u32,
    /// Terrain/grid layer below the sprites.
    pub under: RgbaBuffer,
    /// Overlay layer above the sprites (opaque markers and transparent rest).
    pub over: RgbaBuffer,
    /// Z-ordered GPU draw records.
    pub sprites: SpriteDrawList,
    /// CPU reference bank (HD index maps and shadow masks, no fields).
    pub bank: HdSpriteBank,
    /// Palette of the scene.
    pub palette: Palette,
    /// Brightness table of the scene.
    pub brightness: BrightnessLut,
    /// Recolor state used by both paths.
    pub state: HdRecolorState,
    /// SDF fields by body frame (`SDF_FRAME` has one).
    pub sdf_fields: Vec<Option<SdfField>>,
    /// Units in draw order.
    pub units: Vec<Unit>,
    /// Presentation upscale mode of the SDF colour pass.
    pub upscale: SpriteUpscale,
}

impl Scene {
    /// Builds the scene at presentation scale `scale` and camera `zoom`.
    ///
    /// With `upscale == ScaleFx` at an integer zoom the CPU reference bank of
    /// `SDF_FRAME` holds the `scalefx_index` map while the GPU draw binds the
    /// 1:1 source map (`index_scale == 1`); at a fractional zoom the bank stays
    /// the nearest ×S map, so the P3 fractional gate compares against the
    /// ordinary nearest draw.
    pub fn new(
        scale: RenderScale,
        zoom: u32,
        units: usize,
        upscale: SpriteUpscale,
    ) -> Result<Self, String> {
        let factor = scale.scale().max(1);
        let width = LOGICAL_WIDTH * factor;
        let height = LOGICAL_HEIGHT * factor;
        let sheet = decode_sprite(TANK_SHEET).map_err(|error| error.to_string())?;
        let shadow_sheet = decode_shadow(TANK_SHADOW).map_err(|error| error.to_string())?;

        if sheet.frame(SDF_FRAME).is_none() || sheet.frame(QUAD_FRAME).is_none() {
            return Err("the TANK fixture must have frames 0 and 1".to_string());
        }

        let source_frame = sheet.frame(SDF_FRAME).expect("checked above");
        let source_shadow = shadow_sheet
            .frame(SDF_FRAME)
            .or_else(|| shadow_sheet.frame(QUAD_FRAME))
            .ok_or("the TANK shadow fixture must have a frame")?;
        let mut frames: Vec<Option<HdIndexFrame>> = vec![None; sheet.len()];
        let mut shadows: Vec<Option<HdShadowFrame>> = vec![None; sheet.len()];
        let cpu_scalefx =
            upscale == SpriteUpscale::ScaleFx && zoom.is_multiple_of(64) && zoom / 64 >= 2;
        frames[SDF_FRAME] = Some(if cpu_scalefx {
            scalefx_frame(source_frame, factor)?
        } else {
            upscaled_frame(source_frame, factor)
        });
        frames[QUAD_FRAME] = Some(upscaled_frame(
            sheet.frame(QUAD_FRAME).expect("checked above"),
            factor,
        ));
        shadows[SDF_FRAME] = Some(upscaled_shadow(source_shadow, factor));
        // The intermediate-level mask deliberately keeps the source geometry
        // and varies the darkening level, so the exact shadow formula is
        // exercised even though the shipped art-bank masks are binary.
        shadows[QUAD_FRAME] = Some(intermediate_shadow(source_shadow, factor)?);

        let bank =
            HdSpriteBank::with_frames(sheet.clone(), Some(shadow_sheet), scale, frames, shadows);

        let palette = ramp_palette();
        let brightness = BrightnessLut::build(&palette);
        let state = HdRecolorState::new(TeamColors::ALL[0], FULL_BRIGHTNESS_LEVEL)
            .with_cycles(&ColorCycles::default());

        let mut sdf_fields: Vec<Option<SdfField>> = vec![None; sheet.len()];
        let cache = RemasterCache::open(Path::new(REMASTER_DIR));
        let field = cache
            .resolve_field(&sdf_sprite_tag("TANK", SDF_FRAME as u16))
            .ok_or_else(|| format!("missing SDF field fixture in {REMASTER_DIR}"))?;
        sdf_fields[SDF_FRAME] = Some(field);

        let (unit_width, unit_height) = unit_size(source_frame, zoom);
        let columns = columns_for(units, width, unit_width);
        let margin = 24_i32;

        let mut scene = Self {
            scale,
            zoom,
            width,
            height,
            under: under_layer(width, height),
            over: over_layer(width, height),
            sprites: SpriteDrawList::new(),
            bank,
            palette,
            brightness,
            state,
            sdf_fields,
            units: Vec::new(),
            upscale,
        };

        let spacing_x = ((unit_width * 3) / 4).max(8);
        let spacing_y = ((unit_height * 3) / 4).max(8);

        for index in 0..units {
            let column = (index % columns.max(1)) as i32;
            let row = (index / columns.max(1)) as i32;
            let frame = if index.is_multiple_of(2) {
                SDF_FRAME
            } else {
                QUAD_FRAME
            };
            let hot = scene.bank.source().frame(frame).map_or((0, 0), |f| {
                (
                    scale_pixels(i32::from(f.hotx), zoom),
                    scale_pixels(i32::from(f.hoty), zoom),
                )
            });
            let anchor = (
                margin + column * spacing_x + hot.0,
                margin + row * spacing_y + hot.1,
            );
            scene.units.push(Unit { frame, anchor });
        }

        scene.sprites = scene.build_draws()?;

        Ok(scene)
    }

    /// Composes the CPU reference frame: under → CPU sprite draws → opaque over.
    pub fn render_cpu(&self, frame: &mut RgbaBuffer) {
        frame.pixels_mut().copy_from_slice(self.under.pixels());
        let renderer =
            HdSpriteRenderer::new(&self.bank, &self.palette, &self.brightness, self.state);
        let mut cache = HdSpriteCache::new();

        for unit in &self.units {
            renderer.draw_unit_scaled(
                frame,
                &mut cache,
                unit.frame,
                unit.anchor,
                SHADOW_OFFSET,
                self.zoom,
            );
        }

        composite_opaque_over(frame, &self.over);
    }

    /// The band mask of the SDF draws: destination pixels whose sampled field
    /// value lies within half of the one-source-texel smoothing cap.
    pub fn sdf_band_mask(&self) -> Vec<bool> {
        let mut band = vec![false; self.width as usize * self.height as usize];

        for draw in &self.sprites.draws {
            if draw.prim != SpritePrim::Sdf {
                continue;
            }
            let Some((sprite, frame)) = draw.sdf else {
                continue;
            };
            if sprite != SPRITE_ID {
                continue;
            }
            let Some(Some(field)) = self.sdf_fields.get(usize::from(frame)) else {
                continue;
            };
            let field_width = field.width();
            let field_height = field.height();
            let (x0, y0, x1, y1) = draw.rect;
            let zoom = draw.zoom.max(1) as f32 / 64.0;

            for y in y0.max(0)..y1.min(self.height as i32) {
                let local_y = (y - y0) as f32 + 0.5;
                let v = local_y / (zoom * field_height as f32);
                for x in x0.max(0)..x1.min(self.width as i32) {
                    let local_x = (x - x0) as f32 + 0.5;
                    let u = local_x / (zoom * field_width as f32);
                    let sd = max_render::hd_sprites::sdf_sample(field, u, v);

                    if (sd - max_render::hd_sprites::SDF_CONTOUR).abs()
                        < 0.5 * max_render::hd_sprites::SDF_MAX_WIDTH
                    {
                        band[y as usize * self.width as usize + x as usize] = true;
                    }
                }
            }
        }

        band
    }

    /// Area comparison of the SDF smooth contract per SDF draw: the summed
    /// smooth coverage against the binary coverage of the same destination
    /// rect. Returns `(absolute_delta, band_pixels, binary_pixels)`.
    pub fn area_check(&self) -> (f64, u64, u64) {
        let mut delta = 0.0_f64;
        let mut band_pixels = 0_u64;
        let mut binary_pixels = 0_u64;

        for draw in &self.sprites.draws {
            if draw.prim != SpritePrim::Sdf {
                continue;
            }
            let Some((sprite, frame)) = draw.sdf else {
                continue;
            };
            if sprite != SPRITE_ID {
                continue;
            }
            let Some(Some(field)) = self.sdf_fields.get(usize::from(frame)) else {
                continue;
            };
            let field_width = field.width();
            let field_height = field.height();
            let (x0, y0, x1, y1) = draw.rect;
            let zoom = draw.zoom.max(1);
            let zoom_f = zoom as f32 / 64.0;
            let du = 1.0 / (zoom_f * field_width as f32);
            let dv = 1.0 / (zoom_f * field_height as f32);
            let mut smooth = 0.0_f64;
            let mut binary = 0_u64;

            for y in y0.max(0)..y1.min(self.height as i32) {
                let local_y = (y - y0) as f32 + 0.5;
                let v = local_y / (zoom_f * field_height as f32);
                let source_y = (((y - y0) as u32 * 64) / zoom).min(field_height - 1) as usize;
                for x in x0.max(0)..x1.min(self.width as i32) {
                    let local_x = (x - x0) as f32 + 0.5;
                    let u = local_x / (zoom_f * field_width as f32);
                    let source_x = (((x - x0) as u32 * 64) / zoom).min(field_width - 1) as usize;
                    let covered =
                        field.distance()[source_y * field_width as usize + source_x] >= 128;

                    if covered {
                        binary += 1;
                    }

                    let sd = max_render::hd_sprites::sdf_sample(field, u, v);
                    let fwidth = (max_render::hd_sprites::sdf_sample(field, u + 0.5 * du, v)
                        - max_render::hd_sprites::sdf_sample(field, u - 0.5 * du, v))
                    .abs()
                        + (max_render::hd_sprites::sdf_sample(field, u, v + 0.5 * dv)
                            - max_render::hd_sprites::sdf_sample(field, u, v - 0.5 * dv))
                        .abs();
                    let alpha = max_render::hd_sprites::sdf_smooth_coverage(
                        sd,
                        fwidth,
                        max_render::hd_sprites::SDF_MAX_WIDTH,
                    );

                    if alpha > 0.0 && alpha < 1.0 {
                        band_pixels += 1;
                    }
                    smooth += f64::from(alpha);
                }
            }

            delta += (smooth - binary as f64).abs();
            binary_pixels += binary;
        }

        (delta, band_pixels, binary_pixels)
    }

    fn build_draws(&self) -> Result<SpriteDrawList, String> {
        let mut draws = SpriteDrawList::new();
        let factor = self.scale.scale().max(1);

        for unit in &self.units {
            let frame = unit.frame;
            let frame_u16 = u16::try_from(frame).map_err(|_| "frame index overflow")?;
            let shadow = self
                .bank
                .hd_shadow(frame)
                .ok_or_else(|| format!("frame {frame} has no shadow"))?;
            let offset = scaled_offset(SHADOW_OFFSET, self.zoom);
            let shadow_anchor = (unit.anchor.0 + offset.0, unit.anchor.1 + offset.1);
            let (shadow_x, shadow_y) = shadow.render_origin(shadow_anchor, self.zoom, factor);
            let (shadow_w, shadow_h) = shadow.render_size(self.zoom, factor);

            draws.draws.push(SpriteDraw {
                prim: SpritePrim::Shadow,
                rect: (shadow_x, shadow_y, shadow_x + shadow_w, shadow_y + shadow_h),
                uv: [0.0, 0.0, 1.0, 1.0],
                sdf: None,
                index: (SPRITE_ID, frame_u16),
                index_scale: factor,
                zoom: self.zoom,
                mode: SdfEdgeMode::Hard,
                color: ColorSource::Silhouette(Rgba::TRANSPARENT),
            });

            if let Some(field) = self.sdf_fields.get(frame).and_then(Option::as_ref) {
                let source = self
                    .bank
                    .source()
                    .frame(frame)
                    .ok_or_else(|| format!("frame {frame} has no source sprite"))?;
                let field_w = field.width();
                let field_h = field.height();
                let x = unit.anchor.0 - scale_pixels(i32::from(source.hotx), self.zoom);
                let y = unit.anchor.1 - scale_pixels(i32::from(source.hoty), self.zoom);
                let w = scale_length(u16::try_from(field_w).unwrap_or(u16::MAX), self.zoom);
                let h = scale_length(u16::try_from(field_h).unwrap_or(u16::MAX), self.zoom);

                draws.draws.push(SpriteDraw {
                    prim: SpritePrim::Sdf,
                    rect: (x, y, x + w, y + h),
                    uv: [
                        0.5 / field_w as f32,
                        0.5 / field_h as f32,
                        1.0 - 0.5 / field_w as f32,
                        1.0 - 0.5 / field_h as f32,
                    ],
                    sdf: Some((SPRITE_ID, frame_u16)),
                    index: (SPRITE_ID, frame_u16),
                    // The upscaler targets the 1:1 source index map only;
                    // the shader ignores it at fractional zoom.
                    index_scale: if self.upscale == SpriteUpscale::ScaleFx {
                        1
                    } else {
                        factor
                    },
                    zoom: self.zoom,
                    mode: if self.zoom.is_multiple_of(64) {
                        SdfEdgeMode::Hard
                    } else {
                        SdfEdgeMode::Smooth
                    },
                    color: ColorSource::IndexLut(self.state),
                });
            } else {
                let hd = self
                    .bank
                    .hd_frame(frame)
                    .ok_or_else(|| format!("frame {frame} has no HD index map"))?;
                let (x, y) = hd.render_origin(unit.anchor, self.zoom, factor);
                let (w, h) = hd.render_size(self.zoom, factor);

                draws.draws.push(SpriteDraw {
                    prim: SpritePrim::Quad,
                    rect: (x, y, x + w, y + h),
                    uv: [0.0, 0.0, 1.0, 1.0],
                    sdf: None,
                    index: (SPRITE_ID, frame_u16),
                    index_scale: factor,
                    zoom: self.zoom,
                    mode: SdfEdgeMode::Hard,
                    color: ColorSource::IndexLut(self.state),
                });
            }
        }

        Ok(draws)
    }
}

impl SpriteSource for Scene {
    fn sdf_field(&self, key: SdfTextureKey) -> Option<SdfField> {
        if key.sprite != SPRITE_ID {
            return None;
        }

        self.sdf_fields
            .get(usize::from(key.frame))
            .and_then(Option::as_ref)
            .cloned()
    }

    fn index_map(&self, key: IndexTextureKey) -> Option<HdIndexMap> {
        if key.sprite != SPRITE_ID {
            return None;
        }

        let frame = usize::from(key.frame);

        match key.kind {
            IndexTextureKind::Frame => {
                // ScaleFX reads the 1:1 source map; the CPU reference bank
                // above already holds the upscaled map for the A/B gate.
                if self.upscale == SpriteUpscale::ScaleFx && frame == SDF_FRAME {
                    if let Some(source) = self.bank.source().frame(frame) {
                        if let Some(map) = source_index_map(source) {
                            return Some(map);
                        }
                    }
                }

                self.bank.hd_frame(frame).map(|f| f.map().clone())
            }
            IndexTextureKind::Shadow => self.bank.hd_shadow(frame).map(|s| s.mask().clone()),
        }
    }

    fn palette_lut(&self, state: HdRecolorState) -> Option<IndexPaletteLut> {
        Some(IndexPaletteLut::with_cycles(
            &self.palette,
            &state.clock(),
            &self.brightness,
            state.team.lut(),
            state.level(),
        ))
    }
}

fn columns_for(units: usize, width: u32, unit_width: i32) -> usize {
    if units == 0 {
        return 1;
    }

    let rows_limit = (width as i32 / (unit_width * 3 / 4).max(8)).max(1) as usize;
    rows_limit.min(units).max(1)
}

fn unit_size(frame: &SpriteFrame, zoom: u32) -> (i32, i32) {
    (
        scale_length(frame.width, zoom),
        scale_length(frame.height, zoom),
    )
}

fn ramp_palette() -> Palette {
    let mut bytes = vec![0_u8; PALETTE_BYTES];

    for index in 0..PALETTE_SIZE {
        let value = (index % 64) as u8;
        bytes[index * 3] = value;
        bytes[index * 3 + 1] = value;
        bytes[index * 3 + 2] = value;
    }

    Palette::from_color_pal(&bytes).expect("ramp palette")
}

fn upscaled_frame(frame: &SpriteFrame, factor: u32) -> HdIndexFrame {
    let width = u32::from(frame.width) * factor;
    let height = u32::from(frame.height) * factor;
    let mut payload = Vec::with_capacity((width * height) as usize);
    let mut coverage = Vec::with_capacity((width * height) as usize);

    for y in 0..height {
        for x in 0..width {
            match frame.pixel(x / factor, y / factor) {
                Some(index) => {
                    payload.push(index);
                    coverage.push(u8::MAX);
                }
                None => {
                    payload.push(0);
                    coverage.push(0);
                }
            }
        }
    }

    HdIndexFrame::new(
        HdIndexMap::from_indices(width, height, payload, coverage).expect("valid HD frame"),
        scaled_hot(frame.hotx, frame.width, width),
        scaled_hot(frame.hoty, frame.height, height),
    )
}

/// The 1:1 source frame as an index map (`R` = palette index, `A` = coverage).
fn source_index_map(frame: &SpriteFrame) -> Option<HdIndexMap> {
    let mut payload = Vec::with_capacity(frame.pixels.len());
    let mut coverage = Vec::with_capacity(frame.pixels.len());

    for pixel in &frame.pixels {
        match pixel {
            Some(index) => {
                payload.push(*index);
                coverage.push(u8::MAX);
            }
            None => {
                payload.push(0);
                coverage.push(0);
            }
        }
    }

    HdIndexMap::from_indices(
        u32::from(frame.width),
        u32::from(frame.height),
        payload,
        coverage,
    )
}

/// The CPU `scalefx_index` reference frame: the `×factor` index map with the
/// source hot spot scaled to the new resolution.
fn scalefx_frame(frame: &SpriteFrame, factor: u32) -> Result<HdIndexFrame, String> {
    let source = source_index_map(frame).ok_or_else(|| "invalid source index map".to_string())?;
    let map = scalefx_index(&source, factor)
        .ok_or_else(|| format!("ScaleFX cannot upscale by x{factor}"))?;
    let width = u32::from(frame.width) * factor;
    let height = u32::from(frame.height) * factor;

    Ok(HdIndexFrame::new(
        map,
        scaled_hot(frame.hotx, frame.width, width),
        scaled_hot(frame.hoty, frame.height, height),
    ))
}

fn upscaled_shadow(frame: &ShadowFrame, factor: u32) -> HdShadowFrame {
    let width = u32::from(frame.width) * factor;
    let height = u32::from(frame.height) * factor;
    let mut mask = vec![0_u8; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            if frame.darkened(x / factor, y / factor) {
                mask[(y * width + x) as usize] = u8::MAX;
            }
        }
    }

    HdShadowFrame::new(
        HdIndexMap::from_indices(
            width,
            height,
            mask,
            vec![u8::MAX; (width * height) as usize],
        )
        .expect("valid HD shadow"),
        scaled_hot(frame.hotx, frame.width, width),
        scaled_hot(frame.hoty, frame.height, height),
    )
}

/// The same shadow geometry with intermediate levels (0/64/128/192/255).
fn intermediate_shadow(frame: &ShadowFrame, factor: u32) -> Result<HdShadowFrame, String> {
    let base = upscaled_shadow(frame, factor);
    let width = base.width();
    let height = base.height();
    let mut payload = vec![0_u8; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            if base.mask().payload(x, y).unwrap_or(0) != 0 {
                payload[(y * width + x) as usize] = match (x + y) % 4 {
                    0 => 64,
                    1 => 128,
                    2 => 192,
                    _ => 255,
                };
            }
        }
    }

    HdIndexMap::from_indices(
        width,
        height,
        payload,
        vec![u8::MAX; (width * height) as usize],
    )
    .map(|mask| HdShadowFrame::new(mask, base.hot_spot().0, base.hot_spot().1))
    .ok_or_else(|| "invalid intermediate shadow map".to_string())
}

fn scaled_hot(hot: i16, source_len: u16, target_len: u32) -> i16 {
    if source_len == 0 {
        return hot;
    }

    let scaled = i64::from(hot) * i64::from(target_len) / i64::from(source_len);

    scaled.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

fn under_layer(width: u32, height: u32) -> RgbaBuffer {
    let mut buffer = RgbaBuffer::new(width, height);

    for y in 0..height {
        for x in 0..width {
            let r = ((x * 3 + y * 5) % 256) as u8;
            let g = ((x * 7 + y * 2) % 256) as u8;
            let b = ((x * 11 + y * 13) % 256) as u8;
            buffer.set(x as i32, y as i32, Rgba::rgb(r, g, b));
        }
    }

    buffer
}

fn over_layer(width: u32, height: u32) -> RgbaBuffer {
    let mut buffer = RgbaBuffer::filled(width, height, Rgba::TRANSPARENT);
    let marker = Rgba::rgb(230, 220, 40);

    for y in 0..height {
        for x in 0..width {
            if x % 127 == 0 || y % 113 == 0 {
                buffer.set(x as i32, y as i32, marker);
            }
        }
    }

    buffer
}

fn composite_opaque_over(frame: &mut RgbaBuffer, over: &RgbaBuffer) {
    let pixels = frame.pixels_mut();

    for (index, texel) in over.pixels().chunks_exact(4).enumerate() {
        if texel[3] == u8::MAX {
            let offset = index * 4;
            pixels[offset..offset + 4].copy_from_slice(texel);
        }
    }
}
