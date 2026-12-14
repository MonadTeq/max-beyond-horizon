//! Chat window — the C++ `ChatMenu` (`chatmenu.cpp`), window `CHATWNDO` 430×164.
//!
//! # Oracle
//!
//! `ChatMenu::ChatMenu(uint16_t team)` (`chatmenu.cpp:39-123`) opens
//! `Window(CHATWNDO, WINDOW_MAIN_MAP)` — the 430×164 picture centered in the map
//! area at `(189, 160)`. Its controls:
//!
//! * `Send` (`CHTSND_U/D` 65×23 at `(229, 125)`, caption `_(f6f4)`, `Enter`);
//! * `Cancel` (`CHTCAN_U/D` 63×23 at `(139, 125)`, caption `_(0de3)`, `Esc`);
//! * `Help` (`CHTHLP_U/D` 27×23 at `(202, 125)`, `?`, `CHAT_MENU_SETUP`);
//! * four team targets (`CHTRED/GREEN/BLUE/GRAY_U/D` 31×27) at
//!   `(25,14)`, `(222,14)`, `(25,49)`, `(222,49)` — enabled only for a
//!   `TEAM_TYPE_REMOTE` team (`:97-112`); their rest state is
//!   `GameManager_MultiChatTargets[i]` (all `1` initially,
//!   `game_manager.cpp:2972-2974`);
//! * a `TextEdit` at `(25, 87)` 380×25 over a `char text[60]` buffer (`:115`).
//!
//! `DrawMessage` (`:211-246`) prints the four remote team names at
//! `(66/262, 22/57)` in `0xFF` when toggled, else `COLOR_RED`.
//!
//! `ProcessKey` (`:139-209`): `Enter` accepts the edit and, for every toggled team,
//! `Remote_SendNetPacket_18(team, i, text)` — the target is **transport-level**
//! (unicast to that team's node, `remote.cpp:2656-2685`) — then logs
//! `MessageManager_AddMessage(text, LIPS)`; `Esc` closes.
//!
//! # Port note on the wire
//!
//! The port's lockstep transport is a host-relay star (`HostIo` has broadcast
//! sends only), so the command is submitted once and the relay delivers it to the
//! peers; the target mask still gates the send exactly like the oracle (an empty
//! selection sends nothing). Per-team node addressing is a transport item, not a
//! property of the window — see `docs/analysis/port-4-screens-oracle.md` §3.
//!
//! # Reachability
//!
//! The oracle opens the window from the in-game Chat button
//! (`GameManager_MenuClickChatGoalButton`, `game_manager.cpp:3898-3916`): in a
//! network game — `ChatMenu_Menu(GameManager_PlayerTeam)`, in single player the
//! same button shows the mission goal box. The port wires the `Chat` panel button
//! to [`crate::App::open_chat_menu`] in a lockstep match; the single-player path
//! logs the mission-goal fallback. The HUD input line (`T`/`Enter`) is unchanged.

use max_assets::image::BigImage;
use max_core::team::TeamId;
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{draw_text_gnw, GnwFontId};

use crate::menu::{draw_big_image_at, draw_image_button, MenuButtonPair};
use crate::panels::UiPalette;
use crate::ui::{InputEvent, Key};

mod assets;

pub use self::assets::ChatMenuAssets;

/// The `CHATWNDO` picture size.
pub const WINDOW_SIZE: (i32, i32) = (430, 164);
/// The window in the frame: `Window(CHATWNDO, WINDOW_MAIN_MAP)` centered in
/// `MAIN_MAP` = `(180, 18)` 448×448.
pub const WINDOW_RECT: PixelRect = PixelRect::new(
    180 + (448 - WINDOW_SIZE.0) / 2,
    18 + (448 - WINDOW_SIZE.1) / 2,
    WINDOW_SIZE.0,
    WINDOW_SIZE.1,
);

