//! Classification of MAX.RES records: kind, category, metadata, non-images.
//!
//! Order of the decoder probes (tag-aware, so that formats which are structurally
//! similar are not confused):
//!
//! 1. cursor — only the [`max_assets::CURSOR_RESOURCES`] tags and the exact size
//!    `8 + w*h*frames` (otherwise `HANDPTR` is indistinguishable from a simple image);
//! 2. shadow — only `S_*`, the [`max_assets::decode_shadow`] decoder;
//! 3. simple image — [`SimpleImage`] and the **exact** size `8 + w*h`
//!    (the decoder tolerates a tail, but in the real MAX.RES all 649 simple images
//!    fit exactly);
//! 4. sprite — [`max_assets::decode_sprite`] (it checks every frame/row itself);
//! 5. big image — [`BigImage`] (RLE; its own 776-byte palette header);
//! 6. shadow/cursor — a fallback for non-standard tags.
//!
//! If no decoder fits — `NonImage`: an ASCIIZ file reference
//! (`*.spw`/`*.wrl`/`*.flc`/`*.msc`/`*.mve`), a TTF (`FONT_*`), text/a script
//! (`ATTRIBS`, `CLANATRB`, `TIPS`, …) or binary data (`D_*`).

use std::collections::{BTreeMap, HashSet};

use max_assets::cursor::{CursorDescriptor, CURSOR_RESOURCES};
use max_assets::image::{BigImage, SimpleImage};
use max_assets::res::{parse_file_ref, ResArchive, ResEntry};
use max_assets::sprite::{decode_shadow, decode_sprite};

/// What kind of image (or non-image) the record holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// `ImageSimpleHeader`: the COLOR.PAL palette, no RLE.
    Simple,
    /// `ImageBigHeader`: its own palette + per-row RLE.
    Big,
    /// A multi-frame sprite (units/buildings/icons).
    Sprite,
    /// A multi-frame `S_*` shadow — a darkening mask.
    Shadow,
    /// `Cursor_Descriptor`: the frames are stacked vertically.
    Cursor,
    /// Not an image: a reference, TTF, text, data.
    NonImage,
}

impl Kind {
    /// A short name for the UI/manifest.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Big => "big",
            Self::Sprite => "sprite",
            Self::Shadow => "shadow",
            Self::Cursor => "cursor",
            Self::NonImage => "non-image",
        }
    }

    /// It is an image (there is something to export).
    pub const fn is_image(self) -> bool {
        !matches!(self, Self::NonImage)
    }
}

/// Export category — the class directory of the reference export.
///
/// The classes split the `MAX.RES` images by what they are in the game:
/// static interface art, interface widgets, unit art, effect art, unit
/// portraits and the non-interface misc pictures ([`Category::dir`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Static interface art: window chrome, panels, backgrounds, bars, counters.
    UiPanels,
    /// Interface widgets: buttons, toggles, arrows, sliders and cursors.
    UiControls,
    /// Unit/building sprites and their shadows (COMMTWR…WALDO, `S_*`).
    Units,
    /// Effect sprites: explosions, smoke, rockets/projectiles and debris.
    Effects,
    /// Unit portraits: the `P_*`/`A_*` big images (300×240 / 200×128).
    Portraits,
    /// Non-interface misc art: icons, markers, planet pictures, logos.
    Misc,
    /// Not an image (does not go into the export tree).
    NonImage,
}

impl Category {
    /// The class directory relative to the export root (`None` for non-images).
    pub const fn dir(self) -> Option<&'static str> {
        match self {
            Self::UiPanels => Some("ui/panels"),
            Self::UiControls => Some("ui/controls"),
            Self::Units => Some("units/sprites"),
            Self::Effects => Some("effects/sprites"),
            Self::Portraits => Some("units/portraits"),
            Self::Misc => Some("misc"),
            Self::NonImage => None,
        }
    }

    /// A caption for the UI, the manifest and the report.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UiPanels => "ui/panels",
            Self::UiControls => "ui/controls",
            Self::Units => "units/sprites",
            Self::Effects => "effects/sprites",
            Self::Portraits => "units/portraits",
            Self::Misc => "misc",
            Self::NonImage => "non-image",
        }
    }
}

