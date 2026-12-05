//! The unit-portrait catalog: a **separate** export the owner remasters by hand.
//!
//! Portraits are not part of the HD bank. The bank is the deterministic picture
//! pipeline (`extract` → `encode` → `gates`); a portrait is the source picture an
//! artist repaints, and the owner already rejected the trained-network experiment
//! on it. This module therefore exports the **identity reference** of every
//! portrait — the palette-expanded RGBA picture at its original resolution, fully
//! bright, exactly the colours the game draws — into
//! `max-brh-assets/hd/portraits/<RES>/` and fixes the tag contract a later
//! replacement must follow. It never encodes, never freezes and never feeds the
//! bank: the client has no loader for these tags yet.
//!
//! Two picture sources of a unit record (`SC_UNITS`, `max_app::cargo_unit_data`):
//!
//! * `portrait` — a `P_*` `BigImage` (300×240 in the original data), the build
//!   menu/HUD reference picture;
//! * `flics` — an `F_*` record whose body is the ASCIIZ name of a `.FLC` next to
//!   `MAX.RES` (128×128 frames, the `WINDOW_CORNER_FLIC` animation).
//!
//! Both are **indexed** pictures drawn with the window palette (`FRAMEPIC`'s own
//! palette, the system palette of the game): the C++/Rust client draws `P_*` with
//! `palette_from_image = false` and the FLC frames with the current screen
//! palette (`load_flic_palette = 0`). The export therefore expands the indices
//! through the `FRAMEPIC` palette, not through a `P_*` own palette (which differs
//! for some records, e.g. `P_TANK` index 19) and not through the FLC palette
//! chunks. That is the picture the player sees; a remaster painter works from it.
//!
//! # Tag contract
//!
//! * static portrait — `unit_portrait_<RES>_x<S>`;
//! * FLC frame — `unit_portrait_<RES>_f<NNN>_x<S>` (`NNN` = zero-based frame index,
//!   three digits);
//!
//! `<RES>` is the `SC_UNITS` unit token (the body sprite resource for 92 of the 93
//! types; `MASTER` has no sprite resource in the game data), and `<S>` is the
//! presentation scale (2 or 4), the same suffix convention as the bank tags. The
//! catalog file names carry no scale: they are the **source-resolution** identity
//! reference (scale 1), and the manifest lists the target tags per scale, so a
//! remastered picture drops into the catalog under `portrait.png` /
//! `frames/<NNN>.png` and is encoded later under those tags.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_assets::flic::Flic;
use max_assets::image::BigImage;
use max_core::enums::UnitType;
use remaster_encode::hash::sha256_hex;
use serde::Serialize;

use crate::data::GameData;
use crate::png;
use crate::tile_scale::MapPalette;

/// Directory of the portrait catalog inside the bank (`max-brh-assets/hd/portraits`).
pub const PORTRAITS_DIR: &str = "portraits";
/// Manifest file name inside the catalog.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Tag prefix of the static portrait.
pub const PORTRAIT_PREFIX: &str = "unit_portrait_";
/// Presentation scales the manifest enumerates the target tags for.
pub const PORTRAIT_SCALES: [u32; 2] = [2, 4];

/// Tag of the static portrait of a unit (`unit_portrait_<RES>_x<S>`).
pub fn portrait_tag(resource: &str, scale: u32) -> String {
    format!("{PORTRAIT_PREFIX}{resource}_x{scale}")
}

/// Tag of one FLC frame of a unit (`unit_portrait_<RES>_f<NNN>_x<S>`).
pub fn portrait_frame_tag(resource: &str, frame: usize, scale: u32) -> String {
    format!("{PORTRAIT_PREFIX}{resource}_f{frame:03}_x{scale}")
}

/// What the catalog export produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortraitSummary {
    /// Catalog root written.
    pub directory: PathBuf,
    /// Unit records with at least one source picture (70 in the original data).
    pub units: usize,
    /// Static `P_*` portraits exported.
    pub portraits: usize,
    /// FLC animations exported.
    pub animations: usize,
    /// FLC frames exported (all frames of every animation).
    pub frames: usize,
    /// Indexed pictures whose `P_*`/`F_*` record is absent from the data
    /// (`MASTER` is the only such unit).
    pub missing: Vec<String>,
    /// Total PNG bytes.
    pub bytes: u64,
}

