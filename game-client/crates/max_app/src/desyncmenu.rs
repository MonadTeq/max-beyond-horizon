//! Desync popup — the C++ `DesyncMenu` (`desyncmenu.cpp`), a `HELPFRAM` modal.
//!
//! # Oracle
//!
//! `DesyncMenu::DesyncMenu()` (`desyncmenu.cpp:28-36`) is a
//! `PopupMenu(_(00d3), WINDOW_MAIN_MAP, false)`: a modal `HELPFRAM` frame with the
//! desync explanation and two buttons on the row `y = 193` (`popupmenu.cpp:36-63`):
//!
//! * **Restart** — `HELPOK_U/D` at local `(155, 193)`, caption `_(6b98)`, `Enter`
//!   (`NDONE0`);
//! * **Quit** — `XFRCAN_U/D` at local `(85, 193)`, caption `_(b3eb)`, `Esc`
//!   (`NCANC0`).
//!
//! `DesyncMenu::Run()` (`:43-80`) waits while the match is a network game: an
//! incoming packet 51 is treated as `Enter`
//! (`Remote_CheckRestartAfterDesyncEvent`), `Enter` sends
//! `Remote_SendNetPacket_Signal(REMOTE_PACKET_51, GameManager_PlayerTeam, 0)` and
//! returns `true` (restart), `Esc` returns `false` (quit).
//!
//! `DesyncMenu_Menu` (`menu.cpp:2505-2511`) first waits for
//! `Remote_WaitBeginTurnAcknowledge()` — the packet-00 frame-sync barrier — and then
//! runs the popup. The port opens the popup after the CRC-45 comparison/audit of the
//! lockstep loop; the loop keeps the barrier semantics and reads the player's
//! choice from [`crate::App::take_desync_choice`].
//!
//! # Presentation
//!
//! The window is the same `HELPFRAM` frame and the same caption area as the exit
//! confirmation ([`crate::exit_dialog`]); the buttons reuse the `HELPOK`/`XFRCAN`
//! pictures (`assets.help.done` / `assets.transfer.cancel`). The fallback paints
//! flat rectangles with the window palette, so the popup is visible without the
//! game data too.

use max_assets::image::BigImage;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{draw_text_gnw, GnwFontId};

use crate::helpmenu::HelpPlacement;
use crate::menu::{draw_big_image_at, draw_image_button, wrap_gnw_text};
use crate::panels::UiPalette;
use crate::saveload::{CONFIRM_CANCEL, CONFIRM_OK, CONFIRM_TEXT};
use crate::ui::{InputEvent, Key};

/// `_(00d3)` — the desync explanation (`language.json`, en-US).
///
/// The source string uses plain hyphens and a blank line between the paragraphs;
/// [`DesyncMenu::new`] wraps it into the `265×175` caption area.
pub const DESYNC_TEXT: &str = "Unable to continue with next turn - remote players are no longer \
synchronized. Press Restart to load from last auto-saved file. Press Quit to exit this game.";

/// `Restart` (`_(6b98)`, `desyncmenu.cpp:32`).
pub const RESTART_LABEL: &str = "Restart";
/// `Quit` (`_(b3eb)`, `desyncmenu.cpp:33`).
pub const QUIT_LABEL: &str = "Quit";

/// The player's answer to the popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesyncChoice {
    /// The popup is still open.
    None,
    /// `Restart`/`Enter`/a peer's packet 51 — send packet 51 and restart.
    Restart,
    /// `Quit`/`Esc` — leave the match (`GAME_STATE_3_MAIN_MENU`).
    Quit,
}

/// Modal desync popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesyncMenu {
    /// Caption lines, wrapped to the caption area width.
    lines: Vec<String>,
    /// Map window the popup is centered in (`None` — native placement).
    area: Option<PixelRect>,
}

