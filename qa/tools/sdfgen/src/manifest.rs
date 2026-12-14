//! The `sdf-manifest.json` schema, the encoder identity and the shared
//! source-file inventory.
//!
//! The manifest is a tag → field-entry map (entry order deterministic via
//! `BTreeMap`) plus the identity block that explains a byte difference:
//! algorithm, spread, format, transport, pinned dependency versions. The bank
//! `path` is relative to the field-bank directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::encode::{encode_r8, read_coverage_png_bytes, sha256_hex, KTX_RS_VERSION, ZSTD_LEVEL};
use crate::field::{sdf_field, SPREAD};
use crate::{parse_tag, MANIFEST_FILE};

/// Manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;
/// Version of the `image` crate (pinned in `Cargo.toml`/`Cargo.lock`).
pub const IMAGE_VERSION: &str = "0.25";
/// Version of the `ruzstd` crate (pinned in `Cargo.toml`/`Cargo.lock`).
pub const RUZSTD_VERSION: &str = "0.7";
/// Version of the `sha2` crate (pinned in `Cargo.toml`/`Cargo.lock`).
pub const SHA2_VERSION: &str = "0.10";

/// The parsed manifest: `{ version, encoder, assets }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SdfManifest {
    /// Schema version (`MANIFEST_VERSION`).
    pub version: u32,
    /// Encoder identity and knobs that affect the produced bytes.
    pub encoder: EncoderInfo,
    /// Tag → field entry, sorted by tag.
    pub assets: BTreeMap<String, AssetEntry>,
}

/// Identity of the generator that produced the manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncoderInfo {
    /// Tool name.
    pub tool: String,
    /// Tool version (`CARGO_PKG_VERSION`).
    pub tool_version: String,
    /// Distance-transform algorithm.
    pub algorithm: String,
    /// Spread in source pixels.
    pub spread: f64,
    /// Field resolution (`1:1`).
    pub resolution: String,
    /// Vulkan format of the field (`R8_UNORM`).
    pub format: String,
    /// Number of channels.
    pub channels: u32,
    /// Transport (`ktx2+zstd`).
    pub transport: String,
    /// Zstandard level.
    pub zstd_level: u32,
    /// Job-pool threads (`1`).
    pub thread_count: u32,
    /// `ktx-rs` version.
    pub ktx_rs: String,
    /// `image` version.
    pub image: String,
    /// `ruzstd` version.
    pub ruzstd: String,
    /// `sha2` version.
    pub sha2: String,
    /// D5: the single emitted scale suffix.
    pub scale: u32,
}

impl EncoderInfo {
    /// The encoder identity of this build.
    pub fn new() -> Self {
        Self {
            tool: env!("CARGO_PKG_NAME").to_string(),
            tool_version: env!("CARGO_PKG_VERSION").to_string(),
            algorithm: "two-pass 8SSEDT (Felzenszwalb-Huttenlocher), f64".to_string(),
            spread: SPREAD,
            resolution: "1:1".to_string(),
            format: "r8_unorm".to_string(),
            channels: 1,
            transport: "ktx2+zstd".to_string(),
            zstd_level: ZSTD_LEVEL,
            thread_count: crate::encode::THREAD_COUNT,
            ktx_rs: KTX_RS_VERSION.to_string(),
            image: IMAGE_VERSION.to_string(),
            ruzstd: RUZSTD_VERSION.to_string(),
            sha2: SHA2_VERSION.to_string(),
            scale: crate::SCALE,
        }
    }
}

impl Default for EncoderInfo {
    fn default() -> Self {
        Self::new()
    }
}

/// One tag's field entry: what the loader needs plus the content hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetEntry {
    /// `.ktx2` path relative to the field-bank root.
    pub path: String,
    /// Field width in pixels (1:1 with the source frame).
    pub width: u32,
    /// Field height in pixels.
    pub height: u32,
    /// SHA-256 of the `.ktx2` file, lowercase hex.
    pub sha256: String,
    /// Spread recorded per entry (normally `8.0`).
    pub spread: f64,
}

/// A field re-derived from its coverage PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedField {
    /// Manifest tag of the field.
    pub tag: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The quantized R8 texels.
    pub field: Vec<u8>,
    /// The KTX2 file bytes.
    pub ktx2: Vec<u8>,
    /// SHA-256 of `ktx2`.
    pub sha256: String,
}

impl DerivedField {
    /// The manifest entry of the derived field.
    pub fn entry(&self) -> AssetEntry {
        AssetEntry {
            path: format!("{}.ktx2", self.tag),
            width: self.width,
            height: self.height,
            sha256: self.sha256.clone(),
            spread: SPREAD,
        }
    }
}

