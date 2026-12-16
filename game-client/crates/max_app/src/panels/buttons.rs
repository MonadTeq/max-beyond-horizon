//! Panel buttons, their states and the small status/stat icons.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// A panel toggle or a button handled by the chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelButton {
    /// Files button (17,4) 67×18.
    Files,
    /// Preferences button (86,4) 67×18.
    Preferences,
    /// End Turn button (390,2) 72×21 (extends onto the map).
    EndTurn,
    /// Play (146,123) 19×18.
    Play,
    /// Pause (146,143) 19×19.
    Pause,
    /// Center (4,227) 20×23.
    Center,
    /// Lock (32,227) 20×22.
    Lock,
    /// Prev (60,228) 38×22.
    Prev,
    /// Done (99,228) 26×22.
    Done,
    /// Next (125,228) 38×22.
    Next,
    /// Help (21,250) 25×24.
    Help,
    /// Reports (51,252) 48×19.
    Reports,
    /// Chat (102,252) 48×19.
    Chat,
    /// Minimap `2x` button (136,387) 27×26.
    Minimap2x,
    /// Minimap `TNT` button (136,413) 27×27.
    MinimapTnt,
    /// Zoom `+` button (2,275) 18×14.
    ZoomPlus,
    /// Zoom slider (20,275) 130×14.
    ZoomSlider,
    /// Zoom `−` button (150,275) 20×14.
    ZoomMinus,
    /// Survey toggle.
    Survey,
    /// Status toggle.
    Status,
    /// Colors toggle.
    Colors,
    /// Hits toggle.
    Hits,
    /// Ammo toggle.
    Ammo,
    /// Range toggle.
    Range,
    /// Scan toggle.
    Scan,
    /// Grid toggle.
    Grid,
    /// Names toggle.
    Names,
}

impl PanelButton {
    /// All buttons in hit-test order.
    pub const ALL: [Self; 27] = [
        Self::Files,
        Self::Preferences,
        Self::EndTurn,
        Self::Play,
        Self::Pause,
        Self::Center,
        Self::Lock,
        Self::Prev,
        Self::Done,
        Self::Next,
        Self::Help,
        Self::Reports,
        Self::Chat,
        Self::Minimap2x,
        Self::MinimapTnt,
        Self::ZoomPlus,
        Self::ZoomSlider,
        Self::ZoomMinus,
        Self::Survey,
        Self::Status,
        Self::Colors,
        Self::Hits,
        Self::Ammo,
        Self::Range,
        Self::Scan,
        Self::Grid,
        Self::Names,
    ];

    /// The nine grid toggles (left column → right).
    pub const TOGGLES: [Self; 9] = [
        Self::Survey,
        Self::Status,
        Self::Colors,
        Self::Hits,
        Self::Ammo,
        Self::Range,
        Self::Scan,
        Self::Grid,
        Self::Names,
    ];

    /// Button rectangle in the window (inclusive `windows[]` coordinates → sizes).
    pub const fn rect(self) -> PixelRect {
        match self {
            Self::Files => layout::FILES_BUTTON,
            Self::Preferences => layout::PREFS_BUTTON,
            Self::EndTurn => layout::END_TURN_BUTTON,
            Self::Play => layout::PLAY_BUTTON,
            Self::Pause => layout::PAUSE_BUTTON,
            Self::Center => layout::CENTER_BUTTON,
            Self::Lock => layout::LOCK_BUTTON,
            Self::Prev => layout::PREV_BUTTON,
            Self::Done => layout::DONE_BUTTON,
            Self::Next => layout::NEXT_BUTTON,
            Self::Help => layout::HELP_BUTTON,
            Self::Reports => layout::REPORTS_BUTTON,
            Self::Chat => layout::CHAT_BUTTON,
            Self::Minimap2x => layout::MINIMAP_2X,
            Self::MinimapTnt => layout::MINIMAP_TNT,
            Self::ZoomPlus => layout::ZOOM_PLUS,
            Self::ZoomSlider => layout::ZOOM_SLIDER_BUTTON,
            Self::ZoomMinus => layout::ZOOM_MINUS,
            Self::Survey => layout::SURVEY_BUTTON,
            Self::Status => layout::STATUS_BUTTON,
            Self::Colors => layout::COLORS_BUTTON,
            Self::Hits => layout::HITS_BUTTON,
            Self::Ammo => layout::AMMO_BUTTON,
            Self::Range => layout::RANGE_BUTTON,
            Self::Scan => layout::SCAN_BUTTON,
            Self::Grid => layout::GRID_BUTTON,
            Self::Names => layout::NAME_BUTTON,
        }
    }

