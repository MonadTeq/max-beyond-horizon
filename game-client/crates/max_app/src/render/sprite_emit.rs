//! The CPU emitter of the GPU sprite pass (`docs/graphics/gpu-sprite-pass-design.md`
//! §6): it resolves the same body/connector/turret frames and geometry as
//! `draw_unit_sprites_with_animation_hd` and fills a
//! [`max_render::gpu_sprites::SpriteDrawList`] instead of writing pixels.
//!
//! The CPU `SpriteRenderer`/`HdSpriteRenderer` stay the golden reference; this
//! module only computes the Z-ordered draw records. Geometry is the same pure
//! helper set (`scale_length`/`scale_pixels` for the 1:1 SDF/source frames and
//! `HdIndexFrame::render_size/render_origin` for the ×S maps), so the emitter
//! and the CPU paths cannot diverge.

use super::*;

use max_render::gpu_sprites::{ColorSource, SpriteDraw, SpriteDrawList, SpritePrim};
use max_render::hd_sprites::{
    is_silhouette_zoom, scaled_offset, HdRecolorState, HdSpriteBank, SdfEdgeMode,
};
use max_render::palette::ColorCycles;
use max_render::sprite_atlas::{scale_length, scale_pixels};

/// Per-frame data shared by every draw of one unit.
struct UnitContext<'a> {
    sprite: &'a crate::assets::LoadedSprite,
    bank: Option<&'a HdSpriteBank>,
    sprite_id: u16,
    zoom: u32,
    scale: u32,
    state: HdRecolorState,
    silhouette: Option<Rgba>,
    silhouette_zoom: bool,
    edge: SdfEdgeMode,
    shadow_offset: (i32, i32),
}

/// Emits the shadow → body → connectors → turret draws of one unit.
///
/// Returns `None` when the type has no loaded sprite resource (the caller then
/// draws the team marker, as on the CPU path).
#[allow(clippy::too_many_arguments)]
pub fn emit_unit_sprite_draws(
    assets: &crate::assets::Assets,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    image_base: i16,
    body_angle: u8,
    animation: FrameAnimation,
    effects: bool,
    connectors: u16,
    anchor: (i32, i32),
    zoom: u32,
    hd: &HdPresenter,
    cycles: &ColorCycles,
    draws: &mut SpriteDrawList,
) -> Option<UnitSpriteStats> {
    let sprite = assets.sprite(unit.unit_type)?;
    let sprite_id = hd.sprite_id(unit.unit_type)?;
    let bank = hd.sprite_bank(unit.unit_type);
    let scale = hd.scale().scale().max(1);

    let sentry_frames = sprite
        .frame_info
        .map(|info| usize::from(info.image_count))
        .filter(|frames| *frames > 0)
        .unwrap_or(sprite.sheet.len());
    let mut image_index = unit_frame_index_with_animation(
        unit,
        image_base,
        sprite.sheet.len(),
        sentry_frames,
        body_angle,
        animation,
        effects,
    );

    if let Some(info) = sprite.frame_info.as_ref() {
        if let Some(fire) = firing_body_frame_index(info, unit, body_angle) {
            image_index = fire.min(sprite.sheet.len().saturating_sub(1));
        }
    }

    // Without a source frame there is nothing to draw in either path.
    sprite.frame_at(image_index)?;

    let colors = TeamColors::ALL
        .get(unit.team.0 as usize)
        .copied()
        .unwrap_or(TeamColors::Derelict);
    let level = presentation.brightness.min(FULL_BRIGHTNESS_LEVEL);
    let state = HdRecolorState::new(colors, level).with_cycles(cycles);
    let zoom_max = zoom.max(1);
    let edge = if zoom_max.is_multiple_of(64) {
        SdfEdgeMode::Hard
    } else {
        SdfEdgeMode::Smooth
    };
    let silhouette_zoom = is_silhouette_zoom(zoom_max);
    let silhouette = silhouette_zoom.then(|| crate::hud::team_color(unit.team));
    let shadow_offset = shadow_render_offset(presentation);

    let context = UnitContext {
        sprite,
        bank,
        sprite_id,
        zoom: zoom_max,
        scale,
        state,
        silhouette,
        silhouette_zoom,
        edge,
        shadow_offset,
    };

    let mut stats = UnitSpriteStats::default();

    stats.unit = emit_frame(&context, image_index, anchor, draws);

    for index in connector_frame_indices(sprite, connectors) {
        if sprite.sheet.frame(index).is_some() {
            stats.connectors += emit_frame(&context, index, anchor, draws);
        }
    }

    if unit.flags & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
        let firing_index = sprite
            .frame_info
            .as_ref()
            .and_then(|info| firing_turret_frame_index(info, unit))
            .filter(|index| *index < sprite.sheet.len());
        let spinning_index = if effects && spinning_turret_animation_active(unit) {
            sprite
                .frame_info
                .as_ref()
                .and_then(|info| spinning_turret_frame_index(info, unit, animation))
                .filter(|index| *index < sprite.sheet.len())
        } else {
            None
        };
        let turret_index = firing_index.or(spinning_index).or_else(|| {
            sprite
                .frame_info
                .as_ref()
                .filter(|info| info.turret_image_count > 0)
                .map(|info| info.turret_frame_index(unit.turret_angle))
        });

        if let Some(index) = turret_index {
            let offset = scaled_offset(sprite.turret_offset(body_angle), zoom_max);
            let turret_anchor = (anchor.0 + offset.0, anchor.1 + offset.1);

            stats.turret = emit_frame(&context, index, turret_anchor, draws);
        }
    }

    Some(stats)
}

