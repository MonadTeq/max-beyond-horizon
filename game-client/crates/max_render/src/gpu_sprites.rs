//! The pure data model of the raw-GPU sprite pass
//! (`docs/graphics/gpu-sprite-pass-design.md`).
//!
//! Nothing here touches SDL: the instanced draw record, the texture keys, the
//! batch key and the source seam the emitter (`max_app`) fills and the GPU
//! presenter consumes. The SDL parts live in `gpu_present` behind the `sdl`
//! feature, so the headless build still carries the draw-list types.
//!
//! # Frames and indices
//!
//! * [`IndexTextureKey`] identifies one RGBA8 `R = payload, A = coverage` map.
//!   The payload is the palette index of a body frame or the darkening level of
//!   a shadow mask, so the key carries [`IndexTextureKind`] to keep the two
//!   maps of the same `(sprite, frame)` apart.
//! * [`SdfTextureKey`] identifies one R8 UNORM signed-distance field, always
//!   authored at 1:1 source resolution.
//! * [`IndexTextureKey`] / [`SdfTextureKey`] are resolved by [`SpriteSource`]
//!   on the first upload; the presenter caches the GPU textures afterwards.
//!
//! # Instance layout
//!
//! [`SpriteInstance`] is 64 bytes (`#[repr(C)]`, four `vec4`s), matching the
//! std140 instance attributes of `sdf_sprite.vert`. The `mode` vector carries
//! the shader knobs per draw:
//!
//! | lane | meaning |
//! |---|---|
//! | `x` | colour source: `0` silhouette, `1` pre-recolored texture, `2` index + LUT |
//! | `y` | edge mode: `0` hard/nearest, `1` smooth SDF |
//! | `z` | index-map texel scale (`1` source frame, `S` HD index map) |
//! | `w` | nearest-texel divisor `k = zoom / 64` (D4) |
//!
//! The exact-nearest rule is `source = floor(relative * texel_scale / k)`;
//! at integer HD zoom (`k == S`) an HD index map lands on
//! `floor(relative)`, the 1:1 source frame on `floor(relative / S)`, both equal
//! to the CPU renderer's `source_coordinate` / `hd_source_texel`.

use max_assets::remaster::SdfField;

use crate::buffer::Rgba;
use crate::hd_sprites::{HdIndexMap, HdRecolorState, IndexPaletteLut, SdfEdgeMode};

// The index-domain ScaleFX reference of the shader branch
// (`docs/graphics/pixelart-upscaling.md` P0).
pub mod scalefx;

pub use self::scalefx::scalefx_index;

/// Stable id of a sprite resource plus the frame inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SdfTextureKey {
    /// Stable sprite id of the bank (`HdSpriteBank::id`).
    pub sprite: u16,
    /// Frame index in the bank.
    pub frame: u16,
}

/// Which of the two RGBA8 payload maps of a `(sprite, frame)` is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndexTextureKind {
    /// Body/connector/turret index map (`R = palette index`).
    Frame,
    /// Shadow darkening mask (`R = level`).
    Shadow,
}

/// Key of an uploaded RGBA8 index map: `(sprite, frame, kind)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndexTextureKey {
    /// Stable sprite id of the bank.
    pub sprite: u16,
    /// Frame index in the bank (body frame or shadow mask index).
    pub frame: u16,
    /// Body index map or shadow mask.
    pub kind: IndexTextureKind,
}

impl IndexTextureKey {
    /// Body index map key.
    pub fn frame(sprite: u16, frame: u16) -> Self {
        Self {
            sprite,
            frame,
            kind: IndexTextureKind::Frame,
        }
    }

    /// Shadow mask key.
    pub fn shadow(sprite: u16, frame: u16) -> Self {
        Self {
            sprite,
            frame,
            kind: IndexTextureKind::Shadow,
        }
    }
}

