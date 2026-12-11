//! Unit tests of the desync popup (`desyncmenu.rs`).

use super::*;

/// The popup is the centered `HELPFRAM` and both buttons lie inside its button row.
#[test]
fn popup_geometry_is_the_helpframe_of_the_oracle() {
    let menu = DesyncMenu::new();
    let window = menu.window_rect();

    assert_eq!(window, HelpPlacement::Game.rect());
    assert!(menu.restart_rect().contains(
        menu.restart_rect().ulx + menu.restart_rect().width / 2,
        menu.restart_rect().uly + menu.restart_rect().height / 2
    ));
    // `DesyncMenu` buttons: Restart `HELPOK` at (155,193), Quit `XFRCAN` at (85,193).
    assert_eq!(menu.restart_rect().ulx, window.ulx + 155);
    assert_eq!(menu.restart_rect().uly, window.uly + 193);
    assert_eq!(menu.quit_rect().ulx, window.ulx + 85);
    assert_eq!(menu.quit_rect().uly, window.uly + 193);
    assert_eq!(menu.restart_rect().width, 65);
    assert_eq!(menu.quit_rect().width, 64);
}

/// The caption is the `_(00d3)` explanation.
#[test]
fn caption_is_the_desync_explanation() {
    let menu = DesyncMenu::new();
    let text = menu.text();

    assert!(text.contains("Unable to continue with next turn"), "{text}");
    assert!(text.contains("no longer synchronized"), "{text}");
    assert!(text.contains("Press Restart"), "{text}");
    assert!(text.contains("Press Quit"), "{text}");
    assert!(!menu.lines().is_empty());
}

/// Input: `Enter` restarts, `Esc` quits, the buttons answer on a click.
#[test]
fn input_maps_enter_to_restart_and_escape_to_quit() {
    let menu = DesyncMenu::new();

    assert_eq!(
        menu.input(InputEvent::Key(Key::Enter)),
        DesyncChoice::Restart
    );
    assert_eq!(menu.input(InputEvent::Key(Key::Escape)), DesyncChoice::Quit);

    let restart = menu.restart_rect();
    assert_eq!(
        menu.input(InputEvent::MouseClick(
            restart.ulx + restart.width / 2,
            restart.uly + restart.height / 2
        )),
        DesyncChoice::Restart
    );

    let quit = menu.quit_rect();
    assert_eq!(
        menu.input(InputEvent::MouseClick(
            quit.ulx + quit.width / 2,
            quit.uly + quit.height / 2
        )),
        DesyncChoice::Quit
    );

    assert_eq!(menu.input(InputEvent::MouseMove(0, 0)), DesyncChoice::None);
    assert_eq!(menu.input(InputEvent::MouseClick(0, 0)), DesyncChoice::None);
}

/// The App keeps the popup open until a choice, then remembers the restart.
#[test]
fn app_opens_the_popup_and_records_the_choice() {
    let mut app = crate::App::new(crate::AppConfig::default());

    assert!(app.open_desync_menu());
    assert!(app.desync_menu().is_some());
    assert!(!app.open_desync_menu(), "already open");

    assert_eq!(
        app.desync_input(InputEvent::Key(Key::Escape)),
        DesyncChoice::Quit
    );
    assert!(app.desync_menu().is_none());
    assert_eq!(app.take_desync_choice(), Some(DesyncChoice::Quit));

    assert!(app.open_desync_menu());
    assert_eq!(
        app.desync_input(InputEvent::Key(Key::Enter)),
        DesyncChoice::Restart
    );
    assert!(app.desync_restart_requested());
    assert_eq!(app.take_desync_choice(), Some(DesyncChoice::Restart));
}

/// A peer's packet 51 is the oracle's `Enter`: it queues the restart choice.
#[test]
fn peer_restart_is_an_enter() {
    let mut app = crate::App::new(crate::AppConfig::default());

    app.open_desync_menu();
    app.desync_peer_restart();

    assert_eq!(app.take_desync_choice(), Some(DesyncChoice::Restart));
    assert!(app.desync_restart_requested());
}
