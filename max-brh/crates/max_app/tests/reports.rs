//! The `Reports` panel button and the `ReportMenu` screen (`reportmenu.cpp`).
//!
//! Oracle: `GameManager_MenuClickReportButton` (`game_manager.cpp:3792-3798`) —
//! `ReportMenu_Menu()` over the disabled main menu: the `REP_FRME` window with the
//! unit statistics (`Units`), the losses by type (`Casualties`) and the team score
//! with its 50-turn graph (`Score`). The GNW buttons act on the **release** over the
//! pressed button (`button.c:670-760`); the `Units` rows are selected on the press
//! (`reportmenu.cpp:425-443`).

use std::path::{Path, PathBuf};

use max_app::local::LocalSetup;
use max_app::reports::{ReportTab, DONE, TAB_CASUALTIES, TAB_SCORE, TAB_UNITS};
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig};
use max_core::team::TeamKind;
use max_render::layout;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn fixture_app() -> Option<App> {
    let root = repo_path("max-original");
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

/// A press over the button must not act; the release over it opens the screen.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn the_reports_button_opens_the_reports_screen_on_release() {
    let Some(mut app) = fixture_app() else {
        eprintln!("test fixture is missing: max-original/MAX.RES");

        return;
    };

    assert!(app.reports().is_none());
    let (x, y) = center(layout::REPORTS_BUTTON);

    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert!(
        app.reports().is_none(),
        "the GNW press only arms the REPT_ON picture"
    );

    // Dragging the pointer off the held button and releasing there gives no action.
    handle_session_input(&mut app, InputEvent::MouseMove(layout::MAIN_MAP.ulx + 10, layout::MAIN_MAP.uly + 10));
    handle_session_input(&mut app, InputEvent::MouseRelease(layout::MAIN_MAP.ulx + 10, layout::MAIN_MAP.uly + 10));
    assert!(app.reports().is_none(), "a release off the button does nothing");

    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    handle_session_input(&mut app, InputEvent::MouseRelease(x, y));
    assert!(app.reports().is_some(), "the release over Reports opens it");

    let report = app.reports().expect("reports");
    assert_eq!(report.tab, ReportTab::Units, "the default tab is Units");
    assert!(
        !report.unit_rows.is_empty(),
        "the Units report lists the own units"
    );

    // The full-screen `REP_FRME` replaces the game frame.
    let frame = app.render_frame();
    let content = max_app::reports::CONTENT;
    let mut filled = 0;

    for y in content.uly..content.lry() {
        for x in content.ulx..content.lrx() {
            if frame.get(x, y).is_some_and(|pixel| pixel.r != 0 || pixel.g != 0 || pixel.b != 0) {
                filled += 1;
            }
        }
    }

    assert!(filled > 1000, "the report area is drawn, not black");
}

/// Tabs/filters/`Done` are GNW buttons: the action runs on the release.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn report_tabs_and_done_act_on_the_release() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);
    assert!(app.reports().is_some());

    // Press on the Score tab: no switch yet.
    let (x, y) = center(TAB_SCORE);
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert_eq!(app.reports().expect("reports").tab, ReportTab::Units);

    handle_session_input(&mut app, InputEvent::MouseRelease(x, y));
    assert_eq!(app.reports().expect("reports").tab, ReportTab::Score);

    // The Score tab draws the graph without panicking.
    let _ = app.render_frame();

    // Back to Units and a filter: `Limit To: Damaged Units` (INDEX 6).
    click(&mut app, TAB_UNITS);
    assert_eq!(app.reports().expect("reports").tab, ReportTab::Units);

    let filter = max_app::reports::CHECKBOXES[6];
    click(&mut app, filter);
    assert!(app.reports().expect("reports").filters.damaged);

    // `Done` closes the screen on the release.
    click(&mut app, DONE);
    assert!(app.reports().is_none(), "Done closes the reports screen");
}

/// `Esc` closes the window (`reportmenu.cpp:480-483`) and `?` opens
/// `HelpMenu_Menu("REPORTS_SETUP")` (`:446-448`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn reports_keyboard_and_help() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);
    assert!(app.reports().is_some());

    handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Char('?')));
    // `HelpMenu_Menu("REPORTS_SETUP")` enables the help **mode** (C++ opens the
    // window only on a click on an element with a help entry).
    assert!(app.help_screen().is_none());
    assert_eq!(
        app.help_mode().map(|mode| mode.section),
        Some(max_app::helpmenu::HelpSection::Reports)
    );

    // `Esc` exits the help mode and returns to the reports screen; a second `Esc`
    // closes the reports window.
    handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Escape));
    assert!(app.help_mode().is_none());
    assert!(app.reports().is_some(), "the reports window stays under the help");

    handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Escape));
    assert!(app.reports().is_none(), "Esc closes the reports screen");
}

