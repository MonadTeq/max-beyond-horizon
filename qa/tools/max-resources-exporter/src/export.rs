//! Walks all 93 unit types and writes the `units/<TAG>/` and `effects/<TAG>/`
//! directories.
//!
//! One type — one directory, grouped by class (`assets_root` = `game-assets`):
//!
//! ```text
//! game-assets/units/TANK/
//! ├── sprites/          frame_XXX.png (body), sheet.png (strip), sprite.json
//! ├── turret/           turret frames (if any)
//! ├── firing/           firing frames (if any)
//! ├── connectors/       connector frames (if any)
//! ├── shadow/           shadow frames S_*
//! ├── portrait.png      P_* 300×240 (window palette) or a fallback from the sprite
//! ├── animation/        frame_000.png…, animation.gif, a copy of the source .FLC
//! └── unit.json         type/name/flags/sources/sizes/animation presence
//! ```
//!
//! The effect types (explosions, smoke, rockets/projectiles, debris) go to
//! `game-assets/effects/<TAG>/` with the same directory layout; the unit types go
//! to `game-assets/units/<TAG>/`.
//!
//! Each class root also carries `manifest.csv` (one row per type) and `README.md`
//! (what was exported, how to regenerate it, statistics).
//!
//! ## Idempotency
//!
//! The unit directory is synced against the **set of expected files**: the bytes are
//! built up front and written over the old ones, while files outside the expected set are deleted
//! together with the emptied subdirectories. Directories of types that are not among the 93
//! are removed from the class root entirely. Same input → same bytes (a PNG codec without
//! timestamps, a GIF without a frame counter, JSON with a fixed key order),
//! so a repeated run only rewrites the files.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use max_assets::flic::Flic;
use max_assets::image::BigImage;
use max_assets::res::ResArchive;
use max_assets::sprite::{decode_shadow, decode_sprite, FrameInfo, ShadowSheet, SpriteFrame, SpriteSheet};
use max_render::palette::Palette;
use serde_json::{json, Value};

use crate::gif::{self, GifFrame};
use crate::names::display_name;
use crate::png::{encode_auto, RgbaImage};
use crate::render::{
    big_image_image, fallback_scale, flic_frame_image, flic_palette, portrait_fallback,
    shadow_frame_image, sprite_frame_image, sprite_meta, sprite_strip, strip_dimensions,
    window_palette, PORTRAIT_HEIGHT, PORTRAIT_WIDTH,
};
use crate::units::{verify_sc_units, CargoUnit, ScUnitsCheck};

/// The class of a `UnitType` in the reference export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A unit/building: `game-assets/units/<TAG>/`.
    Units,
    /// An effect (explosion/smoke/rocket/debris): `game-assets/effects/<TAG>/`.
    Effects,
}

impl Class {
    /// Both classes, in export order.
    pub const ALL: [Self; 2] = [Self::Units, Self::Effects];

    /// The class directory under `game-assets`.
    pub const fn dir(self) -> &'static str {
        match self {
            Self::Units => "units",
            Self::Effects => "effects",
        }
    }

    /// The class of one `SC_UNITS` token.
    pub fn of(token: &str) -> Self {
        if EFFECT_TYPES.contains(&token) {
            Self::Effects
        } else {
            Self::Units
        }
    }
}

/// The effect `UnitType`s: explosions, smoke, rockets/projectiles and debris.
///
/// They are ordinary `UnitType`s in the original data (the simulation spawns
/// them), but visually they are effects: no `SC_UNITS` portrait, no FLC.
pub const EFFECT_TYPES: [&str; 20] = [
    "LNDEXPLD", "HITEXPLD", "BLDEXPLD", "AIREXPLD", "SEAEXPLD", "RKTSMOKE", "ROCKET", "TORPEDO",
    "ALNMISSL", "ALNTBALL", "ALNABALL", "LRGRUBLE", "SMLRUBLE", "LRGTAPE", "SMLTAPE", "LRGSLAB",
    "SMLSLAB", "LRGCONES", "SMLCONES", "TRPBUBLE",
];

/// Where the game data lives and where to write the export.
#[derive(Debug, Clone)]
pub struct ExportOptions {
    /// `MAX.RES` (sprites, shadows, portraits, `D_*`, `F_*` references).
    pub max_res: PathBuf,
    /// `COLOR.PAL` (sprite palette).
    pub color_pal: PathBuf,
    /// Directory with the `*.FLC` files (usually next to `MAX.RES`).
    pub flc_dir: PathBuf,
    /// `cargo_unit_data.json` — the type → resources mapping (a snapshot of `SC_UNITS`).
    pub units_json: PathBuf,
    /// Export root (`game-assets`): the `units/` and `effects/` class roots go here,
    /// each with its `<TAG>/` directories, `manifest.csv` and `README.md`.
    pub assets_root: PathBuf,
    /// `PATCHES.RES` used to cross-check the mapping against `SC_UNITS`; `None` — do not check.
    pub patches: Option<PathBuf>,
    /// Restrict the token set (debugging/tests); `None` — all 93.
    pub only: Option<Vec<String>>,
}

impl ExportOptions {
    /// Default paths relative to the repository root.
    pub fn defaults(repo_root: impl AsRef<Path>) -> Self {
        let root = repo_root.as_ref();

        Self {
            max_res: root.join("origins/max-original/MAX.RES"),
            color_pal: root.join("origins/max-original/COLOR.PAL"),
            flc_dir: root.join("origins/max-original"),
            units_json: root.join("game-client/crates/max_app/data/cargo_unit_data.json"),
            assets_root: root.join("game-assets"),
            patches: default_patches(root),
            only: None,
        }
    }

    /// The root of one class (`game-assets/units`, `game-assets/effects`).
    pub fn class_root(&self, class: Class) -> PathBuf {
        self.assets_root.join(class.dir())
    }
}

/// Default `PATCHES.RES`: the historical `assets/` (if still present) or
/// the shared C++ port directory `origins/max-cpp-port/assets/` (a fallback in
/// `max_app::assets`). `None` — there is nothing to check against `SC_UNITS`.
fn default_patches(root: &Path) -> Option<PathBuf> {
    [
        root.join("assets/PATCHES.RES"),
        root.join("origins/max-cpp-port/assets/PATCHES.RES"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

/// Where the portrait came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortraitSource {
    /// `P_*` unchanged (window palette).
    Resource,
    /// Fallback: the first sprite frame, upscaled by an integer factor.
    Fallback,
    /// No portrait and no sprite (does not occur on real data).
    None,
}

impl PortraitSource {
    /// Row for the manifest and `unit.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Resource => "resource",
            Self::Fallback => "fallback",
            Self::None => "none",
        }
    }
}

