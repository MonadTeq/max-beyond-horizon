//! Unit tests of the reports screen (`reportmenu.cpp`).

use super::*;
use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::{GameUniverse, LocalDispatcher};

use crate::press;
use crate::ui::InputEvent;

fn universe() -> GameUniverse<LocalDispatcher> {
    let mut universe = GameUniverse::with_dispatcher(LocalDispatcher);
    universe.set_player_team(TeamId::RED);
    universe
}

fn spawn(
    universe: &mut GameUniverse<LocalDispatcher>,
    unit_type: UnitType,
    x: i16,
    y: i16,
) -> UnitId {
    let flags = max_core::access::unit_type_flags(unit_type);

    universe
        .spawn_unit(unit_type, TeamId::RED, Point::new(x, y), flags)
        .expect("unit")
}

#[test]
fn default_filters_match_the_oracle() {
    let filters = ReportFilters::default();

    assert!(filters.air && filters.land && filters.sea && filters.stationary);
    assert!(!filters.production && !filters.combat && !filters.damaged && !filters.stealthy);
}

#[test]
fn production_and_combat_filters_are_mutually_exclusive() {
    let mut universe = universe();
    spawn(&mut universe, UnitType::Tank, 10, 10);
    spawn(&mut universe, UnitType::Constructor, 12, 10);
    let mut menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);

    assert_eq!(menu.unit_rows.len(), 2);

    // `ReportMenu_OnClick_PProductionUnits` (`reportmenu.cpp:1528-1546`) also
    // clears Combat/Stealthy.
    menu.set_filter(5, true);
    menu.set_filter(4, true);
    assert!(menu.filters.production);
    assert!(!menu.filters.combat);
    menu.rebuild(universe.snapshot());

    assert_eq!(menu.unit_rows.len(), 1);
    assert_eq!(
        universe
            .snapshot()
            .unit(menu.unit_rows[0])
            .expect("unit")
            .unit_type,
        UnitType::Constructor
    );

    // Combat clears Production (`ReportMenu_OnClick_PCombatUnits`, `:1562-1577`).
    menu.set_filter(5, true);
    assert!(menu.filters.combat);
    assert!(!menu.filters.production);
}

#[test]
fn casualty_types_are_listed_only_with_a_loss() {
    let mut universe = universe();
    let menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);
    assert!(menu.casualty_types.is_empty());

    universe.teams_mut()[TeamId::RED.0 as usize].casualties[UnitType::Tank as usize] = 3;
    let menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);

    assert!(menu.casualty_types.contains(&UnitType::Tank));
    assert_eq!(
        universe
            .snapshot()
            .team(TeamId::RED)
            .expect("team")
            .casualties_for(UnitType::Tank as u16),
        3
    );
}

#[test]
fn unit_rows_page_by_the_oracle_row_count() {
    let mut universe = universe();
    for index in 0..12 {
        spawn(&mut universe, UnitType::Tank, 5 + index, 5);
    }
    let mut menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);

    assert_eq!(menu.unit_rows.len(), 12);
    assert_eq!(menu.row_count(), UNIT_ROWS);
    assert!(!menu.can_page_up());

    // The oracle clamps the last page to `count - row_count` (`reportmenu.cpp:1699-1709`).
    menu.page_down();
    assert_eq!(menu.row_index(), 12 - UNIT_ROWS);
    assert!(menu.can_page_up());
    assert!(!menu.can_page_down());

    menu.page_down();
    assert_eq!(menu.row_index(), 12 - UNIT_ROWS);

    menu.page_up();
    assert_eq!(menu.row_index(), 0);
}

#[test]
fn the_score_graph_value_reads_the_shift_register() {
    let mut universe = universe();
    universe.set_turn_counter(10);
    universe.teams_mut()[TeamId::RED.0 as usize].team_points = 42;
    universe.teams_mut()[TeamId::RED.0 as usize].score_graph[49] = 42;
    universe.teams_mut()[TeamId::RED.0 as usize].score_graph[48] = 30;
    universe.teams_mut()[TeamId::RED.0 as usize].score_graph[47] = 20;
    let state = universe.snapshot();
    let info = state.team(TeamId::RED).expect("team");

    assert_eq!(score_value(info, 10, 10), None);
    assert_eq!(score_value(info, 9, 10), Some(30));
    assert_eq!(score_value(info, 8, 10), Some(20));
}

#[test]
fn report_number_matches_reportstats_drawnumber() {
    assert_eq!(report_number(0), "0");
    assert_eq!(report_number(999), "999");
    assert_eq!(report_number(1_000), "1000");
    assert_eq!(report_number(1_001), "1.0k");
    assert_eq!(report_number(1_500_000), "1.5M");
}

#[test]
fn control_hit_testing_covers_every_button() {
    for control in [
        ReportControl::Tab(ReportTab::Units),
        ReportControl::Tab(ReportTab::Casualties),
        ReportControl::Tab(ReportTab::Score),
        ReportControl::PageUp,
        ReportControl::PageDown,
        ReportControl::Done,
        ReportControl::Help,
    ] {
        let rect = control.rect();
        assert_eq!(
            ReportsMenu::control_at(rect.ulx + rect.width / 2, rect.uly + rect.height / 2),
            Some(control)
        );
    }

    for index in 0..CHECKBOXES.len() {
        let rect = CHECKBOXES[index];
        assert_eq!(
            ReportsMenu::control_at(rect.ulx + 1, rect.uly + 1),
            Some(ReportControl::Filter(index))
        );
    }

    assert_eq!(ReportsMenu::control_at(CONTENT.ulx, CONTENT.uly), None);
}

