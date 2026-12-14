//! Golden determinism of the committed field bank (G4 of
//! `docs/graphics/sdf-pipeline-design.md`).
//!
//! A fixed set of class-A frames is re-derived from the committed coverage PNGs
//! and its SHA-256 must equal the manifest entry: if the algorithm, the PNG
//! codec, the Zstandard frame or the KTX2 container drifts, this test fails. The
//! full-bank gate is `sdfgen check` / `sdfgen reproduce`.

use std::path::PathBuf;

use sdfgen::manifest::{derive_field, SdfManifest};
use sdfgen::{Layout, SOURCES_PREFIX};

fn layout() -> Layout {
    Layout::new(sdfgen::find_root(&[]).expect("repository root"))
}

fn golden_tags() -> [&'static str; 5] {
    [
        "sdf_sprite_TANK_000_x1",
        "sdf_sprite_COMMTWR_000_x1",
        "sdf_sprite_CONSTRCT_000_x1",
        "sdf_sprite_CNCT_4W_000_x1",
        "sdf_sprite_BOMBER_000_x1",
    ]
}

#[test]
fn the_golden_fields_match_the_frozen_manifest_byte_for_byte() {
    let layout = layout();
    let manifest = SdfManifest::load(&layout.manifest()).expect("sdf-manifest.json");

    for tag in golden_tags() {
        let entry = manifest
            .assets
            .get(tag)
            .unwrap_or_else(|| panic!("manifest has no `{tag}`"));
        let source_path: PathBuf = layout.sources().join(format!("{tag}.png"));
        let source = std::fs::read(&source_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", source_path.display()));
        let derived = derive_field(tag, &source).unwrap();

        assert_eq!(derived.sha256, entry.sha256, "golden field `{tag}`");
        assert_eq!(derived.width, entry.width, "width of `{tag}`");
        assert_eq!(derived.height, entry.height, "height of `{tag}`");
        assert_eq!(derived.entry(), *entry, "manifest entry of `{tag}`");

        // The second in-process derivation must be byte-identical.
        let again = derive_field(tag, &source).unwrap();
        assert_eq!(derived.ktx2, again.ktx2, "determinism of `{tag}`");

        let bank_path = layout.bank().join(format!("{tag}.ktx2"));
        let committed = std::fs::read(&bank_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", bank_path.display()));
        assert_eq!(committed, derived.ktx2, "committed bank file `{tag}`");
    }
}

#[test]
fn the_golden_sources_are_in_the_freeze_list() {
    let layout = layout();
    let freeze = std::fs::read_to_string(layout.freeze_list()).expect("sdf-sources.sha256");

    for tag in golden_tags() {
        let relative = format!("{SOURCES_PREFIX}/{tag}.png");
        assert!(
            freeze.lines().any(|line| line.ends_with(&relative)),
            "freeze list has no `{relative}`"
        );
    }
}
