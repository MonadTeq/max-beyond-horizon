//! Encoding RGBA8 pixels to `.ktx2` with the `ktx-rs` encoder (a pure-Rust port of
//! Khronos KTX-Software / libktx), and the directory-level driver that turns a source
//! directory into `.ktx2` files plus [`crate::manifest`].
//!
//! The encoder call mirrors the one measured in R0 (`r0-measure/src/transcode.rs`):
//! `Texture2::create` + `compress_basis_ex` + `write_to_memory`, ETC1S or UASTC LDR 4x4.
//! The one deliberate difference is `thread_count = 1`: the gate requires the output to
//! be byte-identical between runs, and a single job-pool thread removes scheduling from
//! the equation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ktx::texture2::Texture2;
use ktx::{TextureCreateInfo, TextureCreateStorage, VkFormat};

use crate::hash::sha256_hex;
use crate::manifest::{AssetEntry, Encoder, Gap, GapSpec, Manifest, SourceInfo, Variant};
use crate::sources::{self, Source};

/// `ktx-rs` version this tool encodes with (must match `Cargo.toml`).
pub const KTX_RS_VERSION: &str = "4.4.4";

/// ETC1S quality level: the endpoint/selector cluster budget (0 = encoder default).
pub const QUALITY_LEVEL: u32 = 128;

/// UASTC LDR 4x4 pack flags — the default level, favouring UASTC error.
pub const UASTC_FLAGS: u32 = ktx::encode_params::KTX_PACK_UASTC_LEVEL_DEFAULT
    | ktx::encode_params::KTX_PACK_UASTC_FAVOR_UASTC_ERROR;

/// Job-pool threads. One: a deterministic encoder must not depend on scheduling.
pub const THREAD_COUNT: u32 = 1;

/// Zstandard level of the lossless RGBA8 transport ("variant b" of
/// `hd-art-production.md`: an exact index channel without UASTC endpoint drift).
///
/// The level only trades build time for bytes; the payload is lossless at every
/// level, and the constant is recorded in the manifest so two runs can be
/// compared without trusting the tool's bookkeeping.
pub const ZSTD_LEVEL: u32 = 19;

/// Manifest label of a run whose primary codec varies per tag (the art bank:
/// index-domain classes are UASTC, picture classes ETC1S).
pub const MIXED_PRIMARY: &str = "mixed";

/// The source codecs the remaster pipeline produces for every asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// ETC1S + BasisLZ (small; the R0 recommendation and the primary codec).
    Etc1s,
    /// UASTC LDR 4x4 (8 bpp, high quality).
    Uastc,
    /// RGBA8 in a KTX2 container, Zstandard-supercompressed: **lossless**.
    ///
    /// This is not a Basis Universal codec: the R1 loader does not send it
    /// through the Basis transcoder but inflates the level data directly. It is
    /// the transport of the ×2 index sprites, where a 4×4 UASTC block covers
    /// four source texels and the quantized endpoints cannot represent every
    /// palette index (`hd-art-production.md`, owner decision 2026-11-29).
    Rgba,
}

impl Codec {
    /// The two Basis Universal codecs the pipeline compares in R0.
    ///
    /// [`Self::Rgba`] is not part of `ALL`: it is an exact transport for the
    /// index domain, not a quality setting, and producing it for every tag would
    /// multiply the bank for no benefit.
    pub const ALL: [Self; 2] = [Self::Etc1s, Self::Uastc];

    /// The codec is Basis Universal (transcodable to a GPU format).
    pub const fn is_basis(self) -> bool {
        matches!(self, Self::Etc1s | Self::Uastc)
    }

    /// The payload is bit-exact RGBA8 (no quantization).
    pub const fn is_lossless(self) -> bool {
        matches!(self, Self::Rgba)
    }

    /// File-name and manifest key of the codec.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Etc1s => "etc1s",
            Self::Uastc => "uastc",
            Self::Rgba => "rgba",
        }
    }

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Etc1s => "ETC1S",
            Self::Uastc => "UASTC",
            Self::Rgba => "RGBA8+zstd",
        }
    }

    /// Parse the `--primary` argument.
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "etc1s" => Some(Self::Etc1s),
            "uastc" => Some(Self::Uastc),
            "rgba" | "rgba8" | "zstd" => Some(Self::Rgba),
            _ => None,
        }
    }

    /// `ktxBasisCodecE` value passed to the encoder.
    fn basis_codec(self) -> u32 {
        match self {
            Self::Etc1s => ktx::encode_params::KTX_BASIS_CODEC_ETC1S,
            Self::Uastc => ktx::encode_params::KTX_BASIS_CODEC_UASTC_LDR_4X4,
            // Never reached: `encode_rgba` routes `Rgba` to the lossless path.
            Self::Rgba => ktx::encode_params::KTX_BASIS_CODEC_UASTC_LDR_4X4,
        }
    }
}

