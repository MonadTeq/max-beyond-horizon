//! The `extract` driver: writes the bank.
//!
//! For every class of the art plan and every presentation scale the driver asks
//! the class extractor for each asset and stores it as `<sources_x<S>>/<tag>.png`;
//! the extraction order is fixed (planets, tiles, then the client's sprite table,
//! then chrome, UI slots and fonts), so two runs produce byte-identical files.
//!
//! Since Phase 2 the terrain tiles are produced by [`crate::tile_scale`] instead
//! of the exact nearest upscale: xBRZ over the pre-baked RGBA tile (or a `3 × 3`
//! context sheet), quantization to the `.WRL` map palette and, in the default
//! `xbrz-locked` mode, the seam-band lock. `--tile-mode` selects the pipeline;
//! the mode is recorded in `meta/recipe.json`, and the ×4 reproducibility replay
//! re-derives the bank with the **same** mode.
//!
//! Two small metadata files make the bank self-describing:
//!
//! * `meta/sources.sha256` — the **freeze list**: the SHA-256 of every PNG, the
//!   contract of the art pipeline ("the sources are frozen once, CI never runs an
//!   upscaler again"). A human edit of one PNG changes exactly one line;
//! * `meta/recipe.json` — how the sources were produced (scaler, quantizer, tile
//!   mode, seam contract, the per-class counts and sizes).
//!
//! Stale PNGs in a source directory are removed before writing, so the directory
//! always matches the extraction (a renamed or dropped asset cannot survive).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use remaster_encode::hash::sha256_hex;
use serde::Serialize;

use crate::bank::{ArtBank, Asset, AssetClass, AssetSink, RECIPE_FILE, SCALES, SOURCES_FILE};
use crate::data::GameData;
use crate::hybrid::{self, AiSource, Split, UiMode};
use crate::sprites::SpriteMode;
use crate::tile_scale::TileMode;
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
    /// The interface pipeline the run used (`xbrz` | `hybrid`).
    pub ui_mode: UiMode,
    /// The interface split of the run (the frozen 81/455 list).
    pub ui_split: Split,
}

/// Outcome of a `freeze` run (accepting hand-edited / AI sources).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FreezeSummary {
    /// One entry per frozen scale.
    pub scales: Vec<ScaleSummary>,
    /// Total PNG bytes of every scale.
    pub bytes: u64,
    /// Freeze-list entries written.
    pub entries: usize,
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
pub fn run(
    bank: &ArtBank,
    scales: &[u32],
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
    ui_mode: UiMode,
) -> Result<ExtractSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let ai = open_ai(bank, ui_mode)?;
    let ui_split = hybrid::split(&chrome::pictures(&data)?);
    let mut summary = ExtractSummary {
        ui_mode,
        ui_split,
        ..ExtractSummary::default()
    };
    let mut freeze: Vec<(String, String)> = Vec::new();

    for &scale in scales {
        let (scale_summary, mut entries) = extract_scale(
            &data,
            &bank.sources(scale),
            scale,
            tile_mode,
            sprite_mode,
            ui_mode,
            ai.as_ref(),
        )?;

        summary.bytes += scale_summary.bytes;
        summary.scales.push(scale_summary);
        freeze.append(&mut entries);
    }

    freeze.sort();
    write_freeze(bank, &freeze)?;
    write_recipe(bank, &summary, tile_mode, sprite_mode)?;

    Ok(summary)
}

/// Opens the accepted AI artifact when the interface mode needs it.
fn open_ai(bank: &ArtBank, ui_mode: UiMode) -> Result<Option<AiSource>> {
    if ui_mode == UiMode::Hybrid {
        Ok(Some(AiSource::open(bank.root())?))
    } else {
        Ok(None)
    }
}

