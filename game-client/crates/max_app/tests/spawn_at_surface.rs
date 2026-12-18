//! QA `spawn at` validates the footprint surface against the type's `land_type`.
//!
//! Root cause `docs/analysis/terrain-placement-root.md` §1/§5.1: the QA fixture
//! that spawned a `LightVehiclePlant` at the RED anchor (36,38) on The Cooler put a
//! ground building on a coast cell because `QaRunner::spawn_at` checked only map
//! bounds and occupancy. The oracle places a land building only on a surface its
//! `land_type` accepts (`TaskCreateBuilding::DetermineMapSurfaceRequirements` +
//! `Access_IsAccessible`, `taskcreatebuilding.cpp:1554-1615`,
//! `access.cpp:107-249`); `spawn at` now applies the same gate.
//!
//! The match path is the real local setup on SNOW_1 (world 0, the default):
//! (37,22) is open water and (22,18) is dry land. The scripts run through the
//! public QA driver, so the refusal is observed at the exact command boundary.

use std::path::{Path, PathBuf};

use max_app::qa::{parse_script, QaConfig, QaRunner};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn has_game_data() -> bool {
    repo_root().join("origins/max-original/MAX.RES").is_file()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_spawn_at_surface_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));

    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn runner(out_dir: &Path) -> QaRunner {
    QaRunner::new(QaConfig::new(out_dir).with_frame_limit(20_000)).expect("QA runner starts")
}

/// A local match on the default planet, landed at the dry cell (30,22) used by the
/// dock scenario.
fn match_script(tail: &str) -> String {
    format!(
        "\
assert screen=MainMenu
menu new_game
assert screen=Options
click 240 157
click 500 100
setup done
assert screen=Planet
setup done
assert screen=Players
players 0 human
players 1 computer
players 2 none
players 3 none
setup done
assert screen=Mobilize
mobilize done
assert screen=Landing
landing grid 30 22
landing done
assert screen=InGame
tick 5
{tail}
"
    )
}

#[test]
fn spawn_at_refuses_a_ground_building_on_water_and_accepts_land() {
    if !has_game_data() {
        return;
    }

    // (37,22) is open water on SNOW_1: a ground building's 2x2 footprint is refused
    // by the surface gate at the placement command.
    let out_dir = temp_dir("water");
    let mut water = runner(&out_dir);
    let steps = parse_script(&match_script("spawn at 37 22 LightVehiclePlant")).expect("script");
    let report = water.run(&steps, "spawn at water");
    assert!(
        !report.passed,
        "a ground building must not be spawned on water: {}",
        report.log
    );
    assert!(
        report
            .failures
            .iter()
            .any(|failure| failure.contains("spawn at")),
        "the refusal must come from the placement command: {:?}",
        report.failures
    );

    // (22,18) is a dry 2x2 footprint on SNOW_1: the same command is accepted.
    let out_dir = temp_dir("land");
    let mut land = runner(&out_dir);
    let steps = parse_script(&match_script(
        "spawn at 22 18 LightVehiclePlant\nassert unit-count LightVehiclePlant=1",
    ))
    .expect("script");
    let report = land.run(&steps, "spawn at land");
    assert!(
        report.passed,
        "a ground building on land must be spawned: {}",
        report.log
    );
}
