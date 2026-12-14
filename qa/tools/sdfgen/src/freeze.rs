//! The freeze list: accepting the coverage PNGs on disk and reading them back.
//!
//! `sample` writes the deterministic sources from `MAX.RES`; an artist may
//! replace a coverage PNG by hand and `freeze` records its SHA-256 in
//! `game-assets/hd/meta/sdf-sources.sha256`. It never writes or deletes a PNG.
//! `check` verifies that the list covers exactly the source directory.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::encode::sha256_hex;
use crate::manifest::source_files;
use crate::{Layout, SOURCES_PREFIX};

/// Outcome of a `freeze` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FreezeSummary {
    /// SHA-256 entries written.
    pub entries: usize,
    /// Total PNG bytes hashed.
    pub bytes: u64,
    /// The freeze-list path.
    pub path: PathBuf,
}

/// Re-freezes the source directory as it is on disk.
pub fn freeze(layout: &Layout) -> Result<FreezeSummary> {
    let sources = layout.sources();
    let files = source_files(&sources)?;
    let mut entries = Vec::with_capacity(files.len());
    let mut bytes = 0_u64;

    for (tag, path) in files {
        let file_bytes =
            std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        bytes += file_bytes.len() as u64;
        entries.push((
            format!("{SOURCES_PREFIX}/{tag}.png"),
            sha256_hex(&file_bytes),
        ));
    }
    entries.sort();

    let path = layout.freeze_list();
    write_freeze(&path, &entries)?;

    Ok(FreezeSummary {
        entries: entries.len(),
        bytes,
        path,
    })
}

/// Writes a freeze list in the `sha256sum` format, sorted by path.
pub fn write_freeze(path: &Path, entries: &[(String, String)]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut text = String::with_capacity(entries.len() * 96);
    for (relative, hash) in entries {
        text.push_str(hash);
        text.push_str("  ");
        text.push_str(relative);
        text.push('\n');
    }
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Reads a freeze list back as `(relative path, hash)` pairs.
pub fn read_freeze(path: &Path) -> Result<Vec<(String, String)>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read {} (run `freeze` first)", path.display()))?;
    let mut entries = Vec::new();

    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((hash, relative)) = line.split_once("  ") else {
            anyhow::bail!("malformed freeze-list line: `{line}`");
        };
        entries.push((relative.to_string(), hash.to_string()));
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_freeze_list_round_trips() {
        let entries = vec![
            (
                "sdf-sources/sdf_sprite_TANK_000_x1.png".to_string(),
                "aa".to_string(),
            ),
            (
                "sdf-sources/sdf_sprite_TANK_001_x1.png".to_string(),
                "bb".to_string(),
            ),
        ];
        let dir = std::env::temp_dir().join(format!("sdfgen-freeze-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("freeze.sha256");

        write_freeze(&path, &entries).unwrap();
        let parsed = read_freeze(&path).unwrap();

        assert_eq!(parsed, entries);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_hex_is_lowercase_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
