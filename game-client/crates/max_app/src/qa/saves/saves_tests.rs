//! Unit tests of the `qa/saves/manifest.json` schema (v1).

use super::*;
use crate::qa::saves::{saves_dir, snapshot_digest, SCHEMA_VERSION};
use max_core::victory::MissionCategory;

const DIGEST: &str = "sha256:0000000000000000000000000000000000000000000000000000000000000000";

fn fixture(file: &str, category: &str) -> SaveFixture {
    SaveFixture {
        file: file.to_string(),
        category: category.to_string(),
        producer: "qa_run save_v70 --recipe; Rust 1.94.0".to_string(),
        preconditions: "Single player, turn based, turn 1".to_string(),
        snapshot_digest: DIGEST.to_string(),
        bound_tests: vec![
            "game-client/crates/max_app/tests/qa_saves.rs::fixture_sp_turn1".to_string(),
        ],
    }
}

fn manifest(fixture: SaveFixture) -> SavesManifest {
    SavesManifest {
        schema: SCHEMA_VERSION,
        saves: vec![fixture],
    }
}

#[test]
fn a_valid_manifest_round_trips_through_json() {
    let manifest = manifest(fixture("sp-sample.dta", "custom"));

    manifest.validate().expect("the entry is valid");
    let text = manifest.to_json().expect("serializes");
    let parsed: SavesManifest = serde_json::from_str(&text).expect("parses back");

    assert_eq!(parsed, manifest);
    assert!(
        text.ends_with("}\n"),
        "the repository file ends with a newline"
    );
}

#[test]
fn the_json_layout_is_the_repository_one() {
    let text = manifest(fixture("sp-sample.dta", "custom"))
        .to_json()
        .expect("serializes");

    assert!(
        text.starts_with("{\n  \"schema\": 1,\n  \"saves\": [\n"),
        "{text}"
    );
    assert!(
        text.contains("\n      \"file\": \"sp-sample.dta\","),
        "{text}"
    );
}

#[test]
fn every_category_matches_its_extension() {
    for category in [
        MissionCategory::Custom,
        MissionCategory::Training,
        MissionCategory::Campaign,
        MissionCategory::HotSeat,
        MissionCategory::Multiplayer,
        MissionCategory::Demo,
        MissionCategory::Scenario,
        MissionCategory::MultiPlayerScenario,
    ] {
        let file = format!("fixture.{}", extension_of(category));
        let entry = fixture(&file, category_name(category));

        entry.validate().expect("the canonical pair is valid");
        assert_eq!(category_of(&file), Some(category));
        assert_eq!(category_from_name(category_name(category)), Some(category));
    }
}

#[test]
fn an_unknown_schema_version_is_rejected() {
    let mut manifest = manifest(fixture("sp-sample.dta", "custom"));
    manifest.schema = SCHEMA_VERSION + 1;

    assert!(manifest.validate().is_err());
}

#[test]
fn a_duplicate_file_is_rejected() {
    let entry = fixture("sp-sample.dta", "custom");
    let manifest = SavesManifest {
        schema: SCHEMA_VERSION,
        saves: vec![entry.clone(), entry],
    };

    assert!(manifest.validate().is_err());
}

#[test]
fn a_category_that_contradicts_the_extension_is_rejected() {
    let entry = fixture("sp-sample.dta", "campaign");

    assert!(entry.validate().is_err());
}

#[test]
fn an_unknown_extension_or_category_is_rejected() {
    assert!(fixture("notes.txt", "custom").validate().is_err());
    assert!(fixture("sp-sample.dta", "single_player")
        .validate()
        .is_err());
}

#[test]
fn a_file_name_with_a_path_is_rejected() {
    for file in ["dir/sp.dta", "..\\sp.dta", "../sp.dta"] {
        assert!(fixture(file, "custom").validate().is_err(), "{file}");
    }
}

#[test]
fn a_malformed_digest_is_rejected() {
    for digest in [
        String::new(),
        "sha256:".to_string(),
        format!("sha256:{}", "A".repeat(64)),
        format!("md5:{}", "0".repeat(64)),
        format!("sha256:{}", "0".repeat(63)),
    ] {
        let mut entry = fixture("sp-sample.dta", "custom");
        entry.snapshot_digest = digest;

        assert!(
            entry.validate().is_err(),
            "must reject {}",
            entry.snapshot_digest
        );
    }
}

#[test]
fn an_entry_without_a_bound_test_is_rejected() {
    let mut entry = fixture("sp-sample.dta", "custom");
    entry.bound_tests.clear();

    assert!(entry.validate().is_err());
}

#[test]
fn a_bound_test_must_be_a_path_and_a_function() {
    for test in [
        "game-client/crates/max_app/tests/qa_saves.rs",
        "game-client/crates/max_app/tests/qa_saves.rs::",
        "game-client/crates/max_app/tests/qa_saves.rs::fn with space",
        "game-client/crates/max_app/tests/qa_saves.txt::fixture",
    ] {
        let mut entry = fixture("sp-sample.dta", "custom");
        entry.bound_tests = vec![test.to_string()];

        assert!(entry.validate().is_err(), "{test}");
    }
}

#[test]
fn an_empty_producer_or_precondition_is_rejected() {
    let mut entry = fixture("sp-sample.dta", "custom");
    entry.producer = "  ".to_string();
    assert!(entry.validate().is_err());

    let mut entry = fixture("sp-sample.dta", "custom");
    entry.preconditions.clear();
    assert!(entry.validate().is_err());
}

#[test]
fn set_digest_pins_a_known_file_only() {
    let mut manifest = manifest(fixture("sp-sample.dta", "custom"));
    let digest = format!("sha256:{}", "a".repeat(64));

    manifest
        .set_digest("sp-sample.dta", &digest)
        .expect("known file");
    assert_eq!(manifest.saves[0].snapshot_digest, digest);
    assert!(manifest.set_digest("missing.dta", &digest).is_err());
}

#[test]
fn a_recipe_is_named_after_the_fixture() {
    let path = crate::qa::saves::recipe_path("sp-sample.dta");

    assert!(path.ends_with("qa/saves/recipes/sp-sample.qa"), "{path:?}");
    assert_eq!(
        path.parent().and_then(|recipes| recipes.parent()),
        Some(saves_dir().as_path())
    );
}

#[test]
fn the_digest_is_stable_and_well_formed() {
    use max_core::team::TeamKind;
    use max_core::universe::GameUniverse;
    use max_core::Map;

    let setup = || {
        GameUniverse::with_setup(
            Map::new(),
            [
                TeamKind::Player,
                TeamKind::Computer,
                TeamKind::None,
                TeamKind::None,
            ],
        )
    };
    let first = snapshot_digest(setup().snapshot());
    let second = snapshot_digest(setup().snapshot());

    assert_eq!(first, second);
    assert_eq!(first.len(), "sha256:".len() + 64);
    assert!(first.starts_with("sha256:"));
    assert!(first["sha256:".len()..]
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
}
