//! The left button on the map: the **press** only arms the rectangle selection and
//! the **release** carries the action.
//!
//! Oracle: `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`) sets
//! `GameManager_RenderState = 1` and both corners of `GameManager_MultiSelectBounds`
//! on the press; the map action lives in the release branch, gated by
//! `!(MouseButtons & (MOUSE_PRESS_LEFT | MOUSE_PRESS_RIGHT))` (`:6705-6964`), and a
//! drag past 16 px turns the release into `Access_MultiSelect` (`:6513-6525`) — a box
//! selection, never a move order.
//!
//! The bug these tests pin: with a focused unit, starting a box from a free cell
//! moved the unit to the box corner, because the port ran the whole map action on the
//! press. The click is now a press plus a release in the same cell, and a drag is a
//! box selection only.

use std::path::{Path, PathBuf};

use max_app::hud;
use max_app::local::LocalSetup;
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig};
use max_core::enums::{UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_render::layout::MAIN_MAP;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("click_release: game data is missing next to the repository");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("game assets");

    Some(app)
}

/// A local match with the RED Surveyor on screen.
fn local_game() -> Option<(App, max_core::unit::UnitId)> {
    let mut app = app_with_assets()?;
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.timer = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    app.start_local_game(&setup).expect("local match");

    let surveyor = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            app.state_ref().unit(*id).is_some_and(|unit| {
                unit.team == TeamId::RED && unit.unit_type == UnitType::Surveyor
            })
        })
        .expect("Surveyor landed");

    Some((app, surveyor))
}

fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

fn with_big_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

/// A complete click (press + release in one cell) — the oracle's click.
fn click(app: &mut App, x: i32, y: i32) {
    handle_session_input(app, InputEvent::MouseClick(x, y));
    handle_session_input(app, InputEvent::MouseRelease(x, y));
}

fn log_has(app: &App, needle: &str) -> bool {
    app.hud()
        .log
        .lines()
        .iter()
        .any(|line| line.contains(needle))
}

/// An adjacent, reachable, empty cell of the unit — a valid move target.
fn free_neighbour(app: &App, unit: max_core::unit::UnitId, from: Point) -> Option<Point> {
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }

            let point = Point::new(from.x + dx, from.y + dy);
            if !app.state_ref().units_at(point).is_empty() {
                continue;
            }

            if hud::build_move_order(app.state_ref(), unit, point).is_some() {
                return Some(point);
            }
        }
    }

    None
}

/// The press alone is not an order: `GameManager_ProcessInput` only arms the
/// rectangle selection (`game_manager.cpp:6487-6492`). The release in the same cell
/// is the move order (`:6894-6902`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_press_does_not_move_the_focused_unit_but_the_release_does() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;

        let (sx, sy) = screen_point(&app, start);
        click(&mut app, sx, sy);
        assert_eq!(app.hud().selected, Some(surveyor));

        let destination = free_neighbour(&app, surveyor, start).expect("a reachable cell");
        let (dx, dy) = screen_point(&app, destination);

        // The press: the rectangle is armed, no order, no preview.
        handle_session_input(&mut app, InputEvent::MouseClick(dx, dy));

        assert!(app.hud().multi_select.is_some(), "the press arms the box");
        assert!(app.hud().preview.is_none(), "the press builds no route");
        assert_eq!(
            app.state_ref().unit(surveyor).map(|unit| unit.orders),
            Some(UnitOrder::Await),
            "the focused unit must not receive an order on the press"
        );
        assert!(
            !log_has(&app, "Move:"),
            "the press writes no move order to the log: {:?}",
            app.hud().log.lines()
        );

        // The release in the press cell: the click action — a move order.
        handle_session_input(&mut app, InputEvent::MouseRelease(dx, dy));

        let preview = app
            .hud()
            .preview
            .as_ref()
            .expect("the release builds a route");
        assert_eq!(preview.to, destination);
        assert!(
            log_has(&app, "Move:"),
            "the release in the press cell is the move order: {:?}",
            app.hud().log.lines()
        );
    });
}

