//! The provenance gates: the interface recipe, the manifest gaps, the quantizer
//! palette and the freeze list.
//!
//! Split from `check` under HR-2.2; behaviour-neutral.

use super::*;

/// Verifies the interface split recorded in the recipe against the data.
///
/// The split rule lives in the tool ([`hybrid::LARGE_MIN_AREA_PX2`]) and the recipe
/// is the frozen record of it. A recipe that names another threshold, another count
/// or another picture list means the bank was assembled with a different rule: the
/// hybrid contract is broken even when every file matches its own hash, because the
/// next `extract`/`reproduce` would reassemble a different set.
pub(super) fn verify_ui_split(
    summary: &mut CheckSummary,
    ui_mode: UiMode,
    recipe: &extract::UiRecipe,
    split: &Split,
) {
    let Some(recorded) = &recipe.split else {
        if ui_mode == UiMode::Hybrid {
            summary.failures.push(
                "meta/recipe.json records `ui_mode: hybrid` without a `ui_split` block".to_string(),
            );
        }

        return;
    };

    if ui_mode != UiMode::Hybrid {
        return;
    }

    if recipe.large_min_area_px2 != Some(hybrid::LARGE_MIN_AREA_PX2) {
        summary.failures.push(format!(
            "meta/recipe.json records ui_large_min_area_px2 {:?}, the split rule uses {}",
            recipe.large_min_area_px2,
            hybrid::LARGE_MIN_AREA_PX2
        ));
    }

    if (recorded.pictures, recorded.large, recorded.small)
        != (split.pictures, split.large, split.small)
    {
        summary.failures.push(format!(
            "meta/recipe.json records {} pictures ({} large / {} small), the data splits {} \
             ({} / {})",
            recorded.pictures,
            recorded.large,
            recorded.small,
            split.pictures,
            split.large,
            split.small
        ));
    }

    if (recorded.large_big_images, recorded.large_simple_images)
        != (split.large_big_images, split.large_simple_images)
    {
        summary.failures.push(format!(
            "meta/recipe.json records {} BigImage / {} SimpleImage large pictures, the data \
             splits {} / {}",
            recorded.large_big_images,
            recorded.large_simple_images,
            split.large_big_images,
            split.large_simple_images
        ));
    }

    if recorded.large_names != split.large_names {
        let recorded_names: BTreeSet<&str> =
            recorded.large_names.iter().map(String::as_str).collect();
        let data_names: BTreeSet<&str> = split.large_names.iter().map(String::as_str).collect();

        summary.failures.push(format!(
            "meta/recipe.json freezes a different large-picture list ({} name(s) only in the \
             recipe, {} only in the data)",
            recorded_names.difference(&data_names).count(),
            data_names.difference(&recorded_names).count()
        ));
    }
}

/// Verifies the manifest's gap section against the tags the bank skipped.
///
/// The gate is exact: every gap the bank re-derived at a checked scale must be
/// declared with the same tag count and the policy reason, and a declared wildcard
/// must be an allowlisted policy — otherwise a missing tag could hide behind a gap.
pub(super) fn validate_gaps(
    summary: &mut CheckSummary,
    declared: &[remaster_encode::manifest::Gap],
    scales: &[u32],
) -> bool {
    let mut expected: BTreeMap<String, usize> = BTreeMap::new();

    for scale in &summary.scales {
        for (pattern, tags) in &scale.gaps {
            *expected.entry(pattern.clone()).or_default() += *tags;
        }
    }

    let checked: BTreeSet<u32> = scales.iter().copied().collect();
    let mut declared_by_pattern: BTreeMap<&str, &remaster_encode::manifest::Gap> = BTreeMap::new();
    let mut ok = true;

    for gap in declared {
        declared_by_pattern.insert(gap.pattern.as_str(), gap);

        let Some(policy) = gap_policy_of_pattern(&gap.pattern) else {
            summary.failures.push(format!(
                "manifest declares an unallowlisted gap: {}",
                gap.pattern
            ));
            ok = false;

            continue;
        };

        if scale_of_tag(&gap.pattern) != Some(policy.scale) {
            summary.failures.push(format!(
                "manifest gap `{}` does not name the policy scale x{}",
                gap.pattern, policy.scale
            ));
            ok = false;

            continue;
        }

        if gap.reason != policy.reason {
            summary.failures.push(format!(
                "manifest gap `{}` carries a reason that is not the policy reason",
                gap.pattern
            ));
            ok = false;
        }

        // A scale the check does not cover is not re-derived, so its count cannot
        // be verified against the bank here.
        if !checked.contains(&policy.scale) {
            continue;
        }

        let derived = expected.get(&gap.pattern).copied().unwrap_or(0);

        if gap.tags != derived {
            summary.failures.push(format!(
                "manifest gap `{}` declares {} tags, the bank skipped {derived}",
                gap.pattern, gap.tags
            ));
            ok = false;
        }
    }

    for (pattern, tags) in &expected {
        if !declared_by_pattern.contains_key(pattern.as_str()) {
            summary.failures.push(format!(
                "the manifest does not declare the allowlisted gap `{pattern}` ({tags} tags)"
            ));
            ok = false;
        }
    }

    ok
}

