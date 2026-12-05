//! Turn-start announcement — `GameManager_ReportNewUnitsMessage`
//! (`game_manager.cpp:8103-8181`).
//!
//! In the original, the start of a player's turn opens a modeless
//! `MESSAGE_BOX_INFO` window: «Begin turn N.» followed by what the turn produced —
//! `a new %s` / `%i new %s` per type, joined with ` and ` / `, `, then
//! ` is/are available this turn.`. The chunks are collected while walking
//! `unit_type` **downwards** and prepended, so the lowest type comes first.
//!
//! These tests pin the text; the `production.qa` script pins the window itself.

use max_app::local::{new_units_message, turn_announcement_voice};
use max_app::unit_names::unit_plural_name;
use max_core::enums::UnitType;
use max_core::unit::UnitId;
use max_core::{ProductionEvent, ProductionEventKind};

fn event(unit_type: UnitType, kind: ProductionEventKind) -> ProductionEvent {
    ProductionEvent {
        builder: UnitId(1),
        unit_type,
        spawned: None,
        kind,
    }
}

/// No production: the window still opens with the turn number alone.
#[test]
fn empty_turn_reports_only_the_turn_number() {
    assert_eq!(new_units_message(3, &[]), "Begin turn 3.\n");
}

/// One unit — `_(c64e)` `a new %s` + `_(a8bd)` ` is`.
#[test]
fn one_new_unit_is_singular() {
    let events = [event(UnitType::Infantry, ProductionEventKind::Spawned)];

    assert_eq!(
        new_units_message(5, &events),
        "Begin turn 5.\nA new Infantry is available this turn."
    );
}

/// Several units of one type — `_(5e9c)` `%i new %s` with the plural name
/// (`Unit::GetPluralName`) + `_(2cd0)` ` are`.
#[test]
fn several_new_units_use_the_plural_name() {
    let events = [
        event(UnitType::Tank, ProductionEventKind::Spawned),
        event(UnitType::Tank, ProductionEventKind::Spawned),
    ];

    assert_eq!(
        new_units_message(7, &events),
        "Begin turn 7.\n2 new Tanks are available this turn."
    );
}

/// `Infantry` is uncountable in the oracle's `plural_name` table: the sentence keeps
/// the singular form.
#[test]
fn uncountable_names_stay_in_the_singular_form() {
    let events = [
        event(UnitType::Infantry, ProductionEventKind::Spawned),
        event(UnitType::Infantry, ProductionEventKind::Spawned),
    ];

    assert_eq!(
        new_units_message(2, &events),
        "Begin turn 2.\n2 new Infantry are available this turn."
    );
}

/// Two types: C++ walks the types downwards and prepends, so the **lowest**
/// `unit_type` ends up first (`TRAINHAL` 0x20 before `INFANTRY` 0x43), and the
/// second chunk is glued with `_(e3ee)` ` and `.
#[test]
fn different_types_are_joined_lowest_first() {
    let events = [
        event(UnitType::Infantry, ProductionEventKind::Spawned),
        event(UnitType::TrainingHall, ProductionEventKind::BuildingDone),
    ];

    assert_eq!(
        new_units_message(12, &events),
        "Begin turn 12.\nA new Training Hall and a new Infantry are available this turn."
    );
}

/// Three types: the extra chunks use `_(0a07)` `, `; the final order is ascending by
/// `unit_type` (`TRAINHAL` 0x20, `CONSTRCT` 0x31, `INFANTRY` 0x43).
#[test]
fn three_types_use_the_comma_separator() {
    let events = [
        event(UnitType::Infantry, ProductionEventKind::Spawned),
        event(UnitType::TrainingHall, ProductionEventKind::BuildingDone),
        event(UnitType::Constructor, ProductionEventKind::Spawned),
    ];

    assert_eq!(
        new_units_message(9, &events),
        "Begin turn 9.\nA new Training Hall, a new Constructor and a new Infantry are available this turn."
    );
}

