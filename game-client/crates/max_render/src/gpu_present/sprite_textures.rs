//! Texture caches of the raw-GPU sprite pass: index maps (body frames and
//! shadow masks) and 256×1 palette LUTs
//! (`docs/graphics/gpu-sprite-pass-design.md` §2.2/§2.3/§2.4).
//!
//! Every map is uploaded **once** per `(sprite, frame, kind)` and reused for
//! every team, brightness and palette-cycle frame; only the 1 KiB LUT is
//! re-uploaded when the recolor state changes. Both caches are bounded FIFOs,
//! mirroring [`super::SdfTextureCache`].

use std::collections::{HashMap, VecDeque};

use super::*;
use crate::gpu_sprites::IndexTextureKey;
use crate::hd_sprites::{HdIndexMap, HdRecolorState, IndexPaletteLut};

/// Bounded cache of uploaded RGBA8 index maps (`R = payload, A = coverage`),
/// one per `(sprite, frame, kind)` of the body map or the shadow mask.
pub struct SpriteIndexCache {
    entries: HashMap<IndexTextureKey, FrameTexture>,
    order: VecDeque<IndexTextureKey>,
    limit: usize,
}

impl SpriteIndexCache {
    /// 256 maps covers a whole sprite working set; each map is `W*H*4` bytes.
    pub const DEFAULT_LIMIT: usize = 256;

    /// Empty cache with the default bound.
    pub fn new() -> Self {
        Self::with_limit(Self::DEFAULT_LIMIT)
    }

    /// Empty cache with an explicit entry limit (at least 1).
    pub fn with_limit(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            limit: limit.max(1),
        }
    }

    /// Entry bound of the cache.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Number of resident maps.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No map is resident.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `key` is resident.
    pub fn contains(&self, key: &IndexTextureKey) -> bool {
        self.entries.contains_key(key)
    }

    /// The resident texture of `key`, if any (render-pass binding).
    pub fn get(&self, key: &IndexTextureKey) -> Option<&Texture<'static>> {
        self.entries.get(key).map(|entry| &entry.texture)
    }

    /// `(width, height)` of the resident map of `key`.
    pub fn size(&self, key: &IndexTextureKey) -> Option<(u32, u32)> {
        self.entries
            .get(key)
            .map(|entry| (entry.width, entry.height))
    }

    /// Uploads `map` once and returns the cached RGBA8 texture. An existing key
    /// is returned without a new upload; evicts the oldest entry past `limit`.
    pub fn ensure<'a>(
        &'a mut self,
        device: &Device,
        key: IndexTextureKey,
        map: &HdIndexMap,
    ) -> Result<&'a Texture<'static>, GpuPresentError> {
        if self.entries.contains_key(&key) {
            return Ok(&self.entries.get(&key).expect("checked above").texture);
        }

        let texture = FrameTexture::new(
            TextureUsage::SAMPLER,
            FRAME_FORMAT,
            map.width(),
            map.height(),
            device,
        )?;
        upload_texture_bytes(device, &texture, &map.to_rgba(), "sprite_index_upload")?;

        while self.entries.len() >= self.limit {
            match self.order.pop_front() {
                Some(oldest) => {
                    self.entries.remove(&oldest);
                }
                None => break,
            }
        }
        self.order.push_back(key);
        let entry = self.entries.entry(key).or_insert(texture);

        Ok(&entry.texture)
    }

    /// Resident bytes of the maps (RGBA8: `W * H * 4`).
    pub fn resident_bytes(&self) -> usize {
        self.entries
            .values()
            .map(|entry| entry.width as usize * entry.height as usize * 4)
            .sum()
    }
}

impl Default for SpriteIndexCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Bounded cache of uploaded 256×1 RGBA8 palette LUTs, one per distinct recolor
/// state (team, brightness, palette-cycle frame).
pub struct PaletteLutCache {
    textures: HashMap<HdRecolorState, FrameTexture>,
    order: VecDeque<HdRecolorState>,
    limit: usize,
}

impl PaletteLutCache {
    /// 64 distinct states is far above the on-screen maximum (a few dozen).
    pub const DEFAULT_LIMIT: usize = 64;
    /// One LUT is 256 RGBA8 entries, 1 KiB.
    pub const LUT_BYTES: usize = 256 * 4;

    /// Empty cache with the default bound.
    pub fn new() -> Self {
        Self::with_limit(Self::DEFAULT_LIMIT)
    }

    /// Empty cache with an explicit entry limit (at least 1).
    pub fn with_limit(limit: usize) -> Self {
        Self {
            textures: HashMap::new(),
            order: VecDeque::new(),
            limit: limit.max(1),
        }
    }

