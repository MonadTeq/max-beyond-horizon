//! The `LOCK` panel button — pinned SCAN/RANGE radii of enemy units.
//!
//! Oracle: `GameManager_MenuClickLockButton` (`game_manager.cpp:3773-3790`):
//! the latch sets `GameManager_DisplayButtonLock`, pins the selected foreign unit
//! in `GameManager_LockedUnits` (`:3779-3782`), and turns both radius buttons on
//! when neither is showing (`:3784-3787`). `GameManager_RenderScanRangeIndicators`
//! (`:961-987`) keeps drawing the radii of the pinned units after the selection
//! moves away — the player can count the enemy's turns on the map.

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit_values::{ATTRIB_RANGE, ATTRIB_SCAN};
use max_render::layout;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn fixture_app() -> Option<App> {
    let root = repo_path("origins/max-original");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !root.join("MAX.RES").is_file() || !root.join("COLOR.PAL").is_file() || !patches.is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&root)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);
    let mut app = App::new(config);

    app.init_assets().ok()?;

    let mut setup = LocalSetup::default();

    setup.world = 0;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    app.start_local_game(&setup).ok()?;

    // The pinned enemy must be visible/walkable for the overlay.
    app.set_no_fow(true);

    Some(app)
}

fn center(rect: max_render::buffer::PixelRect) -> (i32, i32) {
    (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

fn click(app: &mut App, rect: max_render::buffer::PixelRect) {
    let (x, y) = center(rect);

    handle_session_input(app, InputEvent::MouseClick(x, y));
    handle_session_input(app, InputEvent::MouseRelease(x, y));
}

fn free_cell(app: &App, near: Point) -> Point {
    for radius in 0..12 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let point = Point::new(near.x + dx, near.y + dy);

                if app.state_ref().map().index(point.x, point.y).is_some()
                    && app.state_ref().units_at(point).is_empty()
                {
                    return point;
                }
            }
        }
    }

    near
}

/// The latch pins the selected enemy and turns both radius buttons on; the pinned
/// circles stay drawn after the selection moves to an own unit, and disappear when
/// the latch is released.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_lock_pins_the_enemy_scan_and_range_radii() {
    let Some(mut app) = fixture_app() else {
        eprintln!("test fixture is missing: origins/max-original/MAX.RES");

        return;
    };

    let center_point = Point::new(
        app.state_ref().map().size.width / 2,
        app.state_ref().map().size.height / 2,
    );
    let enemy_grid = free_cell(&app, center_point);
    let enemy = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            enemy_grid,
            max_core::access::unit_type_flags(UnitType::Tank),
        )
        .expect("enemy tank");

    // A unit that is executing an order (the oracle draws pinned circles only for
    // `ORDER_STATE_EXECUTING_ORDER`/`READY_TO_EXECUTE_ORDER`, `:966-968`), with
    // non-zero radii (the empty test world has zero team values).
    {
        let unit = app.universe_mut().unit_mut(enemy).expect("enemy tank");
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::ExecutingOrder;
        // Radii that fit into the 448×448 map window at zoom 64 (7×7 cells).
        unit.base_values.set_attribute(ATTRIB_RANGE, 3);
        unit.base_values.set_attribute(ATTRIB_SCAN, 2);
    }

    let own = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .find(|id| {
            app.state_ref()
                .unit(*id)
                .is_some_and(|unit| unit.team == app.player_team())
        })
        .expect("an own unit");

    // The radii buttons must start off: the lock enables them automatically.
    app.hud_mut().panels.range = false;
    app.hud_mut().panels.scan = false;
    app.hud_mut().panels.lock = false;
    app.hud_mut().locked_units.clear();
    app.select_unit(Some(enemy));
    app.viewport_mut()
        .center_on_grid(enemy_grid.x, enemy_grid.y);

    let lock = layout::LOCK_BUTTON;
    let (x, y) = center(lock);

    // The GNW press does not toggle the lock.
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert!(!app.hud().panels.lock, "the press only arms LOCK_ON");

    handle_session_input(&mut app, InputEvent::MouseRelease(x, y));
    assert!(app.hud().panels.lock, "the release latches the lock");
    assert!(
        app.hud().panels.range && app.hud().panels.scan,
        "the lock turns both radius buttons on (`:3784-3787`)"
    );
    assert_eq!(
        app.hud().locked_units,
        vec![enemy],
        "the selected enemy is pinned (`:3779-3782`)"
    );

    // Move the selection away: the pinned circles stay drawn.
    app.select_unit(Some(own));
    let (_, pinned) = app.render_frame_with_stats();
    assert!(
        pinned.overlay_pixels > 0,
        "the pinned enemy's SCAN/RANGE circles are still drawn"
    );

    // The latch is off: the pinned circles disappear (`GameManager_LockedUnits`
    // itself is kept, as in `GameManager_MenuClickLockButton(false)`).
    click(&mut app, lock);
    assert!(!app.hud().panels.lock);

    let (_, after) = app.render_frame_with_stats();
    assert!(
        after.overlay_pixels < pinned.overlay_pixels,
        "releasing the lock removes the pinned circles ({} -> {})",
        pinned.overlay_pixels,
        after.overlay_pixels
    );
}

/// Dragging the pointer off the pressed LOCK button leaves the latch unchanged —
/// the GNW rule (`button.c:478-503`, `:670-760`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_release_off_the_lock_button_leaves_the_latch_alone() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let (x, y) = center(layout::LOCK_BUTTON);
    let (map_x, map_y) = center(layout::MAIN_MAP);

    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    handle_session_input(&mut app, InputEvent::MouseMove(map_x, map_y));
    handle_session_input(&mut app, InputEvent::MouseRelease(map_x, map_y));

    assert!(!app.hud().panels.lock);
    assert!(app.hud().locked_units.is_empty());
}
