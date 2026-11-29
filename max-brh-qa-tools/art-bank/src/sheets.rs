//! Context sheets for an external AI upscaler (Phase 2 of
//! `max-brh-docs/development/hd-art-production.md`).
//!
//! A terrain tile cannot be upscaled in isolation: xBRZ (and an AI model even
//! more so) has no way to know what continues beyond a tile edge, so the outer
//! pixels blend toward an artificially transparent border and two independently
//! upscaled neighbours no longer meet as they did. The plan therefore asks for
//! **lists with context**: a `grid × grid` sheet of the real map neighbourhood
//! (default `3 × 3`) in which the target tile is the centre. The upscaler sees
//! the seams, and the target tile is cut out of the upscaled sheet afterwards.
//!
//! This module owns the two sides of that experiment:
//!
//! * [`export`] writes, per unique tile texture of every planet, a **single**
//!   preview (`singles/<base>.png`, source resolution, for a per-tile xBRZ
//!   comparison) and a **context sheet** (`sheets/<base>_sheet3x3.png`, source
//!   resolution) plus `manifest.json`, which records the grid, the centre tile
//!   and every bank tag that shares the texture;
//! * [`quantize_tiles`] accepts the upscaled sheets (or singles), cuts the
//!   centre tile, quantizes it to the map palette and locks the seam band to the
//!   original edge. The output is a normal bank source, so `freeze`, `encode`
//!   and `check` (including the seam gate) apply unchanged.
//!
//! Nothing here runs a model: the tool stays deterministic and the owner's AI
//! output is the only non-deterministic input.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::bank::{terrain_base_tag, ArtBank};
use crate::data::GameData;
use crate::png;
use crate::tile_scale::{
    compose_sheet, crop_center, expand_tile, first_occurrences, lock_seams, quantize_tile,
    self_sheet, MapPalette, DEFAULT_GRID,
};
use crate::tiles::TILE_SIDE;

/// Default preview directory of the tile AI experiment (`target/ai-tiles`).
pub const PREVIEW_DIR: &str = "target/ai-tiles";
/// Default quantized-output directory (`target/art-bank-quantized-tiles`).
pub const QUANTIZED_DIR: &str = "target/art-bank-quantized-tiles";
/// Manifest file name inside the preview directory.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Sub-directory of singles (one source-resolution tile per texture).
pub const SINGLES_DIR: &str = "singles";
/// Sub-directory of context sheets.
pub const SHEETS_DIR: &str = "sheets";

/// What [`export`] wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TilePreviewSummary {
    /// Preview root.
    pub directory: PathBuf,
    /// Context grid (odd, at least 3).
    pub grid: u32,
    /// Unique tile textures exported (one sheet and one single each).
    pub textures: usize,
    /// Bank tiles (tags) covered by the exported textures.
    pub tags: usize,
    /// Textures whose tile is never placed on the map (self-replicated sheet).
    pub unplaced: usize,
    /// Total PNG bytes.
    pub bytes: u64,
}

/// One exported texture.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SheetEntry {
    /// Context sheet path relative to the preview root.
    pub sheet: String,
    /// Single-tile preview path relative to the preview root.
    pub single: String,
    /// Planet whose palette and map provided the sheet context.
    pub world: String,
    /// Tile id used as the sheet centre.
    pub tile_id: u16,
    /// Base tag of the centre (`terrain_tile_GREEN_1_000`).
    pub centre: String,
    /// Every base tag sharing this `(palette, pixels)` pair, sorted.
    ///
    /// Tags may belong to several planets when their `.WRL` palettes are
    /// byte-identical (the stock game has six palettes over 24 maps); the
    /// quantization target is the same palette, so one AI result is valid for
    /// every tag of the group.
    pub tags: Vec<String>,
}

/// `manifest.json` of the preview root.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SheetManifest {
    /// Format version.
    pub version: u32,
    /// Context grid (`grid × grid` tiles).
    pub grid: u32,
    /// Source tile side (64).
    pub tile_side: u32,
    /// One entry per unique texture, sorted by `centre`.
    pub entries: Vec<SheetEntry>,
}