    /// Button label (`language.json`, en-US), if the original has one.
    pub const fn caption(self) -> Option<&'static str> {
        match self {
            Self::Files => Some("Files"),
            Self::Preferences => Some("Preferences"),
            Self::EndTurn => Some("End Turn"),
            Self::Prev => Some("Prev"),
            Self::Done => Some("Done"),
            Self::Next => Some("Next"),
            Self::Reports => Some("Reports"),
            Self::Chat => Some("Chat"),
            Self::Survey => Some("Survey"),
            Self::Status => Some("Status"),
            Self::Colors => Some("Colors"),
            Self::Hits => Some("Hits"),
            Self::Ammo => Some("Ammo"),
            Self::Range => Some("Range"),
            Self::Scan => Some("Scan"),
            Self::Grid => Some("Grid"),
            Self::Names => Some("Names"),
            Self::Play
            | Self::Pause
            | Self::Center
            | Self::Lock
            | Self::Help
            | Self::Minimap2x
            | Self::MinimapTnt
            | Self::ZoomPlus
            | Self::ZoomSlider
            | Self::ZoomMinus => None,
        }
    }

    /// Caption of the chat/goal slot: `"Chat"` (`_(ea1a)`) or `"Goal"` (`_(cdbf)`)
    /// — `GameManager_MenuInitButtons` (`game_manager.cpp:7794-7800`).
    pub const fn chat_goal_caption(goal: bool) -> &'static str {
        if goal {
            "Goal"
        } else {
            "Chat"
        }
    }

    /// Label font: End Turn — FONT_5, the rest — FONT_2
    /// (`GameManager_MenuInitButtons`).
    pub const fn caption_font(self) -> GnwFontId {
        match self {
            Self::EndTurn => GnwFontId::Font5,
            _ => GnwFontId::Font2,
        }
    }

    /// Label colours `(base, outline, shadow)` of the released (`pressed == false`)
    /// or pressed/checked (`pressed == true`) picture.
    ///
    /// Oracle: `GameManager_MenuInitButtons` (`game_manager.cpp:7834-7846`) gives
    /// every button **two** `SetCaption` colours — the up image gets
    /// `FontColor(0xA2, 0xA7, 0xE6)`, the down image `FontColor(0xA2, 0xA3, 0x24)`;
    /// End Turn gets `FontColor(0xA0, 0xA2, 0xE6)` for both (its down image is
    /// replaced by the team-coloured baked label, `game_manager.cpp:7860-7883`).
    /// `Button::SetCaption` (`button.cpp:412-449`) bakes the label into both image
    /// buffers, so the port has to switch the colours together with the picture.
    pub const fn caption_colors(self, pressed: bool) -> (u8, u8, u8) {
        match self {
            Self::EndTurn => (END_TURN_TEXT, END_TURN_OUTLINE, SHADOW),
            _ if pressed => (TEXT, CAPTION_OUTLINE_DOWN, CAPTION_SHADOW_DOWN),
            _ => (TEXT, CAPTION_OUTLINE, SHADOW),
        }
    }

    /// Label offset `(x, y)` — `GameManager_MenuItemLabelOffsets`
    /// (game_manager.cpp:275-278), 1:1 by the GameManager_MenuItems index.
    ///
    /// C++ `Button::SetCaption(caption, x, y, …)` (`button.cpp:412`) builds
    /// the rectangle `{0, 0, width - x, height - y}` and centers the text **in
    /// it**: horizontal — `Text_TextLine` (`text.cpp:772`) by `width - x`,
    /// vertical — `uly_caption = ((height - y) - Text_GetHeight()) / 2 + y`.
    /// So both offsets shrink the centering area rather than shifting it.
    pub const fn caption_offset(self) -> (i32, i32) {
        match self {
            Self::Files | Self::Preferences => (0, 2),
            Self::Prev => (-10, 2),
            Self::Next => (10, 2),
            Self::Done | Self::Reports | Self::Chat => (0, 3),
            Self::Colors | Self::Range | Self::Names => (2, 4),
            Self::Survey | Self::Status | Self::Hits | Self::Ammo | Self::Scan | Self::Grid => {
                (2, 2)
            }
            _ => (0, 0),
        }
    }

    /// Vertical label offset (`GameManager_MenuItemLabelOffsets[i].y`).
    pub const fn caption_offset_y(self) -> i32 {
        self.caption_offset().1
    }

    /// Label position in the frame — `Button::SetCaption` (`button.cpp:412-449`).
    ///
    /// `SetCaption(caption, x, y, …)` builds `Rect bounds = {0, 0, width - x,
    /// height - y}` and centers the line **inside** it: `Text_TextLine`
    /// (`text.cpp:772-783`) shifts horizontally by `(width - x - (Text_GetWidth
    /// + 1)) / 2` and `SetCaption` puts the line at `uly_caption = ((height - y)
    /// - Text_GetHeight()) / 2` (`button.cpp:433`). The offsets shrink the area;
    /// they are **not** added to the label position (adding `y` back was the
    /// former defect that pushed every label down by `y` pixels).
    pub fn caption_position(self) -> (i32, i32) {
        self.caption_position_for(self.caption().unwrap_or(""))
    }

    /// [`Self::caption_position`] for an explicit caption text — the CHAT/GOAL
    /// slot swaps its label (`"Chat"`/`"Goal"`), so the centering area follows it.
    pub fn caption_position_for(self, caption: &str) -> (i32, i32) {
        let rect = self.rect();
        let font = self.caption_font().font();
        let (offset_x, offset_y) = self.caption_offset();

        button_caption_position(rect, offset_x, offset_y, font, caption)
    }

    /// HUD toggle (`PanelButton::is_toggle`).
    pub const fn is_toggle(self) -> bool {
        matches!(
            self,
            Self::Survey
                | Self::Status
                | Self::Colors
                | Self::Hits
                | Self::Ammo
                | Self::Range
                | Self::Scan
                | Self::Grid
                | Self::Names
        )
    }
}