/// `Send` (`CHTSND_U/D`, 65×23 at local `(229, 125)`).
pub const SEND_RECT: PixelRect = PixelRect::new(229, 125, 65, 23);
/// `Cancel` (`CHTCAN_U/D`, 63×23 at local `(139, 125)`).
pub const CANCEL_RECT: PixelRect = PixelRect::new(139, 125, 63, 23);
/// `Help` (`CHTHLP_U/D`, 27×23 at local `(202, 125)`).
pub const HELP_RECT: PixelRect = PixelRect::new(202, 125, 27, 23);
/// Team target buttons (`CHTRED/GREEN/BLUE/GRAY_U/D`, 31×27).
pub const TEAM_RECTS: [PixelRect; 4] = [
    PixelRect::new(25, 14, 31, 27),
    PixelRect::new(222, 14, 31, 27),
    PixelRect::new(25, 49, 31, 27),
    PixelRect::new(222, 49, 31, 27),
];
/// Team-name text boxes: `Text_TextBox(..., team_ulx, team_uly, 130, 10, …)`.
pub const TEAM_TEXT_RECTS: [PixelRect; 4] = [
    PixelRect::new(66, 22, 130, 10),
    PixelRect::new(262, 22, 130, 10),
    PixelRect::new(66, 57, 130, 10),
    PixelRect::new(262, 57, 130, 10),
];
/// The `TextEdit` field (`chatmenu.cpp:115`): local `(25, 87)` 380×25.
pub const TEXT_RECT: PixelRect = PixelRect::new(25, 87, 380, 25);
/// `char text[60]` (`chatmenu.cpp:49`).
pub const TEXT_MAX: usize = 59;
/// `Send` caption `_(f6f4)`.
pub const SEND_LABEL: &str = "Send";
/// `Cancel` caption `_(0de3)`.
pub const CANCEL_LABEL: &str = "Cancel";
/// `COLOR_RED` — the team name when the target is off.
pub const TEAM_OFF_COLOR: u8 = 0x01;
/// `0xFF` — the team name when the target is on.
pub const TEAM_ON_COLOR: u8 = 0xFF;
/// The edit text color (`textedit.cpp:40`, `0xA2`).
pub const TEXT_COLOR: u8 = 0xA2;

/// What the window decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatAction {
    /// The window stays open.
    None,
    /// `Cancel`/`Esc`/`GameManager_RequestMenuExit` — close without sending.
    Cancel,
    /// `Help` (`?`) — the `CHAT_MENU_SETUP` help window.
    Help,
    /// `Enter`/`Send` — the text and the toggled targets (0..=3, remote teams only).
    Send {
        /// The accepted text (`char text[60]`).
        text: String,
        /// Team slots to send to.
        targets: Vec<u8>,
    },
}

/// In-game chat window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMenu {
    /// The sender team (`ChatMenu_Menu(GameManager_PlayerTeam)`).
    pub team: TeamId,
    /// `TextEdit` buffer.
    pub text: String,
    /// `GameManager_MultiChatTargets`: per team slot, `true` — target on.
    pub targets: [bool; 4],
    /// Team names (`menu_team_name_setting`), drawn only for remote teams.
    pub names: [String; 4],
    /// Team slot is `TEAM_TYPE_REMOTE` — the button is enabled.
    pub remote: [bool; 4],
    /// Map window the window is centered in (`MAIN_MAP` natively, the wide map
    /// rect in widescreen).
    area: PixelRect,
}

impl ChatMenu {
    /// The window with the four targets defaulted on
    /// (`GameManager_MultiChatTargets` = all `1`).
    pub fn new(team: TeamId, names: [String; 4], remote: [bool; 4]) -> Self {
        Self {
            team,
            text: String::new(),
            targets: [true; 4],
            names,
            remote,
            area: max_render::layout::MAIN_MAP,
        }
    }

    /// Centers the window in an explicit map window (widescreen W1).
    pub fn with_area(mut self, area: PixelRect) -> Self {
        self.area = area;
        self
    }

    /// Window rectangle in the frame: centered in the resolved map window.
    pub fn window_rect(&self) -> PixelRect {
        PixelRect::new(
            self.area.ulx + (self.area.width - WINDOW_SIZE.0) / 2,
            self.area.uly + (self.area.height - WINDOW_SIZE.1) / 2,
            WINDOW_SIZE.0,
            WINDOW_SIZE.1,
        )
    }

