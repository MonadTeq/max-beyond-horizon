//! The `encode` driver: bank → `.ktx2` + `remaster-manifest.json`.
//!
//! The bank is a *two-directory* source (`sources_x2` + `sources_x4`) while the R2
//! encoder reads one flat directory, so the driver stages the bank into
//! `target/art-bank-sources` (hard links, falling back to copies) and then runs
//! `remaster-encode` over it. Staging is cheap and keeps the encoder unchanged in
//! its input contract: one flat directory, file name = manifest tag.
//!
//! The **transport is chosen per class** (`hd-art-production.md`):
//!
//! | class | transport | why |
//! |---|---|---|
//! | `unit_sprite_*` (both scales) | RGBA8 + zstd (one file) | a 4×4 UASTC block covers four texels of the xBRZ index map and drifts the index; the lossless container is exact |
//! | `unit_shadow_*`, `font_*` | UASTC | the payload is a binary mask / coverage: the quantized endpoints preserve it exactly |
//! | `terrain_tile_*`, `chrome_*`, `ui_*` | ETC1S | ordinary pictures; several times smaller, the difference is invisible at `×2`/`×4` |
//!
//! Basis tags get both codecs (the R2 contract), only `assets[].path` differs;
//! the zstd tag gets exactly one file. The manifest records
//! `primary_codec: "mixed"` when more than one transport is used.

use std::path::Path;

use anyhow::{Context, Result};
use remaster_encode::encode::{self, Codec, TagPlan};
use remaster_encode::manifest::{Gap, GapSpec};

use crate::bank::{gap_of_tag, transport_is_lossless, ArtBank, AssetClass};

/// Outcome of an encode run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeSummary {
    /// `remaster-manifest.json` of the run.
    pub manifest: std::path::PathBuf,
    /// SHA-256 of the manifest bytes (the determinism gate's cheapest check).
    pub manifest_sha256: String,
    /// Manifest tags (allowlisted gaps excluded).
    pub tags: usize,
    /// `.ktx2` files written (two Basis files per tag, one for a zstd tag).
    pub files: usize,
    /// Bytes of all `.ktx2` files.
    pub bytes: u64,
    /// PNG files staged into the encoder input (allowlisted gaps excluded).
    pub staged: usize,
    /// Allowlisted gaps of the run: tags deliberately not supplied.
    pub gaps: Vec<Gap>,
}

impl EncodeSummary {
    /// Tags covered by the allowlisted gaps.
    pub fn gap_tags(&self) -> usize {
        self.gaps.iter().map(|gap| gap.tags).sum()
    }
}

/// The primary codec of a bank tag (Basis tags).
///
/// A tag of an unknown class falls back to ETC1S: the bank never contains one, and
/// a foreign tag must not silently become a lossless (large) asset.
pub fn primary_for(tag: &str) -> Codec {
    AssetClass::of_tag(tag)
        .map(AssetClass::primary_codec)
        .unwrap_or(Codec::Etc1s)
}

/// The transport planned for a bank tag.
///
/// Every unit body frame takes the lossless RGBA8 + zstd path (variant b of the
/// art plan); every other tag keeps the Basis plan, with the class primary.
pub fn plan_for(tag: &str) -> TagPlan {
    if transport_is_lossless(tag) {
        TagPlan::RgbaZstd
    } else {
        TagPlan::Basis {
            primary: primary_for(tag),
        }
    }
}

/// Human-readable policy, printed by the CLI and recorded in the report.
pub const POLICY: &str = "unit_sprite_* (x2/x4) -> rgba8+zstd (lossless); \
     unit_shadow_*/font_* -> uastc; terrain_tile_*/chrome_*/ui_* -> etc1s";

/// Gap policy of the encoder: `Some` for a tag the bank deliberately omits.
///
/// Phase 1 supplies every tag (the ×2 index sprites go through the lossless
/// transport), so this returns `None` for every tag; the hook stays for a future
/// owner decision.
pub fn gap_for(tag: &str) -> Option<GapSpec> {
    gap_of_tag(tag).map(|gap| GapSpec {
        pattern: gap.pattern,
        reason: gap.reason,
    })
}

/// Stages the bank directories into the encoder input directory.
///
/// Returns the number of staged PNGs. The directory is recreated, so a stale source
/// cannot leak into the manifest.
pub fn stage(bank: &ArtBank, scales: &[u32]) -> Result<usize> {
    let staging = bank.staging();

    if staging.is_dir() {
        std::fs::remove_dir_all(&staging)
            .with_context(|| format!("cannot clear {}", staging.display()))?;
    }
    std::fs::create_dir_all(&staging)
        .with_context(|| format!("cannot create {}", staging.display()))?;

    let mut staged = 0;

    for &scale in scales {
        let directory = bank.sources(scale);

        if !directory.is_dir() {
            anyhow::bail!(
                "{} does not exist: run `extract` for ×{scale} first",
                directory.display()
            );
        }

        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
            .with_context(|| format!("cannot list {}", directory.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("cannot list {}", directory.display()))?;
        paths.sort();

        for path in paths {
            if !path.is_file()
                || !path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
            {
                continue;
            }

            let name = path
                .file_name()
                .with_context(|| format!("{} has no file name", path.display()))?;
            let target = staging.join(name);

            // A hard link keeps the staging free of copies; a file system without
            // them (or a cross-device target) falls back to a copy.
            if std::fs::hard_link(&path, &target).is_err() {
                std::fs::copy(&path, &target).with_context(|| {
                    format!("cannot stage {} to {}", path.display(), target.display())
                })?;
            }

            staged += 1;
        }
    }

    Ok(staged)
}

/// Encodes the bank into `out` (`target/remaster` by default) and writes the
/// manifest.
///
/// `verify` re-encodes every file in-process and fails on a difference; the gate
/// itself runs the whole CLI twice and compares the manifests.
///
/// The planned transport is [`plan_for`]: the ×2 index sprites are written as a
/// lossless RGBA8 + zstd KTX2, the other tags as Basis variants.
pub fn run(bank: &ArtBank, out: &Path, scales: &[u32], verify: bool) -> Result<EncodeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let staged = stage(bank, scales)?;
    let summary = encode::run_with_plan(&bank.staging(), out, &plan_for, &gap_for, verify)?;

    Ok(EncodeSummary {
        manifest: summary.manifest,
        manifest_sha256: summary.manifest_sha256,
        tags: summary.assets.len(),
        files: summary.files,
        bytes: summary.total_bytes,
        staged,
        gaps: summary.gaps,
    })
}

/// Bytes of the manifest file (for the size report).
pub fn manifest_bytes(path: &Path) -> Result<u64> {
    std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .with_context(|| format!("cannot stat {}", path.display()))
}

#[cfg(test)]
#[path = "encode_tests.rs"]
mod tests;