/// Encodes one RGBA8 image to `.ktx2` bytes.
///
/// Every parameter is a crate constant, so the same `(pixels, codec)` always produces
/// the same bytes on the same machine with the same pinned dependency versions.
///
/// [`Codec::Rgba`] takes the lossless path ([`encode_rgba_zstd`]): the RGBA8 texels
/// are stored as-is inside the KTX2 container and only the container's level data is
/// Zstandard-supercompressed. The two Basis codecs take the `ktx-rs` compressor.
pub fn encode_rgba(rgba: &[u8], width: u32, height: u32, codec: Codec) -> Result<Vec<u8>> {
    anyhow::ensure!(width > 0 && height > 0, "cannot encode an empty image");

    let expected = width as usize * height as usize * 4;
    anyhow::ensure!(
        rgba.len() == expected,
        "RGBA buffer is {} bytes, expected {expected} for {width}x{height}",
        rgba.len()
    );

    if codec == Codec::Rgba {
        return encode_rgba_zstd(rgba, width, height, ZSTD_LEVEL);
    }

    let mut texture = create_rgba8_texture(rgba, width, height)?;

    let params = ktx::encode_params::BasisParams {
        // The port validates this against `sizeof(ktxBasisParams)`, like the C API.
        struct_size: ktx::encode_params::KTX_BASIS_PARAMS_SIZE,
        codec: codec.basis_codec(),
        thread_count: THREAD_COUNT,
        quality_level: QUALITY_LEVEL,
        uastc_flags: UASTC_FLAGS,
        ..Default::default()
    };

    texture.compress_basis_ex(&params).with_context(|| {
        format!(
            "compress_basis_ex failed for {} {width}x{height}",
            codec.label()
        )
    })?;

    texture
        .write_to_memory()
        .with_context(|| format!("write_to_memory failed for {}", codec.label()))
}

/// Encodes one RGBA8 image as a **lossless** Zstandard-supercompressed KTX2.
///
/// The texture is created with the RGBA8 Vulkan format, so the KTX2 data format
/// descriptor stays `R8G8B8A8_UNORM` and a reader needs no Basis transcoder: it
/// inflates the level data and consumes the texels. `ktx-rs` writes the standard
/// `KTX_SS_ZSTD` scheme; the R1 loader (`max_assets::remaster`) has the matching
/// inflate path.
///
/// Determinism: the zstd frame is produced by the pinned `zstd-pure-rs` port at a
/// fixed level in one thread, and the RGBA input is byte-identical, so two calls
/// return the same bytes.
pub fn encode_rgba_zstd(
    rgba: &[u8],
    width: u32,
    height: u32,
    compression_level: u32,
) -> Result<Vec<u8>> {
    anyhow::ensure!(width > 0 && height > 0, "cannot encode an empty image");
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "RGBA buffer is {} bytes, expected {} for {width}x{height}",
        rgba.len(),
        width as usize * height as usize * 4
    );
    anyhow::ensure!(
        (1..=22).contains(&compression_level),
        "zstd level {compression_level} is outside 1..=22"
    );

    let mut texture = create_rgba8_texture(rgba, width, height)?;

    texture
        .deflate_zstd(compression_level)
        .with_context(|| format!("zstd deflation failed for RGBA8 {width}x{height}"))?;

    texture
        .write_to_memory()
        .with_context(|| format!("write_to_memory failed for RGBA8 {width}x{height}"))
}

