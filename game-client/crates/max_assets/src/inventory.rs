//! Distribution file inventory — the exact `data-inventory.json` manifest.
//!
//! Stage 1 of `docs/development/distro-installers.md` §F. [`build`]
//! walks one game data directory and produces the file manifest of the
//! standalone distribution: every shipped file with its SHA-256 digest and its
//! distribution class ([`AssetClass`]). The manifest is deterministic: entries
//! are sorted by path and contain no timestamps, absolute paths or
//! directory-order dependencies, so two runs over the same data produce
//! byte-identical JSON.
//!
//! The file set is derived from the loaders, not from a directory listing
//! (plan §A — "exact inventory of runtime dependencies"):
//!
//! * the required core files `MAX.RES`, `PATCHES.RES`, `COLOR.PAL`;
//! * every file reference of `MAX.RES` and `PATCHES.RES`: such a record's body
//!   is an ASCIIZ file name (`origins/max-original-dasm/formats/res.md` §5). The retail
//!   `MAX.RES` has 721 references to 567 distinct files: 607 `*.spw`,
//!   71 `*.flc`, 24 `*.wrl`, 16 `*.msc`, 3 `*.mve`; `PATCHES.RES` has one
//!   (`INTROSUB` → `maxint.json`);
//! * the mission set: files referenced by the `SC_*` mission registry, the
//!   `DESCR*` mission briefings and the campaign epilogue `WIN9.CAM`;
//! * the `maxint.json` subtitles sidecar.
//!
//! Everything else in the game directory (DOS binaries, DOSBox, GOG metadata,
//! `MAX.INI`, `MANUAL.PDF`, user saves) is deliberately not shipped and is
//! therefore absent from the manifest.
//!
//! # Explicitly allowlisted gaps
//!
//! The retail GOG data set does not ship three music tracks and two demo
//! mission files, although `MAX.RES`/`PATCHES.RES` still reference them. They
//! are reported under [`DataInventory::allowlisted_missing`] instead of
//! [`DataInventory::missing`]:
//!
//! * `BKG7_MSC`, `BKG8_MSC`, `BKG9_MSC` — see [`ALLOWLISTED_MISSING_MUSIC`];
//! * `SAVE2.DMO`, `SAVE3.DMO` — see [`ALLOWLISTED_MISSING_MISSIONS`].
//!
//! `MAX.RES` also keeps legacy sound tags whose `*.spw` files the retail data
//! set does not ship (182 distinct files). The game never opens a file it has
//! no tag for at runtime, and the v1.04 data set works without them, so
//! unresolved sound references are counted as
//! [`InventorySources::max_res_unresolved_references`] and do not make the
//! manifest incomplete. A missing `*.wrl`, `*.flc`, `*.mve`, `*.msc` (outside
//! the allowlist) or `*.json` reference is a required-file failure.
//!
//! # Layer rule
//!
//! The music track lists duplicate `max_app::music` (the inventory tool is a
//! `max_assets` example, and `max_assets` is the lower layer, so it cannot
//! depend on `max_app`). `max_app/tests/music.rs` pins both lists together, so
//! a playlist change cannot silently skip a track.
//!
//! # Oracle
//!
//! The reference and mission counts above are the documented ones
//! (`origins/max-original-dasm/formats/spw.md` §1, `docs/development/
//! campaign-missions.md`); `tests/asset_inventory.rs` pins them against the
//! real data set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::mission::{MissionCategory, MissionRegistry};
use crate::res::{parse_file_ref, ResArchive, ResError};

/// Name of the generated manifest in the working directory.
pub const INVENTORY_FILE: &str = "data-inventory.json";
/// Manifest schema version (incremented on incompatible field changes).
pub const INVENTORY_SCHEMA: u32 = 1;

