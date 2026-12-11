//! Chat input: the chat key and sending a line.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Key in the open chat input line.
///
/// * printable ASCII (including space) — into the buffer (up to [`hud::CHAT_MAX_CHARS`]);
/// * Backspace — delete the last character;
/// * Enter — send [`Packet18Chat`] (`Command::Chat`): in the network — to the
///   `App::hud().pending` queue (sent by `net::flush_hud_orders`), in demo —
///   immediately to `apply_command`; the log line is written in both modes;
/// * Esc — close the input without sending.
///
/// The other keys (arrows/Tab) are ignored in the chat so as not to
/// accidentally open a menu/order.
pub(crate) fn session_chat_key<D: Dispatcher>(app: &mut App<D>, key: Key) -> Transition
where
    App<D>: SessionLocal,
{
    match key {
        Key::Char(character) => {
            app.hud_mut().chat.push_char(character);
        }
        Key::Backspace => {
            app.hud_mut().chat.backspace();
        }
        Key::Enter => return submit_chat(app),
        Key::Escape => {
            app.hud_mut().chat.close();
            app.hud_mut().push_log("Chat cancelled");
        }
        Key::Tab
        | Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::PageUp
        | Key::PageDown
        | Key::Alt(_)
        | Key::Other
        | Key::F1 => {}
    }

    Transition::None
}

/// Sends a chat line accepted by the `CHATWNDO` window to the toggled remote teams
/// (`ChatMenu::ProcessKey`, `chatmenu.cpp:149-163`).
///
/// The oracle calls `Remote_SendNetPacket_18(team, i, text)` once per toggled
/// team; the target list is transport-level addressing. The port's host-relay
/// transport has one broadcast send, so the command is submitted once when the
/// selection is not empty — an empty selection sends nothing, exactly like the
/// oracle's button loop. The log line (`MessageManager_AddMessage(text, LIPS)`) is
/// written in both cases.
pub(crate) fn session_send_chat<D: Dispatcher>(app: &mut App<D>, message: &str, targets: &[u8])
where
    App<D>: SessionLocal,
{
    let sender = app.player_team();
    app.hud_mut().push_log(hud::chat_line(sender, message));

    if targets.is_empty() || message.is_empty() {
        return;
    }

    let command = Command::Chat(Packet18Chat {
        sender,
        message: message.to_string(),
    });

    if app.session_channel().is_lockstep() {
        app.hud_mut().pending.push(command);
    } else {
        app.apply_immediate(command);
    }
}

/// Sends the chat line: log + [`Command::Chat`] (packet **18**).
///
/// An empty line is not sent (like `Remote_SendNetPacket_18`, which
/// returns on `message[0] == '\0'`), the input is simply closed.
pub(crate) fn submit_chat<D: Dispatcher>(app: &mut App<D>) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(message) = app.hud_mut().chat.take_message() else {
        return Transition::None;
    };

    let sender = app.player_team();
    let line = hud::chat_line(sender, &message);
    let command = Command::Chat(Packet18Chat { sender, message });

    app.hud_mut().push_log(line);

    // SDL/UI Stage C2: the channel decides — a lockstep match queues packet 18 for
    // `net::flush_hud_orders`, a local match applies it in this frame.
    if app.session_channel().is_lockstep() {
        app.hud_mut().pending.push(command);
    } else {
        // B2 audit — the same command-channel flush as `App::flush_orders`: the
        // command is already built and applied through `apply_now` only because the
        // demo has no session driver; it is not a UI mutation of the simulation.
        app.apply_immediate(command);
    }

    Transition::None
}