/// One exported static portrait in the manifest.
#[derive(Debug, Clone, Serialize)]
pub struct PortraitEntry {
    /// `P_*` resource name the bytes come from.
    pub source: String,
    /// Catalog-relative PNG path (`TANK/portrait.png`).
    pub file: String,
    /// Width in the original data.
    pub width: u32,
    /// Height in the original data.
    pub height: u32,
    /// SHA-256 of the exported PNG.
    pub sha256: String,
    /// Target tags (one per scale) the remastered picture is encoded under.
    pub tags: Vec<String>,
}

/// One exported FLC animation in the manifest.
#[derive(Debug, Clone, Serialize)]
pub struct AnimationEntry {
    /// `F_*` resource name the frames come from.
    pub source: String,
    /// `.FLC` file name next to `MAX.RES`.
    pub file: String,
    /// Frame count.
    pub frames: usize,
    /// `false` for the single-frame FLCs (35 of the 71 references).
    pub animated: bool,
    /// Frame duration from the FLC header (ms); the portrait animation itself runs
    /// at a fixed 15 FPS (`max_app::portrait::PORTRAIT_FPS`).
    pub speed_ms: u32,
    /// Catalog-relative frame PNG paths, frame order.
    pub files: Vec<String>,
    /// Target tags per frame, in frame order and then scale order.
    pub tags: Vec<Vec<String>>,
}

/// One unit of the catalog.
#[derive(Debug, Clone, Serialize)]
pub struct UnitEntry {
    /// `SC_UNITS` token (the `<RES>` of every tag).
    pub res: String,
    /// `unit_portrait_<RES>` tag stem, for a quick search.
    pub tag_stem: String,
    /// Static portrait, if the data has the `P_*` record.
    pub portrait: Option<PortraitEntry>,
    /// FLC animation, if the data has the `F_*` record and its file.
    pub animation: Option<AnimationEntry>,
    /// Target tags grouped exactly as the `tags` map of the manifest.
    pub tags: Tags,
}

/// The tags of one unit: static and frame tags, one per scale.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Tags {
    /// `unit_portrait_<RES>_x<S>`, scale order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub static_tags: Vec<String>,
    /// `unit_portrait_<RES>_f<NNN>_x<S>`, frame order then scale order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub frame_tags: Vec<String>,
}

/// A unit record without any exportable picture.
#[derive(Debug, Clone, Serialize)]
pub struct MissingEntry {
    /// `SC_UNITS` token.
    pub res: String,
    /// Why nothing was exported.
    pub reason: String,
}

/// The manifest (`<catalog>/manifest.json`), deterministic and self-describing.
#[derive(Debug, Clone, Serialize)]
pub struct Manifest {
    /// Contract version; bump only with a tag change.
    pub version: u32,
    /// What the catalog is.
    pub kind: &'static str,
    /// How the RGBA was produced.
    pub method: &'static str,
    /// Palette the indices were expanded through.
    pub palette: &'static str,
    /// Presentation scales the tags are enumerated for.
    pub scales: Vec<u32>,
    /// Tag patterns (`<RES>`/`<S>`/`<NNN>` placeholders).
    pub contract: Contract,
    /// Scale-independent tag stem prefix.
    pub tag_prefix: &'static str,
    /// Totals for a quick check.
    pub totals: Totals,
    /// `RES` → its tags (the owner's "manifest RES -> tags").
    pub tags: BTreeMap<String, Tags>,
    /// Every unit that has a picture, in `UnitType` order.
    pub units: Vec<UnitEntry>,
    /// Records that have no picture in the original data, with the reason.
    pub missing: Vec<MissingEntry>,
}

/// The tag contract itself.
#[derive(Debug, Clone, Serialize)]
pub struct Contract {
    /// Static portrait tag pattern.
    pub r#static: &'static str,
    /// FLC frame tag pattern.
    pub frame: &'static str,
    /// Meaning of `<RES>`.
    pub res: &'static str,
    /// Meaning of `<S>`.
    pub scale: &'static str,
    /// Meaning of `<NNN>`.
    pub frame_index: &'static str,
    /// Whether the client loads these tags today.
    pub connected: bool,
}

/// Counts of the run.
#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    /// Units with a picture.
    pub units: usize,
    /// Static portraits.
    pub portraits: usize,
    /// FLC animations.
    pub animations: usize,
    /// FLC frames.
    pub frames: usize,
    /// PNG bytes.
    pub bytes: u64,
}

