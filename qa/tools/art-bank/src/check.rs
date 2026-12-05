//! The `check` driver: is the encoded bank still the identity?
//!
//! `check` re-derives the identity assets from the original game data and compares
//! them with **two** things:
//!
//! 1. the PNG on disk — gate **A** ("the bank is the re-derived `×S` source":
//!    xBRZ + own palette + seam lock for tiles, xBRZ + own palette for interface
//!    pictures, exact nearest for unit body frames/shadows/fonts). This is
//!    byte-exact for every class and needs no transport;
//! 2. the `.ktx2` decoded through the R1 loader — gate **B** ("the transport
//!    preserves what the class needs"), split into the gates of the art plan:
//!    * **G1 silhouette without drift** — the coverage channel `A` of every
//!      index-domain asset (sprite, shadow, font) must equal the source exactly;
//!    * **G2 palette indices ⊆ source** — every decoded `R` of a sprite index map
//!      must be an index the **original** frame already used, so a team slot can
//!      never appear out of nowhere;
//!    * **G2''' palette-cycle groups** — the share of the frame's smoke (`17..31`)
//!      and light (`9..16`) texels must stay in the source's cycle groups, and no
//!      cycle group may receive a large multiple of its own source share. G2
//!      alone could not see the "blue smoke" defect: the collapsed index 9 *is*
//!      in the frame's index set (a few body lights), so containment held while
//!      the whole smoke moved into the light range. The share bound catches the
//!      sibling defect where colour ties moved the static body into a cycle range
//!      (`analysis/glow-clan-landing.md` §1);
//!    * **G2' lossless transport** — a unit sprite (RGBA8 + zstd) must decode
//!      bit-for-bit; the UASTC drift that motivated variant b is a failure here;
//!    * shadow masks (a level, not an index) and font coverage must match `R`/`A`
//!      exactly.
//!
//! The picture classes (tiles, chrome, UI) are ETC1S by design and are therefore
//! reported rather than gated; `--strict` turns their difference into a failure
//! too, for a bank that must be lossless end to end.
//!
//! Besides the gates, `check` builds the accounting `HdPresenter::stats` reports at
//! run time (`max_app::hd::HdStats`): how many tags of each class a match would
//! substitute and how many bytes the decoded layers keep resident. The numbers are
//! built the presenter's way — tiles of **one** map (a match loads one), every
//! sprite/shadow bank (the client loads all of them), chrome and fonts — so the
//! VRAM quota gate (105 MiB at `S = 2`, 420 MiB at `S = 4`) is checked on the same
//! quantity `HdPresenter::load` produces.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use max_app::hd::{vram_quota, HdStats};
use max_assets::remaster::{RemasterCache, RemasterManifest, RemasterTexture, MANIFEST_FILE};
use max_render::hd_ui::ui_cache_budget;
use max_render::render_scale::RenderScale;

use crate::bank::{
    gap_of_tag, gap_policy_of_pattern, scale_of_tag, transport_is_lossless, ArtBank, Asset,
    AssetClass, AssetSink, SCALES,
};
use crate::data::GameData;
use crate::hybrid::{self, AiSource, Split, UiMode};
use crate::scale::PreviewPalette;
use crate::tile_scale::{mask_contains, seam_report, MapPalette, SeamReport, SeamSource};
use crate::{chrome, extract, fonts, png, sprites, tiles};

/// An allowlisted gap as recorded in `remaster-manifest.json`.
///
/// Only the `gaps` section of the manifest is decoded here: the assets are read by
/// the R1 loader, the gap policy is the bank's own.
#[derive(Debug, Clone, serde::Deserialize)]
struct ManifestGaps {
    #[serde(default)]
    gaps: Vec<remaster_encode::manifest::Gap>,
}

/// What the transport must preserve for a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// `R` and `A` both exact (shadow mask: the level is the payload).
    Payload,
    /// `A` exact, `R` inside the source's index set (sprite index map).
    IndexMap,
    /// `A` exact (font ink coverage).
    Coverage,
    /// Any RGBA difference is a loss (picture classes: reported, `--strict` gates).
    Picture,
    /// Opaque pre-baked terrain: source colours ⊆ map palette, decoded `A` exact,
    /// decoded RGB reported (ETC1S is the planned transport).
    Tile,
}