/// Emits the shadow and body of one frame (the `draw_unit_scaled` order).
fn emit_frame(
    context: &UnitContext<'_>,
    index: usize,
    anchor: (i32, i32),
    draws: &mut SpriteDrawList,
) -> u32 {
    let mut drawn = 0;

    if push_shadow(context, index, anchor, draws) {
        drawn += 1;
    }

    if push_body(context, index, anchor, draws) {
        drawn += 1;
    }

    drawn
}

/// Pushes the shadow mask draw of `index`, if the assets have one.
fn push_shadow(
    context: &UnitContext<'_>,
    index: usize,
    anchor: (i32, i32),
    draws: &mut SpriteDrawList,
) -> bool {
    let offset = scaled_offset(context.shadow_offset, context.zoom);
    let shadow_anchor = (anchor.0 + offset.0, anchor.1 + offset.1);

    if let Some(shadow) = context.bank.and_then(|bank| bank.hd_shadow(index)) {
        let (x, y) = shadow.render_origin(shadow_anchor, context.zoom, context.scale);
        let (w, h) = shadow.render_size(context.zoom, context.scale);

        draws.draws.push(SpriteDraw {
            prim: SpritePrim::Shadow,
            rect: (x, y, x + w, y + h),
            uv: [0.0, 0.0, 1.0, 1.0],
            sdf: None,
            index: (context.sprite_id, u16::try_from(index).unwrap_or(u16::MAX)),
            index_scale: context.scale,
            zoom: context.zoom,
            mode: SdfEdgeMode::Hard,
            color: ColorSource::Silhouette(Rgba::TRANSPARENT),
        });

        return true;
    }

    let source = context
        .bank
        .and_then(|bank| bank.source_shadow())
        .or(context.sprite.shadow.as_ref());

    let Some(shadow) = source.and_then(|sheet| sheet.frame(index)) else {
        return false;
    };
    let (x, y) = source_origin(shadow.hotx, shadow.hoty, shadow_anchor, context.zoom);
    let w = scale_length(shadow.width, context.zoom);
    let h = scale_length(shadow.height, context.zoom);

    draws.draws.push(SpriteDraw {
        prim: SpritePrim::Shadow,
        rect: (x, y, x + w, y + h),
        uv: [0.0, 0.0, 1.0, 1.0],
        sdf: None,
        index: (context.sprite_id, u16::try_from(index).unwrap_or(u16::MAX)),
        index_scale: 1,
        zoom: context.zoom,
        mode: SdfEdgeMode::Hard,
        color: ColorSource::Silhouette(Rgba::TRANSPARENT),
    });

    true
}

