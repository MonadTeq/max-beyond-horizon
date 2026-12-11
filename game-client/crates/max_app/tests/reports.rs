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
use max_app::panels::StatRow;
use max_app::reports::{ReportTab, DONE, TAB_CASUALTIES, TAB_SCORE, TAB_UNITS};
use max_app::ui::{handle_session_input, InputEvent};
use max_app::{App, AppConfig};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::team::{TeamId, TeamKind};
use max_render::layout;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn fixture_app() -> Option<App> {
    let root = repo_path("origins/max-original");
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
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_reports_button_opens_the_reports_screen_on_release() {
    let Some(mut app) = fixture_app() else {
        eprintln!("test fixture is missing: origins/max-original/MAX.RES");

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
    handle_session_input(
        &mut app,
        InputEvent::MouseMove(layout::MAIN_MAP.ulx + 10, layout::MAIN_MAP.uly + 10),
    );
    handle_session_input(
        &mut app,
        InputEvent::MouseRelease(layout::MAIN_MAP.ulx + 10, layout::MAIN_MAP.uly + 10),
    );
    assert!(
        app.reports().is_none(),
        "a release off the button does nothing"
    );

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
            if frame
                .get(x, y)
                .is_some_and(|pixel| pixel.r != 0 || pixel.g != 0 || pixel.b != 0)
            {
                filled += 1;
            }
        }
    }

    assert!(filled > 1000, "the report area is drawn, not black");
}

/// Tabs/filters/`Done` are GNW buttons: the action runs on the release.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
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
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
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
    assert!(
        app.reports().is_some(),
        "the reports window stays under the help"
    );

    handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Escape));
    assert!(app.reports().is_none(), "Esc closes the reports screen");
}

/// A `Units` row is selected on the press (`reportmenu.cpp:425-443`) — unlike the
/// GNW buttons — and closes the screen on a repeated click on the selected row
/// (`SelectUnit`, `:1150-1152`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_units_row_selects_on_the_press() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);

    // The first own mobile unit in the report, in the first row slot.
    let top = max_app::reports::CONTENT.uly + (max_app::reports::UNIT_ROW_HEIGHT - 50) / 2;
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

    // Put the camera elsewhere: the double-click must close **and** focus the unit.
    let grid = app.state_ref().unit(unit).expect("unit").grid;
    app.viewport_mut().center_on_grid(0, 0);

    // A repeated click on the same (already selected) row closes the window.
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert!(
        app.reports().is_none(),
        "SelectUnit exits on the selected unit"
    );
    assert_eq!(
        app.viewport().center(),
        (i32::from(grid.x) * 64 + 32, i32::from(grid.y) * 64 + 32),
        "the double-click closes the report and centres the unit"
    );
}

/// Closing the report after the selection changed re-centres the map on the
/// selected unit — `ReportMenu::Run` after the loop (`reportmenu.cpp:499-506`):
/// `GameManager_MenuUnitSelect` + `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn closing_the_report_centers_the_map_on_a_changed_selection() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);
    assert!(app.reports().is_some());

    // The first row of the `Units` report.
    let top = max_app::reports::CONTENT.uly + (max_app::reports::UNIT_ROW_HEIGHT - 50) / 2;
    let x = max_app::reports::CONTENT.ulx + 60;
    let y = top + 20;
    let row = app
        .reports()
        .and_then(|menu| menu.row_at(app.state_ref(), x, y))
        .expect("the first report row");
    let unit = app.reports().expect("reports").unit_rows[row];
    let grid = app.state_ref().unit(unit).expect("unit").grid;

    // A first click selects the unit; the camera is deliberately elsewhere.
    handle_session_input(&mut app, InputEvent::MouseClick(x, y));
    assert_eq!(app.hud().selected, Some(unit));
    app.viewport_mut().center_on_grid(0, 0);
    let before = app.viewport().center();

    // `Esc` closes the report; the selection changed during the report, so the map
    // must centre on the unit (`UpdateMainMapView(MAP_VIEW_CENTER, …)`).
    handle_session_input(&mut app, InputEvent::Key(max_app::ui::Key::Escape));

    assert!(app.reports().is_none());
    assert_ne!(app.viewport().center(), before, "the camera must move");
    assert_eq!(
        app.viewport().center(),
        (i32::from(grid.x) * 64 + 32, i32::from(grid.y) * 64 + 32),
        "the camera centre is the selected unit's cell"
    );
}

