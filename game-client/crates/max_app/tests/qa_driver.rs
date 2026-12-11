//! QA layers 2–3: tests of the script driver (`qa_run`) and golden comparison.
//!
//! Checked:
//!
//! 1. the `.qa` parser understands **all** language commands (and rejects typos);
//! 2. the `qa/scripts/sp-full.qa` script passes entirely through the same
//!    handlers as the mouse/keyboard (setup screens → match → AI turns →
//!    saving);
//! 3. a failed `assert` gives `passed = false` and a text with the line number —
//!    exactly this turns into exit 1 in `qa_run` in `ci.sh`;
//! 4. `load <V70>` raises a local match from a real game save;
//! 5. the PNG codec and the golden frame comparator work without external crates;
//! 6. `dt = 0` frames are deterministic: two identical runs produce byte-identical
//!    PNGs and the `CORNER_FLIC` portrait stays on frame 0 (`qa/runner.rs:2396`),
//!    so a `shot` does not depend on the number of frames drawn before it.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::hud;
use max_app::menu;
use max_app::qa::{
    parse_script, png, Assertion, Cmp, Command, QaConfig, QaMenuClient, QaRunner, RecordContext,
    Recorder, ScreenName, Step,
};
use max_app::setup;
use max_app::ui::{
    handle_session_input, InputEvent, Screen, SessionRequest, Transition, UiContext,
};
use max_app::{App, AppConfig, AppMode};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn has_game_data() -> bool {
    repo_root().join("origins/max-original/MAX.RES").is_file()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "max_qa_{tag}_{}_{}",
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
    QaRunner::new(QaConfig::new(out_dir).with_frame_limit(20_000)).expect("QA-драйвер стартует")
}

fn steps(source: &str) -> Vec<Step> {
    parse_script(source).expect("скрипт разбирается")
}

// ---------------------------------------------------------------------------
// 1. Parser
// ---------------------------------------------------------------------------

#[test]
fn parser_handles_every_command_of_the_language() {
    let script = "\
# все команды языка .qa
click 10 20
rclick 30 40
key ENTER
key t
type \"hello world\"
wait 5
tick 7
mem
shot frame
assert turn=1
assert team=RED
assert units>=2
assert screen=InGame
assert phase=PlayerTurn
assert notice=GREEN
assert digest=0xBEEF
assert victory
assert defeat
assert selected
save slot.mxs
load SAVE1.CAM
menu new_game
menu multiplayer
menu hot_seat
menu join
setup done
setup cancel
setup random
players 0 human
players 1 computer
players 2 none
mobilize buy 0
mobilize done
landing grid 22 22
landing done
select 404 242
select unit 0
move 468 306
move grid 24 25
move near
end_turn
build open
upgrade open
research open
help cargo
assert help=open
assert help-section=CARGO_SETUP
assert help-row>=16
assert research-menu=open
assert research-alloc attack=0
unit-menu open
unit-menu item sentry
unit-menu key 8
unit-menu close
assert unit-menu=open
assert unit-menu-item=sentry
assert unit-menu-disabled=attack
assert unit-order=sentry
exit
";

    let parsed = steps(script);

    assert_eq!(parsed.len(), 59, "все строки-команды разобраны");
    assert_eq!(parsed[0].command, Command::Click(10, 20));
    assert_eq!(parsed[1].command, Command::RightClick(30, 40));
    assert!(parsed
        .iter()
        .any(|step| step.command == Command::Assert(Assertion::Screen(ScreenName::InGame))));
    assert!(parsed.iter().any(|step| step.command == Command::MoveNear));
    assert!(parsed.iter().any(|step| step.command == Command::EndTurn));
    assert!(parsed
        .iter()
        .any(|step| step.command == Command::UnitMenu(max_app::qa::script::UnitMenuCommand::Open)));
    assert!(parsed.iter().any(|step| step.command
        == Command::UnitMenu(max_app::qa::script::UnitMenuCommand::Item(
            "sentry".to_string()
        ))));
    assert_eq!(
        parsed.last().map(|step| step.command.clone()),
        Some(Command::Exit)
    );
}

#[test]
fn parser_reports_the_line_of_a_typo() {
    let error = parse_script("click 1 2\n\nassert turn=abc\n").expect_err("опечатка");

    assert!(error.contains("строка 3"), "{error}");
}

