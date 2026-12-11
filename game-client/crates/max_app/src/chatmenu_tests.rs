//! Unit tests of the chat window (`chatmenu.rs`).

use super::*;

fn window() -> ChatMenu {
    ChatMenu::new(
        TeamId(0),
        [
            "Red Team".to_string(),
            "Green Team".to_string(),
            "Blue Team".to_string(),
            "Gray Team".to_string(),
        ],
        [true, true, true, true],
    )
}

/// The window is `CHATWNDO` centered in the map area, and the controls sit at the
/// oracle's local coordinates.
#[test]
fn window_geometry_is_the_oracle_chatwndo() {
    let menu = window();

    assert_eq!(menu.window_rect(), WINDOW_RECT);
    assert_eq!(WINDOW_RECT.width, 430);
    assert_eq!(WINDOW_RECT.height, 164);
    assert_eq!(WINDOW_RECT.ulx, 189);
    assert_eq!(WINDOW_RECT.uly, 160);

    let send = (WINDOW_RECT.ulx + 229 + 32, WINDOW_RECT.uly + 125 + 11);
    assert_eq!(menu.control_at(send.0, send.1), Some(1));
    let cancel = (WINDOW_RECT.ulx + 139 + 31, WINDOW_RECT.uly + 125 + 11);
    assert_eq!(menu.control_at(cancel.0, cancel.1), Some(2));
    let help = (WINDOW_RECT.ulx + 202 + 13, WINDOW_RECT.uly + 125 + 11);
    assert_eq!(menu.control_at(help.0, help.1), Some(3));

    for team in 0..4 {
        let rect = TEAM_RECTS[team];
        assert_eq!(
            menu.control_at(
                WINDOW_RECT.ulx + rect.ulx + rect.width / 2,
                WINDOW_RECT.uly + rect.uly + rect.height / 2
            ),
            Some(10 + team as u8)
        );
    }

    assert_eq!(menu.control_at(0, 0), None);
}

/// Typing and `Enter` produce the accepted text with the toggled teams.
#[test]
fn enter_accepts_the_text_and_returns_the_targets() {
    let mut menu = window();

    for character in "hello".chars() {
        assert_eq!(
            menu.input(InputEvent::Key(Key::Char(character))),
            ChatAction::None
        );
    }
    menu.input(InputEvent::Key(Key::Backspace));
    assert_eq!(menu.text, "hell");

    // Toggle GREEN off and BLUE off: only RED and GRAY remain.
    let green = TEAM_RECTS[1];
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + green.ulx + green.width / 2,
        WINDOW_RECT.uly + green.uly + green.height / 2,
    ));
    let blue = TEAM_RECTS[2];
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + blue.ulx + blue.width / 2,
        WINDOW_RECT.uly + blue.uly + blue.height / 2,
    ));
    assert_eq!(menu.targets, [true, false, false, true]);

    assert_eq!(
        menu.input(InputEvent::Key(Key::Enter)),
        ChatAction::Send {
            text: "hell".to_string(),
            targets: vec![0, 3],
        }
    );
    assert!(menu.text.is_empty(), "the accepted text leaves the field");
}

/// An empty line is not sent (`Remote_SendNetPacket_18` returns on an empty
/// message); `Esc` cancels.
#[test]
fn empty_enter_and_escape_cancel() {
    let mut menu = window();
    assert_eq!(menu.input(InputEvent::Key(Key::Enter)), ChatAction::Cancel);

    let mut menu = window();
    menu.input(InputEvent::Key(Key::Char('x')));
    assert_eq!(menu.input(InputEvent::Key(Key::Escape)), ChatAction::Cancel);
}

/// A non-remote team's button is disabled: a click keeps its target state.
#[test]
fn team_buttons_only_toggle_for_remote_teams() {
    let mut menu = ChatMenu::new(
        TeamId(0),
        std::array::from_fn(|_| String::new()),
        [true, false, false, false],
    );

    let green = TEAM_RECTS[1];
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + green.ulx + green.width / 2,
        WINDOW_RECT.uly + green.uly + green.height / 2,
    ));
    assert!(menu.targets[1], "a non-remote team's button is disabled");

    let red = TEAM_RECTS[0];
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + red.ulx + red.width / 2,
        WINDOW_RECT.uly + red.uly + red.height / 2,
    ));
    assert!(!menu.targets[0]);
}

/// The App opens the window with the four targets and closes it on `Cancel`.
#[test]
fn app_opens_and_closes_the_chat_window() {
    let mut app = crate::App::new(crate::AppConfig::default());

    assert!(app.open_chat_menu());
    assert!(app.chat_menu().is_some());
    assert!(!app.open_chat_menu(), "already open");

    let menu = app.chat_menu().expect("chat");
    assert_eq!(menu.targets, [true; 4]);

    assert_eq!(
        app.chat_menu_input(InputEvent::Key(Key::Escape)),
        ChatAction::Cancel
    );
    assert!(app.chat_menu().is_none());
}
