//! The `qa/saves/` fixture bank: every committed V70 save parses, loads into
//! the state the manifest pins (`snapshot_digest`) and still matches the
//! preconditions its entry declares (mission, turn, teams, unit composition).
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

use max_app::buildmenu::unit_name;
use max_app::qa::saves::{category_from_name, file_facts, manifest_path, saves_dir, SavesManifest};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::victory::MissionCategory;
use max_core::{SaveFile, StateRef};

/// Loads one fixture: the manifest entry, the header category, the pinned
/// digest and the [`GameUniverse`] the file loads into.
///
/// Returns `None` (and prints a diagnostic line) when the fixture is not
/// generated in this checkout.
fn load_fixture(file: &str) -> Option<GameUniverse> {
    let path = saves_dir().join(file);

    if !path.is_file() {
        eprintln!("qa_saves: {file} is not generated in this checkout — skipped");
        return None;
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

    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{file}: {error}"));
    let save = SaveFile::parse(&bytes).unwrap_or_else(|error| panic!("{file}: {error}"));

    Some(GameUniverse::from_save(&save))
}

/// Units of `team` in the loaded state.
fn units_of(state: &StateRef<'_>, team: TeamId) -> usize {
    state
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| state.unit(*id).is_some_and(|unit| unit.team == team))
        .count()
}

/// Units of one type (`BuildMenu` name: "Constructor", "Tank", …) of `team`.
fn units_of_type(state: &StateRef<'_>, team: TeamId, name: &str) -> usize {
    state
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team && unit_name(unit.unit_type).eq_ignore_ascii_case(name)
            })
        })
        .count()
}

/// Team type from the loaded save (`Player`/`Computer`/`None`).
fn team_kind(state: &StateRef<'_>, team: TeamId) -> TeamKind {
    state
        .team(team)
        .unwrap_or_else(|| panic!("team {team:?} is in the save"))
        .team_type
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

/// The campaign fixture is mission 1 at turn 5, with the campaign header.
#[test]
fn fixture_campaign1_turn5() {
    let Some(universe) = load_fixture("campaign1-turn5.cam") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Campaign);
    assert_eq!(state.mission_index(), 1, "SC_C0001 is the 1-based index");
    assert_eq!(state.turn_counter(), 5);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(state.player_team(), TeamId(0));
    assert_eq!(state.unit_count(), 312);
    assert_eq!(units_of(&state, TeamId(0)), 67);
    assert_eq!(units_of(&state, TeamId(1)), 245);
    assert_eq!(units_of_type(&state, TeamId(0), "Infiltrator"), 12);
    assert_eq!(units_of_type(&state, TeamId(1), "Tank"), 8);
}

/// Round 1 is closed on GREEN's turn: the hand-off pair with `hs2-turn2`.
#[test]
fn fixture_hs2_green_turn1() {
    let Some(universe) = load_fixture("hs2-green-turn1.hot") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::HotSeat);
    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.active_turn_team(), TeamId(1));
    assert_eq!(team_kind(&state, TeamId(0)), TeamKind::Player);
    assert_eq!(team_kind(&state, TeamId(1)), TeamKind::Player);
    assert_eq!(state.unit_count(), 14);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 7);
    assert_eq!(units_of_type(&state, TeamId(1), "Constructor"), 1);
}

/// Two humans, round 2: RED is active after GREEN closed round 1.
#[test]
fn fixture_hs2_turn2() {
    let Some(universe) = load_fixture("hs2-turn2.hot") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::HotSeat);
    assert_eq!(state.turn_counter(), 2);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(state.player_team(), TeamId(0));
    assert_eq!(team_kind(&state, TeamId(0)), TeamKind::Player);
    assert_eq!(team_kind(&state, TeamId(1)), TeamKind::Player);
    assert_eq!(state.unit_count(), 14);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 7);
}

/// The multiplayer fixture: the `.mlt` header, two human teams, turn 1.
#[test]
fn fixture_mlt_host_guest() {
    let Some(universe) = load_fixture("mlt-host-guest.mlt") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Multiplayer);
    assert_eq!(state.mission_index(), 0);
    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(team_kind(&state, TeamId(0)), TeamKind::Player);
    assert_eq!(team_kind(&state, TeamId(1)), TeamKind::Player);
    assert_eq!(state.unit_count(), 14);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 7);
    assert_eq!(units_of_type(&state, TeamId(0), "Mining Station"), 1);
    assert_eq!(units_of_type(&state, TeamId(1), "Mining Station"), 1);
}

/// The stand-alone scenario `SAVE1.SCE`: scenario header, turn 1, 195 units.
#[test]
fn fixture_scenario1_start() {
    let Some(universe) = load_fixture("scenario1-start.sce") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Scenario);
    assert_eq!(state.mission_index(), 1);
    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(state.unit_count(), 195);
    assert_eq!(units_of(&state, TeamId(0)), 43);
    assert_eq!(units_of(&state, TeamId(1)), 152);
    assert_eq!(units_of_type(&state, TeamId(0), "Heavy Vehicle Plant"), 1);
    assert_eq!(units_of_type(&state, TeamId(1), "Scout"), 16);
    assert_eq!(state.team_units()[0].gold, 13);
}

