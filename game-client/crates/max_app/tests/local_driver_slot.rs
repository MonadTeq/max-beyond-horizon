//! M-AI (F1): a local match whose computer slot is led by an external driver.
//!
//! `docs/architecture/ai-plugin-design.md` §6.3 and §7 (phase F1). What is
//! checked end to end, through the real application:
//!
//! 1. the setup form offers the driver choice on a `Computer` slot and writes it into
//!    `LocalSetup::team_drivers`;
//! 2. `App::start_local_game` installs it and marks the slot `SlotDriver::External`,
//!    leaving every other slot with the port's own AI (gate G1);
//! 3. the driver's turn runs through the ordinary local phase machine
//!    (`LocalPhase::AiTurn` + the driver frame), gets its orders into the simulation
//!    and closes the turn through `06` + the team-turn machine, so the match advances
//!    and the port's own AI creates no task for that slot.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::setup::GameSetupForm;
use max_app::{App, AppConfig};
use max_core::enums::{Opponent, PlayMode, UnitType};
use max_core::game::SlotDriver;
use max_core::team::{TeamId, TeamKind};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Application with real assets (the map cannot be generated without them).
fn local_app() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// Setup: 1 human (RED) + 1 computer (GREEN), the rest empty; GREEN's driver is the
/// scripted demo when `driver` is set.
fn setup_vs_driver(driver: bool) -> LocalSetup {
    let mut setup = LocalSetup {
        player_name: "Tester".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: max_core::enums::VictoryType::Duration,
        victory_limit: 50,
        team_types: [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        team_clans: [max_core::enums::TeamClan::Random; 4],
        hot_seat: false,
        seed: 7,
        start_positions: [None; 4],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; 4],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; 4],
        team_drivers: std::array::from_fn(|_| None),
        qa_all_ai: false,
    };

    if driver {
        setup.set_team_driver(
            TeamId::GREEN,
            Some(max_drivers::DriverId::new(max_drivers::SCRIPTED_DRIVER_ID)),
        );
    }

    setup
}

/// Runs frames until the human turn is in progress.
fn run_until_player_turn(app: &mut App, limit: usize) -> bool {
    for _ in 0..limit {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return true;
        }
        if app.local().is_none_or(|local| local.finished()) {
            return false;
        }
        app.local_update(0.0);
    }

    app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
}

/// The setup form fixes the driver of a `Computer` slot to `bt-tree`: the old
/// `builtin` → `plugin` → `bt-tree` → `llm.*` cycle is gone, and a slot that stops being
/// a computer slot loses its driver (`docs/analysis/bt-tree-difficulty-strategy-oracle.md`
/// §3).
#[test]
fn the_setup_form_assigns_the_bt_tree_driver_to_a_computer_slot() {
    let mut form = GameSetupForm::default();

    form.select_team_type(1, TeamKind::Computer);
    assert_eq!(
        form.setup.team_drivers[1]
            .as_ref()
            .map(|id| id.as_str().to_string()),
        Some(max_drivers::BT_DRIVER_ID.to_string())
    );

    // A human slot has no driver.
    form.select_team_type(0, TeamKind::Player);
    assert_eq!(form.setup.team_drivers[0], None);

    // Turning a slot away from "Computer" clears its driver.
    form.select_team_type(1, TeamKind::None);
    assert_eq!(form.setup.team_drivers[1], None);
}

/// The match starts with the driver installed on GREEN only.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_driver_slot_is_installed_and_reported() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    app.start_local_game(&setup_vs_driver(true))
        .expect("local match with a driver");

    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::External,
        "the configured slot is led from outside"
    );
    assert_eq!(
        app.state_ref().slot_driver(TeamId::RED),
        SlotDriver::Builtin,
        "the human slot keeps the engine default (gate G1)"
    );

    let log = app.hud().log.lines().join("\n");
    assert!(
        log.contains("Drivers:"),
        "the match log reports the installed drivers, got:\n{log}"
    );
    assert!(log.contains("scripted demo"), "got:\n{log}");
}

/// The driver plays its turn through the ordinary local machine: the match advances,
/// the driver's orders reach the simulation, and the port's own AI creates no task
/// for the driver's slot.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_driver_plays_its_turn_and_the_match_advances() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    app.start_local_game(&setup_vs_driver(true))
        .expect("local match with a driver");

    assert!(
        run_until_player_turn(&mut app, 600),
        "the match must reach the human turn"
    );
    let turn_before = app.state_ref().turn_counter();

    // The human ends the turn: the machine passes it to the driver's slot.
    app.local_end_turn();

    let mut reached_next_round = false;
    for _ in 0..2_000 {
        app.local_update(0.0);

        if app.local().is_none_or(|local| local.finished()) {
            break;
        }

        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
            && app.state_ref().turn_counter() > turn_before
        {
            reached_next_round = true;
            break;
        }
    }

    assert!(
        reached_next_round,
        "the driver's turn must close and the next round must start"
    );

    let state = app.state_ref();

    assert!(
        state.ai().task_manager.tasks().is_empty(),
        "the port's own AI must create no task for a driver's slot"
    );
    assert_eq!(
        state.ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter,
        0,
        "Ai_CheckEndTurn must not drive a driver's slot"
    );
    assert_eq!(
        state.slot_driver(TeamId::GREEN),
        SlotDriver::External,
        "the driver keeps its slot"
    );

    let log = app.hud().log.lines().join("\n").to_lowercase();
    assert!(
        log.contains("scripted demo"),
        "the driver turn must be reported, got:\n{log}"
    );
    assert!(
        log.contains(max_drivers::SCRIPTED_DRIVER_ID),
        "the report names the driver id, got:\n{log}"
    );
}

