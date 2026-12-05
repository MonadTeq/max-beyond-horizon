//! Shared guard for the real-data tests of `max_app`.
//!
//! The licensed original (`origins/max-original/`) is not in git: only the owner's copy
//! may be used. A clean checkout has no data, so every test that compares against
//! it prints the standard skip note and returns instead of failing.

#![allow(dead_code)]
// The helper is included by several test modules on purpose: each include is a
// separate module instance.
#![allow(clippy::duplicate_mod)]

use std::path::{Path, PathBuf};

/// Repository root of the checkout (`game-client/..`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// `true` when the original game data is absent; prints the skip note.
pub fn original_data_missing() -> bool {
    let data = repo_root().join("origins/max-original");

    if data.join("MAX.RES").is_file() && data.join("COLOR.PAL").is_file() {
        return false;
    }

    eprintln!(
        "original game data is not present: place it into origins/max-original/; test skipped"
    );
    true
}
