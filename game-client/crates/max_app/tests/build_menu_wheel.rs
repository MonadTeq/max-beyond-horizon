//! The mouse wheel over the open `BuildMenu` — the modal session input path.
//!
//! Oracle: the C++ build menu has no wheel handling at all; its list scroll is
//! `UnitTypeSelector::ProcessKeys`/`ScrollTo` (`unittypeselector.cpp:101-117`,
//! `:187-210`), which the port mirrors with [`max_app::buildmenu::BuildMenu::wheel`]
//! (one row per notch). The wheel must stay inside the modal screen: it scrolls the
//! active list and does **not** zoom the map (`GameManager_DisableMainMenu` keeps the
//! map input out of the menu). Presentation only — no order is issued.

use max_app::{handle_session_input, App, AppConfig, InputEvent, Transition};
use max_core::enums::UnitType;
use max_core::geo::Point;
use max_core::team::TeamId;

/// A bare application with one RED constructor selected and its build menu open.
fn app_with_build_menu() -> App {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    app.universe_mut().set_player_team(TeamId::RED);

    let builder = app
        .universe_mut()
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
        .expect("constructor");

    app.hud_mut().select(Some(builder));
    assert!(app.open_build_menu(), "the build menu opens");

    app
}

/// One notch down moves the selection one row; the map zoom is untouched.
#[test]
fn the_wheel_scrolls_the_build_menu_list_through_the_session_input() {
    let mut app = app_with_build_menu();
    let zoom = app.viewport().zoom();

    assert_eq!(app.build_menu().expect("menu").selected, 0);

    let transition = handle_session_input(&mut app, InputEvent::MouseWheel(-1));

    assert_eq!(transition, Transition::None);
    let menu = app.build_menu().expect("the menu stays open");
    assert_eq!(menu.selected, 1, "one row per notch");
    assert_eq!(menu.page_min, 0, "the first page still shows the row");
    assert!(menu.queue.is_empty(), "scrolling issues no order");
    assert_eq!(
        app.viewport().zoom(),
        zoom,
        "the modal menu swallows the map zoom"
    );

    // One notch up returns to the first row; the wheel clamps there.
    assert_eq!(
        handle_session_input(&mut app, InputEvent::MouseWheel(1)),
        Transition::None
    );
    assert_eq!(
        handle_session_input(&mut app, InputEvent::MouseWheel(1)),
        Transition::None
    );
    assert_eq!(app.build_menu().expect("menu").selected, 0);
}
