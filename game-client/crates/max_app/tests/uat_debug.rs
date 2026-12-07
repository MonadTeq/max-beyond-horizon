//! UAT diagnostics (`--uat`): one V70 save per completed turn.
//!
//! The feature is checked end to end through the public API: a local match runs
//! into the end-of-round hook (`local_finish_round` → `App::uat_autosave`) and
//! leaves `save<turn>.dta` per completed turn in the configured directory. The
//! ordinary autosave keeps writing slot 10 in its own directory: the per-turn
//! files are additive and never replace that slot.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::{App, AppConfig};
use max_core::enums::{PlayMode, VictoryType};
use max_core::save::SaveFile;
use max_core::team::TeamKind;

/// Repository path of a test fixture.
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// Unique temporary test directory (without external crates).
fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_app_uat_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Application with real assets (the generated map needs the game data).
fn uat_app(uat_dir: &Path, save_dir: &Path) -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui)
        .with_save_dir(save_dir)
        .with_autosave_every_turn(true)
        .with_uat_saves_dir(uat_dir);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// 1 human (RED) + 1 computer (GREEN), no timers (determinism).
fn setup_vs_one_ai() -> LocalSetup {
    LocalSetup {
        player_name: "Tester".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: VictoryType::Duration,
        victory_limit: 50,
        team_types: [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        ..LocalSetup::default()
    }
}

/// Runs the local loop until the human turn (at most `limit` frames).
fn run_until_player_turn(app: &mut App, limit: usize) {
    for _ in 0..limit {
        if app
            .local()
            .map(|local| local.phase == max_app::local::LocalPhase::PlayerTurn)
            .unwrap_or(false)
        {
            return;
        }
        if app.local().is_none() {
            return;
        }
        app.local_update(0.0);
    }
}

/// One round → one `save<turn>.dta`; the next round adds the next file and
/// leaves the previous one in place. Slot 10 keeps the ordinary autosave.
#[test]
fn uat_writes_one_save_per_completed_turn() {
    let dir = temp_dir("turn_files");
    if original_data::original_data_missing() {
        return;
    }
    let uat_dir = dir.join("qa-uat").join("saves");
    let save_dir = dir.join("saves");
    std::fs::create_dir_all(&save_dir).expect("save dir");
    let mut app = uat_app(&uat_dir, &save_dir).expect("real game data is available");

    assert!(app.autosave_every_turn());
    assert_eq!(app.uat_saves_dir(), uat_dir);

    app.start_local_game(&setup_vs_one_ai())
        .expect("локальная партия стартует");
    let first_turn = app.state_ref().turn_counter();

    // Human End Turn → computer turn → `finish_turn` → UAT autosave.
    app.local_end_turn();
    run_until_player_turn(&mut app, 20_000);
    let second_turn = app.state_ref().turn_counter();
    assert!(
        second_turn > first_turn,
        "the round closed: turn={second_turn}"
    );

    let first = uat_dir.join(format!("save{second_turn}.dta"));
    assert!(
        first.is_file(),
        "the per-turn save {} is missing",
        first.display()
    );
    let save = SaveFile::parse(&std::fs::read(&first).expect("per-turn file"))
        .expect("the per-turn save is a valid V70");
    assert_eq!(save.game.turn_counter, second_turn);
    assert_eq!(save.units.len(), app.state_ref().unit_count());
    assert!(
        save.header.save_name().starts_with("(UAT turn "),
        "the UAT save name is explicit: {:?}",
        save.header.save_name()
    );
    assert!(
        !uat_dir.join("save10.dta").exists(),
        "the per-turn file must not take slot 10"
    );
    // The ordinary autosave still owns slot 10, in its own directory.
    assert!(
        save_dir.join("save10.dta").is_file(),
        "the slot-10 autosave is untouched by the UAT files"
    );

    // The next completed round adds its file and keeps the previous one.
    app.local_end_turn();
    run_until_player_turn(&mut app, 20_000);
    let third_turn = app.state_ref().turn_counter();
    assert!(third_turn > second_turn, "the second round closed");
    let second = uat_dir.join(format!("save{third_turn}.dta"));
    assert!(
        second.is_file(),
        "the next save {} is missing",
        second.display()
    );
    assert!(
        first.is_file(),
        "the previous turn's save survives the next round"
    );

    std::fs::remove_dir_all(dir).ok();
}

/// Without the feature the hook is a no-op; with the feature but no local match
/// it writes nothing either.
#[test]
fn the_per_turn_save_requires_the_feature_and_a_local_match() {
    let dir = temp_dir("disabled");
    let uat_dir = dir.join("qa-uat").join("saves");

    let mut app = App::new(AppConfig::default().with_uat_saves_dir(&uat_dir));
    assert!(!app.autosave_every_turn());
    assert!(app.uat_autosave().is_none());

    let mut enabled = App::new(
        AppConfig::default()
            .with_autosave_every_turn(true)
            .with_uat_saves_dir(&uat_dir),
    );
    assert!(enabled.autosave_every_turn());
    assert!(
        enabled.uat_autosave().is_none(),
        "no local match: no artifact"
    );
    assert!(!uat_dir.exists(), "nothing was written");

    std::fs::remove_dir_all(dir).ok();
}

/// The panic hook writes the standard report to the game log, so a crash of the
/// windowed build leaves a readable artifact.
#[test]
fn the_panic_hook_appends_the_report_to_the_game_log() {
    let dir = temp_dir("panic");
    let log = dir.join("logs").join("maxgame.log");

    std::env::set_var("MAXBRH_LOG_FILE", &log);
    max_app::diagnostics::install_panic_hook(false);
    let panicked = std::panic::catch_unwind(|| panic!("uat hook self-test"));
    std::env::remove_var("MAXBRH_LOG_FILE");

    assert!(panicked.is_err(), "the panic must still unwind");

    let text = std::fs::read_to_string(&log).expect("the crash report is written");
    assert!(text.contains("=== maxgame panic ==="), "{text}");
    assert!(text.contains("message=uat hook self-test"), "{text}");
    assert!(text.contains("location="), "{text}");

    std::fs::remove_dir_all(dir).ok();
}