/// The three fragment pipelines of the pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpritePrim {
    /// Modulate (darken) shadow mask.
    Shadow,
    /// SDF coverage + colour (class A with a field).
    Sdf,
    /// Plain textured quad (class B / no field).
    Quad,
}

/// Where the colour of an instance comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSource {
    /// Solid team colour (the small-zoom silhouette mode).
    Silhouette(Rgba),
    /// Index map recoloured by the 256-entry palette LUT of `state`.
    IndexLut(HdRecolorState),
}

impl ColorSource {
    /// The `mode.x` shader value of this colour source.
    pub fn mode(self) -> f32 {
        match self {
            Self::Silhouette(_) => COLOR_SILHOUETTE,
            Self::IndexLut(_) => COLOR_INDEX_LUT,
        }
    }
}

/// Colour-mode shader constants (the same values in the fragment shaders).
pub const COLOR_SILHOUETTE: f32 = 0.0;
/// Pre-recolored RGB in `u_index` (compatibility mode kept by the shader; the
/// emitter currently draws the index + LUT route).
pub const COLOR_TEXTURE: f32 = 1.0;
/// Index map + palette LUT (D3).
pub const COLOR_INDEX_LUT: f32 = 2.0;
/// Hard nearest-texel edge (integer zoom, D4).
pub const EDGE_HARD: f32 = 0.0;
/// Smooth SDF edge (fractional zoom).
pub const EDGE_SMOOTH: f32 = 1.0;
/// Presentation upscale mode of the SDF sprite colour pass: nearest index
/// (`u_frame.index.z == UPSCALE_NONE`, the byte-exact default).
pub const UPSCALE_NONE: f32 = 0.0;
/// Presentation upscale mode of the SDF sprite colour pass: ScaleFX on the
/// palette-index channel (`u_frame.index.z == UPSCALE_SCALEFX`), hard integer
/// zoom and a 1:1 source index map only
/// (`docs/graphics/pixelart-upscaling.md` §4.3).
pub const UPSCALE_SCALEFX: f32 = 1.0;

/// Presentation upscale mode of the SDF sprite colour pass.
///
/// This is a frame-wide uniform (`SpriteFrame.index.z`), not a per-instance
/// flag: the 64-byte [`SpriteInstance`] layout stays unchanged. The default
/// [`Self::None`] keeps the nearest/SDF frame byte-for-byte; [`Self::ScaleFx`]
/// is the opt-in index-domain upscaler of
/// `docs/graphics/pixelart-upscaling.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpriteUpscale {
    /// Nearest palette index, the byte-exact golden default.
    #[default]
    None,
    /// ScaleFX corner chamfer over the palette-index map (hard mode, 1:1
    /// source index map only).
    ScaleFx,
}

impl SpriteUpscale {
    /// Stable name of the mode (`none` / `scalefx`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ScaleFx => "scalefx",
        }
    }

    /// Parses `none` or `scalefx` (case-insensitive).
    pub fn parse_flag(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("none") {
            Some(Self::None)
        } else if value.eq_ignore_ascii_case("scalefx") {
            Some(Self::ScaleFx)
        } else {
            None
        }
    }

    /// The `SpriteFrame.index.z` shader value of the mode.
    pub const fn shader_value(self) -> f32 {
        match self {
            Self::None => UPSCALE_NONE,
            Self::ScaleFx => UPSCALE_SCALEFX,
        }
    }
}