impl Default for DesyncMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl DesyncMenu {
    /// The popup with the `_(00d3)` explanation.
    pub fn new() -> Self {
        Self {
            lines: wrap_gnw_text(DESYNC_TEXT, CONFIRM_TEXT.width),
            area: None,
        }
    }

    /// Centers the popup in an explicit map window (widescreen W1).
    pub fn with_area(mut self, area: PixelRect) -> Self {
        self.area = Some(area);
        self
    }

    /// Caption lines.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The caption as one string (tests/diagnostics).
    pub fn text(&self) -> String {
        self.lines.join(" ")
    }

    /// The window rectangle — `Window(HELPFRAM, GameManager_GetDialogWindowCenterMode())`.
    pub fn window_rect(&self) -> PixelRect {
        match self.area {
            Some(area) => crate::helpmenu::centered_help_rect(area),
            None => HelpPlacement::Game.rect(),
        }
    }

    /// `Restart` in the frame (`HELPOK_U/D`, local `(155, 193)`).
    pub fn restart_rect(&self) -> PixelRect {
        offset(CONFIRM_OK, self.window_rect())
    }

    /// `Quit` in the frame (`XFRCAN_U/D`, local `(85, 193)`).
    pub fn quit_rect(&self) -> PixelRect {
        offset(CONFIRM_CANCEL, self.window_rect())
    }

    /// Whether `(x, y)` is one of the two buttons.
    pub fn control_at(&self, x: i32, y: i32) -> Option<PixelRect> {
        if self.restart_rect().contains(x, y) {
            return Some(self.restart_rect());
        }
        if self.quit_rect().contains(x, y) {
            return Some(self.quit_rect());
        }

        None
    }

    /// Keys and clicks.
    ///
    /// `Enter`/`Restart` — restart; `Esc`/`Quit` — quit. An incoming packet 51 is
    /// mapped to `Enter` by the caller (the oracle's
    /// `Remote_CheckRestartAfterDesyncEvent`), so every peer restarts together.
    pub fn input(&self, event: InputEvent) -> DesyncChoice {
        match event {
            InputEvent::Key(Key::Enter) => DesyncChoice::Restart,
            InputEvent::Key(Key::Escape) => DesyncChoice::Quit,
            InputEvent::MouseClick(x, y) => {
                if self.restart_rect().contains(x, y) {
                    DesyncChoice::Restart
                } else if self.quit_rect().contains(x, y) {
                    DesyncChoice::Quit
                } else {
                    DesyncChoice::None
                }
            }
            _ => DesyncChoice::None,
        }
    }

    /// Draws the popup: `HELPFRAM`, the centered caption, `Restart` and `Quit`.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        help: Option<&crate::helpmenu::HelpMenuAssets>,
        transfer: Option<&crate::transfermenu::TransferMenuAssets>,
        fallback: Option<UiPalette>,
    ) -> u32 {
        let window = self.window_rect();
        let background: Option<&BigImage> = help.and_then(|assets| assets.background.as_ref());
        let Some(palette) = background.map(UiPalette::from_big_image).or(fallback) else {
            return 0;
        };
        let font = GnwFontId::Font5.font();
        let mut painted = 0;

        if let Some(background) = background {
            painted += draw_big_image_at(
                frame,
                background,
                &palette,
                (window.ulx, window.uly),
                window,
            );
        } else {
            frame.fill_rect(window, palette.rgba(0x22));
            painted += 1;
        }

        // `Text_TextBox(..., 265, 175, GNW_TEXT_OUTLINE | 0xFF, center_align = false)`.
        let block = font.height() * self.lines.len() as i32;
        let mut y = window.uly + CONFIRM_TEXT.uly;
        if block < CONFIRM_TEXT.height {
            y += (CONFIRM_TEXT.height - block) / 2;
        }
        for line in &self.lines {
            painted += draw_text_gnw(
                frame,
                window.ulx + CONFIRM_TEXT.ulx,
                y,
                font,
                line,
                palette.rgba(0xFF),
            )
            .max(0) as u32;
            y += font.height();
        }

        // `Quit` (`XFRCAN_U/D`) and `Restart` (`HELPOK_U/D`) — `desyncmenu.cpp:32-33`.
        let quit = self.quit_rect();
        match transfer.and_then(|assets| assets.cancel.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    quit,
                    QUIT_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(quit, palette.rgba(0x17));
                painted += 1;
            }
        }

        let restart = self.restart_rect();
        match help.and_then(|assets| assets.done.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    restart,
                    RESTART_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(restart, palette.rgba(0x17));
                painted += 1;
            }
        }

        painted
    }
}

