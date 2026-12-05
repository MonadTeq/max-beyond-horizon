//! The confirmation dialog of save and load, and its choices.
//!
//! Split from `saveload` under HR-2.2; behaviour-neutral.

use super::*;

/// What the quick save/load confirmation will do after `OK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveConfirmAction {
    /// Write the current match into the slot under the existing save name
    /// (`GameManager_SaveLoadGame(true)`, `game_manager.cpp:4056`).
    Save {
        /// Slot number (from 1).
        slot: i32,
        /// The name already stored in the slot (`save_file_info.save_name`).
        name: String,
    },
    /// Load the slot (`GameManager_SaveLoadGame(false)`, `game_manager.cpp:4067`).
    Load {
        /// Slot number (from 1).
        slot: i32,
    },
}

/// Choice made in the `OKCancelMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    /// The window stays open.
    None,
    /// `OK`/`Enter`.
    Ok,
    /// `Cancel`/`Esc`.
    Cancel,
}

/// Modal `OKCancelMenu` of the quick save/load (`okcancelmenu.cpp`).
///
/// C++ `GameManager_SaveLoadGame` reads the last slot
/// (`SaveLoadMenu_SaveSlot`), takes the save name from the slot's file and asks
/// `OKCancelMenu_Menu("OK to save file?\n<file>\n\"<name>\"")`; `OK` writes into
/// the same slot, `Cancel` does nothing. The window is a `HELPFRAM` popup with
/// the caption area (20, 14, 265, 175), `Cancel` (85, 193) and `OK` (155, 193).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveConfirm {
    action: SaveConfirmAction,
    lines: Vec<String>,
}

impl SaveConfirm {
    /// Confirmation of `action` with the C++ caption `caption` (the lines are
    /// wrapped by [`CONFIRM_TEXT`] width, `\n` is a hard break).
    pub fn new(action: SaveConfirmAction, caption: &str) -> Self {
        Self {
            action,
            lines: wrap_gnw_text(caption, CONFIRM_TEXT.width),
        }
    }

    /// The action `OK` performs.
    pub const fn action(&self) -> &SaveConfirmAction {
        &self.action
    }

    /// Caption lines.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Window rectangle — `Window(HELPFRAM, GameManager_GetDialogWindowCenterMode())`.
    pub fn window_rect(&self) -> PixelRect {
        crate::helpmenu::HelpPlacement::Game.rect()
    }

    /// `OK` in the frame.
    pub fn ok_rect(&self) -> PixelRect {
        offset_rect(CONFIRM_OK, self.window_rect())
    }

    /// `Cancel` in the frame.
    pub fn cancel_rect(&self) -> PixelRect {
        offset_rect(CONFIRM_CANCEL, self.window_rect())
    }

    /// Keys/clicks: `Enter` — `OK`, `Esc` — `Cancel` (`okcancelmenu.cpp:53-57`).
    pub fn input(&self, event: InputEvent) -> ConfirmChoice {
        match event {
            InputEvent::Key(Key::Enter) => ConfirmChoice::Ok,
            InputEvent::Key(Key::Escape) => ConfirmChoice::Cancel,
            InputEvent::MouseClick(x, y) => {
                if self.ok_rect().contains(x, y) {
                    ConfirmChoice::Ok
                } else if self.cancel_rect().contains(x, y) {
                    ConfirmChoice::Cancel
                } else {
                    ConfirmChoice::None
                }
            }
            _ => ConfirmChoice::None,
        }
    }

    /// Draws the popup: `HELPFRAM`, the centered caption, `Cancel` and `OK`.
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

        // `Text_TextBox(..., 265, 175, GNW_TEXT_OUTLINE | 0xFF, center)`: the block
        // is centered vertically while it is below a page and each line is centered.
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

        let cancel = self.cancel_rect();
        match transfer.and_then(|assets| assets.cancel.as_ref()) {
            Some(pair) => {
                painted += draw_image_button(
                    frame,
                    &palette,
                    pair.image(false),
                    pair.image(true),
                    cancel,
                    CONFIRM_CANCEL_LABEL,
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
                    CONFIRM_OK_LABEL,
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

/// Local popup rectangle → frame coordinates.
pub(crate) fn offset_rect(rect: PixelRect, window: PixelRect) -> PixelRect {
    PixelRect::new(
        window.ulx + rect.ulx,
        window.uly + rect.uly,
        rect.width,
        rect.height,
    )
}

/// C++ caption `_(e285)`/`_(470e)`: `"OK to save file?\n%s\n\"%s\""`.
pub(crate) fn confirm_caption(prefix: &str, file_name: &str, save_name: &str) -> String {
    format!("{prefix}\n{file_name}\n\"{save_name}\"")
}