/// Exports the identity portrait catalog of every unit into `output`.
///
/// The directory is cleared of PNGs first, so a changed frame count cannot leave
/// a stale frame behind. `manifest.json` is rewritten last.
pub fn export(data: &GameData, output: &Path) -> Result<PortraitSummary> {
    let frame = data.big_image(crate::chrome::CHROME_FRAME)?;
    let window = window_palette(&frame);
    let flic_dir = data.root().join("origins/max-original");
    let flc_files = flc_index(&flic_dir)?;

    remove_stale_pngs(output)?;

    let mut summary = PortraitSummary {
        directory: output.to_path_buf(),
        ..PortraitSummary::default()
    };
    let mut units = Vec::new();
    let mut tags_map: BTreeMap<String, Tags> = BTreeMap::new();
    let mut missing = Vec::new();

    for &unit_type in UnitType::ALL {
        let res = unit_type.tag();
        let mut entry = UnitEntry {
            res: res.to_string(),
            tag_stem: format!("{PORTRAIT_PREFIX}{res}"),
            portrait: None,
            animation: None,
            tags: Tags::default(),
        };
        let mut reasons = Vec::new();

        // Static portrait: a `P_*` BigImage expanded through the window palette.
        if let Some(source) = max_app::cargo_unit_data::unit_portrait(unit_type) {
            match data.archive().read(source) {
                Ok(bytes) => {
                    let image = BigImage::decode(bytes)
                        .with_context(|| format!("cannot decode `{source}` as a BigImage"))?;
                    let width = u32::from(image.width as u16);
                    let height = u32::from(image.height as u16);
                    let rgba = expand_indices(image.pixels(), &window);
                    anyhow::ensure!(
                        rgba.len() == width as usize * height as usize * 4,
                        "`{source}`: {} bytes for {width}x{height}",
                        rgba.len()
                    );
                    let relative = format!("{res}/portrait.png");
                    let path = output.join(res).join("portrait.png");
                    write_png(&path, width, height, &rgba, &mut summary)?;
                    let tags = PORTRAIT_SCALES
                        .iter()
                        .map(|scale| portrait_tag(res, *scale))
                        .collect();

                    entry.portrait = Some(PortraitEntry {
                        source: source.to_string(),
                        file: relative,
                        width,
                        height,
                        sha256: sha256_hex(
                            &std::fs::read(&path)
                                .with_context(|| format!("cannot read {}", path.display()))?,
                        ),
                        tags,
                    });
                    summary.portraits += 1;
                }
                Err(error) => reasons.push(format!("`{source}`: {error}")),
            }
        }

        // FLC animation: an `F_*` reference resolved to a `.FLC` next to MAX.RES.
        if let Some(tag) = max_app::cargo_unit_data::unit_flic(unit_type) {
            match data.archive().file_reference(tag) {
                Some(file_name) => match flc_files.get(&file_name.to_ascii_lowercase()) {
                    Some(path) => {
                        let flic = Flic::open(path)
                            .with_context(|| format!("cannot decode `{tag}` ({file_name})"))?;
                        let frames = flic.decode_all().with_context(|| {
                            format!("cannot decode the frames of `{tag}` ({file_name})")
                        })?;
                        let mut files = Vec::with_capacity(frames.len());
                        let mut tags = Vec::with_capacity(frames.len());

                        for (index, decoded) in frames.iter().enumerate() {
                            let rgba = expand_indices(&decoded.pixels, &window);
                            anyhow::ensure!(
                                rgba.len() == decoded.width * decoded.height * 4,
                                "`{tag}` frame {index}: {} bytes for {}x{}",
                                rgba.len(),
                                decoded.width,
                                decoded.height
                            );
                            let relative = format!("{res}/frames/{index:03}.png");
                            let path = output
                                .join(res)
                                .join("frames")
                                .join(format!("{index:03}.png"));

                            write_png(
                                &path,
                                decoded.width as u32,
                                decoded.height as u32,
                                &rgba,
                                &mut summary,
                            )?;
                            files.push(relative);
                            tags.push(
                                PORTRAIT_SCALES
                                    .iter()
                                    .map(|scale| portrait_frame_tag(res, index, *scale))
                                    .collect(),
                            );
                            summary.frames += 1;
                        }

                        entry.animation = Some(AnimationEntry {
                            source: tag.to_string(),
                            file: file_name.to_string(),
                            frames: frames.len(),
                            animated: flic.is_animated(),
                            speed_ms: flic.speed_ms(),
                            files,
                            tags,
                        });
                    }
                    None => reasons.push(format!("`{tag}`: no `{file_name}` next to MAX.RES")),
                },
                None => reasons.push(format!("`{tag}`: no reference record in MAX.RES")),
            }
        }

        if entry.portrait.is_some() {
            entry.tags.static_tags = PORTRAIT_SCALES
                .iter()
                .map(|scale| portrait_tag(res, *scale))
                .collect();
        }

        if let Some(animation) = &entry.animation {
            entry.tags.frame_tags = animation.tags.iter().flatten().cloned().collect();
            summary.animations += 1;
        }

        if entry.portrait.is_some() || entry.animation.is_some() {
            summary.units += 1;
            tags_map.insert(res.to_string(), entry.tags.clone());
            units.push(entry);
        } else {
            if !reasons.is_empty() {
                summary.missing.push(res.to_string());
            }

            missing.push(MissingEntry {
                res: res.to_string(),
                reason: if reasons.is_empty() {
                    "SC_UNITS declares no P_* portrait and no F_* animation".to_string()
                } else {
                    reasons.join("; ")
                },
            });
        }
    }

    let manifest = Manifest {
        version: 1,
        kind: "unit portrait identity catalog (source resolution, RGBA)",
        method: "indices -> FRAMEPIC window palette, full brightness, A = 255; FLC frames are \
                 decoded in sequence (delta frames applied) and expanded the same way",
        palette: "FRAMEPIC own palette (the game's system/window palette)",
        scales: PORTRAIT_SCALES.to_vec(),
        contract: Contract {
            r#static: "unit_portrait_<RES>_x<S>",
            frame: "unit_portrait_<RES>_f<NNN>_x<S>",
            res: "SC_UNITS unit token (the body sprite resource for 92/93 types)",
            scale: "presentation scale, one of 2 or 4",
            frame_index: "zero-based FLC frame, three digits (000 …)",
            connected: false,
        },
        tag_prefix: PORTRAIT_PREFIX,
        totals: Totals {
            units: summary.units,
            portraits: summary.portraits,
            animations: summary.animations,
            frames: summary.frames,
            bytes: summary.bytes,
        },
        tags: tags_map,
        units,
        missing,
    };

    let mut json = serde_json::to_string_pretty(&manifest)
        .context("cannot serialize the portrait manifest")?;
    json.push('\n');
    std::fs::create_dir_all(output)
        .with_context(|| format!("cannot create {}", output.display()))?;
    let path = output.join(MANIFEST_FILE);
    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))?;

    Ok(summary)
}