impl SdfManifest {
    /// A manifest with the current encoder identity.
    pub fn new(assets: BTreeMap<String, AssetEntry>) -> Self {
        Self {
            version: MANIFEST_VERSION,
            encoder: EncoderInfo::new(),
            assets,
        }
    }

    /// Serializes the manifest as pretty JSON with a trailing newline
    /// (deterministic: the map is ordered, the encoder block has fixed fields).
    pub fn to_json(&self) -> Result<String> {
        let mut json =
            serde_json::to_string_pretty(self).context("cannot serialize the manifest")?;
        json.push('\n');

        Ok(json)
    }

    /// Parses a manifest from JSON text.
    pub fn parse(text: &str) -> Result<Self> {
        serde_json::from_str(text).context("cannot parse the SDF manifest")
    }

    /// Reads a manifest file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&text)
    }

    /// Writes `sdf-manifest.json` into `directory`.
    pub fn write(&self, directory: &Path) -> Result<()> {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
        let path = directory.join(MANIFEST_FILE);
        std::fs::write(&path, self.to_json()?)
            .with_context(|| format!("cannot write {}", path.display()))
    }
}

/// Re-derives one field from its coverage-PNG bytes.
pub fn derive_field(tag: &str, source_png: &[u8]) -> Result<DerivedField> {
    anyhow::ensure!(
        parse_tag(tag).is_some(),
        "`{tag}` is not an `sdf_sprite_<RES>_<FRAME:03>_x1` tag"
    );

    let (coverage, width, height) = read_coverage_png_bytes(source_png)
        .with_context(|| format!("cannot decode the source of `{tag}`"))?;
    let field = sdf_field(&coverage, width, height);
    let ktx2 = encode_r8(&field, width, height, ZSTD_LEVEL)
        .with_context(|| format!("cannot encode the field of `{tag}`"))?;
    let sha256 = sha256_hex(&ktx2);

    Ok(DerivedField {
        tag: tag.to_string(),
        width,
        height,
        field,
        ktx2,
        sha256,
    })
}

/// Lists the coverage PNGs of a source directory, sorted by tag.
///
/// Every `.png` must carry a valid SDF tag (`parse_tag`); a foreign file is an
/// error, so a stray asset cannot silently enter the inventory.
pub fn source_files(sources: &Path) -> Result<Vec<(String, PathBuf)>> {
    anyhow::ensure!(
        sources.is_dir(),
        "{} does not exist: run `sample` first",
        sources.display()
    );

    let mut entries = Vec::new();
    let read_dir =
        std::fs::read_dir(sources).with_context(|| format!("cannot list {}", sources.display()))?;
    for entry in read_dir {
        let entry = entry.with_context(|| format!("cannot list {}", sources.display()))?;
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let tag = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .with_context(|| format!("non-UTF-8 source file name: {}", path.display()))?
            .to_string();
        anyhow::ensure!(
            parse_tag(&tag).is_some(),
            "{} is not an SDF source (`sdf_sprite_<RES>_<FRAME:03>_x1.png`)",
            path.display()
        );
        entries.push((tag, path));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    anyhow::ensure!(
        !entries.is_empty(),
        "{} has no coverage PNGs",
        sources.display()
    );

    Ok(entries)
}

/// Lists the `.ktx2` files of a field-bank directory, sorted by file name.
pub fn bank_files(bank: &Path) -> Result<Vec<PathBuf>> {
    if !bank.is_dir() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    let read_dir =
        std::fs::read_dir(bank).with_context(|| format!("cannot list {}", bank.display()))?;
    for entry in read_dir {
        let entry = entry.with_context(|| format!("cannot list {}", bank.display()))?;
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ktx2"))
        {
            files.push(path);
        }
    }
    files.sort();

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_round_trips_deterministically() {
        let mut assets = BTreeMap::new();
        assets.insert(
            "sdf_sprite_TANK_000_x1".to_string(),
            AssetEntry {
                path: "sdf_sprite_TANK_000_x1.ktx2".to_string(),
                width: 44,
                height: 45,
                sha256: "abc".to_string(),
                spread: SPREAD,
            },
        );
        let manifest = SdfManifest::new(assets);

        let json = manifest.to_json().unwrap();
        let parsed = SdfManifest::parse(&json).unwrap();

        assert_eq!(parsed, manifest);
        assert_eq!(parsed.to_json().unwrap(), json);
        assert_eq!(parsed.encoder.spread, 8.0);
        assert_eq!(parsed.encoder.scale, 1);
    }
}
