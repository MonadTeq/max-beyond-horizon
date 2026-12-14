//! PNG and R8 UNORM + Zstandard KTX2 transport (G1.3 of
//! `docs/graphics/sdf-pipeline-design.md`).
//!
//! The field bank uses the same lossless transport as the RGBA8 index maps:
//! a KTX2 whose level is a Zstandard frame over the raw texels. The encoder is
//! the pinned `ktx-rs` (thread count 1, Zstandard level 19); the reader below
//! inflates the level directly, without the Basis transcoder — the mirror of
//! `max_assets::remaster::decode_rgba8_ktx2` for one channel.

use std::path::Path;

use anyhow::{bail, Context, Result};
use ktx::texture2::Texture2;
use ktx::{TextureCreateInfo, TextureCreateStorage, VkFormat};
use sha2::{Digest, Sha256};

/// `ktx-rs` version this tool encodes with (must match `Cargo.toml`).
pub const KTX_RS_VERSION: &str = "4.4.4";
/// Zstandard level of the lossless field transport (same constant as
/// `remaster-encode`).
pub const ZSTD_LEVEL: u32 = 19;
/// Job-pool threads: one, so the encoder cannot depend on scheduling.
pub const THREAD_COUNT: u32 = 1;
/// `VK_FORMAT_R8_UNORM`, the format of the SDF field container.
pub const VK_FORMAT_R8_UNORM: u32 = 9;
/// KTX2 file identifier (`«KTX 20»\r\n\x1A\n`), 12 bytes.
const KTX2_IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];
/// Fixed KTX2 header size up to the level index.
const KTX2_HEADER_BYTES: usize = 80;
/// KTX2 header offset of `vkFormat`.
const KTX2_VK_FORMAT_OFFSET: usize = 12;
/// KTX2 header offset of `pixelWidth`.
const KTX2_WIDTH_OFFSET: usize = 20;
/// KTX2 header offset of `pixelHeight`.
const KTX2_HEIGHT_OFFSET: usize = 24;
/// KTX2 header offset of `levelCount`.
const KTX2_LEVEL_COUNT_OFFSET: usize = 40;
/// KTX2 header offset of `supercompressionScheme`.
const KTX2_SUPERCOMPRESSION_OFFSET: usize = 44;
/// KTX2 supercompression scheme `KTX_SS_NONE`.
const KTX_SS_NONE: u32 = 0;
/// KTX2 supercompression scheme `KTX_SS_ZSTD`.
const KTX_SS_ZSTD: u32 = 2;

/// SHA-256 of `bytes` as lowercase hex (the manifest/freeze-list convention).
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Writes a binary coverage mask as an 8-bit grayscale PNG: `255` = covered,
/// `0` = transparent. Deterministic: the `image` PNG encoder writes no
/// timestamps or ancillary chunks.
pub fn write_coverage_png(path: &Path, coverage: &[bool], width: u32, height: u32) -> Result<()> {
    let expected = width as usize * height as usize;
    anyhow::ensure!(
        coverage.len() == expected,
        "coverage mask has {} pixels, expected {expected} for {width}x{height}",
        coverage.len()
    );
    anyhow::ensure!(width > 0 && height > 0, "cannot write an empty PNG");

    let pixels: Vec<u8> = coverage
        .iter()
        .map(|&covered| if covered { 255 } else { 0 })
        .collect();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    image::save_buffer_with_format(
        path,
        &pixels,
        width,
        height,
        image::ExtendedColorType::L8,
        image::ImageFormat::Png,
    )
    .with_context(|| format!("cannot write {}", path.display()))
}

/// Reads an 8-bit grayscale coverage PNG back into a binary mask.
///
/// The generated sources are exactly `0`/`255`; a hand edit is thresholded at
/// `128`, the same boundary as the shader's hard threshold `step(0.5, ·)`.
pub fn read_coverage_png(path: &Path) -> Result<(Vec<bool>, u32, u32)> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    read_coverage_png_bytes(&bytes).with_context(|| format!("cannot decode {}", path.display()))
}

