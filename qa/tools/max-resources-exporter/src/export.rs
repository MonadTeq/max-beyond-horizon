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
use max_assets::sprite::{
    decode_shadow, decode_sprite, FrameInfo, ShadowSheet, SpriteFrame, SpriteSheet,
};
use max_render::palette::Palette;
use serde_json::{json, Value};

use crate::gif::{self, GifFrame};
use crate::names::display_name;
use crate::png::{encode_auto, RgbaImage};
use crate::render::{
    big_image_image, fallback_scale, flic_frame_image, flic_palette, portrait_fallback,
    preview_frame_image, preview_frame_indices, shadow_frame_image, sprite_frame_image,
    sprite_meta, sprite_strip, strip_dimensions, window_palette, PORTRAIT_HEIGHT, PORTRAIT_WIDTH,
    PREVIEW_FPS, PREVIEW_SIZE,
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
        self.units.iter().filter(|unit| unit.flc_frames > 0).count()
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

// The `export` body is split by concern into private child modules (HR-2.2):
// the per-type export, the FLC animation, the directory sync and the reports.
// Their public items are re-exported below, so the `crate::export::*` paths are
// unchanged.
mod animations;
mod files;
mod reports;
mod units;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::animations::find_flc;
pub use self::reports::summary;

// Internal entry points shared between the parent and the children.
use self::animations::export_animation;
use self::files::{remove_stale_unit_dirs, sync_unit_dir};
use self::reports::{write_manifest, write_readme};
use self::units::export_unit;