/// A drag past the 16 px threshold is `Access_MultiSelect`: it selects the group and
/// gives **no** move order — neither to the box corner nor anywhere else.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_drag_from_a_free_cell_selects_a_box_without_moving_the_focus() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;

        let (sx, sy) = screen_point(&app, start);
        click(&mut app, sx, sy);
        assert_eq!(app.hud().selected, Some(surveyor));

        let destination = free_neighbour(&app, surveyor, start).expect("a reachable cell");
        let (dx, dy) = screen_point(&app, destination);

        // Press on the free cell: no order (the reported bug: the unit walked here).
        handle_session_input(&mut app, InputEvent::MouseClick(dx, dy));
        assert_eq!(
            app.state_ref().unit(surveyor).map(|unit| unit.orders),
            Some(UnitOrder::Await),
            "the box corner must not receive a move order"
        );

        // The drag (40 px > the 16 px threshold) and the release: a box selection.
        handle_session_input(&mut app, InputEvent::MouseMove(dx + 40, dy + 40));
        handle_session_input(&mut app, InputEvent::MouseRelease(dx + 40, dy + 40));

        assert_eq!(
            app.state_ref().unit(surveyor).map(|unit| unit.orders),
            Some(UnitOrder::Await),
            "a box selection never moves the focused unit"
        );
        assert!(
            app.hud().preview.is_none(),
            "a box selection builds no route preview"
        );
        assert!(
            !log_has(&app, "Move:"),
            "no move order is written by a drag: {:?}",
            app.hud().log.lines()
        );
        assert!(
            log_has(&app, "Group:"),
            "the drag forms the group: {:?}",
            app.hud().log.lines()
        );
    });
}

/// A press and a release in **different** cells (below the 16 px drag threshold) is
/// neither a click nor a box: no order, no selection change.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_press_and_release_in_different_cells_without_a_drag_issues_no_order() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;

        let (sx, sy) = screen_point(&app, start);
        click(&mut app, sx, sy);
        assert_eq!(app.hud().selected, Some(surveyor));

        let destination = free_neighbour(&app, surveyor, start).expect("a reachable cell");
        let (dx, dy) = screen_point(&app, destination);

        // One pixel inside the cell's right edge and one pixel past it: different
        // cells, a 2 px pointer move — below the 16 px threshold, so the oracle's
        // rectangle never starts, and the click action must not run either.
        let press = (dx + 31, dy);
        let release = (dx + 32, dy);
        let viewport = app.map_viewport();
        let press_cell = viewport.screen_to_grid(press.0 - MAIN_MAP.ulx, press.1 - MAIN_MAP.uly);
        let release_cell =
            viewport.screen_to_grid(release.0 - MAIN_MAP.ulx, release.1 - MAIN_MAP.uly);
        assert_ne!(
            press_cell, release_cell,
            "the fixture must cross a cell border"
        );

        handle_session_input(&mut app, InputEvent::MouseClick(press.0, press.1));
        handle_session_input(&mut app, InputEvent::MouseRelease(release.0, release.1));

        assert_eq!(
            app.state_ref().unit(surveyor).map(|unit| unit.orders),
            Some(UnitOrder::Await),
            "a press that slid out of its cell is not a move order"
        );
        assert!(app.hud().preview.is_none(), "no route preview");
        assert!(
            !log_has(&app, "Move:"),
            "no move order: {:?}",
            app.hud().log.lines()
        );
        assert!(
            !log_has(&app, "Group:"),
            "and no box either: {:?}",
            app.hud().log.lines()
        );
    });
}

/// The selection itself is a release action too: the oracle's map branch runs only
/// when the left button is up (`game_manager.cpp:6706`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_press_on_an_own_unit_alone_does_not_select_it() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;
        let (sx, sy) = screen_point(&app, start);

        handle_session_input(&mut app, InputEvent::MouseClick(sx, sy));
        assert_ne!(
            app.hud().selected,
            Some(surveyor),
            "the press alone must not select (the action belongs to the release)"
        );

        handle_session_input(&mut app, InputEvent::MouseRelease(sx, sy));
        assert_eq!(app.hud().selected, Some(surveyor), "the release selects");
    });
}
