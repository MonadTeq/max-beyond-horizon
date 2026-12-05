//! The engine sounds of a **selected** moving unit — `UnitInfo::Move`
//! (`unitinfo.cpp:1749-1758`), `UnitInfo::MoveFinished` (`:3654-3660`) and
//! `AirPath::Execute` (`airpath.cpp:215/266`).
//!
//! `SoundManager::PlaySfx(unit, SFX_TYPE_DRIVE)` starts the unit's own engine loop
//! (`SC_UNITS`: `SURVY5` for the Surveyor) while the route has steps left and
//! `SFX_TYPE_STOP` (`SURVY7`) on the last one; the end of the route returns to
//! `SFX_TYPE_IDLE` (`SURVY1`, `MoveFinished`). All of them are persistent sounds, so
//! they are started once per change (`sound_manager.cpp:429-435`), and a sound taken
//! from `default_sound_effects` is not played at all.
//!
//! The test drives the real local match: select the Surveyor, order a move and tick to
//! the destination.

use std::path::{Path, PathBuf};

use max_app::hud;
use max_app::local::LocalSetup;
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig};
use max_core::enums::UnitType;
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
        eprintln!("unit_move_sounds: game data is missing next to the repository");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("game assets");

    Some(app)
}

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

/// A reachable empty cell with at least two steps — a one-step route is already the
/// last step (`IsEndStep`), and the oracle plays only `SFX_TYPE_STOP` for it.
fn route_with_steps(app: &App, unit: max_core::unit::UnitId, from: Point) -> Option<Point> {
    let mut best = None;

    for radius in 1..=6 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let point = Point::new(from.x + dx, from.y + dy);
                if point == from || !app.state_ref().units_at(point).is_empty() {
                    continue;
                }

                let Some(order) = hud::build_move_order(app.state_ref(), unit, point) else {
                    continue;
                };

                if order.preview.steps.len() >= 2 {
                    return Some(point);
                }

                best = best.or(Some(point));
            }
        }
    }

    best
}

/// Records the sounds of one simulated frame in `events`:
/// * a **loop start** when the persistent unit loop changes (`App::unit_loop`),
/// * every one-shot clip of the frame queue (`App::take_unit_sounds`).
fn collect(app: &mut App, events: &mut Vec<&'static str>, loop_tag: &mut Option<&'static str>) {
    match app.unit_loop() {
        Some(looping) => {
            if *loop_tag != Some(looping.tag) {
                events.push(looping.tag);
                *loop_tag = Some(looping.tag);
            }
        }
        None => *loop_tag = None,
    }

    events.extend(app.take_unit_sounds().into_iter().map(|sound| sound.tag));
}

/// The Surveyor's drive (`SURVY5`) starts with the move, its stop (`SURVY7`) plays on
/// the last step, and the end of the route returns to the idle engine (`SURVY1`,
/// `MoveFinished`); each of them is started exactly once and in this order. `drive`
/// and `idle` are `infinite_looping` (`SC_UNITS`), so they are the persistent loop
/// (`App::unit_loop`), `stop` is a one-shot of the frame queue.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_selected_unit_drives_and_stops_with_its_sc_units_sound() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;
        let destination = route_with_steps(&app, surveyor, start).expect("a reachable route");

        // Select the unit (press + release, the oracle's click) and order the move.
        let (sx, sy) = screen_point(&app, start);
        handle_session_input(&mut app, InputEvent::MouseClick(sx, sy));
        handle_session_input(&mut app, InputEvent::MouseRelease(sx, sy));
        assert_eq!(app.hud().selected, Some(surveyor));

        let (dx, dy) = screen_point(&app, destination);
        handle_session_input(&mut app, InputEvent::MouseClick(dx, dy));
        handle_session_input(&mut app, InputEvent::MouseRelease(dx, dy));

        app.take_unit_sounds();

        let mut events = Vec::new();
        let mut loop_tag = None;

        for _ in 0..600 {
            app.tick();
            collect(&mut app, &mut events, &mut loop_tag);

            if app.state_ref().unit(surveyor).map(|unit| unit.grid) == Some(destination) {
                break;
            }
        }

        // `MoveFinished` can follow the cell update by one tick.
        for _ in 0..8 {
            app.tick();
            collect(&mut app, &mut events, &mut loop_tag);
        }

        assert_eq!(
            app.state_ref().unit(surveyor).map(|unit| unit.grid),
            Some(destination),
            "the Surveyor walked to the target"
        );
        assert!(
            events.contains(&"SURVY5"),
            "the engine starts while driving (`SFX_TYPE_DRIVE` → SURVY5): {events:?}"
        );
        assert!(
            events.contains(&"SURVY7"),
            "the engine stops on the last step (`SFX_TYPE_STOP` → SURVY7): {events:?}"
        );
        assert!(
            events.contains(&"SURVY1"),
            "the engine rests after the route (`SFX_TYPE_IDLE` → SURVY1): {events:?}"
        );
        assert_eq!(
            events.iter().filter(|tag| **tag == "SURVY5").count(),
            1,
            "a persistent drive sound is started once: {events:?}"
        );
        assert_eq!(
            events.iter().filter(|tag| **tag == "SURVY1").count(),
            1,
            "the idle loop is not restarted every tick: {events:?}"
        );

        let drive = events.iter().position(|tag| *tag == "SURVY5");
        let stop = events.iter().position(|tag| *tag == "SURVY7");
        let idle = events.iter().position(|tag| *tag == "SURVY1");

        assert!(
            drive < stop && stop < idle,
            "drive → stop → idle, no overlap: {events:?}"
        );
    });
}

/// An unselected unit is silent: `PlaySfx(unit, …)` runs for `GameManager_SelectedUnit`
/// only (`unitinfo.cpp:1749`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn an_unselected_moving_unit_is_silent() {
    with_big_stack(|| {
        let Some((mut app, surveyor)) = local_game() else {
            return;
        };
        let start = app.state_ref().unit(surveyor).expect("Surveyor").grid;
        let destination = route_with_steps(&app, surveyor, start).expect("a reachable route");

        // The move order without selecting the unit: the selection is cleared.
        app.hud_mut().select(None);
        let command = hud::build_move_order(app.state_ref(), surveyor, destination)
            .expect("move order")
            .command;
        app.hud_mut().pending.push(command);
        app.flush_orders();
        app.take_unit_sounds();

        let mut tags = Vec::new();
        for _ in 0..600 {
            app.tick();
            tags.extend(app.take_unit_sounds().into_iter().map(|sound| sound.tag));

            if app.state_ref().unit(surveyor).map(|unit| unit.grid) == Some(destination) {
                break;
            }
        }

        assert!(
            tags.is_empty(),
            "no selected unit — no engine sounds: {tags:?}"
        );
        assert!(
            app.unit_loop().is_none(),
            "no selected unit — no persistent unit loop"
        );
    });
}