/// Without a selection change the close path must leave the camera alone — the
/// oracle centres only when `selected_unit != GameManager_SelectedUnit`
/// (`reportmenu.cpp:499-506`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn closing_the_report_without_a_selection_change_keeps_the_camera() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    click(&mut app, layout::REPORTS_BUTTON);
    app.viewport_mut().center_on_grid(5, 5);
    let before = app.viewport().center();

    click(&mut app, DONE);

    assert!(app.reports().is_none());
    assert_eq!(
        app.viewport().center(),
        before,
        "no selection change: the camera stays"
    );
}

/// The `Casualties` tab lists the losses by type of every team — the
/// `ReportMenu::DrawCasualties` data (`team.casualties`, `reportmenu.cpp:764-781`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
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
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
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

/// A `RED` unit of `unit_type` on the first free footprint of the map.
fn spawn_own(app: &mut App, unit_type: max_core::enums::UnitType) -> max_core::unit::UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);
    let size = max_core::production::footprint(unit_type);
    let map = app.state_ref().map().size;

    for y in 2..map.height - size {
        for x in 2..map.width - size {
            let free = (0..size).all(|dy| {
                (0..size).all(|dx| {
                    let grid = max_core::geo::Point::new(x + dx, y + dy);

                    app.state_ref().map().index(grid.x, grid.y).is_some()
                        && app.state_ref().units_at(grid).is_empty()
                })
            });

            if !free {
                continue;
            }

            if let Some(id) = app.universe_mut().spawn_unit(
                unit_type,
                TeamId::RED,
                max_core::geo::Point::new(x, y),
                flags,
            ) {
                return id;
            }
        }
    }

    panic!("no free {size}×{size} cell for {unit_type:?}");
}

/// Switches a spawned unit into `order` and its working state, so that
/// `Cargo_GetNetProduction` (`cargo.cpp:70-95`) charges it (`state == Init` would
/// read `prior_orders` instead).
fn switch_on(app: &mut App, id: max_core::unit::UnitId, order: UnitOrder) {
    let unit = app
        .universe_mut()
        .unit_mut(id)
        .expect("the unit was spawned");

    unit.orders = order;
    unit.prior_orders = order;
    unit.state = UnitOrderState::ExecutingOrder;
}

/// The four `ReportStats` rows of a report row — `ReportStats_Draw`
/// (`reportstats.cpp:508-612`).
fn report_rows(app: &App, id: max_core::unit::UnitId) -> [Option<StatRow>; 4] {
    let state = app.state_ref();

    max_app::panels::report_rows_for(state, state.unit(id).expect("the unit"), TeamId::RED)
}

/// The statistics block of a `Units` row — `ReportStats_Draw` bounds inside the
/// report area: `ulx + 117` … `ulx + 260`, 50 px high, four rows
/// (`ReportMenu::DrawUnits`, `reportmenu.cpp:703-708`; `ReportStats_DrawRowEx`,
/// `reportstats.cpp:196-211`).
#[test]
fn the_units_row_statistics_block_matches_the_oracle_bounds() {
    let block = max_app::reports::UNIT_STATS;

    assert_eq!(block.ulx, max_app::reports::CONTENT.ulx + 117);
    assert_eq!(block.lrx(), max_app::reports::CONTENT.ulx + 260);
    assert_eq!(block.height, 50);

    // The block ends before the cell column (`ulx + 265`, `:712-714`) and the
    // status column (`ulx + 310`, `:716-717`).
    assert!(block.lrx() < max_app::reports::CONTENT.ulx + 265);
    assert!(block.lrx() < max_app::reports::CONTENT.ulx + 310);

    // Four rows inside the block, stacked without gaps or overlaps: the first row
    // starts one pixel below the block edge, the last one ends on its last pixel.
    let local = max_render::buffer::PixelRect::new(0, 0, block.width, block.height);
    let rows: Vec<_> = (0..4)
        .map(|row| max_app::panels::stat_row_rect(local, row))
        .collect();

    assert_eq!(rows[0].uly, 1);
    assert_eq!(rows[3].lry(), block.height - 1);

    for pair in rows.windows(2) {
        assert!(
            pair[0].lry() <= pair[1].uly,
            "{pair:?}: the report rows must not overlap"
        );
    }
}