/// Report for a single unit type.
#[derive(Debug, Clone)]
pub struct UnitReport {
    /// The `SC_UNITS` token (`TANK`).
    pub token: String,
    /// The class the type belongs to (`units`/`effects`).
    pub class: Class,
    /// `UnitType` index (0..92).
    pub unit_type: u16,
    /// English name (or the token for service types).
    pub name: String,
    /// The type is a building (`unit_flags::BUILDING`).
    pub building: bool,
    /// Body sprite tag.
    pub sprite_tag: Option<String>,
    /// Shadow tag `S_*`.
    pub shadow_tag: Option<String>,
    /// Portrait tag `P_*`.
    pub portrait_tag: Option<String>,
    /// FLC tag `F_*`.
    pub flc_tag: Option<String>,
    /// Body frames exported.
    pub body_frames: usize,
    /// Turret frames.
    pub turret_frames: usize,
    /// Firing frames.
    pub firing_frames: usize,
    /// Connector frames.
    pub connector_frames: usize,
    /// Shadow frames.
    pub shadow_frames: usize,
    /// Portrait source.
    pub portrait_source: PortraitSource,
    /// Portrait width (PNG).
    pub portrait_width: u32,
    /// Portrait height.
    pub portrait_height: u32,
    /// Name of the copied `.FLC`.
    pub flc_file: Option<String>,
    /// FLC frames.
    pub flc_frames: usize,
    /// Body frame width (the first frame).
    pub sprite_width: u32,
    /// Body frame height.
    pub sprite_height: u32,
    /// How many PNGs were written to the unit directory.
    pub pngs: usize,
    /// Total size of the directory's files, in bytes.
    pub bytes: u64,
    /// Notes (no shadow/portrait/FLC, truncated frames, etc.).
    pub notes: Vec<String>,
}

/// Export result.
#[derive(Debug, Clone)]
pub struct ExportReport {
    /// Where the export went (`game-assets`); the class roots sit right here.
    pub assets_root: PathBuf,
    /// Per-type reports in `UnitType` order (both classes).
    pub units: Vec<UnitReport>,
    /// Total PNGs in the export.
    pub pngs: usize,
    /// Total bytes in the unit directories.
    pub bytes: u64,
    /// Errors (the type was skipped, the rest were processed).
    pub errors: Vec<String>,
    /// Cross-check against `SC_UNITS` (if requested).
    pub sc_units: Option<ScUnitsCheck>,
}

impl ExportReport {
    /// The types of one class, in `UnitType` order.
    pub fn class_units(&self, class: Class) -> Vec<&UnitReport> {
        self.units
            .iter()
            .filter(|unit| unit.class == class)
            .collect()
    }

    /// A report restricted to one class: the per-class manifest and README input.
    pub fn class_report(&self, class: Class) -> Self {
        let units: Vec<UnitReport> = self
            .units
            .iter()
            .filter(|unit| unit.class == class)
            .cloned()
            .collect();

        Self {
            assets_root: self.assets_root.clone(),
            pngs: units.iter().map(|unit| unit.pngs).sum(),
            bytes: units.iter().map(|unit| unit.bytes).sum(),
            units,
            errors: Vec::new(),
            sc_units: self.sc_units.clone(),
        }
    }

    /// How many types have a `P_*` portrait (not a fallback).
    pub fn portraits(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.portrait_source == PortraitSource::Resource)
            .count()
    }

    /// How many types have a fallback portrait.
    pub fn portrait_fallbacks(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.portrait_source == PortraitSource::Fallback)
            .count()
    }

    /// How many types have an FLC animation.
    pub fn animations(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.flc_frames > 0)
            .count()
    }

    /// How many distinct `.FLC` files were copied.
    pub fn flc_files(&self) -> usize {
        self.units
            .iter()
            .filter_map(|unit| unit.flc_file.as_deref())
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Tokens without a `P_*` portrait.
    pub fn tokens_without_portrait(&self) -> Vec<&str> {
        self.units
            .iter()
            .filter(|unit| unit.portrait_source != PortraitSource::Resource)
            .map(|unit| unit.token.as_str())
            .collect()
    }

    /// Tokens without an FLC.
    pub fn tokens_without_animation(&self) -> Vec<&str> {
        self.units
            .iter()
            .filter(|unit| unit.flc_frames == 0)
            .map(|unit| unit.token.as_str())
            .collect()
    }

    /// Tokens with no `portrait.png` at all (neither `P_*` nor a sprite).
    pub fn tokens_without_portrait_png(&self) -> Vec<&str> {
        self.units
            .iter()
            .filter(|unit| unit.portrait_source == PortraitSource::None)
            .map(|unit| unit.token.as_str())
            .collect()
    }

    /// `(body, turret, firing, connectors, shadow)` — total frame counts.
    pub fn frame_totals(&self) -> (usize, usize, usize, usize, usize) {
        let mut totals = (0, 0, 0, 0, 0);

        for unit in &self.units {
            totals.0 += unit.body_frames;
            totals.1 += unit.turret_frames;
            totals.2 += unit.firing_frames;
            totals.3 += unit.connector_frames;
            totals.4 += unit.shadow_frames;
        }

        totals
    }
}

/// What to write into the unit directory and under which names.
struct UnitFiles {
    files: Vec<(String, Vec<u8>)>,
}

impl UnitFiles {
    fn new() -> Self {
        Self { files: Vec::new() }
    }

    fn png(&mut self, relative: impl Into<String>, image: &RgbaImage) {
        self.files.push((relative.into(), encode_auto(image)));
    }

    fn raw(&mut self, relative: impl Into<String>, bytes: Vec<u8>) {
        self.files.push((relative.into(), bytes));
    }

    fn json(&mut self, relative: impl Into<String>, value: &Value) {
        let mut text = serde_json::to_string_pretty(value).expect("JSON сериализуется");

        text.push('\n');
        self.files.push((relative.into(), text.into_bytes()));
    }
}

