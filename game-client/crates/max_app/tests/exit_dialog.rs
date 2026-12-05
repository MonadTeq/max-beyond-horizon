//! Match-exit confirmation on `Esc` — owner specification (2026-12-01).
//!
//! Oracle: `origins/max-cpp-port/src/game_manager.cpp:5455-5480` — the
//! `GNW_KB_KEY_ESCAPE` handler closes the site selection, the command popup and
//! the message box first, then asks `OKCancelMenu_Menu(_(d2f1))`; only a **true**
//! result leaves the match (`GameManager_GameState = GAME_STATE_3_MAIN_MENU`).
//!
//! Owner specification of the port's window:
//!
//! * the caption is the English text
//!   "Are you sure you want to exit to the main menu?";
//! * two buttons, `Ok` and `Cancel`, **default = Cancel** — `Enter` behaves as
//!   `Cancel`;
//! * `Cancel` returns to the match, `Ok` leaves to the main menu;
//! * the window is a game-style GNW dialog (`HELPFRAM` + `XFRCAN`/`HELPOK`).
//!
//! These scenarios drive the real input path (`handle_session_input`) of a local
//! Turn Based match, so they cover the key handling, the modal state, the drawn
//! frame and the pause of the simulation together.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::local::{LocalPhase, LocalSetup};
use max_app::ui::Transition;
use max_app::{handle_session_input, App, AppConfig, InputEvent};
use max_core::enums::PlayMode;
use max_core::team::TeamKind;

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
        eprintln!("exit_dialog: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("ассеты игры");

    Some(app)
}

/// A local Turn Based match — the same interactive loop as in the window.
fn local_game_app() -> Option<App> {
    let mut app = app_with_assets()?;
    let mut setup = LocalSetup::default();
    setup.world = 0;
    setup.timer = 0;
    setup.play_mode = PlayMode::TurnBased;
    setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];
    app.start_local_game(&setup).expect("локальная партия");

    Some(app)
}

fn with_big_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(body)
        .expect("test thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
}

/// Sends a full press+release click (the live GNW sequence) and returns the
/// transition of the release — where the dialog acts.
fn click(app: &mut App, x: i32, y: i32) -> Transition {
    let press = handle_session_input(app, InputEvent::MouseClick(x, y));
    assert_eq!(press, Transition::None, "a press only arms the button");

    handle_session_input(app, InputEvent::MouseRelease(x, y))
}

fn center(rect: max_render::PixelRect) -> (i32, i32) {
    (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

fn press_escape(app: &mut App) -> Transition {
    handle_session_input(app, InputEvent::Key(max_app::ui::Key::Escape))
}

/// `Esc` in a match opens the dialog with the owner's caption, and the window
/// pauses the match.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn escape_opens_the_exit_confirmation_and_pauses_the_match() {
    if original_data::original_data_missing() {
        return;
    }
    with_big_stack(|| {
        let mut app = local_game_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(local_game_app())
        ));

        assert_eq!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn)
        );
        assert!(
            app.exit_dialog().is_none(),
            "the match starts without the exit window"
        );
        let before = app.state_ref().snapshot_bytes();

        let transition = press_escape(&mut app);

        assert_eq!(transition, Transition::None, "Esc does not leave by itself");
        let dialog = app.exit_dialog().expect("Esc opens the exit confirmation");
        assert_eq!(
            dialog.text(),
            "Are you sure you want to exit to the main menu?",
            "the owner's caption is shown"
        );
        assert_eq!(
            dialog.ok_rect().width,
            65,
            "the OK button is the HELPOK picture"
        );
        assert_eq!(
            dialog.cancel_rect().width,
            64,
            "the Cancel button is the XFRCAN picture"
        );
        assert!(
            app.local().is_some_and(|local| local.paused),
            "the match is paused while the window is open (OKCancelMenu blocks the loop)"
        );

        // The simulation stands still: a frame does not tick the match.
        app.local_update(1.0 / 60.0);
        assert_eq!(
            app.state_ref().snapshot_bytes(),
            before,
            "no tick may run behind the modal window"
        );

        // The window is drawn over the game: the caption is drawn in white
        // (`GNW_TEXT_OUTLINE | 0xFF`).
        let (frame, _) = app.render_frame_with_stats();
        let text_pixels = frame
            .pixels()
            .chunks_exact(4)
            .filter(|pixel| pixel[..3] == [255, 255, 255])
            .count();

        assert!(
            text_pixels > 0,
            "the dialog text is drawn in white over the popup"
        );
    });
}

