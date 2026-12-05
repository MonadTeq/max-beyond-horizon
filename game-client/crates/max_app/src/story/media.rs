//! Story media resolution: briefing backgrounds, videos and music.
//!
//! Split from `story` under HR-2.2; behaviour-neutral.

use super::*;

/// Resolves `story.background` to a resource tag and a decoded picture.
///
/// The oracle picks a random id of the list (`Randomizer_Generate`); the port picks
/// deterministically from `seed` and falls through every id when a resource cannot
/// be decoded (a visible diagnostic instead of an empty screen).
pub(crate) fn resolve_background(
    media: Option<&Media>,
    seed: usize,
    max_res: Option<&ResArchive>,
    data_dir: &Path,
    diagnostics: &mut Vec<String>,
) -> (Option<String>, Option<BigImage>) {
    let Some(media) = media else {
        return (None, None);
    };
    let Some(resource) = media.resource.as_ref() else {
        return (None, None);
    };

    match resource {
        MediaResource::Ids(ids) => {
            if ids.is_empty() {
                return (None, None);
            }

            let start = seed % ids.len();

            for offset in 0..ids.len() {
                let id = &ids[(start + offset) % ids.len()];
                let Some(max_res) = max_res else {
                    diagnostics.push(format!(
                        "story background {id}: MAX.RES is not loaded - \
                         briefing background fallback"
                    ));
                    break;
                };

                match max_res
                    .read(id)
                    .ok()
                    .and_then(|bytes| BigImage::decode(bytes).ok())
                {
                    Some(image) => return (Some(id.clone()), Some(image)),
                    None => diagnostics.push(format!(
                        "story background {id}: the resource is missing or not a picture"
                    )),
                }
            }

            (None, None)
        }
        MediaResource::Files(files) => {
            for file in files {
                let Some(path) = resolve_media_file(data_dir, file) else {
                    diagnostics.push(format!(
                        "story background {file}: no such file in {}",
                        data_dir.display()
                    ));
                    continue;
                };

                match fs::read(&path)
                    .ok()
                    .and_then(|bytes| BigImage::decode(&bytes).ok())
                {
                    Some(image) => return (Some(path.display().to_string()), Some(image)),
                    None => diagnostics.push(format!(
                        "story background {}: the file is not a picture",
                        path.display()
                    )),
                }
            }

            (None, None)
        }
    }
}

/// Resolves the `story.video` entries to files next to `MAX.RES`.
///
/// The oracle's resource body is an ASCIIZ file name (`DEMO2FLC` → `maxmve2.mve`,
/// `ResourceManager_OpenFileResource`), so an id is followed by
/// [`ResArchive::file_reference`]. File entries are relative to the data directory.
pub(crate) fn resolve_videos(
    media: Option<&Media>,
    max_res: Option<&ResArchive>,
    data_dir: &Path,
    diagnostics: &mut Vec<String>,
) -> Vec<PathBuf> {
    let Some(media) = media else {
        return Vec::new();
    };
    let Some(resource) = media.resource.as_ref() else {
        return Vec::new();
    };

    let mut videos = Vec::new();

    match resource {
        MediaResource::Ids(ids) => {
            for id in ids {
                let Some(max_res) = max_res else {
                    diagnostics.push(format!(
                        "story video {id}: MAX.RES is not loaded - the video is skipped"
                    ));
                    continue;
                };
                let Some(name) = max_res.file_reference(id) else {
                    diagnostics.push(format!(
                        "story video {id}: the resource is not a file reference"
                    ));
                    continue;
                };

                match resolve_media_file(data_dir, name) {
                    Some(path) => videos.push(path),
                    None => diagnostics.push(format!(
                        "story video {id} -> {name}: the file is missing in {}",
                        data_dir.display()
                    )),
                }
            }
        }
        MediaResource::Files(files) => {
            for file in files {
                match resolve_media_file(data_dir, file) {
                    Some(path) => videos.push(path),
                    None => diagnostics.push(format!(
                        "story video {file}: no such file in {}",
                        data_dir.display()
                    )),
                }
            }
        }
    }

    videos
}

/// Resolves `story.music` to a resource tag for [`crate::music::MusicDirector`].
///
/// `Media.resource.file` is a `/// \todo` in the oracle (`menu.cpp:791-793`), so a
/// file entry is a visible diagnostic; the tag form is what the shipped missions use.
pub(crate) fn resolve_music(
    media: Option<&Media>,
    diagnostics: &mut Vec<String>,
) -> Option<String> {
    let media = media?;
    let resource = media.resource.as_ref()?;

    match resource {
        MediaResource::Ids(ids) => ids.first().cloned(),
        MediaResource::Files(files) => {
            diagnostics.push(format!(
                "story music file {}: the file form is not implemented by the oracle",
                files.join(", ")
            ));
            None
        }
    }
}

/// Finds `name` in `data_dir` (lowercase, uppercase, exact, then case-insensitively —
/// the same order as `ResourceManager_GetFileResourcePath`).
pub(crate) fn resolve_media_file(data_dir: &Path, name: &str) -> Option<PathBuf> {
    for candidate in [
        name.to_ascii_lowercase(),
        name.to_ascii_uppercase(),
        name.to_string(),
    ] {
        let path = data_dir.join(&candidate);

        if path.is_file() {
            return Some(path);
        }
    }

    // A path with sub-directories is not scanned for a case-insensitive match.
    if name.contains(['/', '\\']) {
        return None;
    }

    let entries = fs::read_dir(data_dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(name)
        })
        .map(|entry| entry.path())
        .collect();

    matches.sort();

    matches.into_iter().next()
}