/// Exports every type from `cargo_unit_data.json` into `out_root`.
pub fn export_all(options: &ExportOptions) -> Result<ExportReport> {
    let units = crate::units::load_cargo_unit_data(&options.units_json)?;

    let archive = ResArchive::open(&options.max_res)
        .with_context(|| format!("открытие {}", options.max_res.display()))?;
    let palette = Palette::load(&options.color_pal)
        .with_context(|| format!("палитра {}", options.color_pal.display()))?;

    // Window palette (`FRAMEPIC`): the C++ port draws portraits and FLC frames with it.
    let window = match archive.read("FRAMEPIC") {
        Ok(bytes) => {
            let image = BigImage::decode(bytes).map_err(|error| anyhow!("FRAMEPIC: {error}"))?;

            window_palette(&image)
        }
        Err(_) => {
            // Reserve: the sprite palette (matches P_* almost element by element).
            let mut colors = [[0u8; 3]; 256];

            for (index, color) in colors.iter_mut().enumerate() {
                *color = palette.rgb(index as u8);
            }

            colors
        }
    };

    let sc_units = match &options.patches {
        Some(path) if path.exists() => {
            let check = verify_sc_units(path, &units)?;

            if !check.is_ok() {
                bail!(
                    "{}: маппинг {} расходится с SC_UNITS ({} расхождений): {}",
                    path.display(),
                    options.units_json.display(),
                    check.mismatches.len(),
                    check.mismatches.join("; ")
                );
            }

            Some(check)
        }
        _ => None,
    };

    // `assets_root` is `game-assets`: each class root (`units/`, `effects/`) is
    // created up front, so the class manifests land even when `--only` filters
    // every type of a class out.
    for class in Class::ALL {
        let root = options.class_root(class);

        fs::create_dir_all(&root).with_context(|| format!("создание {}", root.display()))?;
    }

    let only: Option<HashSet<&str>> = options
        .only
        .as_ref()
        .map(|tokens| tokens.iter().map(String::as_str).collect());

    let mut report = ExportReport {
        assets_root: options.assets_root.clone(),
        units: Vec::new(),
        pngs: 0,
        bytes: 0,
        errors: Vec::new(),
        sc_units,
    };

    for (index, unit) in units.iter().enumerate() {
        if let Some(only) = &only {
            if !only.contains(unit.token.as_str()) {
                continue;
            }
        }

        match export_unit(&archive, &palette, &window, options, unit, index) {
            Ok(unit_report) => {
                report.pngs += unit_report.pngs;
                report.bytes += unit_report.bytes;
                report.units.push(unit_report);
            }
            Err(error) => report.errors.push(format!("{}: {error:#}", unit.token)),
        }
    }

    for class in Class::ALL {
        let root = options.class_root(class);
        let class_report = report.class_report(class);

        // We drop directories of types that are not in the set (stale ones/typos).
        if only.is_none() {
            remove_stale_unit_dirs(&root, &class_report.units)?;
        }

        write_manifest(&root.join("manifest.csv"), &class_report)?;
        write_readme(&root.join("README.md"), &class_report, class)?;
    }

    Ok(report)
}

/// Frames of one kind (body/turret/firing/connectors) from `D_*`.
struct FrameRanges {
    body: std::ops::Range<usize>,
    turret: std::ops::Range<usize>,
    firing: std::ops::Range<usize>,
    connectors: std::ops::Range<usize>,
    info: FrameInfo,
}

impl FrameRanges {
    /// Parses [`FrameInfo`] and clamps the ranges to the sprite frame count.
    ///
    /// `image_count == 0` for the body means "the whole sprite" (that is how `D_*` behaves without
    /// the fields), while for turret/firing/connectors it means "no frames".
    fn new(info: FrameInfo, total: usize) -> Self {
        let body = if info.image_count == 0 {
            0..total
        } else {
            clamp_range(info.image_base, info.image_count, total)
        };

        Self {
            body,
            turret: clamp_range(info.turret_image_base, info.turret_image_count, total),
            firing: clamp_range(info.firing_image_base, info.firing_image_count, total),
            connectors: clamp_range(info.connector_image_base, info.connector_image_count, total),
            info,
        }
    }
}

/// `base..base + count` clamped to `total`; `count == 0` — empty.
fn clamp_range(base: u8, count: u8, total: usize) -> std::ops::Range<usize> {
    let start = usize::from(base).min(total);
    let end = (usize::from(base) + usize::from(count)).min(total);

    start..end.max(start)
}

