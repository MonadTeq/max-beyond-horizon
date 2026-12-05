//! The inventory builder: required files, references, missions and the music allowlist.
//!
//! Split from `inventory` under HR-2.2; behaviour-neutral.

use super::*;

/// Builds the distribution manifest for `data_dir`.
///
/// `MAX.RES` and `PATCHES.RES` must parse (a hard error otherwise); every other
/// problem (a missing `COLOR.PAL`, a missing mission file, ...) is recorded in
/// the manifest instead of failing the build.
pub fn build(data_dir: impl AsRef<Path>) -> Result<DataInventory, InventoryError> {
    let dir = data_dir.as_ref();
    let disk = DiskFiles::scan(dir)?;

    let max_res_path = dir.join(MAX_RES_FILE);
    let patches_path = dir.join(PATCHES_RES_FILE);
    let max_res = open_archive(&max_res_path)?;
    let patches_res = open_archive(&patches_path)?;

    let mut builder = Builder::new(dir, disk);

    // Core files: always shipped, even though the archives carry the payloads
    // themselves (the files are the network `data_hash` input too).
    builder.expect_file(
        MAX_RES_FILE,
        AssetClass::Data,
        &[MAX_RES_FILE],
        "required core data file is missing",
    )?;
    builder.expect_file(
        PATCHES_RES_FILE,
        AssetClass::Data,
        &[PATCHES_RES_FILE],
        "required mission/unit archive is missing",
    )?;
    builder.expect_file(
        COLOR_PAL_FILE,
        AssetClass::Data,
        &[COLOR_PAL_FILE],
        "required palette file is missing",
    )?;
    builder.expect_file(
        SUBTITLES_FILE,
        AssetClass::Subtitles,
        &["PATCHES.RES:INTROSUB"],
        "subtitles file referenced by PATCHES.RES:INTROSUB is missing",
    )?;

    // External files: every ASCIIZ file-name record of both archives.
    let max_references = ArchiveReferences::collect(&max_res);
    let patches_references = ArchiveReferences::collect(&patches_res);
    let max_unresolved = builder.ingest_references(&max_references, MAX_RES_FILE)?;
    let patches_unresolved = builder.ingest_references(&patches_references, PATCHES_RES_FILE)?;

    // Mission registry and the prose briefings next to the saves.
    let registry = MissionRegistry::from_archive(&patches_res, dir);
    let mission = builder.ingest_missions(&registry)?;

    // Playlist cross-check: every tag the director can request must have a
    // file, unless the tag is on the retail allowlist.
    let music = builder.check_music(&max_res);

    let mut files: Vec<InventoryFile> = builder.files.into_values().collect();
    files.sort_by(|left, right| left.path.cmp(&right.path));

    let mut missing: Vec<MissingFile> = builder.missing.into_values().collect();
    missing.sort_by(|left, right| left.path.cmp(&right.path));

    let mut allowlisted_missing: Vec<MissingFile> = builder.allowlisted.into_values().collect();
    allowlisted_missing.sort_by(|left, right| left.path.cmp(&right.path));

    let totals = InventoryTotals {
        files: files.len(),
        bytes: files.iter().map(|file| file.size).sum(),
    };
    let classes = AssetClass::ALL
        .iter()
        .map(|&class| {
            let selected: Vec<&InventoryFile> =
                files.iter().filter(|file| file.class == class).collect();

            ClassCount {
                class,
                files: selected.len(),
                bytes: selected.iter().map(|file| file.size).sum(),
            }
        })
        .collect();

    let sources = InventorySources {
        max_res_entries: max_res.len(),
        max_res_file_references: max_references.total,
        max_res_unique_references: max_references.unique.len(),
        max_res_unresolved_references: max_unresolved,
        patches_res_entries: patches_res.len(),
        patches_res_file_references: patches_references.total,
        patches_res_unique_references: patches_references.unique.len(),
        patches_res_unresolved_references: patches_unresolved,
        mission_descriptors: registry.len(),
        mission_files: mission.referenced,
        mission_files_present: mission.present,
        mission_hashes_verified: mission.verified,
        mission_hashes_mismatched: mission.mismatched,
        mission_briefing_files: mission.briefing,
        music_tracks: music.tracks,
        music_files: files
            .iter()
            .filter(|file| file.class == AssetClass::Music)
            .count(),
        music_allowlisted_missing: music.allowlisted,
        music_missing: music.missing,
    };

    Ok(DataInventory {
        schema: INVENTORY_SCHEMA,
        sources,
        totals,
        classes,
        files,
        missing,
        allowlisted_missing,
    })
}

/// Mission counters gathered while the files are added.
struct MissionStats {
    referenced: usize,
    present: usize,
    verified: usize,
    mismatched: usize,
    briefing: usize,
}

/// Music counters gathered while the playlist is checked.
struct MusicStats {
    tracks: usize,
    allowlisted: usize,
    missing: usize,
}

