//! Live frames of a cursor-anchored zoom-in (owner decision 2026-12-01).
//!
//! Real game data, real renderer, a real P2 match: the camera starts at zoom 16
//! with the pointer over a cell five cells to the right of the selected unit, then
//! three wheel notches zoom in to zoom 25. The camera pans toward the pointer
//! cell (by `ZOOM_ANCHOR_PERCENT` of the pin correction per step), so the cell
//! under the pointer stays in place in the frame — the panels draw that cell in
//! the coordinates line.
//!
//! The script writes the 1:1 frames (`before`, `step1..3`), the `×2` HD frames of
//! the same camera (`before-hd`, `after-hd`) and the off-map case (`off-map`: the
//! pointer over the left panel; the camera must **not** pan).
//!
//! ```sh
//! cargo run -p max_app --example zoom_anchor_frames -- ../build/zoom-anchor
//! ```
//!
//! The output directory is a normal directory (repo `build/` is not tracked); the
//! frames are ordinary 640×480 / 1280×960 PNGs of the in-game screen.

use std::path::{Path, PathBuf};

use max_app::hd::HdPresenter;
use max_app::qa::png::{self, Image};
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig, NewGameConfig};
use max_render::buffer::RgbaBuffer;
use max_render::layout::{MAIN_MAP, WINDOW_HEIGHT, WINDOW_WIDTH};
use max_render::render_scale::RenderScale;

/// Zoom of the frame series start (the pointer cell is five cells to the right).
const START_ZOOM: u32 = 16;
/// Number of wheel notches of the series (one notch is `WHEEL_ZOOM_STEP` levels).
const STEPS: i32 = 3;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn frame_png(frame: &RgbaBuffer, path: &Path) -> anyhow::Result<()> {
    let image = Image::from_rgba(frame.width(), frame.height(), frame.pixels());

    png::write(path, &image).map_err(|error| anyhow::anyhow!("{path:?}: {error}"))
}

fn save_1to1(app: &App, path: &Path) -> anyhow::Result<()> {
    frame_png(&app.render_frame(), path)
}

fn save_hd(app: &App, presenter: &mut HdPresenter, path: &Path) -> anyhow::Result<()> {
    let (frame, _) = app.render_frame_hd_with_stats(presenter);

    frame_png(&frame, path)
}

/// Prints the camera and the cell under `pointer` for one frame.
fn report_state(app: &App, label: &str, pointer: (i32, i32), expected: Option<(i16, i16)>) {
    let map = app.map_viewport();

    let Some(local) = max_app::panels::screen_to_map(pointer.0, pointer.1) else {
        println!(
            "{label:<8} zoom={:<3} center={:?} pointer outside the map window (no pan)",
            map.zoom(),
            app.viewport().center()
        );

        return;
    };

    let cell = map.screen_to_grid(local.0, local.1);
    let marker = match expected {
        Some(expected) if cell == expected => "same",
        Some(_) => "MOVED",
        None => "-",
    };

    println!(
        "{label:<8} zoom={:<3} center={:?} cell_under_pointer={cell:?} ({marker})",
        map.zoom(),
        app.viewport().center()
    );
}

fn main() -> anyhow::Result<()> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_path("build/zoom-anchor"));

    std::fs::create_dir_all(&out)?;

    let config = AppConfig {
        max_res: repo_path("max-original/MAX.RES"),
        color_pal: repo_path("max-original/COLOR.PAL"),
        patches_res: repo_path("tests/fixtures/assets/PATCHES.RES"),
        ..Default::default()
    };

    let mut app = App::new(config);
    let report = app.init_assets()?;

    app.new_game(&NewGameConfig::p2_reference())?;

    println!(
        "assets: MAX.RES={} sprites={} chrome={}",
        report.max_res_entries,
        report.sprite_count(),
        app.chrome_active()
    );

    // A visible player unit: the portrait, statistics and description are filled,
    // so the frame is the real in-game UI.
    let unit = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .find(|unit| {
            unit.team == app.player_team()
                && unit.hits > 0
                && app
                    .assets()
                    .is_some_and(|assets| assets.sprite(unit.unit_type).is_some())
        })
        .map(|unit| (unit.id, unit.grid))
        .expect("the match has a starting player unit with a sprite");

    app.hud_mut().select(Some(unit.0));
    app.viewport_mut().set_zoom(START_ZOOM);
    app.viewport_mut().center_on_grid(unit.1.x, unit.1.y);

    // A pointer cell three cells right of the view center (the unit's cell): the
    // unit cluster keeps the report composite readable next to the crosshair.
    // Clamped to the visible cells, so the pointer is always on the map.
    let map = app.map_viewport();
    let visible = map.visible_tiles().expect("the camera looks at the map");
    let pointer_cell = (
        (i32::from(unit.1.x) + 3).clamp(i32::from(visible.x0) + 1, i32::from(visible.x1) - 1),
        i32::from(unit.1.y).clamp(i32::from(visible.y0) + 1, i32::from(visible.y1) - 1),
    );
    let (cell_x, cell_y) = map.grid_to_screen(pointer_cell.0 as i16, pointer_cell.1 as i16);
    let pointer = (
        MAIN_MAP.ulx + cell_x + map.tile_pixels() / 2,
        MAIN_MAP.uly + cell_y + map.tile_pixels() / 2,
    );
    let expected_cell = (pointer_cell.0 as i16, pointer_cell.1 as i16);

    println!(
        "unit={:?} cell={:?} pointer_window={:?} pointer_cell={expected_cell:?}",
        unit.0, unit.1, pointer
    );

    handle_session_input(&mut app, InputEvent::MouseMove(pointer.0, pointer.1));

    let start_center = app.map_viewport().center();

    report_state(&app, "before", pointer, Some(expected_cell));
    save_1to1(&app, &out.join("before.png"))?;

    let mut hd = HdPresenter::empty(RenderScale::Hd2);

    save_hd(&app, &mut hd, &out.join("before-hd.png"))?;

    for step in 1..=STEPS {
        handle_session_input(&mut app, InputEvent::MouseWheel(1));

        let label = format!("step{step}");
        report_state(&app, &label, pointer, Some(expected_cell));
        save_1to1(&app, &out.join(format!("{label}.png")))?;
    }

    save_hd(&app, &mut hd, &out.join("after-hd.png"))?;

    let end_center = app.map_viewport().center();

    // Off-map case: return to the start, put the pointer over the left panel and
    // zoom in one notch. The camera must keep its center.
    app.viewport_mut().set_zoom(START_ZOOM);
    app.viewport_mut()
        .center_on_world(start_center.0, start_center.1);
    handle_session_input(&mut app, InputEvent::MouseMove(10, 10));
    handle_session_input(&mut app, InputEvent::MouseWheel(1));

    report_state(&app, "off-map", (10, 10), None);
    save_1to1(&app, &out.join("off-map.png"))?;

    println!(
        "summary: start_center={start_center:?} end_center={end_center:?} \
         off_map_center={:?} 1:1={WINDOW_WIDTH}x{WINDOW_HEIGHT} HD={}x{}",
        app.map_viewport().center(),
        WINDOW_WIDTH * 2,
        WINDOW_HEIGHT * 2
    );
    println!("frames: {}", out.display());

    Ok(())
}