/// Export of a single type.
fn export_unit(
    archive: &ResArchive,
    palette: &Palette,
    window: &[[u8; 3]; 256],
    options: &ExportOptions,
    unit: &CargoUnit,
    index: usize,
) -> Result<UnitReport> {
    let unit_type = u16::try_from(index).expect("93 типа");
    let unit_kind = max_core::enums::UnitType::try_from(unit_type)
        .map_err(|_| anyhow!("тип {unit_type} вне UnitType"))?;
    let flags = max_core::access::unit_type_flags(unit_kind);
    let building = flags & max_core::enums::unit_flags::BUILDING != 0;
    let name = display_name(index, &unit.token).to_string();
    let mut files = UnitFiles::new();
    let mut notes = Vec::new();

    // --- sprite: body, turret, firing, connectors -----------------------
    let mut body_frames = 0;
    let mut turret_frames = 0;
    let mut firing_frames = 0;
    let mut connector_frames = 0;
    let mut shadow_frames = 0;
    let mut sprite_width = 0u32;
    let mut sprite_height = 0u32;

    let sprite_sheet: Option<SpriteSheet> = match &unit.sprite {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => match decode_sprite(bytes) {
                Ok(sheet) => Some(sheet),
                Err(error) => {
                    notes.push(format!("спрайт {tag}: {error}"));

                    None
                }
            },
            Err(_) => {
                // Types cut from the game (`MASTER`): the tag exists in `SC_UNITS`,
                // but the resource is no longer in `MAX.RES` — we create the directory anyway.
                notes.push(format!("спрайт {tag}: ресурса нет в MAX.RES"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: sprite = INVALID_ID".to_string());

            None
        }
    };

    let frame_info = match &unit.data {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => FrameInfo::decode(bytes),
            Err(error) => {
                notes.push(format!("D_* {tag}: {error}"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: data = INVALID_ID (кадры — весь спрайт)".to_string());

            None
        }
    };

    let mut sprite_json: Option<Value> = None;

    if let Some(sheet) = &sprite_sheet {
        let total = sheet.len();
        let ranges = FrameRanges::new(frame_info.unwrap_or_default(), total);

        if total < usize::from(ranges.info.image_base) + usize::from(ranges.info.image_count) {
            notes.push(format!(
                "D_*: image_base+image_count = {} > кадров в спрайте {total} — диапазон обрезан",
                usize::from(ranges.info.image_base) + usize::from(ranges.info.image_count)
            ));
        }

        for (dir, range, counter) in [
            ("sprites", &ranges.body, &mut body_frames),
            ("turret", &ranges.turret, &mut turret_frames),
            ("firing", &ranges.firing, &mut firing_frames),
            ("connectors", &ranges.connectors, &mut connector_frames),
        ] {
            for frame_index in range.clone() {
                files.png(
                    format!("{dir}/frame_{frame_index:03}.png"),
                    &sprite_frame_image(&sheet.frames[frame_index], palette),
                );
                *counter += 1;
            }
        }

        if body_frames == 0 {
            notes.push(format!(
                "корпус: пустой диапазон кадров (image_base={}, image_count={}, в спрайте {total})",
                ranges.info.image_base, ranges.info.image_count
            ));
        }

        let body: Vec<&SpriteFrame> = ranges.body.clone().map(|i| &sheet.frames[i]).collect();

        if let Some(first) = body.first() {
            sprite_width = u32::from(first.width);
            sprite_height = u32::from(first.height);

            let sheet_image = sprite_strip(&body, palette);
            let (sheet_width, sheet_height) = strip_dimensions(&sprite_meta(&body));

            files.png("sprites/sheet.png", &sheet_image);

            sprite_json = Some(json!({
                "unit": unit.token,
                "sprite_resource": unit.sprite,
                "data_resource": unit.data,
                "image_base": ranges.info.image_base,
                "image_count": ranges.info.image_count,
                "turret_image_base": ranges.info.turret_image_base,
                "turret_image_count": ranges.info.turret_image_count,
                "firing_image_base": ranges.info.firing_image_base,
                "firing_image_count": ranges.info.firing_image_count,
                "connector_image_base": ranges.info.connector_image_base,
                "connector_image_count": ranges.info.connector_image_count,
                "angle_offsets": ranges.info.angle_offsets
                    .iter()
                    .map(|(dx, dy)| [*dx, *dy])
                    .collect::<Vec<[i8; 2]>>(),
                "sheet_image_count": total,
                "sheet": {
                    "file": "sheet.png",
                    "width": sheet_width,
                    "height": sheet_height,
                    "frames": body.len(),
                    "layout": "horizontal_strip_by_hotspot",
                },
                "frame_size": [sprite_width, sprite_height],
                "hotspot": [
                    body[0].hotx,
                    body[0].hoty,
                ],
                "dirs": {
                    "sprites": ranges.body.clone().count(),
                    "turret": ranges.turret.clone().count(),
                    "firing": ranges.firing.clone().count(),
                    "connectors": ranges.connectors.clone().count(),
                },
                "palette": "COLOR.PAL (6-bit * 4)",
                "frames": collect_frames_json(sheet, &ranges),
            }));
        }
    }

    // --- shadow ---------------------------------------------------------
    let shadow_sheet: Option<ShadowSheet> = match &unit.shadow {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => match decode_shadow(bytes) {
                Ok(sheet) => Some(sheet),
                Err(error) => {
                    notes.push(format!("тень {tag}: {error}"));

                    None
                }
            },
            Err(error) => {
                notes.push(format!("тень {tag}: {error}"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: shadow = INVALID_ID (тени нет)".to_string());

            None
        }
    };

    let mut shadow_json = Value::Null;

    if let Some(sheet) = &shadow_sheet {
        for (frame_index, frame) in sheet.frames.iter().enumerate() {
            files.png(
                format!("shadow/frame_{frame_index:03}.png"),
                &shadow_frame_image(frame),
            );
            shadow_frames += 1;
        }

        if let Some(first) = sheet.frames.first() {
            shadow_json = json!({
                "resource": unit.shadow,
                "dir": "shadow",
                "frames": sheet.len(),
                "frame_size": [first.width, first.height],
                "hotspot": [first.hotx, first.hoty],
            });
        }
    }

    if let Some(json) = sprite_json.as_mut() {
        json["shadow"] = shadow_json.clone();
    }

    // --- portrait -------------------------------------------------------
    let mut portrait_source = PortraitSource::None;
    let mut portrait_width = 0;
    let mut portrait_height = 0;
    let mut portrait_scale = 0;

    if let Some(tag) = &unit.portrait {
        match archive.read(tag) {
            Ok(bytes) => match BigImage::decode(bytes) {
                Ok(image) => {
                    let portrait = big_image_image(&image, window);

                    portrait_width = portrait.width;
                    portrait_height = portrait.height;
                    portrait_source = PortraitSource::Resource;

                    if (portrait.width, portrait.height) != (PORTRAIT_WIDTH, PORTRAIT_HEIGHT) {
                        notes.push(format!(
                            "портрет {tag}: размер {}×{} вместо {PORTRAIT_WIDTH}×{PORTRAIT_HEIGHT}",
                            portrait.width, portrait.height
                        ));
                    }

                    files.png("portrait.png", &portrait);
                }
                Err(error) => notes.push(format!("портрет {tag}: {error}")),
            },
            Err(error) => notes.push(format!("портрет {tag}: {error}")),
        }
    }

    if portrait_source == PortraitSource::None {
        let mut made_fallback = false;

        if let Some(sheet) = &sprite_sheet {
            let ranges = FrameRanges::new(frame_info.unwrap_or_default(), sheet.len());

            if let Some(frame) = ranges.body.clone().next().map(|i| &sheet.frames[i]) {
                let portrait = portrait_fallback(frame, palette);

                portrait_width = portrait.width;
                portrait_height = portrait.height;
                portrait_scale = fallback_scale(frame);
                portrait_source = PortraitSource::Fallback;
                made_fallback = true;

                files.png("portrait.png", &portrait);
                notes.push(format!(
                    "портрет: P_* нет — fallback «первый кадр спрайта ×{portrait_scale}»"
                ));
            }
        }

        if !made_fallback {
            notes.push("портрет: нет ни P_*, ни спрайта — portrait.png не создан".to_string());
        }
    }

    // --- FLC animation --------------------------------------------------
    let mut flc_file = None;
    let mut flc_frames = 0;

    if let Some(tag) = &unit.flics {
        match export_animation(archive, options, tag, &mut files, &mut notes) {
            Ok((file, frames)) => {
                flc_file = Some(file);
                flc_frames = frames;
            }
            Err(error) => notes.push(format!("FLC {tag}: {error:#}")),
        }
    } else {
        notes.push("SC_UNITS: flics_animation = INVALID_ID (анимации нет)".to_string());
    }

    // --- sprite.json / unit.json ---------------------------------------
    if let Some(sprite_json) = &sprite_json {
        files.json("sprites/sprite.json", sprite_json);
    }

    let animation_json = if flc_frames > 0 {
        json!({
            "dir": "animation",
            "frames": flc_frames,
            "gif": "animation/animation.gif",
            "source_file": flc_file,
            "first_frame": "animation/frame_000.png",
        })
    } else {
        Value::Null
    };
    let portrait_file = if portrait_source == PortraitSource::None {
        Value::Null
    } else {
        json!("portrait.png")
    };
    // Sprite files exist only if the sprite was really exported (`MASTER` — no).
    let (sheet_file, sprite_json_file) = if sprite_json.is_some() {
        (json!("sprites/sheet.png"), json!("sprites/sprite.json"))
    } else {
        (Value::Null, Value::Null)
    };
    let kind = if building { "building" } else { "mobile" };

    let unit_json = json!({
        "token": unit.token,
        "unit_type": unit_type,
        "name": name,
        "kind": kind,
        "flags": {
            "building": building,
            "stationary": flags & max_core::enums::unit_flags::STATIONARY != 0,
            "mobile_land": flags & max_core::enums::unit_flags::MOBILE_LAND_UNIT != 0,
            "mobile_air": flags & max_core::enums::unit_flags::MOBILE_AIR_UNIT != 0,
            "mobile_sea": flags & max_core::enums::unit_flags::MOBILE_SEA_UNIT != 0,
            "turret_sprite": flags & max_core::enums::unit_flags::TURRET_SPRITE != 0,
            "spinning_turret": flags & max_core::enums::unit_flags::SPINNING_TURRET != 0,
        },
        "sources": {
            "sprite": unit.sprite,
            "shadow": unit.shadow,
            "data": unit.data,
            "portrait": unit.portrait,
            "flics": unit.flics,
        },
        "sprite": {
            "dir": "sprites",
            "sheet": sheet_file,
            "sprite_json": sprite_json_file,
            "frames_body": body_frames,
            "frames_turret": turret_frames,
            "frames_firing": firing_frames,
            "frames_connectors": connector_frames,
            "frames_shadow": shadow_frames,
            "frame_width": sprite_width,
            "frame_height": sprite_height,
        },
        "portrait": {
            "file": portrait_file,
            "source": portrait_source.as_str(),
            "resource": unit.portrait,
            "width": portrait_width,
            "height": portrait_height,
            "scale": portrait_scale,
            "palette": "window (FRAMEPIC)",
        },
        "animation": animation_json,
        "notes": notes.clone(),
    });

    files.json("unit.json", &unit_json);

    // --- writing to disk ------------------------------------------------
    let class = Class::of(&unit.token);
    let dir = options.class_root(class).join(&unit.token);
    let (pngs, bytes) = sync_unit_dir(&dir, &files)?;

    Ok(UnitReport {
        token: unit.token.clone(),
        class,
        unit_type,
        name,
        building,
        sprite_tag: unit.sprite.clone(),
        shadow_tag: unit.shadow.clone(),
        portrait_tag: unit.portrait.clone(),
        flc_tag: unit.flics.clone(),
        body_frames,
        turret_frames,
        firing_frames,
        connector_frames,
        shadow_frames,
        portrait_source,
        portrait_width,
        portrait_height,
        flc_file,
        flc_frames,
        sprite_width,
        sprite_height,
        pngs,
        bytes,
        notes,
    })
}

/// JSON records about the exported frames of all four kinds.
fn collect_frames_json(sheet: &SpriteSheet, ranges: &FrameRanges) -> Vec<Value> {
    let mut frames = Vec::new();

    for (dir, range) in [
        ("sprites", &ranges.body),
        ("turret", &ranges.turret),
        ("firing", &ranges.firing),
        ("connectors", &ranges.connectors),
    ] {
        for frame_index in range.clone() {
            let frame = &sheet.frames[frame_index];

            frames.push(json!({
                "dir": dir,
                "file": format!("{dir}/frame_{frame_index:03}.png"),
                "sheet_index": frame_index,
                "width": frame.width,
                "height": frame.height,
                "hotx": frame.hotx,
                "hoty": frame.hoty,
                "opaque_pixels": frame.opaque_pixels(),
            }));
        }
    }

    frames
}

/// FLC export: PNG frames, `animation.gif`, a copy of the `.FLC`.
fn export_animation(
    archive: &ResArchive,
    options: &ExportOptions,
    tag: &str,
    files: &mut UnitFiles,
    notes: &mut Vec<String>,
) -> Result<(String, usize)> {
    let bytes = archive
        .read(tag)
        .map_err(|error| anyhow!("ресурс {tag}: {error}"))?;
    let reference = max_assets::res::parse_file_ref(bytes)
        .ok_or_else(|| anyhow!("ресурс {tag}: не ссылка на файл"))?;
    let path = find_flc(&options.flc_dir, reference)
        .ok_or_else(|| anyhow!("файл {reference} не найден в {}", options.flc_dir.display()))?;

    let flic = Flic::open(&path).map_err(|error| anyhow!("{}: {error}", path.display()))?;
    let frames = flic
        .decode_all()
        .map_err(|error| anyhow!("{}: {error}", path.display()))?;

    if frames.is_empty() {
        bail!("{}: ни одного кадра", path.display());
    }

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_uppercase())
        .unwrap_or_else(|| reference.to_uppercase());
    let speed_ms = flic.speed_ms();
    let delay = gif::delay_from_ms(speed_ms);
    let first_palette = flic_palette(&frames[0].palette);
    let mut local_palettes: Vec<Option<[[u8; 3]; 256]>> = Vec::with_capacity(frames.len());

    for (index, frame) in frames.iter().enumerate() {
        let colors = flic_palette(&frame.palette);
        let image = flic_frame_image(frame, &colors);

        files.png(format!("animation/frame_{index:03}.png"), &image);

        // A local color table — only if the palette differs from frame 0.
        local_palettes.push(if frame.palette == frames[0].palette {
            None
        } else {
            Some(colors)
        });
    }

    let width = u16::try_from(frames[0].width).unwrap_or(u16::MAX);
    let height = u16::try_from(frames[0].height).unwrap_or(u16::MAX);
    let gif_frames: Vec<GifFrame<'_>> = frames
        .iter()
        .zip(local_palettes.iter())
        .map(|(frame, local)| GifFrame {
            indices: &frame.pixels,
            local_palette: local.as_ref(),
            delay_cs: delay,
        })
        .collect();

    files.raw(
        "animation/animation.gif",
        gif::encode(width, height, &first_palette, &gif_frames),
    );
    files.raw(
        format!("animation/{file_name}"),
        fs::read(&path).with_context(|| format!("копия {}", path.display()))?,
    );

    if speed_ms == 0 {
        notes.push(format!(
            "{file_name}: speed = 0 в заголовке FLC — GIF идёт с задержкой {delay} (1/100 с)"
        ));
    }

    Ok((file_name, frames.len()))
}

/// Looks up the FLC file in the directory case-insensitively (`tank03.flc` → `TANK03.FLC`).
pub fn find_flc(dir: &Path, reference: &str) -> Option<PathBuf> {
    let wanted = reference.to_uppercase();
    let direct = dir.join(&wanted);

    if direct.is_file() {
        return Some(direct);
    }

    for entry in fs::read_dir(dir).ok()?.flatten() {
        if entry.file_name().to_string_lossy().to_uppercase() == wanted {
            return Some(entry.path());
        }
    }

    None
}

// ---------------------------------------------------------------------------
// Writing and syncing the directory
// ---------------------------------------------------------------------------

/// Writes the unit files and deletes everything not in the set.
///
/// Returns `(how many PNGs, how many bytes)`.
fn sync_unit_dir(dir: &Path, files: &UnitFiles) -> Result<(usize, u64)> {
    let expected: HashSet<PathBuf> = files
        .files
        .iter()
        .map(|(relative, _)| dir.join(relative))
        .collect();

    if dir.exists() {
        remove_stale(dir, &expected)?;
    }

    fs::create_dir_all(dir).with_context(|| format!("создание {}", dir.display()))?;

    let mut pngs = 0;
    let mut bytes = 0;

    for (relative, data) in &files.files {
        let path = dir.join(relative);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("создание {}", parent.display()))?;
        }

        write_with_retry(&path, data)?;

        if relative.ends_with(".png") {
            pngs += 1;
        }

        bytes += data.len() as u64;
    }

    Ok((pngs, bytes))
}

/// Deletes files outside `expected` and the emptied directories.
fn remove_stale(dir: &Path, expected: &HashSet<PathBuf>) -> Result<()> {
    let mut stack = vec![dir.to_path_buf()];
    let mut directories = Vec::new();

    while let Some(current) = stack.pop() {
        let entries =
            fs::read_dir(&current).with_context(|| format!("чтение {}", current.display()))?;

        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_dir() {
                directories.push(path.clone());
                stack.push(path);
            } else if !expected.contains(&path) {
                fs::remove_file(&path)
                    .with_context(|| format!("удаление устаревшего {}", path.display()))?;
            }
        }
    }

    directories.sort();
    directories.reverse();

    for path in directories {
        if fs::read_dir(&path)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
        {
            fs::remove_dir(&path)
                .with_context(|| format!("удаление пустого {}", path.display()))?;
        }
    }

    Ok(())
}

/// Removes from one class root (`units`/`effects`) everything that is not a directory
/// of a type of that class. The root `manifest.csv`/`README.md` live here too — we do
/// not touch them. The class root also holds the viewer's per-tag directories
/// (`units/sprites/`, `units/portraits/`, `effects/sprites/`): they belong to the
/// other exporter and are preserved.
fn remove_stale_unit_dirs(units_root: &Path, units: &[UnitReport]) -> Result<()> {
    /// Directories of the viewer inside a class root (`max-resources-viewer`).
    const VIEWER_DIRS: [&str; 2] = ["sprites", "portraits"];

    let expected: HashSet<&str> = units.iter().map(|unit| unit.token.as_str()).collect();
    let entries =
        fs::read_dir(units_root).with_context(|| format!("чтение {}", units_root.display()))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();

        if path.is_dir() {
            if !expected.contains(name.as_str()) && !VIEWER_DIRS.contains(&name.as_str()) {
                fs::remove_dir_all(&path)
                    .with_context(|| format!("удаление устаревшего {}", path.display()))?;
            }
        } else if !matches!(name.as_str(), "manifest.csv" | "README.md") {
            fs::remove_file(&path)
                .with_context(|| format!("удаление лишнего файла {}", path.display()))?;
        }
    }

    Ok(())
}

/// File writing with retries: Windows antivirus/indexer sometimes keeps a file
/// open right after it is created (`os error 1224`).
fn write_with_retry(path: &Path, data: &[u8]) -> Result<()> {
    let mut last = None;

    for attempt in 0..6u64 {
        match fs::write(path, data) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(120 * (attempt + 1)));
            }
        }
    }

    Err(anyhow!(
        "запись {}: {}",
        path.display(),
        last.map(|error| error.to_string())
            .unwrap_or_else(|| "неизвестная ошибка".to_string())
    ))
}