/// What [`quantize_tiles`] accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TileQuantizeSummary {
    /// Output directory (`<out>/sources_x<S>`).
    pub directory: PathBuf,
    /// Tags written per presentation scale.
    pub scales: BTreeMap<u32, usize>,
    /// Total PNG bytes.
    pub bytes: u64,
    /// Input pictures skipped (wrong size, wrong class, duplicate name).
    pub skipped: usize,
    /// Manifest entries with no AI picture in the input directory.
    pub missing: usize,
    /// AI pictures that were quantized (sheets or singles).
    pub quantized: usize,
    /// Seam band locked to the source edge (always on for accepted AI tiles).
    pub seam_lock: bool,
}

/// Writes the singles and the context sheets of every unique tile texture.
///
/// A texture is unique by `(map palette, tile pixels)`: two planets whose
/// palettes are byte-identical (the six stock palettes are shared by the 24
/// maps) and whose tile ids carry the same index pattern are one AI job, and the
/// resulting picture is valid for every tag in the group (the quantization
/// target is the same palette). The plan's 2567 unique pairs are exactly these
/// groups.
pub fn export(
    bank: &ArtBank,
    output: &Path,
    grid: u32,
    world_filter: Option<&str>,
) -> Result<TilePreviewSummary> {
    anyhow::ensure!(
        grid >= 3 && grid % 2 == 1,
        "the context grid must be odd and at least 3, got {grid}"
    );

    let data = GameData::open(bank.root())?;
    let mut summary = TilePreviewSummary {
        directory: output.to_path_buf(),
        grid,
        ..TilePreviewSummary::default()
    };
    let mut entries: Vec<SheetEntry> = Vec::new();
    let mut groups: BTreeMap<[u8; 32], usize> = BTreeMap::new();

    for world in data.worlds() {
        if world_filter.is_some_and(|filter| filter != *world) {
            continue;
        }

        let map = data.wrl(world)?;
        let palette = MapPalette::from_wrl(map.palette());
        let palette_digest = sha256(map.palette());
        let occurrences = first_occurrences(&map);

        for tile_id in 0..map.tile_count() {
            let raw = map
                .tile_pixels(tile_id)
                .with_context(|| format!("`{world}` tile {tile_id} is missing bytes"))?;
            let digest = texture_key(&palette_digest, raw);
            let base = terrain_base_tag(world, tile_id);

            if let Some(index) = groups.get(&digest) {
                entries[*index].tags.push(base);

                continue;
            }

            let rgba = expand_tile(raw, &palette);
            let centre = base.clone();
            let sheet_relative = format!("{SHEETS_DIR}/{centre}_sheet{grid}x{grid}.png");
            let single_relative = format!("{SINGLES_DIR}/{centre}.png");
            let sheet = match occurrences.get(&tile_id) {
                Some((cx, cy)) => compose_sheet(&map, &palette, grid, *cx, *cy)?,
                None => {
                    summary.unplaced += 1;
                    self_sheet(&rgba, grid)
                }
            };

            let single_path = output.join(&single_relative);
            let sheet_path = output.join(&sheet_relative);

            write_png(&single_path, TILE_SIDE, &rgba)?;
            write_png(&sheet_path, TILE_SIDE * grid, &sheet)?;
            summary.bytes += file_size(&single_path)? + file_size(&sheet_path)?;
            summary.textures += 1;

            groups.insert(digest, entries.len());
            entries.push(SheetEntry {
                sheet: sheet_relative,
                single: single_relative,
                world: (*world).to_string(),
                tile_id,
                centre,
                tags: vec![base],
            });
        }
    }

    for entry in &mut entries {
        entry.tags.sort();
    }

    entries.sort_by(|left, right| left.centre.cmp(&right.centre));
    summary.tags = entries.iter().map(|entry| entry.tags.len()).sum();

    let manifest = SheetManifest {
        version: 1,
        grid,
        tile_side: TILE_SIDE,
        entries,
    };

    let path = output.join(MANIFEST_FILE);
    let mut json =
        serde_json::to_string_pretty(&manifest).context("cannot serialize the sheets")?;
    json.push('\n');
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;
    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))?;

    Ok(summary)
}