/// Local panel state (`HudState::panels`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PanelState {
    /// Survey pressed.
    pub survey: bool,
    /// Status pressed.
    pub status: bool,
    /// Colors pressed.
    pub colors: bool,
    /// Hits pressed.
    pub hits: bool,
    /// Ammo pressed.
    pub ammo: bool,
    /// Range pressed.
    pub range: bool,
    /// Scan pressed.
    pub scan: bool,
    /// Grid pressed.
    pub grid: bool,
    /// Names pressed.
    pub names: bool,
    /// LOCK pressed — C++ `GameManager_DisplayButtonLock` (`game_manager.cpp:184`).
    ///
    /// Latched: the button keeps its `LOCK_ON` picture while the mode is on and
    /// pins the SCAN/RANGE radii of the locked enemy units on the map
    /// (`GameManager_MenuClickLockButton`, `game_manager.cpp:3773-3790`).
    pub lock: bool,
    /// Minimap in `2x` mode.
    pub minimap_2x: bool,
    /// Minimap in `TNT` mode.
    pub minimap_tnt: bool,
    /// Cell under the cursor (for the coordinates/description at the bottom), if the mouse is on the map.
    pub cursor_grid: Option<(i16, i16)>,
    /// Remaining turn time in seconds (the timer in the top row).
    pub timer_seconds: u32,
}

impl PanelState {
    /// Whether the toggle is on.
    pub fn get(&self, button: PanelButton) -> bool {
        match button {
            PanelButton::Survey => self.survey,
            PanelButton::Status => self.status,
            PanelButton::Colors => self.colors,
            PanelButton::Hits => self.hits,
            PanelButton::Ammo => self.ammo,
            PanelButton::Range => self.range,
            PanelButton::Scan => self.scan,
            PanelButton::Grid => self.grid,
            PanelButton::Names => self.names,
            PanelButton::Lock => self.lock,
            _ => false,
        }
    }

    /// Toggles the state; returns the new value.
    pub fn toggle(&mut self, button: PanelButton) -> bool {
        let slot = match button {
            PanelButton::Survey => &mut self.survey,
            PanelButton::Status => &mut self.status,
            PanelButton::Colors => &mut self.colors,
            PanelButton::Hits => &mut self.hits,
            PanelButton::Ammo => &mut self.ammo,
            PanelButton::Range => &mut self.range,
            PanelButton::Scan => &mut self.scan,
            PanelButton::Grid => &mut self.grid,
            PanelButton::Names => &mut self.names,
            _ => return false,
        };

        *slot = !*slot;

        *slot
    }
}

