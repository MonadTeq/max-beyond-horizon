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

/// Verifies the interface split recorded in the recipe against the data.
///
/// The split rule lives in the tool ([`hybrid::LARGE_MIN_AREA_PX2`]) and the recipe
/// is the frozen record of it. A recipe that names another threshold, another count
/// or another picture list means the bank was assembled with a different rule: the
/// hybrid contract is broken even when every file matches its own hash, because the
/// next `extract`/`reproduce` would reassemble a different set.
fn verify_ui_split(
    summary: &mut CheckSummary,
    ui_mode: UiMode,
    recipe: &extract::UiRecipe,
    split: &Split,
) {
    let Some(recorded) = &recipe.split else {
        if ui_mode == UiMode::Hybrid {
            summary.failures.push(
                "meta/recipe.json records `ui_mode: hybrid` without a `ui_split` block".to_string(),
            );
        }

        return;
    };

    if ui_mode != UiMode::Hybrid {
        return;
    }

    if recipe.large_min_area_px2 != Some(hybrid::LARGE_MIN_AREA_PX2) {
        summary.failures.push(format!(
            "meta/recipe.json records ui_large_min_area_px2 {:?}, the split rule uses {}",
            recipe.large_min_area_px2,
            hybrid::LARGE_MIN_AREA_PX2
        ));
    }

    if (recorded.pictures, recorded.large, recorded.small)
        != (split.pictures, split.large, split.small)
    {
        summary.failures.push(format!(
            "meta/recipe.json records {} pictures ({} large / {} small), the data splits {} \
             ({} / {})",
            recorded.pictures,
            recorded.large,
            recorded.small,
            split.pictures,
            split.large,
            split.small
        ));
    }

    if (recorded.large_big_images, recorded.large_simple_images)
        != (split.large_big_images, split.large_simple_images)
    {
        summary.failures.push(format!(
            "meta/recipe.json records {} BigImage / {} SimpleImage large pictures, the data \
             splits {} / {}",
            recorded.large_big_images,
            recorded.large_simple_images,
            split.large_big_images,
            split.large_simple_images
        ));
    }

    if recorded.large_names != split.large_names {
        let recorded_names: BTreeSet<&str> =
            recorded.large_names.iter().map(String::as_str).collect();
        let data_names: BTreeSet<&str> = split.large_names.iter().map(String::as_str).collect();

        summary.failures.push(format!(
            "meta/recipe.json freezes a different large-picture list ({} name(s) only in the \
             recipe, {} only in the data)",
            recorded_names.difference(&data_names).count(),
            data_names.difference(&recorded_names).count()
        ));
    }
}

/// Verifies the manifest's gap section against the tags the bank skipped.
///
/// The gate is exact: every gap the bank re-derived at a checked scale must be
/// declared with the same tag count and the policy reason, and a declared wildcard
/// must be an allowlisted policy — otherwise a missing tag could hide behind a gap.
fn validate_gaps(
    summary: &mut CheckSummary,
    declared: &[remaster_encode::manifest::Gap],
    scales: &[u32],
) -> bool {
    let mut expected: BTreeMap<String, usize> = BTreeMap::new();

    for scale in &summary.scales {
        for (pattern, tags) in &scale.gaps {
            *expected.entry(pattern.clone()).or_default() += *tags;
        }
    }

    let checked: BTreeSet<u32> = scales.iter().copied().collect();
    let mut declared_by_pattern: BTreeMap<&str, &remaster_encode::manifest::Gap> = BTreeMap::new();
    let mut ok = true;

    for gap in declared {
        declared_by_pattern.insert(gap.pattern.as_str(), gap);

        let Some(policy) = gap_policy_of_pattern(&gap.pattern) else {
            summary.failures.push(format!(
                "manifest declares an unallowlisted gap: {}",
                gap.pattern
            ));
            ok = false;

            continue;
        };

        if scale_of_tag(&gap.pattern) != Some(policy.scale) {
            summary.failures.push(format!(
                "manifest gap `{}` does not name the policy scale x{}",
                gap.pattern, policy.scale
            ));
            ok = false;

            continue;
        }

        if gap.reason != policy.reason {
            summary.failures.push(format!(
                "manifest gap `{}` carries a reason that is not the policy reason",
                gap.pattern
            ));
            ok = false;
        }

        // A scale the check does not cover is not re-derived, so its count cannot
        // be verified against the bank here.
        if !checked.contains(&policy.scale) {
            continue;
        }

        let derived = expected.get(&gap.pattern).copied().unwrap_or(0);

        if gap.tags != derived {
            summary.failures.push(format!(
                "manifest gap `{}` declares {} tags, the bank skipped {derived}",
                gap.pattern, gap.tags
            ));
            ok = false;
        }
    }

    for (pattern, tags) in &expected {
        if !declared_by_pattern.contains_key(pattern.as_str()) {
            summary.failures.push(format!(
                "the manifest does not declare the allowlisted gap `{pattern}` ({tags} tags)"
            ));
            ok = false;
        }
    }

    ok
}

