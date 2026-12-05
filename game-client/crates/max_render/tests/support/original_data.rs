//! Shared guards for the real-data tests of `max_render`.
//!
//! `origins/max-original/` and the `.WRL` fixture copied from it are not in git; a clean
//! checkout skips the tests that need them with an explicit note.

#![allow(dead_code)]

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

/// `true` when the `CRATER_3.WRL` fixture is absent (max_assets copy or original).
pub fn crater3_missing() -> bool {
    let root = repo_root();

    if root
        .join("game-client/crates/max_assets/tests/data/CRATER_3.WRL")
        .is_file()
        || root.join("origins/max-original/CRATER_3.WRL").is_file()
    {
        return false;
    }

    note()
}
