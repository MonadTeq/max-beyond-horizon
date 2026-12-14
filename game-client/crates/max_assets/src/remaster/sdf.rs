//! SDF field bank: tag grammar, R8 UNORM KTX2 decode and resolution
//! (`docs/graphics/sdf-pipeline-design.md` §3.1).
//!
//! A signed-distance field is an **additive presentation asset**: one channel
//! of distance to the sprite silhouette, no color. It is authored at 1:1
//! source resolution with a spread of 8 px (`inside > 0`, `0.5` = contour) and
//! transported losslessly as an R8 UNORM KTX2 with a Zstandard-supercompressed
//! level — the same container family as the RGBA8 index maps, one channel wide.
//!
//! The field never replaces the original/HD sprite by itself: a missing tag, a
//! missing file, a foreign container or an undecodable payload resolves to
//! `None`, so every consumer falls back per asset to the existing draw path.

use super::{
    RemasterCache, RemasterEntry, RemasterError, KTX2_HEADER_BYTES, KTX2_IDENTIFIER, KTX_SS_NONE,
    KTX_SS_ZSTD,
};

/// `VK_FORMAT_R8_UNORM`: the format of the SDF field container.
const VK_FORMAT_R8_UNORM: u32 = 9;

/// Bytes per texel of the one-channel field.
const R8_BYTES_PER_TEXEL: usize = 1;

/// Manifest tag of a class-A SDF field: `sdf_sprite_<RES>_<FRAME:03>_x1`.
///
/// The field is authored at 1:1 source resolution (decision D5), so the scale
/// suffix is fixed to `x1`; the `<S>` slot of the grammar stays reserved for a
/// future per-scale field. The tag is a plain manifest key and part of the
/// `.ktx2` file name, so it contains only ASCII letters, digits and underscores.
pub fn sdf_sprite_tag(resource: &str, frame: u16) -> String {
    format!("sdf_sprite_{resource}_{frame:03}_x1")
}

/// A decoded single-channel signed-distance field: R8 UNORM, `0.5` = contour,
/// `inside > 0.5`, `outside < 0.5`, row-major, one byte per texel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdfField {
    width: u32,
    height: u32,
    distance: Vec<u8>,
}

impl SdfField {
    /// Builds a field from its dimensions and raw R8 texels; `None` for an
    /// empty or malformed field (`distance.len() != width * height`).
    pub fn from_distance(width: u32, height: u32, distance: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }

        let texels = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?;

        if distance.len() != texels {
            return None;
        }

        Some(Self {
            width,
            height,
            distance,
        })
    }

    /// Width in texels (the 1:1 source frame width).
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels (the 1:1 source frame height).
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Row-major R8 distances: exactly `width * height` bytes.
    pub fn distance(&self) -> &[u8] {
        &self.distance
    }

    /// Distance byte of a texel; `None` outside the field.
    pub fn sample(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }

        Some(self.distance[y as usize * self.width as usize + x as usize])
    }
}