/// One resolved unit-sprite draw the GPU pass will execute.
#[derive(Debug, Clone, PartialEq)]
pub struct SpriteDraw {
    /// Which fragment pipeline draws it.
    pub prim: SpritePrim,
    /// Destination rect in map-buffer pixels: `(ulx, uly, x1, y1)`.
    pub rect: (i32, i32, i32, i32),
    /// Field UV rect (texel-centred corners). The smooth SDF shader derives its
    /// UV from the pixel position and `zoom / 64` (the CPU golden contract);
    /// the rect stays part of the shared vertex contract.
    pub uv: [f32; 4],
    /// `(sprite, frame)` of the SDF field when `prim == Sdf`.
    pub sdf: Option<(u16, u16)>,
    /// `(sprite, frame)` of the index map or shadow mask.
    pub index: (u16, u16),
    /// Texel scale of the index map: `1` for a source frame, `S` for an HD map.
    pub index_scale: u32,
    /// Camera zoom of the draw; `zoom / 64` is the D4 nearest-texel divisor.
    pub zoom: u32,
    /// Hard (integer zoom) or smooth (fractional zoom) SDF edge.
    pub mode: SdfEdgeMode,
    /// Colour source of the body.
    pub color: ColorSource,
}

impl SpriteDraw {
    /// Index texture key of this draw (body index map or shadow mask).
    pub fn index_key(&self) -> IndexTextureKey {
        match self.prim {
            SpritePrim::Shadow => IndexTextureKey::shadow(self.index.0, self.index.1),
            _ => IndexTextureKey::frame(self.index.0, self.index.1),
        }
    }

    /// SDF texture key, if the draw has a field.
    pub fn sdf_key(&self) -> Option<SdfTextureKey> {
        self.sdf
            .map(|(sprite, frame)| SdfTextureKey { sprite, frame })
    }

    /// The batch key that changes the bound samplers and blend state.
    pub fn batch_key(&self) -> BatchKey {
        match self.prim {
            SpritePrim::Shadow => BatchKey::Shadow {
                mask: self.index_key(),
            },
            SpritePrim::Sdf => match (self.sdf_key(), self.color) {
                (Some(sdf), ColorSource::Silhouette(_)) => BatchKey::Silhouette { sdf },
                (Some(sdf), ColorSource::IndexLut(lut)) => BatchKey::Sdf {
                    sdf,
                    index: self.index_key(),
                    lut,
                },
                // The emitter never produces an SDF draw without a field; the
                // plain quad handles the per-asset fallback instead.
                (None, _) => BatchKey::Quad {
                    index: self.index_key(),
                    lut: match self.color {
                        ColorSource::IndexLut(lut) => lut,
                        ColorSource::Silhouette(_) => HdRecolorState::default(),
                    },
                },
            },
            SpritePrim::Quad => BatchKey::Quad {
                index: self.index_key(),
                lut: match self.color {
                    ColorSource::IndexLut(lut) => lut,
                    ColorSource::Silhouette(_) => HdRecolorState::default(),
                },
            },
        }
    }
}

/// Everything that changes a pipeline's bound samplers mid-pass.
///
/// The presenter walks the draw stream and starts a new draw call only when the
/// key changes — **consecutive** runs only, never a re-sort (D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatchKey {
    /// Modulate shadow pass with one mask.
    Shadow { mask: IndexTextureKey },
    /// SDF pass with a field, an index map and a palette LUT.
    Sdf {
        sdf: SdfTextureKey,
        index: IndexTextureKey,
        lut: HdRecolorState,
    },
    /// Plain textured quad with an index map and a palette LUT.
    Quad {
        index: IndexTextureKey,
        lut: HdRecolorState,
    },
    /// SDF pass with the solid team colour (no index/LUT).
    Silhouette { sdf: SdfTextureKey },
}

/// One consecutive run of the same [`BatchKey`] in the Z-ordered stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchRun {
    /// Sampler state of the run.
    pub key: BatchKey,
    /// First instance of the run.
    pub start: usize,
    /// Number of instances in the run.
    pub count: usize,
}

/// The Z-ordered unit-sprite layer of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpriteDrawList {
    /// Draws in `draw_order_layered` order.
    pub draws: Vec<SpriteDraw>,
}

