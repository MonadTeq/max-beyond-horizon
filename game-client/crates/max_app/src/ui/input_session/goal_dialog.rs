//! Mission-goal modal input.
//!
//! Split from `input_session` under HR-2.2. The modal is the port of
//! `MessageManager_DrawMessage(..., MESSAGE_BOX_MODAL)` → `DialogMenu::Run`
//! (`message_manager.cpp:144`, `dialogmenu.cpp:198-217`), opened by the panel's
//! CHAT/GOAL slot (`game_manager.cpp:3898-3916`).

use super::*;

/// Input in the mission-goal modal: the window's controls scroll the text or
/// close it (`OK`/`Enter`/`Esc`); every other event is consumed by the modal.
pub(crate) fn session_goal_input<D: Dispatcher>(app: &mut App<D>, event: InputEvent) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(event) = gnw_modal_event(event, |x, y| {
        super::input_modal::dialog_control(app.goal_dialog()?, x, y)
    }) else {
        return Transition::None;
    };

    let _ = app.goal_dialog_input(event);

    Transition::None
}
