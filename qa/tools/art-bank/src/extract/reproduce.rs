//! The reproducibility replay: a fresh extraction against the freeze list.
//!
//! Split from `extract` under HR-2.2; behaviour-neutral.

use super::*;

/// Outcome of replaying the extraction of one scale against the freeze list.
///
/// The replay is the reproducibility gate of the ×4 bank: a fresh nearest extract
/// of the original data has to produce the exact bytes `meta/sources.sha256`
/// recorded. It needs `origins/max-original/` (which CI does not have), so it runs locally
/// and in any job that mounts the licensed copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReproduceSummary {
    /// Presentation scale replayed.
    pub scale: u32,
    /// Directory the replay was written to (`target/art-bank-reproduce/sources_xN`).
    pub directory: std::path::PathBuf,
    /// PNG files re-extracted.
    pub files: usize,
    /// Files whose SHA-256 matches the freeze list.
    pub matched: usize,
    /// Files whose bytes differ from the freeze list.
    pub mismatched: Vec<String>,
    /// Freeze-list entries the replay did not produce.
    pub missing: Vec<String>,
    /// Replayed files the freeze list does not name.
    pub extra: Vec<String>,
}

impl ReproduceSummary {
    /// Every replayed file matches the freeze list, and the sets are equal.
    pub fn passed(&self) -> bool {
        self.files > 0
            && self.files == self.matched
            && self.mismatched.is_empty()
            && self.missing.is_empty()
            && self.extra.is_empty()
    }
}

/// Replays `extract --scales <scale>` into `target/art-bank-reproduce` and compares
/// every PNG's SHA-256 with the frozen `meta/sources.sha256`.
///
/// The bank itself is not touched: the replay writes under `target/` (ignored) and
/// nothing is frozen again. A mismatch means the encoder/toolchain drifted (the
/// coder version is pinned by `Cargo.lock`, so this is the detector of a real
/// change in the nearest upscale or in the PNG writer).
pub fn reproduce(bank: &ArtBank, scale: u32) -> Result<ReproduceSummary> {
    anyhow::ensure!(
        SCALES.contains(&scale),
        "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
    );

    let freeze = read_freeze(bank)?;
    let data = GameData::open(bank.root())?;
    let directory = bank.reproduce_dir().join(format!("sources_x{scale}"));
    let ui_mode = recipe_ui_mode(bank);
    let ai = open_ai(bank, ui_mode)?;
    let (summary, replay) = extract_scale(
        &data,
        &directory,
        scale,
        recipe_tile_mode(bank),
        recipe_sprite_mode(bank),
        ui_mode,
        ai.as_ref(),
    )?;
    let prefix = format!("sources_x{scale}/");
    let frozen: BTreeMap<&str, &str> = freeze
        .iter()
        .filter(|(path, _)| path.starts_with(&prefix))
        .map(|(path, hash)| (path.as_str(), hash.as_str()))
        .collect();

    let mut replayed = BTreeSet::new();
    let mut result = ReproduceSummary {
        scale,
        directory,
        files: replay.len(),
        ..ReproduceSummary::default()
    };

    for (path, hash) in &replay {
        replayed.insert(path.as_str());

        match frozen.get(path.as_str()) {
            Some(expected) if *expected == hash.as_str() => result.matched += 1,
            Some(_) => result.mismatched.push(path.clone()),
            None => result.extra.push(path.clone()),
        }
    }

    for path in frozen.keys() {
        if !replayed.contains(*path) {
            result.missing.push((*path).to_string());
        }
    }

    debug_assert_eq!(summary.files, result.files);

    Ok(result)
}