/// Pushes the body/connector/turret draw of `index`.
fn push_body(
    context: &UnitContext<'_>,
    index: usize,
    anchor: (i32, i32),
    draws: &mut SpriteDrawList,
) -> bool {
    let frame_index = u16::try_from(index).unwrap_or(u16::MAX);
    let hd_frame = context.bank.and_then(|bank| bank.hd_frame(index));
    let sdf_frame = context.bank.and_then(|bank| bank.sdf_frame(index));

    // The SDF field is authored at 1:1 with the original hot spot, so its draw
    // rect follows the 1:1 length rule, not the ×S index-map geometry.
    if let Some(sdf) = sdf_frame {
        let (field_w, field_h) = (sdf.width(), sdf.height());
        let (hotx, hoty) = sdf.hot_spot();
        let (x, y) = source_origin(hotx, hoty, anchor, context.zoom);
        let w = scale_length(u16::try_from(field_w).unwrap_or(u16::MAX), context.zoom);
        let h = scale_length(u16::try_from(field_h).unwrap_or(u16::MAX), context.zoom);
        let (index_scale, index_exists) = match hd_frame {
            Some(_) => (context.scale, true),
            None => (1, context.source_frame(index).is_some()),
        };

        if !index_exists {
            return false;
        }

        let color = if context.silhouette_zoom {
            ColorSource::Silhouette(context.silhouette.unwrap_or(Rgba::TRANSPARENT))
        } else {
            ColorSource::IndexLut(context.state)
        };
        let uv = [
            0.5 / field_w as f32,
            0.5 / field_h as f32,
            1.0 - 0.5 / field_w as f32,
            1.0 - 0.5 / field_h as f32,
        ];

        draws.draws.push(SpriteDraw {
            prim: SpritePrim::Sdf,
            rect: (x, y, x + w, y + h),
            uv,
            sdf: Some((context.sprite_id, frame_index)),
            index: (context.sprite_id, frame_index),
            index_scale,
            zoom: context.zoom,
            mode: context.edge,
            color,
        });

        return true;
    }

    // No field: the HD index map when present, the 1:1 source frame otherwise.
    let (x, y, w, h, index_scale) = match hd_frame {
        Some(frame) => {
            let (x, y) = frame.render_origin(anchor, context.zoom, context.scale);
            let (w, h) = frame.render_size(context.zoom, context.scale);

            (x, y, w, h, context.scale)
        }
        None => {
            let Some(frame) = context.source_frame(index) else {
                return false;
            };
            let (x, y) = source_origin(frame.hotx, frame.hoty, anchor, context.zoom);
            let w = scale_length(frame.width, context.zoom);
            let h = scale_length(frame.height, context.zoom);

            (x, y, w, h, 1)
        }
    };

    draws.draws.push(SpriteDraw {
        prim: SpritePrim::Quad,
        rect: (x, y, x + w, y + h),
        uv: [0.0, 0.0, 1.0, 1.0],
        sdf: None,
        index: (context.sprite_id, frame_index),
        index_scale,
        zoom: context.zoom,
        mode: SdfEdgeMode::Hard,
        color: ColorSource::IndexLut(context.state),
    });

    true
}

impl UnitContext<'_> {
    /// The 1:1 source frame of `index` (the bank's sheet, or the asset sheet
    /// when the type has no HD bank at all).
    fn source_frame(&self, index: usize) -> Option<&max_assets::sprite::SpriteFrame> {
        self.bank
            .map(|bank| bank.source())
            .unwrap_or(&self.sprite.sheet)
            .frame(index)
    }
}

/// `anchor - scale_pixels(hot, zoom)` — the 1:1 hot-spot placement.
fn source_origin(hotx: i16, hoty: i16, anchor: (i32, i32), zoom: u32) -> (i32, i32) {
    (
        anchor.0 - scale_pixels(i32::from(hotx), zoom),
        anchor.1 - scale_pixels(i32::from(hoty), zoom),
    )
}