// ---------------------------------------------------------------------------
// manifest.csv and README.md
// ---------------------------------------------------------------------------

/// Escapes a CSV field (quotes only if it contains a separator).
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// `manifest.csv` — one row per unit type.
fn write_manifest(path: &Path, report: &ExportReport) -> Result<()> {
    let mut out = String::from(
        "token,unit_type,name,dir,building,sprite,shadow,portrait,flics,body_frames,turret_frames,firing_frames,connector_frames,shadow_frames,portrait_present,portrait_source,portrait_width,portrait_height,flc_present,flc_frames,flc_file,sprite_width,sprite_height,pngs,bytes,notes\n",
    );

    for unit in &report.units {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_field(&unit.token),
            unit.unit_type,
            csv_field(&unit.name),
            csv_field(&format!("{}/{}", unit.class.dir(), unit.token)),
            u8::from(unit.building),
            csv_field(unit.sprite_tag.as_deref().unwrap_or("")),
            csv_field(unit.shadow_tag.as_deref().unwrap_or("")),
            csv_field(unit.portrait_tag.as_deref().unwrap_or("")),
            csv_field(unit.flc_tag.as_deref().unwrap_or("")),
            unit.body_frames,
            unit.turret_frames,
            unit.firing_frames,
            unit.connector_frames,
            unit.shadow_frames,
            u8::from(unit.portrait_source != PortraitSource::None),
            unit.portrait_source.as_str(),
            unit.portrait_width,
            unit.portrait_height,
            u8::from(unit.flc_frames > 0),
            unit.flc_frames,
            csv_field(unit.flc_file.as_deref().unwrap_or("")),
            unit.sprite_width,
            unit.sprite_height,
            unit.pngs,
            unit.bytes,
            csv_field(&unit.notes.join("; ")),
        ));
    }

    fs::write(path, out).with_context(|| format!("запись {}", path.display()))?;

    Ok(())
}