/// The training mission `SAVE1.TRA`: training header, turn 1, 5 units.
#[test]
fn fixture_training1_start() {
    let Some(universe) = load_fixture("training1-start.tra") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Training);
    assert_eq!(state.mission_index(), 1);
    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(state.unit_count(), 5);
    assert_eq!(units_of(&state, TeamId(0)), 5);
    assert_eq!(units_of(&state, TeamId(1)), 0);
    assert_eq!(units_of_type(&state, TeamId(0), "Mining Station"), 1);
    assert_eq!(units_of_type(&state, TeamId(0), "Power Generator"), 1);
    assert_eq!(state.team_units()[0].gold, 150);
}

/// The baseline custom match: turn based, the three-unit loadout plus the
/// starting buildings, turn 1.
#[test]
fn fixture_sp_turn1() {
    let Some(universe) = load_fixture("sp-turn1.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Custom);
    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(state.unit_count(), 23);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 16);
    for name in ["Constructor", "Engineer", "Surveyor"] {
        assert_eq!(units_of_type(&state, TeamId(0), name), 1, "{name}");
    }
}

/// Three teams (RED human, GREEN and BLUE computers) at round 2.
#[test]
fn fixture_sp_tb_turn2() {
    let Some(universe) = load_fixture("sp-tb-turn2.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.mission_category(), MissionCategory::Custom);
    assert_eq!(state.turn_counter(), 2);
    assert_eq!(state.active_turn_team(), TeamId(0));
    assert_eq!(team_kind(&state, TeamId(0)), TeamKind::Player);
    assert_eq!(team_kind(&state, TeamId(1)), TeamKind::Computer);
    assert_eq!(team_kind(&state, TeamId(2)), TeamKind::Computer);
    assert_eq!(team_kind(&state, TeamId(3)), TeamKind::None);
    assert_eq!(state.unit_count(), 46);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 16);
    assert_eq!(units_of(&state, TeamId(2)), 23);
}

/// The construction-site state: the Training Hall tape is placed.
#[test]
fn fixture_sp_build_site() {
    let Some(universe) = load_fixture("sp-build-site.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.unit_count(), 26);
    assert_eq!(units_of(&state, TeamId(0)), 10);
    assert_eq!(units_of_type(&state, TeamId(0), "LRGTAPE"), 1);
    assert_eq!(units_of_type(&state, TeamId(0), "LRGCONES"), 1);
}

/// The combat state: a missile is in flight and the explosion is playing.
#[test]
fn fixture_sp_combat() {
    let Some(universe) = load_fixture("sp-combat.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.unit_count(), 29);
    assert_eq!(units_of(&state, TeamId(0)), 11);
    assert_eq!(units_of_type(&state, TeamId(0), "RKTSMOKE"), 3);
    assert_eq!(units_of_type(&state, TeamId(1), "HITEXPLD"), 1);
}

/// The drained economy: zero treasury, both teams still on their starting
/// rosters, turn 1.
#[test]
fn fixture_sp_deficit() {
    let Some(universe) = load_fixture("sp-deficit.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.unit_count(), 23);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 16);
    assert_eq!(state.team_units()[0].gold, 0);
    assert_eq!(state.team_units()[1].gold, 0);
}

/// The research state: the centre is built and powered, turn 13.
#[test]
fn fixture_sp_research() {
    let Some(universe) = load_fixture("sp-research.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 13);
    assert_eq!(state.unit_count(), 34);
    assert_eq!(units_of(&state, TeamId(0)), 12);
    assert_eq!(units_of_type(&state, TeamId(0), "Research Centre"), 1);
}

/// Twenty rounds played with a live AI economy, turn 21.
#[test]
fn fixture_sp_soak20() {
    let Some(universe) = load_fixture("sp-soak20.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 21);
    assert_eq!(state.unit_count(), 29);
    assert_eq!(units_of(&state, TeamId(0)), 7);
    assert_eq!(units_of(&state, TeamId(1)), 22);
    assert_eq!(units_of_type(&state, TeamId(1), "Light Vehicle Plant"), 1);
}

/// One armour upgrade was committed, so the treasury is 142.
#[test]
fn fixture_sp_upgrade() {
    let Some(universe) = load_fixture("sp-upgrade.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 1);
    assert_eq!(state.unit_count(), 23);
    assert_eq!(state.team_units()[0].gold, 142);
    assert_eq!(units_of(&state, TeamId(0)), 7);
}

/// Five cargo units were transferred to the constructor, turn 4.
#[test]
fn fixture_sp_xfer() {
    let Some(universe) = load_fixture("sp-xfer.dta") else {
        return;
    };
    let state = universe.snapshot();

    assert_eq!(state.turn_counter(), 4);
    assert_eq!(state.unit_count(), 30);
    assert_eq!(units_of(&state, TeamId(0)), 8);
    assert_eq!(units_of_type(&state, TeamId(0), "Material Storage"), 1);
}
