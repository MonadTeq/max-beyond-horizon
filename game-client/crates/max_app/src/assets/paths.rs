//! Data directory discovery and the resource path fallbacks.
//!
//! Split from `assets` under HR-2.2; behaviour-neutral.

use super::*;

/// Planet `.WRL` resource name (`settings["world"]`).
///
/// The [`Planet`] order matches the C++ resource order (`SNOW_1 + index`),
/// so this is simply table indexing.
pub fn world_asset_name(planet: Planet) -> &'static str {
    WORLD_ASSETS[planet as usize]
}

/// Game data search roots in priority order (defect **TC-1109**).
///
/// Order:
/// 1. the [`AppConfig::max_res`] directory and its parent (data next to the config);
/// 2. the directory of the running **exe** ([`std::env::current_exe`]) and up the tree
///    to the nearest directory with a data marker ([`DATA_DIR_NAMES`]) inclusive;
/// 3. the current directory and its parent (historical behavior, launch from `game-client/`).
///
/// The exe roots come before the CWD: an installed game must find its own catalog
/// even if the process was started inside another directory that happens to look
/// like a game data root.
///
/// Point 2 is the TC-1109/portable fix: `bin\release\max_app.exe` (or
/// `target\debug\…` in the checkout) and `<install-dir>/game.exe` find the data even
/// if the CWD is a foreign directory.
pub fn data_search_roots(config: &AppConfig) -> Vec<PathBuf> {
    let cwd = std::env::current_dir().ok();
    let exe = std::env::current_exe().ok();

    data_search_roots_from(config, cwd.as_deref(), exe.as_deref())
}

/// [`data_search_roots`] with explicit CWD/exe — for tests with temporary directories
/// and for the portable catalog detection ([`crate::layout`]).
pub(crate) fn data_search_roots_from(
    config: &AppConfig,
    cwd: Option<&std::path::Path>,
    exe: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    let push = |path: PathBuf, roots: &mut Vec<PathBuf>| {
        if !roots.contains(&path) {
            roots.push(path);
        }
    };

    if let Some(dir) = config.max_res.parent() {
        push(dir.to_path_buf(), &mut roots);
        if let Some(parent) = dir.parent() {
            push(parent.to_path_buf(), &mut roots);
        }
        if let Some(root) = delivery_root(dir) {
            push(root, &mut roots);
        }
    }

    if let Some(exe) = exe {
        for root in exe_search_roots(exe) {
            push(root, &mut roots);
        }
    }

    if let Some(cwd) = cwd {
        push(cwd.to_path_buf(), &mut roots);
        if let Some(parent) = cwd.parent() {
            push(parent.to_path_buf(), &mut roots);
        }
    }

    roots
}

/// The delivery root above a nested data directory.
///
/// The development checkout keeps the Interplay oracle under `origins/`
/// (`<root>/origins/max-original`), so the repository root — the base of the
/// `bin/`, `assets/` and `origins/max-cpp-port/assets/` fallbacks — is one level
/// above the data directory's parent. A flat marker (`<install-dir>/data`) has no
/// nested suffix and its parent is already a search root.
pub(crate) fn delivery_root(data_dir: &std::path::Path) -> Option<PathBuf> {
    DATA_DIR_NAMES.iter().find_map(|marker| {
        if !marker.contains('/') || !data_dir.ends_with(marker) {
            return None;
        }

        let mut root = data_dir.to_path_buf();

        for _ in std::path::Path::new(marker).components() {
            root.pop();
        }

        (!root.as_os_str().is_empty()).then_some(root)
    })
}

/// The exe directory and up to the nearest directory with a data marker (inclusive).
///
/// If no marker is nearby, only the exe directory remains: climbing higher without
/// a data marker is dangerous — this could accidentally find another repository's
/// `assets/` (see the test `absent_everywhere_keeps_the_configured_path`).
pub(crate) fn exe_search_roots(exe: &std::path::Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let Some(dir) = exe.parent() else {
        return roots;
    };

    roots.push(dir.to_path_buf());

    for ancestor in dir.ancestors().skip(1) {
        if data_marker_in(ancestor).is_some() {
            roots.push(ancestor.to_path_buf());
            break;
        }
    }

    roots
}

/// The first data marker present in `dir`, in [`DATA_DIR_NAMES`] priority order.
pub(crate) fn data_marker_in(dir: &std::path::Path) -> Option<&'static str> {
    DATA_DIR_NAMES
        .iter()
        .copied()
        .find(|name| dir.join(name).is_dir())
}

/// Finds `MAX.RES` for **asset loading** if the config path is missing.
///
/// TC-1109 defect: the relative `origins/max-original/MAX.RES` did not resolve when
/// launched from another directory, although the data lies next to the exe. Returns
/// the chosen path and a warning (the config path itself is not changed).
pub fn resolve_max_res(config: &AppConfig) -> (PathBuf, Option<String>) {
    let configured = &config.max_res;

    if configured.is_file() {
        return (configured.clone(), None);
    }

    resolve_max_res_at(config, &data_search_roots(config))
}