/// The `Units` report carries the category rows of the unit type — the defect
/// "the report shows no production/mine/generator/research data".
///
/// Oracle: `ReportStats_Draw` (`reportstats.cpp:508-612`) draws the base rows
/// (`Hits`, `Ammo`/`Cargo`, `Speed`, `Shots`) and then the rows of the category:
/// `ReportStats_DrawCommonUnit` (`:360-418`) for the power demand/production,
/// `ReportStats_DrawStorageUnit` (`:420-477`) for the workers/life support and the
/// complex stock row of a mine/storage (`:564-610`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_units_report_rows_carry_the_category_statistics() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let generator = spawn_own(&mut app, UnitType::PowerGenerator);
    let factory = spawn_own(&mut app, UnitType::LightVehiclePlant);
    let research = spawn_own(&mut app, UnitType::ResearchCentre);
    let mine = spawn_own(&mut app, UnitType::MiningStation);
    let eco = spawn_own(&mut app, UnitType::EcoSphere);

    // A consumer is charged only in its working order: a generator/research centre
    // in `ORDER_POWER_ON`, a factory in `ORDER_BUILD`.
    switch_on(&mut app, generator, UnitOrder::PowerOn);
    switch_on(&mut app, factory, UnitOrder::Build);
    switch_on(&mut app, research, UnitOrder::PowerOn);
    switch_on(&mut app, mine, UnitOrder::PowerOn);

    // A freshly spawned greenhouse holds no charge: the points row is drawn from
    // `unit->storage` (`ReportStats_DrawPointsUnit`, `reportstats.cpp:502-503`), so
    // there is nothing to show yet — the row stays empty instead of inventing a value.
    assert!(
        report_rows(&app, eco)[1].is_none(),
        "a discharged greenhouse has no points row"
    );

    // Power generator: `Cargo_GetPowerConsumptionRate = -1` → row 1 `Power`
    // (`_(848e)`, `ReportStats_DrawCommonUnit` `:378-384` reversed), `1/1`.
    let power = report_rows(&app, generator)[1].expect("POWER");
    assert_eq!(power.label.caption(), "Power");
    assert_eq!(power.text(), "1/1");

    // Light vehicle plant (a production building): the oracle keeps the power
    // demand row `Usage` (`_(8d59)`, `:378-384`) — the port's actual-raw-spend
    // enhancement belongs to the corner panel, not to the report.
    let usage = report_rows(&app, factory)[1].expect("USAGE");
    assert_eq!(usage.label.caption(), "Usage");
    assert_eq!(usage.text(), "1/1");

    // Research centre: `Cargo_GetLifeConsumptionRate = 1` → no power rows, the
    // `ReportStats_DrawStorageUnit` worker row `Usage` (`_(1439)`, `:438-441`).
    let research_usage = report_rows(&app, research)[1].expect("USAGE");
    assert_eq!(research_usage.label.caption(), "Usage");
    assert_eq!(research_usage.text(), "1/1");

    // Mine: the cargo row of its raw storage (`_(199c)`, `:543-545`, base 25) and
    // the complex stock row `Total` with the raw pips (`_(d28b)`, `:564-610`).
    let mine_rows = report_rows(&app, mine);
    let cargo = mine_rows[1].expect("CARGO");
    assert_eq!(cargo.label.caption(), "Cargo");
    assert_eq!(cargo.base, 25);
    let stock = mine_rows[2].expect("TOTAL");
    assert_eq!(stock.label.caption(), "Total");
    assert_eq!(stock.base, 25);
}

/// The greenhouse points rows — `ReportStats_DrawPointsUnit`
/// (`reportstats.cpp:479-506`): a charged `GREENHSE` shows its stored points
/// (`_(c394)`) and the team total against the victory limit (`_(a4e4)`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_units_report_rows_of_a_charged_greenhouse_are_the_points_rows() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let eco = spawn_own(&mut app, UnitType::EcoSphere);

    // A charged sphere: `ReportStats_DrawPointsUnit` passes `unit->storage` as both
    // the current and the base value (`reportstats.cpp:502`).
    app.universe_mut().unit_mut(eco).expect("eco").storage = 10;

    let rows = report_rows(&app, eco);
    let points = rows[1].expect("points");

    assert_eq!(points.label.caption(), "points");
    assert_eq!(points.text(), "10/10");
    assert_eq!(rows[2].expect("total").label.caption(), "Total");
}

/// A mobile combat unit keeps the base rows of `ReportStats_Draw` (`:512-552`):
/// `Hits`, `Ammo`, `Speed`, `Shots` — and no category rows.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_units_report_rows_of_a_tank_are_the_four_base_rows() {
    let Some(mut app) = fixture_app() else {
        return;
    };

    let tank = spawn_own(&mut app, UnitType::Tank);
    let rows = report_rows(&app, tank);
    let captions: Vec<_> = rows
        .iter()
        .map(|row| row.map(|row| row.label.caption()))
        .collect();

    assert_eq!(
        captions,
        vec![Some("Hits"), Some("Ammo"), Some("Speed"), Some("Shots")],
        "tank rows: `Hits`, `Ammo`, `Speed`, `Shots` (`reportstats.cpp:512-552`)"
    );
}
