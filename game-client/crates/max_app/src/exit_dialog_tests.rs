//! Unit tests of the match-exit confirmation (`OKCancelMenu` on `Esc`).

use super::*;

/// The owner's caption is the exact English text, wrapped to the caption area.
#[test]
fn the_caption_is_the_owner_text() {
    let dialog = ExitDialog::new();

    assert_eq!(
        EXIT_TEXT, "Are you sure you want to exit to the main menu?",
        "the owner's wording is pinned"
    );
    assert_eq!(dialog.text(), EXIT_TEXT);
    assert!(
        dialog.lines().len() >= 2,
        "265 px of Font5 cannot hold the sentence on one line: {:?}",
        dialog.lines()
    );

    // Every wrapped line fits the caption area (`Text_TextBox(..., 265, ...)`).
    let font = GnwFontId::Font5.font();

    for line in dialog.lines() {
        assert!(
            font.text_width(line) <= CONFIRM_TEXT.width,
            "line {line:?} is wider than the caption area"
        );
    }
}

/// `Enter` is the **default** button, and the default is `Cancel`.
#[test]
fn enter_acts_as_the_default_cancel_button() {
    let dialog = ExitDialog::new();

    assert_eq!(
        dialog.input(InputEvent::Key(Key::Enter)),
        ExitChoice::Cancel,
        "the default button must be Cancel"
    );
}

/// `Esc` cancels, and a click outside the buttons does nothing.
#[test]
fn escape_and_outside_clicks_cancel_or_do_nothing() {
    let dialog = ExitDialog::new();

    assert_eq!(
        dialog.input(InputEvent::Key(Key::Escape)),
        ExitChoice::Cancel
    );
    assert_eq!(
        dialog.input(InputEvent::MouseClick(1, 1)),
        ExitChoice::None,
        "a click on the map behind the modal window is ignored"
    );
}

/// The buttons: `Ok` leaves, `Cancel` returns to the match.
#[test]
fn the_two_buttons_act_on_the_release_over_them() {
    let dialog = ExitDialog::new();
    let ok = dialog.ok_rect();
    let cancel = dialog.cancel_rect();

    assert_eq!(
        dialog.input(InputEvent::MouseClick(
            ok.ulx + ok.width / 2,
            ok.uly + ok.height / 2
        )),
        ExitChoice::Ok
    );
    assert_eq!(
        dialog.input(InputEvent::MouseClick(
            cancel.ulx + cancel.width / 2,
            cancel.uly + cancel.height / 2
        )),
        ExitChoice::Cancel
    );

    // `gnw_modal_event` turns a release over the pressed control into a
    // `MouseClick` at the release point, so `control_at` is the press map.
    assert_eq!(
        dialog.control_at(ok.ulx + 1, ok.uly + 1),
        Some(ok),
        "OK is a control of the modal window"
    );
    assert_eq!(
        dialog.control_at(cancel.ulx + 1, cancel.uly + 1),
        Some(cancel),
        "Cancel is a control of the modal window"
    );
    assert_eq!(
        dialog.control_at(dialog.window_rect().ulx + 2, dialog.window_rect().uly + 2),
        None,
        "the caption area is not a control"
    );
}

/// The window is the centered `HELPFRAM` popup and both buttons are inside it
/// (`okcancelmenu.cpp:30-31`).
#[test]
fn the_layout_is_the_ok_cancel_window() {
    let dialog = ExitDialog::new();
    let window = dialog.window_rect();

    assert_eq!(window, crate::helpmenu::HelpPlacement::Game.rect());
    for rect in [dialog.ok_rect(), dialog.cancel_rect()] {
        assert!(
            rect.ulx >= window.ulx
                && rect.uly >= window.uly
                && rect.ulx + rect.width <= window.ulx + window.width
                && rect.uly + rect.height <= window.uly + window.height,
            "{rect:?} must be inside the window {window:?}"
        );
    }
    assert_eq!(
        dialog.ok_rect(),
        PixelRect::new(window.ulx + 155, window.uly + 193, 65, 24)
    );
    assert_eq!(
        dialog.cancel_rect(),
        PixelRect::new(window.ulx + 85, window.uly + 193, 64, 24)
    );
}
