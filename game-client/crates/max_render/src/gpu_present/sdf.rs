//! The SDF texture cache of the GPU presentation: one R8 UNORM upload per
//! `(sprite, frame)`, bounded and reused across every draw of that frame
//! (`docs/graphics/sdf-pipeline-design.md` §3.3).
//!
//! The field is authored at 1:1 source resolution and never carries color, so
//! all teams, brightness levels and palette-cycle frames share one texture.
//! The shader samples it with the linear `ClampToEdge` sampler
//! ([`super::GpuPresenter::linear_sampler`]); the hard threshold at integer
//! zoom relies on linear sampling at a texel centre returning the texel
//! verbatim.
//!
//! The cache is a **seam** for the future raw-GPU sprite pass: the shipped
//! pixel-perfect and integer `×S` paths never call it. It is compiled only
//! with the `sdl` feature, like the rest of `gpu_present`; a build without the
//! GPU backend does not carry it and the pure SDF loader/bank stay buildable.

use std::collections::{HashMap, VecDeque};

use super::*;
use max_assets::remaster::SdfField;

// The key itself is part of the pure sprite-pass contract; re-exported here so
// the existing `gpu_present::SdfTextureKey` path keeps working.
pub use crate::gpu_sprites::SdfTextureKey;

/// Bounded cache of uploaded R8 field textures (load-once in VRAM).
pub struct SdfTextureCache {
    entries: HashMap<SdfTextureKey, FrameTexture>,
    order: VecDeque<SdfTextureKey>,
    limit: usize,
}

impl SdfTextureCache {
    /// Fields are 1 byte per texel; 256 frames is a few hundred KiB.
    pub const DEFAULT_LIMIT: usize = 256;

    /// Empty cache with the default bound.
    pub fn new() -> Self {
        Self::with_limit(Self::DEFAULT_LIMIT)
    }

    /// Empty cache with an explicit entry limit (must be at least 1).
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

    /// Number of resident field textures.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No field texture is resident.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `key` is resident.
    pub fn contains(&self, key: &SdfTextureKey) -> bool {
        self.entries.contains_key(key)
    }

    /// The resident texture of `key`, if any (render-pass binding).
    pub fn get(&self, key: &SdfTextureKey) -> Option<&Texture<'static>> {
        self.entries.get(key).map(|entry| &entry.texture)
    }

    /// Uploads `field` once and returns the cached `Texture` (R8_UNORM,
    /// `ClampToEdge` sampled with the linear sampler of the shader contract).
    /// Evicts the oldest entry past `limit`. An existing key is returned
    /// without a new upload.
    pub fn ensure<'a>(
        &'a mut self,
        device: &Device,
        key: SdfTextureKey,
        field: &SdfField,
    ) -> Result<&'a Texture<'static>, GpuPresentError> {
        if self.entries.contains_key(&key) {
            return Ok(&self.entries.get(&key).expect("checked above").texture);
        }

        let texture = FrameTexture::new(
            TextureUsage::SAMPLER,
            TextureFormat::R8Unorm,
            field.width(),
            field.height(),
            device,
        )?;
        upload_field(device, &texture, field.distance())?;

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

    /// Bytes of the resident fields (`width * height`, one channel).
    pub fn resident_bytes(&self) -> usize {
        self.entries
            .values()
            .map(|entry| entry.width as usize * entry.height as usize)
            .sum()
    }
}

impl Default for SdfTextureCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Copies the raw R8 texels into a `SAMPLER` texture in one own command buffer.
fn upload_field(
    device: &Device,
    texture: &FrameTexture,
    bytes: &[u8],
) -> Result<(), GpuPresentError> {
    if bytes.len() != texture.width as usize * texture.height as usize {
        return Err(GpuPresentError::new(
            "sdf_upload",
            "the R8 field does not match its texture size",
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
        // Each field is uploaded once; no rename is needed.
        false,
    );
    device.end_copy_pass(copy_pass);
    command_buffer
        .submit()
        .map_err(|error| GpuPresentError::new("submit", error))?;

    Ok(())
}

impl GpuPresenter {
    /// The SDF field texture cache (diagnostics and the future raw-GPU pass).
    pub fn sdf_cache(&self) -> &SdfTextureCache {
        &self.sdf
    }

    /// Resident bytes of the uploaded SDF fields.
    pub fn sdf_bytes(&self) -> usize {
        self.sdf.resident_bytes()
    }

    /// Uploads `field` once for `(sprite, frame)` and returns the cached
    /// R8 UNORM texture. Reuses the device and the linear sampler of the
    /// presenter; the caller binds it to the `sdf_sprite.frag` pipeline.
    pub fn ensure_sdf_texture(
        &mut self,
        key: SdfTextureKey,
        field: &SdfField,
    ) -> Result<&Texture<'static>, GpuPresentError> {
        self.sdf.ensure(&self.device, key, field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_field() -> SdfField {
        SdfField::from_distance(2, 2, vec![105, 112, 112, 143]).expect("valid 2x2 field")
    }

    #[test]
    fn an_empty_cache_accounts_no_bytes() {
        let cache = SdfTextureCache::new();

        assert_eq!(cache.len(), 0);
        assert!(cache.is_empty());
        assert_eq!(cache.resident_bytes(), 0);
        assert_eq!(cache.limit(), SdfTextureCache::DEFAULT_LIMIT);
        assert!(!cache.contains(&SdfTextureKey {
            sprite: 0,
            frame: 0
        }));
        assert_eq!(
            SdfTextureCache::with_limit(0).limit(),
            1,
            "a zero limit is clamped to one entry"
        );
    }

    #[test]
    fn a_field_uploads_once_and_the_oldest_entry_is_evicted() {
        // The GPU test needs a Vulkan device; a headless CI without one skips
        // the upload check and keeps the pure cache invariants above covered.
        let Ok(device) = create_device(GpuAdapterClass::HighPerformance) else {
            return;
        };
        let field = sample_field();
        let first = SdfTextureKey {
            sprite: 1,
            frame: 0,
        };
        let second = SdfTextureKey {
            sprite: 1,
            frame: 1,
        };
        let mut cache = SdfTextureCache::with_limit(1);

        {
            let texture = cache
                .ensure(&device, first, &field)
                .expect("R8 field upload");
            assert_eq!((texture.width(), texture.height()), (2, 2));
        }
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.resident_bytes(), 4);

        // The same key is returned from VRAM: the cache still holds one entry.
        assert!(cache.ensure(&device, first, &field).is_ok());
        assert_eq!(cache.len(), 1);

        // A second key evicts the oldest (first) entry.
        assert!(cache.ensure(&device, second, &field).is_ok());
        assert_eq!(cache.len(), 1);
        assert!(!cache.contains(&first));
        assert!(cache.contains(&second));
    }
}
