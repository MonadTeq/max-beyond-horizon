//! The `extract` driver: writes the identity bank.
//!
//! For every class of the art plan and every presentation scale the driver asks
//! the class extractor for each identity asset and stores it as
//! `<sources_x<S>>/<tag>.png`; the extraction order is fixed (planets, tiles,
//! then the client's sprite table, then chrome, UI slots and fonts), so two runs
//! produce byte-identical files.
//!
//! Two small metadata files make the bank self-describing:
//!
//! * `meta/sources.sha256` — the **freeze list**: the SHA-256 of every PNG, the
//!   contract of the art pipeline ("the sources are frozen once, CI never runs an
//!   upscaler again"). A human edit of one PNG changes exactly one line;
//! * `meta/recipe.json` — how the sources were produced (Phase 0: the exact
//!   nearest upscale, no model), the per-class counts and sizes.
//!
//! Stale PNGs in a source directory are removed before writing, so the directory
//! always matches the extraction (a renamed or dropped asset cannot survive).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use remaster_encode::hash::sha256_hex;
use serde::Serialize;

use crate::bank::{ArtBank, Asset, AssetClass, AssetSink, RECIPE_FILE, SCALES, SOURCES_FILE};
use crate::data::GameData;
use crate::{chrome, fonts, png, sprites, tiles};

/// Assets and bytes of one class at one scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClassTotals {
    /// Number of PNG files.
    pub tags: usize,
    /// Total PNG bytes on disk.
    pub bytes: u64,
}

/// Outcome of the extraction of one scale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleSummary {
    /// Presentation scale.
    pub scale: u32,
    /// Per-class totals.
    pub classes: BTreeMap<AssetClass, ClassTotals>,
    /// Number of PNG files.
    pub files: usize,
    /// Total PNG bytes.
    pub bytes: u64,
}

/// Outcome of an extraction run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractSummary {
    /// One entry per extracted scale, in [`SCALES`] order.
    pub scales: Vec<ScaleSummary>,
    /// Total PNG bytes of every scale.
    pub bytes: u64,
}

impl ExtractSummary {
    /// Totals of one class over every scale.
    pub fn class_totals(&self, class: AssetClass) -> ClassTotals {
        self.scales
            .iter()
            .filter_map(|scale| scale.classes.get(&class))
            .fold(ClassTotals::default(), |mut total, totals| {
                total.tags += totals.tags;
                total.bytes += totals.bytes;

                total
            })
    }
}

/// Extracts the whole bank at `scales`.
pub fn run(bank: &ArtBank, scales: &[u32]) -> Result<ExtractSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let mut summary = ExtractSummary::default();
    let mut freeze: Vec<(String, String)> = Vec::new();

    for &scale in scales {
        anyhow::ensure!(
            SCALES.contains(&scale),
            "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
        );

        let directory = bank.sources(scale);
        remove_stale_pngs(&directory)?;

        let mut sink = BankSink::new(directory, &mut freeze);
        tiles::extract(&data, scale, &mut sink)?;
        sprites::extract(&data, scale, &mut sink)?;
        chrome::extract(&data, scale, &mut sink)?;
        chrome::extract_ui(scale, &mut sink)?;
        fonts::extract(scale, &mut sink)?;

        let files = sink.files;
        let bytes = sink.bytes;
        let classes = sink.classes;

        summary.scales.push(ScaleSummary {
            scale,
            classes,
            files,
            bytes,
        });
        summary.bytes += bytes;
    }

    freeze.sort();
    write_freeze(bank, &freeze)?;
    write_recipe(bank, &summary)?;

    Ok(summary)
}

/// The sink that stores every asset as a PNG and records its hash.
struct BankSink<'a> {
    directory: std::path::PathBuf,
    classes: BTreeMap<AssetClass, ClassTotals>,
    files: usize,
    bytes: u64,
    freeze: &'a mut Vec<(String, String)>,
}

impl<'a> BankSink<'a> {
    fn new(directory: std::path::PathBuf, freeze: &'a mut Vec<(String, String)>) -> Self {
        Self {
            directory,
            classes: BTreeMap::new(),
            files: 0,
            bytes: 0,
            freeze,
        }
    }
}