// ---------------------------------------------------------------------------
// 2. The sp-full.qa script passes entirely
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn sp_full_script_passes_through_the_real_input_path() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("sp_full");
    let mut runner = runner(&dir);
    let report = runner.run_file(repo_root().join("qa/scripts/sp-full.qa"));

    assert!(
        report.passed,
        "sp-full.qa упал: {:?}\n{}",
        report.failures, report.log
    );
    assert!(
        report.frames > 100,
        "партия должна прокрутить кадры (ходы ИИ): {}",
        report.frames
    );

    // Frames of the key steps are in place.
    for name in [
        "main-menu",
        "options",
        "planet",
        "players",
        "game-start",
        "game-selected",
        "game-moved",
    ] {
        let path = dir.join(format!("{name}.png"));
        assert!(path.is_file(), "нет кадра {name}: {}", path.display());
    }

    // The local match save (MXLS) is written next to the frames.
    assert!(dir.join("sp-full.mxs").is_file(), "save sp-full.mxs");

    // The state is really played: three turns and the AI turns are behind.
    assert!(
        runner.app().state_ref().turn_counter() >= 3,
        "turn_counter={}",
        runner.app().state_ref().turn_counter()
    );

    // log.txt is written and contains the result.
    let log = report.write_log(&dir).expect("лог записан");
    let text = std::fs::read_to_string(log).expect("лог читается");
    assert!(text.contains("RESULT: PASS"), "{text}");

    std::fs::remove_dir_all(dir).ok();
}

/// The full `CargoMenu` (P7) passes the real input path: the full purchase
/// list, the cargo slider, the upgrade mode, filters, an upgrade, `Done`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn cargo_full_script_passes_through_the_real_input_path() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("cargo_full");
    let mut runner = runner(&dir);
    let report = runner.run_file(repo_root().join("qa/scripts/cargo-full.qa"));

    assert!(
        report.passed,
        "cargo-full.qa упал: {:?}\n{}",
        report.failures, report.log
    );

    for name in [
        "cargo-buy",
        "cargo-description",
        "cargo-upgrade",
        "cargo-upgraded",
    ] {
        let path = dir.join(format!("{name}.png"));
        assert!(path.is_file(), "нет кадра {name}: {}", path.display());
    }

    // The match started after Done; the CargoMenu purchases were paid from the
    // starting deposit, and the unspent remainder burned at landing.
    assert!(runner.app().state_ref().turn_counter() >= 1);
    assert_eq!(
        runner.app().state_ref().team_units()[max_core::team::TeamId::RED.0 as usize].gold,
        0,
        "the starting deposit must not survive landing"
    );

    std::fs::remove_dir_all(dir).ok();
}

/// The player's end-to-end mouse path (TC-0601/0603/0604): the camera on the base,
/// selecting an own unit with a click, an RMB order with a preview, `End Turn`
/// and the actual movement of the unit to a new cell.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn move_input_script_passes_through_the_real_input_path() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("move_input");
    let mut runner = runner(&dir);
    let report = runner.run_file(repo_root().join("qa/scripts/move-input.qa"));

    assert!(
        report.passed,
        "move-input.qa упал: {:?}\n{}",
        report.failures, report.log
    );

    for name in [
        "game-start",
        "game-selected",
        "move-preview",
        "game-turn2",
        "game-after",
    ] {
        let path = dir.join(format!("{name}.png"));
        assert!(path.is_file(), "нет кадра {name}: {}", path.display());
    }

    // The Surveyor is landed at (23,21); after RMB and End Turn it is at (24,21) —
    // the order is really executed by the simulation, not just written to the log.
    let surveyor = runner
        .app()
        .state_ref()
        .unit_list(max_core::unit::UnitListKind::MobileLandSea)
        .iter()
        .filter_map(|id| runner.app().state_ref().unit(*id))
        .find(|unit| {
            unit.team == max_core::team::TeamId::RED
                && unit.unit_type == max_core::enums::UnitType::Surveyor
        })
        .expect("Surveyor в партии");

    assert_eq!(
        (surveyor.grid.x, surveyor.grid.y),
        (24, 21),
        "юнит должен стоять в соседней клетке после End Turn'а"
    );

    std::fs::remove_dir_all(dir).ok();
}