/// Quantizes external AI upscales of singles or context sheets.
///
/// The AI pictures are matched by **file name**, so an upscaler may write them
/// into a flat output directory. For the sheet mode `manifest` is the preview
/// manifest (default `<input>/manifest.json`; pass the canonical one from
/// `preview-tiles` when the AI output directory has none). A picture whose size
/// is not `64 · grid · S` is skipped; the seam band is locked to the source edge
/// on every accepted tile.
pub fn quantize_tiles(
    bank: &ArtBank,
    input: &Path,
    output: &Path,
    scales: &[u32],
    mode: TileInputMode,
    manifest: Option<&Path>,
) -> Result<TileQuantizeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let data = GameData::open(bank.root())?;
    let mut summary = TileQuantizeSummary {
        directory: output.to_path_buf(),
        seam_lock: true,
        ..TileQuantizeSummary::default()
    };
    let mut maps: BTreeMap<String, max_assets::wrl::WrlMap> = BTreeMap::new();
    let mut palettes: BTreeMap<String, MapPalette> = BTreeMap::new();
    let mut files = BTreeMap::new();
    collect_pngs(input, &mut files)?;

    match mode {
        TileInputMode::Sheets => {
            let manifest_path = manifest
                .map(Path::to_path_buf)
                .unwrap_or_else(|| input.join(MANIFEST_FILE));
            let manifest = read_manifest(&manifest_path)?;
            anyhow::ensure!(
                manifest.grid >= 3 && manifest.grid % 2 == 1,
                "manifest grid {} is not odd and at least 3",
                manifest.grid
            );

            for entry in &manifest.entries {
                let Some(name) = Path::new(&entry.sheet)
                    .file_name()
                    .and_then(|name| name.to_str())
                else {
                    summary.skipped += 1;

                    continue;
                };
                let Some(path) = files.get(name) else {
                    summary.missing += 1;

                    continue;
                };
                let (width, height, rgba) = png::read(path)?;
                let Some(scale) = sheet_scale(width, height, manifest.grid) else {
                    summary.skipped += 1;

                    continue;
                };

                if !scales.contains(&scale) {
                    continue;
                }

                let palette = world_palette(&data, &mut palettes, &entry.world)?;
                let source = source_tile(&data, &mut maps, &entry.world, entry.tile_id, &palette)?;
                let cropped = crop_center(&rgba, width, manifest.grid, TILE_SIDE * scale)?;
                let mut quantized = quantize_tile(&cropped, &palette);

                lock_seams(&mut quantized, TILE_SIDE * scale, &source, TILE_SIDE)?;

                write_tags(output, scale, &entry.tags, &quantized, &mut summary)?;
                summary.quantized += 1;
            }
        }
        TileInputMode::Singles => {
            for (name, path) in &files {
                let Some(stem) = name
                    .strip_suffix(".png")
                    .or_else(|| name.strip_suffix(".PNG"))
                else {
                    summary.skipped += 1;

                    continue;
                };
                let Some((world, tile_id)) = parse_terrain_base(stem) else {
                    summary.skipped += 1;

                    continue;
                };
                let (width, height, rgba) = png::read(path)?;

                if width != height || width % TILE_SIDE != 0 {
                    summary.skipped += 1;

                    continue;
                }

                let scale = width / TILE_SIDE;

                if !scales.contains(&scale) {
                    continue;
                }

                let palette = world_palette(&data, &mut palettes, world)?;
                let source = source_tile(&data, &mut maps, world, tile_id, &palette)?;
                let mut quantized = quantize_tile(&rgba, &palette);

                lock_seams(&mut quantized, width, &source, TILE_SIDE)?;

                write_tags(output, scale, &[stem.to_string()], &quantized, &mut summary)?;
                summary.quantized += 1;
            }
        }
    }

    Ok(summary)
}

/// Where [`quantize_tiles`] takes its input pictures from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileInputMode {
    /// Context sheets (`sheets/<base>_sheet3x3.png`, matched via the manifest).
    Sheets,
    /// One tile per file (`<base>.png`, already `×S`).
    Singles,
}

impl TileInputMode {
    /// Parses the `--mode` value.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "sheets" => Ok(Self::Sheets),
            "singles" => Ok(Self::Singles),
            other => anyhow::bail!("`--mode`: `{other}` is not `sheets` or `singles`"),
        }
    }
}

