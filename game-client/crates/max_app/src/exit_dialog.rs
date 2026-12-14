//! Match-exit confirmation — the `OKCancelMenu` of the `Esc` key.
//!
//! Oracle: `game_manager.cpp:5455-5480` — the `GNW_KB_KEY_ESCAPE` handler closes the
//! site selection / the command popup / the message box first, then asks
//! `OKCancelMenu_Menu(_(d2f1))` and only a **true** result leaves the match
//! (`GameManager_GameState = GAME_STATE_3_MAIN_MENU`). `OKCancelMenu`
//! (`okcancelmenu.cpp`) is a `HELPFRAM` popup with the caption area and the
//! `Cancel` (`XFRCAN_U/D`, 64×24) and `OK` (`HELPOK_U/D`, 65×24) buttons.
//!
//! # Owner specification (2026-12-01)
//!
//! * the caption is the English text [`EXIT_TEXT`]
//!   ("Are you sure you want to exit to the main menu?");
//! * two buttons, `Ok` and `Cancel`, **default = Cancel** — `Enter` acts as
//!   `Cancel` (the oracle's `OKCancelMenu` maps `Enter` to `OK`, so this is a
//!   deliberate presentation/UX decision of the owner, not an oracle mismatch);
//! * `Cancel`/`Esc` return to the match, `Ok` leaves to the main menu.
//!
//! The window is modal and pauses the local match while it is open (the C++
//! `DialogMenu::Run()`/`OKCancelMenu` loop blocks `GameManager_ProcessState`, so
//! the port stops the local ticks the same way the pause dialog does).

use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{draw_text_gnw, GnwFontId};

use crate::helpmenu::HelpPlacement;
use crate::menu::{draw_big_image_at, draw_image_button, wrap_gnw_text};
use crate::panels::UiPalette;
use crate::saveload::{CONFIRM_CANCEL, CONFIRM_OK, CONFIRM_TEXT};
use crate::ui::{InputEvent, Key};

/// Caption of the exit confirmation (owner specification, English).
pub const EXIT_TEXT: &str = "Are you sure you want to exit to the main menu?";

/// `Cancel` button label (`_(b3eb)`, `okcancelmenu.cpp:31`).
pub const CANCEL_LABEL: &str = "Cancel";
/// `OK` button label (`_(ae0b)`, `okcancelmenu.cpp:30`).
pub const OK_LABEL: &str = "OK";

/// What the dialog input decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitChoice {
    /// The window stays open.
    None,
    /// `Ok` — leave the match for the main menu.
    Ok,
    /// `Cancel`/`Esc`/`Enter` (the default button) — return to the match.
    Cancel,
}

/// Modal confirmation of leaving the match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitDialog {
    /// Caption lines (wrapped by the `HELPFRAM` caption area).
    lines: Vec<String>,
    /// Map window the dialog is centered in (`None` — native placement).
    area: Option<PixelRect>,
}

impl Default for ExitDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl ExitDialog {
    /// The dialog with the owner's caption.
    pub fn new() -> Self {
        Self {
            lines: wrap_gnw_text(EXIT_TEXT, CONFIRM_TEXT.width),
            area: None,
        }
    }

    /// Centers the dialog in an explicit map window (widescreen W1).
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

    /// Window rectangle — `Window(HELPFRAM, GameManager_GetDialogWindowCenterMode())`.
    pub fn window_rect(&self) -> PixelRect {
        match self.area {
            Some(area) => crate::helpmenu::centered_help_rect(area),
            None => HelpPlacement::Game.rect(),
        }
    }

    /// `OK` in the frame (`HELPOK_U/D`, local (155, 193)).
    pub fn ok_rect(&self) -> PixelRect {
        offset(CONFIRM_OK, self.window_rect())
    }

    /// `Cancel` in the frame (`XFRCAN_U/D`, local (85, 193)).
    pub fn cancel_rect(&self) -> PixelRect {
        offset(CONFIRM_CANCEL, self.window_rect())
    }

    /// Whether `(x, y)` is one of the two buttons (`gnw_modal_event` control map).
    pub fn control_at(&self, x: i32, y: i32) -> Option<PixelRect> {
        if self.ok_rect().contains(x, y) {
            return Some(self.ok_rect());
        }
        if self.cancel_rect().contains(x, y) {
            return Some(self.cancel_rect());
        }

        None
    }

    /// Keys and clicks.
    ///
    /// * `Enter` — the **default** button, `Cancel` (owner specification);
    /// * `Esc` — `Cancel`;
    /// * a click on `Ok`/`Cancel` — that button (the caller has already turned a
    ///   release over the pressed button into [`InputEvent::MouseClick`],
    ///   `crate::press::released_in` through `gnw_modal_event`).
    pub fn input(&self, event: InputEvent) -> ExitChoice {
        match event {
            InputEvent::Key(Key::Enter) | InputEvent::Key(Key::Escape) => ExitChoice::Cancel,
            InputEvent::MouseClick(x, y) => {
                if self.ok_rect().contains(x, y) {
                    ExitChoice::Ok
                } else if self.cancel_rect().contains(x, y) {
                    ExitChoice::Cancel
                } else {
                    ExitChoice::None
                }
            }
            _ => ExitChoice::None,
        }
    }

    /// Draws the popup: `HELPFRAM`, the centered caption, `Cancel` and `OK`.
    ///
    /// Same asset set as the quick save/load [`crate::saveload::SaveConfirm`]
    /// (`HELPFRAM` background + `HELPOK`/`XFRCAN` buttons); the fallback paints
    /// flat rectangles with the window palette, so the dialog is visible without
    /// the game data, like the other GNW windows.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        help: Option<&crate::helpmenu::HelpMenuAssets>,
        transfer: Option<&crate::transfermenu::TransferMenuAssets>,
        fallback: Option<UiPalette>,
    ) -> u32 {
        let window = self.window_rect();
        let background = help.and_then(|assets| assets.background.as_ref());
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

        // `Text_TextBox(..., 265, 175, GNW_TEXT_OUTLINE | 0xFF, center)`.
        let block = font.height() * self.lines.len() as i32;
        let mut y = window.uly + CONFIRM_TEXT.uly;
        if block < CONFIRM_TEXT.height {
            y += (CONFIRM_TEXT.height - block) / 2;
        }
        for line in &self.lines {
            let width = font.text_width(line).min(CONFIRM_TEXT.width);
            let x = window.ulx + CONFIRM_TEXT.ulx + (CONFIRM_TEXT.width - width) / 2;
            painted += draw_text_gnw(frame, x, y, font, line, palette.rgba(0xFF)).max(0) as u32;
            y += font.height();
        }

        // `Cancel` (the default button) and `OK` — `okcancelmenu.cpp:30-31`.
        let cancel = self.cancel_rect();
        match transfer.and_then(|assets| assets.cancel.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    cancel,
                    CANCEL_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(cancel, palette.rgba(0x17));
                painted += 1;
            }
        }

        let ok = self.ok_rect();
        match help.and_then(|assets| assets.done.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    ok,
                    OK_LABEL,
                    false,
                );
            }
            None => {
                frame.fill_rect(ok, palette.rgba(0x17));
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

#[cfg(test)]
#[path = "exit_dialog_tests.rs"]
mod tests;