/// `STATUS` overlay icons — `DrawMap_RenderStatusDisplay` (`drawmap.cpp:444`).
///
/// C++ loads them from `MAX.RES` on demand via `ResourceManager_LoadResource`
/// (`IL_DSBLD`, `IL_SPEED`, `IL_SHOTS`); the port keeps them next to the panels and
/// draws them with the STATUS button enabled (see [`crate::overlays`]).
#[derive(Debug, Clone, Default)]
pub struct StatusIcons {
    /// `IL_DSBLD` — the unit is in `ORDER_DISABLE`.
    pub disabled: Option<SimpleImage>,
    /// `IL_SPEED` — has speed (`unit->speed != 0`).
    pub speed: Option<SimpleImage>,
    /// `IL_SHOTS` — has shots (`unit->shots > 0`).
    pub shots: Option<SimpleImage>,
}

impl StatusIcons {
    /// Whether there is at least one icon (otherwise the STATUS overlay has nothing to draw).
    pub fn is_empty(&self) -> bool {
        self.disabled.is_none() && self.speed.is_none() && self.shots.is_none()
    }
}

/// Pips and icons of the statistics rows — `GameManager_DrawInfoDisplayRowIcons`
/// (`game_manager.cpp:7290-7367`) with the `SI_*`/`EI_*` resources.
///
/// Every row repeats `base` small icon images (`SI_*`, the "full" pip) and switches to
/// the paired `EI_*` image (`icon + 1` in C++) for the consumed part of the row. The
/// images are 4-19 px wide; five pips form a column block, further pips wrap into the
/// next block to the right (`i / 5`, `i % 5`).
#[derive(Debug, Clone, Default)]
pub struct StatIcons {
    pub(crate) images: std::collections::BTreeMap<&'static str, SimpleImage>,
}

impl StatIcons {
    /// All row icons of the UI-level statistics panel (`resourcetable.hpp:658-687`:
    /// `SI_HITSB`…`EI_WORK`; `SI_x + 1 = EI_x`).
    pub(crate) const NAMES: [&'static str; 28] = [
        "SI_HITSB", "EI_HITSB", "SI_HITSY", "EI_HITSY", "SI_HITSR", "EI_HITSR", "SI_AMMO",
        "EI_AMMO", "SI_RAW", "EI_RAW", "SI_FUEL", "EI_FUEL", "SI_GOLD", "EI_GOLD", "SI_LAND",
        "EI_LAND", "SI_SEA", "EI_SEA", "SI_AIR", "EI_AIR", "SI_SPEED", "EI_SPEED", "SI_SHOTS",
        "EI_SHOTS", "SI_POWER", "EI_POWER", "SI_WORK", "EI_WORK",
    ];

    /// Loads the icons from `MAX.RES`; missing ones are simply skipped.
    pub fn load(max_res: &max_assets::ResArchive) -> Self {
        let mut images = std::collections::BTreeMap::new();

        for name in Self::NAMES {
            let Ok(bytes) = max_res.read(name) else {
                continue;
            };

            if let Ok(image) = SimpleImage::decode(bytes) {
                images.insert(name, image);
            }
        }

        Self { images }
    }

    /// The `(full, empty)` pair of a row icon.
    pub(crate) fn pair(
        &self,
        normal: &'static str,
        empty: &'static str,
    ) -> Option<(&SimpleImage, &SimpleImage)> {
        Some((self.images.get(normal)?, self.images.get(empty)?))
    }

    /// Whether at least one pair is available.
    pub fn is_empty(&self) -> bool {
        self.images.len() < 2
    }
}

/// The "released/pressed" picture pair.
#[derive(Debug, Clone)]
pub struct ButtonPair {
    pub(crate) up: SimpleImage,
    pub(crate) down: SimpleImage,
}

/// Timer text color — `GameManager_DrawTurnTimer`
/// (`game_manager.cpp:2197-2213`): `turn_time <= 20` → `COLOR_RED` (`0x01`),
/// otherwise `0xA2`. Zero is red too: with the timer off C++ draws «00:00»
/// in red.
pub fn timer_color_index(seconds: u32) -> u8 {
    if seconds <= 20 {
        RED
    } else {
        TEXT
    }
}