impl Channel {
    /// The contract of a class.
    pub const fn of(class: AssetClass) -> Self {
        match class {
            AssetClass::UnitSprite => Self::IndexMap,
            AssetClass::UnitShadow => Self::Payload,
            AssetClass::Font => Self::Coverage,
            AssetClass::TerrainTile => Self::Tile,
            AssetClass::Chrome | AssetClass::UiSlot => Self::Picture,
        }
    }
}

/// Comparison result of one class at one scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClassCheck {
    /// Assets of the class seen in the extraction.
    pub tags: usize,
    /// Assets of the class an allowlisted gap deliberately leaves out.
    pub gaps: usize,
    /// PNG missing on disk, or tag not resolvable through the loader.
    pub missing: usize,
    /// Decoded texture size differs from the source.
    pub size_mismatch: usize,
    /// The PNG on disk is not the `×S` identity of the source (gate A).
    pub identity_mismatch: usize,
    /// Texels whose coverage (`A`) differs (gate G1).
    pub coverage_mismatch: usize,
    /// Texels whose payload (`R`) differs.
    pub payload_mismatch: usize,
    /// Texels whose decoded `R` is outside the source's index set (gate G2).
    pub index_escapes: usize,
    /// Palette-cycle groups of one frame whose bank distribution does not match
    /// the source (gate G2'''): a factory smoke group collapsed into the light slots.
    pub cycle_escapes: u64,
    /// Source tile texels whose RGB is outside the `.WRL` map palette (gate G2 of
    /// the tile class). Counted on the PNG, not on the lossy ETC1S payload.
    pub palette_escapes: u64,
    /// Source tile texels whose alpha is not `255` (the tile silhouette is
    /// rectangular and opaque by contract).
    pub alpha_escapes: u64,
    /// On a lossless-transport tag: texels whose decoded RGBA differs from the
    /// PNG at all. Must be `0` — the zstd/RGBA path is bit-exact.
    pub lossless_mismatch: usize,
    /// Texels compared.
    pub texels: usize,
    /// Texels byte-identical in all four channels.
    pub exact_texels: usize,
    /// Largest absolute channel difference seen.
    pub max_delta: u8,
    /// Bytes the presenter keeps resident for this class.
    pub decoded_bytes: u64,
}

impl ClassCheck {
    /// Share of texels that survived the transport byte for byte (`0..=1`).
    pub fn exact_fraction(&self) -> f64 {
        if self.texels == 0 {
            1.0
        } else {
            self.exact_texels as f64 / self.texels as f64
        }
    }

    /// Decoded megabytes.
    pub fn decoded_mib(&self) -> f64 {
        self.decoded_bytes as f64 / (1024.0 * 1024.0)
    }
}

/// Result of one presentation scale.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScaleCheck {
    /// Presentation scale.
    pub scale: u32,
    /// Per-class comparison.
    pub classes: BTreeMap<AssetClass, ClassCheck>,
    /// Accounting of a worst-case match (one map + every sprite + chrome + fonts).
    pub stats: HdStats,
    /// The map used for [`Self::stats`] (the one with the most tiles).
    pub heaviest_world: Option<String>,
    /// Accounting if every map of the bank were resident at once (the whole bank).
    pub bank_stats: HdStats,
    /// Tiles and decoded bytes per planet.
    pub tiles_per_world: BTreeMap<String, (usize, u64)>,
    /// Allowlisted gaps of the scale: manifest wildcard -> tags skipped.
    pub gaps: BTreeMap<String, usize>,
    /// Seam report of the bank at this scale (all adjacent tile pairs).
    pub seams: Option<SeamReport>,
    /// Human-readable gate failures of this scale.
    pub failures: Vec<String>,
}

impl ScaleCheck {
    /// The render scale of this entry.
    pub fn render_scale(&self) -> RenderScale {
        RenderScale::from_scale(self.scale).unwrap_or(RenderScale::Hd2)
    }
}