/// The kind of non-image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NonImageKind {
    /// An ASCIIZ reference to `*.spw` (RIFF/WAVE next to MAX.RES).
    WavRef,
    /// An ASCIIZ reference to `*.wrl` (map).
    WrlRef,
    /// An ASCIIZ reference to `*.flc` (animation).
    FlcRef,
    /// An ASCIIZ reference to `*.msc` (music).
    MscRef,
    /// An ASCIIZ reference to `*.mve` (video).
    MveRef,
    /// A TrueType/OpenType font (`FONT_*` in PATCHES.RES).
    Ttf,
    /// A text script/INI (`;`/`[` at the start).
    Script,
    /// Text (help/hints).
    Text,
    /// Binary data (`D_*` — tables, SC_* in PATCHES.RES).
    Data,
}

impl NonImageKind {
    /// A short name for the UI/report.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WavRef => "wav-ref",
            Self::WrlRef => "wrl-ref",
            Self::FlcRef => "flc-ref",
            Self::MscRef => "msc-ref",
            Self::MveRef => "mve-ref",
            Self::Ttf => "ttf",
            Self::Script => "script",
            Self::Text => "text",
            Self::Data => "data",
        }
    }
}

/// Metadata of a single frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameMeta {
    /// Frame width.
    pub width: u16,
    /// Frame height.
    pub height: u16,
    /// Hotspot/anchor along x.
    pub hot_x: i16,
    /// Hotspot/anchor along y.
    pub hot_y: i16,
}

/// Palette source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteSource {
    /// The system palette `COLOR.PAL`.
    ColorPal,
    /// The palette inside the big image (768 bytes).
    Own,
    /// A non-image has no palette.
    None,
}

impl PaletteSource {
    /// A caption for the UI.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ColorPal => "COLOR.PAL",
            Self::Own => "own",
            Self::None => "-",
        }
    }
}

/// The full classification of one record.
#[derive(Debug, Clone)]
pub struct ResourceInfo {
    /// The ordinal number in the table (0-based).
    pub index: usize,
    /// The tag (a C string from the 8-byte field).
    pub name: String,
    /// Data offset from the start of the file.
    pub offset: u32,
    /// Data size in bytes.
    pub size: u32,
    /// The format.
    pub kind: Kind,
    /// Export category.
    pub category: Category,
    /// Width (first frame / image).
    pub width: i32,
    /// Height (first frame / image).
    pub height: i32,
    /// Frame count (1 for simple images).
    pub frame_count: usize,
    /// Frames (for the strip export); one for big/simple.
    pub frames: Vec<FrameMeta>,
    /// The palette.
    pub palette: PaletteSource,
    /// The transparent index (simple/big/cursor), if there is one.
    pub transparent: Option<u8>,
    /// The `ulx` of the simple/big header (hotspot x for a cursor).
    pub ulx: i16,
    /// The `uly` of the simple/big header (hotspot y for a cursor).
    pub uly: i16,
    /// The non-image subtype.
    pub non_image: Option<NonImageKind>,
    /// The file name from the link body (`tank1.spw`).
    pub file_ref: Option<String>,
    /// The first bytes of the body (hex metadata in the UI).
    pub first_bytes: Vec<u8>,
}

impl ResourceInfo {
    /// The export file name (`TANK_44x45_24f.png`).
    pub fn file_name(&self) -> String {
        let mut name = sanitize_tag(&self.name);
        name.push('_');
        name.push_str(&format!("{}x{}", self.width.max(0), self.height.max(0)));

        if self.frame_count > 1 {
            name.push_str(&format!("_{}f", self.frame_count));
        }
        if self.kind == Kind::Shadow {
            name.push_str("_mask");
        } else if self.kind == Kind::Big {
            name.push_str("_ownpal");
        }
        name.push_str(".png");
        name
    }

    /// Path relative to the export root (`ui/panels/...`).
    pub fn relative_path(&self) -> Option<String> {
        let dir = self.category.dir()?;
        Some(format!("{dir}/{}", self.file_name()))
    }

    /// A caption for the UI list.
    pub fn list_label(&self) -> String {
        if let Some(non_image) = self.non_image {
            format!(
                "{:<8} {:<5} {:<12} {}",
                self.name,
                "-",
                non_image.as_str(),
                "non-image"
            )
        } else {
            format!(
                "{:<8} {:<5} {:>4}x{:<4} {:>3}f  {}",
                self.name,
                self.kind.as_str(),
                self.width,
                self.height,
                self.frame_count,
                self.category.as_str()
            )
        }
    }