impl SpriteDrawList {
    /// Empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` when the frame has no sprite draw.
    pub fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }

    /// Number of draws.
    pub fn len(&self) -> usize {
        self.draws.len()
    }

    /// Consecutive runs of one batch key, in draw order (never re-sorted).
    pub fn batch_runs(&self) -> Vec<BatchRun> {
        let mut runs: Vec<BatchRun> = Vec::new();

        for (index, draw) in self.draws.iter().enumerate() {
            let key = draw.batch_key();

            match runs.last_mut() {
                Some(run) if run.key == key => run.count += 1,
                _ => runs.push(BatchRun {
                    key,
                    start: index,
                    count: 1,
                }),
            }
        }

        runs
    }

    /// The 64-byte GPU instances in draw order.
    pub fn instances(&self) -> Vec<SpriteInstance> {
        self.draws.iter().map(SpriteInstance::from_draw).collect()
    }
}

/// One sprite draw in the instanced pass (64 bytes, `#[repr(C)]`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct SpriteInstance {
    /// Destination rect in map pixels: `x0, y0, x1, y1`.
    pub rect: [f32; 4],
    /// Field UV rect for the smooth path (texel-centred corners).
    pub uv: [f32; 4],
    /// `x` colour source, `y` edge mode, `z` index scale, `w` nearest divisor.
    pub mode: [f32; 4],
    /// Silhouette RGBA, used when `mode.x == 0`.
    pub silhouette: [f32; 4],
}

/// Bytes of one [`SpriteInstance`] (the instance vertex pitch).
pub const SPRITE_INSTANCE_BYTES: u32 = 64;

// Compile-time lock: the GPU vertex layout declares a 64-byte instance pitch.
const _: () = assert!(std::mem::size_of::<SpriteInstance>() == SPRITE_INSTANCE_BYTES as usize);

impl SpriteInstance {
    /// Instance of one resolved draw.
    pub fn from_draw(draw: &SpriteDraw) -> Self {
        let [r, g, b, a] = match draw.color {
            ColorSource::Silhouette(color) => color.to_rgba(),
            ColorSource::IndexLut(_) => [0, 0, 0, 0],
        };
        let (color_mode, edge_mode) = match draw.color {
            ColorSource::Silhouette(_) => (COLOR_SILHOUETTE, edge_mode(draw.mode)),
            ColorSource::IndexLut(_) => (COLOR_INDEX_LUT, edge_mode(draw.mode)),
        };

        Self {
            rect: [
                draw.rect.0 as f32,
                draw.rect.1 as f32,
                draw.rect.2 as f32,
                draw.rect.3 as f32,
            ],
            uv: draw.uv,
            mode: [
                color_mode,
                edge_mode,
                draw.index_scale.max(1) as f32,
                draw.zoom.max(1) as f32 / 64.0,
            ],
            silhouette: [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                f32::from(a) / 255.0,
            ],
        }
    }
}

fn edge_mode(mode: SdfEdgeMode) -> f32 {
    match mode {
        SdfEdgeMode::Hard => EDGE_HARD,
        SdfEdgeMode::Smooth => EDGE_SMOOTH,
    }
}

/// Byte stream of the instance array for the vertex-buffer upload.
///
/// The crate forbids `unsafe`, so the 16 `f32` fields are serialised one by one
/// in the native byte order the GPU buffer expects.
pub fn instance_bytes(instances: &[SpriteInstance]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(instances.len() * SPRITE_INSTANCE_BYTES as usize);

    for instance in instances {
        for value in instance
            .rect
            .iter()
            .chain(instance.uv.iter())
            .chain(instance.mode.iter())
            .chain(instance.silhouette.iter())
        {
            bytes.extend_from_slice(&value.to_ne_bytes());
        }
    }

    bytes
}