/// Gate G2''' provenance: the quantizer's preview palette must be the system palette
/// the runtime paints with.
///
/// The sprite indices are drawn with `FRAMEPIC`'s palette in slots `0..64` and
/// `160..256` (`World::ApplyPaletteAndTints`, `world.cpp:329-331`; the port's
/// `max_app::assets::system_palette`), with the 6-bit DAC truncation. `COLOR.PAL`
/// carries the placeholder magenta `(53, 1, 63) · 4` in `9..32`, so quantizing by
/// it gave every light and every smoke shade the same RGB; the lower-index
/// tie-break then collapsed the factory smoke onto slot 9 (light blue) or 15 (red).
///
/// Slots `64..160` are replaced by the planet `.WRL` palette at map load and the
/// tool has not chosen a canonical planet for them (a Graphic Programmer decision),
/// so they are not part of the comparison.
fn verify_preview_palette(data: &GameData, preview: &PreviewPalette) -> Result<usize> {
    let framepic = data.big_image("FRAMEPIC")?;
    let mut mismatched = 0;

    for index in (0..256).filter(|index| *index < 64 || *index >= 160) {
        let entry = &framepic.palette[index * 3..index * 3 + 3];
        let expected = [entry[0] & 0xFC, entry[1] & 0xFC, entry[2] & 0xFC];

        if preview.color(index as u8) != expected {
            mismatched += 1;
        }
    }

    Ok(mismatched)
}

/// Verifies `meta/sources.sha256` against the files on disk.
fn verify_freeze(bank: &ArtBank, summary: &mut CheckSummary) -> Result<()> {
    let freeze = extract::read_freeze(bank)?;
    summary.freeze_entries = freeze.len();

    if freeze.is_empty() {
        summary
            .failures
            .push("freeze list is empty (meta/sources.sha256)".to_string());

        return Ok(());
    }

    let mut listed = BTreeSet::new();

    for (relative, expected) in &freeze {
        listed.insert(relative.clone());
        let path = bank.dir().join(relative);

        if !path.is_file() {
            summary
                .failures
                .push(format!("freeze list names a missing file: {relative}"));

            continue;
        }

        let actual = extract::file_sha256(&path)?;

        if actual != *expected {
            summary
                .failures
                .push(format!("frozen source changed: {relative}"));
        }
    }

    // Every PNG of the bank must be frozen: an unfrozen source would enter the
    // encode without the owner ever seeing it in the manifest.
    for scale in SCALES {
        let directory = bank.sources(scale);

        if !directory.is_dir() {
            continue;
        }

        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();

            if !path.is_file() {
                continue;
            }

            let relative = format!(
                "{}/{}",
                directory
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default()
            );

            if !listed.contains(&relative) {
                summary
                    .failures
                    .push(format!("source is not in the freeze list: {relative}"));
            }
        }
    }

    Ok(())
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