/// D2 (Stage D): `dt = 0` frames are deterministic.
///
/// The QA driver runs the frame with `local_update(0.0)` and `prepare` with
/// `update_portrait(0.0)` (`qa/runner.rs:2396`), so a `shot` is a pure function of
/// the simulation state and of the scenario steps: no wall clock, no elapsed
/// frame count. This test pins both properties:
///
/// * two independent runs of the same script produce **byte-identical** PNGs;
/// * the `CORNER_FLIC` portrait stays on frame 0 after 60 game frames — the shot
///   does not depend on how many frames were drawn before it.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn dt_zero_frames_are_byte_identical_across_runs() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    // Menu → match with a selected Surveyor (its `SURVEYOR.FLC` portrait is the
    // animated corner frame), then 60 game frames at `dt = 0`.
    let script = "\
menu new_game
setup done
setup done
players 0 human
players 1 computer
players 2 none
players 3 none
setup done
mobilize done
key ENTER
assert screen=InGame
click 468 178
assert selected
tick 60
shot after-60
";

    let dir_a = temp_dir("dt_zero_a");
    let dir_b = temp_dir("dt_zero_b");

    let mut first = runner(&dir_a);
    let report_a = first.run(&steps(script), "dt-zero-a");
    assert!(
        report_a.passed,
        "dt = 0 прогон A упал: {:?}\n{}",
        report_a.failures, report_a.log
    );

    let portrait = first
        .app()
        .portrait()
        .expect("портрет выделенного Surveyor загружен");
    assert_eq!(
        portrait.frame_index(),
        0,
        "dt = 0 не двигает кадр портрета (qa/runner.rs:2396)"
    );
    assert_eq!(
        portrait.elapsed(),
        0.0,
        "dt = 0 не накапливает время анимации"
    );

    let mut second = runner(&dir_b);
    let report_b = second.run(&steps(script), "dt-zero-b");
    assert!(
        report_b.passed,
        "dt = 0 прогон B упал: {:?}\n{}",
        report_b.failures, report_b.log
    );

    let path_a = dir_a.join("after-60.png");
    let path_b = dir_b.join("after-60.png");
    let frame_a = std::fs::read(&path_a).expect("кадр прогона A");
    let frame_b = std::fs::read(&path_b).expect("кадр прогона B");

    assert!(!frame_a.is_empty(), "кадр {} пуст", path_a.display());
    assert_eq!(
        frame_a, frame_b,
        "dt = 0: два одинаковых прогона обязаны дать побайтово одинаковый кадр"
    );

    std::fs::remove_dir_all(dir_a).ok();
    std::fs::remove_dir_all(dir_b).ok();
}

/// P7: ResearchMenu + four Help screens (`research-help.qa`) — opening/// with the `?`/`Help` buttons, scrolling, `Done`; the center allocation changes
/// the allocation and the topic speed on the tick.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn research_help_script_passes_through_the_real_input_path() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("research_help");
    let mut runner = runner(&dir);
    let report = runner.run_file(repo_root().join("qa/scripts/research-help.qa"));

    assert!(
        report.passed,
        "research-help.qa упал: {:?}\n{}",
        report.failures, report.log
    );

    for name in [
        "help-options",
        "help-planet",
        "help-newgame",
        "help-cargo",
        "help-research",
        "research-menu",
        "research-plan",
        "help-game",
        "help-game-keys",
    ] {
        let path = dir.join(format!("{name}.png"));
        assert!(path.is_file(), "нет кадра {name}: {}", path.display());
    }

    // The centers were redistributed from Attack to Shots, and over 16 turns the tick raised
    // the Shots level (Attack remained 0) — the screen really affects
    // `finish_turn`.
    let team = runner.app().player_team();
    let topics = &runner.app().state_ref().teams()[team.0 as usize].research_topics;
    assert_eq!(
        topics[max_core::enums::ResearchTopic::Attack as usize].research_level,
        0
    );
    assert!(topics[max_core::enums::ResearchTopic::Shots as usize].research_level >= 1);

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// 3. A failed assert is a run failure (in the CLI → exit 1)
// ---------------------------------------------------------------------------
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn failing_assert_fails_the_run_and_names_the_line() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("assert_fail");
    let mut runner = runner(&dir);

    // The start screen — MainMenu: the InGame check must fail.
    let report = runner.run(
        &steps("assert screen=InGame\nassert screen=MainMenu\n"),
        "inline",
    );

    assert!(!report.passed, "падение ассерта — не PASS");
    assert_eq!(report.failures.len(), 1);
    assert!(
        report.failures[0].starts_with("строка 1:"),
        "{:?}",
        report.failures
    );
    assert!(
        report.failures[0].contains("assert screen=InGame"),
        "{:?}",
        report.failures
    );
    assert!(report.log.contains("FAIL"), "{}", report.log);
    // After the failure the steps are not executed: there is no second assert in the log.
    assert!(!report.log.contains("screen=MainMenu:"), "{}", report.log);

    std::fs::remove_dir_all(dir).ok();
}