/// The class `README.md` — what was exported, how to regenerate it, statistics.
fn write_readme(path: &Path, report: &ExportReport, class: Class) -> Result<()> {
    let (body, turret, firing, connectors, shadow) = report.frame_totals();
    let without_portrait = report.tokens_without_portrait();
    let without_portrait_png = report.tokens_without_portrait_png();
    let without_animation = report.tokens_without_animation();
    let buildings = report.units.iter().filter(|unit| unit.building).count();
    let mobile = report.units.len() - buildings;
    let payload = report.pngs;
    let dir = class.dir();
    let sample = report
        .units
        .first()
        .map(|unit| unit.token.as_str())
        .unwrap_or("TANK");

    let (title, intro) = match class {
        Class::Units => (
            "the per-unit M.A.X. reference export",
            "The \"one directory per unit type\" export: the hull sprites, the turret, the shot,\n\
the connectors, the shadow, the `P_*` portrait and the FLC animation — everything the\n\
game takes for a specific type through `SC_UNITS` (`sprite` / `shadow` / `portrait` /\n\
`data` / `flics_animation`).\n\n\
The effect types (explosions, smoke, rockets/projectiles, debris) live in\n\
`game-assets/effects/` with the same layout: one exporter, one `SC_UNITS` check.\n\n",
        ),
        Class::Effects => (
            "the M.A.X. effect reference export",
            "The effect `UnitType`s: the explosions (`LNDEXPLD`, `HITEXPLD`, `BLDEXPLD`,\n\
`AIREXPLD`, `SEAEXPLD`), the smoke (`RKTSMOKE`), the rockets and projectiles (`ROCKET`,\n\
`TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`) and the debris (`LRGRUBLE`,\n\
`SMLRUBLE`, `LRGCONES`, …). They are ordinary `UnitType`s in the original data —\n\
the simulation spawns them — but they carry no `SC_UNITS` portrait and no FLC, so a\n\
directory holds the sprite frames, the shadow and a fallback portrait frame.\n\n\
The units live in `game-assets/units/` with the same layout: one exporter, one\n\
`SC_UNITS` check.\n\n",
        ),
    };

    let mut out = String::new();

    out.push_str(&format!("# game-assets/{dir} — {title}\n\n{intro}"));
    out.push_str("```text\n");
    out.push_str(&format!("game-assets/{dir}/\n"));
    out.push_str("├── README.md            this file (in git)\n");
    out.push_str("├── manifest.csv         a row per type: tags, frames, the portrait, FLC (in git)\n");
    out.push_str(&format!("├── {sample}/\n"));
    out.push_str("│   ├── sprites/       frame_XXX.png (the frames), sheet.png (the strip), sprite.json\n");
    match class {
        Class::Units => {
            out.push_str("│   ├── turret/        the turret frames (if any)\n");
            out.push_str("│   ├── firing/        the shot frames (if any)\n");
            out.push_str("│   ├── connectors/    the connector frames (if any)\n");
            out.push_str("│   ├── shadow/        the S_* shadow frames\n");
            out.push_str("│   ├── portrait.png   P_* 300×240 (the window palette) or a fallback\n");
            out.push_str("│   ├── animation/     frame_000.png…, animation.gif, a copy of the .FLC\n");
            out.push_str("│   └── unit.json      the type/name/flags/sources/sizes/animation\n");
        }
        Class::Effects => {
            out.push_str("│   ├── shadow/        the S_* shadow frames (where the type has one)\n");
            out.push_str("│   ├── portrait.png   the fallback frame (the first sprite frame, ×S on black)\n");
            out.push_str("│   └── unit.json      the type/name/flags/sources/sizes\n");
        }
    }
    out.push_str("└── …\n");
    out.push_str("```\n\n");
    out.push_str(&format!(
        "The `<TAG>/` directories are the export itself: they are not committed to git\n\
(`.gitignore` → `game-assets/{dir}/*/`), because they are regenerated from the game\n\
data. `README.md` and `manifest.csv` are committed.\n\n"
    ));

    out.push_str("## How to regenerate\n\n");
    out.push_str("From the repository root:\n\n");
    out.push_str("```sh\n");
    out.push_str("cd qa/tools/max-resources-exporter\n");
    out.push_str("cargo run --release\n");
    out.push_str("```\n\n");
    out.push_str(
        "The default paths are relative to the tool directory (three levels below the\n\
repository root): `../../../origins/max-original/MAX.RES`,\n\
`../../../origins/max-original/COLOR.PAL`, `../../../origins/max-original/*.FLC`,\n\
`../../../game-client/crates/max_app/data/cargo_unit_data.json`,\n\
`../../../origins/max-cpp-port/assets/PATCHES.RES` for the `SC_UNITS` cross-check,\n\
the output — `../../../game-assets` (both class roots). Any path is overridden by a\n\
flag:\n\n",
    );
    out.push_str("```sh\n");
    out.push_str("cargo run --release -- \\\n");
    out.push_str("  --res ../../../origins/max-original/MAX.RES \\\n");
    out.push_str("  --pal ../../../origins/max-original/COLOR.PAL \\\n");
    out.push_str("  --flc-dir ../../../origins/max-original \\\n");
    out.push_str("  --units ../../../game-client/crates/max_app/data/cargo_unit_data.json \\\n");
    out.push_str("  --patches ../../../origins/max-cpp-port/assets/PATCHES.RES \\\n");
    out.push_str("  --out ../../../game-assets \\\n");
    out.push_str("  --only TANK,MININGST\n");
    out.push_str("```\n\n");
    out.push_str(
        "Without `--patches` the `SC_UNITS` cross-check is skipped (the mapping is still\n\
read from `cargo_unit_data.json`). A repeated run is **idempotent**: the files are\n\
rewritten with the same bytes, and everything extra in the type directories (and\n\
the directories of types absent among the 93) is deleted — no garbage remains.\n\n",
    );

    out.push_str("## The last export statistics\n\n");
    out.push_str("| Metric | Value |\n|---|---:|\n");
    out.push_str(&format!("| The types in `{dir}/` | **{}** |\n", report.units.len()));
    out.push_str(&format!("| — buildings / mobile | {buildings} / {mobile} |\n"));
    out.push_str(&format!("| Directories in `{dir}/` | {} |\n", report.units.len()));
    out.push_str(&format!("| The PNGs total | **{payload}** |\n"));
    out.push_str(&format!(
        "| The directory volume | {:.1} MB |\n",
        report.bytes as f64 / (1024.0 * 1024.0)
    ));
    out.push_str(&format!("| The hull frames | {body} |\n"));
    out.push_str(&format!("| The turret frames | {turret} |\n"));
    out.push_str(&format!("| The shot frames | {firing} |\n"));
    out.push_str(&format!("| The connector frames | {connectors} |\n"));
    out.push_str(&format!("| The shadow frames | {shadow} |\n"));
    out.push_str(&format!(
        "| The `P_*` portraits (300×240) | **{}** |\n",
        report.portraits()
    ));
    out.push_str(&format!(
        "| The fallback portraits (a sprite frame) | {} |\n",
        report.portrait_fallbacks()
    ));
    out.push_str(&format!(
        "| The types without `portrait.png` at all | {} |\n",
        report.tokens_without_portrait_png().len()
    ));
    out.push_str(&format!(
        "| The types with an FLC animation | **{}** ({} different `.FLC`) |\n",
        report.animations(),
        report.flc_files()
    ));
    out.push_str(&format!(
        "| The types without an animation | {} |\n",
        without_animation.len()
    ));
    out.push_str(&format!(
        "| The `SC_UNITS` cross-check | {} |\n\n",
        match &report.sc_units {
            Some(check) if check.is_ok() => {
                format!("✔ {} entries, {} fields", check.units, check.fields)
            }
            Some(check) => format!("✘ {} mismatches", check.mismatches.len()),
            None => "not performed (`--patches` not found)".to_string(),
        }
    ));

    out.push_str("### Who has no `P_*` portrait\n\n");
    out.push_str(
        "The service and \"common\" types (debris, covers, explosions, rockets, `WALDO`): in\n\
`SC_UNITS` they have `portrait = INVALID_ID`. For them `portrait.png` is a fallback from\n\
the first sprite frame, scaled by an integer factor on a black background\n\
(`unit.json` → `portrait.source = \"fallback\"`, `portrait.scale`).\n\n",
    );
    if without_portrait.is_empty() {
        out.push_str("None in this class.\n\n");
    } else {
        out.push_str(&format!(
            "{} type(s): `{}`\n\n",
            without_portrait.len(),
            without_portrait.join("`, `")
        ));
    }

    if !without_portrait_png.is_empty() {
        out.push_str(&format!(
            "Entirely without `portrait.png` (neither `P_*` nor a sprite for the fallback —\n\
a type cut out of the game): `{}` — only `unit.json` in its directory.\n\n",
            without_portrait_png.join("`, `")
        ));
    }

    out.push_str("### Who has no FLC animation\n\n");
    out.push_str(
        "Most of them have `flics_animation = INVALID_ID` (the effects, rockets, debris,\n\
`HARVSTER`, `WALDO`); `MASTER` has the `F_MASTER` tag, but the resource itself (and the\n\
file) is absent from the game data. Such types have no `animation/` directory\n\
(in `unit.json` → `animation: null`).\n\n",
    );
    if without_animation.is_empty() {
        out.push_str("None in this class.\n\n");
    } else {
        out.push_str(&format!(
            "{} type(s): `{}`\n\n",
            without_animation.len(),
            without_animation.join("`, `")
        ));
    }

    out.push_str("## How it works\n\n");
    out.push_str(concat!(
        "* **The sprites** — `max_assets::sprite`, the multi-frame RLE from `MAX.RES`.\n",
        "  The hull frames come by `image_base..+image_count` from `D_*`\n",
        "  (`max_assets::sprite::FrameInfo`), the turret/shot/connectors — by\n",
        "  `turret_image_base`/`firing_image_base`/`connector_image_base` from the same\n",
        "  `D_*`. The pixels — the `COLOR.PAL` indices (6-bit → ×4), the skipped RLE\n",
        "  pixels are transparent.\n",
        "* **The strip** `sprites/sheet.png` — the horizontal hull-frame layout by the hot\n",
        "  point, as in `game-assets/README.md` §\"The frame strip\" (for\n",
        "  `INFANTRY`/`COMMANDO` it is up to ~25 000 px wide: 200 frames, the cell extends\n",
        "  by the hot point).\n",
        "* **The shadow** `S_*` — a mask: black, the alpha 160.\n",
        "* **The portrait** `P_*` — a 300×240 big image; the indices are converted by the\n",
        "  **window palette** (`FRAMEPIC`), like the port's `CargoMenu`/`BuildMenu`\n",
        "  (`WindowManager_LoadBigImage(..., palette_from_image = false)`). The `P_*` own\n",
        "  palette differs from the window palette by units in the low bits — the picture is\n",
        "  the same.\n",
        "* **The FLC** — `F_*` from `MAX.RES` is a file reference (`tank03.flc`); the frames\n",
        "  are decoded by `max_assets::flic` and written as PNGs by the frame's own\n",
        "  `COLOR_256` palette, `animation.gif` is assembled by its own GIF89a encoder\n",
        "  (`src/gif.rs`: LZW + the per-frame local palettes), the source `.FLC` is copied\n",
        "  next to it.\n",
        "* **`sprite.json`** — 1:1 with `FrameInfo`: `image_base`, `image_count`,\n",
        "  `turret_image_*`, `firing_image_*`, `connector_image_*`, `angle_offsets`,\n",
        "  plus the sizes/hot points of every exported frame and the strip dimensions.\n\n",
    ));

    out.push_str("## The checks\n\n");
    out.push_str(
        "`cargo test` in `qa/tools/max-resources-exporter` (the numbers — see the\n\
\"The last export statistics\" table above):\n\n",
    );
    out.push_str(concat!(
        "* the counters: 93 directories across both class roots (all `UnitType`), the\n",
        "  number of `P_*` portraits, the fallback portraits and the FLC types are checked\n",
        "  against the real data;\n",
        "* the PNG sizes match the sprite frames, `portrait.png` — 300×240;\n",
        "* `sprite.json` matches `D_*` (`image_base`/`image_count`/\n",
        "  `turret_*`/`firing_*`/`connector_*`/`angle_offsets`) and the exported-frame\n",
        "  count of each of the 92 sprite types;\n",
        "* `animation.gif` is a real GIF89a (the block parse + the FLC frame count);\n",
        "* a repeated export gives the same bytes and leaves no garbage.\n",
    ));

    fs::write(path, out).with_context(|| format!("запись {}", path.display()))?;

    Ok(())
}

