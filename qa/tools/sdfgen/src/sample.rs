//! `sample`: the class-A coverage-mask source bank and the scope recipe.
//!
//! The inventory is fixed by `sdf-sprite-classification.md` §3: the 80
//! body-resource `UnitType`s, and for each the hull, turret, firing and
//! connector frame ranges named by the client's own `SC_UNITS`/`D_*` table
//! (a resource may contain extra frames the game never draws). `MASTER`,
//! explosions, projectiles and shadows are excluded.
//!
//! Each frame becomes an 8-bit grayscale PNG `sdf_sprite_<RES>_<FRAME:03>_x1.png`
//! whose value is the frame's own coverage (`pixels[y*w+x].is_some()`, exactly
//! the renderer's `COVERAGE_CHANNEL`). The PNG is the frozen, hashable source
//! the determinism gate re-derives from; the PNG round-trip is lossless for the
//! 8-bit mask.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_app::cargo_unit_data::unit_frame_data;
use max_assets::res::ResArchive;
use max_assets::sprite::{decode_sprite, FrameInfo};
use serde::Serialize;

use crate::encode::{write_coverage_png, KTX_RS_VERSION, ZSTD_LEVEL};
use crate::field::SPREAD;
use crate::manifest::EncoderInfo;
use crate::{class_a_units, Layout, RECIPE_FILE};

/// Outcome of a `sample` run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SampleSummary {
    /// Number of class-A body resources decoded.
    pub resources: usize,
    /// Number of frames (coverage PNGs) written.
    pub frames: usize,
    /// Total PNG bytes written.
    pub bytes: u64,
    /// Output source directory.
    pub sources: PathBuf,
    /// Output recipe path.
    pub recipe: PathBuf,
}

/// The `sdf-recipe.json` schema (deterministic: fixed fields, no timestamp).
#[derive(Debug, Clone, Serialize)]
struct Recipe {
    version: u32,
    generator: String,
    algorithm: &'static str,
    spread: f64,
    resolution: &'static str,
    emission: &'static str,
    format: &'static str,
    channels: u32,
    transport: &'static str,
    zstd_level: u32,
    thread_count: u32,
    quantization: &'static str,
    source_mask: &'static str,
    dependencies: Dependencies,
    class_a: ClassA,
    sources: &'static str,
    bank: &'static str,
    note: &'static str,
}

/// Pinned dependency versions (must match `Cargo.toml`).
#[derive(Debug, Clone, Serialize)]
struct Dependencies {
    ktx_rs: &'static str,
    image: &'static str,
    ruzstd: &'static str,
    sha2: &'static str,
}

/// Inventory counts of the source bank.
#[derive(Debug, Clone, Serialize)]
struct ClassA {
    types: usize,
    body_resources: usize,
    frames: usize,
}

/// Builds the coverage-mask bank from `MAX.RES` and writes the recipe.
///
/// `out` defaults to `game-assets/hd/sdf-sources`; the recipe always goes to
/// `game-assets/hd/meta/sdf-recipe.json`.
pub fn run(root: &Path, out: Option<&Path>) -> Result<SampleSummary> {
    let layout = Layout::new(root);
    let out = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.sources());
    let max_res = root.join("origins/max-original/MAX.RES");
    let archive =
        ResArchive::open(&max_res).with_context(|| format!("cannot open {}", max_res.display()))?;

    std::fs::create_dir_all(&out).with_context(|| format!("cannot create {}", out.display()))?;

    let units = class_a_units();
    let mut generated = BTreeSet::new();
    let mut frames = 0_usize;
    let mut bytes = 0_u64;

    for unit_type in &units {
        let resource = unit_type.tag();
        let data_resource = unit_frame_data(*unit_type)
            .with_context(|| format!("`{resource}` has no SC_UNITS frame-info resource"))?;
        let info_bytes = archive
            .read(data_resource)
            .with_context(|| format!("MAX.RES has no `{data_resource}` frame info"))?;
        let info = FrameInfo::decode(info_bytes)
            .with_context(|| format!("cannot decode the `{data_resource}` frame info"))?;

        let body = archive
            .read(resource)
            .with_context(|| format!("MAX.RES has no `{resource}` sprite"))?;
        let sheet = decode_sprite(body)
            .with_context(|| format!("cannot decode the `{resource}` sprite"))?;

        let mut indices = BTreeSet::new();
        for (group, base, count) in [
            ("hull", info.image_base, info.image_count),
            ("turret", info.turret_image_base, info.turret_image_count),
            ("firing", info.firing_image_base, info.firing_image_count),
            (
                "connector",
                info.connector_image_base,
                info.connector_image_count,
            ),
        ] {
            let range = frame_range(base, count, sheet.len(), group == "hull");
            indices.extend(range);
        }

        for index in indices {
            let frame_index = u16::try_from(index)
                .with_context(|| format!("`{resource}` has more than 65535 frames"))?;
            let frame = sheet
                .frame(index)
                .with_context(|| format!("`{resource}` has no frame {index}"))?;
            let tag = crate::tag(resource, frame_index);
            let path = out.join(format!("{tag}.png"));
            let coverage: Vec<bool> = frame.pixels.iter().map(|pixel| pixel.is_some()).collect();

            write_coverage_png(
                &path,
                &coverage,
                u32::from(frame.width),
                u32::from(frame.height),
            )
            .with_context(|| format!("cannot write the coverage of `{tag}`"))?;
            bytes += std::fs::metadata(&path)
                .with_context(|| format!("cannot stat {}", path.display()))?
                .len();
            frames += 1;
            generated.insert(tag);
        }
    }

    remove_stale_pngs(&out, &generated)?;
    write_recipe(&layout, units.len(), frames)?;

    Ok(SampleSummary {
        resources: units.len(),
        frames,
        bytes,
        sources: out,
        recipe: layout.recipe(),
    })
}