/// A tab is a GNW button: the press only arms the picture, the release over the
/// same button switches the tab, and a release outside does nothing
/// (`button.c:478-503`, `:670-760`).
#[test]
fn a_tab_switches_on_release_over_the_pressed_button_only() {
    let universe = universe();
    let mut menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);
    let button = ReportTab::Casualties.rect();
    let center = (
        button.ulx + button.width / 2,
        button.uly + button.height / 2,
    );

    press::arm(center.0, center.1);
    assert_eq!(
        menu.input(
            InputEvent::MouseClick(center.0, center.1),
            universe.snapshot(),
            None
        ),
        ReportAction::None
    );
    assert_eq!(
        menu.tab,
        ReportTab::Units,
        "the press must not switch the tab"
    );

    // Drag off the button: the picture goes up and the release is ignored.
    press::track(CONTENT.ulx + 3, CONTENT.uly + 3);
    press::release(CONTENT.ulx + 3, CONTENT.uly + 3);
    assert_eq!(
        menu.input(
            InputEvent::MouseRelease(CONTENT.ulx + 3, CONTENT.uly + 3),
            universe.snapshot(),
            None
        ),
        ReportAction::None
    );
    assert_eq!(menu.tab, ReportTab::Units);

    // Press and release over the same button: the tab changes.
    press::arm(center.0, center.1);
    press::release(center.0, center.1);
    assert_eq!(
        menu.input(
            InputEvent::MouseRelease(center.0, center.1),
            universe.snapshot(),
            None
        ),
        ReportAction::None
    );
    assert_eq!(menu.tab, ReportTab::Casualties);
}

#[test]
fn done_closes_on_release_over_the_pressed_button() {
    let universe = universe();
    let mut menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);
    let center = (DONE.ulx + 10, DONE.uly + 10);

    press::arm(center.0, center.1);
    assert_eq!(
        menu.input(
            InputEvent::MouseClick(center.0, center.1),
            universe.snapshot(),
            None
        ),
        ReportAction::None
    );
    press::release(center.0, center.1);
    assert_eq!(
        menu.input(
            InputEvent::MouseRelease(center.0, center.1),
            universe.snapshot(),
            None
        ),
        ReportAction::Close
    );
}

/// The selected-row mark is the four corner brackets of
/// `GameManager_DrawUnitSelector` over the icon cell only — never a full-row
/// rectangle over the statistics (`reportmenu.cpp:719-723`).
#[test]
fn the_row_selector_marks_only_the_icon_cell() {
    let mut colors = [[0u8, 0, 0]; 256];
    colors[0xFF] = [255, 255, 255];
    let palette = UiPalette::from_colors(colors);
    let mut frame = RgbaBuffer::filled(640, 480, Rgba::from_rgb([0, 0, 0]));
    let uly = 100;

    let painted = super::draw::draw_row_selector(&mut frame, uly, &palette);

    assert_eq!(painted, 8, "four brackets, two segments each");

    // 8 px corners of a 30×30 box at (CONTENT.ulx, uly + 9) — the C++ geometry
    // of the report call (`offsetx = window_ulx`, `scaled_size1 = 8`,
    // `scaled_size2 = 30`).
    for (x, y) in [
        (CONTENT.ulx, uly + 9),
        (CONTENT.ulx + 8, uly + 9),
        (CONTENT.ulx, uly + 17),
        (CONTENT.ulx + 30, uly + 9),
        (CONTENT.ulx + 30, uly + 17),
        (CONTENT.ulx + 22, uly + 39),
        (CONTENT.ulx, uly + 39),
        (CONTENT.ulx, uly + 31),
        (CONTENT.ulx + 8, uly + 39),
    ] {
        assert_eq!(
            frame.get(x, y),
            Some(Rgba::WHITE),
            "the bracket pixel ({x}, {y})"
        );
    }

    // The mark must stay inside the icon cell: the statistics start at
    // `CONTENT.ulx + 117`, the cell/status columns even further right
    // (`reportmenu.cpp:703-717`).
    for y in uly + 4..uly + 46 {
        for x in CONTENT.ulx + 31..CONTENT.lrx() {
            assert_ne!(
                frame.get(x, y),
                Some(Rgba::WHITE),
                "no marker pixel outside the icon cell at ({x}, {y})"
            );
        }
    }
}

#[test]
fn a_damaged_filter_keeps_only_wounded_units() {
    let mut universe = universe();
    let tank = spawn(&mut universe, UnitType::Tank, 10, 10);
    spawn(&mut universe, UnitType::Tank, 12, 10);
    let mut menu = ReportsMenu::new(universe.snapshot(), TeamId::RED);

    assert_eq!(menu.unit_rows.len(), 2);

    // C++: `hits < GetBaseValues()->GetAttribute(ATTRIB_HITS)`
    // (`reportmenu.cpp:1204-1205`).
    {
        let unit = universe.unit_mut(tank).expect("tank");
        unit.base_values.set_attribute(ATTRIB_HITS, 10);
        unit.hits = 1;
    }
    menu.filters.damaged = true;
    menu.rebuild(universe.snapshot());

    assert_eq!(menu.unit_rows, vec![tank]);
}