/// The exact CPU shadow formula the compute pass reproduces:
/// `color.mix(color.darken(SHADOW_BRIGHTNESS_LEVEL), level)` with truncating
/// integer arithmetic. The alpha channel is unchanged by the mix of a colour
/// with itself.
///
/// This is the mirror of `sprite_shadow.comp`'s `shadow_channel`; the unit
/// tests lock it against `Rgba::mix`/`Rgba::darken` for every channel value
/// and every mask level, including the intermediate levels where a modulate
/// blend rounds differently.
pub fn shadow_apply(color: Rgba, level: u8) -> Rgba {
    let level = u32::from(level);
    let channel = |value: u8| {
        let value = u32::from(value);
        let darkened = (value * 5 * 32) / 224;
        ((value * (255 - level) + darkened * level) / 255) as u8
    };

    Rgba {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        a: color.a,
    }
}

/// Per-frame source of the CPU-side textures and palette LUTs the pass uploads.
///
/// Implemented by the application (`max_app`) over the HD presenter and the
/// loaded assets. The methods return owned values because an upload happens
/// **once per key** and the presenter's cache keeps the GPU texture afterwards.
pub trait SpriteSource {
    /// Decoded R8 field of `key`, if the assets have one.
    fn sdf_field(&self, key: SdfTextureKey) -> Option<SdfField>;
    /// Index map / shadow mask of `key` (HD map or the 1:1 source fallback).
    fn index_map(&self, key: IndexTextureKey) -> Option<HdIndexMap>;
    /// Palette LUT of one recolor state.
    fn palette_lut(&self, state: HdRecolorState) -> Option<IndexPaletteLut>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team_color_state() -> HdRecolorState {
        HdRecolorState::default()
    }

    fn sample_draw(prim: SpritePrim, index: (u16, u16), color: ColorSource) -> SpriteDraw {
        SpriteDraw {
            prim,
            rect: (1, 2, 11, 22),
            uv: [0.0, 0.0, 1.0, 1.0],
            sdf: matches!(prim, SpritePrim::Sdf).then_some(index),
            index,
            index_scale: 2,
            zoom: 128,
            mode: SdfEdgeMode::Hard,
            color,
        }
    }

    #[test]
    fn the_upscale_mode_parses_and_maps_to_the_uniform_lane() {
        assert_eq!(SpriteUpscale::default(), SpriteUpscale::None);

        for (flag, expected) in [
            ("none", SpriteUpscale::None),
            ("NONE", SpriteUpscale::None),
            ("scalefx", SpriteUpscale::ScaleFx),
            ("ScaleFX", SpriteUpscale::ScaleFx),
        ] {
            assert_eq!(SpriteUpscale::parse_flag(flag), Some(expected), "{flag}");
        }

        assert_eq!(SpriteUpscale::parse_flag("xbrz"), None);
        assert_eq!(SpriteUpscale::None.label(), "none");
        assert_eq!(SpriteUpscale::ScaleFx.label(), "scalefx");
        assert_eq!(SpriteUpscale::None.shader_value(), UPSCALE_NONE);
        assert_eq!(SpriteUpscale::ScaleFx.shader_value(), UPSCALE_SCALEFX);
    }

    #[test]
    fn the_instance_is_exactly_sixty_four_bytes() {
        assert_eq!(std::mem::size_of::<SpriteInstance>(), 64);
        assert_eq!(SPRITE_INSTANCE_BYTES, 64);
        assert_eq!(
            std::mem::size_of::<SpriteInstance>() / std::mem::size_of::<f32>(),
            16
        );
    }

    #[test]
    fn the_mode_vector_packs_color_edge_index_scale_and_divisor() {
        let draw = sample_draw(
            SpritePrim::Sdf,
            (3, 7),
            ColorSource::IndexLut(team_color_state()),
        );
        let instance = SpriteInstance::from_draw(&draw);

        assert_eq!(instance.rect, [1.0, 2.0, 11.0, 22.0]);
        assert_eq!(instance.mode, [COLOR_INDEX_LUT, EDGE_HARD, 2.0, 2.0]);
    }

