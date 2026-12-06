//! QA save fixtures: the `qa/saves/` bank and its `manifest.json` (schema v1).
//!
//! A fixture is a V70 save committed under `qa/saves/` together with a manifest
//! entry: the mission category, the producer, the preconditions the recipe
//! establishes, the digest of the state the file loads into and the tests bound
//! to it (`docs/qa/saves-fixtures-analysis.md` §4). The entry is the single
//! source of truth for "which state, produced how, checked where".
//!
//! The infrastructure is split by responsibility (HR-2.1):
//!
//! | Module | What it owns |
//! |---|---|
//! | this module | paths, schema constant, the public surface |
//! | [`manifest`] | the entry model, validation and JSON IO |
//! | [`digest`] | the state fingerprint pinned in `snapshot_digest` |
//!
//! Owners: a recipe (`qa/saves/recipes/<stem>.qa`) is QA's; this format and the
//! driver commands (`save_v70 --recipe`, `load <file>`) are the Developer's.
//!
//! * `save_v70 --recipe <file>` — writes `qa/saves/<file>` by its manifest name,
//!   recomputes `snapshot_digest` and pins it back into the manifest;
//! * `load <file>` — falls back to `qa/saves/` when the file is neither in the
//!   run's output directory nor in the game data directory;
//! * `cicd/scripts/regenerate.sh` — runs every recipe and compares the recomputed
//!   digests with the pinned ones (`mismatch` — red).

mod digest;
mod manifest;

pub use self::digest::{file_facts, snapshot_digest, SaveFacts};
pub use self::manifest::{
    category_from_name, category_name, category_of, SaveFixture, SavesManifest,
};

use std::path::PathBuf;

/// Schema version written and read by this build.
pub const SCHEMA_VERSION: u32 = 1;

/// Manifest file name inside [`saves_dir`].
pub const MANIFEST_NAME: &str = "manifest.json";

/// Fixture directory, relative to the repository root.
pub const SAVES_DIR: &str = "qa/saves";

/// Recipe scripts, relative to [`saves_dir`].
pub const RECIPES_DIR: &str = "recipes";

/// `qa/saves/` of the checkout this build belongs to.
pub fn saves_dir() -> PathBuf {
    crate::qa::runner::repo_root().join(SAVES_DIR)
}

/// `qa/saves/manifest.json`.
pub fn manifest_path() -> PathBuf {
    saves_dir().join(MANIFEST_NAME)
}

/// `qa/saves/recipes/<stem>.qa` — the recipe that re-produces `file`.
///
/// The convention is the contract between the manifest and the scripts: a
/// fixture `sp-turn3.dta` is produced by `recipes/sp-turn3.qa`, which ends with
/// `save_v70 --recipe sp-turn3.dta`.
pub fn recipe_path(file: &str) -> PathBuf {
    let stem = file
        .rsplit_once('.')
        .map(|(stem, _extension)| stem)
        .unwrap_or(file);

    saves_dir().join(RECIPES_DIR).join(format!("{stem}.qa"))
}