/// Reads the preview manifest.
pub fn read_manifest(path: &Path) -> Result<SheetManifest> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "cannot read {} (run `art-bank preview-tiles` first)",
            path.display()
        )
    })?;

    serde_json::from_str(&text).with_context(|| format!("cannot parse {}", path.display()))
}

/// The default context grid, re-exported for the CLI.
pub const fn default_grid() -> u32 {
    DEFAULT_GRID
}

/// Derives the presentation scale of an upscaled square sheet.
fn sheet_scale(width: u32, height: u32, grid: u32) -> Option<u32> {
    if width != height {
        return None;
    }

    let unit = TILE_SIDE * grid;

    if !width.is_multiple_of(unit) {
        return None;
    }

    let scale = width / unit;

    (scale == 2 || scale == 4).then_some(scale)
}

/// Parses a `terrain_tile_<WORLD>_<ID:03>` base tag.
pub fn parse_terrain_base(base: &str) -> Option<(&str, u16)> {
    let rest = base.strip_prefix("terrain_tile_")?;
    let (world, id) = rest.rsplit_once('_')?;

    if id.len() != 3 || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    let id: u16 = id.parse().ok()?;

    if world.is_empty() {
        return None;
    }

    Some((world, id))
}

/// Writes one quantized tile for every bank tag of the group.
fn write_tags(
    output: &Path,
    scale: u32,
    tags: &[String],
    rgba: &[u8],
    summary: &mut TileQuantizeSummary,
) -> Result<()> {
    let directory = output.join(format!("sources_x{scale}"));
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;

    for tag in tags {
        let path = directory.join(format!("{tag}_x{scale}.png"));

        png::write(&path, TILE_SIDE * scale, TILE_SIDE * scale, rgba)?;
        *summary.scales.entry(scale).or_default() += 1;
        summary.bytes += file_size(&path)?;
    }

    Ok(())
}

/// The map palette of a planet (cached).
fn world_palette(
    data: &GameData,
    palettes: &mut BTreeMap<String, MapPalette>,
    world: &str,
) -> Result<MapPalette> {
    if let Some(found) = palettes.get(world) {
        return Ok(found.clone());
    }

    let map = data.wrl(world)?;
    let palette = MapPalette::from_wrl(map.palette());
    palettes.insert(world.to_string(), palette.clone());

    Ok(palette)
}

/// The source RGBA of a map tile (the map itself is cached per planet).
fn source_tile(
    data: &GameData,
    maps: &mut BTreeMap<String, max_assets::wrl::WrlMap>,
    world: &str,
    tile_id: u16,
    palette: &MapPalette,
) -> Result<Vec<u8>> {
    if !maps.contains_key(world) {
        maps.insert(world.to_string(), data.wrl(world)?);
    }

    let map = maps.get(world).expect("the map was just inserted");
    let raw = map
        .tile_pixels(tile_id)
        .with_context(|| format!("`{world}` has no tile {tile_id}"))?;

    Ok(expand_tile(raw, palette))
}

/// Recursively collects every PNG under `directory`, keyed by file name.
fn collect_pngs(directory: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<()> {
    if !directory.is_dir() {
        anyhow::bail!("{} is not a directory", directory.display());
    }

    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("cannot list {}", directory.display()))?;
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_pngs(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };

            out.entry(name.to_string()).or_insert(path);
        }
    }

    Ok(())
}

/// Writes an RGBA picture as a PNG.
fn write_png(path: &Path, side: u32, rgba: &[u8]) -> Result<()> {
    anyhow::ensure!(
        rgba.len() == (side * side * 4) as usize,
        "{} is not a {side}x{side} RGBA picture",
        path.display()
    );

    png::write(path, side, side, rgba)
}

/// Bytes on disk.
fn file_size(path: &Path) -> Result<u64> {
    std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .with_context(|| format!("cannot stat {}", path.display()))
}

/// SHA-256 of a tile texture (the preview grouping key).
fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

/// Grouping key of a tile texture: the palette digest plus the index pattern.
fn texture_key(palette_digest: &[u8; 32], raw: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(palette_digest);
    hasher.update(raw);
    hasher.finalize().into()
}

#[cfg(test)]
#[path = "sheets_tests.rs"]
mod tests;