/// Accumulates unique files and missing entries for [`build`].
struct Builder<'a> {
    dir: &'a Path,
    disk: DiskFiles,
    files: BTreeMap<String, InventoryFile>,
    missing: BTreeMap<String, MissingFile>,
    allowlisted: BTreeMap<String, MissingFile>,
}

impl<'a> Builder<'a> {
    fn new(dir: &'a Path, disk: DiskFiles) -> Self {
        Self {
            dir,
            disk,
            files: BTreeMap::new(),
            missing: BTreeMap::new(),
            allowlisted: BTreeMap::new(),
        }
    }

    /// Adds `name` as a required file or records it as missing.
    fn expect_file(
        &mut self,
        name: &str,
        class: AssetClass,
        referenced_by: &[&str],
        reason: &str,
    ) -> Result<(), InventoryError> {
        match self.disk.resolve(name) {
            Some(actual) => {
                let actual = actual.to_owned();

                self.add_file(&actual, class)
            }
            None => {
                self.record_missing(name, class, referenced_by, reason);

                Ok(())
            }
        }
    }

    /// Adds a file (deduplicated by case-insensitive name) and hashes it.
    fn add_file(&mut self, name: &str, class: AssetClass) -> Result<(), InventoryError> {
        let key = name.to_ascii_lowercase();

        if let Some(existing) = self.files.get(&key) {
            debug_assert_eq!(
                existing.class, class,
                "a shipped file must have exactly one class"
            );

            return Ok(());
        }

        let path = self.dir.join(name);
        let (size, sha256) = hash_file(&path)?;

        self.files.insert(
            key,
            InventoryFile {
                path: name.to_owned(),
                class,
                size,
                sha256,
            },
        );

        Ok(())
    }

    /// Records a required file that the data directory does not contain.
    fn record_missing(
        &mut self,
        path: &str,
        class: AssetClass,
        referenced_by: &[&str],
        reason: &str,
    ) {
        let key = path.to_ascii_lowercase();

        if self.files.contains_key(&key) {
            return;
        }

        if let Some(mut entry) = self.allowlisted.remove(&key) {
            entry.reason = reason.to_owned();
            push_tags(&mut entry.referenced_by, referenced_by);
            self.missing.insert(key, entry);

            return;
        }

        let entry = self.missing.entry(key).or_insert_with(|| MissingFile {
            path: path.to_owned(),
            class,
            referenced_by: Vec::new(),
            reason: reason.to_owned(),
        });

        push_tags(&mut entry.referenced_by, referenced_by);
    }

    /// Records a known retail gap; it does not make the manifest incomplete.
    fn record_allowlisted(
        &mut self,
        path: &str,
        class: AssetClass,
        referenced_by: &[&str],
        reason: &str,
    ) {
        let key = path.to_ascii_lowercase();

        if self.files.contains_key(&key) {
            return;
        }

        if let Some(entry) = self.missing.get_mut(&key) {
            push_tags(&mut entry.referenced_by, referenced_by);

            return;
        }

        let entry = self.allowlisted.entry(key).or_insert_with(|| MissingFile {
            path: path.to_owned(),
            class,
            referenced_by: Vec::new(),
            reason: reason.to_owned(),
        });

        push_tags(&mut entry.referenced_by, referenced_by);
    }

    /// Adds every resolvable reference and returns how many distinct names were
    /// absent from the data directory.
    fn ingest_references(
        &mut self,
        references: &ArchiveReferences,
        source: &str,
    ) -> Result<usize, InventoryError> {
        let mut unresolved = 0;

        for (name, tags) in &references.unique {
            let class = AssetClass::from_file_name(name)
                .expect("ArchiveReferences stores classified names only");

            if let Some(actual) = self.disk.resolve(name).map(str::to_owned) {
                self.add_file(&actual, class)?;

                continue;
            }

            unresolved += 1;

            let tags: Vec<&str> = tags.iter().map(String::as_str).collect();

            match class {
                // Legacy sound tags whose files the retail data set does not
                // ship: not part of the distribution (see the module docs).
                AssetClass::Sound => {}
                AssetClass::Music if music_is_allowlisted(&tags) => {
                    self.record_allowlisted(name, class, &tags, MUSIC_ALLOWLIST_REASON);
                }
                _ => {
                    let reason = format!("file referenced by {source} is missing");

                    self.record_missing(name, class, &tags, &reason);
                }
            }
        }

        Ok(unresolved)
    }