    /// Entry bound of the cache.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Number of resident LUTs.
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// No LUT is resident.
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// `state` is resident.
    pub fn contains(&self, state: &HdRecolorState) -> bool {
        self.textures.contains_key(state)
    }

    /// The resident LUT texture of `state`, if any (render-pass binding).
    pub fn get(&self, state: &HdRecolorState) -> Option<&Texture<'static>> {
        self.textures.get(state).map(|entry| &entry.texture)
    }

    /// Uploads the 1 KiB LUT of `state` once and returns the cached texture.
    /// A changed cycle frame is a new key: only its 1 KiB is rewritten.
    pub fn ensure<'a>(
        &'a mut self,
        device: &Device,
        state: HdRecolorState,
        lut: &IndexPaletteLut,
    ) -> Result<&'a Texture<'static>, GpuPresentError> {
        if self.textures.contains_key(&state) {
            return Ok(&self.textures.get(&state).expect("checked above").texture);
        }

        let texture = FrameTexture::new(TextureUsage::SAMPLER, FRAME_FORMAT, 256, 1, device)?;
        let mut bytes = Vec::with_capacity(Self::LUT_BYTES);

        for color in lut.colors() {
            bytes.extend_from_slice(&color.to_rgba());
        }

        upload_texture_bytes(device, &texture, &bytes, "palette_lut_upload")?;

        while self.textures.len() >= self.limit {
            match self.order.pop_front() {
                Some(oldest) => {
                    self.textures.remove(&oldest);
                }
                None => break,
            }
        }
        self.order.push_back(state);
        let entry = self.textures.entry(state).or_insert(texture);

        Ok(&entry.texture)
    }

    /// Resident bytes of the LUTs (`1 KiB` each).
    pub fn resident_bytes(&self) -> usize {
        self.textures.len() * Self::LUT_BYTES
    }
}

impl Default for PaletteLutCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Uploads raw RGBA8 bytes into a `SAMPLER` texture in one own command buffer.
fn upload_texture_bytes(
    device: &Device,
    texture: &FrameTexture,
    bytes: &[u8],
    stage: &'static str,
) -> Result<(), GpuPresentError> {
    let expected = texture.width as usize * texture.height as usize * 4;

    if bytes.len() != expected {
        return Err(GpuPresentError::new(
            stage,
            "the RGBA8 payload does not match its texture size",
        ));
    }

    let transfer = device
        .create_transfer_buffer()
        .with_size(bytes.len() as u32)
        .with_usage(TransferBufferUsage::UPLOAD)
        .build()
        .map_err(|error| GpuPresentError::new("transfer_buffer", error))?;

    {
        let mut mapped = transfer.map::<u8>(device, false);
        mapped.mem_mut().copy_from_slice(bytes);
        mapped.unmap();
    }

    let command_buffer = device
        .acquire_command_buffer()
        .map_err(|error| GpuPresentError::new("command_buffer", error))?;
    let copy_pass = device
        .begin_copy_pass(&command_buffer)
        .map_err(|error| GpuPresentError::new("copy_pass", error))?;

    copy_pass.upload_to_gpu_texture(
        TextureTransferInfo::new()
            .with_transfer_buffer(&transfer)
            .with_offset(0),
        TextureRegion::new()
            .with_texture(&texture.texture)
            .with_layer(0)
            .with_width(texture.width)
            .with_height(texture.height)
            .with_depth(1),
        // Each map is uploaded once; no rename is needed.
        false,
    );
    device.end_copy_pass(copy_pass);
    command_buffer
        .submit()
        .map_err(|error| GpuPresentError::new("submit", error))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_cache_accounts_no_bytes_and_clamps_the_limit() {
        let index = SpriteIndexCache::new();
        let luts = PaletteLutCache::new();

        assert_eq!(index.len(), 0);
        assert!(index.is_empty());
        assert_eq!(index.resident_bytes(), 0);
        assert_eq!(index.limit(), SpriteIndexCache::DEFAULT_LIMIT);
        assert_eq!(SpriteIndexCache::with_limit(0).limit(), 1);

        assert_eq!(luts.len(), 0);
        assert!(luts.is_empty());
        assert_eq!(luts.resident_bytes(), 0);
        assert_eq!(luts.limit(), PaletteLutCache::DEFAULT_LIMIT);
        assert_eq!(PaletteLutCache::with_limit(0).limit(), 1);
        assert_eq!(PaletteLutCache::LUT_BYTES, 1024);
    }
}
