//! The selected unit survives a turn boundary (owner decision 2026-12-05).
//!
//! Oracle: `GameManager_UpdateGui` (`origins/max-cpp-port/src/game_manager.cpp:2407-2492`)
//! does not touch `GameManager_SelectedUnit` on a normal turn start. On a
//! hot-seat team change the selection travels through the team record:
//! `GameManager_GuiSwitchTeam` stores `team_info->selected_unit` when the team
//! hands the turn over (`:5225`) and `GameManager_UpdatePanelButtons` restores it
//! when that human plays again (`:3752-3753`). The port used to call
//! `clear_interaction()` on **every** human turn start, so the selected unit lost
//! its frame at the end of the round.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::{App, AppConfig};
use max_core::enums::PlayMode;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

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

fn setup(team_types: [TeamKind; 4], hot_seat: bool) -> LocalSetup {
    LocalSetup {
        player_name: "Commander".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: if hot_seat {
            PlayMode::TurnBased
        } else {
            PlayMode::SimultaneousMoves
        },
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: max_core::enums::VictoryType::Duration,
        victory_limit: 50,
        team_types,
        team_drivers: std::array::from_fn(|_| None),
        team_clans: [max_core::enums::TeamClan::Random; 4],
        hot_seat,
        seed: 7,
        start_positions: [None; 4],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; 4],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; 4],
        qa_all_ai: false,
    }
}

fn acknowledge(app: &mut App) {
    if app.local_notice().is_some() {
        assert!(app.local_acknowledge_turn());
    }
}

fn run_until_human_turn(app: &mut App, team: TeamId) {
    for _ in 0..20_000 {
        if matches!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn)
        ) && app.state_ref().player_team() == team
        {
            return;
        }

        app.local_update(1.0 / 60.0);
    }

    panic!("the human turn of {team:?} did not start within the frame budget");
}

/// The first own **unit** of `team` — what a player would click first. 0-hit
/// construction platforms (`SmallSlab`/`LargeSlab`) are not selectable units
/// and are skipped, exactly like `GameManager_UpdatePanelButtons` does on restore.
fn first_unit(app: &App, team: TeamId) -> UnitId {
    app.state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            app.state_ref()
                .unit(*id)
                .is_some_and(|unit| unit.team == team && unit.hits > 0)
        })
        .expect("the team has a unit")
}

/// One human vs the computer: the selected unit stays selected across End Turn,
/// the AI turn and the start of the next human turn.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_single_human_keeps_the_selection_across_the_ai_turn() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));
    app.start_local_game(&setup(
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        false,
    ))
    .expect("local match");

    let selected = first_unit(&app, TeamId::RED);
    app.select_unit(Some(selected));
    assert_eq!(app.hud().selected, Some(selected));

    app.local_end_turn();
    run_until_human_turn(&mut app, TeamId::RED);
    acknowledge(&mut app);

    assert_eq!(
        app.hud().selected,
        Some(selected),
        "the selection must survive the turn boundary"
    );
}

/// Hot seat: every human gets **their own** selection back, never the selection
/// of the player who handed the turn over (`CTInfo::selected_unit`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hot_seat_restores_each_players_own_selection() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = local_app().expect(concat!(
        "test fixture is missing: ",
        stringify!(local_app())
    ));
    app.start_local_game(&setup(
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
        true,
    ))
    .expect("hot-seat match");

    acknowledge(&mut app);

    let red_unit = first_unit(&app, TeamId::RED);
    app.select_unit(Some(red_unit));

    app.local_end_turn();
    assert_eq!(
        app.local().and_then(|local| local.selection(TeamId::RED)),
        Some(red_unit),
        "GuiSwitchTeam stores the selection when RED hands the turn over"
    );
    acknowledge(&mut app);
    assert_eq!(app.state_ref().player_team(), TeamId::GREEN);
    assert_eq!(
        app.hud().selected,
        None,
        "GREEN has no selection of its own yet and must not inherit RED's"
    );

    let green_unit = first_unit(&app, TeamId::GREEN);
    app.select_unit(Some(green_unit));

    app.local_end_turn();
    acknowledge(&mut app);
    assert_eq!(app.state_ref().player_team(), TeamId::RED);
    assert_eq!(
        app.hud().selected,
        Some(red_unit),
        "RED returns to the unit it selected"
    );

    app.local_end_turn();
    acknowledge(&mut app);
    assert_eq!(app.state_ref().player_team(), TeamId::GREEN);
    assert_eq!(
        app.hud().selected,
        Some(green_unit),
        "GREEN returns to its own selected unit"
    );
}