/// Re-freezes the bank **as it is on disk**, without re-running the generator.
///
/// `extract` is the deterministic generator (nearest pictures + xBRZ/quantized
/// sprites). An artist — or the owner's AI experiment after `quantize` — replaces
/// PNG files by hand; `freeze` is the acceptance step that records their SHA-256 in
/// `meta/sources.sha256`, so `check` and `encode` see the new sources instead of a
/// "frozen source changed" failure. It never writes a PNG and never deletes one.
///
/// The ×4 reproducibility replay (`check` / `tests/reproduce.rs`) still re-derives
/// the **deterministic** bank: an AI-replaced ×4 source is by definition not
/// reproducible by `extract`, and the acceptance note must say so.
pub fn freeze(bank: &ArtBank, scales: &[u32]) -> Result<FreezeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let mut summary = FreezeSummary::default();
    let mut freeze = Vec::new();
    let prefixes: Vec<String> = scales
        .iter()
        .map(|scale| format!("sources_x{scale}/"))
        .collect();

    // Entries of scales this run does not freeze are preserved: accepting a ×2
    // edit must not silently drop the ×4 half of the freeze list.
    if let Ok(existing) = read_freeze(bank) {
        freeze.extend(
            existing
                .into_iter()
                .filter(|(path, _)| !prefixes.iter().any(|prefix| path.starts_with(prefix))),
        );
    }

    for &scale in scales {
        anyhow::ensure!(
            SCALES.contains(&scale),
            "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
        );

        let directory = bank.sources(scale);
        anyhow::ensure!(
            directory.is_dir(),
            "{} does not exist: run `extract` (or copy the sources) first",
            directory.display()
        );

        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
            .with_context(|| format!("cannot list {}", directory.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("cannot list {}", directory.display()))?;
        paths.sort();

        let mut classes: BTreeMap<AssetClass, ClassTotals> = BTreeMap::new();
        let mut files = 0;
        let mut bytes = 0_u64;

        for path in paths {
            if !path.is_file()
                || !path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
            {
                continue;
            }

            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .with_context(|| format!("non-UTF-8 bank file name: {}", path.display()))?
                .to_string();
            let tag = file_name
                .strip_suffix(".png")
                .with_context(|| format!("{} is not a `.png`", file_name))?;
            let class = AssetClass::of_tag(tag)
                .with_context(|| format!("`{tag}` is not an art-bank tag"))?;
            let size = std::fs::metadata(&path)
                .with_context(|| format!("cannot stat {}", path.display()))?
                .len();
            let totals = classes.entry(class).or_default();

            totals.tags += 1;
            totals.bytes += size;
            files += 1;
            bytes += size;
            freeze.push((format!("sources_x{scale}/{file_name}"), file_sha256(&path)?));
        }

        anyhow::ensure!(files > 0, "{} has no PNG sources", directory.display());

        summary.scales.push(ScaleSummary {
            scale,
            classes,
            files,
            bytes,
        });
        summary.bytes += bytes;
    }

    freeze.sort();
    summary.entries = freeze.len();
    write_freeze(bank, &freeze)?;

    Ok(summary)
}

/// Extracts one scale into `directory`; returns its totals and freeze entries.
///
/// The entries are relative to the bank (`sources_x<S>/<tag>.png`), exactly the
/// lines `meta/sources.sha256` carries — which is also what makes the ×4 replay
/// comparable to the freeze list.
fn extract_scale(
    data: &GameData,
    directory: &Path,
    scale: u32,
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
    ui_mode: UiMode,
    ai: Option<&AiSource>,
) -> Result<(ScaleSummary, Vec<(String, String)>)> {
    anyhow::ensure!(
        SCALES.contains(&scale),
        "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
    );

    remove_stale_pngs(directory)?;

    let mut freeze = Vec::new();
    let (classes, files, bytes) = {
        let mut sink = BankSink::new(directory.to_path_buf(), &mut freeze);
        tiles::extract(data, scale, tile_mode, &mut sink)?;
        sprites::extract_with_mode(data, scale, sprite_mode, &mut sink)?;
        chrome::extract(data, scale, ui_mode, ai, &mut sink)?;
        chrome::extract_ui(scale, &mut sink)?;
        fonts::extract(scale, &mut sink)?;

        (std::mem::take(&mut sink.classes), sink.files, sink.bytes)
    };

    Ok((
        ScaleSummary {
            scale,
            classes,
            files,
            bytes,
        },
        freeze,
    ))
}

