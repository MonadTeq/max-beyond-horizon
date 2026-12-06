//! Owner item 1: the AI's landing site is chosen **before** the resource pass, so
//! `GameManager_PopulateMapWithResources` (`game_manager.cpp:4730`) validates the
//! AI's own point (`FindValidStartingPosition` + `Optimize`, `:4745-4752`) and
//! `GetStartPositionMiningStation` (`:1794-1831`) never falls through to water.
//!
//! Scenario: `SNOW_1` (`Planet::Snowcrab`), one human (RED) who chose a landing
//! point in the site select — the interactive path — and one computer (GREEN)
//! whose site comes from `Ai_SetupStrategy`.
//!
//! Before the fix the resource pass ran first over the computer's
//! `START_POSITIONS` quarter and the AI's `target_location` overwrote the landing
//! point afterwards; on a coastal continent the mine's spiral ended on water.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::{App, AppConfig};
use max_core::enums::{Surface, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Application with the real game data (`MAX.RES`, the planet `.wrl`).
fn snow_app() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() || !data.join("SNOW_1.WRL").is_file() {
        eprintln!("skipping: origins/max-original is not available");
        return None;
    }

    let mut app = App::new(AppConfig::default());
    let config = AppConfig::default()
        .with_data_dir(data)
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    app.config_mut().max_res = config.max_res;
    app.config_mut().patches_res = config.patches_res;

    Some(app)
}

/// The interactive local setup (`SNOW_1`): the human went through the site
/// select (its point makes `deployments` non-empty), the computer did not.
fn setup() -> LocalSetup {
    LocalSetup {
        player_name: "Tester".to_string(),
        world: 0,
        seed: 7,
        // The human's chosen point: any cell is fine, `FindValidStartingPosition`
        // moves it to valid 4×4 land in the resource pass.
        start_positions: [Some(Point::new(30, 30)), None, None, None],
        ..LocalSetup::default()
    }
}

fn unit_grids(app: &App, team: TeamId, unit_type: UnitType) -> Vec<Point> {
    app.state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .filter(|unit| unit.team == team && unit.unit_type == unit_type)
        .map(|unit| unit.grid)
        .collect()
}

fn surface_at(app: &App, grid: Point) -> Surface {
    app.state_ref().map().surface.get(grid.x, grid.y)
}

/// The 4×4 block `x-1..x+2` is `LAND` — `GameManager_IsValidStartingPosition`
/// (`game_manager.cpp:4196-4213`).
fn is_valid_start_block(app: &App, grid: Point) -> bool {
    (-1..3).all(|dx| {
        (-1..3).all(|dy| {
            let x = i32::from(grid.x) + dx;
            let y = i32::from(grid.y) + dy;

            x >= 0
                && y >= 0
                && x < i32::from(MAP_WIDTH)
                && y < i32::from(MAP_HEIGHT)
                && surface_at(app, Point::new(x as i16, y as i16)) == Surface::LAND
        })
    })
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn ai_mine_and_generator_never_land_on_water() {
    if original_data::original_data_missing() {
        return;
    }
    let Some(mut app) = snow_app() else {
        return;
    };
    let setup = setup();

    app.start_local_game(&setup).expect("SNOW_1 local match");

    let computer = TeamId::GREEN;
    assert_eq!(
        app.state_ref().teams()[computer.0 as usize].team_type,
        TeamKind::Computer,
        "GREEN is the computer slot"
    );

    let mines = unit_grids(&app, computer, UnitType::MiningStation);
    let generators = unit_grids(&app, computer, UnitType::PowerGenerator);

    assert_eq!(mines.len(), 1, "the AI base landed its mine");
    assert_eq!(generators.len(), 1, "the AI base landed its generator");

    let mine = mines[0];
    assert_eq!(
        surface_at(&app, mine),
        Surface::LAND,
        "the AI mine stands on land, not water: {mine:?}"
    );
    assert!(
        is_valid_start_block(&app, mine),
        "the mine's 4×4 block is valid land (GetStartPositionMiningStation/SDL_assert)"
    );

    let generator = generators[0];
    assert_eq!(
        surface_at(&app, generator),
        Surface::LAND,
        "the AI generator stands on land, not water: {generator:?}"
    );
}