impl AssetSink for BankSink<'_> {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        let file_name = asset.file_name();
        let path = self.directory.join(&file_name);
        let bytes = png::encode(asset.width, asset.height, &asset.rgba)?;

        std::fs::create_dir_all(&self.directory)
            .with_context(|| format!("cannot create {}", self.directory.display()))?;
        std::fs::write(&path, &bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;

        let totals = self.classes.entry(asset.class).or_default();
        totals.tags += 1;
        totals.bytes += bytes.len() as u64;
        self.files += 1;
        self.bytes += bytes.len() as u64;

        // The freeze list is relative to the bank root, so it can be verified from
        // `max-brh-assets/hd` with any sha256 tool.
        let relative = format!(
            "{}/{}",
            self.directory
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
            file_name
        );
        self.freeze.push((relative, sha256_hex(&bytes)));

        Ok(())
    }
}

/// Removes every PNG of a source directory (a stale asset must not survive).
fn remove_stale_pngs(directory: &Path) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }

    for entry in std::fs::read_dir(directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
    {
        let path = entry?.path();

        if path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(())
}

/// Writes `meta/sources.sha256` in the `sha256sum` format, sorted by path.
fn write_freeze(bank: &ArtBank, freeze: &[(String, String)]) -> Result<()> {
    std::fs::create_dir_all(bank.meta())
        .with_context(|| format!("cannot create {}", bank.meta().display()))?;

    let mut text = String::with_capacity(freeze.len() * 96);

    for (path, hash) in freeze {
        text.push_str(hash);
        text.push_str("  ");
        text.push_str(path);
        text.push('\n');
    }

    let path = bank.meta().join(SOURCES_FILE);

    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// The `meta/recipe.json` schema.
#[derive(Debug, Clone, Serialize)]
struct Recipe {
    version: u32,
    phase: u32,
    generator: String,
    method: &'static str,
    note: &'static str,
    /// Model used for the upscale (`None` in Phase 0: no model at all).
    model: Option<&'static str>,
    /// SHA-256 of the model weights (`None` in Phase 0).
    weights_sha256: Option<String>,
    /// Owner acceptance date (`None` until the owner accepts the phase).
    acceptance: Option<String>,
    scales: Vec<u32>,
    classes: Vec<RecipeClass>,
    encode: RecipeEncode,
}

/// One class of the recipe, per scale.
#[derive(Debug, Clone, Serialize)]
struct RecipeClass {
    class: &'static str,
    scale: u32,
    tags: usize,
    bytes: u64,
}

/// The encode policy the bank is designed for.
#[derive(Debug, Clone, Serialize)]
struct RecipeEncode {
    index_domain_primary: &'static str,
    picture_primary: &'static str,
}

/// Writes `meta/recipe.json`: deterministic (no timestamp), sorted.
fn write_recipe(bank: &ArtBank, summary: &ExtractSummary) -> Result<()> {
    let mut classes = Vec::new();

    for scale in &summary.scales {
        for class in AssetClass::ALL {
            if let Some(totals) = scale.classes.get(&class) {
                classes.push(RecipeClass {
                    class: class.name(),
                    scale: scale.scale,
                    tags: totals.tags,
                    bytes: totals.bytes,
                });
            }
        }
    }

    let recipe = Recipe {
        version: 1,
        phase: 0,
        generator: format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        method: "nearest",
        note: "identity baseline: every source is the exact xS nearest upscale of the original \
               game data (no AI model), so the bank costs no art time and exercises the final \
               transport, encode and VRAM paths",
        model: None,
        weights_sha256: None,
        acceptance: None,
        scales: summary.scales.iter().map(|scale| scale.scale).collect(),
        classes,
        encode: RecipeEncode {
            index_domain_primary: "uastc",
            picture_primary: "etc1s",
        },
    };

    let mut json = serde_json::to_string_pretty(&recipe).context("cannot serialize the recipe")?;
    json.push('\n');

    std::fs::create_dir_all(bank.meta())
        .with_context(|| format!("cannot create {}", bank.meta().display()))?;
    let path = bank.meta().join(RECIPE_FILE);

    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))
}

/// Reads the freeze list back (verification of a bank against its own record).
pub fn read_freeze(bank: &ArtBank) -> Result<Vec<(String, String)>> {
    let path = bank.meta().join(SOURCES_FILE);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {} (run `extract` first)", path.display()))?;
    let mut entries = Vec::new();

    for line in text.lines() {
        let Some((hash, relative)) = line.split_once("  ") else {
            continue;
        };

        entries.push((relative.to_string(), hash.to_string()));
    }

    Ok(entries)
}

/// Hashes a file (a helper for the `check` freeze verification).
pub fn file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;

    Ok(sha256_hex(&bytes))
}

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