/// Outcome of replaying the extraction of one scale against the freeze list.
///
/// The replay is the reproducibility gate of the ×4 bank: a fresh nearest extract
/// of the original data has to produce the exact bytes `meta/sources.sha256`
/// recorded. It needs `origins/max-original/` (which CI does not have), so it runs locally
/// and in any job that mounts the licensed copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReproduceSummary {
    /// Presentation scale replayed.
    pub scale: u32,
    /// Directory the replay was written to (`target/art-bank-reproduce/sources_xN`).
    pub directory: std::path::PathBuf,
    /// PNG files re-extracted.
    pub files: usize,
    /// Files whose SHA-256 matches the freeze list.
    pub matched: usize,
    /// Files whose bytes differ from the freeze list.
    pub mismatched: Vec<String>,
    /// Freeze-list entries the replay did not produce.
    pub missing: Vec<String>,
    /// Replayed files the freeze list does not name.
    pub extra: Vec<String>,
}

impl ReproduceSummary {
    /// Every replayed file matches the freeze list, and the sets are equal.
    pub fn passed(&self) -> bool {
        self.files > 0
            && self.files == self.matched
            && self.mismatched.is_empty()
            && self.missing.is_empty()
            && self.extra.is_empty()
    }
}

/// Replays `extract --scales <scale>` into `target/art-bank-reproduce` and compares
/// every PNG's SHA-256 with the frozen `meta/sources.sha256`.
///
/// The bank itself is not touched: the replay writes under `target/` (ignored) and
/// nothing is frozen again. A mismatch means the encoder/toolchain drifted (the
/// coder version is pinned by `Cargo.lock`, so this is the detector of a real
/// change in the nearest upscale or in the PNG writer).
pub fn reproduce(bank: &ArtBank, scale: u32) -> Result<ReproduceSummary> {
    anyhow::ensure!(
        SCALES.contains(&scale),
        "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
    );

    let freeze = read_freeze(bank)?;
    let data = GameData::open(bank.root())?;
    let directory = bank.reproduce_dir().join(format!("sources_x{scale}"));
    let ui_mode = recipe_ui_mode(bank);
    let ai = open_ai(bank, ui_mode)?;
    let (summary, replay) = extract_scale(
        &data,
        &directory,
        scale,
        recipe_tile_mode(bank),
        recipe_sprite_mode(bank),
        ui_mode,
        ai.as_ref(),
    )?;
    let prefix = format!("sources_x{scale}/");
    let frozen: BTreeMap<&str, &str> = freeze
        .iter()
        .filter(|(path, _)| path.starts_with(&prefix))
        .map(|(path, hash)| (path.as_str(), hash.as_str()))
        .collect();

    let mut replayed = BTreeSet::new();
    let mut result = ReproduceSummary {
        scale,
        directory,
        files: replay.len(),
        ..ReproduceSummary::default()
    };

    for (path, hash) in &replay {
        replayed.insert(path.as_str());

        match frozen.get(path.as_str()) {
            Some(expected) if *expected == hash.as_str() => result.matched += 1,
            Some(_) => result.mismatched.push(path.clone()),
            None => result.extra.push(path.clone()),
        }
    }

    for path in frozen.keys() {
        if !replayed.contains(*path) {
            result.missing.push((*path).to_string());
        }
    }

    debug_assert_eq!(summary.files, result.files);

    Ok(result)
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
    /// The sprite scaler of this phase (`identity` after the Phase 1 rollback).
    sprite_scaler: &'static str,
    /// How unit body frames are produced (`identity` | `xbrz`).
    sprite_mode: &'static str,
    /// The quantizer used to put an xBRZ/AI picture back into the index domain.
    quantizer: &'static str,
    /// The terrain-tile pipeline of this phase (`xbrz-locked` by default).
    tile_mode: &'static str,
    /// The tile scaler (xBRZ / nearest) and its context.
    tile_scaler: &'static str,
    /// The tile quantizer (nearest over the `.WRL` map palette).
    tile_quantizer: &'static str,
    /// The tile seam contract (outer band locked to the source edge).
    tile_seams: &'static str,
    /// How the interface pictures are produced (see [`crate::hybrid::UiMode`]).
    chrome: &'static str,
    /// The interface pipeline of the bank (`xbrz` | `hybrid`).
    ui_mode: &'static str,
    /// `true` when the large interface pictures are the accepted AI render.
    ui_large_ai: bool,
    /// Source area at or above which a `SimpleImage` is a large picture.
    ui_large_min_area_px2: u32,
    /// The frozen split of the interface class.
    ui_split: RecipeSplit,
    /// The hybrid provenance and the frozen name list (`Some` in hybrid mode).
    ui_hybrid: Option<RecipeHybrid>,
    /// Model used for the upscale (`None`: no trained network in the bank).
    model: Option<&'static str>,
    /// SHA-256 of the model weights (`None` for a deterministic-only bank).
    weights_sha256: Option<String>,
    /// Owner acceptance date (`None` until the owner accepts the phase).
    acceptance: Option<String>,
    scales: Vec<u32>,
    classes: Vec<RecipeClass>,
    encode: RecipeEncode,
}