    /// Control under `(x, y)` (frame pixels) — the GNW press/release token.
    pub fn control_at(&self, x: i32, y: i32) -> Option<u8> {
        let window = self.window_rect();

        if !window.contains(x, y) {
            return None;
        }

        let local = (x - window.ulx, y - window.uly);

        if SEND_RECT.contains(local.0, local.1) {
            return Some(1);
        }
        if CANCEL_RECT.contains(local.0, local.1) {
            return Some(2);
        }
        if HELP_RECT.contains(local.0, local.1) {
            return Some(3);
        }
        for (team, rect) in TEAM_RECTS.iter().enumerate() {
            if rect.contains(local.0, local.1) {
                return Some(10 + team as u8);
            }
        }

        None
    }

    /// Handles one input event.
    pub fn input(&mut self, event: InputEvent) -> ChatAction {
        match event {
            InputEvent::Key(Key::Enter) => self.send_action(),
            InputEvent::Key(Key::Escape) => ChatAction::Cancel,
            InputEvent::Key(Key::Backspace) => {
                self.text.pop();

                ChatAction::None
            }
            InputEvent::Key(Key::Char(character)) => {
                // `TextEdit` accepts printable characters into the 60-byte buffer;
                // an empty Enter is not sent (`Remote_SendNetPacket_18` returns on
                // `message[0] == '\0'`).
                if (character.is_ascii_graphic() || character == ' ') && self.text.len() < TEXT_MAX
                {
                    self.text.push(character);
                }

                ChatAction::None
            }
            InputEvent::MouseClick(x, y) => match self.control_at(x, y) {
                Some(1) => self.send_action(),
                Some(2) => ChatAction::Cancel,
                Some(3) => ChatAction::Help,
                Some(slot @ 10..=13) => {
                    let team = usize::from(slot - 10);

                    // Only a remote team's button is enabled (`chatmenu.cpp:97-112`).
                    if self.remote[team] {
                        self.targets[team] = !self.targets[team];
                    }

                    ChatAction::None
                }
                _ => ChatAction::None,
            },
            InputEvent::MouseMove(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..)
            | InputEvent::Key(_) => ChatAction::None,
        }
    }

    /// The accepted text and the toggled remote teams; `None` — an empty line.
    fn send_action(&mut self) -> ChatAction {
        let text = std::mem::take(&mut self.text);

        if text.is_empty() {
            return ChatAction::Cancel;
        }

        let targets = (0..4)
            .filter(|team| self.remote[*team] && self.targets[*team])
            .map(|team| team as u8)
            .collect();

        ChatAction::Send { text, targets }
    }

    /// Draws the window over the map.
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: Option<&ChatMenuAssets>) -> u32 {
        let background = assets.and_then(|assets| assets.background.as_ref());
        let Some(palette) = background.map(UiPalette::from_big_image) else {
            return 0;
        };
        let Some(assets) = assets else {
            return 0;
        };
        let font = GnwFontId::Font5.font();
        let mut painted = 0;
        let window = self.window_rect();

        if let Some(background) = background {
            painted += draw_big_image_at(
                frame,
                background,
                &palette,
                (window.ulx, window.uly),
                window,
            );
        }

        // `Send`/`Cancel`/`Help` (`chatmenu.cpp:71-73`).
        painted += draw_pair(
            frame,
            &palette,
            assets.send.as_ref(),
            SEND_RECT,
            window,
            SEND_LABEL,
            false,
        );
        painted += draw_pair(
            frame,
            &palette,
            assets.cancel.as_ref(),
            CANCEL_RECT,
            window,
            CANCEL_LABEL,
            false,
        );
        painted += draw_pair(
            frame,
            &palette,
            assets.help.as_ref(),
            HELP_RECT,
            window,
            "",
            false,
        );

        // The four team targets and their names (`DrawMessage`, `:211-246`). A
        // disabled (non-remote) button keeps its released picture and has no name.
        for (team, rect) in TEAM_RECTS.iter().enumerate() {
            let pair = assets.team(team);
            let pressed = self.remote[team] && self.targets[team];
            painted += draw_pair(frame, &palette, pair, *rect, window, "", pressed);

            if self.remote[team] {
                let text_rect = TEAM_TEXT_RECTS[team];
                let color = if self.targets[team] {
                    TEAM_ON_COLOR
                } else {
                    TEAM_OFF_COLOR
                };
                let name = self.names[team].as_str();
                let width = font.text_width(name);
                let x = window.ulx + text_rect.ulx + (text_rect.width - width) / 2;
                let y = window.uly + text_rect.uly;

                painted +=
                    draw_text_gnw(frame, x, y, font, name, palette.rgba(color)).max(0) as u32;
            }
        }

        // The `TextEdit` line: the accepted text (and the caret while the field is
        // open — `EnterTextEditField` in the constructor).
        let text_x = window.ulx + TEXT_RECT.ulx + 2;
        let text_y = window.uly + TEXT_RECT.uly + (TEXT_RECT.height - font.height()) / 2;
        let mut clipped = self.text.clone();
        while !clipped.is_empty() && font.text_width(&clipped) > TEXT_RECT.width - 6 {
            clipped.pop();
        }

        if !clipped.is_empty() {
            painted += draw_text_gnw(
                frame,
                text_x,
                text_y,
                font,
                &clipped,
                palette.rgba(TEXT_COLOR),
            )
            .max(0) as u32;
        }

        let caret_x = text_x + font.text_width(&clipped);
        for row in 0..font.height() {
            if frame.set(caret_x, text_y + row, palette.rgba(0xFF)) {
                painted += 1;
            }
        }

        painted
    }
}

