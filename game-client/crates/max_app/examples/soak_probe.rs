//! Temporary diagnostic (Developer, 2026-12-04): per-turn frame counts of the
//! headless soak, to compare a code change against HEAD. Not a deliverable.

use std::path::{Path, PathBuf};

use max_app::{run_soak, App, AppConfig, SoakOptions};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn main() {
    let turns = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2);

    let config = AppConfig::default()
        .with_data_dir(repo_root().join("origins/max-original"))
        .with_assets_dir(repo_root().join("tests/fixtures/assets"))
        .with_autosave(false);

    let mut app = App::new(config);
    let options = SoakOptions {
        turns,
        ai_teams: 2,
        ..SoakOptions::default()
    };

    let started = std::time::Instant::now();
    let report = run_soak(&mut app, &options).expect("soak");
    let elapsed = started.elapsed();

    println!(
        "turns_played={} frames={} passed={} finished_early={} wall={:?}",
        report.turns_played,
        report.frames,
        report.passed(),
        report.finished_early,
        elapsed
    );
    for turn in &report.turns {
        println!(
            "turn {} frames={} units={} wall={:?}",
            turn.turn, turn.frames, turn.units, turn.wall
        );
    }
}
