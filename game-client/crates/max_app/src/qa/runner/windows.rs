//! QA-only entries for the chat and desync windows.
//!
//! Split from `qa::runner::model` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// `chat open` — the in-game chat window (`CHATWNDO`, `chatmenu.cpp`).
    ///
    /// Presentation only: the window is opened for the inventory frame; no
    /// message is sent and the simulation is untouched.
    pub(crate) fn chat_window(&mut self, action: ChatWindowCommand) -> Result<Flow, String> {
        if self.app.local().is_none() {
            return Err("chat: нет локальной партии".to_string());
        }

        self.detail = Some(match action {
            ChatWindowCommand::Open => {
                if !self.app.open_chat_menu() {
                    return Err("chat open: окно уже открыто".to_string());
                }
                "ChatMenu (CHATWNDO)".to_string()
            }
        });

        Ok(Flow::Continue)
    }

    /// `desync open|restart|quit` — the desync popup (`DesyncMenu`).
    ///
    /// The offline driver has no network match, so the command opens the same
    /// popup a confirmed CRC-45 mismatch would and feeds the player's choices. It
    /// is presentation only: no simulation state is touched.
    pub(crate) fn desync(&mut self, action: DesyncCommand) -> Result<Flow, String> {
        if self.app.local().is_none() {
            return Err("desync: нет локальной партии".to_string());
        }

        match action {
            DesyncCommand::Open => {
                self.app.open_desync_menu();
                self.detail = Some("DesyncMenu (Restart/Quit)".to_string());

                Ok(Flow::Continue)
            }
            DesyncCommand::Restart => {
                self.send(InputEvent::Key(Key::Enter))?;
                self.detail = Some("DesyncMenu: Restart".to_string());

                Ok(Flow::Continue)
            }
            DesyncCommand::Quit => {
                self.send(InputEvent::Key(Key::Escape))?;
                self.detail = Some("DesyncMenu: Quit".to_string());

                Ok(Flow::Continue)
            }
        }
    }
}
