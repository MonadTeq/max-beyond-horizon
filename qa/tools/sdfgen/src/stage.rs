//! `stage`: copy the committed field bank into a remaster root and merge its
//! tags into the single runtime `remaster-manifest.json`
//! (`docs/graphics/sdf-pipeline-design.md` §3.1).
//!
//! The runtime loader (`max_assets::remaster::RemasterCache::resolve_field`)
//! reads the same manifest and root as the RGBA8 index maps and terrain tiles:
//! the SDF tag is an ordinary manifest key and the `.ktx2` file name carries
//! the tag. Staging therefore only copies the fields and replaces the
//! `sdf_sprite_*` entries of the manifest, preserving every other asset and
//! the encoder identity block.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use max_assets::remaster::MANIFEST_FILE as REMASTER_MANIFEST_FILE;
use serde_json::{json, Value};

use crate::manifest::{AssetEntry, SdfManifest};
use crate::MANIFEST_FILE;

/// Outcome of a `stage` run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSummary {
    /// Fields staged.
    pub fields: usize,
    /// Total `.ktx2` bytes staged.
    pub bytes: u64,
    /// Remaster root the fields were staged into.
    pub remaster: PathBuf,
    /// The merged `remaster-manifest.json`.
    pub manifest: PathBuf,
}

/// Stages the field bank at `bank` into `remaster`.
pub fn run(bank: &Path, remaster: &Path) -> Result<StageSummary> {
    let manifest = SdfManifest::load(&bank.join(MANIFEST_FILE))
        .with_context(|| format!("cannot load the field manifest from {}", bank.display()))?;
    std::fs::create_dir_all(remaster)
        .with_context(|| format!("cannot create {}", remaster.display()))?;

    let mut bytes = 0_u64;
    for (tag, entry) in &manifest.assets {
        let source = bank.join(&entry.path);
        let data = std::fs::read(&source)
            .with_context(|| format!("cannot read the field {}", source.display()))?;
        let target = remaster.join(format!("{tag}.ktx2"));
        // The bank is committed and deterministic; a repeated stage leaves an
        // identical file, and a changed field is replaced atomically enough for
        // a local build artifact.
        if std::fs::read(&target).ok().as_deref() != Some(data.as_slice()) {
            std::fs::write(&target, &data)
                .with_context(|| format!("cannot write {}", target.display()))?;
        }
        bytes += data.len() as u64;
    }

    let manifest_path = remaster.join(REMASTER_MANIFEST_FILE);
    let text = std::fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
        // A fresh remaster root has no manifest yet: create the minimal schema.
        "{\"version\":1,\"assets\":{}}".to_string()
    });
    let merged = merge_manifest_text(&text, &manifest.assets).with_context(|| {
        format!(
            "cannot merge the SDF entries into {}",
            manifest_path.display()
        )
    })?;
    std::fs::write(&manifest_path, merged)
        .with_context(|| format!("cannot write {}", manifest_path.display()))?;

    Ok(StageSummary {
        fields: manifest.assets.len(),
        bytes,
        remaster: remaster.to_path_buf(),
        manifest: manifest_path,
    })
}

/// Merges `assets` into the `remaster-manifest.json` text, preserving the
/// other asset entries and every top-level field (`encoder`, `version`, ...).
///
/// All previous `sdf_sprite_*` entries are replaced by the current field bank,
/// so a stale SDF tag cannot outlive its source. The result is validated
/// against the runtime schema before it is returned.
pub fn merge_manifest_text(text: &str, assets: &BTreeMap<String, AssetEntry>) -> Result<String> {
    let mut root: Value =
        serde_json::from_str(text).context("the remaster manifest is not valid JSON")?;
    let object = root
        .as_object_mut()
        .context("the remaster manifest is not a JSON object")?;
    let assets_value = object
        .entry("assets")
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    let map = assets_value
        .as_object_mut()
        .context("the remaster manifest `assets` is not a JSON object")?;

    map.retain(|tag, _| !tag.starts_with("sdf_sprite_"));
    for (tag, entry) in assets {
        if !tag.starts_with("sdf_sprite_") {
            bail!("`{tag}` is not an `sdf_sprite_*` tag");
        }
        map.insert(
            tag.clone(),
            json!({
                "path": format!("{tag}.ktx2"),
                "scale": 1,
                "hash": format!("sha256:{}", entry.sha256),
            }),
        );
    }
    if !object.contains_key("version") {
        object.insert("version".to_string(), json!(1));
    }

    let mut merged = serde_json::to_string_pretty(&root)
        .context("cannot serialize the merged remaster manifest")?;
    merged.push('\n');
    max_assets::remaster::RemasterManifest::parse(&merged)
        .context("the merged remaster manifest is not a valid runtime manifest")?;

    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(sha256: &str) -> AssetEntry {
        AssetEntry {
            path: "sdf_sprite_TANK_000_x1.ktx2".to_string(),
            width: 44,
            height: 45,
            sha256: sha256.to_string(),
            spread: 8.0,
        }
    }

    #[test]
    fn merging_preserves_other_assets_and_the_encoder_block() {
        let text = r#"{
            "version": 1,
            "encoder": {"tool": "remaster-encode"},
            "assets": {
                "terrain_tile_GREEN_1_000_x2": {"path": "terrain_tile_GREEN_1_000_x2.ktx2", "scale": 2},
                "sdf_sprite_OLD_000_x1": {"path": "sdf_sprite_OLD_000_x1.ktx2", "scale": 1}
            }
        }"#;
        let mut assets = BTreeMap::new();
        assets.insert("sdf_sprite_TANK_000_x1".to_string(), entry("abc"));

        let merged = merge_manifest_text(text, &assets).expect("valid merge");
        let parsed: Value = serde_json::from_str(&merged).unwrap();

        assert_eq!(parsed["encoder"]["tool"], "remaster-encode");
        assert_eq!(parsed["assets"]["terrain_tile_GREEN_1_000_x2"]["scale"], 2);
        assert!(
            parsed["assets"].get("sdf_sprite_OLD_000_x1").is_none(),
            "a stale SDF tag is replaced"
        );
        assert_eq!(
            parsed["assets"]["sdf_sprite_TANK_000_x1"]["path"],
            "sdf_sprite_TANK_000_x1.ktx2"
        );
        assert_eq!(parsed["assets"]["sdf_sprite_TANK_000_x1"]["scale"], 1);
        assert_eq!(
            parsed["assets"]["sdf_sprite_TANK_000_x1"]["hash"],
            "sha256:abc"
        );

        let runtime = max_assets::remaster::RemasterManifest::parse(&merged).unwrap();
        assert_eq!(runtime.assets.len(), 2);
    }

    #[test]
    fn merging_into_an_empty_root_creates_a_valid_manifest() {
        let mut assets = BTreeMap::new();
        assets.insert("sdf_sprite_TANK_000_x1".to_string(), entry("abc"));

        let merged = merge_manifest_text(r#"{"version":1,"assets":{}}"#, &assets).unwrap();

        assert!(merged.ends_with('\n'));
        assert!(max_assets::remaster::RemasterManifest::parse(&merged).is_ok());
    }

    #[test]
    fn a_non_sdf_tag_is_rejected() {
        let mut assets = BTreeMap::new();
        assets.insert("unit_sprite_TANK_000_x2".to_string(), entry("abc"));

        assert!(merge_manifest_text(r#"{"version":1,"assets":{}}"#, &assets).is_err());
    }
}
