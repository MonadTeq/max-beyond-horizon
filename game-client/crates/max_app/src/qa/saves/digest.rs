//! The fixture fingerprint pinned in `snapshot_digest`.
//!
//! A V70 file carries no checksum (`docs/qa/saves-fixtures-analysis.md` §2), so
//! a fixture is pinned by what it **loads into**: the file is parsed, the state
//! is built with [`GameUniverse::from_save`] (the C++ load normalizations
//! included) and the canonical [`StateRef::snapshot_bytes`] are hashed with
//! SHA-256. The same function computes the value in `save_v70 --recipe`, in the
//! manifest tests and in the `regenerate.sh` re-check, so a format or behavior
//! change shows up as one hex string that moved.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

use max_core::universe::GameUniverse;
use max_core::victory::MissionCategory;
use max_core::{SaveFile, StateRef};

use super::manifest::DIGEST_PREFIX;

/// What a fixture file declares about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFacts {
    /// `sha256:<64 hex>` of the loaded state.
    pub digest: String,
    /// Category from the save header (`save_game_type`).
    pub category: MissionCategory,
}

/// `sha256:<64 hex>` of the canonical state bytes.
fn digest_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(DIGEST_PREFIX.len() + 64);

    out.push_str(DIGEST_PREFIX);
    for byte in digest {
        // Writing into a `String` cannot fail.
        let _ = write!(out, "{byte:02x}");
    }

    out
}

/// `sha256:<64 hex>` of a state's canonical snapshot.
pub fn snapshot_digest(state: StateRef<'_>) -> String {
    digest_bytes(&state.snapshot_bytes())
}

/// Parses a fixture file and reports its digest and header category.
pub fn file_facts(path: &Path) -> Result<SaveFacts, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let save = SaveFile::parse(&bytes)
        .map_err(|error| format!("{}: V70 не разобран: {error}", path.display()))?;
    let category = MissionCategory::from_file_type(save.header.save_game_type);
    let universe = GameUniverse::from_save(&save);

    Ok(SaveFacts {
        digest: snapshot_digest(universe.snapshot()),
        category,
    })
}