/// The interface split recorded in the recipe (counts only: the name list lives in
/// [`RecipeHybrid`], so the xBRZ bank does not carry a list of pictures it does not
/// treat specially).
#[derive(Debug, Clone, Serialize)]
struct RecipeSplit {
    pictures: usize,
    large: usize,
    small: usize,
    large_big_images: usize,
    large_simple_images: usize,
}

/// The hybrid provenance: the accepted AI artifact and the frozen picture list.
#[derive(Debug, Clone, Serialize)]
struct RecipeHybrid {
    rule: &'static str,
    large_x4: &'static str,
    large_x2: &'static str,
    small: &'static str,
    ai_source: &'static str,
    model: &'static str,
    model_weights_sha256: &'static str,
    accepted: &'static str,
    large_names: Vec<String>,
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
fn write_recipe(
    bank: &ArtBank,
    summary: &ExtractSummary,
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
) -> Result<()> {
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

    let hybrid = summary.ui_mode == UiMode::Hybrid;
    let split = &summary.ui_split;
    let recipe = Recipe {
        version: 5,
        phase: 5,
        generator: format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        method: if hybrid {
            "xbrz+quantize+seam-lock (terrain tiles), xbrz+index-quantization (unit \
             sprites), hybrid interface pictures (large: accepted external-AI x4 + nearest \
             2:1 decimation for x2; small: xbrz+own-palette quantization), nearest \
             (shadows, fonts, procedural UI box prototypes)"
        } else {
            "xbrz+quantize+seam-lock (terrain tiles), xbrz+index-quantization (unit \
             sprites), xbrz+own-palette quantization (every MAX.RES interface picture), \
             nearest (shadows, fonts, procedural UI box prototypes)"
        },
        note: if hybrid {
            "Phase 5: owner decision 2026-12-01 — the interface class is hybrid. Large \
             pictures (every BigImage plus every SimpleImage with a source area of at \
             least 6400 px2: 81 of 536) are the accepted `realesrgan-x4plus` x4 render \
             quantized to the picture's own palette with the exact nearest source alpha \
             (the `quantize-ui` artifact in target/ai-ui/quantized/sources_x4); their x2 \
             source is that x4 picture decimated 2:1 by nearest (even texels), which keeps \
             every palette entry and the exact silhouette. The remaining 455 small \
             pictures keep the deterministic xBRZ pipeline. Terrain tiles, unit sprites, \
             shadows, fonts and the procedural ui_* prototypes are unchanged from Phase 4. \
             The accepted AI artifact is an INPUT of the reproduction, exactly like \
             origins/max-original: `extract --ui-mode hybrid` re-assembles the bank from both, and \
             check/reproduce x4 replay the same assembly."
        } else {
            "Phase 4: owner decision — unit body frames are xBRZ 1.8 (preview, then \
             nearest index of the source frame's own set, exact nearest coverage), the \
             default of the accepted bank; `--sprite-mode identity` keeps the exact xS \
             nearest reference available. Every MAX.RES interface picture — FRAMEPIC, \
             PANELTOP/PANELBTM, 497 SimpleImage buttons/fields/lists and 39 BigImage \
             menu/dialog backgrounds — is the identity RGBA picture upscaled by xBRZ, \
             quantized to the picture's own palette (own palette for a BigImage, the \
             FRAMEPIC window palette for a SimpleImage; tie -> lower index) with the \
             exact nearest coverage (transparent index = A 0). Terrain tiles keep the \
             Phase 2 xbrz-locked pipeline; shadows, fonts and the procedural ui_* \
             prototypes remain the exact xS nearest upscale. No model, no AI."
        },
        sprite_scaler: sprite_mode.scaler(),
        sprite_mode: sprite_mode.name(),
        quantizer: "nearest over the source frame's index set measured in the FRAMEPIC \
                    system palette (slots 0..64/160..256, 6-bit DAC), tie-break: lower index",
        tile_mode: tile_mode.name(),
        tile_scaler: tile_mode.scaler(),
        tile_quantizer: "nearest over the .WRL map palette, tie-break: lower palette index",
        tile_seams: "outer 2 output texels of every tile edge locked to the source edge",
        chrome: summary.ui_mode.description(),
        ui_mode: summary.ui_mode.name(),
        ui_large_ai: hybrid,
        ui_large_min_area_px2: hybrid::LARGE_MIN_AREA_PX2,
        ui_split: RecipeSplit {
            pictures: split.pictures,
            large: split.large,
            small: split.small,
            large_big_images: split.large_big_images,
            large_simple_images: split.large_simple_images,
        },
        ui_hybrid: hybrid.then(|| RecipeHybrid {
            rule: "large = every BigImage + every SimpleImage with a source area >= 6400 px2; \
                   small = the rest",
            large_x4: "accepted AI x4 quantized to the picture's own palette, tie-break: \
                       lower index; coverage = exact nearest source alpha, transparent index \
                       = A 0",
            large_x2: "the AI x4 decimated 2:1 by nearest (even texels): same palette entries, \
                       same exact coverage",
            small: "identity -> xBRZ xS -> own-palette quantization; coverage = exact nearest",
            ai_source: hybrid::AI_DIR,
            model: hybrid::AI_MODEL,
            model_weights_sha256: hybrid::AI_WEIGHTS_SHA256,
            accepted: hybrid::AI_ACCEPTED,
            large_names: split.large_names.clone(),
        }),
        model: hybrid.then_some(hybrid::AI_MODEL),
        weights_sha256: hybrid.then(|| hybrid::AI_WEIGHTS_SHA256.to_string()),
        acceptance: None,
        scales: summary.scales.iter().map(|scale| scale.scale).collect(),
        classes,
        encode: RecipeEncode {
            index_domain_primary: "rgba8+zstd (unit sprites x2/x4); uastc (shadows, fonts)",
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

/// The interface block of `meta/recipe.json`, as the replay and the split gate read
/// it back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiRecipe {
    /// The pipeline the bank was assembled with (`xbrz` when absent).
    pub mode: UiMode,
    /// The recorded area threshold, if the recipe carries one.
    pub large_min_area_px2: Option<u32>,
    /// The recorded split, if the recipe carries one.
    pub split: Option<Split>,
}

/// Reads the interface block of the last `extract` (`meta/recipe.json`).
pub fn recipe_ui(bank: &ArtBank) -> UiRecipe {
    /// The counts and the name list of the hybrid block.
    #[derive(serde::Deserialize)]
    struct RecipeSplitFile {
        pictures: usize,
        large: usize,
        small: usize,
        large_big_images: usize,
        large_simple_images: usize,
    }

    #[derive(serde::Deserialize)]
    struct RecipeHybridFile {
        #[serde(default)]
        large_names: Vec<String>,
    }

    #[derive(serde::Deserialize)]
    struct RecipeFile {
        #[serde(default)]
        ui_mode: Option<String>,
        #[serde(default)]
        ui_large_min_area_px2: Option<u32>,
        #[serde(default)]
        ui_split: Option<RecipeSplitFile>,
        #[serde(default)]
        ui_hybrid: Option<RecipeHybridFile>,
    }

    let Ok(text) = std::fs::read_to_string(bank.meta().join(RECIPE_FILE)) else {
        return UiRecipe::default();
    };
    let Ok(recipe) = serde_json::from_str::<RecipeFile>(&text) else {
        return UiRecipe::default();
    };

    UiRecipe {
        mode: recipe
            .ui_mode
            .and_then(|name| UiMode::parse(&name).ok())
            .unwrap_or_default(),
        large_min_area_px2: recipe.ui_large_min_area_px2,
        split: recipe.ui_split.map(|split| Split {
            pictures: split.pictures,
            large: split.large,
            small: split.small,
            large_big_images: split.large_big_images,
            large_simple_images: split.large_simple_images,
            large_names: recipe
                .ui_hybrid
                .map(|hybrid| hybrid.large_names)
                .unwrap_or_default(),
        }),
    }
}

/// The interface mode recorded by the last `extract` (`meta/recipe.json`).
///
/// The reproducibility replay (`check` / `tests/reproduce.rs`) must re-derive the
/// bank with the **same** mode; an older recipe without the field is the xBRZ bank.
pub fn recipe_ui_mode(bank: &ArtBank) -> UiMode {
    recipe_ui(bank).mode
}

/// The tile mode recorded by the last `extract` (`meta/recipe.json`).
///
/// The reproducibility replay (`check` / `tests/reproduce.rs`) must re-derive the
/// bank with the **same** mode; an older recipe without the field falls back to
/// the production default.
pub fn recipe_tile_mode(bank: &ArtBank) -> TileMode {
    /// The two recipe fields the replay needs.
    #[derive(serde::Deserialize)]
    struct RecipeMode {
        #[serde(default)]
        tile_mode: Option<String>,
    }

    std::fs::read_to_string(bank.meta().join(RECIPE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<RecipeMode>(&text).ok())
        .and_then(|recipe| recipe.tile_mode)
        .and_then(|name| TileMode::parse(&name).ok())
        .unwrap_or_default()
}

/// The sprite mode recorded by the last `extract` (`meta/recipe.json`).
///
/// An older recipe without the field is the Phase 1 xBRZ bank; a fresh identity
/// extract rewrites it. The replay must derive the same bytes as the frozen bank.
pub fn recipe_sprite_mode(bank: &ArtBank) -> SpriteMode {
    #[derive(serde::Deserialize)]
    struct RecipeMode {
        #[serde(default)]
        sprite_mode: Option<String>,
    }

    std::fs::read_to_string(bank.meta().join(RECIPE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<RecipeMode>(&text).ok())
        .and_then(|recipe| recipe.sprite_mode)
        .and_then(|name| SpriteMode::parse(&name).ok())
        .unwrap_or(SpriteMode::Xbrz)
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