    #[test]
    fn the_silhouette_instance_carries_the_team_color() {
        let draw = sample_draw(
            SpritePrim::Sdf,
            (3, 7),
            ColorSource::Silhouette(Rgba::from_rgb([10, 20, 30])),
        );
        let instance = SpriteInstance::from_draw(&draw);

        assert_eq!(instance.mode[0], COLOR_SILHOUETTE);
        assert_eq!(instance.silhouette[0], 10.0 / 255.0);
        assert_eq!(instance.silhouette[3], 1.0);
        assert_eq!(
            draw.batch_key(),
            BatchKey::Silhouette {
                sdf: SdfTextureKey {
                    sprite: 3,
                    frame: 7
                }
            }
        );
    }

    #[test]
    fn batch_runs_are_consecutive_only_and_never_sorted() {
        let state = ColorSource::IndexLut(team_color_state());
        let a = sample_draw(SpritePrim::Sdf, (1, 0), state);
        let b = sample_draw(SpritePrim::Quad, (2, 0), state);
        let list = SpriteDrawList {
            draws: vec![a.clone(), a.clone(), b.clone(), a],
        };
        let runs = list.batch_runs();

        assert_eq!(runs.len(), 3, "same key returns only as a new run");
        assert_eq!(runs[0].start, 0);
        assert_eq!(runs[0].count, 2);
        assert_eq!(runs[1].start, 2);
        assert_eq!(runs[2].start, 3);
        assert_eq!(runs[0].key, list.draws[0].batch_key());
        assert_eq!(runs[1].key, list.draws[2].batch_key());
    }

    #[test]
    fn the_shadow_mask_and_body_map_keys_do_not_collide() {
        let state = ColorSource::IndexLut(team_color_state());
        let body = sample_draw(SpritePrim::Sdf, (1, 4), state);
        let shadow = sample_draw(
            SpritePrim::Shadow,
            (1, 4),
            ColorSource::Silhouette(Rgba::TRANSPARENT),
        );

        assert_ne!(body.index_key(), shadow.index_key());
        assert_eq!(body.index_key().kind, IndexTextureKind::Frame);
        assert_eq!(shadow.index_key().kind, IndexTextureKind::Shadow);
    }

    #[test]
    fn the_shadow_formula_matches_rgba_darken_then_mix_for_every_level() {
        use crate::palette::SHADOW_BRIGHTNESS_LEVEL;

        for level in 0..=u8::MAX {
            for channel in 0..=u8::MAX {
                let color = Rgba::rgb(channel, channel, channel);
                let expected = color.mix(color.darken(SHADOW_BRIGHTNESS_LEVEL), level);

                assert_eq!(
                    shadow_apply(color, level),
                    expected,
                    "shadow level {level}, channel {channel}"
                );
            }
        }
    }

    #[test]
    fn the_shadow_formula_leaves_alpha_unchanged_and_reproduces_the_documented_risk() {
        use crate::palette::SHADOW_BRIGHTNESS_LEVEL;

        let color = Rgba::from_rgba([50, 60, 70, 255]);
        let level = 64;

        assert_eq!(
            shadow_apply(color, level),
            Rgba::from_rgba([46, 55, 64, 255]),
            "the CPU truncation gives (46, 55, 64)"
        );

        let translucent = Rgba::from_rgba([50, 60, 70, 128]);
        assert_eq!(shadow_apply(translucent, level).a, 128);
        assert_eq!(
            shadow_apply(translucent, level),
            translucent.mix(translucent.darken(SHADOW_BRIGHTNESS_LEVEL), level)
        );
    }

    #[test]
    fn the_instance_byte_view_has_one_record_per_draw() {
        let state = ColorSource::IndexLut(team_color_state());
        let list = SpriteDrawList {
            draws: vec![
                sample_draw(SpritePrim::Sdf, (1, 0), state),
                sample_draw(SpritePrim::Quad, (2, 0), state),
            ],
        };
        let instances = list.instances();

        assert_eq!(instances.len(), 2);
        assert_eq!(instance_bytes(&instances).len(), 128);
    }
}