/// Decodes coverage PNG bytes (`255`/`0`, threshold `128`) into a binary mask.
pub fn read_coverage_png_bytes(bytes: &[u8]) -> Result<(Vec<bool>, u32, u32)> {
    let image = image::load_from_memory(bytes).context("cannot decode the PNG")?;
    let luma = image.to_luma8();
    let (width, height) = luma.dimensions();
    anyhow::ensure!(width > 0 && height > 0, "the PNG is empty");

    let coverage = luma
        .as_raw()
        .iter()
        .map(|&value| value >= 128)
        .collect::<Vec<bool>>();

    Ok((coverage, width, height))
}

/// Encodes one R8 field as a lossless KTX2: `VK_FORMAT_R8_UNORM`, level data =
/// Zstandard frame over the `W·H` texels.
///
/// A fixed level, one thread and the pinned `ktx-rs` make two calls on the
/// same field byte-identical.
pub fn encode_r8(field: &[u8], width: u32, height: u32, compression_level: u32) -> Result<Vec<u8>> {
    anyhow::ensure!(width > 0 && height > 0, "cannot encode an empty image");
    let expected = width as usize * height as usize;
    anyhow::ensure!(
        field.len() == expected,
        "R8 buffer is {} bytes, expected {expected} for {width}x{height}",
        field.len()
    );
    anyhow::ensure!(
        (1..=22).contains(&compression_level),
        "zstd level {compression_level} is outside 1..=22"
    );

    let info = TextureCreateInfo {
        gl_internalformat: 0,
        vk_format: VkFormat::R8_UNORM,
        dfd: None,
        base_width: width,
        base_height: height,
        base_depth: 1,
        num_dimensions: 2,
        num_levels: 1,
        num_layers: 1,
        num_faces: 1,
        is_array: false,
        generate_mipmaps: false,
    };

    let mut texture = Texture2::create(&info, TextureCreateStorage::AllocStorage)
        .with_context(|| format!("Texture2::create failed for R8 {width}x{height}"))?;
    let data = texture
        .get_data_mut()
        .context("created texture has no storage")?;
    anyhow::ensure!(
        data.len() == field.len(),
        "texture storage {} != R8 {}",
        data.len(),
        field.len()
    );
    data.copy_from_slice(field);

    texture
        .deflate_zstd(compression_level)
        .with_context(|| format!("zstd deflation failed for R8 {width}x{height}"))?;
    texture
        .write_to_memory()
        .with_context(|| format!("write_to_memory failed for R8 {width}x{height}"))
}

/// A decoded R8 field: `width`, `height` and the raw row-major texels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedField {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw R8 texels, `width * height` bytes.
    pub data: Vec<u8>,
}

