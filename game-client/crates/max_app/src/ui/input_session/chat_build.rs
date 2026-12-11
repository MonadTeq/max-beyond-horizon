//! Session modal frames of the chat window and the debug quick-build panel.
//!
//! Split from `ui::input_session` under HR-2.2; behaviour-neutral.

use super::*;

/// One input event of the open `CHATWNDO` window (`ChatMenu`, `chatmenu.cpp`).
///
/// A modal over the map (`GameManager_DisableMainMenu` around `ChatMenu_Menu`):
/// only it receives input until `Send`/`Cancel`/`Esc`.
pub(crate) fn session_chat_window<D: Dispatcher>(app: &mut App<D>, event: InputEvent) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(event) = gnw_modal_event(event, |x, y| {
        app.chat_menu().and_then(|menu| menu.control_at(x, y))
    }) else {
        return Transition::None;
    };

    match app.chat_menu_input(event) {
        crate::chatmenu::ChatAction::Send { text, targets } => {
            session_send_chat(app, &text, &targets);
            Transition::None
        }
        crate::chatmenu::ChatAction::Help
        | crate::chatmenu::ChatAction::Cancel
        | crate::chatmenu::ChatAction::None => Transition::None,
    }
}

/// One input event of the debug quick-build panel or of the cursor-following
/// preview (`QuickBuild_Menu`, `quickbuild.cpp`).
///
/// Returns `None` when the event does not belong to quick build and the session
/// input must continue with the map/panels.
pub(crate) fn session_quick_build<D: Dispatcher>(
    app: &mut App<D>,
    event: InputEvent,
) -> Option<Transition>
where
    App<D>: SessionLocal,
{
    // The panel is a modal window over the map (`WINDOW_POPUP_BUTTONS`).
    if app.quick_build().is_some() {
        let Some(event) = gnw_modal_event(event, |x, y| {
            app.quick_build().and_then(|menu| menu.control_at(x, y))
        }) else {
            return Some(Transition::None);
        };

        app.quick_build_input(event);

        return Some(Transition::None);
    }

    // The preview follows the pointer (`game_manager.cpp:6578-6582`); `Esc`
    // reopens the panel, an LMB deploys and an RMB gives a target unit an
    // `ORDER_BUILD` (`QuickBuild_ProcessClick`, `quickbuild.cpp:565-595`).
    if app.quick_build_preview().is_some() {
        match event {
            InputEvent::MouseMove(..) => {
                app.move_quick_build_preview();
            }
            InputEvent::Key(Key::Escape) => {
                app.open_quick_build();
            }
            InputEvent::MouseClick(..) => {
                app.deploy_quick_build();
            }
            InputEvent::RightClick(..) => {
                if let Some(cell) = app.cursor_map_cell() {
                    crate::quickbuild::quick_build_build_order(app, cell);
                }
            }
            InputEvent::MouseRelease(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::MouseWheel(..)
            | InputEvent::Key(_) => {}
        }

        return Some(Transition::None);
    }

    // `Alt+Z` — the debug panel (`game_manager.cpp:5552-5564`, inside
    // `#if !defined(NDEBUG)`; release builds never open it).
    if matches!(event, InputEvent::Key(Key::Alt('z' | 'Z')))
        && crate::quickbuild::QUICK_BUILD_ENABLED
    {
        if app.open_quick_build() {
            app.hud_mut().push_log("Quick build");
        }

        return Some(Transition::None);
    }

    None
}
