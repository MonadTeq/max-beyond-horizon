//! The application side of the GPU sprite-pass source seam
//! (`docs/graphics/gpu-sprite-pass-design.md` §2 and §6).
//!
//! [`HdSpriteSource`] resolves a [`SpriteSource`] request against the HD sprite
//! banks and the original source sheets: the HD index map / shadow mask when the
//! asset has one, the 1:1 source frame otherwise; the decoded SDF field of the
//! bank; and the palette LUT of a recolor state. The GPU presenter uploads each
//! returned value once and keeps the texture.

use max_render::gpu_sprites::{IndexTextureKey, IndexTextureKind, SdfTextureKey, SpriteSource};
use max_render::hd_sprites::{HdIndexMap, HdRecolorState, IndexPaletteLut};

use super::*;

/// Resolves sprite-pass textures from the HD presenter and the loaded assets.
pub struct HdSpriteSource<'a> {
    hd: &'a HdPresenter,
    assets: &'a Assets,
}

impl<'a> HdSpriteSource<'a> {
    /// Source over the current HD presenter and assets.
    pub fn new(hd: &'a HdPresenter, assets: &'a Assets) -> Self {
        Self { hd, assets }
    }
}

impl SpriteSource for HdSpriteSource<'_> {
    fn sdf_field(&self, key: SdfTextureKey) -> Option<max_assets::remaster::SdfField> {
        let bank = self.hd.bank_by_id(key.sprite)?;

        bank.sdf_frame(usize::from(key.frame))
            .map(|frame| frame.field().clone())
    }

    fn index_map(&self, key: IndexTextureKey) -> Option<HdIndexMap> {
        let bank = self.hd.bank_by_id(key.sprite);
        let frame = usize::from(key.frame);

        match key.kind {
            IndexTextureKind::Frame => {
                if let Some(map) = bank.and_then(|bank| bank.hd_frame(frame)) {
                    return Some(map.map().clone());
                }

                let unit_type = self.hd.sprite_type_by_id(key.sprite)?;
                let sprite = self.assets.sprite(unit_type)?;
                let source = sprite.sheet.frame(frame)?;
                let mut payload = Vec::with_capacity(source.pixels.len());
                let mut coverage = Vec::with_capacity(source.pixels.len());

                for pixel in &source.pixels {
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
                    u32::from(source.width),
                    u32::from(source.height),
                    payload,
                    coverage,
                )
            }
            IndexTextureKind::Shadow => {
                if let Some(mask) = bank.and_then(|bank| bank.hd_shadow(frame)) {
                    return Some(mask.mask().clone());
                }

                let unit_type = self.hd.sprite_type_by_id(key.sprite)?;
                let sprite = self.assets.sprite(unit_type)?;
                let shadow = sprite.shadow.as_ref()?.frame(frame)?;
                let payload: Vec<u8> = shadow
                    .mask
                    .iter()
                    .map(|&darkened| if darkened { u8::MAX } else { 0 })
                    .collect();
                let coverage = vec![u8::MAX; payload.len()];

                HdIndexMap::from_indices(
                    u32::from(shadow.width),
                    u32::from(shadow.height),
                    payload,
                    coverage,
                )
            }
        }
    }

    fn palette_lut(&self, state: HdRecolorState) -> Option<IndexPaletteLut> {
        Some(IndexPaletteLut::with_cycles(
            &self.assets.system_palette,
            &state.clock(),
            &self.assets.brightness,
            state.team.lut(),
            state.level(),
        ))
    }
}