impl Palettes {
    fn load(data: &GameData) -> Result<Self> {
        let mut by_world = BTreeMap::new();

        for world in data.worlds() {
            let map = data.wrl(world)?;
            let mask = MapPalette::from_wrl(map.palette()).color_mask();
            let animated = (0..map.tile_count() as usize)
                .map(|tile_id| {
                    map.tiles()
                        .get(tile_id * 4096..tile_id * 4096 + 4096)
                        .is_some_and(|pixels| {
                            pixels
                                .iter()
                                .any(|index| max_render::palette::is_cycled_index(*index))
                        })
                })
                .collect();

            by_world.insert(
                (*world).to_string(),
                WorldPalette { mask, animated },
            );
        }

        Ok(Self { by_world })
    }

    fn get(&self, world: &str) -> Option<&WorldPalette> {
        self.by_world.get(world)
    }
}

/// Whether every source index the frame has in `start..=end` has the same preview
/// colour on a slot of **another palette cycle**.
///
/// The original palette contains identical entries in different cycle groups
/// (`19`, `23` and `25` are all `(15, 15, 15)`); a tie between two cycle
/// candidates moves such a texel to the earlier group, so a group can lose all of
/// its texels without changing the colour. That is harmless and is not a gate
/// failure. A group whose colours are unique among the cycle ranges must stay
/// represented.
///
/// A duplicate on a **static** slot is not an excuse: the quantizer's anchor-class
/// tie-break keeps a static texel static, so a body colour that ties with a cycle
/// slot never moves into the cycle range (`glow-clan-landing.md` §1.2). Excusing
/// that case was the hole the "glowing building" defect slipped through.
fn group_ties_in_other_cycles(
    source_indices: &[bool; 256],
    preview: &PreviewPalette,
    start: u8,
    end: u8,
) -> bool {
    let mut any = false;

    for index in start..=end {
        if !source_indices[usize::from(index)] {
            continue;
        }

        any = true;
        let colour = preview.color(index);
        let duplicated = (0..=u8::MAX).any(|other| {
            !(start..=end).contains(&other)
                && max_render::palette::is_cycled_index(other)
                && preview.color(other) == colour
        });

        if !duplicated {
            return false;
        }
    }

    any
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

impl<'a> CheckSink<'a> {
    #[cfg(test)]
    fn new(bank: &'a ArtBank, cache: &'a RemasterCache, scale: u32, strict: bool) -> Self {
        Self::with_palettes(bank, cache, None, None, scale, strict)
    }

    fn with_palettes(
        bank: &'a ArtBank,
        cache: &'a RemasterCache,
        palettes: Option<&'a Palettes>,
        preview: Option<&'a PreviewPalette>,
        scale: u32,
        strict: bool,
    ) -> Self {
        Self {
            bank,
            cache,
            palettes,
            preview,
            scale,
            strict,
            classes: BTreeMap::new(),
            tiles_per_world: BTreeMap::new(),
            hd_sprites: 0,
            hd_shadows: 0,
            hd_chrome: 0,
            hd_ui: 0,
            hd_fonts: 0,
            sprites_bytes: 0,
            chrome_bytes: 0,
            ui_bytes: 0,
            fonts_bytes: 0,
            tags: BTreeSet::new(),
            gaps: BTreeMap::new(),
            failures: Vec::new(),
        }
    }

    /// Compares one asset and accumulates the accounting.
    fn check(&mut self, asset: &Asset) -> Result<()> {
        let class = asset.class;
        let mut entry = self.classes.get(&class).copied().unwrap_or_default();

        entry.tags += 1;
        self.tags.insert(asset.tag.clone());

        let outcome = self.compare(asset, &mut entry);

        self.classes.insert(class, entry);

        outcome
    }

    /// Gate A + gate B of one asset; `entry` is the running class counter.
    fn compare(&mut self, asset: &Asset, entry: &mut ClassCheck) -> Result<()> {
        let class = asset.class;
        let channel = Channel::of(class);

        // Gate A — the frozen PNG is the ×S nearest upscale of the source.
        let path = self.bank.sources(self.scale).join(asset.file_name());

        match png::read(&path) {
            Err(error) => {
                entry.missing += 1;
                self.failures.push(format!("{}: {error:#}", asset.tag));

                return Ok(());
            }
            Ok((width, height, rgba)) => {
                let identical = (width, height) == (asset.width, asset.height)
                    && png::diff(&rgba, &asset.rgba).is_identical();

                if !identical {
                    entry.identity_mismatch += 1;
                    self.failures.push(format!(
                        "{}: the PNG is not the re-derived x{} source ({}x{} on disk)",
                        asset.tag, self.scale, width, height
                    ));
                }

                // Gate G2 of the tile class — the source PNG uses only map-palette
                // colours and is fully opaque. The check is on the PNG, not on the
                // ETC1S payload: ETC1S is the planned lossy transport and its RGB
                // drift is reported (`texels exact` / `max delta`).
                if class == AssetClass::TerrainTile {
                    if let Some(palettes) = self.palettes {
                        if (width, height) == (asset.width, asset.height) {
                            let world = world_of_terrain_tag(&asset.tag);

                            if let Some(world_palette) = palettes.get(&world) {
                                let mask = &world_palette.mask;
                                let mut palette_escapes = 0_u64;
                                let mut alpha_escapes = 0_u64;

                                for texel in rgba.chunks_exact(4) {
                                    if texel[3] != u8::MAX {
                                        alpha_escapes += 1;
                                    }

                                    if !mask_contains(mask, [texel[0], texel[1], texel[2]]) {
                                        palette_escapes += 1;
                                    }
                                }

                                entry.palette_escapes += palette_escapes;
                                entry.alpha_escapes += alpha_escapes;

                                if palette_escapes > 0 {
                                    self.failures.push(format!(
                                        "{}: {palette_escapes} tile texels are outside the `{world}` map palette",
                                        asset.tag
                                    ));
                                }

                                if alpha_escapes > 0 {
                                    self.failures.push(format!(
                                        "{}: {alpha_escapes} tile texels are not opaque",
                                        asset.tag
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Gate B — the transport preserves what the class needs.
        //
        // An allowlisted gap has no transport at all: the tag must be absent from
        // the manifest so the runtime draws the original sprite, and the payload
        // and VRAM accounting do not apply to it.
        if let Some(policy) = gap_of_tag(&asset.tag) {
            entry.gaps += 1;
            *self.gaps.entry(policy.pattern.to_string()).or_default() += 1;

            if self.cache.resolve(&asset.tag).is_some() {
                self.failures.push(format!(
                    "{}: allowlisted gap is encoded (it must be absent from the manifest)",
                    asset.tag
                ));
            }

            return Ok(());
        }

        let Some(texture) = self.cache.resolve(&asset.tag) else {
            entry.missing += 1;
            self.failures.push(format!(
                "{}: not resolvable through the remaster manifest",
                asset.tag
            ));

            return Ok(());
        };

        if (texture.width(), texture.height()) != (asset.width, asset.height) {
            entry.size_mismatch += 1;
            self.failures.push(format!(
                "{}: decoded {}x{}, source {}x{}",
                asset.tag,
                texture.width(),
                texture.height(),
                asset.width,
                asset.height
            ));

            return Ok(());
        }

        let diff = png::diff(&asset.rgba, texture.pixels());

        entry.texels += diff.texels;
        entry.exact_texels += diff.texels - diff.rgba;
        entry.coverage_mismatch += diff.a;
        entry.payload_mismatch += diff.r;
        entry.max_delta = entry.max_delta.max(diff.max_delta);

        // Variant b: the ×2 index maps are stored as RGBA8 + zstd, so the decoded
        // bytes must not differ at all. This is the gate that UASTC failed (7.2 %
        // of texels drifted on 1514 of 1530 frames in the Phase 0 measurement).
        if transport_is_lossless(&asset.tag) {
            entry.lossless_mismatch += diff.rgba;

            if diff.rgba > 0 {
                self.failures.push(format!(
                    "{}: the lossless transport changed {}/{} texels (max delta {})",
                    asset.tag, diff.rgba, diff.texels, diff.max_delta
                ));
            }
        }

        if let Channel::IndexMap = channel {
            // G2's reference is the **original** frame, not the derived PNG: a
            // quantized map legitimately uses only a subset of the source indices.
            let source_indices = asset
                .origin_indices
                .unwrap_or_else(|| png::index_set(&asset.rgba));
            let escaped = texture
                .pixels()
                .chunks_exact(4)
                .filter(|texel| texel[3] != 0 && !source_indices[usize::from(texel[0])])
                .count();

            entry.index_escapes += escaped;

            if escaped > 0 {
                self.failures.push(format!(
                    "{}: {escaped} texels use a palette index outside the source frame",
                    asset.tag
                ));
            }

            // G2''' — every palette-cycle group of the source frame must stay
            // represented in the bank, the bank must not invent a group the frame
            // does not use, and the **share** of each group must stay near the
            // source's own share.
            //
            // G2 alone let the wrong-preview-palette defect through: the collapsed
            // index 9 is present in the frame's index set (a few body lights), so
            // containment held while the whole factory smoke moved into `9..16`
            // and the smoke groups `17..31` became empty. A group may vanish only
            // when all its source colours are duplicated in another cycle group
            // (the original palette has identical entries, e.g. `23` and `19` are
            // both `(15,15,15)`), which moves a texel between groups without
            // changing the colour.
            //
            // The share bound is the second half of the same gate: the
            // anchor-class tie-break keeps a static body texel static, so a group
            // cannot receive a large multiple of its own source texels either.
            // `glow-clan-landing.md` §1.2: without it the quantizer's colour ties
            // put the whole static body of `POWERSTN`/`LANDPLT` into one cycle
            // group (×9.6…×40 of the source share) — the "glowing building" of the
            // HD frame. The tolerance ([`CYCLE_GROUP_BANK_TOLERANCE`]) leaves room
            // for xBRZ border blends.
            if let Some(source_groups) = asset.origin_cycle_groups {
                let source_indices = asset
                    .origin_indices
                    .unwrap_or_else(|| png::index_set(&asset.rgba));
                let mut bank_groups = [0_u64; crate::scale::SPRITE_CYCLE_RANGES.len()];

                for texel in texture.pixels().chunks_exact(4) {
                    if texel[3] == 0 {
                        continue;
                    }

                    for (group, (start, end)) in
                        crate::scale::SPRITE_CYCLE_RANGES.iter().enumerate()
                    {
                        if (*start..=*end).contains(&texel[0]) {
                            bank_groups[group] += 1;
                        }
                    }
                }

                let scale = u64::from(self.scale);
                let share = scale * scale * CYCLE_GROUP_BANK_TOLERANCE;

                for (group, (start, end)) in crate::scale::SPRITE_CYCLE_RANGES.iter().enumerate() {
                    let source = source_groups[group];
                    let bank = bank_groups[group];

                    let missing = source > 0 && bank == 0;
                    let invented = source == 0 && bank > 0;
                    let tied = missing
                        && match self.preview {
                            None => true,
                            Some(preview) => {
                                group_ties_in_other_cycles(&source_indices, preview, *start, *end)
                            }
                        };

                    if (missing && !tied) || invented {
                        entry.cycle_escapes += 1;
                        self.failures.push(format!(
                            "{}: palette-cycle group {start}..={end} has {bank} bank texels, \
                             the source frame has {source}",
                            asset.tag
                        ));
                    } else if !invented && bank > u64::from(source) * share {
                        entry.cycle_escapes += 1;
                        self.failures.push(format!(
                            "{}: palette-cycle group {start}..={end} has {bank} bank texels, \
                             more than x{CYCLE_GROUP_BANK_TOLERANCE} the source share \
                             ({source} source texels x{scale}² = {} texels)",
                            asset.tag,
                            u64::from(source) * scale * scale
                        ));
                    }
                }
            }
        }

        match channel {
            Channel::Payload => {
                if diff.a != 0 || diff.r != 0 {
                    self.failures.push(format!(
                        "{}: the payload is not exact (A {}/{}, R {}/{})",
                        asset.tag, diff.a, diff.texels, diff.r, diff.texels
                    ));
                }
            }
            Channel::Coverage | Channel::IndexMap => {
                if diff.a != 0 {
                    self.failures.push(format!(
                        "{}: coverage drifted on {}/{} texels",
                        asset.tag, diff.a, diff.texels
                    ));
                }
            }
            Channel::Tile => {
                // The tile silhouette is the rectangle: coverage must stay exact.
                // The RGB drift of ETC1S is the planned lossy transport and is
                // reported in the table (`texels exact` / `max delta`).
                if diff.a != 0 {
                    self.failures.push(format!(
                        "{}: tile coverage drifted on {}/{} texels",
                        asset.tag, diff.a, diff.texels
                    ));
                }
            }
            Channel::Picture => {
                if self.strict && !diff.is_identical() {
                    self.failures.push(format!(
                        "{}: picture class differs on {}/{} texels (max delta {})",
                        asset.tag, diff.rgba, diff.texels, diff.max_delta
                    ));
                }
            }
        }

        self.account(asset, &texture, entry);

        Ok(())
    }

    /// The `HdPresenter::stats` accounting of one resolved texture.
    ///
    /// The byte counts mirror `max_app::hd`: terrain is RGBA8 (`pixels().len()`),
    /// an index map keeps two bytes per texel (`bank_bytes`), chrome is RGBA8 and a
    /// font atlas one coverage byte per texel (`fonts_bytes`). UI skins are not part
    /// of `HdStats` (the screen loads `HdUiSkin` itself), so they only count as tags.
    fn account(&mut self, asset: &Asset, texture: &RemasterTexture, entry: &mut ClassCheck) {
        let texels = u64::from(texture.width()) * u64::from(texture.height());

        match asset.class {
            AssetClass::TerrainTile => {
                let world = world_of_terrain_tag(&asset.tag);
                // A palette-cycle tile keeps one extra index byte per HD texel
                // (the animated index map of `HdTile`), so the VRAM accounting of
                // the HD terrain atlas includes it.
                let animated = tile_id_of_terrain_tag(&asset.tag)
                    .and_then(|tile_id| {
                        self.palettes
                            .and_then(|palettes| palettes.get(&world))
                            .and_then(|palette| palette.animated.get(usize::from(tile_id)))
                    })
                    .copied()
                    .unwrap_or(false);
                let bytes = texels * 4 + if animated { texels } else { 0 };
                let tiles = self.tiles_per_world.entry(world).or_insert((0, 0));

                tiles.0 += 1;
                tiles.1 += bytes;
                entry.decoded_bytes += bytes;
            }
            AssetClass::UnitSprite | AssetClass::UnitShadow => {
                if asset.class == AssetClass::UnitSprite {
                    self.hd_sprites += 1;
                } else {
                    self.hd_shadows += 1;
                }

                self.sprites_bytes += texels * 2;
                entry.decoded_bytes += texels * 2;
            }
            AssetClass::Chrome => {
                entry.decoded_bytes += texels * 4;

                // The three `HdChrome` images are resident for the whole match;
                // every further interface picture is loaded lazily by `HdUiBank`
                // and lives in a bounded cache (the match accounting below adds
                // that budget instead of the whole 537-picture bank).
                let core = chrome::CHROME_IMAGES
                    .iter()
                    .any(|resource| asset.tag == max_assets::remaster::chrome_image_tag(resource, self.scale));

                if core {
                    self.hd_chrome += 1;
                    self.chrome_bytes += texels * 4;
                } else {
                    self.hd_ui += 1;
                    self.ui_bytes += texels * 4;
                }
            }
            AssetClass::UiSlot => {
                entry.decoded_bytes += texels * 4;
            }
            AssetClass::Font => {
                self.hd_fonts += 1;
                self.fonts_bytes += texels;
                entry.decoded_bytes += texels;
            }
        }
    }

    /// Builds the per-scale result and the accounting of a match.
    fn finish(mut self, scale: u32, manifest: &RemasterManifest) -> ScaleCheck {
        // A manifest tag no source backs (a stale encode) and a source the manifest
        // lacks are both fatal: the bank and the remaster root must be one set.
        let scale_tags: BTreeSet<&str> = manifest
            .assets
            .keys()
            .filter(|tag| scale_of_tag(tag) == Some(scale))
            .map(String::as_str)
            .collect();

        for missing in self
            .tags
            .iter()
            .filter(|tag| !scale_tags.contains(tag.as_str()))
        {
            // An allowlisted gap is expected to be absent from the manifest.
            if gap_of_tag(missing.as_str()).is_some() {
                continue;
            }

            self.failures
                .push(format!("{missing}: encoded but not in the manifest"));
        }

        for extra in scale_tags.iter().filter(|tag| !self.tags.contains(**tag)) {
            if gap_of_tag(extra).is_some() {
                self.failures.push(format!(
                    "{extra}: allowlisted gap is encoded but not in the bank"
                ));

                continue;
            }

            self.failures
                .push(format!("{extra}: in the manifest but not in the bank"));
        }

        let heaviest = self
            .tiles_per_world
            .iter()
            .max_by_key(|(_, (tags, bytes))| (*tags as u64, *bytes))
            .map(|(world, (tags, bytes))| (world.clone(), *tags, *bytes));
        let bank_tiles: usize = self.tiles_per_world.values().map(|(tags, _)| *tags).sum();
        let bank_tiles_bytes: u64 = self.tiles_per_world.values().map(|(_, bytes)| *bytes).sum();

        let bank_stats = HdStats {
            hd_tiles: bank_tiles,
            hd_sprites: self.hd_sprites,
            hd_shadows: self.hd_shadows,
            hd_chrome: self.hd_chrome,
            hd_ui: self.hd_ui,
            hd_fonts: self.hd_fonts,
            tiles_bytes: bank_tiles_bytes as usize,
            sprites_bytes: self.sprites_bytes as usize,
            chrome_bytes: self.chrome_bytes as usize,
            ui_bytes: self.ui_bytes as usize,
            fonts_bytes: self.fonts_bytes as usize,
            cache_bytes: 0,
        };
        let render_scale = RenderScale::from_scale(scale).unwrap_or(RenderScale::Hd2);
        // A match holds the three chrome images plus the bounded interface cache;
        // the entire 537-picture bank is never resident (`HdUiBank` evicts).
        let ui_cache = if self.hd_ui > 0 {
            ui_cache_budget(render_scale)
        } else {
            0
        };
        let stats = HdStats {
            hd_tiles: heaviest.as_ref().map(|(_, tags, _)| *tags).unwrap_or(0),
            tiles_bytes: heaviest
                .as_ref()
                .map(|(_, _, bytes)| *bytes as usize)
                .unwrap_or(0),
            hd_ui: 0,
            ui_bytes: ui_cache,
            ..bank_stats
        };

        if !stats.fits_quota(render_scale) {
            self.failures.push(format!(
                "VRAM: {:.1} MiB of decoded layers exceed the {:.0} MiB quota at x{scale}",
                stats.total_mib(),
                vram_quota(render_scale) as f64 / (1024.0 * 1024.0)
            ));
        }

        ScaleCheck {
            scale,
            classes: std::mem::take(&mut self.classes),
            stats,
            heaviest_world: heaviest.map(|(world, _, _)| world),
            bank_stats,
            tiles_per_world: std::mem::take(&mut self.tiles_per_world),
            gaps: std::mem::take(&mut self.gaps),
            seams: None,
            failures: self.failures,
        }
    }
}

impl AssetSink for CheckSink<'_> {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        self.check(&asset)
    }
}

/// The planet of a `terrain_tile_<WORLD>_<ID:03>_x<S>` tag.
///
/// A tag without the terrain prefix is returned unchanged (it is not a tile).
pub fn world_of_terrain_tag(tag: &str) -> String {
    let Some(rest) = tag.strip_prefix(AssetClass::TerrainTile.tag_prefix()) else {
        return tag.to_string();
    };
    let rest = rest.rsplit_once('_').map(|(head, _)| head).unwrap_or(rest);
    let rest = rest.rsplit_once('_').map(|(head, _)| head).unwrap_or(rest);

    rest.to_string()
}

/// Tile id of a `terrain_tile_<WORLD>_<ID:03>_x<S>` tag.
pub fn tile_id_of_terrain_tag(tag: &str) -> Option<u16> {
    let rest = tag.strip_prefix(AssetClass::TerrainTile.tag_prefix())?;
    let (rest, _) = rest.rsplit_once('_')?;
    let (_, id) = rest.rsplit_once('_')?;

    id.parse().ok()
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
