//! `generate`: coverage PNGs → the R8 UNORM KTX2 field bank and its manifest.
//!
//! Every source is re-derived by [`derive_field`], encoded twice when `verify`
//! is set (the two encodings must be byte-identical) and decoded back to prove
//! the transport is lossless. Stale `.ktx2` files in the bank directory are
//! removed, so the directory always matches the current source inventory.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::encode::decode_r8;
use crate::manifest::{bank_files, derive_field, source_files, SdfManifest};

/// Outcome of a `generate` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GenerateSummary {
    /// Fields written.
    pub files: usize,
    /// Total `.ktx2` bytes written.
    pub bytes: u64,
    /// Whether the in-process determinism re-encode ran.
    pub verified: bool,
    /// Source directory.
    pub sources: PathBuf,
    /// Field-bank directory.
    pub bank: PathBuf,
    /// Manifest path.
    pub manifest: PathBuf,
}

/// Derives the whole field bank from `sources` into `bank`.
pub fn run(sources: &Path, bank: &Path, verify: bool) -> Result<GenerateSummary> {
    let files = source_files(sources)?;
    std::fs::create_dir_all(bank).with_context(|| format!("cannot create {}", bank.display()))?;

    let mut assets = BTreeMap::new();
    let mut generated = BTreeSet::new();
    let mut bytes = 0_u64;

    for (tag, source_path) in &files {
        let source = std::fs::read(source_path)
            .with_context(|| format!("cannot read {}", source_path.display()))?;
        let derived = derive_field(tag, &source)?;

        if verify {
            let again = derive_field(tag, &source)?;
            anyhow::ensure!(
                derived.ktx2 == again.ktx2,
                "`{tag}` is not deterministic: two in-process derivations differ"
            );
        }

        let decoded = decode_r8(&derived.ktx2)
            .with_context(|| format!("cannot decode the freshly encoded field of `{tag}`"))?;
        anyhow::ensure!(
            decoded.width == derived.width
                && decoded.height == derived.height
                && decoded.data == derived.field,
            "`{tag}` does not round-trip through the R8 KTX2 transport"
        );

        let path = bank.join(format!("{tag}.ktx2"));
        std::fs::write(&path, &derived.ktx2)
            .with_context(|| format!("cannot write {}", path.display()))?;
        bytes += derived.ktx2.len() as u64;
        generated.insert(format!("{tag}.ktx2"));
        assets.insert(tag.clone(), derived.entry());
    }

    remove_stale_fields(bank, &generated)?;
    SdfManifest::new(assets).write(bank)?;

    Ok(GenerateSummary {
        files: generated.len(),
        bytes,
        verified: verify,
        sources: sources.to_path_buf(),
        bank: bank.to_path_buf(),
        manifest: bank.join(crate::MANIFEST_FILE),
    })
}

/// Removes `.ktx2` files the current inventory did not generate.
fn remove_stale_fields(bank: &Path, generated: &BTreeSet<String>) -> Result<()> {
    for path in bank_files(bank)? {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .with_context(|| format!("non-UTF-8 bank file name: {}", path.display()))?;
        if !generated.contains(name) {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(())
}