/// Whether the End Turn button is drawn pressed on this frame.
///
/// `GameManager_UpdateGui` (`game_manager.cpp:2430-2488`) calls
/// `GameManager_MenuClickEndTurnButton(rest_state)` by the team type:
/// `TEAM_TYPE_PLAYER` → `true` (the button is released, `:2438`),
/// `TEAM_TYPE_COMPUTER` → `0` (the button is pressed, `SetRestState(true)`,
/// `:2480`), `TEAM_TYPE_REMOTE` — does not call it at all (`:2483-2487`), so a
/// remote team's turn keeps the state the local end-turn click set
/// (`GameManager_MenuClickEndTurnButton(false)` right after packet 06, `:887`).
///
/// The port has no widget rest state outside the HUD, so `turn_passed` carries
/// that latched press: the local team has closed its turn and the match waits
/// for the peers ([`end_turn_turn_passed`]).
pub fn end_turn_pressed(active_team_kind: TeamKind, turn_passed: bool) -> bool {
    active_team_kind == TeamKind::Computer || active_team_kind == TeamKind::Remote || turn_passed
}

/// Whether the local team has finished its turn and the match waits for the peers.
///
/// The port derives the latched press of the oracle's
/// `GameManager_MenuClickEndTurnButton` (`game_manager.cpp:887`) from the
/// simulation instead of a `SetRestState` flag: `GameManager_EndTurn` sets the
/// local team's `finished_turn` (`:868`) and presses the button in the same call
/// (`:884-887`). The flag is cleared by the round close (`GameState::finish_turn`)
/// — the next `GameManager_UpdateGui(PlayerTeam)` releases the button (`:2438`) —
/// so it holds for the whole peer wait, exactly the interval in which the oracle
/// keeps the pressed down image.
///
/// The `GAME_STATE_9_END_TURN` phase is **not** the latch: packet 06 of a *peer*
/// enters it in `TurnBased` (`remote.cpp:1949`) and `Remote_ReceiveNetPacket_06`
/// never touches the button, so the local button must stay released while the
/// local turn is still open.
pub fn end_turn_turn_passed(state: StateRef<'_>) -> bool {
    let player = state.player_team();
    state.team(player).is_some_and(|team| team.finished_turn)
}

/// The team whose turn the End Turn button reports on this frame.
///
/// `GameManager_MenuClickEndTurnButton` copies the down image
/// `R_ENDT_D + GameManager_ActiveTurnTeam` and bakes the caption in
/// `FontColor(team + 1, …)` (`game_manager.cpp:3977-3983`, `:7860-7883`), so the
/// **pressed look and its colour follow the active team**, not the local one.
///
/// # Turn Based network round (sequential teams)
///
/// `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451-498`) plays the teams
/// one after another, RED → GRAY: the lockstep loop starts the next team with
/// `GameState::start_next_team` after the previous team's packet 06, so the
/// simulation's `active_turn_team` is the team that plays **now** on every
/// client (`net/turn_loop.rs`). The button reports exactly that team: while the
/// local human's own turn is open it is released and carries the yellowish raised
/// label; while a peer's human team plays it is pressed in the peer's colour; a
/// computer team's turn presses it in that team's colour. Keying the button on
/// the local team (or on "the first playing team in slot order") painted the
/// wrong colour as soon as the sequence left RED — the defect this predicate
/// fixes.
///
/// When every team of the round has passed, the round closes right after the
/// 52/54/45 barriers (`net/game_loop.rs`), so the last started team stays the
/// active one for that short window; the button keeps its press and colour, as
/// the oracle's `TEAM_TYPE_REMOTE` branch leaves the latched state untouched
/// (`:2483-2487`).
///
/// # Simultaneous Moves network round (concurrent teams)
///
/// Every peer's turn is open at the same time (`GameManager_TeamTurnConcurrent`,
/// `game_manager.cpp:500-570`): the acting team is the first playing team in slot
/// order whose `finished_turn` is not set, which is the same on every client,
/// and when every team has passed the local team the last `06` left stays.
///
/// A local/hot-seat match keeps the turn machine: the button follows the acting team
/// exactly like `GameManager_ActiveTurnTeam` (`game_manager.cpp:2411`).
pub fn end_turn_shown_team(state: StateRef<'_>) -> TeamId {
    let player = state.player_team();

    // A Turn Based lockstep round is sequential: `active_turn_team` is the team
    // whose turn the team machine has started, and every client advances it in
    // the same order (the previous team's packet 06 + `start_next_team`). This is
    // the team that plays by fact — never the local team and never the first
    // playing slot.
    if state.network_game() && state.play_mode() == PlayMode::TurnBased {
        return state.active_turn_team();
    }

    // A concurrent lockstep round is the oracle's `TeamTurnConcurrent`: every
    // peer's turn is open at the same time, so the shown team is the first player
    // in slot order that is still playing. That predicate is identical on every
    // client from the first turn, before any packet 06, and falls back to the
    // local team once every team has passed (the state the local 06 left).
    if state.network_game() {
        return (0..PLAYER_TEAM_COUNT)
            .map(|team| TeamId(team as u8))
            .find(|&team| {
                state.team(team).is_some_and(|info| {
                    matches!(info.team_type, TeamKind::Player | TeamKind::Remote)
                        && !info.finished_turn
                })
            })
            .unwrap_or(player);
    }

    // A local/hot-seat match: `GameManager_ActiveTurnTeam` and nothing else. The
    // sequential machine sets it for every started team — a computer team included
    // (`GameState::start_team`) — so after the local 06 the button reports the
    // **next** active team: the next human's turn is released (yellow `ENDTRN_U`),
    // the computer's turn is pressed in that team's colour, exactly as
    // `GameManager_UpdateGui` (`game_manager.cpp:2411`, `:2430-2488`) reassigns the
    // active team before `GameManager_MenuClickEndTurnButton`
    // (`CopyDown(ActiveTurnTeam + R_ENDT_D)`, `:3977-3983`).
    //
    // Searching for "the next human/remote team" instead and falling back to the
    // local team painted the button in the pressing human's colour for the whole
    // computer turn of a single-player match.
    state.active_turn_team()
}