    /// The frame size range (`44x45..56x57`) or `—`.
    pub fn frame_size_range(&self) -> String {
        if self.frames.is_empty() {
            return "-".to_string();
        }

        let first = self.frames[0];
        let mut min_w = first.width;
        let mut max_w = first.width;
        let mut min_h = first.height;
        let mut max_h = first.height;

        for frame in &self.frames[1..] {
            min_w = min_w.min(frame.width);
            max_w = max_w.max(frame.width);
            min_h = min_h.min(frame.height);
            max_h = max_h.max(frame.height);
        }

        if min_w == max_w && min_h == max_h {
            format!("{min_w}x{min_h}")
        } else {
            format!("{min_w}x{min_h}..{max_w}x{max_h}")
        }
    }

    /// The first bytes as `74 61 6E 6B …`.
    pub fn first_bytes_hex(&self) -> String {
        self.first_bytes
            .iter()
            .take(16)
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The list of M.A.X. unit/building/effect sprites (`COMMTWR`…`WALDO`).
///
/// These are the `SPRITE` records of `MAX.RES` without the `I_*` icons: 92 names, including
/// explosions/rockets/mines (they are `UnitType`s in the original too). `S_*` shadows
/// are classified into the same category separately.
pub const UNIT_SPRITES: [&str; 92] = [
    "RADAR", "GUNTURRT", "ARTYTRRT", "ANTIMSSL", "ANTIAIR", "POWERSTN", "LIGHTPLT", "LANDPLT",
    "MININGST", "DEPOT", "WTRPLTFM", "CNCT_4W", "ADUMP", "FDUMP", "POWGEN", "LRGSLAB", "SMLSLAB",
    "LRGTAPE", "LRGCONES", "SMLTAPE", "SMLCONES", "LRGRUBLE", "SMLRUBLE", "BLOCK", "BRIDGE",
    "ROAD", "HABITAT", "GREENHSE", "GOLDSM", "AIRPLT", "SUPRTPLT", "RESEARCH", "RECCENTR",
    "TRAINHAL", "SHIPYARD", "DOCK", "HANGAR", "SHIELDGN", "COMMTWR", "BARRACKS", "LANDPAD",
    "LNDEXPLD", "HITEXPLD", "BLDEXPLD", "RKTSMOKE", "AIREXPLD", "SEAEXPLD", "TRPBUBLE", "ROCKTLCH",
    "ROCKET", "FUELTRCK", "CONSTRCT", "SCANNER", "MISSLLCH", "BULLDOZR", "SPLYTRCK", "SURVEYOR",
    "MINELAYR", "REPAIR", "ENGINEER", "SCOUT", "ARTILLRY", "TANK", "LANDMINE", "GOLDTRCK",
    "CORVETTE", "FASTBOAT", "MSSLBOAT", "SUBMARNE", "BATTLSHP", "SEAMNLYR", "CARGOSHP", "SEATRANS",
    "TORPEDO", "ALNMISSL", "ALNTBALL", "ALNABALL", "CLNTRANS", "COMMANDO", "INFANTRY", "JUGGRNT",
    "ALNTANK", "ALNASGUN", "ALNPLANE", "AIRTRANS", "AWAC", "FIGHTER", "BOMBER", "SP_FLAK",
    "SEAMINE", "HARVSTER", "WALDO",
];

/// Effect `UnitType`s (`effects`): explosions, smoke, rockets/projectiles and debris.
///
/// They are ordinary `UnitType`s in the original data (the simulation spawns them),
/// but they are effect art rather than units: no `SC_UNITS` portrait, no FLC.
pub const EFFECT_TYPES: [&str; 20] = [
    "LNDEXPLD", "HITEXPLD", "BLDEXPLD", "AIREXPLD", "SEAEXPLD", "RKTSMOKE", "ROCKET", "TORPEDO",
    "ALNMISSL", "ALNTBALL", "ALNABALL", "LRGRUBLE", "SMLRUBLE", "LRGTAPE", "SMLTAPE", "LRGSLAB",
    "SMLSLAB", "LRGCONES", "SMLCONES", "TRPBUBLE",
];

/// Shadows of the effect types. The `S_*` tags are 8 characters, so the effect
/// token is truncated (`S_LRGRBL` for `LRGRUBLE`); the list is explicit.
pub const EFFECT_SHADOWS: [&str; 6] = [
    "S_LRGRBL", "S_SMLRBL", "S_LRGSLA", "S_SMLSLA", "S_LRGCON", "S_SMLCON",
];

/// Resource/deposit marker tags (`misc`).
const MARKER_PREFIXES: [&str; 6] = ["RAWMSK", "FUELMK", "GOLDMK", "SMRWMK", "SMFLMK", "SMGDMK"];

/// Planet/star images (`misc`, 128×128 big image).
const PLANET_PICTURES: [&str; 5] = ["SNOW_PIC", "CRTR_PIC", "GREN_PIC", "DSRT_PIC", "STAR_PIC"];

/// Splits a widget tag into `(stem, state suffix)`; `None` for a static picture.
fn split_widget_state(tag: &str) -> Option<(&str, &str)> {
    // Separated states, longest suffix first.
    for suffix in [
        "_BUP", "_BDN", "_OFF", "_ON", "_UP", "_DN", "_OF", "_U", "_D", "_X",
    ] {
        if let Some(stem) = tag.strip_suffix(suffix) {
            if !stem.is_empty() {
                return Some((stem, suffix));
            }
        }
    }
    // `PURCHON`/`PURCHOFF`, `RETURNON`/`RETURNOF`, `LIGHTON`/`LIGHTOFF`.
    for suffix in ["OFF", "ON", "OF"] {
        if let Some(stem) = tag.strip_suffix(suffix) {
            if stem.len() > 3 {
                return Some((stem, suffix));
            }
        }
    }
    // `FILE10UP`/`FILE10DN`, `DPTBAYUP`/`DPTBAYDN`, `DPTMNUUP`/`DPTMNUDN`.
    for suffix in ["UP", "DN"] {
        if let Some(stem) = tag.strip_suffix(suffix) {
            if stem.len() > 4 && stem.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                return Some((stem, suffix));
            }
        }
    }
    // `MNUBTN1U`/`MNUBTN1D`, `MNUDAROU`/`MNUDAROD` and the other menu arrows.
    for suffix in ["U", "D"] {
        if let Some(stem) = tag.strip_suffix(suffix) {
            let digit_before = stem.ends_with(|ch: char| ch.is_ascii_digit());

            if digit_before || (tag.starts_with("MNU") && tag.contains("ARO")) {
                return Some((stem, suffix));
            }
        }
    }

    None
}

// The `model` body is split by concern into private child modules (HR-2.2):
// the record probe that fills a [`ResourceInfo`], and the tag taxonomy with the
// statistics. Their public items are re-exported below, so the `crate::model::*`
// paths are unchanged.
mod classify;
mod taxonomy;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::classify::{classify_archive, classify_entry};
pub use self::taxonomy::{
    classify_non_image, control_tags, image_category, is_control, is_misc, is_portrait,
    sanitize_tag, ClassificationStats,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_tag_keeps_safe_ascii() {
        assert_eq!(sanitize_tag("TANK"), "TANK");
        assert_eq!(sanitize_tag("S_TANK"), "S_TANK");
        assert_eq!(sanitize_tag("A/B C"), "A_B_C");
        assert_eq!(sanitize_tag(""), "resource");
    }

    #[test]
    fn misc_rules_match_the_documented_sets() {
        assert!(is_misc("HANDPTR"));
        assert!(is_misc("RAWMSK0"));
        assert!(is_misc("SNOW_PIC"));
        assert!(is_misc("I_TANK"));
        assert!(is_misc("P_TANK"));
        assert!(is_misc("CLN3LOGO"));
        assert!(is_misc("CH_CN1_U"));
        assert!(!is_misc("FRAMEPIC"));
        assert!(!is_misc("TANK"));
        assert!(!is_misc("S_TANK"));
        assert!(!is_misc("PANELTOP"));
    }

    #[test]
    fn unit_category_covers_sprites_and_shadows() {
        let controls = control_tags(["FRAMEPIC", "PANELTOP", "BUILD_ON", "BUILD_OF"]);

        assert_eq!(
            image_category("TANK", Kind::Sprite, &controls),
            Category::Units
        );
        assert_eq!(
            image_category("COMMTWR", Kind::Sprite, &controls),
            Category::Units
        );
        assert_eq!(
            image_category("S_TANK", Kind::Shadow, &controls),
            Category::Units
        );
        assert_eq!(
            image_category("FRAMEPIC", Kind::Big, &controls),
            Category::UiPanels
        );
        assert_eq!(
            image_category("PANELTOP", Kind::Simple, &controls),
            Category::UiPanels
        );
        assert_eq!(
            image_category("BUILD_ON", Kind::Simple, &controls),
            Category::UiControls
        );
        assert_eq!(
            image_category("HANDPTR", Kind::Cursor, &controls),
            Category::UiControls
        );
    }

    #[test]
    fn effect_sprite_and_shadow_are_effects() {
        let controls = HashSet::new();

        assert_eq!(
            image_category("AIREXPLD", Kind::Sprite, &controls),
            Category::Effects
        );
        assert_eq!(
            image_category("S_LRGRBL", Kind::Shadow, &controls),
            Category::Effects
        );
        assert_eq!(
            image_category("ALNTBALL", Kind::Sprite, &controls),
            Category::Effects
        );
        assert_eq!(
            image_category("TANK", Kind::Sprite, &controls),
            Category::Units
        );
        assert_eq!(
            image_category("S_TANK", Kind::Shadow, &controls),
            Category::Units
        );
    }

    #[test]
    fn portraits_are_a_separate_class() {
        let controls = HashSet::new();

        assert_eq!(
            image_category("P_TANK", Kind::Big, &controls),
            Category::Portraits
        );
        assert_eq!(
            image_category("A_AIRTRN", Kind::Big, &controls),
            Category::Portraits
        );
        assert_eq!(
            image_category("SNOW_PIC", Kind::Big, &controls),
            Category::Misc
        );
        assert_eq!(
            image_category("I_TANK", Kind::Sprite, &controls),
            Category::Misc
        );
    }

    #[test]
    fn widget_state_pairs_are_detected_by_their_sibling() {
        let controls = control_tags([
            "BUILD_ON", "BUILD_OF", "SELAIR_D", "SELAIR_U", "FILE1_UP", "FILE1_DN", "MNUBTN1U",
            "MNUBTN1D", "FILE10UP", "FILE10DN", "DPTBAYUP", "DPTBAYDN", "PANELTOP", "MINI_X",
            "BARGOLD",
        ]);

        assert!(controls.contains("BUILD_ON"));
        assert!(controls.contains("BUILD_OF"));
        assert!(controls.contains("SELAIR_D"));
        assert!(controls.contains("FILE1_DN"));
        assert!(controls.contains("MNUBTN1D"));
        assert!(controls.contains("FILE10DN"));
        assert!(controls.contains("DPTBAYDN"));
        assert!(!controls.contains("PANELTOP"));
        assert!(!controls.contains("MINI_X"));
        assert!(!controls.contains("BARGOLD"));

        // The separated-state suffixes are recognised on their own.
        assert_eq!(split_widget_state("R_ETA__D"), Some(("R_ETA_", "_D")));
        assert_eq!(split_widget_state("PURCHON"), Some(("PURCH", "ON")));
        assert_eq!(split_widget_state("PANELTOP"), None);
        assert_eq!(split_widget_state("BARGOLD"), None);
    }

    #[test]
    fn text_and_data_are_not_mistaken_for_images() {
        assert_eq!(
            classify_non_image("ATTRIBS", b";Attribute Table\r\n; NOTE"),
            (NonImageKind::Script, None)
        );
        assert_eq!(
            classify_non_image("HELP_ENG", b"\r\n\r\n Main Headers [in brackets]"),
            (NonImageKind::Text, None)
        );
        assert_eq!(
            classify_non_image("D_TANK", &[0, 8, 8, 8, 16, 8, 0, 0]),
            (NonImageKind::Data, None)
        );
        assert_eq!(
            classify_non_image("TANK1", b"tank1.spw\0"),
            (NonImageKind::WavRef, Some("tank1.spw".to_string()))
        );
        assert_eq!(
            classify_non_image("SNOW_1", b"snow_1.wrl\0"),
            (NonImageKind::WrlRef, Some("snow_1.wrl".to_string()))
        );
    }
}
