//! Data-directory scanning, archive file references and content digests.
//!
//! Split from `inventory` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn open_archive(path: &Path) -> Result<ResArchive, InventoryError> {
    ResArchive::open(path).map_err(|source| InventoryError::Archive {
        path: path.to_path_buf(),
        source,
    })
}

/// File names of one directory, keyed case-insensitively for resolution.
pub(crate) struct DiskFiles {
    /// Lower-case name → on-disk name.
    by_lower: BTreeMap<String, String>,
}

impl DiskFiles {
    /// Reads the regular file names of `dir`.
    ///
    /// Names are sorted before the map is built, so a case-insensitive
    /// collision resolves the same way on every run and every filesystem.
    pub(crate) fn scan(dir: &Path) -> Result<Self, InventoryError> {
        let entries = fs::read_dir(dir).map_err(|source| InventoryError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let mut names = Vec::new();

        for entry in entries {
            let entry = entry.map_err(|source| InventoryError::Io {
                path: dir.to_path_buf(),
                source,
            })?;
            let is_file = entry
                .file_type()
                .map_err(|source| InventoryError::Io {
                    path: entry.path(),
                    source,
                })?
                .is_file();

            if !is_file {
                continue;
            }

            // Game data names are ASCII; skip anything that is not UTF-8
            // instead of failing the whole inventory on an unrelated file.
            if let Some(name) = entry.file_name().to_str() {
                names.push(name.to_owned());
            }
        }

        names.sort();

        let mut by_lower = BTreeMap::new();

        for name in names {
            by_lower
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| name);
        }

        Ok(Self { by_lower })
    }

    /// On-disk name of `name` when the data directory contains it, ignoring
    /// ASCII case (the references are lower-case, the files are upper-case).
    pub(crate) fn resolve(&self, name: &str) -> Option<&str> {
        self.by_lower
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// Distinct file references of one archive.
#[derive(Debug, Default)]
pub(crate) struct ArchiveReferences {
    /// Number of reference records (a file may be referenced by several tags).
    pub(super) total: usize,
    /// Referenced name → tags asking for it.
    pub(super) unique: BTreeMap<String, BTreeSet<String>>,
}

impl ArchiveReferences {
    /// Collects the ASCIIZ file-name records of `archive`.
    pub(crate) fn collect(archive: &ResArchive) -> Self {
        let mut references = Self::default();

        for entry in archive.list() {
            if entry.size == 0 || entry.size > MAX_REFERENCE_BYTES {
                continue;
            }

            // Read this record's own body (not the first record of the tag):
            // a duplicate tag must not hide a reference.
            let start = entry.offset as usize;
            let Some(end) = start
                .checked_add(entry.size as usize)
                .filter(|&end| end <= archive.data().len())
            else {
                continue;
            };
            let Some(name) = parse_file_ref(&archive.data()[start..end]) else {
                continue;
            };

            // Only files of a known distribution class are references; this
            // keeps short text payloads from turning into file names.
            if AssetClass::from_file_name(name).is_none() {
                continue;
            }

            references.total += 1;
            references
                .unique
                .entry(name.to_owned())
                .or_default()
                .insert(entry.name.clone());
        }

        references
    }
}

/// Length and lower-case hex SHA-256 of a file.
pub(crate) fn hash_file(path: &Path) -> Result<(u64, String), InventoryError> {
    let mut file = fs::File::open(path).map_err(|source| InventoryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;

    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|source| InventoryError::Io {
                path: path.to_path_buf(),
                source,
            })?;

        if read == 0 {
            break;
        }

        hasher.update(&buffer[..read]);
        size += read as u64;
    }

    Ok((size, hex_digest(&hasher.finalize())))
}

pub(crate) fn hex_digest(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    let mut hex = String::with_capacity(digest.len() * 2);

    for &byte in digest {
        hex.push(HEX[usize::from(byte >> 4)] as char);
        hex.push(HEX[usize::from(byte & 0x0F)] as char);
    }

    hex
}