    /// Adds the registry mission files plus the `DESCR*` briefings and the
    /// campaign epilogue.
    fn ingest_missions(
        &mut self,
        registry: &MissionRegistry,
    ) -> Result<MissionStats, InventoryError> {
        let mut stats = MissionStats {
            referenced: 0,
            present: 0,
            verified: 0,
            mismatched: 0,
            briefing: 0,
        };

        for &category in &MISSION_CATEGORIES {
            for descriptor in registry.missions(category) {
                let Some(name) = descriptor.mission_name.as_deref() else {
                    continue;
                };

                stats.referenced += 1;

                if descriptor.mission_found {
                    let resolved = descriptor
                        .mission_path()
                        .and_then(Path::file_name)
                        .and_then(|name| name.to_str())
                        .unwrap_or(name);
                    // The registry may resolve a lower-case candidate
                    // (`save1.cam`) on a case-insensitive filesystem; the
                    // manifest always names the file as it is on disk.
                    let actual = self.disk.resolve(resolved).unwrap_or(resolved).to_owned();

                    self.add_file(&actual, AssetClass::Mission)?;
                    stats.present += 1;
                } else if mission_is_allowlisted(name) {
                    self.record_allowlisted(
                        name,
                        AssetClass::Mission,
                        &[descriptor.tag.as_str()],
                        MISSION_ALLOWLIST_REASON,
                    );
                } else {
                    self.record_missing(
                        name,
                        AssetClass::Mission,
                        &[descriptor.tag.as_str()],
                        "mission file referenced by the registry is missing",
                    );
                }

                match descriptor.hash_verified {
                    Some(true) => stats.verified += 1,
                    Some(false) => stats.mismatched += 1,
                    None => {}
                }
            }
        }

        // Briefings mirror the mission slots of the categories that have them.
        for (category, extension) in BRIEFING_EXTENSIONS {
            let slots = registry.missions(category).len();

            for slot in 1..=slots {
                let name = format!("DESCR{slot}.{extension}");

                match self.disk.resolve(&name).map(str::to_owned) {
                    Some(actual) => {
                        self.add_file(&actual, AssetClass::Mission)?;
                        stats.briefing += 1;
                    }
                    None => self.record_missing(
                        &name,
                        AssetClass::Mission,
                        &[category_tag(category)],
                        "mission briefing file is missing",
                    ),
                }
            }
        }

        match self.disk.resolve(CAMPAIGN_EPILOGUE_FILE).map(str::to_owned) {
            Some(actual) => {
                self.add_file(&actual, AssetClass::Mission)?;
                stats.briefing += 1;
            }
            None => self.record_missing(
                CAMPAIGN_EPILOGUE_FILE,
                AssetClass::Mission,
                &["campaign epilogue"],
                "campaign epilogue file is missing",
            ),
        }

        Ok(stats)
    }

    /// Counts the music tags that resolve and records the ones that do not.
    fn check_music(&mut self, max_res: &ResArchive) -> MusicStats {
        let mut stats = MusicStats {
            tracks: MUSIC_TRACKS.len(),
            allowlisted: 0,
            missing: 0,
        };

        for tag in MUSIC_TRACKS {
            let reference = max_res.file_reference(tag);

            if reference.and_then(|name| self.disk.resolve(name)).is_some() {
                continue;
            }

            if ALLOWLISTED_MISSING_MUSIC.contains(&tag) {
                stats.allowlisted += 1;

                continue;
            }

            stats.missing += 1;

            let path = reference.unwrap_or(tag);

            self.record_missing(
                path,
                AssetClass::Music,
                &[tag],
                "music track is missing from the data set",
            );
        }

        stats
    }
}

/// All mission categories (`MISSION_CATEGORY_*`), in the C++ enum order.
const MISSION_CATEGORIES: [MissionCategory; 8] = [
    MissionCategory::Custom,
    MissionCategory::Training,
    MissionCategory::Campaign,
    MissionCategory::HotSeat,
    MissionCategory::Multiplayer,
    MissionCategory::Demo,
    MissionCategory::Scenario,
    MissionCategory::MultiPlayerScenario,
];

fn category_tag(category: MissionCategory) -> &'static str {
    match category {
        MissionCategory::Custom => "Custom",
        MissionCategory::Training => "Training",
        MissionCategory::Campaign => "Campaign",
        MissionCategory::HotSeat => "Hot-seat",
        MissionCategory::Multiplayer => "Multiplayer",
        MissionCategory::Demo => "Demo",
        MissionCategory::Scenario => "Scenario",
        MissionCategory::MultiPlayerScenario => "Multiplayer Scenario",
    }
}

fn push_tags(entry: &mut Vec<String>, tags: &[&str]) {
    for tag in tags {
        if !entry.iter().any(|existing| existing == tag) {
            entry.push((*tag).to_owned());
        }
    }

    entry.sort();
}

pub(crate) fn music_is_allowlisted(tags: &[&str]) -> bool {
    !tags.is_empty()
        && tags
            .iter()
            .all(|tag| ALLOWLISTED_MISSING_MUSIC.contains(tag))
}

fn mission_is_allowlisted(name: &str) -> bool {
    ALLOWLISTED_MISSING_MISSIONS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(name))
}
