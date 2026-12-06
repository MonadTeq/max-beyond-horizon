//! The `qa/saves/` fixture bank: every committed V70 save parses and loads into
//! the state the manifest pins (`snapshot_digest`).
//!
//! The fixtures are produced by their recipes and re-checked by
//! `cicd/scripts/regenerate.sh`; this test is the in-`nextest` half of the
//! lock — it runs on every CI lane and fails when a fixture no longer loads
//! into its pinned state (a format change, a load normalization or a
//! simulation drift). The structural rules (files declared, bound tests
//! existing) are enforced by `cicd/scripts/check_saves_manifest.py` in stage 0.
//!
//! A fixture that was not generated in the current checkout is skipped with a
//! diagnostic line instead of failing: an empty `qa/saves/` (for example a
//! source-only export) must still build and test.
//!
//! `qa/saves/README.md` owns the contract; the manifest schema is
//! `max_app::qa::saves`.

use max_app::qa::saves::{category_from_name, file_facts, manifest_path, saves_dir, SavesManifest};

/// Checks one fixture against its manifest entry.
///
/// * the file parses as V70 (`SaveFile::parse`, the whole buffer);
/// * the header category is the declared one;
/// * the SHA-256 of the loaded state (`snapshot_bytes`) is the pinned digest.
fn check_fixture(file: &str) {
    let path = saves_dir().join(file);

    if !path.is_file() {
        eprintln!("qa_saves: {file} is not generated in this checkout — skipped");
        return;
    }

    let manifest = SavesManifest::load(&manifest_path()).expect("the manifest loads");
    let entry = manifest
        .fixture(file)
        .unwrap_or_else(|| panic!("{file} is not declared in qa/saves/manifest.json"));
    let declared = category_from_name(&entry.category).expect("the declared category is known");
    let facts = file_facts(&path).expect("the fixture parses as V70");

    assert_eq!(facts.category, declared, "{file}: header category");

    if facts.digest != entry.snapshot_digest {
        panic!(
            "{file}: snapshot_digest moved\n  pinned:  {}\n  rebuilt: {}\n\
             The fixture was not regenerated with its recipe; run\n\
             `bash cicd/scripts/regenerate.sh` and re-pin deliberately.",
            entry.snapshot_digest, facts.digest
        );
    }
}

/// The manifest is schema v1 and every entry has a recipe (the file may exist
/// without it only in a hand-edited tree).
#[test]
fn manifest_entries_have_recipes() {
    let manifest = SavesManifest::load(&manifest_path()).expect("the manifest loads");

    assert_eq!(manifest.schema, 1);
    assert!(!manifest.saves.is_empty(), "the bank is empty");

    for entry in &manifest.saves {
        let recipe = max_app::qa::saves::recipe_path(&entry.file);

        assert!(
            recipe.is_file(),
            "{}: recipe {} is missing",
            entry.file,
            recipe.display()
        );
    }
}

#[test]
fn fixture_sp_turn1() {
    check_fixture("sp-turn1.dta");
}

#[test]
fn fixture_sp_turn3() {
    check_fixture("sp-turn3.dta");
}

#[test]
fn fixture_sp_build_site() {
    check_fixture("sp-build-site.dta");
}

#[test]
fn fixture_sp_upgrade() {
    check_fixture("sp-upgrade.dta");
}

#[test]
fn fixture_sp_xfer() {
    check_fixture("sp-xfer.dta");
}

#[test]
fn fixture_sp_research() {
    check_fixture("sp-research.dta");
}

#[test]
fn fixture_sp_combat() {
    check_fixture("sp-combat.dta");
}

#[test]
fn fixture_sp_soak20() {
    check_fixture("sp-soak20.dta");
}

#[test]
fn fixture_sp_tb_turn2() {
    check_fixture("sp-tb-turn2.dta");
}

#[test]
fn fixture_hs2_red_turn1() {
    check_fixture("hs2-red-turn1.hot");
}

#[test]
fn fixture_hs2_green_turn1() {
    check_fixture("hs2-green-turn1.hot");
}

#[test]
fn fixture_campaign1_start() {
    check_fixture("campaign1-start.cam");
}