/// A KTX2 texture object holding a plain RGBA8 image (no Basis compression yet).
fn create_rgba8_texture(rgba: &[u8], width: u32, height: u32) -> Result<Texture2> {
    let info = TextureCreateInfo {
        gl_internalformat: 0,
        vk_format: VkFormat::R8G8B8A8_UNORM,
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
        .with_context(|| format!("Texture2::create failed for {width}x{height}"))?;

    let data = texture
        .get_data_mut()
        .context("created texture has no storage")?;
    anyhow::ensure!(
        data.len() == rgba.len(),
        "texture storage {} != RGBA {}",
        data.len(),
        rgba.len()
    );
    data.copy_from_slice(rgba);

    Ok(texture)
}

/// The transport planned for one manifest tag.
///
/// The basis plan is the normal R2 contract: both Basis Universal codecs are
/// produced for the tag and `assets[].path` points at `primary`. The RGBA plan is
/// the **lossless** transport of the ×2 index sprites (`hd-art-production.md`,
/// variant b): one KTX2 file with RGBA8 + Zstandard supercompression, no Basis
/// payload at all, because a lossy index channel is exactly what the plan avoids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagPlan {
    /// ETC1S **and** UASTC, `assets[].path` pointing at `primary`.
    Basis {
        /// The variant the loader loads.
        primary: Codec,
    },
    /// One lossless RGBA8 + Zstandard KTX2 file.
    RgbaZstd,
}

impl TagPlan {
    /// Every codec the plan produces, in a fixed order.
    pub const fn variants(self) -> &'static [Codec] {
        match self {
            Self::Basis { .. } => &Codec::ALL,
            Self::RgbaZstd => &RGBA_VARIANTS,
        }
    }

    /// The codec `assets[].path` points at.
    pub const fn primary(self) -> Codec {
        match self {
            Self::Basis { primary } => primary,
            Self::RgbaZstd => Codec::Rgba,
        }
    }
}

/// The single variant of a [`TagPlan::RgbaZstd`] tag.
const RGBA_VARIANTS: [Codec; 1] = [Codec::Rgba];

/// One row of the tool's stdout table.
#[derive(Debug, Clone)]
pub struct EncodedAsset {
    /// Manifest tag.
    pub tag: String,
    /// Source size in pixels.
    pub width: u32,
    /// Source size in pixels.
    pub height: u32,
    /// Presentation scale.
    pub scale: u32,
    /// `etc1s` / `uastc` / `rgba` -> file record.
    pub variants: BTreeMap<String, Variant>,
}

/// What a run produced.
#[derive(Debug, Clone)]
pub struct RunSummary {
    /// Manifest path.
    pub manifest: PathBuf,
    /// SHA-256 of the manifest file bytes (`hex`) — the cheapest determinism check.
    pub manifest_sha256: String,
    /// One row per tag, sorted by tag.
    pub assets: Vec<EncodedAsset>,
    /// Allowlisted gaps of the run: tags the encoder deliberately skipped.
    pub gaps: Vec<Gap>,
    /// Total bytes of all generated `.ktx2` files.
    pub total_bytes: u64,
    /// `.ktx2` files written (one or two per tag, according to the plan).
    pub files: usize,
}

/// Encodes every source in `source_dir` into `output_dir` and writes
/// `remaster-manifest.json` next to the `.ktx2` files.
///
/// With `verify`, every file is encoded twice and the two byte strings are compared —
/// an in-process determinism self-check. The gate itself still compares two full CLI
/// runs on disk.
///
/// Stale `.ktx2` files in `output_dir` are removed first, so the directory always
/// matches the source directory (no leftovers from a renamed or deleted source).
pub fn run(
    source_dir: &Path,
    output_dir: &Path,
    primary: Codec,
    verify: bool,
) -> Result<RunSummary> {
    run_with_plan(
        source_dir,
        output_dir,
        &|_| TagPlan::Basis { primary },
        &|_| None,
        verify,
    )
}

/// [`run`] with a **per-tag** primary codec (both Basis variants are produced).
///
/// The art bank has classes with different transport requirements
/// (`hd-art-production.md`): index maps and font masks must be encoded with UASTC
/// (`--primary uastc`), the picture classes keep ETC1S. Both variants are still
/// produced for every tag — only `assets[].path` differs — and the manifest says
/// `primary_codec: "mixed"` when the run used more than one primary codec, so a
/// reader can tell such a manifest from a single-codec one.
///
/// `primary_for` receives the manifest tag. It must be a pure function of the tag:
/// the manifest is required to be deterministic.
pub fn run_with(
    source_dir: &Path,
    output_dir: &Path,
    primary_for: &dyn Fn(&str) -> Codec,
    verify: bool,
) -> Result<RunSummary> {
    run_planned(source_dir, output_dir, primary_for, &|_| None, verify)
}