/// Gate G2''' provenance: the quantizer's preview palette must be the system palette
/// the runtime paints with.
///
/// The sprite indices are drawn with `FRAMEPIC`'s palette in slots `0..64` and
/// `160..256` (`World::ApplyPaletteAndTints`, `world.cpp:329-331`; the port's
/// `max_app::assets::system_palette`), with the 6-bit DAC truncation. `COLOR.PAL`
/// carries the placeholder magenta `(53, 1, 63) · 4` in `9..32`, so quantizing by
/// it gave every light and every smoke shade the same RGB; the lower-index
/// tie-break then collapsed the factory smoke onto slot 9 (light blue) or 15 (red).
///
/// Slots `64..160` are replaced by the planet `.WRL` palette at map load and the
/// tool has not chosen a canonical planet for them (a Graphic Programmer decision),
/// so they are not part of the comparison.
pub(super) fn verify_preview_palette(data: &GameData, preview: &PreviewPalette) -> Result<usize> {
    let framepic = data.big_image("FRAMEPIC")?;
    let mut mismatched = 0;

    for index in (0..256).filter(|index| *index < 64 || *index >= 160) {
        let entry = &framepic.palette[index * 3..index * 3 + 3];
        let expected = [entry[0] & 0xFC, entry[1] & 0xFC, entry[2] & 0xFC];

        if preview.color(index as u8) != expected {
            mismatched += 1;
        }
    }

    Ok(mismatched)
}

/// Verifies `meta/sources.sha256` against the files on disk.
pub(super) fn verify_freeze(bank: &ArtBank, summary: &mut CheckSummary) -> Result<()> {
    let freeze = extract::read_freeze(bank)?;
    summary.freeze_entries = freeze.len();

    if freeze.is_empty() {
        summary
            .failures
            .push("freeze list is empty (meta/sources.sha256)".to_string());

        return Ok(());
    }

    let mut listed = BTreeSet::new();

    for (relative, expected) in &freeze {
        listed.insert(relative.clone());
        let path = bank.dir().join(relative);

        if !path.is_file() {
            summary
                .failures
                .push(format!("freeze list names a missing file: {relative}"));

            continue;
        }

        let actual = extract::file_sha256(&path)?;

        if actual != *expected {
            summary
                .failures
                .push(format!("frozen source changed: {relative}"));
        }
    }

    // Every PNG of the bank must be frozen: an unfrozen source would enter the
    // encode without the owner ever seeing it in the manifest.
    for scale in SCALES {
        let directory = bank.sources(scale);

        if !directory.is_dir() {
            continue;
        }

        for entry in std::fs::read_dir(&directory)? {
            let path = entry?.path();

            if !path.is_file() {
                continue;
            }

            let relative = format!(
                "{}/{}",
                directory
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_default()
            );

            if !listed.contains(&relative) {
                summary
                    .failures
                    .push(format!("source is not in the freeze list: {relative}"));
            }
        }
    }

    Ok(())
}

impl Palettes {
    pub(super) fn load(data: &GameData) -> Result<Self> {
        let mut by_world = BTreeMap::new();

        for world in data.worlds() {
            let map = data.wrl(world)?;
            let mask = MapPalette::from_wrl(map.palette()).color_mask();
            let animated = (0..map.tile_count() as usize)
                .map(|tile_id| {
                    map.tiles()
                        .get(tile_id * 4096..tile_id * 4096 + 4096)
                        .is_some_and(|pixels| {
                            pixels
                                .iter()
                                .any(|index| max_render::palette::is_cycled_index(*index))
                        })
                })
                .collect();

            by_world.insert((*world).to_string(), WorldPalette { mask, animated });
        }

        Ok(Self { by_world })
    }

    pub(super) fn get(&self, world: &str) -> Option<&WorldPalette> {
        self.by_world.get(world)
    }
}

/// Whether every source index the frame has in `start..=end` has the same preview
/// colour on a slot of **another palette cycle**.
///
/// The original palette contains identical entries in different cycle groups
/// (`19`, `23` and `25` are all `(15, 15, 15)`); a tie between two cycle
/// candidates moves such a texel to the earlier group, so a group can lose all of
/// its texels without changing the colour. That is harmless and is not a gate
/// failure. A group whose colours are unique among the cycle ranges must stay
/// represented.
///
/// A duplicate on a **static** slot is not an excuse: the quantizer's anchor-class
/// tie-break keeps a static texel static, so a body colour that ties with a cycle
/// slot never moves into the cycle range (`glow-clan-landing.md` §1.2). Excusing
/// that case was the hole the "glowing building" defect slipped through.
pub(super) fn group_ties_in_other_cycles(
    source_indices: &[bool; 256],
    preview: &PreviewPalette,
    start: u8,
    end: u8,
) -> bool {
    let mut any = false;

    for index in start..=end {
        if !source_indices[usize::from(index)] {
            continue;
        }

        any = true;
        let colour = preview.color(index);
        let duplicated = (0..=u8::MAX).any(|other| {
            !(start..=end).contains(&other)
                && max_render::palette::is_cycled_index(other)
                && preview.color(other) == colour
        });

        if !duplicated {
            return false;
        }
    }

    any
}