/// Decodes an R8 UNORM + Zstandard KTX2 level directly.
///
/// This is the check gate's independent read of the committed bank: it mirrors
/// `max_assets::remaster`'s direct-inflate path (no Basis transcoder) and
/// ignores the DFD exactly like the runtime reader does.
pub fn decode_r8(bytes: &[u8]) -> Result<DecodedField> {
    if !bytes.starts_with(&KTX2_IDENTIFIER) {
        bail!("not a KTX2 file");
    }
    if bytes.len() < KTX2_HEADER_BYTES {
        bail!("truncated KTX2 header");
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

    let vk_format = read_u32(KTX2_VK_FORMAT_OFFSET);
    if vk_format != VK_FORMAT_R8_UNORM {
        bail!("KTX2 vkFormat {vk_format} is not R8_UNORM ({VK_FORMAT_R8_UNORM})");
    }
    let width = read_u32(KTX2_WIDTH_OFFSET);
    let height = read_u32(KTX2_HEIGHT_OFFSET);
    if width == 0 || height == 0 {
        bail!("KTX2 has empty dimensions {width}x{height}");
    }
    let level_count = read_u32(KTX2_LEVEL_COUNT_OFFSET);
    if level_count != 1 {
        bail!("KTX2 has {level_count} levels, expected 1");
    }
    let supercompression = read_u32(KTX2_SUPERCOMPRESSION_OFFSET);

    let texels = usize::try_from(width)
        .ok()
        .and_then(|width| {
            usize::try_from(height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .context("R8 KTX2 size overflows")?;

    // Header (80) + one 24-byte level index entry.
    let level_index = KTX2_HEADER_BYTES;
    let index_end = level_index + 24 * level_count as usize;
    if index_end > bytes.len() {
        bail!("truncated KTX2 level index");
    }
    let offset =
        usize::try_from(read_u64(level_index)).context("R8 KTX2 level offset overflows")?;
    let byte_length =
        usize::try_from(read_u64(level_index + 8)).context("R8 KTX2 level length overflows")?;
    let uncompressed =
        usize::try_from(read_u64(level_index + 16)).context("R8 KTX2 level size overflows")?;
    let end = offset
        .checked_add(byte_length)
        .context("R8 KTX2 level range overflows")?;
    if offset < index_end || end > bytes.len() {
        bail!("R8 KTX2 level data is outside the file");
    }

    let data = match supercompression {
        KTX_SS_NONE => {
            if byte_length != texels {
                bail!("raw R8 level is {byte_length} bytes, expected {texels}");
            }
            bytes[offset..end].to_vec()
        }
        KTX_SS_ZSTD => {
            if uncompressed != texels {
                bail!("zstd R8 level inflates to {uncompressed} bytes, expected {texels}");
            }
            let mut data = vec![0_u8; texels];
            let mut decoder = ruzstd::FrameDecoder::new();
            let written = decoder
                .decode_all(&bytes[offset..end], &mut data)
                .map_err(|error| anyhow::anyhow!("{error:?}"))
                .context("cannot inflate the zstd R8 level")?;
            if written != texels {
                bail!("zstd R8 level inflates to {written} bytes, expected {texels}");
            }
            data
        }
        other => bail!("R8 KTX2 uses unsupported supercompression scheme {other}"),
    };

    Ok(DecodedField {
        width,
        height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_field() -> Vec<u8> {
        (-4_i32..60)
            .map(|value| value.clamp(0, 255) as u8)
            .collect()
    }

    #[test]
    fn encoding_is_deterministic() {
        let field = sample_field();

        let first = encode_r8(&field, 8, 8, ZSTD_LEVEL).unwrap();
        let second = encode_r8(&field, 8, 8, ZSTD_LEVEL).unwrap();

        assert_eq!(first, second);
    }

    #[test]
    fn the_container_is_r8_unorm_with_zstd_supercompression() {
        let field = sample_field();
        let bytes = encode_r8(&field, 8, 8, ZSTD_LEVEL).unwrap();
        let read_u32 = |offset: usize| {
            u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };

        assert!(bytes.starts_with(&KTX2_IDENTIFIER));
        assert_eq!(read_u32(KTX2_VK_FORMAT_OFFSET), VK_FORMAT_R8_UNORM);
        assert_eq!(read_u32(KTX2_WIDTH_OFFSET), 8);
        assert_eq!(read_u32(KTX2_HEIGHT_OFFSET), 8);
        assert_eq!(read_u32(KTX2_LEVEL_COUNT_OFFSET), 1);
        assert_eq!(read_u32(KTX2_SUPERCOMPRESSION_OFFSET), KTX_SS_ZSTD);
    }

    #[test]
    fn decode_round_trips_the_field() {
        let field = sample_field();
        let bytes = encode_r8(&field, 8, 8, ZSTD_LEVEL).unwrap();

        let decoded = decode_r8(&bytes).unwrap();

        assert_eq!(decoded.width, 8);
        assert_eq!(decoded.height, 8);
        assert_eq!(decoded.data, field);
    }

    #[test]
    fn decode_rejects_a_foreign_container() {
        assert!(decode_r8(b"not a ktx2 file").is_err());
    }
}