/// The `base..base + count` range of one frame group, clamped to the sprite
/// length — the same rule as `max-resources-exporter`'s `FrameRanges::new`.
///
/// A sprite resource may carry extra frames the game never draws (e.g.
/// `BULLDOZR` has 16 frames, its hull range is 0..8). The hull group's
/// `image_count == 0` means "the whole sprite", the other groups mean "none".
/// The inventory is the union of the four ranges, exactly the design's frame
/// counts.
fn frame_range(base: u8, count: u8, total: usize, whole_when_zero: bool) -> std::ops::Range<usize> {
    if whole_when_zero && count == 0 {
        return 0..total;
    }
    let start = usize::from(base).min(total);
    let end = (usize::from(base) + usize::from(count)).min(total);

    start..end
}

/// Removes SDF coverage PNGs that the current inventory did not write.
fn remove_stale_pngs(out: &Path, generated: &BTreeSet<String>) -> Result<()> {
    let read_dir =
        std::fs::read_dir(out).with_context(|| format!("cannot list {}", out.display()))?;
    for entry in read_dir {
        let entry = entry.with_context(|| format!("cannot list {}", out.display()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(tag) = name.strip_suffix(".png") else {
            continue;
        };
        if tag.starts_with("sdf_sprite_") && !generated.contains(tag) {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(())
}

/// Writes `game-assets/hd/meta/sdf-recipe.json`.
fn write_recipe(layout: &Layout, resources: usize, frames: usize) -> Result<()> {
    let encoder = EncoderInfo::new();
    let dependencies = Dependencies {
        ktx_rs: KTX_RS_VERSION,
        image: crate::manifest::IMAGE_VERSION,
        ruzstd: crate::manifest::RUZSTD_VERSION,
        sha2: crate::manifest::SHA2_VERSION,
    };
    let recipe = Recipe {
        version: 1,
        generator: format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        algorithm: "two-pass 8SSEDT (Felzenszwalb-Huttenlocher), single-threaded, f64",
        spread: SPREAD,
        resolution: "1:1",
        emission: "x1-only (D5: one field per frame, no x2/x4 duplication)",
        format: "r8_unorm",
        channels: 1,
        transport: "ktx2+zstd (lossless)",
        zstd_level: ZSTD_LEVEL,
        thread_count: encoder.thread_count,
        quantization: "round_ties_even((sd + spread) / (2 * spread) * 255), clamp 0..255; inside > 0",
        source_mask: "8-bit grayscale PNG, 255 = covered, 0 = transparent; threshold 128 on read",
        dependencies,
        class_a: ClassA {
            types: 81,
            body_resources: resources,
            frames,
        },
        sources: crate::SOURCES_DIR,
        bank: crate::BANK_DIR,
        note: "Class A is the 81 UnitTypes of sdf-sprite-classification.md; MASTER has no body resource, so 80 resources are sampled. Each resource's hull/turret/firing/connector ranges from the client's SC_UNITS/D_* table are emitted (1354 frames); unreferenced frames are excluded. Shadows and class-B/C assets are excluded.",
    };

    let mut json = serde_json::to_string_pretty(&recipe).context("cannot serialize the recipe")?;
    json.push('\n');
    std::fs::create_dir_all(layout.meta())
        .with_context(|| format!("cannot create {}", layout.meta().display()))?;
    let path = layout.meta().join(RECIPE_FILE);
    std::fs::write(&path, json).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_ranges_clamp_and_the_hull_falls_back_to_all_frames() {
        assert_eq!(frame_range(0, 8, 16, true), 0..8);
        assert_eq!(frame_range(16, 16, 16, false), 16..16);
        assert_eq!(frame_range(0, 0, 5, true), 0..5);
        assert_eq!(frame_range(0, 0, 5, false), 0..0);
        assert_eq!(frame_range(250, 10, 32, false), 32..32);
    }
}