/// Only `SpawnNewUnit` completions count: pauses and the bulldozer's rubble clearing
/// are not part of the C++ `unit_counters`.
#[test]
fn paused_and_bulldozer_events_are_not_announced() {
    let events = [
        event(UnitType::Tank, ProductionEventKind::PausedNoMaterials),
        event(UnitType::Tank, ProductionEventKind::NoSpawnCell),
        event(UnitType::Tank, ProductionEventKind::RubbleCleared),
    ];

    assert_eq!(new_units_message(4, &events), "Begin turn 4.\n");
}

/// `Unit::GetPluralName()` equivalents used by the announcement.
#[test]
fn plural_names_follow_the_canon_names() {
    assert_eq!(unit_plural_name(UnitType::Tank), "Tanks");
    assert_eq!(unit_plural_name(UnitType::Infantry), "Infantry");
    assert_eq!(unit_plural_name(UnitType::Barracks), "Barracks");
    assert_eq!(unit_plural_name(UnitType::Artillery), "Artillery");
    assert_eq!(unit_plural_name(UnitType::GoldRefinery), "Gold Refineries");
    assert_eq!(unit_plural_name(UnitType::TrainingHall), "Training Halls");
    assert_eq!(
        unit_plural_name(UnitType::MaterialStorage),
        "Material Storages"
    );
}

/// The announcement is **voiced** — `GameManager_ReportNewUnitsMessage`
/// (`game_manager.cpp:8155-8173`): with `flag` (a reported unit needs more than one
/// turn to build) it plays `V_M215..V_F217` for one new unit and `V_M206..V_F207` for
/// several; without such a unit the oracle stays silent.
fn app_with_teams() -> Option<max_app::App> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("origins/max-original");
    let assets = root.join("tests/fixtures/assets");

    if !data.join("MAX.RES").is_file() || !assets.join("PATCHES.RES").is_file() {
        return None;
    }

    let config = max_app::AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(&assets);
    let mut app = max_app::App::new(config);
    app.init_assets().ok()?;

    let mut setup = max_app::local::LocalSetup::default();
    setup.world = 0;
    setup.timer = 0;
    setup.team_types = [
        max_core::team::TeamKind::Player,
        max_core::team::TeamKind::Computer,
        max_core::team::TeamKind::None,
        max_core::team::TeamKind::None,
    ];
    app.start_local_game(&setup).ok()?;

    Some(app)
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_turn_announcement_is_voiced_for_long_build_units() {
    let Some(app) = app_with_teams() else {
        return;
    };
    let team = max_core::team::TeamId::RED;
    let long = UnitType::ALL
        .iter()
        .copied()
        .find(|unit_type| app.state_ref().turns_to_build(team, *unit_type) > 1)
        .expect("a unit type that needs more than one turn");
    let fast = UnitType::ALL
        .iter()
        .copied()
        .find(|unit_type| app.state_ref().turns_to_build(team, *unit_type) == 1);

    // One long-build unit — the singular `V_M215`.
    let single = [event(long, ProductionEventKind::Spawned)];
    assert_eq!(
        turn_announcement_voice(app.state_ref(), team, &single),
        Some(max_app::sfx::Sfx::TurnNewUnit)
    );

    // Several — the plural `V_M206`.
    let several = [
        event(long, ProductionEventKind::Spawned),
        event(long, ProductionEventKind::Spawned),
    ];
    assert_eq!(
        turn_announcement_voice(app.state_ref(), team, &several),
        Some(max_app::sfx::Sfx::TurnNewUnits)
    );

    // A one-turn unit alone: the oracle's `flag` stays false — no voice.
    if let Some(fast) = fast {
        let quick = [event(fast, ProductionEventKind::Spawned)];
        assert_eq!(
            turn_announcement_voice(app.state_ref(), team, &quick),
            None,
            "no long build time — the announcement is silent"
        );
    }

    // The pauses are not part of the announcement (`unit_counters` only).
    let paused = [event(long, ProductionEventKind::PausedNoMaterials)];
    assert_eq!(
        turn_announcement_voice(app.state_ref(), team, &paused),
        None
    );
}