/// The window palette (`FRAMEPIC`'s own palette) as an index → RGB table.
fn window_palette(frame: &BigImage) -> MapPalette {
    let mut rgb = [[0_u8; 3]; 256];

    for (index, slot) in rgb.iter_mut().enumerate() {
        *slot = frame.color(index as u8);
    }

    MapPalette::from_rgb(rgb)
}

/// Expands indexed pixels through the window palette into opaque RGBA8.
fn expand_indices(indices: &[u8], palette: &MapPalette) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(indices.len() * 4);

    for &index in indices {
        let [r, g, b] = palette.color(index);

        rgba.extend_from_slice(&[r, g, b, u8::MAX]);
    }

    rgba
}

/// Writes one catalog PNG and adds its size to the summary.
fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    summary: &mut PortraitSummary,
) -> Result<()> {
    png::write(path, width, height, rgba)?;
    summary.bytes += std::fs::metadata(path)
        .with_context(|| format!("cannot stat {}", path.display()))?
        .len();

    Ok(())
}

/// Case-insensitive index of the `*.FLC` files next to `MAX.RES`.
fn flc_index(directory: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut index = BTreeMap::new();

    for entry in std::fs::read_dir(directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
    {
        let path = entry?.path();

        if path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("flc"))
        {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                index.insert(name.to_ascii_lowercase(), path);
            }
        }
    }

    Ok(index)
}

/// Removes every PNG of the catalog (a stale frame must not survive).
fn remove_stale_pngs(directory: &Path) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }

    let mut stack = vec![directory.to_path_buf()];

    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current)
            .with_context(|| format!("cannot list {}", current.display()))?
        {
            let path = entry?.path();

            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
            {
                std::fs::remove_file(&path)
                    .with_context(|| format!("cannot remove stale {}", path.display()))?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
#[path = "portraits_tests.rs"]
mod tests;
