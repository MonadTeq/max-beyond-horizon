//! Modal dialog events: pause, save confirm and exit controls.
//!
//! Split from `input_session` under HR-2.2; behaviour-neutral.

use super::*;

/// GNW button semantics for a modal screen (item 3 of the button state machine).
///
/// `button.c:478-503`/`:670-760`: a press over a button only arms the `*D` picture,
/// a pointer that leaves the button lifts it, and the action runs on the release
/// **over the same button**. The screens keep their row/list presses (rows are not
/// GNW buttons): a press off every button is passed through as `MouseClick`.
pub(crate) fn gnw_modal_event<T: PartialEq>(
    event: InputEvent,
    control_at: impl Fn(i32, i32) -> Option<T>,
) -> Option<InputEvent> {
    match event {
        InputEvent::MouseClick(x, y) => {
            if control_at(x, y).is_some() {
                None
            } else {
                Some(event)
            }
        }
        InputEvent::MouseRelease(x, y) => {
            let release = control_at(x, y);
            match release {
                Some(target) => {
                    let same = crate::press::origin().is_some_and(|(origin_x, origin_y)| {
                        control_at(origin_x, origin_y).as_ref() == Some(&target)
                    });

                    if same {
                        Some(InputEvent::MouseClick(x, y))
                    } else {
                        None
                    }
                }
                None => Some(event),
            }
        }
        other => Some(other),
    }
}

/// The `OK` and scroll buttons of a `DialogMenu` (pause and goal modals).
pub(crate) fn dialog_control(
    dialog: &crate::dialog::DialogMenu,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    if dialog.ok_rect().contains(x, y) {
        return Some(dialog.ok_rect());
    }

    let (up, down) = dialog.scroll_rects()?;

    if up.contains(x, y) {
        Some(up)
    } else if down.contains(x, y) {
        Some(down)
    } else {
        None
    }
}

/// The `OK` and scroll buttons of the pause dialog (`DialogMenu`).
pub(crate) fn pause_dialog_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    dialog_control(app.pause_dialog()?, x, y)
}

/// The `OK`/`Cancel` buttons of the quick save/load `OKCancelMenu`.
pub(crate) fn save_confirm_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    let confirm = app.save_confirm()?;

    if confirm.ok_rect().contains(x, y) {
        Some(confirm.ok_rect())
    } else if confirm.cancel_rect().contains(x, y) {
        Some(confirm.cancel_rect())
    } else {
        None
    }
}

/// The `Ok`/`Cancel` buttons of the match-exit confirmation.
pub(crate) fn exit_dialog_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    app.exit_dialog()?.control_at(x, y)
}

/// The `Restart`/`Quit` buttons of the desync popup.
pub(crate) fn desync_menu_control<D: Dispatcher>(
    app: &App<D>,
    x: i32,
    y: i32,
) -> Option<PixelRect> {
    app.desync_menu()?.control_at(x, y)
}