/// A `Units` row is selected on the press (`reportmenu.cpp:425-443`) — unlike the
/// GNW buttons — and closes the screen on a repeated click on the selected row
/// (`SelectUnit`, `:1150-1152`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn a_units_row_selects_on_the_press() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);

    // The first own mobile unit in the report, in the first row slot.
    let top = max_app::reports::CONTENT.uly
        + (max_app::reports::UNIT_ROW_HEIGHT - 50) / 2;
    let x = max_app::reports::CONTENT.ulx + 60;
    let y = top + 20;
    let row = app
        .reports()
        .and_then(|menu| menu.row_at(app.state_ref(), x, y))
        .expect("the first report row");
    let unit = app.reports().expect("reports").unit_rows[row];

    // A press selects the row: the oracle handles the list on `MOUSE_PRESS_LEFT`.
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert_eq!(app.hud().selected, Some(unit));
    assert!(app.reports().is_some(), "a first click keeps the window");

    // A repeated click on the same (already selected) row closes the window.
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert!(app.reports().is_none(), "SelectUnit exits on the selected unit");
}

/// The `Casualties` tab lists the losses by type of every team — the
/// `ReportMenu::DrawCasualties` data (`team.casualties`, `reportmenu.cpp:764-781`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn casualties_come_from_the_team_loss_counters() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    app.universe_mut().teams_mut()[0].casualties[max_core::enums::UnitType::Tank as usize] = 4;

    click(&mut app, layout::REPORTS_BUTTON);
    click(&mut app, TAB_CASUALTIES);

    let report = app.reports().expect("reports");
    assert_eq!(report.tab, ReportTab::Casualties);
    assert!(
        report
            .casualty_types
            .contains(&max_core::enums::UnitType::Tank),
        "a type with losses is listed"
    );
}

/// The counters are filled by the simulation itself: a destroyed unit is one casualty
/// of its type (`UnitsManager_DestroyUnit`, `units_manager.cpp:2233-2272`), so the
/// `Casualties` tab of the reports screen stops being empty and its numbers change the
/// drawn frame (`ReportMenu::DrawCasualties`, `reportmenu.cpp:732-785`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into max-original/; test skipped"
)]
#[test]
fn a_destroyed_unit_fills_the_casualties_report() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    // The empty table first: the start units are alive.
    click(&mut app, layout::REPORTS_BUTTON);
    click(&mut app, TAB_CASUALTIES);
    assert!(
        app.reports().expect("reports").casualty_types.is_empty(),
        "no losses yet"
    );
    let empty = app.render_frame();

    click(&mut app, DONE);
    assert!(app.reports().is_none());

    // A real combat loss: the tank is destroyed with the `mode = true` flag of
    // `UnitsManager_BuildClearing` — the path a killed unit takes
    // (`UnitsManager_DestructUnit` → `BuildClearing(unit, true)`).
    let tank = app
        .universe_mut()
        .spawn_unit(
            max_core::enums::UnitType::Tank,
            max_core::team::TeamId::RED,
            max_core::geo::Point::new(12, 12),
            max_core::access::unit_type_flags(max_core::enums::UnitType::Tank),
        )
        .expect("tank");

    app.universe_mut().build_clearing(tank, true);

    assert_eq!(
        app.state_ref()
            .team(max_core::team::TeamId::RED)
            .expect("RED")
            .casualties_for(max_core::enums::UnitType::Tank as u16),
        1,
        "the destroyed tank is one casualty of its type"
    );

    // The tab now lists the type and the frame differs from the empty table.
    click(&mut app, layout::REPORTS_BUTTON);
    click(&mut app, TAB_CASUALTIES);

    let report = app.reports().expect("reports");
    assert!(
        report
            .casualty_types
            .contains(&max_core::enums::UnitType::Tank),
        "the loss is listed"
    );

    let filled = app.render_frame();
    let changed = filled
        .pixels()
        .chunks_exact(4)
        .zip(empty.pixels().chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();

    assert!(
        changed > 0,
        "the Casualties table must draw the new number, changed pixels: {changed}"
    );
}