/// The scenario frame budget is a hard fuse: a runaway script stops with a
/// failure instead of running to the per-`wait` limit on every step.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn frame_budget_aborts_a_runaway_scenario() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("frame_budget");
    let mut runner = QaRunner::new(
        QaConfig::new(&dir)
            .with_frame_limit(20_000)
            .with_max_frames(10),
    )
    .expect("QA-драйвер стартует");

    let report = runner.run(&steps("tick 100\ntick 100\n"), "frame budget");

    assert!(
        !report.passed,
        "a scenario over its frame budget is not PASS"
    );
    assert_eq!(report.frames, 11, "the fuse fires on the 11th frame");
    let failure = report.failures.join(" ");
    assert!(failure.contains("frame budget exceeded"), "{failure:?}");
    assert!(failure.contains("11 > 10"), "{failure:?}");
    // The next step is not executed after the fuse.
    assert!(!report.log.contains("[002]"), "{}", report.log);

    std::fs::remove_dir_all(dir).ok();
}

/// Regression after "split the QA runner": `Assertion::Phase` has a handler in
/// the group-A module but was lost from the routing list, so `check` answered
/// `unhandled assertion` before the handler ran (the `ai-turn.qa` step
/// `assert phase=ai` stopped the script). The assertion must reach its handler
/// and report the compared value.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn phase_assertion_reaches_its_handler() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("phase_route");
    let mut runner = runner(&dir);

    // MainMenu has no match phase, so the assertion must fail on the compared
    // value, not on the routing.
    let report = runner.run(&steps("assert phase=player\n"), "phase route");

    assert!(!report.passed, "MainMenu cannot be a player turn");
    let failure = report.failures.join(" ");
    assert!(
        !failure.contains("unhandled assertion"),
        "Assertion::Phase must be routed to check_group_a: {failure:?}"
    );
    assert!(
        failure.contains("phase="),
        "the phase handler must report the compared phase: {failure:?}"
    );

    std::fs::remove_dir_all(dir).ok();
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn unknown_command_is_a_script_error_not_a_panic() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("bad_command");
    let script = dir.join("bogus.qa");
    std::fs::write(&script, "bogus\n").expect("скрипт записан");

    let mut runner = runner(&dir);
    let report = runner.run_file(&script);

    assert!(!report.passed);
    assert!(
        report.failures[0].contains("bogus"),
        "{:?}",
        report.failures
    );
    assert!(report.log.contains("bogus"), "{}", report.log);

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// 4. load V70 → local match
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn v70_save_is_loaded_by_the_script_command() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        repo_root().join("origins/max-original/SAVE1.CAM").is_file(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!repo_root().join("origins/max-original/SAVE1.CAM").is_file())
        )
    );

    let dir = temp_dir("load_v70");
    let mut runner = runner(&dir);
    let report = runner.run(
        &steps(
            "load SAVE1.CAM\nassert screen=InGame\nassert units>=1\ntick 5\nassert turn>=1\nsave loaded.mxs\n",
        ),
        "load",
    );

    assert!(report.passed, "{:?}\n{}", report.failures, report.log);
    assert!(dir.join("loaded.mxs").is_file(), "save после load");
    assert!(runner.app().local_active(), "локальная партия поднялась");

    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------------------
