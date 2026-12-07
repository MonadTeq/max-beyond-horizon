//! UAT regression: the owner's `qa-uat/save5.dta` (turn 3, TheCooler) closes a
//! turn instead of hanging in the closing drain.
//!
//! The save carries a player Surveyor with the Auto Survey task. The task picked
//! a known-deposit cell that `Access_IsAccessible` accepted but the following
//! `ORDER_MOVE` path request could not reach (a friendly unit in the way); every
//! tick re-issued `ORDER_MOVE`/`ORDER_STATE_INIT`, which
//! `GameState::task_events_pending` counts as pending, so
//! `GameUniverse::turn_close_pending` stayed true and the turn counter never
//! moved (`QA-UAT-SAVE5-CLOSE-HANG`).
//!
//! The save is UAT evidence, not a repository fixture (`qa-uat/README.md`), so
//! the test skips when the owner's file is absent.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalPhase;
use max_app::{App, AppConfig};

/// Repository path of a test fixture.
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Application over the real game data; `None` when the data is missing.
fn app_with_data() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);

    Some(App::new(config))
}

/// The owner's save lives outside the repository fixtures (`qa-uat/` is
/// ignored, see `qa-uat/README.md`); the test is a no-op without it.
fn owner_save() -> Option<PathBuf> {
    let save = repo_path("qa-uat/save5.dta");
    save.is_file().then_some(save)
}

/// `save5.dta` → End Turn → the round closes and `turn_counter` grows.
///
/// One closing drain pass is one `local_update`; the fuse is the UAT demo's
/// `20_000` frames, so a regression fails with the frame count instead of
/// hanging the suite.
#[test]
fn save5_closes_the_turn_and_the_counter_advances() {
    let Some(save) = owner_save() else {
        return;
    };
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app_with_data().expect("the real game data is available");

    app.load_v70_path(&save)
        .expect("the owner's V70 save loads");
    let first_turn = app.state_ref().turn_counter();
    assert_eq!(first_turn, 3, "save5 is the turn-3 UAT save");

    let mut frames = 0usize;

    while app.state_ref().turn_counter() == first_turn && frames < 20_000 {
        match app.local().map(|local| local.phase) {
            Some(LocalPhase::PlayerTurn) => app.local_end_turn(),
            Some(LocalPhase::Finished) | None => break,
            Some(_) => {
                app.local_update(1.0 / 60.0);
            }
        }
        frames += 1;
    }

    assert!(
        app.state_ref().turn_counter() > first_turn,
        "the turn close must finish: turn={} frames={frames} pending={}",
        app.state_ref().turn_counter(),
        app.turn_close_pending(),
    );
    assert!(
        !app.turn_close_pending(),
        "no closing task may survive the turn boundary"
    );
}
