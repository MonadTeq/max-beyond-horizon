//! The freeze list: accepting the sources on disk and reading them back.
//!
//! Split from `extract` under HR-2.2; behaviour-neutral.

use super::*;

/// Re-freezes the bank **as it is on disk**, without re-running the generator.
///
/// `extract` is the deterministic generator (nearest pictures + xBRZ/quantized
/// sprites). An artist — or the owner's AI experiment after `quantize` — replaces
/// PNG files by hand; `freeze` is the acceptance step that records their SHA-256 in
/// `meta/sources.sha256`, so `check` and `encode` see the new sources instead of a
/// "frozen source changed" failure. It never writes a PNG and never deletes one.
///
/// The ×4 reproducibility replay (`check` / `tests/reproduce.rs`) still re-derives
/// the **deterministic** bank: an AI-replaced ×4 source is by definition not
/// reproducible by `extract`, and the acceptance note must say so.
pub fn freeze(bank: &ArtBank, scales: &[u32]) -> Result<FreezeSummary> {
    anyhow::ensure!(!scales.is_empty(), "no presentation scale selected");

    let mut summary = FreezeSummary::default();
    let mut freeze = Vec::new();
    let prefixes: Vec<String> = scales
        .iter()
        .map(|scale| format!("sources_x{scale}/"))
        .collect();

    // Entries of scales this run does not freeze are preserved: accepting a ×2
    // edit must not silently drop the ×4 half of the freeze list.
    if let Ok(existing) = read_freeze(bank) {
        freeze.extend(
            existing
                .into_iter()
                .filter(|(path, _)| !prefixes.iter().any(|prefix| path.starts_with(prefix))),
        );
    }

    for &scale in scales {
        anyhow::ensure!(
            SCALES.contains(&scale),
            "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
        );

        let directory = bank.sources(scale);
        anyhow::ensure!(
            directory.is_dir(),
            "{} does not exist: run `extract` (or copy the sources) first",
            directory.display()
        );

        let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(&directory)
            .with_context(|| format!("cannot list {}", directory.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("cannot list {}", directory.display()))?;
        paths.sort();

        let mut classes: BTreeMap<AssetClass, ClassTotals> = BTreeMap::new();
        let mut files = 0;
        let mut bytes = 0_u64;

        for path in paths {
            if !path.is_file()
                || !path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
            {
                continue;
            }

            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .with_context(|| format!("non-UTF-8 bank file name: {}", path.display()))?
                .to_string();
            let tag = file_name
                .strip_suffix(".png")
                .with_context(|| format!("{} is not a `.png`", file_name))?;
            let class = AssetClass::of_tag(tag)
                .with_context(|| format!("`{tag}` is not an art-bank tag"))?;
            let size = std::fs::metadata(&path)
                .with_context(|| format!("cannot stat {}", path.display()))?
                .len();
            let totals = classes.entry(class).or_default();

            totals.tags += 1;
            totals.bytes += size;
            files += 1;
            bytes += size;
            freeze.push((format!("sources_x{scale}/{file_name}"), file_sha256(&path)?));
        }

        anyhow::ensure!(files > 0, "{} has no PNG sources", directory.display());

        summary.scales.push(ScaleSummary {
            scale,
            classes,
            files,
            bytes,
        });
        summary.bytes += bytes;
    }

    freeze.sort();
    summary.entries = freeze.len();
    write_freeze(bank, &freeze)?;

    Ok(summary)
}

/// Writes `meta/sources.sha256` in the `sha256sum` format, sorted by path.
pub(super) fn write_freeze(bank: &ArtBank, freeze: &[(String, String)]) -> Result<()> {
    std::fs::create_dir_all(bank.meta())
        .with_context(|| format!("cannot create {}", bank.meta().display()))?;

    let mut text = String::with_capacity(freeze.len() * 96);

    for (path, hash) in freeze {
        text.push_str(hash);
        text.push_str("  ");
        text.push_str(path);
        text.push('\n');
    }

    let path = bank.meta().join(SOURCES_FILE);

    std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Reads the freeze list back (verification of a bank against its own record).
pub fn read_freeze(bank: &ArtBank) -> Result<Vec<(String, String)>> {
    let path = bank.meta().join(SOURCES_FILE);
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {} (run `extract` first)", path.display()))?;
    let mut entries = Vec::new();

    for line in text.lines() {
        let Some((hash, relative)) = line.split_once("  ") else {
            continue;
        };

        entries.push((relative.to_string(), hash.to_string()));
    }

    Ok(entries)
}

/// Hashes a file (a helper for the `check` freeze verification).
pub fn file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;

    Ok(sha256_hex(&bytes))
}
