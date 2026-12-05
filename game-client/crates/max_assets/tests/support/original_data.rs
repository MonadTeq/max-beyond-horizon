//! Shared guards for the real-data tests of `max_assets`.
//!
//! The licensed original (`origins/max-original/`) and the fixtures derived from it
//! (`tests/data/CRATER_3.WRL`, `tests/data/PATCHES.RES`) are not in git. A clean
//! checkout skips the tests that compare against them with an explicit note.

#![allow(dead_code)]
// The helper is included by several test modules on purpose: each include is a
// separate module instance.
#![allow(clippy::duplicate_mod)]

use std::path::{Path, PathBuf};

/// Repository root of the checkout (`game-client/..`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn note() -> bool {
    eprintln!(
        "original game data is not present: place it into origins/max-original/; test skipped"
    );
    true
}

/// `true` when `origins/max-original/MAX.RES` is absent.
pub fn max_res_missing() -> bool {
    if repo_root().join("origins/max-original/MAX.RES").is_file() {
        return false;
    }

    note()
}

/// `true` when the `CRATER_3.WRL` fixture is absent (checkout copy or original).
pub fn crater3_missing() -> bool {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    if crate_dir.join("tests/data/CRATER_3.WRL").is_file()
        || repo_root()
            .join("origins/max-original/CRATER_3.WRL")
            .is_file()
    {
        return false;
    }

    note()
}

/// `true` when the `PATCHES.RES` test fixture is present.
///
/// The fixture has a different `SC_SCHES` record than the retail archive the
/// C++ port ships (`origins/max-cpp-port/assets/PATCHES.RES`), so that copy cannot stand
/// in for it; only the fixture (or an equivalent owner copy) counts.
pub fn patches_fixture_present() -> bool {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/PATCHES.RES")
        .is_file()
}

/// `true` when the `PATCHES.RES` test fixture is absent.
///
/// See [`patches_fixture_present`] for why the retail archive cannot replace it.
pub fn patches_fixture_missing() -> bool {
    if patches_fixture_present() {
        return false;
    }

    note()
}

/// `true` when the data of the distribution inventory gate is absent.
///
/// Gate G1 needs the whole oracle directory plus the C++ port's shared
/// `PATCHES.RES`/`maxint.json`.
pub fn inventory_data_missing() -> bool {
    let root = repo_root();
    let shared = root.join("origins/max-cpp-port/assets");

    if root.join("origins/max-original/MAX.RES").is_file()
        && shared.join("PATCHES.RES").is_file()
        && shared.join("maxint.json").is_file()
    {
        return false;
    }

    note()
}