/// [`run_with`] with **allowlisted gaps**: tags the pipeline deliberately does not
/// supply.
///
/// `gap_for` returns a [`GapSpec`] for a tag that must not be encoded; the tag is
/// skipped (no `.ktx2`, no `assets[]` entry) and the manifest records the wildcard
/// with the number of skipped tags and the reason. The runtime then keeps its
/// per-asset fallback for those tags. Like `primary_for`, `gap_for` must be a pure
/// function of the tag: the manifest is required to be deterministic.
///
/// A gap is an explicit decision, never a way to hide a missing source: the number
/// of tags per wildcard is in the manifest, so a gate can compare it with the bank.
pub fn run_planned(
    source_dir: &Path,
    output_dir: &Path,
    primary_for: &dyn Fn(&str) -> Codec,
    gap_for: &dyn Fn(&str) -> Option<GapSpec>,
    verify: bool,
) -> Result<RunSummary> {
    run_with_plan(
        source_dir,
        output_dir,
        &|tag| TagPlan::Basis {
            primary: primary_for(tag),
        },
        gap_for,
        verify,
    )
}

/// The full driver: a **per-tag transport plan** plus allowlisted gaps.
///
/// `plan_for` decides whether a tag gets the two Basis variants or the lossless
/// RGBA8 + Zstandard file; `gap_for` skips a tag entirely. Both must be pure
/// functions of the tag — the manifest is required to be deterministic.
pub fn run_with_plan(
    source_dir: &Path,
    output_dir: &Path,
    plan_for: &dyn Fn(&str) -> TagPlan,
    gap_for: &dyn Fn(&str) -> Option<GapSpec>,
    verify: bool,
) -> Result<RunSummary> {
    let sources = sources::discover(source_dir)?;

    std::fs::create_dir_all(output_dir)
        .with_context(|| format!("cannot create {}", output_dir.display()))?;
    remove_stale_ktx2(output_dir)?;

    let mut assets = Vec::with_capacity(sources.len());
    let mut manifest_assets = BTreeMap::new();
    let mut gap_counts: BTreeMap<String, (usize, &'static str)> = BTreeMap::new();
    let mut total_bytes = 0_u64;
    let mut files = 0_usize;
    let mut used_primary: std::collections::BTreeSet<&'static str> =
        std::collections::BTreeSet::new();

    for source in &sources {
        // An allowlisted gap is skipped before any encoder work: no `.ktx2` is
        // produced for it and it is not part of `assets[]`.
        if let Some(spec) = gap_for(&source.tag) {
            let gap = gap_counts
                .entry(spec.pattern.to_string())
                .or_insert((0, spec.reason));

            anyhow::ensure!(
                gap.1 == spec.reason,
                "gap pattern `{}` is declared with two different reasons",
                spec.pattern
            );
            gap.0 += 1;

            continue;
        }

        let plan = plan_for(&source.tag);
        let mut variants = BTreeMap::new();

        for &codec in plan.variants() {
            let bytes = encode_rgba(&source.rgba, source.width, source.height, codec)
                .with_context(|| format!("cannot encode `{}` as {}", source.tag, codec.label()))?;

            if verify {
                let again = encode_rgba(&source.rgba, source.width, source.height, codec)
                    .with_context(|| {
                        format!("cannot re-encode `{}` as {}", source.tag, codec.label())
                    })?;
                anyhow::ensure!(
                    bytes == again,
                    "non-deterministic encoder: `{}` / {} differs between two in-process runs",
                    source.tag,
                    codec.label()
                );
            }

            let file_name = format!("{}.{}.ktx2", source.tag, codec.slug());
            write_file(&output_dir.join(&file_name), &bytes)?;
            total_bytes += bytes.len() as u64;
            files += 1;

            variants.insert(
                codec.slug().to_string(),
                Variant {
                    path: file_name,
                    bytes: bytes.len() as u64,
                    sha256: sha256_hex(&bytes),
                },
            );
        }

        let primary = plan.primary();
        used_primary.insert(primary.slug());
        let primary_variant = variants
            .get(primary.slug())
            .with_context(|| format!("no `{}` variant for `{}`", primary.slug(), source.tag))?;
        let entry = AssetEntry {
            path: primary_variant.path.clone(),
            scale: source.scale,
            hash: format!("sha256:{}", primary_variant.sha256),
            source: source_info(source),
            variants: variants.clone(),
        };

        anyhow::ensure!(
            manifest_assets.insert(source.tag.clone(), entry).is_none(),
            "duplicate tag `{}`",
            source.tag
        );
        assets.push(EncodedAsset {
            tag: source.tag.clone(),
            width: source.width,
            height: source.height,
            scale: source.scale,
            variants,
        });
    }

    let primary_slug = match used_primary.len() {
        0 => "etc1s".to_string(),
        1 => used_primary
            .iter()
            .next()
            .map(|slug| (*slug).to_string())
            .unwrap_or_else(|| "etc1s".to_string()),
        _ => MIXED_PRIMARY.to_string(),
    };
    let gaps: Vec<Gap> = gap_counts
        .into_iter()
        .map(|(pattern, (tags, reason))| Gap {
            pattern,
            tags,
            reason: reason.to_string(),
        })
        .collect();
    let manifest =
        Manifest::new(Encoder::from_slug(&primary_slug), manifest_assets).with_gaps(gaps);
    let manifest_path = manifest.write(output_dir)?;
    let manifest_bytes = std::fs::read(&manifest_path)
        .with_context(|| format!("cannot read back {}", manifest_path.display()))?;

    Ok(RunSummary {
        manifest: manifest_path,
        manifest_sha256: sha256_hex(&manifest_bytes),
        assets,
        gaps: manifest.gaps,
        total_bytes,
        files,
    })
}

fn source_info(source: &Source) -> SourceInfo {
    SourceInfo {
        path: source.file_name.clone(),
        width: source.width,
        height: source.height,
        sha256: source.sha256.clone(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
}

/// Removes `*.ktx2` files left over by an earlier run; the manifest is overwritten.
fn remove_stale_ktx2(output_dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(output_dir)
        .with_context(|| format!("cannot list {}", output_dir.display()))?
    {
        let path = entry?.path();

        if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ktx2"))
        {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4x4 red/green checkerboard: enough structure for both encoders.
    fn checkerboard(width: u32, height: u32) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);

        for y in 0..height {
            for x in 0..width {
                let odd = (x + y) % 2 == 1;
                rgba.extend_from_slice(&[
                    if odd { 220 } else { 10 },
                    40,
                    if odd { 30 } else { 200 },
                    255,
                ]);
            }
        }

        rgba
    }

    #[test]
    fn encoding_is_reproducible_in_process() {
        let rgba = checkerboard(16, 16);

        for codec in Codec::ALL {
            let first = encode_rgba(&rgba, 16, 16, codec).unwrap();
            let second = encode_rgba(&rgba, 16, 16, codec).unwrap();

            assert_eq!(first, second, "{} is not deterministic", codec.label());
            assert!(
                first.starts_with(&[0xAB, 0x4B, 0x54, 0x58]),
                "{} is not a KTX2 file",
                codec.label()
            );
            assert!(first.len() > 80);
        }
    }

    #[test]
    fn the_two_codecs_produce_different_files() {
        let rgba = checkerboard(16, 16);

        assert_ne!(
            encode_rgba(&rgba, 16, 16, Codec::Etc1s).unwrap(),
            encode_rgba(&rgba, 16, 16, Codec::Uastc).unwrap()
        );
    }

    #[test]
    fn a_different_image_produces_a_different_file() {
        let first = checkerboard(16, 16);
        // A structural change (a solid blue quadrant), not a one-LSB edit: ETC1S is
        // lossy and is allowed to quantize a single altered texel away — the source
        // SHA-256 in the manifest is what makes even that edit visible.
        let mut second = first.clone();
        for y in 0..8 {
            for x in 0..8 {
                let at = (y * 16 + x) * 4;
                second[at..at + 4].copy_from_slice(&[0, 0, 255, 255]);
            }
        }

        assert_ne!(
            encode_rgba(&first, 16, 16, Codec::Etc1s).unwrap(),
            encode_rgba(&second, 16, 16, Codec::Etc1s).unwrap()
        );
        assert_ne!(
            encode_rgba(&first, 16, 16, Codec::Uastc).unwrap(),
            encode_rgba(&second, 16, 16, Codec::Uastc).unwrap()
        );
    }

    #[test]
    fn a_wrong_buffer_length_is_rejected() {
        assert!(encode_rgba(&[0; 15], 4, 4, Codec::Etc1s).is_err());
        assert!(encode_rgba(&[], 0, 0, Codec::Etc1s).is_err());
        assert!(encode_rgba(&[0; 15], 4, 4, Codec::Rgba).is_err());
    }

    /// Little-endian `u32` of the KTX2 header (offset from the file start).
    fn header_u32(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn the_rgba_transport_is_a_zstd_supercompressed_rgba8_ktx2() {
        let rgba = checkerboard(16, 16);
        let bytes = encode_rgba(&rgba, 16, 16, Codec::Rgba).unwrap();

        assert!(bytes.starts_with(&[0xAB, 0x4B, 0x54, 0x58]));
        assert_eq!(header_u32(&bytes, 12), 37, "VK_FORMAT_R8G8B8A8_UNORM");
        assert_eq!(header_u32(&bytes, 20), 16, "pixelWidth");
        assert_eq!(header_u32(&bytes, 24), 16, "pixelHeight");
        assert_eq!(header_u32(&bytes, 40), 1, "one level (no mipmaps)");
        assert_eq!(header_u32(&bytes, 44), 2, "KTX_SS_ZSTD");

        // Level 0 index: offset, compressed length, uncompressed length.
        let offset = u64::from_le_bytes(bytes[80..88].try_into().unwrap()) as usize;
        let compressed = u64::from_le_bytes(bytes[88..96].try_into().unwrap()) as usize;
        let uncompressed = u64::from_le_bytes(bytes[96..104].try_into().unwrap()) as usize;

        assert_eq!(uncompressed, rgba.len(), "the raw RGBA8 size is recorded");
        assert!(
            compressed > 0 && compressed < uncompressed,
            "zstd shrinks the level"
        );
        assert_eq!(offset + compressed, bytes.len(), "the level ends the file");
    }

    #[test]
    fn the_rgba_transport_is_reproducible_and_differs_from_uastc() {
        let rgba = checkerboard(16, 16);
        let first = encode_rgba(&rgba, 16, 16, Codec::Rgba).unwrap();
        let second = encode_rgba(&rgba, 16, 16, Codec::Rgba).unwrap();

        assert_eq!(first, second, "the zstd payload is deterministic");
        assert_ne!(
            first,
            encode_rgba(&rgba, 16, 16, Codec::Uastc).unwrap(),
            "the lossless transport is not a Basis payload"
        );
    }

    #[test]
    fn a_plan_produces_one_file_per_rgba_tag_and_two_per_basis_tag() {
        let root =
            std::env::temp_dir().join(format!("remaster-encode-plan-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let sources = root.join("sources");
        let out = root.join("out");
        std::fs::create_dir_all(&sources).unwrap();

        for tag in ["unit_sprite_TANK_000_x2", "terrain_tile_GREEN_1_000_x2"] {
            let image = image::RgbaImage::from_pixel(8, 8, image::Rgba([7, 0, 0, 255]));
            image.save(sources.join(format!("{tag}.png"))).unwrap();
        }

        let summary = run_with_plan(
            &sources,
            &out,
            &|tag| {
                if tag.starts_with("unit_sprite_") && tag.ends_with("_x2") {
                    TagPlan::RgbaZstd
                } else {
                    TagPlan::Basis {
                        primary: Codec::Uastc,
                    }
                }
            },
            &|_| None,
            false,
        )
        .unwrap();

        assert_eq!(summary.files, 3, "two basis variants + one lossless");
        assert_eq!(summary.assets.len(), 2);
        let sprite = summary
            .assets
            .iter()
            .find(|asset| asset.tag == "unit_sprite_TANK_000_x2")
            .unwrap();

        assert_eq!(sprite.variants.len(), 1);
        assert_eq!(
            sprite
                .variants
                .get("rgba")
                .map(|variant| variant.path.as_str()),
            Some("unit_sprite_TANK_000_x2.rgba.ktx2")
        );

        let text = std::fs::read_to_string(&summary.manifest).unwrap();
        let manifest = max_assets::remaster::RemasterManifest::parse(&text).unwrap();
        let entry = manifest.get("unit_sprite_TANK_000_x2").unwrap();

        assert_eq!(entry.path, "unit_sprite_TANK_000_x2.rgba.ktx2");
        assert!(text.contains("\"zstd_level\": 19"), "{text}");

        std::fs::remove_dir_all(&root).ok();
    }
}