// 5. PNG and golden comparison
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn golden_pngs_roundtrip_and_compare_without_drift() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("golden_png");
    let mut runner = runner(&dir);

    let report = runner.run(&steps("shot menu\nshot menu\n"), "shot");
    assert!(report.passed, "{:?}", report.failures);

    let shot = dir.join("menu.png");
    let image = png::read(&shot).expect("кадр читается");

    assert_eq!((image.width, image.height), (640, 480));
    assert!(std::fs::metadata(&shot).expect("метаданные").len() < 300_000);

    // Repeated encode → decode does not change the pixels.
    let again = png::decode(&png::encode(&image)).expect("round trip");
    assert_eq!(pixel_hash(&again), pixel_hash(&image));

    let diff = png::compare(&image, &again, 30).expect("сверка");
    assert_eq!(diff.changed, 0);
    assert_eq!(diff.changed_ratio(), 0.0);

    std::fs::remove_dir_all(dir).ok();
}

fn pixel_hash(image: &png::Image) -> u32 {
    png::crc32(&image.rgb)
}

// ---------------------------------------------------------------------------
// 6. Layer 2.5: manual game recording → .qa → qa_run to the same state
// ---------------------------------------------------------------------------

fn click_rect(rect: max_render::buffer::PixelRect) -> InputEvent {
    InputEvent::MouseClick(rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

/// Runs the same player path as `QaRunner`, but with a manual `InputEvent` stream
/// that simultaneously goes into the [`Recorder`].
struct ManualPlay {
    app: App,
    ctx: UiContext,
    screen: Screen,
    recorder: Recorder,
}

impl ManualPlay {
    fn new(out_dir: &Path) -> Self {
        let config = AppConfig::default()
            .with_data_dir(repo_root().join("origins/max-original"))
            .with_assets_dir(repo_root().join("tests/fixtures/assets"))
            .with_mode(AppMode::Ui);
        let mut app = App::new(config);
        app.init_assets().expect("ассеты для ручной игры");

        let mut ctx = UiContext::new(Box::new(QaMenuClient), 640, 480);
        ctx.player_name = "Commander".to_string();
        ctx.preferences.player_name = "Commander".to_string();
        ctx.world_dir = repo_root().join("origins/max-original");

        let recorder = Recorder::new(out_dir.join("recorded.qa"))
            .expect("файл записи")
            .with_pause_cap(40_000);

        Self {
            app,
            ctx,
            screen: Screen::MainMenu,
            recorder,
        }
    }

    fn context(&self) -> RecordContext {
        RecordContext {
            in_session: matches!(self.screen, Screen::InSession { .. }),
            text_open: self.app.hud().chat.is_active(),
        }
    }

    /// Exactly `main.rs`: recording → screen/HUD → transition.
    ///
    /// A `MouseClick` is the SDL press; the driver has no separate release event, so a
    /// complete click is played as press + release (like `qa_run`'s `click`, which is
    /// a full GNW click too). The GNW buttons act on the release over the pressed
    /// button, so the recorded `.qa` replay and this manual stream stay equivalent.
    fn send(&mut self, event: InputEvent) {
        self.recorder.record(event, self.context());

        match event {
            InputEvent::MouseMove(x, y) => self.app.track_button_pointer(x, y),
            InputEvent::MouseClick(x, y) => self.app.note_button_press(x, y),
            InputEvent::MouseRelease(x, y) => self.app.release_button_press_at(x, y),
            _ => {}
        }

        let screen_before = std::mem::discriminant(&self.screen);
        self.dispatch(event);

        let changed = std::mem::discriminant(&self.screen) != screen_before;
        if changed {
            self.app.clear_button_press();
        }

        if let InputEvent::MouseClick(x, y) = event {
            self.app.release_button_press_at(x, y);
            self.dispatch(InputEvent::MouseRelease(x, y));
        }

        if std::mem::discriminant(&self.screen) != screen_before {
            self.app.clear_button_press();
        }
    }

    fn dispatch(&mut self, event: InputEvent) {
        if matches!(self.screen, Screen::InSession { .. }) {
            match handle_session_input(&mut self.app, event) {
                Transition::None => {}
                Transition::LeaveSession => {
                    self.screen = Screen::MainMenu;
                    self.app.leave_local_game();
                }
                Transition::Quit => {}
                Transition::ApplyPreferences(preferences) => {
                    self.app.set_preferences(*preferences);
                }
                Transition::StartLocal(_)
                | Transition::LoadSave { .. }
                | Transition::StartSession(_)
                | Transition::StartMission(_)
                | Transition::StoryFinished => {
                    panic!("ввод в сессии не меняет режим")
                }
                // The video rows belong to the `Setup` dialog of the main menu.
                Transition::SetVideo(_) => {}
                // The GPU adapter row is a `Setup` row of the main menu too.
                Transition::SetGpuAdapter(_) => {}
            }

            return;
        }

        match self.screen.handle_input(&mut self.ctx, event) {
            Transition::None => {}
            Transition::StartLocal(setup) => {
                self.app.start_local_game(&setup).expect("локальная партия");
                self.screen = Screen::InSession {
                    request: SessionRequest {
                        game_id: "local".to_string(),
                        password: None,
                        endpoint: None,
                    },
                };
                self.ctx.status = String::new();
            }
            Transition::LeaveSession => {
                self.screen = Screen::MainMenu;
                self.app.leave_local_game();
            }
            Transition::Quit => {}
            Transition::ApplyPreferences(preferences) => {
                self.app.set_preferences(*preferences);
                self.ctx.preferences = self.app.preferences().clone();
            }
            Transition::StartMission(_) => {
                panic!("миссии в тесте записи не стартуют")
            }
            Transition::LoadSave { .. } => {
                panic!("Load Hot Seat Game в тесте записи не открывается")
            }
            Transition::StoryFinished => {
                panic!("стори-экраны в тесте записи не открываются")
            }
            Transition::StartSession(_) => panic!("сеть в тесте записи не поднимается"),
            // Presentation only: the recorder has no window, the choice lives in
            // the UI context (`ctx.video`).
            Transition::SetVideo(video) => self.ctx.video = video,
            // The GPU adapter is recorded in the context as well (`ctx.gpu_adapter`).
            Transition::SetGpuAdapter(adapter) => self.ctx.gpu_adapter = adapter,
        }
    }

    /// A game loop frame and the recorder counter (`main.rs`).
    fn frame(&mut self) {
        self.recorder.begin_frame();

        if matches!(self.screen, Screen::InSession { .. }) && self.app.local_active() {
            let update = self.app.local_update(0.0);

            if update.finished || self.app.local().is_some_and(|local| local.finished()) {
                self.screen = Screen::GameOver;
            }
        }

        if let Screen::LocalSetup(form) = &mut self.screen {
            let palette = self
                .app
                .assets()
                .and_then(|assets| assets.menu.as_ref())
                .map(|menu| menu.palette);
            form.ensure_minimaps(palette.as_ref());
        }
    }

    fn ready(&self) -> bool {
        match self.app.local() {
            None => true,
            Some(local) => local.finished() || local.notice.is_some() || !local.input_blocked(),
        }
    }

    /// `wait` in the `.qa` language: we run frames until the game is ready for input.
    fn wait_ready(&mut self) {
        while !self.ready() {
            self.frame();
        }
    }
}

fn visible_point(app: &App, grid: Point) -> Option<(i32, i32)> {
    let (x, y) = hud::tile_center(&app.map_viewport(), grid);
    let (x, y) = (
        x + max_render::layout::MAIN_MAP.ulx,
        y + max_render::layout::MAIN_MAP.uly,
    );

    max_render::layout::MAIN_MAP
        .contains(x, y)
        .then_some((x, y))
}

/// A player unit visible with the current camera (we do not move the camera, otherwise
/// the recorded click would not match the replay).
fn visible_player_unit(app: &App) -> Option<((i32, i32), Point)> {
    let team = app.player_team();

    app.state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .filter(|unit| unit.team == team)
        .find_map(|unit| visible_point(app, unit.grid).map(|point| (point, unit.grid)))
}

/// A free adjacent cell visible in the current camera (the `move near` port).
fn visible_neighbor(app: &App, grid: Point) -> Option<(i32, i32)> {
    for (dx, dy) in [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ] {
        let target = Point::new(grid.x + dx, grid.y + dy);

        if target.x < 0 || target.y < 0 || target.x >= MAP_WIDTH || target.y >= MAP_HEIGHT {
            continue;
        }
        if !app.state_ref().units_at(target).is_empty() {
            continue;
        }
        if let Some(point) = visible_point(app, target) {
            return Some(point);
        }
    }

    None
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn recorded_manual_session_round_trips_through_qa_run() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("record_roundtrip");
    let mut play = ManualPlay::new(&dir);

    // --- Main menu → New Game submenu → Custom → Options/Planet/Players ---
    play.send(click_rect(menu::MAIN_MENU_BUTTONS[0].rect));
    assert!(matches!(&play.screen, Screen::NewGameMenu { .. }));

    let custom = max_app::newgame::new_game_rect(max_app::newgame::NewGameAction::Custom)
        .expect("Custom Game");
    play.send(click_rect(custom));
    assert!(matches!(&play.screen, Screen::LocalSetup(_)));

    // Options: No Limit + Turn Based (the same points as in sp-full.qa), Done.
    play.send(InputEvent::MouseClick(240, 110));
    play.send(InputEvent::MouseClick(500, 100));
    play.send(InputEvent::MouseClick(516, 440));
    assert!(matches!(&play.screen, Screen::LocalSetup(_)));

    // Planet: Done.
    play.send(InputEvent::MouseClick(516, 440));
    assert!(matches!(&play.screen, Screen::LocalSetup(_)));

    // Players: RED — human, GREEN — computer, Done → mobilization.
    play.send(click_rect(setup::player_type_button_rect(0, 0)));
    play.send(click_rect(setup::player_type_button_rect(1, 1)));
    play.send(InputEvent::MouseClick(516, 440));
    assert!(
        matches!(&play.screen, Screen::PreGame(_)),
        "Done на Players открывает фазу мобилизации: {:?}",
        play.ctx.status
    );

    // Mobilization: `Done` (`BLDONE_U` 54×23 at 447,452).
    play.send(InputEvent::MouseClick(447 + 27, 452 + 11));
    assert!(
        matches!(&play.screen, Screen::PreGame(_)),
        "после мобилизации — выбор точки высадки"
    );

    // Point selection: cell 22,22 (Snowcrab land) and `Done` (514,438,109,40).
    play.send(InputEvent::MouseClick(180 + 22 * 4 + 2, 18 + 22 * 4 + 2));
    play.send(InputEvent::MouseClick(568, 458));
    assert!(
        matches!(&play.screen, Screen::InSession { .. }),
        "Done на высадке должен начать партию: {:?}",
        play.ctx.status
    );

    play.wait_ready();

    // --- Match: select → move → end_turn -----------------------------------
    let ((select_x, select_y), grid) =
        visible_player_unit(&play.app).expect("в стартовой камере есть юнит RED");
    play.send(InputEvent::MouseClick(select_x, select_y));
    assert!(
        play.app.hud().selected.is_some(),
        "клик должен выделить юнита"
    );

    // Oracle `game_manager.cpp:6685-6745`: LMB is the order button.
    if let Some((move_x, move_y)) = visible_neighbor(&play.app, grid) {
        play.send(InputEvent::MouseClick(move_x, move_y));
    }

    // The right button is exercised too: on the selected unit it opens the
    // `UnitStats_Menu` context window (`game_manager.cpp:6747-6753`). The window
    // is UI-only and does not change the simulation, so the replay stays
    // byte-identical; `Esc` closes it like a player would before End Turn.
    play.send(InputEvent::RightClick(select_x, select_y));
    assert!(
        play.app.unit_stats().is_some(),
        "RMB on the selected unit opens the statistics window"
    );
    play.send(InputEvent::Key(max_app::ui::Key::Escape));
    assert!(
        play.app.unit_stats().is_none(),
        "Esc closes the statistics window"
    );

    play.send(click_rect(max_render::layout::END_TURN_BUTTON));
    // AI turn: exactly the frames that the replay will run with the wait command.
    play.wait_ready();

    let recorded_digest = play.app.digest();
    let record_path = play
        .recorder
        .finish()
        .expect("финализация записи")
        .expect("путь записи");

    let script = std::fs::read_to_string(&record_path).expect("запись читается");
    let parsed = parse_script(&script).expect("записанный скрипт разбирается");

    assert!(
        parsed.len() >= 9,
        "слишком короткий сценарий ({} шагов):\n{script}",
        parsed.len()
    );
    assert!(
        parsed
            .iter()
            .any(|step| matches!(step.command, Command::Click(..))),
        "{script}"
    );
    assert!(
        parsed
            .iter()
            .any(|step| matches!(step.command, Command::RightClick(..))),
        "{script}"
    );
    assert!(
        parsed
            .iter()
            .any(|step| matches!(step.command, Command::Wait(_))),
        "в записи должен быть wait хода ИИ:\n{script}"
    );

    // --- Replay with the same qa_run harness -------------------------------------
    let replay_dir = temp_dir("record_replay");
    let mut runner =
        QaRunner::new(QaConfig::new(&replay_dir).with_frame_limit(40_000)).expect("qa_run");

    let report = runner.run_file(&record_path);

    assert!(
        report.passed,
        "записанный скрипт упал: {:?}\n{}",
        report.failures, report.log
    );
    assert!(
        matches!(runner.screen(), Screen::InSession { .. }),
        "реплей должен остаться в партии"
    );
    assert_eq!(
        runner.app().digest(),
        recorded_digest,
        "реплей записанного сценария должен прийти в то же состояние:\n{script}"
    );

    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_dir_all(replay_dir).ok();
}

// ---------------------------------------------------------------------------
// 7. P4: soak/edge scenarios and the `mem` command
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn mem_command_writes_rss_to_the_log() {
    if original_data::original_data_missing() {
        return;
    }
    let dir = temp_dir("mem");
    let mut runner = runner(&dir);

    let report = runner.run(&steps("mem\nassert screen=MainMenu\nmem\n"), "mem");

    assert!(report.passed, "{:?}\n{}", report.failures, report.log);
    assert!(report.log.contains("# mem start:"), "{}", report.log);
    assert!(report.log.contains("# mem end:"), "{}", report.log);
    assert!(report.log.contains("mem -> ok (rss="), "{}", report.log);

    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn soak_script_is_100_turns_with_periodic_checks() {
    let text = std::fs::read_to_string(repo_root().join("qa/scripts/soak-100.qa"))
        .expect("soak-100.qa читается");
    let parsed = parse_script(&text).expect("soak-100.qa разбирается");

    let end_turns = parsed
        .iter()
        .filter(|step| step.command == Command::EndTurn)
        .count();
    let shots = parsed
        .iter()
        .filter(|step| matches!(step.command, Command::Shot(_)))
        .count();

    assert_eq!(end_turns, 100, "soak обязан закрыть 100 ходов");
    assert!(shots >= 5, "кадры каждые 20 ходов: {shots}");
    assert!(
        parsed.iter().any(|step| step.command == Command::Mem),
        "память должна попадать в лог"
    );
    assert!(
        parsed
            .iter()
            .any(|step| step.command == Command::Assert(Assertion::Turn(Cmp::Eq, 101))),
        "финальный assert turn=101"
    );
    assert!(
        parsed
            .iter()
            .any(|step| step.command == Command::SaveV70("soak-turn100.dta".to_string())),
        "P3-сейв на 100-м ходу"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn edge_cases_script_passes_click_spam_and_unicode() {
    if original_data::original_data_missing() {
        return;
    }
    assert!(
        has_game_data(),
        concat!(
            "required test fixture is missing: ",
            stringify!(!has_game_data())
        )
    );

    let dir = temp_dir("edge_cases");
    let mut runner = runner(&dir);
    let report = runner.run_file(repo_root().join("qa/scripts/edge-cases.qa"));

    assert!(
        report.passed,
        "edge-cases.qa упал: {:?}\n{}",
        report.failures, report.log
    );
    assert!(report.frames > 0, "партия прокручивала кадры");
    assert!(
        runner.app().state_ref().turn_counter() >= 2,
        "второй старт доигран до хода 2: turn={}",
        runner.app().state_ref().turn_counter()
    );

    for name in [
        "edge-menu-spam",
        "edge-game-spam",
        "edge-unicode-chat",
        "edge-unicode-name",
        "edge-repeat-start",
        "edge-second-game",
    ] {
        let path = dir.join(format!("{name}.png"));
        assert!(path.is_file(), "нет кадра {name}: {}", path.display());
    }

    std::fs::remove_dir_all(dir).ok();
}