/// Setup for the training-tree match: GREEN is the `plugin.bt-tree` slot; the tree's
/// starting posture comes from the match difficulty (`setup.opponent`).
fn setup_vs_bt_tree() -> LocalSetup {
    let mut setup = setup_vs_driver(true);

    setup.set_team_driver(
        TeamId::GREEN,
        Some(max_drivers::DriverId::new(max_drivers::BT_DRIVER_ID)),
    );

    setup
}

/// Cycle 6: the `Players` screen offers the training tree, and a match started with
/// that slot **plays the training tree** through the ordinary local machine (the
/// `bt-tree` slot is installed fair, keeps `SlotDriver::External`, and the port's own
/// AI creates no task for it).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_bt_tree_slot_plays_the_training_tree() {
    if original_data::original_data_missing() {
        return;
    }

    // The menu path: a Computer slot is fixed to `bt-tree`.
    let mut form = GameSetupForm::default();
    form.select_team_type(1, TeamKind::Computer);

    assert_eq!(
        form.setup.team_drivers[1]
            .as_ref()
            .map(max_drivers::DriverId::as_str),
        Some(max_drivers::BT_DRIVER_ID),
        "the AI slot is always the training tree"
    );

    let mut app = local_app().expect("local app");

    app.start_local_game(&setup_vs_bt_tree())
        .expect("local match with the training tree");

    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::External,
        "the training-tree slot is led from outside"
    );

    let log = app.hud().log.lines().join("\n");
    assert!(log.contains("bt-tree training"), "got:\n{log}");

    assert!(
        run_until_player_turn(&mut app, 600),
        "the match must reach the human turn"
    );
    let turn_before = app.state_ref().turn_counter();

    app.local_end_turn();

    let mut reached_next_round = false;
    for _ in 0..2_000 {
        app.local_update(0.0);

        if app.local().is_none_or(|local| local.finished()) {
            break;
        }

        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
            && app.state_ref().turn_counter() > turn_before
        {
            reached_next_round = true;
            break;
        }
    }

    assert!(
        reached_next_round,
        "the training tree must close its turn and the match must advance"
    );

    let log = app.hud().log.lines().join("\n");
    assert!(
        log.contains(max_drivers::BT_DRIVER_ID),
        "the turn report names the training driver, got:\n{log}"
    );

    let state = app.state_ref();

    assert!(
        state.ai().task_manager.tasks().is_empty(),
        "the port's own AI must create no task for the training-tree slot"
    );
    assert_eq!(
        state.ai().players[TeamId::GREEN.0 as usize].end_turn_retry_counter,
        0,
        "Ai_CheckEndTurn must not drive a training-tree slot"
    );
}

/// G3: the `bt-tree` slot's opening loadout is the strategy roll of its own starting
/// posture (`RollTeamMissionSupplies`, `aiplayer.cpp:1305-1645`), not the fixture's
/// free mission loadout. The app computes the posture from the planet surface and the
/// difficulty before the landing and forces it for the slot; the landed army carries
/// the strategy's purchases.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_bt_tree_slot_lands_its_starting_strategy_loadout() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    let setup = setup_vs_bt_tree();

    app.start_local_game(&setup)
        .expect("local match with the training tree");

    let state = app.state_ref();
    let opponent = Opponent::try_from(setup.opponent).unwrap_or(Opponent::Average);
    let settings = max_drivers::StrategySettings::from_settings(
        &max_drivers::StrategySettings::slot_settings(opponent),
    );
    let expected =
        max_drivers::strategy::starting_strategy_for_surface(&state.map().surface, &settings);
    let expected_engine: max_core::enums::AiStrategy = expected.into();

    assert_eq!(
        state.ai().players[TeamId::GREEN.0 as usize].strategy,
        expected_engine,
        "the slot must buy the loadout of the driver's starting posture ({expected})"
    );

    let default_types: Vec<UnitType> = max_core::DEFAULT_MISSION_LOADOUT
        .iter()
        .map(|supply| supply.unit_type)
        .collect();
    let landed: Vec<UnitType> = state
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.unit(id))
        .filter(|unit| unit.team == TeamId::GREEN)
        .map(|unit| unit.unit_type)
        .collect();

    assert!(
        landed.len() > default_types.len(),
        "the starting deposit must buy units on top of the free mission loadout"
    );
    assert!(
        landed.iter().any(|unit| !default_types.contains(unit)),
        "the landed army must contain a strategy purchase, got: {landed:?}"
    );
    assert_eq!(
        state.team_units()[TeamId::GREEN.0 as usize].gold(),
        0,
        "the unspent starting deposit is burned at landing, not carried into the match"
    );
}

/// A match **without** a driver is untouched: the same setup keeps `Builtin` and the
/// port's own AI leads the computer slot (the control of the test above).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_match_without_a_driver_keeps_the_builtin_ai() {
    if original_data::original_data_missing() {
        return;
    }

    let mut app = local_app().expect("local app");
    app.start_local_game(&setup_vs_driver(false))
        .expect("local match without a driver");

    assert_eq!(
        app.state_ref().slot_driver(TeamId::GREEN),
        SlotDriver::Builtin
    );
    assert!(!app.hud().log.lines().join("\n").contains("Drivers:"));
}