/// Summary for stdout.
pub fn summary(report: &ExportReport) -> String {
    let (body, turret, firing, connectors, shadow) = report.frame_totals();
    let mut out = String::new();

    out.push_str(&format!(
        "типов: {} (юнитов {}, эффектов {}; зданий {}, мобильных {}), PNG: {}, {:.1} МБ\n",
        report.units.len(),
        report.class_units(Class::Units).len(),
        report.class_units(Class::Effects).len(),
        report.units.iter().filter(|unit| unit.building).count(),
        report.units.iter().filter(|unit| !unit.building).count(),
        report.pngs,
        report.bytes as f64 / (1024.0 * 1024.0)
    ));
    out.push_str(&format!(
        "кадры: корпус {body}, башня {turret}, выстрел {firing}, коннекторы {connectors}, тень {shadow}\n"
    ));
    out.push_str(&format!(
        "портреты: {} P_* + {} fallback; анимации: {} типов / {} файлов FLC, без анимации: {}\n",
        report.portraits(),
        report.portrait_fallbacks(),
        report.animations(),
        report.flc_files(),
        report.tokens_without_animation().len()
    ));

    if let Some(check) = &report.sc_units {
        out.push_str(&format!(
            "SC_UNITS: {} записей, {} полей сверено\n",
            check.units, check.fields
        ));
    }

    for error in &report.errors {
        out.push_str(&format!("  ошибка: {error}\n"));
    }

    out
}