/// `Enter` is the **default** button — `Cancel`: the window closes and the match
/// continues (the same state, the same turn).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn enter_cancels_and_returns_to_the_match() {
    if original_data::original_data_missing() {
        return;
    }
    with_big_stack(|| {
        let mut app = local_game_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(local_game_app())
        ));

        let turn = app.state_ref().turn_counter();
        let before = app.state_ref().snapshot_bytes();

        assert_eq!(press_escape(&mut app), Transition::None);
        assert!(app.exit_dialog().is_some());

        let transition = handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Enter));

        assert_eq!(
            transition,
            Transition::None,
            "Enter is Cancel: it must not leave the match"
        );
        assert!(
            app.exit_dialog().is_none(),
            "Enter closes the window (the default button is Cancel)"
        );
        assert!(!app.local().is_some_and(|local| local.paused), "unpaused");
        assert_eq!(app.state_ref().turn_counter(), turn, "the same round");
        assert_eq!(
            app.state_ref().snapshot_bytes(),
            before,
            "Cancel does not touch the simulation"
        );

        // The match is live again: a frame ticks it.
        app.local_update(1.0 / 60.0);
        assert_ne!(
            app.state_ref().snapshot_bytes(),
            before,
            "after Cancel the match ticks again"
        );
    });
}

/// `Esc` and a click on `Cancel` both return to the match.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn escape_and_the_cancel_button_close_the_window() {
    if original_data::original_data_missing() {
        return;
    }
    with_big_stack(|| {
        let mut app = local_game_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(local_game_app())
        ));

        // Esc in the dialog.
        assert_eq!(press_escape(&mut app), Transition::None);
        let cancel = app.exit_dialog().expect("dialog").cancel_rect();
        assert_eq!(
            handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Escape)),
            Transition::None
        );
        assert!(app.exit_dialog().is_none(), "Esc cancels the exit window");

        // A click on Cancel.
        assert_eq!(press_escape(&mut app), Transition::None);
        let cancel_center = center(cancel);
        assert_eq!(
            click(&mut app, cancel_center.0, cancel_center.1),
            Transition::None
        );
        assert!(
            app.exit_dialog().is_none(),
            "the Cancel button returns to the match"
        );
        assert_eq!(
            app.local().map(|local| local.phase),
            Some(LocalPhase::PlayerTurn)
        );
    });
}

/// `Ok` leaves the match: the transition asks the driver for the main menu.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn ok_leaves_the_match_to_the_main_menu() {
    if original_data::original_data_missing() {
        return;
    }
    with_big_stack(|| {
        let mut app = local_game_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(local_game_app())
        ));

        assert_eq!(press_escape(&mut app), Transition::None);
        let ok = app.exit_dialog().expect("dialog").ok_rect();
        let ok_center = center(ok);

        let transition = click(&mut app, ok_center.0, ok_center.1);

        assert_eq!(
            transition,
            Transition::LeaveSession,
            "Ok leaves the match for the main menu"
        );
        assert!(
            app.exit_dialog().is_none(),
            "the window is gone once the decision is made"
        );
    });
}

/// A click outside the two buttons does nothing: the window stays open and the
/// match stays paused (a modal GNW window swallows the click).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_click_outside_the_buttons_keeps_the_window_open() {
    if original_data::original_data_missing() {
        return;
    }
    with_big_stack(|| {
        let mut app = local_game_app().expect(concat!(
            "test fixture is missing: ",
            stringify!(local_game_app())
        ));

        assert_eq!(press_escape(&mut app), Transition::None);
        let window = app.exit_dialog().expect("dialog").window_rect();

        // A map click far away from the popup.
        let transition = click(&mut app, window.ulx - 40, window.uly - 40);

        assert_eq!(transition, Transition::None);
        assert!(
            app.exit_dialog().is_some(),
            "an outside click must not close the confirmation"
        );
        assert!(app.local().is_some_and(|local| local.paused));
    });
}