/// [`resolve_max_res`] over the given search roots (for tests and [`crate::layout`]).
pub(crate) fn resolve_max_res_at(
    config: &AppConfig,
    roots: &[PathBuf],
) -> (PathBuf, Option<String>) {
    let configured = &config.max_res;

    if configured.is_file() {
        return (configured.clone(), None);
    }

    if let Some(candidate) = find_max_res_in(roots) {
        let warning = format!(
            "{} не найден; MAX.RES грузится из fallback {} (проверьте --data-dir/--max-res)",
            configured.display(),
            candidate.display()
        );

        return (candidate, Some(warning));
    }

    (configured.clone(), None)
}

/// The first `MAX.RES` under `roots`: marker directories first, then the root itself.
///
/// Unlike [`resolve_max_res_at`] it never consults the configured path, so the
/// portable catalog detection ([`crate::layout::detect`]) can prefer the game
/// catalog over a CWD-relative default.
pub(crate) fn find_max_res_in(roots: &[PathBuf]) -> Option<PathBuf> {
    for root in roots {
        for marker in DATA_DIR_NAMES {
            let candidate = root.join(marker).join(MAX_RES_NAME);

            if candidate.is_file() {
                return Some(candidate);
            }
        }

        let candidate = root.join(MAX_RES_NAME);

        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

/// Finds `PATCHES.RES` for **asset loading** (SC_*/tables, sprites).
///
/// The handshake (`data_hash`) does not use this path: `net.rs` takes
/// [`AppConfig::handshake_patches_path`], so the "server's" empty
/// `PATCHES.RES` and the real assets may diverge. Returns the chosen
/// path and a warning if the fallback fired.
pub fn resolve_patches_res(config: &AppConfig) -> (PathBuf, Option<String>) {
    resolve_patches_res_at(config, &data_search_roots(config))
}

/// [`resolve_patches_res`] over the given search roots (for tests).
pub(crate) fn resolve_patches_res_at(
    config: &AppConfig,
    roots: &[PathBuf],
) -> (PathBuf, Option<String>) {
    let configured = &config.patches_res;

    if configured.is_file() {
        return (configured.clone(), None);
    }

    for base in roots {
        for relative in PATCHES_RES_FALLBACKS {
            let candidate = base.join(relative);

            if candidate.is_file() {
                let warning = format!(
                    "{} не найден; PATCHES.RES грузится из fallback {} (data_hash хендшейка не меняется)",
                    configured.display(),
                    candidate.display()
                );

                return (candidate, Some(warning));
            }
        }

        // The portable layout keeps `PATCHES.RES` next to `MAX.RES`
        // (`<install-dir>/data/`, `distro-installers.md` §B). The data marker is
        // checked last so a development checkout keeps the historical fallbacks.
        let mut candidates = vec![base.join(PATCHES_RES_NAME)];

        for marker in DATA_DIR_NAMES {
            candidates.push(base.join(marker).join(PATCHES_RES_NAME));
        }

        for candidate in candidates {
            if candidate.is_file() {
                let warning = format!(
                    "{} не найден; PATCHES.RES грузится из fallback {} (data_hash хендшейка не меняется)",
                    configured.display(),
                    candidate.display()
                );

                return (candidate, Some(warning));
            }
        }
    }

    (configured.clone(), None)
}

/// Finds `COLOR.PAL` for **asset loading** if the config path is missing.
///
/// The palette is part of the same data as `MAX.RES`; `--max-res` without
/// `--data-dir`/`--palette` (as in the live smoke) left the relative path
/// `origins/max-original/COLOR.PAL` unresolved, and the world was not generated. The handshake
/// does not use `COLOR.PAL`, so the substitution is safe.
pub fn resolve_color_pal(config: &AppConfig) -> (PathBuf, Option<String>) {
    resolve_color_pal_at(config, &data_search_roots(config))
}

/// [`resolve_color_pal`] over the given search roots (for tests).
pub(crate) fn resolve_color_pal_at(
    config: &AppConfig,
    roots: &[PathBuf],
) -> (PathBuf, Option<String>) {
    let configured = &config.color_pal;

    if configured.is_file() {
        return (configured.clone(), None);
    }

    let mut candidates: Vec<PathBuf> = Vec::new();

    for root in roots {
        candidates.push(root.join(COLOR_PAL_NAME));

        for marker in DATA_DIR_NAMES {
            candidates.push(root.join(marker).join(COLOR_PAL_NAME));
        }
    }

    for candidate in candidates {
        if candidate.is_file() {
            let warning = format!(
                "{} не найден; COLOR.PAL грузится из fallback {}",
                configured.display(),
                candidate.display()
            );

            return (candidate, Some(warning));
        }
    }

    (configured.clone(), None)
}

/// Index of `*.FLC` in the data directory: lowercase name → path.
///
/// Case does not matter: in the repository the files are uppercase (`AGT.FLC`), while the
/// references in `MAX.RES` are lowercase (`agt.flc`); on Linux the file system distinguishes
/// case, so we look up by index rather than by a direct path.
/// Index of `*.MVE` files next to `MAX.RES` (lowercase names).
pub(crate) fn mve_index(dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut index = BTreeMap::new();

    let Ok(entries) = std::fs::read_dir(dir) else {
        return index;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        if name.ends_with(".mve") {
            index.insert(name, path);
        }
    }

    index
}

pub(crate) fn flc_index(dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut index = BTreeMap::new();

    let Ok(entries) = std::fs::read_dir(dir) else {
        return index;
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        if name.ends_with(".flc") {
            index.insert(name, path);
        }
    }

    index
}
