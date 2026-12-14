//! A click on an own complex connector (a pipe) with a ground/sea unit selected.
//!
//! Oracle — `GameManager_GetUnitActionCursor` (`game_manager.cpp:5976-5994`): the
//! accessibility check comes **before** the unit under the cursor. A `CNCT_4W`
//! does not block a mobile unit (`Access_IsAccessible`, `access.cpp:216-226`), so
//! the cursor is `CURSOR_UNIT_GO` and LMB issues `ORDER_MOVE` onto the pipe cell
//! (`game_manager.cpp:6870-6898`). The port used to select the pipe instead: its
//! click-through predicate was gated on `GROUND_COVER`, a flag a connector does
//! not have. A building still blocks the cell, so a click on an own building must
//! keep selecting that building.
//!
//! Real frames and the real session input handlers, like `unit_stack.rs`.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::pregame::{PreGameFlow, PreGameStage};
use max_app::setup::GameSetupForm;
use max_app::{App, AppConfig, InputEvent, Transition};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_render::layout::MAIN_MAP;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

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

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("pipe_click: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("ассеты игры");
    Some(app)
}

/// A match through the real start phases: mobilization → landing → `InGame`.
fn game_app() -> Option<App> {
    let world_dir = repo_path("origins/max-original");

    if !world_dir.join("SNOW_1.WRL").is_file() {
        eprintln!("pipe_click: нет данных — нет SNOW_1.WRL");
        return None;
    }

    let mut flow = PreGameFlow::start(GameSetupForm::default(), single_human(), &world_dir);
    assert!(matches!(flow.stage, PreGameStage::Mobilize(_)));
    flow.commit_mobilization();
    flow.commit_landing();

    let config = flow.setup.new_game_config();
    let surface =
        max_app::landing::LandingScreen::load_surface(0, &world_dir).expect("WRL-поверхность");

    let mut app = app_with_assets()?;
    app.new_game_on_surface(&config, &surface);
    app.tick();
    Some(app)
}

/// Two adjacent free LAND cells next to the landing site.
fn free_pair(app: &App) -> (Point, Point) {
    let land = max_core::enums::Surface::LAND.bits();

    for radius in 1..10 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let grid = Point::new(22 + dx, 22 + dy);

                if !app.state_ref().units_at(grid).is_empty() {
                    continue;
                }
                if app.state_ref().map().surface_at(grid.x, grid.y).bits() & land == 0 {
                    continue;
                }

                let neighbour = Point::new(grid.x + 1, grid.y);

                if app.state_ref().units_at(neighbour).is_empty()
                    && app
                        .state_ref()
                        .map()
                        .surface_at(neighbour.x, neighbour.y)
                        .bits()
                        & land
                        != 0
                {
                    return (grid, neighbour);
                }
            }
        }
    }

    (Point::new(23, 23), Point::new(24, 23))
}

fn spawn(app: &mut App, unit_type: UnitType, grid: Point) -> UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);

    app.universe_mut()
        .spawn_unit(unit_type, TeamId::RED, grid, flags)
        .expect("юнит появился")
}

/// A `CNCT_4W` in the order a completed connector keeps.
fn spawn_pipe(app: &mut App, grid: Point) -> UnitId {
    let id = spawn(app, UnitType::Connector, grid);
    let unit = app.universe_mut().unit_mut(id).expect("коннектор");

    unit.orders = UnitOrder::Await;
    unit.state = UnitOrderState::ExecutingOrder;
    id
}

fn cell_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = max_app::hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

fn click(app: &mut App, point: (i32, i32)) -> Transition {
    max_app::handle_session_input(app, InputEvent::MouseClick(point.0, point.1));
    max_app::handle_session_input(app, InputEvent::MouseRelease(point.0, point.1))
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn click_on_an_own_pipe_moves_the_selected_tank_instead_of_selecting_it() {
    let Some(mut app) = game_app() else {
        return;
    };

    let (tank_grid, pipe_grid) = free_pair(&app);
    let tank = spawn(&mut app, UnitType::Tank, tank_grid);
    let pipe = spawn_pipe(&mut app, pipe_grid);
    app.viewport_mut().center_on_grid(tank_grid.x, tank_grid.y);

    let tank_point = cell_point(&app, tank_grid);
    click(&mut app, tank_point);
    assert_eq!(app.hud().selected, Some(tank), "the tank is selected");

    let pipe_point = cell_point(&app, pipe_grid);
    click(&mut app, pipe_point);

    assert_eq!(
        app.hud().selected,
        Some(tank),
        "the pipe must not take the selection from the tank"
    );
    assert_ne!(
        app.hud().selected,
        Some(pipe),
        "the connector is not selected"
    );

    let tank_unit = app.state_ref().unit(tank).expect("tank");
    assert!(
        tank_unit.has_move_order() || tank_unit.path.is_some(),
        "the tank must receive ORDER_MOVE onto the pipe cell (orders {:?}, path {:?})",
        tank_unit.orders,
        tank_unit.path
    );
    assert!(
        app.hud()
            .log
            .lines()
            .iter()
            .any(|line| line.contains("Move:")),
        "the HUD reports «Move: N steps», got {:?}",
        app.hud().log.lines()
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn click_on_an_own_building_still_selects_the_building() {
    let Some(mut app) = game_app() else {
        return;
    };

    let (tank_grid, building_grid) = free_pair(&app);
    let tank = spawn(&mut app, UnitType::Tank, tank_grid);
    let building = spawn(&mut app, UnitType::PowerGenerator, building_grid);
    app.viewport_mut().center_on_grid(tank_grid.x, tank_grid.y);

    let tank_point = cell_point(&app, tank_grid);
    click(&mut app, tank_point);
    assert_eq!(app.hud().selected, Some(tank), "the tank is selected");

    let building_point = cell_point(&app, building_grid);
    click(&mut app, building_point);

    assert_eq!(
        app.hud().selected,
        Some(building),
        "a building blocks the cell and takes the click (CURSOR_FRIEND)"
    );
    assert!(
        app.state_ref()
            .unit(tank)
            .is_some_and(|unit| !unit.has_move_order() && unit.path.is_none()),
        "no move order is issued into an occupied building cell"
    );
}