/// Result of a `check` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckSummary {
    /// One entry per checked scale.
    pub scales: Vec<ScaleCheck>,
    /// Global gate failures (freeze list, manifest completeness).
    pub failures: Vec<String>,
    /// SHA-256 of the manifest, if it was read.
    pub manifest_sha256: Option<String>,
    /// Manifest tags.
    pub manifest_tags: usize,
    /// Manifest file size in bytes (the whole-bank manifest is large: it records
    /// the source and both codec hashes of every tag, ~850 bytes per tag).
    pub manifest_bytes: u64,
    /// Freeze-list entries verified.
    pub freeze_entries: usize,
    /// Allowlisted gaps exactly as the manifest declares them.
    pub declared_gaps: Vec<remaster_encode::manifest::Gap>,
    /// The gap policy holds: the manifest declares exactly the skipped tags.
    pub gaps_ok: bool,
    /// System-palette slots (0..64, 160..256) where the quantizer's preview
    /// palette differs from `FRAMEPIC` (gate G2'''; the `COLOR.PAL` placeholder).
    pub palette_mismatches: usize,
    /// Replay of `extract --scales 4` against the freeze list (the reproducibility
    /// gate). `None` only when the check aborted before the replay.
    pub reproduce: Option<extract::ReproduceSummary>,
    /// The interface pipeline of the bank (`xbrz` | `hybrid`), from the recipe.
    pub ui_mode: UiMode,
    /// The interface split re-derived from the data (the frozen 81/455 list).
    pub ui_split: Split,
}

impl CheckSummary {
    /// Every hard gate passed.
    pub fn passed(&self) -> bool {
        self.failures.is_empty() && self.scales.iter().all(|scale| scale.failures.is_empty())
    }

    /// Every failure, global ones first.
    pub fn all_failures(&self) -> Vec<String> {
        let mut failures = self.failures.clone();

        for scale in &self.scales {
            failures.extend(scale.failures.iter().cloned());
        }

        failures
    }
}

/// Runs the gates on the bank at `scales`.
pub fn run(bank: &ArtBank, scales: &[u32], strict: bool) -> Result<CheckSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let manifest_path = bank.remaster().join(MANIFEST_FILE);
    let manifest = RemasterManifest::load(&manifest_path).with_context(|| {
        format!(
            "cannot read {} (run `encode` first)",
            manifest_path.display()
        )
    })?;
    let manifest_bytes = std::fs::read(&manifest_path)
        .with_context(|| format!("cannot read {}", manifest_path.display()))?;

    let mut summary = CheckSummary {
        manifest_sha256: Some(remaster_encode::hash::sha256_hex(&manifest_bytes)),
        manifest_tags: manifest.assets.len(),
        manifest_bytes: manifest_bytes.len() as u64,
        gaps_ok: true,
        ..CheckSummary::default()
    };

    let declared_gaps: Vec<remaster_encode::manifest::Gap> =
        serde_json::from_slice::<ManifestGaps>(&manifest_bytes)
            .context("cannot read the `gaps` section of the manifest")?
            .gaps;

    verify_freeze(bank, &mut summary)?;

    let cache = RemasterCache::with_manifest(bank.remaster(), manifest.clone());
    let palettes = Palettes::load(&data)?;
    let tile_mode = extract::recipe_tile_mode(bank);
    let sprite_mode = extract::recipe_sprite_mode(bank);
    let ui_recipe = extract::recipe_ui(bank);
    let ui_mode = ui_recipe.mode;
    let ai = if ui_mode == UiMode::Hybrid {
        Some(AiSource::open(bank.root())?)
    } else {
        None
    };
    let ui_split = hybrid::split(&chrome::pictures(&data)?);

    summary.ui_mode = ui_mode;
    summary.ui_split = ui_split.clone();
    verify_ui_split(&mut summary, ui_mode, &ui_recipe, &ui_split);

    // Gate G2''' provenance: the sprite quantizer must measure the game's system
    // palette, not the `COLOR.PAL` placeholder. A bank rebuilt with the placeholder
    // is self-consistent (every PNG equals its own re-derivation), so only this
    // comparison against `FRAMEPIC` can catch the "blue smoke" regression.
    let preview = data.preview_palette()?;
    summary.palette_mismatches = verify_preview_palette(&data, &preview)?;

    if summary.palette_mismatches > 0 {
        summary.failures.push(format!(
            "the quantizer's preview palette differs from FRAMEPIC in {} slot(s) \
             (COLOR.PAL's magenta placeholder collapses the smoke/light indices)",
            summary.palette_mismatches
        ));
    }

    for &scale in scales {
        let mut sink =
            CheckSink::with_palettes(bank, &cache, Some(&palettes), Some(&preview), scale, strict);
        tiles::extract(&data, scale, tile_mode, &mut sink)?;
        sprites::extract_with_mode(&data, scale, sprite_mode, &mut sink)?;
        chrome::extract(&data, scale, ui_mode, ai.as_ref(), &mut sink)?;
        chrome::extract_ui(scale, &mut sink)?;
        fonts::extract(scale, &mut sink)?;

        let mut scale_check = sink.finish(scale, &manifest);

        // Gate G3 — the seam report of the bank as it is on disk. The report
        // needs the real map adjacency and the `.WRL` palettes, so it is not part
        // of the asset sink; a bank source with a hand-edited tile edge is caught
        // here even when the file was frozen.
        match seam_report(&data, scale, SeamSource::Bank(bank)) {
            Ok(report) => {
                if !report.passed() {
                    scale_check.failures.push(format!(
                        "seam drift: {} of {} adjacent tile pairs deviate ({} rows, max delta {}; \
                         {} relation breaks)",
                        report.drift_pairs,
                        report.pairs,
                        report.drift_rows,
                        report.max_delta,
                        report.relation_pairs
                    ));

                    for pair in &report.examples {
                        scale_check
                            .failures
                            .push(format!("seam pair {} deviates", pair.label()));
                    }
                }

                scale_check.seams = Some(report);
            }
            Err(error) => scale_check
                .failures
                .push(format!("seam report failed: {error:#}")),
        }

        summary.scales.push(scale_check);
    }

    summary.gaps_ok = validate_gaps(&mut summary, &declared_gaps, scales);
    summary.declared_gaps = declared_gaps;

    // The reproducibility gate of the ×4 bank: a fresh nearest extract has to
    // reproduce the frozen bytes exactly. It needs `origins/max-original/`, which CI does
    // not have; locally (and in any job with the licensed data) it runs every time.
    let reproduce = extract::reproduce(bank, 4)?;

    if !reproduce.passed() {
        summary.failures.push(format!(
            "reproduce x4: {}/{} files match the freeze list ({} differ, {} missing, {} extra)",
            reproduce.matched,
            reproduce.files,
            reproduce.mismatched.len(),
            reproduce.missing.len(),
            reproduce.extra.len()
        ));
    }

    summary.reproduce = Some(reproduce);

    Ok(summary)
}