/// Decodes an R8 UNORM + Zstandard KTX2 level directly (no Basis transcoder).
///
/// `Ok(None)` for a container that is not R8 UNORM (for example the RGBA8
/// index-map transport, `vkFormat 37`, or a Basis Universal payload with
/// `vkFormat 0`), so the function composes with the existing [`decode_ktx2`]
/// dispatch. A malformed R8 container is a [`RemasterError::Transcode`]; the
/// caller of [`RemasterCache::resolve_field`] turns it into a per-asset
/// fallback.
fn decode_r8_ktx2(bytes: &[u8], _entry: &RemasterEntry) -> Result<Option<SdfField>, RemasterError> {
    if !bytes.starts_with(&KTX2_IDENTIFIER) {
        return Ok(None);
    }

    if bytes.len() < KTX2_HEADER_BYTES {
        return Err(RemasterError::Transcode(
            "truncated KTX2 header".to_string(),
        ));
    }

    let read_u32 = |offset: usize| {
        u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    };
    let read_u64 = |offset: usize| {
        u64::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ])
    };

    let vk_format = read_u32(12);

    if vk_format != VK_FORMAT_R8_UNORM {
        // An RGBA8 index map or a Basis Universal payload: not an SDF field.
        return Ok(None);
    }

    let width = read_u32(20);
    let height = read_u32(24);
    let level_count = read_u32(40);
    let supercompression = read_u32(44);

    if width == 0 || height == 0 {
        return Err(RemasterError::Transcode(
            "R8 KTX2 has no texels".to_string(),
        ));
    }

    if level_count == 0 {
        return Err(RemasterError::Transcode(
            "R8 KTX2 has no levels".to_string(),
        ));
    }

    let texels = usize::try_from(width)
        .ok()
        .and_then(|width| {
            usize::try_from(height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .and_then(|texels| texels.checked_mul(R8_BYTES_PER_TEXEL))
        .ok_or_else(|| RemasterError::Transcode("R8 KTX2 size overflows".to_string()))?;

    let level = KTX2_HEADER_BYTES;
    let index_end = level
        .checked_add(
            usize::try_from(level_count)
                .unwrap_or(usize::MAX)
                .saturating_mul(24),
        )
        .ok_or_else(|| RemasterError::Transcode("R8 KTX2 level index overflows".to_string()))?;

    if index_end > bytes.len() {
        return Err(RemasterError::Transcode(
            "truncated KTX2 level index".to_string(),
        ));
    }

    let offset = usize::try_from(read_u64(level))
        .map_err(|_| RemasterError::Transcode("level offset overflows".to_string()))?;
    let byte_length = usize::try_from(read_u64(level + 8))
        .map_err(|_| RemasterError::Transcode("level length overflows".to_string()))?;
    let uncompressed = usize::try_from(read_u64(level + 16))
        .map_err(|_| RemasterError::Transcode("level size overflows".to_string()))?;

    let end = offset
        .checked_add(byte_length)
        .ok_or_else(|| RemasterError::Transcode("level range overflows".to_string()))?;

    if offset < index_end || end > bytes.len() {
        return Err(RemasterError::Transcode(
            "KTX2 level data is outside the file".to_string(),
        ));
    }

    let distance = match supercompression {
        KTX_SS_NONE => {
            if byte_length != texels {
                return Err(RemasterError::Transcode(format!(
                    "raw R8 level is {byte_length} bytes, expected {texels}"
                )));
            }

            bytes[offset..end].to_vec()
        }
        KTX_SS_ZSTD => {
            if uncompressed != texels {
                return Err(RemasterError::Transcode(format!(
                    "zstd R8 level inflates to {uncompressed} bytes, expected {texels}"
                )));
            }

            let mut distance = vec![0_u8; texels];
            let mut decoder = ruzstd::FrameDecoder::new();
            let written = decoder
                .decode_all(&bytes[offset..end], &mut distance)
                .map_err(|error| RemasterError::Transcode(format!("{error:?}")))?;

            if written != texels {
                return Err(RemasterError::Transcode(format!(
                    "zstd R8 level inflated to {written} bytes, expected {texels}"
                )));
            }

            distance
        }
        other => {
            return Err(RemasterError::Transcode(format!(
                "R8 KTX2 uses unsupported supercompression scheme {other}"
            )));
        }
    };

    SdfField::from_distance(width, height, distance)
        .map(Some)
        .ok_or_else(|| RemasterError::Transcode("R8 KTX2 has an invalid size".to_string()))
}

impl RemasterCache {
    /// Resolves `tag` to a decoded R8 field, or `None` when the remaster has
    /// no such asset — the caller then falls back to the original/HD index
    /// path. Never panics on a missing manifest/entry/file, a foreign
    /// container or an undecodable payload.
    pub fn resolve_field(&self, tag: &str) -> Option<SdfField> {
        let entry = self.manifest.get(tag)?;
        let bytes = std::fs::read(self.root.join(&entry.path)).ok()?;

        decode_r8_ktx2(&bytes, entry).ok().flatten()
    }
}

#[cfg(test)]
#[path = "sdf_tests.rs"]
mod tests;