/// The look of the End Turn button for the current frame: pressed on a computer
/// or remote team's turn and while the local turn is passed, with the caption in
/// the active team's colour (the same predicate the panel draws with).
pub fn end_turn_shown_pressed(state: StateRef<'_>) -> bool {
    let active = end_turn_shown_team(state);
    let kind = state
        .team(active)
        .map(|team| team.team_type)
        .unwrap_or(TeamKind::None);

    end_turn_pressed(kind, end_turn_turn_passed(state))
}

/// Palette index of the pressed End Turn label — `FontColor(color, color,
/// 0x3F)` from `GameManager_MenuInitButtons` (`game_manager.cpp:7860-7883`):
/// `color = team + 1`, for the gray team `0xFF`.
pub fn end_turn_caption_color(team: TeamId) -> u8 {
    if team.0 == 3 {
        GRAY_TEAM_TEXT
    } else {
        team.0 + 1
    }
}

/// Palette index of the End Turn caption on this frame, or `None` for the
/// yellowish raised released look (`ENDTRN_U`, `FontColor(0xA0, 0xA2, 0xE6)`).
///
/// The oracle bakes the team color into the **pressed** down images only
/// (`R_ENDT_D + ActiveTurnTeam`, `game_manager.cpp:7860-7883`), so the released
/// `ENDTRN_U` picture always carries the same raised yellowish label, whoever is
/// acting. That holds in a network match too: the owner of the acting turn sees
/// the released yellow label, the observer sees the pressed button in the acting
/// team's color. Coloring the released caption by the team (the former D8 rule)
/// painted the owner's own turn red/team-colored and diverged from the oracle.
pub fn end_turn_caption_color_index(state: StateRef<'_>, pressed: bool) -> Option<u8> {
    if pressed {
        Some(end_turn_caption_color(end_turn_shown_team(state)))
    } else {
        None
    }
}

/// Coordinate display text — `sprintf(text, "%3.3i-%3.3i", x, y)`
/// (`GameManager_DrawMouseCoordinates`, `game_manager.cpp:4116-4121`).
///
/// The oracle passes the **1-based** mouse position: both call sites add one
/// (`game_manager.cpp:6570/6595`: `GameManager_MousePosition.x + 1`), so the
/// top-left cell is `001-001`.
pub fn coordinates_text(x: i32, y: i32) -> String {
    format!("{:03}-{:03}", x.max(0) + 1, y.max(0) + 1)
}

/// Turn timer text — `sprintf(text, "%2.2i:%2.2i", t / 60, t % 60)`
/// (`GameManager_DrawTurnTimer`, `game_manager.cpp:2215`).
///
/// `%2.2i` — width 2 and **precision** 2, i.e. at least two digits with a leading zero
/// (`1 → "01"`, `0 → "00"`); `{:02}` in Rust gives the same string for any
/// value. It shows the **remaining turn time** in minutes:seconds, not turns.
pub fn timer_text(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}
