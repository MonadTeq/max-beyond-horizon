//! `F1` — focus the last spotted enemy (owner decision 2026-12-05).
//!
//! Oracle: `GameManager_ProcessKey` (`origins/max-cpp-port/src/game_manager.cpp:5574-5590`):
//! with a non-empty `GameManager_SpottedEnemyPosition` F1 centres the map on it,
//! then — if `GameManager_UnknownUnit3` is still visible to the player team —
//! clears the message and selects it, otherwise shows `_(10eb)` "Tagged unit out
//! of range." (`MESSAGE_BOX_INFO`). The record is written by
//! `GameManager_NotifyEvent` (`:3445-3456`), i.e. when the radar spots an enemy.

use max_app::panels::NotificationStyle;
use max_app::ui::Key;
use max_app::{handle_session_input, App, AppConfig, InputEvent};
use max_core::enums::UnitType;
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

/// A RED tank at (20,20) and a hidden enemy tank five cells east.
///
/// The tank's scan is 5, so the enemy is hidden at the start and the first
/// simulation step moves the scan onto it — exactly the radar-ping path that
/// records the target for F1.
fn scenario() -> (App, UnitId, UnitId) {
    let mut universe = GameUniverse::with_setup(
        GameUniverse::default().snapshot().map().clone(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_player_team(TeamId::RED);

    let mover = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("RED tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(25, 20), 0)
        .expect("GREEN tank");

    let mut enemy_unit = universe.snapshot().unit(enemy).cloned().expect("enemy");
    enemy_unit.visible_to_team = [false; PLAYER_TEAM_COUNT + 1];
    universe.write_unit(enemy, enemy_unit);

    let mut app = App::new(AppConfig::default());
    app.adopt_universe(universe);

    (app, mover, enemy)
}

/// Moves the **simulation** one cell east (the same step as the vision tests).
fn step_simulation(app: &mut App, mover: UnitId) {
    let mut unit = app.state_ref().unit(mover).cloned().expect("unit");
    unit.grid = Point::new(unit.grid.x + 1, unit.grid.y);
    max_core::unit_order::update_grid_position(&mut unit);
    app.universe_mut().write_unit(mover, unit);
}

fn spotted(app: &mut App, mover: UnitId, enemy: UnitId) {
    app.update_visual_units(1.0 / 60.0);
    step_simulation(app, mover);
    app.tick();

    let target = app
        .hud()
        .spotted
        .expect("the radar notice records the target");
    assert_eq!(target.unit, Some(enemy));
    assert_eq!(
        target.grid,
        app.state_ref().unit(enemy).expect("enemy").grid,
        "the recorded position is the notified one"
    );
}

fn press_f1(app: &mut App) {
    let _ = handle_session_input(app, InputEvent::Key(Key::F1));
}

/// F1 centres the map on the spotted enemy and selects it while it is visible;
/// the notice is cleared (`MessageManager_ClearMessageBox`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn f1_centres_and_selects_the_visible_spotted_enemy() {
    let (mut app, mover, enemy) = scenario();
    spotted(&mut app, mover, enemy);

    app.viewport_mut().center_on_grid(5, 5);
    press_f1(&mut app);

    let grid = app.state_ref().unit(enemy).expect("enemy").grid;
    assert_eq!(
        app.viewport().center(),
        (i32::from(grid.x) * 64 + 32, i32::from(grid.y) * 64 + 32),
        "MAP_VIEW_CENTER on GameManager_SpottedEnemyPosition"
    );
    assert_eq!(
        app.hud().selected,
        Some(enemy),
        "the visible tagged unit is selected (GameManager_MenuUnitSelect)"
    );
    assert_eq!(app.hud().hint, None, "the message box is cleared");
}

/// The position survives the unit: F1 still centres there and reports
/// `_(10eb)` "Tagged unit out of range." when the enemy is no longer visible.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn f1_reports_a_tagged_unit_that_is_no_longer_visible() {
    let (mut app, mover, enemy) = scenario();
    spotted(&mut app, mover, enemy);

    let grid = app.state_ref().unit(enemy).expect("enemy").grid;
    {
        let unit = app.universe_mut().unit_mut(enemy).expect("enemy");
        unit.set_visible_to_team(TeamId::RED, false);
    }

    app.viewport_mut().center_on_grid(5, 5);
    press_f1(&mut app);

    assert_eq!(
        app.viewport().center(),
        (i32::from(grid.x) * 64 + 32, i32::from(grid.y) * 64 + 32),
        "the stored position is still the focus target"
    );
    assert_eq!(
        app.hud().hint.as_deref(),
        Some("Tagged unit out of range."),
        "_(10eb), MESSAGE_BOX_INFO"
    );
    assert_eq!(app.hud().hint_style, NotificationStyle::Info);
    assert_ne!(
        app.hud().selected,
        Some(enemy),
        "a hidden unit is not selected"
    );
}

/// Before the first radar notice F1 is a no-op: there is no position to centre
/// on (`GameManager_SpottedEnemyPosition.x == -1`).
#[test]
fn f1_does_nothing_without_a_spotted_target() {
    let (mut app, _, _) = scenario();

    app.viewport_mut().center_on_grid(10, 12);
    let before = app.viewport().center();
    press_f1(&mut app);

    assert_eq!(app.viewport().center(), before);
    assert_eq!(app.hud().selected, None);
    assert_eq!(app.hud().hint, None);
}
