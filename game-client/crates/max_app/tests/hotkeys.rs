//! Game-screen hotkeys of the original — real input through `handle_session_input`.
//!
//! Oracle: `GameManager_ProcessKey` (`game_manager.cpp:5364-5827`) and
//! `GameManager_ProcessPopupMenuInput` (`:2607-2700`). The latter is reached from the
//! `default:` arm of the former for every key a global shortcut did not take; with
//! the command popup closed it builds the item list on the fly and triggers the
//! matching item. That is why `S` (sentry), `A` (attack) and the position digits
//! `1..0` must work on the selected unit without opening the menu.
//!
//! The tests use the real game data next to the repository (like `unit_menu.rs`).

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::ui::Key;
use max_app::unitmenu;
use max_app::{handle_session_input, App, AppConfig, InputEvent};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// One human RED team, GREEN — computer, BLUE/GRAY — empty.
fn single_human() -> LocalSetup {
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    setup
}

/// A real local match with assets, advanced to the player's turn.
fn game_app() -> Option<App> {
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
    app.start_local_game(&single_human()).ok()?;

    for _ in 0..600 {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return Some(app);
        }
        app.local_update(0.0);
    }

    None
}

/// A free land cell next to the RED mine.
fn free_grid(app: &App) -> Point {
    for radius in 1..8 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if app.state_ref().units_at(grid).is_empty()
                    && app.state_ref().map().surface_at(grid.x, grid.y).bits()
                        & max_core::enums::Surface::LAND.bits()
                        != 0
                {
                    return grid;
                }
            }
        }
    }

    Point::new(23, 23)
}

fn spawn(app: &mut App, unit_type: UnitType) -> UnitId {
    let grid = free_grid(app);
    let flags = max_core::access::unit_type_flags(unit_type);

    app.universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("unit spawned")
}

fn key(app: &mut App, key: Key) {
    let _ = handle_session_input(app, InputEvent::Key(key));
}

fn press(app: &mut App, character: char) {
    key(app, Key::Char(character));
}

fn select(app: &mut App, id: UnitId) {
    app.hud_mut().select(Some(id));
}