/// Local window rectangle → frame coordinates.
fn offset(rect: PixelRect, window: PixelRect) -> PixelRect {
    PixelRect::new(
        window.ulx + rect.ulx,
        window.uly + rect.uly,
        rect.width,
        rect.height,
    )
}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

// The popup is UI state of a running match, never part of the snapshot/CRC, so it
// lives on the dispatcher-agnostic `App<D>` surface (stage C §2).
impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// The open desync popup, if any.
    pub fn desync_menu(&self) -> Option<&DesyncMenu> {
        self.desync_menu.as_ref()
    }

    /// Opens the popup — `DesyncMenu_Menu` (`menu.cpp:2505-2511`) after the CRC-45
    /// mismatch and the 23/24/49 audit (`game_loop.rs`).
    ///
    /// Returns `false` when a popup is already open. Opening it does not touch the
    /// simulation: the lockstep loop is already blocked between turns.
    pub fn open_desync_menu(&mut self) -> bool {
        if self.desync_menu.is_some() {
            return false;
        }

        self.desync_menu = Some(DesyncMenu::new().with_area(self.map_rect()));
        self.play_sfx(crate::sfx::Sfx::Button);
        true
    }

    /// Input in the popup. A choice closes it: `Restart` is remembered for the
    /// session driver ([`Self::take_desync_choice`]) and `Quit` is returned to the
    /// caller as a leave.
    pub fn desync_input(&mut self, event: InputEvent) -> DesyncChoice {
        let Some(menu) = self.desync_menu.take() else {
            return DesyncChoice::None;
        };
        let choice = menu.input(event);

        match choice {
            DesyncChoice::None => {
                self.desync_menu = Some(menu);
            }
            DesyncChoice::Restart => {
                // `Remote_SendNetPacket_Signal(REMOTE_PACKET_51, …)` is sent by the
                // session driver, which owns the transport.
                self.desync_choice = Some(DesyncChoice::Restart);
                self.desync_restart_requested = true;
                self.play_sfx(crate::sfx::Sfx::Done);
            }
            DesyncChoice::Quit => {
                self.desync_choice = Some(DesyncChoice::Quit);
                self.play_sfx(crate::sfx::Sfx::Cancel);
            }
        }

        choice
    }

    /// Takes the player's answer (the session driver reacts to it).
    pub fn take_desync_choice(&mut self) -> Option<DesyncChoice> {
        self.desync_choice.take()
    }

    /// Whether a choice is pending (the driver must not draw the popup as still open).
    pub fn desync_choice_pending(&self) -> bool {
        self.desync_choice.is_some()
    }

    /// Whether the player chose `Restart` (the session driver sent packet 51 and
    /// ended the lockstep loop). The driver reads it after the session returns.
    pub fn desync_restart_requested(&self) -> bool {
        self.desync_restart_requested
    }

    /// A peer sent packet 51: `Remote_CheckRestartAfterDesyncEvent` — the popup
    /// treats it as `Enter`, so the local client restarts together with the peer.
    pub fn desync_peer_restart(&mut self) {
        if self.desync_menu.is_none() {
            self.desync_menu = Some(DesyncMenu::new().with_area(self.map_rect()));
        }
        self.desync_choice = Some(DesyncChoice::Restart);
        self.desync_restart_requested = true;
    }
}

#[cfg(test)]
#[path = "desyncmenu_tests.rs"]
mod tests;