/// Draws one image button at a window-local rectangle.
#[allow(clippy::too_many_arguments)]
fn draw_pair(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    window: PixelRect,
    label: &str,
    pressed: bool,
) -> u32 {
    let frame_rect = PixelRect::new(
        window.ulx + rect.ulx,
        window.uly + rect.uly,
        rect.width,
        rect.height,
    );

    let Some(pair) = pair else {
        frame.fill_rect(frame_rect, palette.rgba(0x17));

        return 1;
    };

    draw_image_button(
        frame,
        palette,
        pair.image(pressed),
        pair.image(true),
        frame_rect,
        label,
        false,
    )
}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

impl<D: max_core::universe::Dispatcher> crate::App<D> {
    /// The open chat window, if any.
    pub fn chat_menu(&self) -> Option<&ChatMenu> {
        self.chat_menu.as_ref()
    }

    /// Opens the `CHATWNDO` window (`ChatMenu_Menu(GameManager_PlayerTeam)`,
    /// `chatmenu.cpp:265`).
    ///
    /// Team names come from the lobby (`match_team_names`) or the local setup; a
    /// team is a valid target only when it is `TEAM_TYPE_REMOTE`
    /// (`chatmenu.cpp:97-112`).
    pub fn open_chat_menu(&mut self) -> bool {
        if self.chat_menu.is_some() {
            return false;
        }

        let mut names: [String; 4] = std::array::from_fn(|_| String::new());
        let lobby = self.match_team_names().clone();

        for team in 0..4 {
            names[team] = if !lobby[team].is_empty() {
                lobby[team].clone()
            } else {
                match self.local() {
                    Some(local) => local.setup.display_name(max_core::team::TeamId(team as u8)),
                    None => crate::hotseat::team_display_name(max_core::team::TeamId(team as u8))
                        .to_string(),
                }
            };
        }

        let remote: [bool; 4] = std::array::from_fn(|team| {
            self.state_ref()
                .teams()
                .get(team)
                .is_some_and(|info| info.team_type == max_core::team::TeamKind::Remote)
        });

        self.chat_menu =
            Some(ChatMenu::new(self.player_team(), names, remote).with_area(self.map_rect()));
        true
    }

    /// Input in the chat window; a `Send`/`Cancel` closes it.
    pub fn chat_menu_input(&mut self, event: InputEvent) -> ChatAction {
        let Some(mut menu) = self.chat_menu.take() else {
            return ChatAction::None;
        };
        let action = menu.input(event);

        match action {
            ChatAction::None => {
                self.chat_menu = Some(menu);
            }
            ChatAction::Help => {
                self.chat_menu = Some(menu);
                self.open_help(crate::helpmenu::HelpSection::Chat);
            }
            ChatAction::Cancel => {
                self.play_sfx(crate::sfx::Sfx::Cancel);
            }
            ChatAction::Send { .. } => {
                self.play_sfx(crate::sfx::Sfx::Done);
            }
        }

        action
    }

    /// Closes the chat window without an action (`GameManager_RequestMenuExit`).
    pub fn close_chat_menu(&mut self) {
        self.chat_menu = None;
    }
}

#[cfg(test)]
#[path = "chatmenu_tests.rs"]
mod tests;
