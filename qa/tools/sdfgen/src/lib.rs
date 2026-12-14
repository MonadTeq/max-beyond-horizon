//! Build-time signed-distance-field generator for class-A sprites.
//!
//! The tool implements G1 of `docs/graphics/sdf-pipeline-design.md`:
//!
//! * [`sample`] — decode the class-A coverage masks from `MAX.RES` to an 8-bit
//!   grayscale PNG bank (`game-assets/hd/sdf-sources/`) and record the recipe;
//! * [`field`] — the deterministic two-pass 8SSEDT
//!   (Felzenszwalb–Huttenlocher) over `f64`, `inside > 0`, spread 8 px,
//!   `round_ties_even` quantization to `R8 UNORM`;
//! * [`encode`] — R8 UNORM KTX2 + Zstandard transport and the PNG codec;
//! * [`manifest`] — the `sdf-manifest.json` schema and the encoder identity;
//! * [`freeze`] — the SHA-256 source freeze list (`meta/sdf-sources.sha256`);
//! * [`check`] — freeze verification, deterministic re-derivation and the
//!   committed-field comparison, with a markdown gate report;
//! * [`reproduce`] — re-derive the whole bank into a scratch directory and
//!   compare every file hash with the committed bank;
//! * [`stage`] — copy the field bank into the runtime remaster root and merge
//!   its tags into the single `remaster-manifest.json`;
//! * [`golden`] — the committed coverage A/B frames (SDF versus the ordinary
//!   draw at ×1/×2/×3/×4 and fractional ×2.5) and their scale-invariance gate.
//!
//! Defaults fixed by the design and documented for overrides:
//!
//! * **D5** — the field is emitted once at `x1`:
//!   `sdf_sprite_<RES>_<FRAME:03>_x1`; there is no `x2`/`x4` duplicate.
//! * **Field bank** — `game-assets/hd/sdf/`; the frozen coverage masks are
//!   `game-assets/hd/sdf-sources/`; the freeze list and recipe are
//!   `game-assets/hd/meta/`.
//! * **Algorithm** — two-pass 8SSEDT, single-threaded, `f64`, spread 8 px,
//!   `inside > 0`, contour at `0.5`; R8 UNORM KTX2 with Zstandard level 19.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_types::enums::UnitType;

pub mod check;
pub mod encode;
pub mod field;
pub mod freeze;
pub mod generate;
pub mod golden;
pub mod manifest;
pub mod reproduce;
pub mod sample;
pub mod stage;

/// Coverage-mask source directory, relative to the repository root.
pub const SOURCES_DIR: &str = "game-assets/hd/sdf-sources";
/// Coverage-mask directory relative to the `game-assets/hd` root: the prefix
/// of every freeze-list entry (mirrors art-bank's `sources_x<S>/` entries).
pub const SOURCES_PREFIX: &str = "sdf-sources";
/// Generated field bank directory, relative to the repository root (the
/// override is `generate --out`).
pub const BANK_DIR: &str = "game-assets/hd/sdf";
/// Metadata directory, relative to the repository root.
pub const META_DIR: &str = "game-assets/hd/meta";
/// Scope recipe (`spread`, resolution, algorithm, tool versions).
pub const RECIPE_FILE: &str = "sdf-recipe.json";
/// Freeze list of every coverage PNG (`sha256sum` format).
pub const SOURCES_FILE: &str = "sdf-sources.sha256";
/// Tag → field-entry manifest.
pub const MANIFEST_FILE: &str = "sdf-manifest.json";
/// D5: the field is authored at 1:1 and emitted once with the `x1` suffix.
pub const SCALE: u32 = 1;
/// Scratch directory of `reproduce` under the repository root.
pub const REPRODUCE_DIR: &str = "target/sdfgen-reproduce";
/// Committed SDF golden frames, relative to the repository root.
pub const GOLDEN_DIR: &str = "qa/golden/sdf";
/// Default runtime remaster root the field bank is staged into.
pub const REMASTER_DIR: &str = "target/remaster";

/// Manifest tag of a class-A SDF field: `sdf_sprite_<RES>_<FRAME:03>_x1`.
///
/// The `<S>` slot of the tag grammar stays reserved for a future per-scale
/// field; v1 always writes `x1` (decision D5).
pub fn tag(resource: &str, frame: u16) -> String {
    format!("sdf_sprite_{resource}_{frame:03}_x{SCALE}")
}

/// Parses an SDF tag back into `(resource, frame)`; `None` for a foreign tag.
pub fn parse_tag(tag: &str) -> Option<(&str, u16)> {
    let rest = tag.strip_prefix("sdf_sprite_")?;
    let suffix = format!("_x{SCALE}");
    let rest = rest.strip_suffix(&suffix)?;
    let split = rest.len().checked_sub(4)?;
    let (resource, frame) = rest.split_at(split);
    let frame = frame.strip_prefix('_')?.parse::<u16>().ok()?;
    (!resource.is_empty()).then_some((resource, frame))
}