/// Required core archive with the game data.
const MAX_RES_FILE: &str = "MAX.RES";
/// Required mission/unit archive.
const PATCHES_RES_FILE: &str = "PATCHES.RES";
/// Required palette file.
const COLOR_PAL_FILE: &str = "COLOR.PAL";
/// Subtitles sidecar referenced by `PATCHES.RES:INTROSUB`.
const SUBTITLES_FILE: &str = "maxint.json";
/// Campaign epilogue (prose, the DOS-era ending screen).
const CAMPAIGN_EPILOGUE_FILE: &str = "WIN9.CAM";

/// Longest body accepted as an ASCIIZ file reference.
///
/// A reference record stores a bare file name (`"tank1.spw\0"`, 10 bytes;
/// `origins/max-original-dasm/formats/res.md` §5); `spw.md` §1 counts the references
/// the same way. Anything longer is a payload, not a name.
const MAX_REFERENCE_BYTES: u32 = 64;

/// The match shuffle playlist — copy of `max_app::music::GAME_PLAYLIST`.
pub const MUSIC_PLAYLIST: [&str; 10] = [
    "MAIN_MSC", "BKG1_MSC", "BKG2_MSC", "BKG3_MSC", "BKG4_MSC", "BKG5_MSC", "BKG6_MSC", "BKG7_MSC",
    "BKG8_MSC", "BKG9_MSC",
];
/// Planet base tracks — copy of `max_app::music::PLANET_TRACKS`.
pub const PLANET_TRACKS: [&str; 4] = ["SNOW_MSC", "CRTR_MSC", "GREN_MSC", "DSRT_MSC"];
/// Victory/defeat tracks — copy of `max_app::music::{TRACK_WIN, TRACK_LOSE}`.
pub const OUTCOME_TRACKS: [&str; 2] = ["WINR_MSC", "LOSE_MSC"];

/// Every music resource tag the game can request.
pub const MUSIC_TRACKS: [&str; 16] = [
    "MAIN_MSC", "BKG1_MSC", "BKG2_MSC", "BKG3_MSC", "BKG4_MSC", "BKG5_MSC", "BKG6_MSC", "BKG7_MSC",
    "BKG8_MSC", "BKG9_MSC", "SNOW_MSC", "CRTR_MSC", "GREN_MSC", "DSRT_MSC", "WINR_MSC", "LOSE_MSC",
];

/// Music tags whose files the retail data set does not ship (plan §A).
///
/// `BKG8_MSC` and `BKG9_MSC` both reference `bkg9_msc.msc`, so the two tracks
/// share one absent file.
pub const ALLOWLISTED_MISSING_MUSIC: [&str; 3] = ["BKG7_MSC", "BKG8_MSC", "BKG9_MSC"];

/// Demo mission files referenced by `SC_D0002`/`SC_D0003` but not shipped by
/// the retail data set (only `SAVE1.DMO` exists; see
/// `docs/development/campaign-missions.md`).
pub const ALLOWLISTED_MISSING_MISSIONS: [&str; 2] = ["SAVE2.DMO", "SAVE3.DMO"];

/// Categories whose briefings are stored as `DESCR<slot>.<extension>` text
/// files next to the mission saves.
const BRIEFING_EXTENSIONS: [(MissionCategory, &str); 4] = [
    (MissionCategory::Training, "TRA"),
    (MissionCategory::Campaign, "CAM"),
    (MissionCategory::Scenario, "SCE"),
    (MissionCategory::MultiPlayerScenario, "MPS"),
];

const MUSIC_ALLOWLIST_REASON: &str =
    "music track allowlisted: the retail data set does not ship BKG7_MSC/BKG8_MSC/BKG9_MSC";
const MISSION_ALLOWLIST_REASON: &str =
    "demo mission file allowlisted: the retail data set ships only SAVE1.DMO";

// The `inventory` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::inventory::*` paths are unchanged.
mod builder;
mod scan;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::builder::build;
pub(crate) use self::scan::hash_file;
pub(crate) use self::scan::open_archive;
pub(crate) use self::scan::ArchiveReferences;
pub(crate) use self::scan::DiskFiles;

