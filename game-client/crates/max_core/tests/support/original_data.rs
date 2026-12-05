//! Shared guard for the real-data tests of `max_core`.
//!
//! The V70 save fixtures are copies of the licensed `origins/max-original/SAVE1.CAM`/
//! `SAVE2.CAM` and are not in git. A clean checkout has no data, so every test
//! that parses a real save prints the standard skip note and returns instead of
//! failing on an empty fixture.

#![allow(dead_code)]
// The helper is included by several test modules on purpose: each include is a
// separate module instance.
#![allow(clippy::duplicate_mod)]

use std::path::{Path, PathBuf};

/// Repository root of the checkout (`game-client/..`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// `true` when `name` exists in the crate fixture directory or as `original`.
fn fixture_present(name: &str, original: &str) -> bool {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    crate_dir.join("tests/data").join(name).is_file()
        || repo_root()
            .join("origins/max-original")
            .join(original)
            .is_file()
}

/// `true` when the real V70 saves are absent; prints the skip note.
pub fn original_data_missing() -> bool {
    if fixture_present("save1_v70.cam", "SAVE1.CAM")
        && fixture_present("save2_v70.cam", "SAVE2.CAM")
    {
        return false;
    }

    eprintln!(
        "original game data is not present: place it into origins/max-original/; test skipped"
    );
    true
}