/// The class-A membership fixed by `sdf-sprite-classification.md` §3.
///
/// Class A is every `UnitType` except the five explosions (`0x2B`–`0x2F`), the
/// placeholder `MASTER` (`0x30`, no body resource) and the seven projectiles/
/// trails (`0x54`–`0x5A`). The 80 remaining types all have a body sprite.
pub fn is_class_a(unit_type: UnitType) -> bool {
    !matches!(u16::from(unit_type), 0x2B..=0x30 | 0x54..=0x5A)
}

/// The class-A `UnitType`s, in `UnitType` order.
pub fn class_a_units() -> Vec<UnitType> {
    UnitType::ALL
        .iter()
        .copied()
        .filter(|unit_type| is_class_a(*unit_type))
        .collect()
}

/// The `SC_UNITS` body resource tokens of class A, in `UnitType` order.
pub fn class_a_resources() -> Vec<&'static str> {
    class_a_units().iter().map(UnitType::tag).collect()
}

/// Repository root: `--root`, next to the crate, or upwards from the CWD.
///
/// The marker is `game-assets/hd` (present in every checkout, including the
/// data-less CI), with `origins/max-original/MAX.RES` as the fallback so
/// `sample` still finds its data in a sparse tree.
pub fn find_root(arguments: &[String]) -> Result<PathBuf> {
    if let Some(index) = arguments.iter().position(|argument| argument == "--root") {
        let value = arguments
            .get(index + 1)
            .context("`--root` needs a directory")?;
        let path = PathBuf::from(value);

        return Ok(path.canonicalize().unwrap_or(path));
    }

    let candidates = [
        std::env::current_dir()?,
        Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf(),
    ];

    for start in candidates {
        for ancestor in start.ancestors() {
            if ancestor.join("game-assets/hd").is_dir()
                || ancestor.join("origins/max-original/MAX.RES").is_file()
            {
                return Ok(ancestor.to_path_buf());
            }
        }
    }

    anyhow::bail!("cannot find the repository root (game-assets/hd); pass --root")
}

/// A `--out`-style directory option: the argument value or the default.
pub fn directory_option(arguments: &[String], name: &str) -> Option<PathBuf> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index + 1))
        .map(PathBuf::from)
}

/// The default paths of a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Repository root.
    pub root: PathBuf,
}

impl Layout {
    /// Layout rooted at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Frozen coverage-mask PNGs.
    pub fn sources(&self) -> PathBuf {
        self.root.join(SOURCES_DIR)
    }

    /// Generated field bank.
    pub fn bank(&self) -> PathBuf {
        self.root.join(BANK_DIR)
    }

    /// Metadata directory (freeze list, recipe).
    pub fn meta(&self) -> PathBuf {
        self.root.join(META_DIR)
    }

    /// Freeze list path.
    pub fn freeze_list(&self) -> PathBuf {
        self.meta().join(SOURCES_FILE)
    }

    /// Recipe path.
    pub fn recipe(&self) -> PathBuf {
        self.meta().join(RECIPE_FILE)
    }

    /// Bank manifest path.
    pub fn manifest(&self) -> PathBuf {
        self.bank().join(MANIFEST_FILE)
    }

    /// Default `reproduce` scratch directory (outside the committed bank).
    pub fn reproduce_scratch(&self) -> PathBuf {
        self.root.join(REPRODUCE_DIR)
    }

    /// Default runtime remaster root (`target/remaster`).
    pub fn remaster(&self) -> PathBuf {
        self.root.join(REMASTER_DIR)
    }

    /// Committed SDF golden frames (`qa/golden/sdf`).
    pub fn golden(&self) -> PathBuf {
        self.root.join(GOLDEN_DIR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_class_a_inventory_is_the_eighty_body_resources() {
        let resources = class_a_resources();

        assert_eq!(resources.len(), 80);
        assert!(resources.contains(&"COMMTWR"));
        assert!(resources.contains(&"TANK"));
        assert!(resources.contains(&"CNCT_4W"));
        assert!(resources.contains(&"HARVSTER"));
        assert!(resources.contains(&"WALDO"));
        assert!(resources.contains(&"LRGRUBLE"));
        for excluded in [
            "MASTER", "LNDEXPLD", "AIREXPLD", "SEAEXPLD", "BLDEXPLD", "HITEXPLD", "ROCKET",
            "TORPEDO", "ALNMISSL", "ALNTBALL", "ALNABALL", "RKTSMOKE", "TRPBUBLE",
        ] {
            assert!(!resources.contains(&excluded), "{excluded} is not class A");
        }
    }

    #[test]
    fn tags_round_trip() {
        assert_eq!(tag("TANK", 7), "sdf_sprite_TANK_007_x1");
        assert_eq!(parse_tag("sdf_sprite_TANK_007_x1"), Some(("TANK", 7)));
        assert_eq!(
            parse_tag("sdf_sprite_CNCT_4W_012_x1"),
            Some(("CNCT_4W", 12))
        );
        assert_eq!(parse_tag("unit_sprite_TANK_007_x1"), None);
        assert_eq!(parse_tag("sdf_sprite_TANK_007_x2"), None);
        assert_eq!(parse_tag("sdf_sprite_TANK_abc_x1"), None);
    }
}