// The unit tests of the crate reach the private scan helpers through here.
#[cfg(test)]
pub(crate) use self::builder::music_is_allowlisted;
#[cfg(test)]
pub(crate) use self::scan::hex_digest;

/// Distribution class of a shipped file (plan §A: data/mission/sound/flc/video/
/// music/subtitles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetClass {
    /// Core archives, palette and `.WRL` maps.
    Data,
    /// Mission saves, mission briefings and the campaign epilogue.
    Mission,
    /// `*.SPW` RIFF/WAVE sound clips.
    Sound,
    /// `*.FLC` Autodesk FLIC portraits/animations.
    Flc,
    /// `*.MVE` Interplay videos.
    Video,
    /// `*.MSC` music tracks.
    Music,
    /// `maxint.json` subtitles.
    Subtitles,
}

impl AssetClass {
    /// Every class in manifest order (the order of plan §A).
    pub const ALL: [Self; 7] = [
        Self::Data,
        Self::Mission,
        Self::Sound,
        Self::Flc,
        Self::Video,
        Self::Music,
        Self::Subtitles,
    ];

    /// Lower-case class name as it appears in the manifest.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Mission => "mission",
            Self::Sound => "sound",
            Self::Flc => "flc",
            Self::Video => "video",
            Self::Music => "music",
            Self::Subtitles => "subtitles",
        }
    }

    /// Class of a file with `extension` (case-insensitive), `None` for files
    /// the distribution never ships by reference.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "spw" => Some(Self::Sound),
            "flc" => Some(Self::Flc),
            "wrl" => Some(Self::Data),
            "msc" => Some(Self::Music),
            "mve" => Some(Self::Video),
            "json" => Some(Self::Subtitles),
            "cam" | "mps" | "sce" | "tra" | "dmo" => Some(Self::Mission),
            _ => None,
        }
    }

    /// Class of a bare file name (the extension after the last dot).
    fn from_file_name(name: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;

        Self::from_extension(extension)
    }
}

/// One shipped file with its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InventoryFile {
    /// File name relative to the data directory (case as on disk).
    pub path: String,
    /// Distribution class.
    pub class: AssetClass,
    /// File length in bytes.
    pub size: u64,
    /// Lower-case hex SHA-256 of the file contents.
    pub sha256: String,
}

/// An expected file that the data directory does not contain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingFile {
    /// Referenced/expected name relative to the data directory.
    pub path: String,
    /// Distribution class.
    pub class: AssetClass,
    /// `MAX.RES`/`PATCHES.RES` tags or registry tags that ask for the file.
    pub referenced_by: Vec<String>,
    /// Why the file is expected and what its absence means.
    pub reason: String,
}

/// Per-class file count and byte total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ClassCount {
    /// Distribution class.
    pub class: AssetClass,
    /// Number of manifest entries in the class.
    pub files: usize,
    /// Sum of `size` over the class.
    pub bytes: u64,
}

/// Manifest totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InventoryTotals {
    /// Number of manifest entries.
    pub files: usize,
    /// Sum of all file sizes.
    pub bytes: u64,
}