fn unit(app: &App, id: UnitId) -> max_core::unit::UnitInfo {
    app.state_ref().unit(id).expect("unit").clone()
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn s_is_sentry_and_toggles_back() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");
    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);

    // `S` — the caption initial of `sentry` (`GameManager_ProcessPopupMenuInput`).
    press(&mut app, 's');

    let after = unit(&app, tank);
    assert_eq!(after.orders, UnitOrder::Sentry, "S включает дозор");
    assert_eq!(after.state, UnitOrderState::ExecutingOrder);

    // A second `S` — `ORDER_AWAIT`, like the popup item.
    press(&mut app, 's');
    assert_eq!(unit(&app, tank).orders, UnitOrder::Await, "S снимает дозор");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_is_attack_and_3_is_the_same_position_key() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");
    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);

    // `A` — the caption initial of `attack` (the targeting mode toggle).
    press(&mut app, 'a');
    assert!(app.hud().targeting_mode, "A включает наведение");

    press(&mut app, 'a');
    assert!(!app.hud().targeting_mode, "A выключает наведение");

    // Position `3` — the oracle help lists attack under `Press 3` (`_ceb6`).
    press(&mut app, '3');
    assert!(app.hud().targeting_mode, "3 — та же атака");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn position_digits_cover_all_unit_commands() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    // 8 — sentry.
    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);
    press(&mut app, '8');
    assert_eq!(unit(&app, tank).orders, UnitOrder::Sentry);

    // 9 — Done: the selection is cleared (`UnitsManager_PerformAction`).
    press(&mut app, '9');
    assert_eq!(app.hud().selected, None, "9 — Done снимает выделение");

    // 1 — Build for a constructor (its position is 1 in the oracle popup).
    let builder = spawn(&mut app, UnitType::Constructor);
    select(&mut app, builder);
    press(&mut app, '1');
    assert!(app.build_menu().is_some(), "1 — Build открывает BuildMenu");
    app.build_menu_input(InputEvent::Key(Key::Escape));

    // 7 — stop: needs a plotted route; the item is present then.
    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);
    if let Some(unit) = app.universe_mut().unit_mut(tank) {
        unit.path = Some(max_core::unit::UnitPath::Builder(
            max_core::unit::BuilderPath::default(),
        ));
    }
    press(&mut app, '7');
    let stopped = unit(&app, tank);
    assert_eq!(stopped.orders, UnitOrder::Await, "7 — stop");
    assert_eq!(stopped.state, UnitOrderState::ExecutingOrder);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn letters_cover_enter_load_reload_and_build() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    // E — enter (a mobile unit's boarding mode).
    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);
    press(&mut app, 'e');
    assert!(app.hud().enter_mode, "E — enter mode");

    // L — load of a repair shop (a depot registers activate/load).
    let depot = spawn(&mut app, UnitType::Depot);
    select(&mut app, depot);
    press(&mut app, 'l');
    assert_eq!(
        app.hud().cursor_mode,
        unitmenu::CURSOR_LOAD,
        "L — загрузка в транспорт"
    );

    // R — reload of a supply truck.
    let truck = spawn(&mut app, UnitType::SupplyTruck);
    select(&mut app, truck);
    press(&mut app, 'r');
    assert_eq!(
        app.hud().cursor_mode,
        unitmenu::CURSOR_RELOAD,
        "R — дозаправка/перезарядка"
    );

    // B — Build of a constructor.
    let builder = spawn(&mut app, UnitType::Constructor);
    select(&mut app, builder);
    press(&mut app, 'b');
    assert!(app.build_menu().is_some(), "B — BuildMenu");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn remove_hotkey_opens_the_self_destruct_dialog() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");
    let depot = spawn(&mut app, UnitType::Depot);
    select(&mut app, depot);

    // `0` — remove (the last position, `'0'` sorts as `':'`), `building` only.
    press(&mut app, '0');
    assert!(
        app.self_destruct().is_some(),
        "0 — диалог самоуничтожения здания"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn command_hotkeys_ignore_foreign_units_and_wrong_order_states() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    // A foreign selected unit never takes a command key (inspected enemy).
    let grid = free_grid(&app);
    let flags = max_core::access::unit_type_flags(UnitType::Tank);
    let enemy = app
        .universe_mut()
        .spawn_unit(UnitType::Tank, TeamId::GREEN, grid, flags)
        .expect("enemy");
    select(&mut app, enemy);
    press(&mut app, 's');
    assert_eq!(
        unit(&app, enemy).orders,
        UnitOrder::Await,
        "приказ врагу не отдаётся"
    );

    // `ORDER_MOVE` in `INIT` refuses the keys (`game_manager.cpp:2627-2633`).
    let tank = spawn(&mut app, UnitType::Tank);
    if let Some(unit) = app.universe_mut().unit_mut(tank) {
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::Init;
    }
    select(&mut app, tank);
    press(&mut app, 's');
    let still = unit(&app, tank);
    assert_eq!(still.orders, UnitOrder::Move, "Move/INIT не принимает S");
    assert_eq!(still.state, UnitOrderState::Init);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn enter_ends_the_turn_and_t_opens_the_chat() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    // `T` — the chat line (the oracle opens it from the Chat button).
    press(&mut app, 't');
    assert!(app.hud().chat.is_active(), "T открывает чат");
    key(&mut app, Key::Escape);
    assert!(!app.hud().chat.is_active());

    // `Enter` — End Turn (`game_manager.cpp:5420-5453`), not the chat.
    key(&mut app, Key::Enter);
    assert!(
        app.local()
            .is_some_and(|local| local.phase != LocalPhase::PlayerTurn),
        "Enter завершает ход"
    );
    assert!(
        app.hud()
            .log
            .lines()
            .iter()
            .any(|line| line.ends_with("ended turn")),
        "журнал: {:?}",
        app.hud().log.lines()
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn g_toggles_the_grid_and_f_centres_the_selected_unit() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    assert!(!app.hud().panels.grid);
    press(&mut app, 'g');
    assert!(app.hud().panels.grid, "G включает сетку");
    press(&mut app, 'g');
    assert!(!app.hud().panels.grid, "G выключает сетку");

    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);
    // Move the camera away from the unit, then `F` brings it back.
    app.viewport_mut().center_on_grid(2, 2);
    press(&mut app, 'f');
    assert!(
        app.hud()
            .log
            .lines()
            .iter()
            .any(|line| line == "Center on selected unit"),
        "F центрирует выделенного: {:?}",
        app.hud().log.lines()
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn alt_f_opens_the_file_menu_and_s_is_not_save() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    let tank = spawn(&mut app, UnitType::Tank);
    select(&mut app, tank);

    // Plain `S` is the sentry hotkey, not the save screen.
    press(&mut app, 's');
    assert!(app.save_load().is_none(), "S не открывает сохранение");
    assert_eq!(unit(&app, tank).orders, UnitOrder::Sentry);

    // `Alt+F` — the file (load/save) menu of `GameManager_MenuClickFileButton`.
    key(&mut app, Key::Alt('f'));
    assert!(app.save_load().is_some(), "Alt+F открывает меню файлов");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn alt_x_opens_the_exit_confirmation() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = game_app().expect("local match");

    key(&mut app, Key::Alt('x'));
    assert!(
        app.exit_dialog().is_some(),
        "Alt+X — подтверждение выхода в главное меню"
    );
}
