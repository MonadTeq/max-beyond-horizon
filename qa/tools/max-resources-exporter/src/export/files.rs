//! Writing and syncing the per-type directory: stale files, retries and the class root.
//!
//! Split from `export` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Writing and syncing the directory
// ---------------------------------------------------------------------------

/// Writes the unit files and deletes everything not in the set.
///
/// Returns `(how many PNGs, how many bytes)`.
pub(super) fn sync_unit_dir(dir: &Path, files: &UnitFiles) -> Result<(usize, u64)> {
    let expected: HashSet<PathBuf> = files
        .files
        .iter()
        .map(|(relative, _)| dir.join(relative))
        .collect();

    if dir.exists() {
        remove_stale(dir, &expected)?;
    }

    fs::create_dir_all(dir).with_context(|| format!("создание {}", dir.display()))?;

    let mut pngs = 0;
    let mut bytes = 0;

    for (relative, data) in &files.files {
        let path = dir.join(relative);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("создание {}", parent.display()))?;
        }

        write_with_retry(&path, data)?;

        if relative.ends_with(".png") {
            pngs += 1;
        }

        bytes += data.len() as u64;
    }

    Ok((pngs, bytes))
}

/// Deletes files outside `expected` and the emptied directories.
fn remove_stale(dir: &Path, expected: &HashSet<PathBuf>) -> Result<()> {
    let mut stack = vec![dir.to_path_buf()];
    let mut directories = Vec::new();

    while let Some(current) = stack.pop() {
        let entries =
            fs::read_dir(&current).with_context(|| format!("чтение {}", current.display()))?;

        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_dir() {
                directories.push(path.clone());
                stack.push(path);
            } else if !expected.contains(&path) {
                fs::remove_file(&path)
                    .with_context(|| format!("удаление устаревшего {}", path.display()))?;
            }
        }
    }

    directories.sort();
    directories.reverse();

    for path in directories {
        if fs::read_dir(&path)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
        {
            fs::remove_dir(&path)
                .with_context(|| format!("удаление пустого {}", path.display()))?;
        }
    }

    Ok(())
}

/// Removes from one class root (`units`/`effects`) everything that is not a directory
/// of a type of that class. The root `manifest.csv`/`README.md` live here too — we do
/// not touch them. The class root also holds the viewer's per-tag directories
/// (`units/sprites/`, `units/portraits/`, `effects/sprites/`): they belong to the
/// other exporter and are preserved.
pub(super) fn remove_stale_unit_dirs(units_root: &Path, units: &[UnitReport]) -> Result<()> {
    /// Directories of the viewer inside a class root (`max-resources-viewer`).
    const VIEWER_DIRS: [&str; 2] = ["sprites", "portraits"];

    let expected: HashSet<&str> = units.iter().map(|unit| unit.token.as_str()).collect();
    let entries =
        fs::read_dir(units_root).with_context(|| format!("чтение {}", units_root.display()))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();

        if path.is_dir() {
            if !expected.contains(name.as_str()) && !VIEWER_DIRS.contains(&name.as_str()) {
                fs::remove_dir_all(&path)
                    .with_context(|| format!("удаление устаревшего {}", path.display()))?;
            }
        } else if !matches!(name.as_str(), "manifest.csv" | "README.md") {
            fs::remove_file(&path)
                .with_context(|| format!("удаление лишнего файла {}", path.display()))?;
        }
    }

    Ok(())
}

/// File writing with retries: Windows antivirus/indexer sometimes keeps a file
/// open right after it is created (`os error 1224`).
fn write_with_retry(path: &Path, data: &[u8]) -> Result<()> {
    let mut last = None;

    for attempt in 0..6u64 {
        match fs::write(path, data) {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(120 * (attempt + 1)));
            }
        }
    }

    Err(anyhow!(
        "запись {}: {}",
        path.display(),
        last.map(|error| error.to_string())
            .unwrap_or_else(|| "неизвестная ошибка".to_string())
    ))
}