/// What the scan read from the archives, the mission registry and the music
/// playlists. Stable counters for gate reports and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InventorySources {
    /// Records in `MAX.RES` (1828 in the retail data).
    pub max_res_entries: usize,
    /// File-reference records in `MAX.RES` (721).
    pub max_res_file_references: usize,
    /// Distinct referenced files (567).
    pub max_res_unique_references: usize,
    /// Distinct referenced files absent from the data set (184: 182 sounds
    /// and the two allowlisted music files).
    pub max_res_unresolved_references: usize,
    /// Records in `PATCHES.RES` (84).
    pub patches_res_entries: usize,
    /// File-reference records in `PATCHES.RES` (1: `INTROSUB`).
    pub patches_res_file_references: usize,
    /// Distinct referenced files in `PATCHES.RES` (1).
    pub patches_res_unique_references: usize,
    /// Distinct `PATCHES.RES` references absent from the data set (0).
    pub patches_res_unresolved_references: usize,
    /// Decoded `SC_*` mission descriptors (66).
    pub mission_descriptors: usize,
    /// Mission files the registry references (63: 61 present + 2 allowlisted).
    pub mission_files: usize,
    /// Referenced mission files that exist (61).
    pub mission_files_present: usize,
    /// Mission files whose SHA-256 matches the descriptor hash (61).
    pub mission_hashes_verified: usize,
    /// Mission files whose hash does not match (0 in the retail data).
    pub mission_hashes_mismatched: usize,
    /// `DESCR*` briefings plus the campaign epilogue present (61).
    pub mission_briefing_files: usize,
    /// Music tags the game can request (16).
    pub music_tracks: usize,
    /// Music files in the manifest (13).
    pub music_files: usize,
    /// Music tags allowlisted as absent (3: `BKG7/8/9_MSC`).
    pub music_allowlisted_missing: usize,
    /// Music tags absent without an allowlist entry (0).
    pub music_missing: usize,
}

/// The complete distribution manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataInventory {
    schema: u32,
    sources: InventorySources,
    totals: InventoryTotals,
    classes: Vec<ClassCount>,
    files: Vec<InventoryFile>,
    missing: Vec<MissingFile>,
    allowlisted_missing: Vec<MissingFile>,
}

impl DataInventory {
    /// Manifest schema version.
    pub fn schema(&self) -> u32 {
        self.schema
    }

    /// Scan counters.
    pub fn sources(&self) -> &InventorySources {
        &self.sources
    }

    /// Manifest totals.
    pub fn totals(&self) -> &InventoryTotals {
        &self.totals
    }

    /// Per-class counts in [`AssetClass::ALL`] order.
    pub fn classes(&self) -> &[ClassCount] {
        &self.classes
    }

    /// Shipped files sorted by path.
    pub fn files(&self) -> &[InventoryFile] {
        &self.files
    }

    /// Required files absent from the data directory (empty for a complete
    /// distribution; makes the manifest incomplete).
    pub fn missing(&self) -> &[MissingFile] {
        &self.missing
    }

    /// Known retail gaps (allowlisted, not failures).
    pub fn allowlisted_missing(&self) -> &[MissingFile] {
        &self.allowlisted_missing
    }

    /// Number of manifest entries of `class`.
    pub fn class_count(&self, class: AssetClass) -> usize {
        self.classes
            .iter()
            .find(|count| count.class == class)
            .map_or(0, |count| count.files)
    }

    /// Number of required files of `class` that are absent.
    pub fn missing_count(&self, class: AssetClass) -> usize {
        self.missing
            .iter()
            .filter(|file| file.class == class)
            .count()
    }

    /// No required file is missing (allowlisted gaps do not count).
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty()
    }

    /// Deterministic JSON text with a trailing newline.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self)
            .expect("DataInventory is plain data and always serializes");

        json.push('\n');

        json
    }

    /// Writes [`DataInventory::to_json`] to `path`.
    pub fn write(&self, path: impl AsRef<Path>) -> io::Result<()> {
        fs::write(path, self.to_json())
    }
}

/// Inventory build error (returned as a value, never a panic).
#[derive(Debug)]
pub enum InventoryError {
    /// The data directory or one of its files cannot be read.
    Io {
        /// Path being read.
        path: PathBuf,
        /// OS reason.
        source: io::Error,
    },
    /// A `.RES` archive is malformed.
    Archive {
        /// Path of the archive.
        path: PathBuf,
        /// Parser reason.
        source: ResError,
    },
}

impl std::fmt::Display for InventoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
            Self::Archive { path, source } => {
                write!(f, "cannot parse {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for InventoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Archive { source, .. } => Some(source),
        }
    }
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