/// Map palette of one planet: the colour bit mask and the palette-cycle flag of
/// every tile (water uses slots 96–127).
struct WorldPalette {
    mask: Vec<u8>,
    animated: Vec<bool>,
}

/// Map palettes of the 24 planets, with the 2 MiB colour bit mask of each.
///
/// The tile palette gate scans every texel of every tile PNG; the mask turns the
/// containment test into one bit lookup instead of a 256-entry search.
struct Palettes {
    by_world: BTreeMap<String, WorldPalette>,
}

/// How many more bank texels than `source × scale²` are still considered normal.
///
/// xBRZ blends body colours on the silhouette border, so a group can legitimately
/// receive some blend texels. The measured "glowing building" defect was ×9.6…×40
/// (`glow-clan-landing.md` §1.2): a large share of the static body moved into one
/// cycle group, which the per-group share bound catches while blends stay inside
/// this tolerance.
const CYCLE_GROUP_BANK_TOLERANCE: u64 = 6;

/// The sink that checks every extracted identity asset against the bank and the
/// encoder output.
struct CheckSink<'a> {
    bank: &'a ArtBank,
    cache: &'a RemasterCache,
    palettes: Option<&'a Palettes>,
    /// The quantizer's preview palette (the game's system palette) — the tie
    /// reference of gate G2'''.
    preview: Option<&'a PreviewPalette>,
    scale: u32,
    strict: bool,
    classes: BTreeMap<AssetClass, ClassCheck>,
    tiles_per_world: BTreeMap<String, (usize, u64)>,
    hd_sprites: usize,
    hd_shadows: usize,
    hd_chrome: usize,
    hd_ui: usize,
    hd_fonts: usize,
    sprites_bytes: u64,
    chrome_bytes: u64,
    ui_bytes: u64,
    fonts_bytes: u64,
    tags: BTreeSet<String>,
    gaps: BTreeMap<String, usize>,
    failures: Vec<String>,
}

// The `check` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::check::*` paths are
// unchanged.
mod gates;
mod sink;
mod tags;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::tags::tile_id_of_terrain_tag;
pub use self::tags::world_of_terrain_tag;

// Private helpers kept in the module scope of `run`, the sink and the unit tests.
use self::gates::group_ties_in_other_cycles;
use self::gates::validate_gaps;
use self::gates::verify_freeze;
use self::gates::verify_preview_palette;
use self::gates::verify_ui_split;

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
