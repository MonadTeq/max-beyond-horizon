//! Zoom-in anchored to the cell under the pointer (owner decision 2026-12-01).
//!
//! Oracle background: `GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, …)` only
//! changes `Gfx_ZoomLevel` (`game_manager.cpp:1699-1707`) — the original keeps
//! the map-view center and scales around it. The owner decision changes the
//! **presentation** of one zoom-in step: the camera also steers toward the cell
//! under the pointer by [`max_render::viewport::ZOOM_ANCHOR_PERCENT`] of the
//! correction that keeps that cell under the pointer, so a series of steps
//! approaches the pinned state smoothly instead of jumping the whole way
//! (the cursor-anchor section of
//! `max-brh-docs/development/window-resolutions.md`).
//!
//! These gates drive the real session input ([`handle_session_input`]) with the
//! real game data, so the pointer, the 1:1 chrome map window and the camera are
//! the ones the player has:
//!
//! * a wheel zoom-in over the map pans the camera toward the pointer cell and
//!   keeps that cell under the pointer down to 1:1;
//! * a wheel zoom-in over a panel, the zoom slider and a zoom-out keep the
//!   standard center zoom;
//! * the camera is presentation only: `snapshot_bytes` and `digest` do not
//!   change;
//! * the `S = 2` HD frame is the same camera at doubled pixels.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::hd::HdPresenter;
use max_app::panels::ZOOM_SLIDER_KNOB_OFFSET;
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig, NewGameConfig};
use max_render::layout::{MAIN_MAP, ZOOM_SLIDER};
use max_render::render_scale::RenderScale;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// The application on the real game data, in a deterministic P2 match (no local
/// match loop: the camera and the pointer do not need one).
fn fixture_app() -> Option<App> {
    if original_data::original_data_missing() {
        return None;
    }

    let config = AppConfig {
        max_res: repo_path("max-original/MAX.RES"),
        color_pal: repo_path("max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        ..Default::default()
    };

    let mut app = App::new(config);

    app.init_assets().ok()?;
    app.new_game(&NewGameConfig::p2_reference()).ok()?;

    Some(app)
}

/// Pointer in the 448×448 map window: 100 px right of and 40 px below its center.
const MAP_POINTER: (i32, i32) = (324, 264);
/// Camera center that puts [`MAP_POINTER`] exactly on the center of cell (60, 57)
/// at zoom 40.
const ANCHOR_CENTER: (i32, i32) = (3712, 3616);
/// Cell under the pointer after [`place_camera`].
const ANCHOR_CELL: (i16, i16) = (60, 57);

/// Window point of a map-window point (the chrome area starts at (180, 18)).
fn window_point(map_point: (i32, i32)) -> (i32, i32) {
    (MAIN_MAP.ulx + map_point.0, MAIN_MAP.uly + map_point.1)
}

/// Zoom 40 (the start of the series) with the pointer over cell [`ANCHOR_CELL`].
fn place_camera(app: &mut App) {
    app.viewport_mut().set_zoom(40);
    app.viewport_mut()
        .center_on_world(ANCHOR_CENTER.0, ANCHOR_CENTER.1);

    let (x, y) = window_point(MAP_POINTER);
    handle_session_input(app, InputEvent::MouseMove(x, y));
}

/// The cell under the pointer, read through the map-window camera.
fn cell_under_pointer(app: &App) -> (i16, i16) {
    app.map_viewport()
        .screen_to_grid(MAP_POINTER.0, MAP_POINTER.1)
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn a_wheel_zoom_in_over_the_map_keeps_the_cell_under_the_pointer() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    place_camera(&mut app);

    let map = app.map_viewport();
    assert_eq!(map.zoom(), 40, "the series starts at zoom 40");
    assert_eq!(
        map.screen_to_world(MAP_POINTER.0, MAP_POINTER.1),
        (
            i32::from(ANCHOR_CELL.0) * 64 + 32,
            i32::from(ANCHOR_CELL.1) * 64 + 32
        ),
        "the pointer starts exactly on the center of its cell"
    );

    let anchor = map.screen_to_world(MAP_POINTER.0, MAP_POINTER.1);
    let start_center = app.viewport().center();
    let snapshot = app.state_ref().snapshot_bytes();
    let digest = app.digest();

    // One notch: the scale grows by `WHEEL_ZOOM_STEP` and the camera pans toward
    // the pointer (which is right/below the view center).
    handle_session_input(&mut app, InputEvent::MouseWheel(1));

    assert_eq!(app.viewport().zoom(), 43);
    assert!(
        app.viewport().center().0 > start_center.0 && app.viewport().center().1 > start_center.1,
        "the camera pans toward the pointer side: {:?} -> {:?}",
        start_center,
        app.viewport().center()
    );
    assert_eq!(
        cell_under_pointer(&app),
        ANCHOR_CELL,
        "one wheel notch keeps the cell under the pointer"
    );

    // The rest of the series down to 1:1: the cell stays under the pointer.
    while app.viewport().zoom() < 64 {
        let zoom = app.viewport().zoom();
        handle_session_input(&mut app, InputEvent::MouseWheel(1));

        assert!(
            app.viewport().zoom() > zoom,
            "the wheel zoom-in must increase the zoom (step from {zoom})"
        );
        assert_eq!(
            cell_under_pointer(&app),
            ANCHOR_CELL,
            "zoom {}: the cell under the pointer moved away",
            app.viewport().zoom()
        );
    }

    assert_eq!(app.viewport().zoom(), 64, "the 1:1 clamp is reached");

    // Convergence: the anchored world point ends within half a cell of the
    // pointer — the series approaches the pinned state, it does not oscillate.
    let map = app.map_viewport();
    let (anchor_x, anchor_y) = map.world_to_screen(anchor.0, anchor.1);

    assert!(
        (anchor_x - MAP_POINTER.0).abs() <= 32 && (anchor_y - MAP_POINTER.1).abs() <= 32,
        "the anchor converges to within half a cell: ({anchor_x}, {anchor_y}) \
         vs pointer {MAP_POINTER:?}"
    );

    // Presentation only: the camera never reaches the snapshot/CRC.
    assert_eq!(
        app.state_ref().snapshot_bytes(),
        snapshot,
        "zooming changed the match snapshot"
    );
    assert_eq!(app.digest(), digest, "zooming changed the state digest");
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn a_wheel_zoom_in_over_a_panel_keeps_the_standard_center_zoom() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    place_camera(&mut app);
    let center = app.viewport().center();

    // The pointer leaves the map window for the left panel.
    handle_session_input(&mut app, InputEvent::MouseMove(10, 10));

    handle_session_input(&mut app, InputEvent::MouseWheel(1));

    assert_eq!(app.viewport().zoom(), 43, "the wheel still zooms");
    assert_eq!(
        app.viewport().center(),
        center,
        "a pointer outside the map keeps the standard center zoom"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn the_zoom_slider_zooms_in_without_panning_the_camera() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    // Zoom 40 first: the slider is a zoom-in source from there (its left end is
    // the 1:1 max). The pointer is on the slider, i.e. outside the map window.
    place_camera(&mut app);
    let center = app.viewport().center();

    let x = ZOOM_SLIDER.ulx + ZOOM_SLIDER_KNOB_OFFSET;
    let y = ZOOM_SLIDER.uly + ZOOM_SLIDER.height / 2;

    handle_session_input(&mut app, InputEvent::MouseClick(x, y));

    assert_eq!(
        app.viewport().zoom(),
        64,
        "the left end of the slider is 1:1"
    );
    assert_eq!(
        app.viewport().center(),
        center,
        "a slider zoom-in is not anchored: the pointer is not over the map"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn a_wheel_zoom_out_over_the_map_keeps_the_standard_center_zoom() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    place_camera(&mut app);
    let center = app.viewport().center();

    handle_session_input(&mut app, InputEvent::MouseWheel(-1));

    assert_eq!(app.viewport().zoom(), 37, "one notch out is −3 zoom levels");
    assert_eq!(
        app.viewport().center(),
        center,
        "zoom-out is the standard center zoom (owner decision: do not change it)"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn the_anchored_camera_renders_the_same_hd_frame() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    place_camera(&mut app);
    // Zoom in to 1:1 with the pointer over the cell.
    while app.viewport().zoom() < 64 {
        handle_session_input(&mut app, InputEvent::MouseWheel(1));
    }

    let digest = app.digest();
    let snapshot = app.state_ref().snapshot_bytes();

    // The HD (`S = 2`) camera is the logical camera at doubled pixels: the same
    // cell is under the same pointer pixel.
    let hd_map = app.map_viewport().scaled(2);
    assert_eq!(hd_map.zoom(), 128);
    assert_eq!(hd_map.center(), app.viewport().center());
    assert_eq!(
        hd_map.screen_to_grid(MAP_POINTER.0 * 2, MAP_POINTER.1 * 2),
        ANCHOR_CELL,
        "the anchored cell is under the doubled pointer pixel"
    );

    let mut presenter = HdPresenter::empty(RenderScale::Hd2);
    let (frame, _) = app.render_frame_hd_with_stats(&mut presenter);

    assert_eq!(
        (frame.width(), frame.height()),
        (1280, 960),
        "the HD frame is the ×2 render frame"
    );
    assert_eq!(
        app.digest(),
        digest,
        "HD rendering changed the state digest"
    );
    assert_eq!(
        app.state_ref().snapshot_bytes(),
        snapshot,
        "HD rendering changed the match snapshot"
    );
}
