//! HUD (M4.2): minimap, selected unit panel, message log, resource bar
//! and buttons **over** the map frame.
//!
//! Everything here — pure functions of the state (`max_core::game::GameState`) and
//! a small [`HudState`] that belongs to [`App`] and **is not part of**
//! the snapshot/CRC: the selected unit, the path preview, the log and outgoing
//! orders — this is UI, not simulation (`AppDigest` does not see them, tick
//! determinism does not change).
//!
//! # What is drawn
//!
//! | Element | Source | Where |
//! |---|---|---|
//! | minimap 112×112 → small buffer | [`SurfaceMap`], own team units | [`draw_minimap`] |
//! | unit panel (name/type, HP, ammo, order) | [`UnitInfo`] + `base_values` | [`unit_panel_lines`] |
//! | message log (ring buffer) | [`MessageLog`] | [`draw_log`] |
//! | chat input line (packet 18) | [`ChatInput`] | [`draw_chat_input`] |
//! | team resource bar | [`TeamUnits`] (gold + complexes) | [`resources_line`] |
//! | End Turn / Menu buttons | `max_render::ui::Button` | [`hud_ui`] |
//! | path preview | [`PathPreview`] (data of the issued order) | [`crate::render::draw_path_markers`] |
//!
//! [`SurfaceMap`]: max_core::map::SurfaceMap
//! [`UnitInfo`]: max_core::unit::UnitInfo
//! [`TeamUnits`]: max_core::team::TeamUnits
//!
//! # Orders
//!
//! [`build_move_order`] assembles packet **38** (`Command::Move`, path
//! `GroundPath`) via `max_core::pathfinding::find_ground_path` — the same
//! search as `Paths_RequestPath` at the receiver; [`build_attack_order`] —
//! packet **08** with processor `P3` (`ORDER_MOVE_TO_ATTACK` + target). Both
//! return ready [`Command`]s that:
//!
//! * in demo mode (without the network) are applied locally — [`App::flush_orders`]
//!   calls `max_core::events::apply_command`;
//! * in a network session go to `SessionHandle` (`net::flush_hud_orders`):
//!   first the local application (as in C++ before multicast), then
//!   `Packet::Command` into the session — the `max_net::wire::command` encoders.

use max_core::classification::Environment;
use max_core::enums::{unit_flags, Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{
    Command, MovePathData, OrderPayload, Packet08Order, PayloadP1, PayloadP2, PayloadP3,
};
use max_core::team::TeamId;
use max_core::unit::{UnitId, UnitInfo};
use max_core::unit_values::{ATTRIB_AMMO, ATTRIB_HITS};
use max_core::universe::{Dispatcher, StateRef};
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::map_render::TileStyle;
use max_render::text::{draw_text_line, GLYPH_HEIGHT, GLYPH_WIDTH};
use max_render::ui::{render_ui, Button, Rect, UiState, UiTheme, Widget};
use max_render::viewport::Viewport;

use crate::App;

/// Default message log capacity (lines).
pub const MESSAGE_LOG_CAPACITY: usize = 8;

/// Inner HUD panel padding, pixels.
pub const HUD_MARGIN: i32 = 4;
/// Height of the resource bar at the top.
pub const HUD_TOP_BAR_HEIGHT: i32 = 14;
/// Height of the status line at the bottom.
pub const HUD_STATUS_HEIGHT: i32 = 12;
/// Maximum minimap side: 112 cells of 1 px.
pub const MINIMAP_MAX_SIDE: i32 = 112;
/// HUD button width.
pub const HUD_BUTTON_WIDTH: i32 = 96;
/// HUD button height.
pub const HUD_BUTTON_HEIGHT: i32 = 20;
/// Gap between buttons.
pub const HUD_BUTTON_GAP: i32 = 4;

/// Path step limit in packet 38 (`REMOTE_MAX_VECTOR_LENGTH` in `max_net`).
///
/// Longer — `WireError::VectorTooLong` when encoding, so the order
/// is rejected already in the HUD. The value is owned by the shared constructor
/// ([`max_core::order_build::MAX_PATH_STEPS`]) so the UI and the drivers cannot drift.
pub use max_core::order_build::MAX_PATH_STEPS;

/// Team colors (original order: `RED, GREEN, BLUE, GRAY, ALIEN`).
pub const TEAM_COLORS: [Rgba; 5] = [
    Rgba::rgb(224, 48, 48),
    Rgba::rgb(48, 192, 72),
    Rgba::rgb(64, 112, 224),
    Rgba::rgb(192, 192, 192),
    Rgba::rgb(212, 168, 64),
];

/// Path preview color (does not overlap the panel and team colors).
pub const PREVIEW_COLOR: Rgba = Rgba::rgb(120, 255, 152);
/// Route cell of a following turn (`COLOR_BLUE`, the "not this turn" arrow of the
/// procedural HUD frame; the game frame uses palette index 3).
pub const PREVIEW_COLOR_BLUE: Rgba = Rgba::rgb(120, 168, 255);
/// HUD panel background.
pub const HUD_PANEL: Rgba = Rgba::rgb(14, 18, 26);
/// HUD panel frame.
pub const HUD_BORDER: Rgba = Rgba::rgb(96, 116, 148);
/// Main HUD text.
pub const HUD_TEXT: Rgba = Rgba::rgb(232, 236, 244);
/// Muted HUD text.
pub const HUD_TEXT_DIM: Rgba = Rgba::rgb(148, 156, 168);

/// Team color (the index is clamped, `ALIEN` — for everything non-game).
pub fn team_color(team: TeamId) -> Rgba {
    TEAM_COLORS
        .get(usize::from(team.0))
        .copied()
        .unwrap_or(TEAM_COLORS[TEAM_COLORS.len() - 1])
}

// ---------------------------------------------------------------------------
// Message log
// ---------------------------------------------------------------------------

/// Kind of one [`MessageLog`] line.
///
/// The kind lets the UI treat an entry differently **without** turning it into a
/// game event: an [`Self::AiThinking`] entry is the model's internal reasoning
/// (diagnostics of the LLM driver, `ai-plugin-design.md` §5.3, owner decision
/// 2026-12-02), not a `Command` and not a chat line (packet 18).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LogKind {
    /// A normal game line (turn, chat, build report, …).
    #[default]
    Plain,
    /// Internal "AI thinking" trace: shown only when the slot configures
    /// `show_reasoning`, rendered muted, never sent to the simulation.
    AiThinking,
}

impl LogKind {
    /// Whether this entry is the model's own reasoning.
    pub const fn is_ai_thinking(self) -> bool {
        matches!(self, Self::AiThinking)
    }
}

/// Ring buffer of log lines: old records are evicted by new ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageLog {
    lines: Vec<String>,
    /// Kind of each line, aligned with `lines` index for index.
    kinds: Vec<LogKind>,
    capacity: usize,
}

impl Default for MessageLog {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageLog {
    /// Log of the standard capacity ([`MESSAGE_LOG_CAPACITY`]).
    pub fn new() -> Self {
        Self::with_capacity(MESSAGE_LOG_CAPACITY)
    }

    /// Log of capacity `capacity` (minimum 1).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            lines: Vec::new(),
            kinds: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    /// Adds a plain line, evicting the oldest on overflow.
    pub fn push(&mut self, line: impl Into<String>) {
        self.push_kind(LogKind::Plain, line);
    }

    /// Adds a line of `kind`, evicting the oldest on overflow.
    pub fn push_kind(&mut self, kind: LogKind, line: impl Into<String>) {
        if self.lines.len() >= self.capacity {
            self.lines.remove(0);
            self.kinds.remove(0);
        }
        self.lines.push(line.into());
        self.kinds.push(kind);
    }

    /// Clears the log.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.kinds.clear();
    }

    /// Lines from oldest to newest.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Kinds of [`Self::lines`], index for index.
    pub fn kinds(&self) -> &[LogKind] {
        &self.kinds
    }

    /// Lines with their kinds, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = (LogKind, &str)> + '_ {
        self.kinds
            .iter()
            .copied()
            .zip(self.lines.iter().map(String::as_str))
    }

    /// Number of lines.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// The log is empty.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Log capacity.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

// ---------------------------------------------------------------------------
// Chat (packet 18)
// ---------------------------------------------------------------------------

/// Maximum chat message length in characters.
///
/// In C++ the input line buffer is `char chat_input_buffer[150]`
/// (`networkmenu.hpp:171`), so 149 characters + NUL always fit into
/// the `SmartString` of packet 18 (`remote.cpp:2656-2685`).
pub const CHAT_MAX_CHARS: usize = 149;

/// Default team names (original order: `RED, GREEN, BLUE, GRAY`).
pub const TEAM_NAMES: [&str; 5] = ["RED", "GREEN", "BLUE", "GRAY", "ALIEN"];

/// Team name for the log/chat (`Remote_ReceiveNetPacket_18` takes the name from
/// the game settings; the Rust state has no names, so the default slot names
/// are used).
pub fn team_name(team: TeamId) -> &'static str {
    TEAM_NAMES
        .get(usize::from(team.0))
        .copied()
        .unwrap_or(TEAM_NAMES[TEAM_NAMES.len() - 1])
}

/// Log line for a chat message: `<team name>: <text>`.
///
/// Exactly the format that `Remote_ReceiveNetPacket_18` assembles:
/// `message = team_name; message += ": "; message += text`.
pub fn chat_line(sender: TeamId, message: &str) -> String {
    format!("{}: {message}", team_name(sender))
}

/// State of the chat input line (M4.4).
///
/// Lives in [`HudState`] and, like the whole HUD, **is not part of** the snapshot/CRC: typing
/// text must not change the simulation determinism. While [`Self::is_active`],
/// `ui::handle_session_input` gives the keyboard to the chat, not to the orders.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatInput {
    /// The input line is open (Enter/T in a session).
    active: bool,
    /// The typed ASCII text (up to [`CHAT_MAX_CHARS`] characters).
    buffer: String,
}

impl ChatInput {
    /// Closed empty input line.
    pub const fn new() -> Self {
        Self {
            active: false,
            buffer: String::new(),
        }
    }

    /// Opens the input with an empty buffer (Enter/T).
    pub fn open(&mut self) {
        self.active = true;
        self.buffer.clear();
    }

    /// Closes the input, discarding what was typed (Esc/send).
    pub fn close(&mut self) {
        self.active = false;
        self.buffer.clear();
    }

    /// The input line is open.
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// The typed text.
    pub fn message(&self) -> &str {
        &self.buffer
    }

    /// Adds a printable ASCII character; `false` — the character was rejected
    /// (not ASCII/buffer full/input closed).
    pub fn push_char(&mut self, ch: char) -> bool {
        if !self.active
            || self.buffer.chars().count() >= CHAT_MAX_CHARS
            || !(ch.is_ascii_graphic() || ch == ' ')
        {
            return false;
        }

        self.buffer.push(ch);
        true
    }

    /// Deletes the last character (Backspace); `false` — nothing to delete.
    pub fn backspace(&mut self) -> bool {
        self.active && self.buffer.pop().is_some()
    }

    /// Takes the message and closes the input.
    ///
    /// `None` — the buffer is empty: C++ `Remote_SendNetPacket_18` does not send such
    /// messages, so Enter on an empty line simply closes the input.
    pub fn take_message(&mut self) -> Option<String> {
        self.active = false;
        let message = std::mem::take(&mut self.buffer);

        (!message.is_empty()).then_some(message)
    }
}

// ---------------------------------------------------------------------------
// Rectangle selection
// ---------------------------------------------------------------------------

/// Rectangle selection drag — C++ `GameManager_RenderState` 1/2 with
/// `GameManager_MultiSelectBounds` (`game_manager.cpp:4280-4303`, `:6487-6524`).
///
/// `RenderState == 1` — the button is down, the pointer has not moved past the
/// threshold yet (nothing is drawn, the release is a plain click);
/// `RenderState == 2` — the drag is on: the yellow frame is drawn and the release
/// runs `Access_MultiSelect` (`:6513-6525`).
///
/// UI state: not part of the snapshot/CRC — the released frame becomes a
/// [`max_types::input::Packet55GroupSelect`] command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiSelectDrag {
    /// Press point in map-window pixels — the threshold is measured against it
    /// (`labs(MousePosition2.x - MouseX) > 16`, `game_manager.cpp:4283-4284`).
    pub press_screen: (i32, i32),
    /// Press point in map pixels (`GameManager_ScaledMousePosition`) — one corner
    /// of the frame.
    pub anchor: (i32, i32),
    /// Current pointer in map pixels once the threshold is passed; `None` while the
    /// drag is still armed (`RenderState == 1`).
    pub current: Option<(i32, i32)>,
    /// The unit selected at press — `GameManager_SelectedUnit` passed to
    /// `Access_MultiSelect` (`game_manager.cpp:6518`).
    pub unit: Option<UnitId>,
}

impl MultiSelectDrag {
    /// Drag threshold in pixels — `labs(dx) > 16 || labs(dy) > 16`
    /// (`game_manager.cpp:4283-4284`).
    pub const THRESHOLD: i32 = 16;

    /// Starts an armed drag (`RenderState = 1`).
    pub fn new(press_screen: (i32, i32), anchor: (i32, i32), unit: Option<UnitId>) -> Self {
        Self {
            press_screen,
            anchor,
            current: None,
            unit,
        }
    }

    /// Whether the pointer already passed the threshold (`RenderState == 2`).
    pub fn is_dragging(&self) -> bool {
        self.current.is_some()
    }

    /// `GameManager_MultiSelectBounds`: both corners in map pixels, normalized.
    pub fn bounds(&self) -> Option<((i32, i32), (i32, i32))> {
        let current = self.current?;

        Some((
            (self.anchor.0.min(current.0), self.anchor.1.min(current.1)),
            (self.anchor.0.max(current.0), self.anchor.1.max(current.1)),
        ))
    }
}

// ---------------------------------------------------------------------------
// Path preview
// ---------------------------------------------------------------------------

/// Route preview of the selected unit: a line by cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPreview {
    /// The unit the route was built for.
    pub unit: UnitId,
    /// Starting cell.
    pub from: Point,
    /// Destination cell (coincides with `move_to` of packet 38).
    pub to: Point,
    /// Path steps in order (`PathStep`, as in `GroundPath`).
    pub steps: Vec<PathStep>,
}

impl PathPreview {
    /// Preview from a ready list of steps.
    pub fn new(unit: UnitId, from: Point, to: Point, steps: Vec<PathStep>) -> Self {
        Self {
            unit,
            from,
            to,
            steps,
        }
    }

    /// Route cells: the start and each next one after a step (length `steps + 1`).
    pub fn points(&self) -> Vec<Point> {
        let mut points = Vec::with_capacity(self.steps.len() + 1);
        let mut current = self.from;
        points.push(current);

        for step in &self.steps {
            current = Point::new(current.x + i16::from(step.x), current.y + i16::from(step.y));
            points.push(current);
        }

        points
    }

    /// Route length in steps.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Route without steps (the unit is already in place).
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// End cell of the actual route (the sum of steps), not `to`.
    pub fn last_point(&self) -> Point {
        self.points().pop().unwrap_or(self.from)
    }
}

// ---------------------------------------------------------------------------
// HUD state (not part of the snapshot/CRC)
// ---------------------------------------------------------------------------

/// HUD button under the cursor/press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HudButton {
    /// End Turn: the same path as the timer (`06` + `52`/`finish_turn`).
    EndTurn,
    /// Menu: exit the session to the main menu.
    Menu,
}

impl HudButton {
    /// All HUD buttons in [`hud_ui`] index order.
    pub const ALL: [Self; 2] = [Self::EndTurn, Self::Menu];

    /// Button index in [`hud_ui`].
    pub const fn index(self) -> usize {
        match self {
            Self::EndTurn => 0,
            Self::Menu => 1,
        }
    }

    /// Button label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::EndTurn => "End Turn",
            Self::Menu => "Menu",
        }
    }
}

/// The last enemy noticed by the player team — C++ `GameManager_UnknownUnit3`
/// and `GameManager_SpottedEnemyPosition` (`game_manager.cpp:160-166`), set by
/// `GameManager_NotifyEvent` (`:3445-3522`).
///
/// `unit` is the last noticed enemy while it is still known (it may have been
/// destroyed or hidden again — [`crate::ui`] checks the visibility on F1);
/// `grid` is the position the notice was raised for, which is what F1 centres
/// on even after the unit is no longer visible. UI state: not part of the
/// snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpottedTarget {
    /// The unit of the last notice; `None` — the position only.
    pub unit: Option<UnitId>,
    /// Grid position of the notice (`GameManager_SpottedEnemyPosition`).
    pub grid: Point,
}

/// Session UI state: selection, log, preview and outgoing orders.
///
/// Stored in [`App`] but **not part of** `GameState::snapshot_bytes` and
/// `AppDigest`: the selected unit and the log are UI, they do not affect the tick and
/// the CRC barrier 45.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudState {
    /// Selected unit (may become stale — check [`App::selected_unit`]).
    pub selected: Option<UnitId>,
    /// Last enemy noticed by the radar — the target of F1
    /// (`GameManager_UnknownUnit3`/`GameManager_SpottedEnemyPosition`).
    pub spotted: Option<SpottedTarget>,
    /// Route preview (the last LMB move order).
    pub preview: Option<PathPreview>,
    /// Message log (ring buffer).
    pub log: MessageLog,
    /// Last "AI thinking" entry shown per slot.
    ///
    /// The application re-reads the driver report every poll, while its reasoning
    /// trace stays the same until the next reply: `(turn, text)` is remembered so the
    /// line is added once and a long turn does not flood the log. UI state — not part
    /// of the snapshot/CRC; `show_reasoning` is what makes the trace appear at all.
    ai_thinking_seen: [Option<(i32, String)>; max_core::PLAYER_TEAM_COUNT],
    /// Chat input line (packet 18): active while the player types a message.
    pub chat: ChatInput,
    /// Orders not yet passed to the network/simulation (38/08/18 from input,
    /// 10/09 from the upgrade and research screens — the whole UI command channel).
    pub pending: Vec<Command>,
    /// HUD button under the cursor.
    pub hover_button: Option<HudButton>,
    /// 1:1 panel button under the cursor (when the chrome is active).
    pub hover_panel: Option<crate::panels::PanelButton>,
    /// Local state of the 1:1 window panels: toggles, timer, cursor.
    pub panels: crate::panels::PanelState,
    /// End Turn pressed in a network session (the turn is closed by the game loop).
    pub end_turn_requested: bool,
    /// Cursor position in frame pixels (modal screens: `BuildMenu`).
    pub mouse_position: Option<(i32, i32)>,
    /// Cursor mode of the selected unit — C++ `UnitInfo::cursor` (`3` x-fer,
    /// `4` repair, `6` reload, `7` load, `8` steal, `9` disable). `0` — none.
    ///
    /// UI state: not part of the snapshot/CRC (in C++ the field lives in `UnitInfo`,
    /// but here — so that switching the mode does not change the digest). Reset
    /// on selection change, like `GameManager_MenuUnitSelect` in C++.
    pub cursor_mode: u8,
    /// "Board the transport" mode — C++ `UnitInfo::enter_mode`; UI state.
    pub enter_mode: bool,
    /// Targeting mode — C++ `UnitInfo::targeting_mode`: a click on an enemy/empty
    /// cell within range gives `ORDER_MOVE_TO_ATTACK`/`ORDER_FIRE`
    /// (`GameManager_GetWindowCursor`/`SetUnitOrder`, `game_manager.cpp:4384`).
    pub targeting_mode: bool,
    /// Whether `Shift` is pressed — C++ `GameManager_IsShiftKeyPressed`. Enables
    /// `CURSOR_WAY` (route by points) in `GameManager_GetWindowCursor`
    /// (`game_manager.cpp:4459`/`:5989`). The port's input layer does not pass modifiers
    /// yet, so the flag is set via [`App::set_shift_pressed`]
    /// (SDL layer/QA); by default `false`.
    pub shift_pressed: bool,
    /// Hint above the map — C++ `MessageManager_DrawMessage`
    /// (`MESSAGE_BOX_INFO`, `MESSAGE_BOX_MODELESS`) from
    /// `GameManager_DrawUnitStatusMessage`. For a building unit:
    /// «Currently building: X. / Turns to completion: N.», for a ready one —
    /// «Finished building X.  To move the Y out of the construction site, …».
    ///
    /// UI state: not part of the snapshot/CRC. Lives until a click on the map/selection
    /// change, like `MessageManager_ClearMessageBox` in C++.
    pub hint: Option<String>,
    /// Background style of [`Self::hint`] — the `MessageBoxStyle` of the C++ call
    /// (`MESSAGE_BOX_INFO`/`NOTICE`/`WARNING`). UI state, not part of the
    /// snapshot/CRC.
    pub hint_style: crate::panels::MessageBoxStyle,
    /// LOCK mode pins the enemy units whose SCAN/RANGE radii stay drawn — C++
    /// `GameManager_LockedUnits` (`game_manager.cpp:167`).
    ///
    /// C++ keeps `SmartList<UnitInfo>` in the order the units were locked; a unit
    /// added again moves to the end (`GameManager_UnitSelectOther`,
    /// `game_manager.cpp:6758-6764`). UI state: not part of the snapshot/CRC.
    pub locked_units: Vec<UnitId>,
    /// Open in-place unit rename (C++ `GameManager_TextEditUnitName`).
    ///
    /// UI state: not part of the snapshot/CRC — the committed name enters the
    /// state only through packet **43** ([`crate::rename::RenameEditor::command`]).
    /// `None` — the corner portrait shows `UnitInfo::GetDisplayName` as usual.
    ///
    /// Boxed: `App` is created on the stack by the frame/tests, and a few dozen
    /// bytes per `App` are enough to change the margin of the
    /// `presentation_gate` stack (two `App`s are alive in one frame there), so the
    /// transient editor does not grow `HudState` inline.
    pub rename: Option<Box<crate::rename::RenameEditor>>,
    /// Rectangle selection in progress — C++ `GameManager_RenderState` /
    /// `GameManager_MultiSelectBounds` (`game_manager.cpp:6487-6524`).
    ///
    /// UI state: not part of the snapshot/CRC — the released rectangle becomes a
    /// [`max_types::input::Packet55GroupSelect`] command.
    pub multi_select: Option<MultiSelectDrag>,
}

impl Default for HudState {
    fn default() -> Self {
        Self::new()
    }
}

impl HudState {
    /// Empty HUD state.
    pub fn new() -> Self {
        Self {
            selected: None,
            spotted: None,
            preview: None,
            log: MessageLog::new(),
            ai_thinking_seen: std::array::from_fn(|_| None),
            chat: ChatInput::new(),
            pending: Vec::new(),
            hover_button: None,
            hover_panel: None,
            panels: crate::panels::PanelState::default(),
            end_turn_requested: false,
            mouse_position: None,
            cursor_mode: 0,
            enter_mode: false,
            targeting_mode: false,
            shift_pressed: false,
            hint: None,
            hint_style: crate::panels::MessageBoxStyle::Info,
            locked_units: Vec::new(),
            rename: None,
            multi_select: None,
        }
    }

    /// Resets everything (new match/save load).
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Selects a unit (`None` — clear the selection).
    ///
    /// Like `GameManager_MenuUnitSelect` in C++: the newly selected unit's
    /// `targeting_mode`/`enter_mode`/`cursor` are reset, so our UI modes are
    /// reset here too.
    pub fn select(&mut self, id: Option<UnitId>) {
        if self.selected != id {
            self.cursor_mode = 0;
            self.enter_mode = false;
            self.targeting_mode = false;
        }
        // `GameManager_MenuUnitSelect` (`game_manager.cpp:7147-7150`) deletes the
        // open `TextEdit` of the corner portrait on every selection event.
        self.rename = None;
        self.selected = id;
    }

    /// Opens the in-place rename field for `unit` — C++
    /// `GameManager_FlicButtonRFunction` (`game_manager.cpp:3993-4023`).
    ///
    /// The C++ button is enabled only for an own unit of a `TEAM_TYPE_PLAYER`
    /// team; that gate is checked by [`crate::App::open_unit_rename`]. The editor
    /// is not re-created when it is already open (a second click keeps the typed
    /// text).
    pub fn open_rename(&mut self, unit: &max_core::unit::UnitInfo) -> bool {
        if self
            .rename
            .as_ref()
            .is_some_and(|editor| editor.unit == unit.id)
        {
            return true;
        }

        self.rename = Some(Box::new(crate::rename::RenameEditor::new(unit)));
        true
    }

    /// Open rename field (read-only).
    pub fn rename(&self) -> Option<&crate::rename::RenameEditor> {
        self.rename.as_deref()
    }

    /// Open rename field (editable) — key input of `TextEdit::ProcessKeyPress`.
    pub fn rename_mut(&mut self) -> Option<&mut crate::rename::RenameEditor> {
        self.rename.as_deref_mut()
    }

    /// Closes the field without committing — the C++ `delete GameManager_TextEditUnitName`
    /// (`Esc`, a selection change, or the window closing).
    pub fn close_rename(&mut self) -> Option<Box<crate::rename::RenameEditor>> {
        self.rename.take()
    }

    /// Writes a line to the log.
    pub fn push_log(&mut self, line: impl Into<String>) {
        self.log.push(line);
    }

    /// Writes the model's reasoning trace to the log as its own "AI thinking" entry.
    ///
    /// The trace is diagnostics of the LLM driver (`ai-plugin-design.md` §5.3, owner
    /// decision 2026-12-02): it is **not** a chat line and **not** a command, so it
    /// never goes through `Command::Chat`; the entry exists only when the slot sets
    /// `show_reasoning` (the adapter reports it only then). The repeated re-read of
    /// the driver report is deduplicated by `(turn, text)`.
    ///
    /// Returns `true` when a line was added.
    pub fn push_ai_thinking(&mut self, team: TeamId, turn: i32, reasoning: &str) -> bool {
        let Some(seen) = self.ai_thinking_seen.get_mut(usize::from(team.0)) else {
            return false;
        };

        if seen
            .as_ref()
            .is_some_and(|(seen_turn, seen_text)| *seen_turn == turn && seen_text == reasoning)
        {
            return false;
        }

        *seen = Some((turn, reasoning.to_string()));
        self.log.push_kind(
            LogKind::AiThinking,
            format!("{}: AI thinking: {reasoning}", team_name(team)),
        );

        true
    }

    /// Clears the selection and the preview (Esc).
    pub fn clear_interaction(&mut self) {
        self.selected = None;
        self.preview = None;
        self.cursor_mode = 0;
        self.enter_mode = false;
        self.targeting_mode = false;
        self.hint = None;
        self.rename = None;
        self.multi_select = None;
    }

    /// Resets the order modes but keeps the selection.
    ///
    /// C++ `GameManager_ProcessInput` right-button branch on an empty map cell
    /// (`game_manager.cpp:6764-6770`): `targeting_mode = 0`,
    /// `enter_mode = 0`, `cursor = CURSOR_HIDDEN`. The route preview belongs to
    /// the cancelled order, so it goes away with the modes.
    ///
    /// The empty-cell branch itself then calls `GameManager_MenuUnitSelect(nullptr)`
    /// (`game_manager.cpp:7247-7253`) and drops `GameManager_SelectedUnit` too —
    /// that part lives in [`Self::clear_interaction`] and is what
    /// `ui::session_map_right_click` calls; this method is the "modes only"
    /// variant (for a caller that keeps the focus).
    pub fn cancel_order_modes(&mut self) {
        self.preview = None;
        self.cursor_mode = 0;
        self.enter_mode = false;
        self.targeting_mode = false;
    }

    /// Shows a hint above the map (`MessageManager_DrawMessage`), `MESSAGE_BOX_INFO`.
    pub fn set_hint(&mut self, text: impl Into<String>) {
        self.set_hint_styled(text, crate::panels::MessageBoxStyle::Info);
    }

    /// Shows a hint with an explicit `MessageBoxStyle` — the background table of the
    /// C++ call (`MessageManager_DrawMessage(..., style, ...)`).
    pub fn set_hint_styled(
        &mut self,
        text: impl Into<String>,
        style: crate::panels::MessageBoxStyle,
    ) {
        self.hint = Some(text.into());
        self.hint_style = style;
    }

    /// `MessageManager_ClearMessageBox`: removes the hint.
    pub fn clear_hint(&mut self) {
        self.hint = None;
    }

    /// Arms the rectangle selection on a left press over the map —
    /// `GameManager_ProcessInput` (`game_manager.cpp:6487-6492`):
    /// `RenderState = 1`, both corners of `MultiSelectBounds` are the press point.
    ///
    /// `press_screen`/`anchor` are map-window pixels; `unit` is the unit selected
    /// at press (`GameManager_SelectedUnit`).
    pub fn begin_multi_select(
        &mut self,
        press_screen: (i32, i32),
        anchor: (i32, i32),
        unit: Option<UnitId>,
    ) {
        self.multi_select = Some(MultiSelectDrag::new(press_screen, anchor, unit));
    }

    /// Tracks the pointer for the armed drag — `GameManager_GetWindowCursor`
    /// (`game_manager.cpp:4280-4303`): once the pointer is more than 16 px away from
    /// the press point, `RenderState` becomes `2` and the frame is drawn.
    ///
    /// Returns `true` when the drag is on.
    pub fn update_multi_select(
        &mut self,
        pointer_screen: (i32, i32),
        pointer_map: (i32, i32),
    ) -> bool {
        let Some(drag) = self.multi_select.as_mut() else {
            return false;
        };

        let dx = (pointer_screen.0 - drag.press_screen.0).abs();
        let dy = (pointer_screen.1 - drag.press_screen.1).abs();

        if drag.current.is_none()
            && (dx > MultiSelectDrag::THRESHOLD || dy > MultiSelectDrag::THRESHOLD)
        {
            drag.current = Some(pointer_map);
        } else if drag.current.is_some() {
            drag.current = Some(pointer_map);
        }

        drag.is_dragging()
    }

    /// The finished drag (if it passed the threshold) and a cleared state —
    /// the release branch of `GameManager_ProcessInput` (`:6513-6525`).
    pub fn take_multi_select(&mut self) -> Option<MultiSelectDrag> {
        self.multi_select.take()
    }

    /// The frame being dragged right now (for rendering).
    pub fn multi_select_frame(&self) -> Option<MultiSelectDrag> {
        self.multi_select.filter(MultiSelectDrag::is_dragging)
    }

    /// Requests to close the turn (the End Turn button in a network session).
    pub fn request_end_turn(&mut self) {
        self.end_turn_requested = true;
    }

    /// Takes the "End Turn pressed" flag.
    pub fn take_end_turn_request(&mut self) -> bool {
        std::mem::take(&mut self.end_turn_requested)
    }
}

// ---------------------------------------------------------------------------
// HUD layout
// ---------------------------------------------------------------------------

/// HUD rectangles in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudLayout {
    /// Resource bar at the top.
    pub top_bar: PixelRect,
    /// Message log panel (under the resource bar).
    pub log_panel: PixelRect,
    /// The whole bottom panel.
    pub bar: PixelRect,
    /// Minimap.
    pub minimap: PixelRect,
    /// Selected unit panel.
    pub unit_panel: PixelRect,
    /// Status line at the bottom of the frame.
    pub status: PixelRect,
    /// End Turn button.
    pub end_turn: Rect,
    /// Menu button.
    pub menu: Rect,
}

impl HudLayout {
    /// Button rectangle.
    pub fn button(self, button: HudButton) -> Rect {
        match button {
            HudButton::EndTurn => self.end_turn,
            HudButton::Menu => self.menu,
        }
    }
}

/// HUD layout for a `width × height` frame.
///
/// The panels do not overlap and stay inside the frame; on small screens
/// (e.g. 64×48) the elements degenerate into empty rectangles, and
/// drawing skips them — the HUD never panics.
pub fn hud_layout(width: u32, height: u32) -> HudLayout {
    let w = width.max(1) as i32;
    let h = height.max(1) as i32;
    let margin = HUD_MARGIN;

    let top_bar = PixelRect::new(0, 0, w, HUD_TOP_BAR_HEIGHT.min(h));

    // Bottom panel: a quarter of the frame, but at least 72 px (and no more than the frame).
    let bar_height = (h / 4).clamp(72, 148).min(h);
    let bar_y = h - bar_height;
    let bar = PixelRect::new(0, bar_y, w, bar_height);

    let status_height = HUD_STATUS_HEIGHT.min(bar_height);
    let status = PixelRect::new(
        margin,
        h - status_height,
        (w - margin * 2).max(0),
        status_height,
    );

    // Minimap: a square fitted between the top of the panel and the status line.
    let inner_top = bar_y + margin;
    let inner_bottom = (h - status_height - margin).max(inner_top);
    let side = (inner_bottom - inner_top)
        .clamp(1, MINIMAP_MAX_SIDE)
        .min((w / 3).max(1));
    let minimap = PixelRect::new(margin, inner_top, side, side);

    // Buttons on the right: End Turn and Menu in a column (no wider than a third of the frame so as not to
    // overlap the minimap on small screens).
    let button_width = HUD_BUTTON_WIDTH.min((w / 3).max(0)).max(0);
    let button_height = HUD_BUTTON_HEIGHT
        .min((side - HUD_BUTTON_GAP).max(0) / 2)
        .max(0);
    let buttons_x = (w - margin - button_width).max(0);
    let end_turn = Rect::new(buttons_x, inner_top, button_width, button_height);
    let menu = Rect::new(
        buttons_x,
        inner_top + button_height + HUD_BUTTON_GAP,
        button_width,
        button_height,
    );

    // Unit panel — between the minimap and the buttons.
    let unit_x = minimap.lrx() + margin;
    let unit_width = (buttons_x - margin - unit_x).max(0);
    let unit_panel = PixelRect::new(unit_x, inner_top, unit_width, side);

    // Log: above the bottom panel on the left, as high as the buffer capacity.
    let log_wanted = (h - bar_height - HUD_TOP_BAR_HEIGHT - margin * 2).max(0);
    let log_height = (MESSAGE_LOG_CAPACITY as i32 * GLYPH_HEIGHT + 10)
        .min(log_wanted)
        .max(0);
    let log_width = (w - margin * 2).min(320).max(0);
    let log_panel = PixelRect::new(
        margin,
        HUD_TOP_BAR_HEIGHT.min(h),
        log_width,
        if log_height >= GLYPH_HEIGHT + 4 {
            log_height
        } else {
            0
        },
    );

    HudLayout {
        top_bar,
        log_panel,
        bar,
        minimap,
        unit_panel,
        status,
        end_turn,
        menu,
    }
}

/// HUD button under the screen point (overlap considered — buttons are above the panels).
pub fn hud_button_at(width: u32, height: u32, x: i32, y: i32) -> Option<HudButton> {
    let layout = hud_layout(width, height);

    HudButton::ALL.into_iter().find(|button| {
        layout
            .button(*button)
            .contains(max_render::ui::Point::new(x, y))
    })
}

/// Minimap cell under the screen point (a click on the minimap moves the camera).
pub fn minimap_grid_at(layout: &HudLayout, x: i32, y: i32) -> Option<Point> {
    let rect = layout.minimap;

    if rect.is_empty() || !rect.contains(x, y) {
        return None;
    }

    let px = x - rect.ulx;
    let py = y - rect.uly;
    let grid_x = (px * i32::from(MAP_WIDTH) / rect.width).clamp(0, i32::from(MAP_WIDTH) - 1);
    let grid_y = (py * i32::from(MAP_HEIGHT) / rect.height).clamp(0, i32::from(MAP_HEIGHT) - 1);

    Some(Point::new(grid_x as i16, grid_y as i16))
}

// ---------------------------------------------------------------------------
// Orders from the HUD
// ---------------------------------------------------------------------------

/// Ready move order: packet 38 + route preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOrder {
    /// `Command::Move` (38) for the session/simulation.
    pub command: Command,
    /// Route line for the HUD.
    pub preview: PathPreview,
}

/// Builds a move order (packet **38**) for `id` into the cell `destination`.
///
/// The path is computed by [`find_ground_path`] with the same access modifier as
/// the receiver's `PathRequest` (`ACCESS_MODIFIER_SAME_CLASS_BLOCKS`), so the
/// route matches what `Paths_RequestPath` would build. The order state —
/// `InProgress`: the path is ready, the receiver does not need to request
/// it again (`apply_packet_38` does not set a request for `InProgress`).
///
/// `None` — no unit, it is destroyed, already in the target cell, the path is not
/// found or is longer than [`MAX_PATH_STEPS`].
///
/// The `Command` itself is built by the shared constructor
/// [`max_core::order_build::move_order`] — the same one the external drivers of
/// `max_drivers` use (`ai-plugin-design.md` §5.2, hybrid light): this function only
/// adds the HUD route preview.
pub fn build_move_order(state: StateRef<'_>, id: UnitId, destination: Point) -> Option<MoveOrder> {
    let unit = state.unit(id)?;
    let grid = unit.grid;
    let command = max_core::order_build::move_order(state, id, destination)?;

    let Command::Move(packet) = &command else {
        return None;
    };
    let Some(MovePathData::Ground(steps)) = &packet.path else {
        return None;
    };

    let preview = PathPreview::new(id, grid, destination, steps.clone());

    Some(MoveOrder { command, preview })
}

/// Builds a **group** move order (packet **08**, processor `P3`, `ORDER_MOVE`/`Init`).
///
/// A group leader is ordered exactly like the oracle orders it in
/// `GameManager_SetUnitOrder` (`game_manager.cpp:4152-4194`): no path is built on
/// the player's side — the simulation's `UnitsManager_InitUnitPath`
/// (`units_manager.cpp:4804-4805`) sees the group list and runs
/// `Access_GroupAttackOrder`, which sets every member's formation target, waits for
/// all paths ([`max_core::access`]) and only then starts the whole group.
///
/// The single-unit path ([`build_move_order`], packet 38 with a ready path) is
/// deliberately not used here: a packet-38 order arrives in `IN_PROGRESS`, skips
/// `InitUnitPath` and would leave the members behind.
pub fn build_group_move_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Builds a **route plot** order (packet **08**, processor `P3`, `ORDER_MOVE` with
/// `ORDER_STATE_MOVE_INIT`) — the Shift+click of the original.
///
/// Oracle: the cursor over an accessible map cell with Shift held is `CURSOR_WAY`
/// (`GameManager_GetUnitActionCursor`, `game_manager.cpp:5989`; the air branch —
/// `:4459`), and its LMB sends the move order in `ORDER_STATE_MOVE_INIT` instead of
/// `ORDER_STATE_INIT` (`:6893-6898`, the minimap right click — `:6693-6697`):
///
/// ```c
/// GameManager_SetUnitOrder(ORDER_MOVE,
///     Cursor_GetCursor() == CURSOR_UNIT_GO ? ORDER_STATE_INIT : ORDER_STATE_MOVE_INIT, …);
/// ```
///
/// `UnitsManager_InitUnitMove`/`InitUnitPath` (`units_manager.cpp:3605`, `:4787-4801`)
/// then requests the path in the `MOVE_INIT` branch, and `PathRequest::Finish`
/// (`pathrequest.cpp:193-205`) answers it with `RestoreOrders()`: the unit keeps the
/// finished `path` and returns to its previous order, so **it does not move** —
/// the route is only plotted. `GameManager_RenderScanRangeIndicators`
/// (`game_manager.cpp:936-946`) draws it for the selected unit while the order state
/// is `EXECUTING_ORDER`/`MOVE_GETTING_PATH`/`READY_TO_EXECUTE_ORDER` and `path` is
/// set; `GroundPath::Draw` (`groundpath.cpp:436-556`) paints the cells the current
/// movement points reach green and the following turns blue. `UnitsManager_PerformAction`
/// starts the plotted route on `Done` (`units_manager.cpp:779-796`).
///
/// The route itself is built by the simulation, not by the player's side: `move_to`
/// is the clicked cell and the path request follows the unit's own access rules.
pub fn build_route_plot_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::MoveInit,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Builds an attack order (packet **08**, processor `P3`) on the enemy `target`.
/// `P3 ⊃ P2 ⊃ P1`: the new order `ORDER_MOVE_TO_ATTACK`, state `Init`,
/// the target in `move_to`/`fire_on`/`enemy_unit`. The path to the attack position is built
/// by the receiver (`Paths_RequestPath` in `process_order_move`) — as in C++.
pub fn build_attack_order(state: StateRef<'_>, id: UnitId, target: UnitId) -> Option<Command> {
    let unit = state.unit(id)?;
    let enemy = state.unit(target)?;

    if unit.hits == 0 || enemy.hits == 0 || unit.team == enemy.team || id == target {
        return None;
    }

    let payload = PayloadP3 {
        p2: PayloadP2 {
            p1: PayloadP1 {
                order: UnitOrder::MoveToAttack,
                state: UnitOrderState::Init,
                prior_order: unit.orders,
                prior_state: unit.state,
                disabled_reaction_fire: unit.disabled_reaction_fire,
            },
            parent_unit: unit.parent_unit,
            experience: unit.experience,
        },
        move_to: enemy.grid,
        fire_on: enemy.grid,
        enemy_unit: Some(target),
        transfer_cargo: 0,
        stealth_dice_roll: 0,
    };

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(payload),
    }))
}

/// Whether a click on the enemy `target` is an **attack** and not an inspection
/// selection — a port of `GameManager_GetMilitaryCursor`
/// (`game_manager.cpp:6150-6227`).
///
/// C++ returns `CURSOR_ENEMY` (in range, with ammo) or `CURSOR_FAR_TARGET`
/// (mobile unit out of range → `ORDER_MOVE_TO_ATTACK`), and `CURSOR_UNIT_NO_GO`
/// in every other case:
///
/// * the selected unit has a delayed reaction (the reaction-fire window);
/// * `weapon != 2` (the type has no attack);
/// * `ammo == 0` (there is no group fire in the port — the C++ `GetUnitList()`
///   branch of a multi-selection is not modelled);
/// * `Access_GetAttackTarget` finds no valid **visible** target in the cell
///   (invalid target type, an idle unit, or fog of war);
/// * the target is out of `ATTRIB_RANGE` and the selected unit is `STATIONARY`.
///
/// On `CURSOR_UNIT_NO_GO` the click does not give an order:
/// `GameManager_UpdateSelection` (`:6292-6298`) calls
/// `GameManager_UnitSelectOther` (`:6229-6244`), which selects the **visible**
/// enemy and `GameManager_UpdateInfoDisplay` (`:7667`) draws its portrait and
/// statistics — the original's "inspect a visible opponent" path.
pub fn attack_cursor_active(state: StateRef<'_>, id: UnitId, target: UnitId) -> bool {
    let Some(unit) = state.unit(id) else {
        return false;
    };
    let Some(enemy) = state.unit(target) else {
        return false;
    };

    if unit.hits == 0 || enemy.hits == 0 || unit.team == enemy.team || id == target {
        return false;
    }

    // `GameManager_GetMilitaryCursor`: `if (SelectedUnit->delayed_reaction) return CURSOR_UNIT_NO_GO;`.
    if unit.delayed_reaction != 0 {
        return false;
    }

    // `if (SelectedUnit->GetUnitType() != COMMANDO) { if (weapon != 2) NO_GO; ... }`.
    // The port only has the regular weapon path: the infiltrator's click actions
    // are the separate stealth cursor modes 8/9.
    if unit.weapon != 2 {
        return false;
    }

    // `if (ammo == 0 && GetUnitList() == nullptr) return CURSOR_UNIT_NO_GO;` —
    // the group list is not ported, so an out-of-ammo unit cannot attack.
    if unit.ammo == 0 {
        return false;
    }

    // `Access_GetAttackTarget(SelectedUnit, grid)` — a visible valid target,
    // not an idle unit (`access.cpp:1999`).
    if state.get_attack_target(unit, enemy.grid, false) != Some(target) {
        return false;
    }

    let range = i32::from(
        unit.base_values
            .get_attribute(max_core::unit_values::ATTRIB_RANGE),
    );

    if state.is_within_attack_range(unit, enemy.grid, range) {
        return true;
    }

    // Out of range: a mobile unit gets `CURSOR_FAR_TARGET` (`ORDER_MOVE_TO_ATTACK`),
    // a stationary one — `CURSOR_UNIT_NO_GO`.
    unit.flags & unit_flags::STATIONARY == 0
}

/// Fire-at-cell order without a target — C++ `GameManager_SetUnitOrder`
/// (`game_manager.cpp:6360-6370`): in `targeting_mode` a click on an empty cell within
/// range gives `fire_on_grid = (x, y)` and `ORDER_FIRE`/`ORDER_STATE_INIT`.
///
/// `None` — the unit has no shots or cannot fire.
pub fn build_ground_fire_order(state: StateRef<'_>, id: UnitId, grid: Point) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.shots == 0 {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Fire,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: grid,
            fire_on: grid,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Order for the builder to leave a completed site — packet **08**, processor
/// `P3` (`ORDER_ACTIVATE`/`ORDER_STATE_IN_TRANSITION`).
///
/// The literal C++ player path (`game_manager.cpp:6879-6890`): the selected unit in
/// ORDER_STATE_UNIT_READY receives move_to_grid = the cell under the cursor, then
/// `UnitsManager_SetNewOrder(selected, ORDER_ACTIVATE,
/// `ORDER_STATE_IN_TRANSITION)` (in the network — `Remote_SendNetPacket_08`). The path is
/// **not built** here: `PositionInTape` DEINIT takes the builder to the tape edge
/// toward `move_to`, `ActivateEngineer` removes the tape and cones and
/// issues `ORDER_MOVE` (the simulation will request the path), and the building opens
/// via `UnitsManager_BuildingReady` when the builder leaves the 2×2 bounds.
///
/// `None` — the unit is not a "completed builder" (no parent building in
/// `ORDER_IDLE`/`BUILDING_READY`): the click remains a regular move order.
pub fn build_builder_exit_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    state.builder_awaiting_exit(id)?;

    let unit = state.unit(id)?;

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Activate,
                    state: UnitOrderState::InTransition,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// `GameManager_IsUnitNextToPosition` (`game_manager.cpp:3208`) — the cell
/// falls into the rectangle `grid-1 .. grid+size` (bounds inclusive).
///
/// For a 2×2 building this is 4×4: the site cells themselves and the `BLDMRK*` ring around it.
/// C++ uses the check in `GameManager_GetBuilderUnitCursor`
/// (`:5832-5843`): while the builder is in `ORDER_STATE_UNIT_READY`, the cursor over such
/// a cell — `CURSOR_UNIT_GO`, and the click gives `ORDER_ACTIVATE`
/// (`:6879-6890`). The hint `_(276c)` asks the player to click "the cell with the
/// symbol" — this is exactly this ring.
pub fn builder_exit_zone_contains(building: &UnitInfo, cell: Point) -> bool {
    let size: i16 = if building.is_quad() { 2 } else { 1 };

    cell.x >= building.grid.x.wrapping_sub(1)
        && cell.x <= building.grid.x.wrapping_add(size)
        && cell.y >= building.grid.y.wrapping_sub(1)
        && cell.y <= building.grid.y.wrapping_add(size)
}

/// **Left** click on a cell next to a completed building —
/// `CURSOR_UNIT_GO` → `ORDER_ACTIVATE`/`IN_TRANSITION`
/// (`game_manager.cpp:5832-5843` + `:6879-6890`).
///
/// The difference from [`build_builder_exit_order`] is only the zone check: C++ gives
/// this order only when the cursor is over a cell "next to the building" (4×4), otherwise
/// the cursor — `CURSOR_UNIT_NO_GO` and `GameManager_ManagePlayerAction` clears
/// the selection.
pub fn build_builder_exit_click_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let building_id = state.builder_awaiting_exit(id)?;
    let building = state.unit(building_id)?;

    if !builder_exit_zone_contains(building, destination) {
        return None;
    }

    build_builder_exit_order(state, id, destination)
}

/// Order to bring a ready unit out of a factory/transport — C++ `CURSOR_ACTIVATE`
/// (`game_manager.cpp:6918-6926`), packet **08/P3**.
///
/// C++ in `GameManager_ManagePlayerAction` for a selected unit with
/// `GetOrder() == ORDER_IDLE` (the ready unit stands **inside** the container) computes
/// the cursor `GameManager_GetAirUnitCursor` (`game_manager.cpp:5937-5962`):
/// a click on a cell next to the container — `CURSOR_ACTIVATE`, and then:
///
/// ```text
/// UnitInfo* parent = GameManager_SelectedUnit->GetParent();
/// parent->move_to_grid_x/y = GameManager_MousePosition;   // the click cell
/// parent->SetParent(&*GameManager_SelectedUnit);
/// UnitsManager_SetNewOrder(parent, ORDER_ACTIVATE, ORDER_STATE_EXECUTING_ORDER);
/// ```
///
/// `parent` — the container (a factory whose `parent_unit` is the ready unit, or a transport
/// with a passenger); **it** receives the order, and `UnitsManager_ActivateUnit`
/// (`units_manager.cpp:3826`) moves/releases the unit. A cell inside the container's
/// 2×2 — `CURSOR_FRIEND`, no order.
///
/// `None` — the selected unit is not "in a container" (`ORDER_IDLE` without a parent),
/// the click is not next to the container or the cell is impassable for it.
pub fn build_activate_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.orders != UnitOrder::Idle {
        return None;
    }

    let parent_id = unit.parent_unit?;
    let parent = state.unit(parent_id)?;

    // `GameManager_IsUnitNextToPosition(parent, grid_x, grid_y)`.
    if !builder_exit_zone_contains(parent, destination) {
        return None;
    }

    // An air unit inside the container's 2×2 — `CURSOR_FRIEND` (not launched).
    if unit.is_air()
        && parent.grid.x <= destination.x
        && parent.grid.x + 1 >= destination.x
        && parent.grid.y <= destination.y
        && parent.grid.y + 1 >= destination.y
    {
        return None;
    }

    if state.is_accessible(
        unit.unit_type,
        unit.team,
        destination,
        max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) == 0
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: parent_id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Activate,
                    state: UnitOrderState::ExecutingOrder,
                    prior_order: parent.orders,
                    prior_state: parent.state,
                    disabled_reaction_fire: parent.disabled_reaction_fire,
                },
                parent_unit: Some(id),
                experience: parent.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: parent.enemy_unit,
            transfer_cargo: parent.transfer_cargo,
            stealth_dice_roll: parent.stealth_dice_roll,
        }),
    }))
}

/// Air unit move order — packet **08/P3**
/// (`ORDER_MOVE`/`ORDER_STATE_INIT`).
///
/// In C++ the air unit receives the order through the same
/// `GameManager_SetUnitOrder(ORDER_MOVE, …)` (`game_manager.cpp:6898`), and the path
/// is built by the receiver: `UnitsManager_InitUnitPath` →
/// `Paths_GetAirPath` (`paths.cpp:97`) in a straight line in pixels. The port does not
/// run aviation through the ground `Packet38Move` (`build_move_order`), so here
/// only `move_to`: the simulation itself will compute `AirPath` and the takeoff
/// (`ExecuteMove` → `ORDER_TAKE_OFF`).
pub fn build_air_move_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    if !unit.is_air() {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// C++ branch "the unit is not ready for orders" (`game_manager.cpp:4305-4338`):
/// a moving (`ORDER_MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` outside
/// `EXECUTING_ORDER`), firing, exploding, disabled, loading or scaling aircraft
/// is served by `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO` and must not receive a new
/// air order.
pub(crate) fn air_ready_for_orders(aircraft: &UnitInfo) -> bool {
    !matches!(
        aircraft.orders,
        UnitOrder::Fire
            | UnitOrder::Explode
            | UnitOrder::Disable
            | UnitOrder::AwaitDisableUnit
            | UnitOrder::AwaitStealUnit
            | UnitOrder::Load
            | UnitOrder::AwaitScaling
    ) && aircraft.state != UnitOrderState::Destroy
        && !(matches!(
            aircraft.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        ) && aircraft.state != UnitOrderState::ExecutingOrder)
}

/// Common body of [`air_attacks_foreign_unit`] and
/// [`air_move_over_foreign_unit`]: the aircraft is ready for a click order and
/// the clicked unit is a visible foreign unit.
fn air_foreign_click_target<'a>(
    state: StateRef<'a>,
    selected: UnitId,
    clicked: UnitId,
) -> Option<(&'a UnitInfo, &'a UnitInfo)> {
    let aircraft = state.unit(selected)?;
    let other = state.unit(clicked)?;

    if !aircraft.is_air()
        || aircraft.team == other.team
        || aircraft.hits == 0
        || other.hits == 0
        || aircraft.orders == UnitOrder::Idle
        || !air_ready_for_orders(aircraft)
        || !other.is_visible_to_team(aircraft.team)
    {
        return None;
    }

    Some((aircraft, other))
}

/// A foreign cell object that an aircraft can attack by type. `CNCT_4W`
/// (`Connector`) and the `GROUND_COVER` terrain objects (`ROAD`/`BRIDGE`/
/// `WTRPLTFM`) stay hover cells, exactly as the C++ cursor excludes them from
/// the military branch (`game_manager.cpp:4371-4372`); mines are units.
fn air_attack_candidate(other: &UnitInfo) -> bool {
    other.unit_type != UnitType::Connector
        && (other.flags & unit_flags::GROUND_COVER == 0
            || matches!(other.unit_type, UnitType::LandMine | UnitType::SeaMine))
}

/// Whether an LMB on the **foreign** unit `clicked` is an **attack** with the
/// aircraft `selected` — the owner rule for armed aircraft.
///
/// "Combat vs non-combat" is the `ATTRIB_ATTACK` attribute (the canonical
/// `object-classifier.md` criterion): C++ copies it into `UnitInfo::weapon`
/// (`weapon = 2` when `GetAttribute(ATTRIB_ATTACK) != 0`, `unitinfo.cpp:304-308`).
/// An armed aircraft (`weapon == 2`) over a visible foreign unit is an attack by
/// default: `CURSOR_ENEMY` when the target is within `ATTRIB_RANGE`,
/// `ORDER_MOVE_TO_ATTACK`/`CURSOR_FAR_TARGET` otherwise
/// (`GameManager_GetWindowCursor`, `game_manager.cpp:4366-4382`; `GameManager_
/// GetMilitaryCursor`, `:6150-6227`).
///
/// `Manual` — the `disabled_reaction_fire` toggle of
/// `UnitsManager_Popup_OnClick_Manual` (`units_manager.cpp:532-541`; item
/// `_(b0b9)` "Manual", status `_(c35e)` "Reaction Fire Off", `game_manager.cpp:
/// 7634-7636`) — is the hover escape: with reaction fire off the click stays a
/// move and the aircraft parks above the enemy. This is a deliberate divergence
/// from the raw C++ air arm (`:4441-4464`), which yields `CURSOR_UNIT_GO`
/// whenever no **valid** attack target is present; the owner's rule uses the
/// combat flag instead. Non-combat aircraft (`weapon == 0`) never attack.
///
/// Only the input routing changes — the simulation, the snapshot and the CRC are
/// untouched.
pub fn air_attacks_foreign_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    let Some((aircraft, other)) = air_foreign_click_target(state, selected, clicked) else {
        return false;
    };

    aircraft.weapon == 2 && !aircraft.disabled_reaction_fire && air_attack_candidate(other)
}

/// Whether an LMB on the **foreign** unit `clicked` moves the aircraft
/// `selected` onto that unit's cell — the aircraft hovers above it.
///
/// Oracle `GameManager_GetWindowCursor` (`game_manager.cpp:4434-4465`): the
/// `MOBILE_AIR_UNIT` branch is reached with `team_unit == nullptr` (there is no
/// own `SELECTABLE` unit in the cell — an own one is routed separately, see
/// [`air_move_over_own_unit`]) and after the military-cursor block
/// (`:4366-4382`) took every valid attack target away. The air branch then
/// yields `CURSOR_UNIT_GO`, and LMB gives `GameManager_SetUnitOrder(ORDER_MOVE,
/// ORDER_STATE_INIT, …)` (`:6892-6898`). `Access_IsAccessible` never blocks an
/// aircraft with a ground/sea unit: the class check compares air vs air only
/// (`access.cpp:131-137`, `AccessModifier_SameClassBlocks`), and `Paths_GetAirPath`
/// is a straight segment without obstacle avoidance (`paths.cpp:97`) — so the
/// air/ground stack of a hovering aircraft above a unit is legal.
///
/// The owner rule narrows this to **non-combat** aircraft (`weapon == 0`), to a
/// `Manual` armed aircraft (`disabled_reaction_fire`, see
/// [`air_attacks_foreign_unit`]) and to terrain objects (`Connector`,
/// `GROUND_COVER`). An armed aircraft in the default mode attacks instead.
///
/// `ORDER_IDLE` — the aircraft sits in a container and
/// `GameManager_GetAirUnitCursor` (`:4362`, `:5937-5962`) handles the click
/// (`CURSOR_ACTIVATE`/`CURSOR_FRIEND`, never a move). A fogged foreign unit
/// keeps the port's documented attack simplification: C++ `Access_GetEnemyUnit`
/// does not see it, while [`unit_at_screen`] does — the caller's attack branch
/// stays in charge there.
pub fn air_move_over_foreign_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    air_foreign_click_target(state, selected, clicked).is_some()
        && !air_attacks_foreign_unit(state, selected, clicked)
}

/// Whether the aircraft `aircraft` may hover over the **own** unit `other` (the
/// unit under the cursor) — the shared body of [`air_move_over_own_unit`] and
/// the air arm of [`crate::cursor::window_cursor`].
///
/// Manual (the Interplay oracle): "Once aircrafts are created in an Air Unit
/// Plant, they can fly to any square within their range, whether over land or
/// sea. They can also "park" in any square"
/// (`max-brh-assets/text/manual.txt:3365-3367`). The simulation already allows
/// the stack: `Access_IsAccessible` (`access.cpp:107-137`) blocks an aircraft's
/// destination only with another **air** unit (`AccessModifier_SameClassBlocks`
/// compares air with air); a ground/sea unit or a `STATIONARY` building leaves
/// `result = 4`, so `ORDER_MOVE`/`ORDER_STATE_INIT` (`game_manager.cpp:6892-6898`)
/// makes the aircraft hover above it.
///
/// `Access_GetTeamUnit` (`access.cpp:1804-1839`) finds an own unit only with
/// `SELECTABLE` (`0x400000`) and `GetOrder() != ORDER_IDLE`. A building carries
/// both `SELECTABLE` and `STATIONARY` (`0x200`; e.g. `MININGST` `0x01604210`),
/// so it is a hover target as well.
///
/// What stays a **selection** (`CURSOR_FRIEND`, `game_manager.cpp:4456-4457`):
/// * another own **aircraft** in the cell — air over air is blocked by
///   `SameClassBlocks`, so the click picks that aircraft;
/// * the aircraft itself or its own cell — it is already there, so the click is
///   the unit menu/stack walk (`GameManager_ClickUnit`, `:6265-6290`);
/// * `GROUND_COVER` (`ROAD`/`BRIDGE`/`WTRPLTFM`) and a `LANDPAD` — their move
///   path is `clicks_through_unit_to_move`, which runs before this predicate.
pub(crate) fn air_hovers_over_own(aircraft: &UnitInfo, other: &UnitInfo) -> bool {
    // C++ branch "the unit is not ready for orders" (`game_manager.cpp:4305-4338`)
    // runs before the class branch: a mid-move/firing/disabled/loading aircraft
    // gets `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO`, so the click must not give a new
    // order (the cursor already follows that branch).
    if !air_ready_for_orders(aircraft)
        || !aircraft.is_air()
        || aircraft.hits == 0
        || aircraft.team != other.team
        || aircraft.orders == UnitOrder::Idle
        || other.hits == 0
        || other.orders == UnitOrder::Idle
        || other.flags & unit_flags::SELECTABLE == 0
        || aircraft.id == other.id
        || aircraft.grid == other.grid
        || other.is_air()
        || other.unit_type == UnitType::LandingPad
        || other.flags & unit_flags::GROUND_COVER != 0
    {
        return false;
    }

    // A mobile ground/sea/amphibious unit or any other `STATIONARY` own unit —
    // a building, a turret, a mine: the aircraft hovers above it.
    other.is_ground() || other.is_sea() || other.is_amphibious() || !other.is_mobile()
}

/// Whether an LMB on the **own** unit `clicked` moves the aircraft `selected`
/// onto that unit's cell — the aircraft hovers above its own ground/water unit
/// or its own building (the owner-confirmed behavior).
///
/// This is the own-unit counterpart of [`air_move_over_foreign_unit`]: C++
/// `GameManager_GetWindowCursor` ends such a click on `CURSOR_FRIEND`
/// (`game_manager.cpp:4456-4457`) and `CURSOR_FRIEND` →
/// `GameManager_ClickUnit` selects the own unit (`:6844-6852`, `:6265-6268`).
/// The manual and `Access_IsAccessible` (see [`air_hovers_over_own`]) do not
/// make an exception for own units, and the simulation already accepts the move,
/// so the click must give `ORDER_MOVE`/`ORDER_STATE_INIT` (`:6892-6898`) and
/// keep the focus on the aircraft. Only the input routing changes — the
/// simulation, the snapshot and the CRC are untouched.
///
/// `cursor_mode`/`targeting_mode`/`enter_mode` still take priority in the
/// caller: C++ checks them before the class branch (`:4384`/`:4416`), and the
/// load arm of the air branch (`:4442-4454`) before the friend check.
pub fn air_move_over_own_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    let (Some(aircraft), Some(other)) = (state.unit(selected), state.unit(clicked)) else {
        return false;
    };

    air_hovers_over_own(aircraft, other)
}

/// Builds a power on/off order (the `Power On`/`Power Off` popup
/// in C++, packet **08**, processor `P1`).
///
/// For `RESEARCH`, powering on starts research of the default topic
/// (C++ `ResearchMenu_UpdateResearchProgress(team, topic, +1)` in
/// `UnitsManager_ProcessOrderPowerOn`).
///
/// `None` for a unit of another team: the popup and the `O` key belong to the
/// selected **own** unit (`GameManager_InitPopupButtons` is reached only for the
/// player team, `game_manager.cpp:6253-6258`). Since a visible enemy is selectable
/// for inspection (defect 2), the order builders gate the team explicitly.
pub fn build_power_order(state: StateRef<'_>, id: UnitId) -> Option<Command> {
    let unit = state.unit(id)?;
    if unit.hits == 0 || unit.team != state.player_team() {
        return None;
    }

    let order = if unit.orders == UnitOrder::PowerOn {
        UnitOrder::PowerOff
    } else {
        UnitOrder::PowerOn
    };

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P1(PayloadP1 {
            order,
            state: UnitOrderState::Init,
            prior_order: unit.orders,
            prior_state: unit.state,
            disabled_reaction_fire: unit.disabled_reaction_fire,
        }),
    }))
}

/// Unit under the screen point: `viewport.screen_to_grid` + `Access_GetTeamUnit`
/// (`access.cpp:1804`) / `Access_GetEnemyUnit` (`:1731`).
///
/// C++ order:
/// 1. `Access_GetTeamUnit(x, y, team, SELECTABLE)` — own unit: `team`,
///    `flags & SELECTABLE`, `order != ORDER_IDLE`; the first pass **without**
///    `GROUND_COVER` and tapes (the `LRGSLAB`/`SMLSLAB` slab lies under every
///    building and the click does not take it), the second — any `SELECTABLE` (the
///    construction site tape too: it is `GROUND_COVER`, but `SELECTABLE`);
/// 2. if there are no own ones — `Access_GetEnemyUnit`: `team != team`, `SELECTABLE`,
///    not `ORDER_IDLE`/`ORDER_EXPLODE`/`DESTROY`, again first without
///    `GROUND_COVER` (except mines), then any;
/// 3. if the found unit is a construction site tape, its **parent** is returned
///    (`unit = unit->GetParent()`), i.e. the builder: `DrawMap_RenderBuildMarker`
///    and `UnitsManager_Popup` work with it, not with the decal.
///
/// Points 1 and 3 are not cosmetic: on a completed site the builder stands in
/// the tape center (`PositionInTape`/`tape_center_offset` ±32 px), its sprite
/// is drawn at the corner of four cells, and the player clicks the **adjacent**
/// site cell. Without `SELECTABLE`/`tape → parent` the click went to the cones/slab
/// (they are not `SELECTABLE`, the port's second pass took them anyway), so there were
/// neither `BLDMRK*` markers nor the "Finished building …" hint, and a right
/// click canceled the order ("Unit cannot move (air/stationary)") — the builder could not
/// leave the site and the building did not open.
///
/// Visibility (`is_visible_to_team`, fog of war) — a port feature: first the units
/// visible to the team, then hidden ones (in C++ `Access_GetEnemyUnit` requires
/// `IsVisibleToTeam`, but in the port units invisible to the team can also be
/// selected — this is an existing simplification that combat and clicking an
/// enemy rely on). A point outside the map — `None`.
pub fn unit_at_screen(
    state: StateRef<'_>,
    viewport: &Viewport,
    team: TeamId,
    x: i32,
    y: i32,
) -> Option<UnitId> {
    let (grid_x, grid_y) = viewport.screen_to_grid(x, y);

    if grid_x < 0 || grid_y < 0 || grid_x >= MAP_WIDTH || grid_y >= MAP_HEIGHT {
        return None;
    }

    let grid = Point::new(grid_x, grid_y);
    let ids = state.units_at(grid);
    // `((*it).flags & flags)` + `GetOrder() != ORDER_IDLE` from C++.
    let selectable = |id: &UnitId, own: bool| {
        state.unit(*id).is_some_and(|unit| {
            (unit.team == team) == own
                && unit.flags & unit_flags::SELECTABLE != 0
                && unit.orders != UnitOrder::Idle
        })
    };
    let is_tape = |id: &UnitId| {
        state
            .unit(*id)
            .is_some_and(|unit| matches!(unit.unit_type, UnitType::LargeTape | UnitType::SmallTape))
    };
    let ground_cover = |id: &UnitId| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.flags & unit_flags::GROUND_COVER != 0)
    };
    let is_mine = |id: &UnitId| {
        state
            .unit(*id)
            .is_some_and(|unit| matches!(unit.unit_type, UnitType::LandMine | UnitType::SeaMine))
    };
    let visible = |id: &UnitId| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.is_visible_to_team(team))
    };
    let plain = |id: &UnitId, own: bool| selectable(id, own) && !is_tape(id) && !ground_cover(id);

    let pick = |predicate: &dyn Fn(&UnitId) -> bool| ids.iter().copied().find(predicate);

    // `Access_GetTeamUnit`: own ones, first visible and not `GROUND_COVER`.
    let own = pick(&|id| visible(id) && plain(id, true))
        .or_else(|| pick(&|id| visible(id) && selectable(id, true)))
        .or_else(|| pick(&|id| plain(id, true)))
        .or_else(|| pick(&|id| selectable(id, true)));

    // `Access_GetEnemyUnit`: foreign ones; mines — an exception to `GROUND_COVER`.
    let enemy = pick(&|id| selectable(id, false) && (plain(id, false) || is_mine(id)))
        .or_else(|| pick(&|id| selectable(id, false)));

    let found = own.or(enemy)?;

    // `if (unit->GetUnitType() == LRGTAPE || SMLTAPE) unit = unit->GetParent();`
    if is_tape(&found) {
        return state.unit(found).and_then(|unit| unit.parent_unit);
    }

    Some(found)
}

/// Cell under a camera point (`None` outside the map).
fn screen_cell(viewport: &Viewport, x: i32, y: i32) -> Option<Point> {
    let (grid_x, grid_y) = viewport.screen_to_grid(x, y);

    if grid_x < 0 || grid_y < 0 || grid_x >= MAP_WIDTH || grid_y >= MAP_HEIGHT {
        return None;
    }

    Some(Point::new(grid_x, grid_y))
}

/// [`unit_at_screen`] with the `Hash_MapHash` rotation cache of the oracle.
///
/// While a unit is selected at a cell, C++ keeps it at the **front** of the cell
/// list: `Access_GetSelectableUnit` (`access.cpp:1131-1151`) calls
/// `Hash_MapHash.Remove(unit)` + `Hash_MapHash.Add(unit, true)` (the `mode = true`
/// branch is `PushBack`, `hash.cpp:170-174`) before scanning, so the focused unit
/// ends up last and the next click on the same cell resolves to it again
/// (`GameManager_ClickUnit`, `unit1 == unit2`, `game_manager.cpp:6265-6290`).
///
/// The port does not reorder the simulation's `MapHash` — a selection must not
/// touch the snapshot/CRC — so [`unit_at_screen`] would return the newest unit of
/// the stack instead. Here the selected **own** unit wins when the click lands on
/// its cell, which is what the rotation guarantees in the oracle. Everything else
/// (enemy clicks, empty cells, the tape → parent rule) is [`unit_at_screen`].
pub fn unit_at_screen_preferring_selected(
    state: StateRef<'_>,
    viewport: &Viewport,
    team: TeamId,
    x: i32,
    y: i32,
    selected: Option<UnitId>,
) -> Option<UnitId> {
    let picked = unit_at_screen(state, viewport, team, x, y)?;

    let Some(selected) = selected else {
        return Some(picked);
    };

    let Some(unit) = state.unit(selected) else {
        return Some(picked);
    };

    // `GameManager_ClickUnit` is reached only for an own unit under
    // `CURSOR_FRIEND`; an inspected enemy does not take part in the rotation.
    if unit.team != team || picked == selected {
        return Some(picked);
    }

    match screen_cell(viewport, x, y) {
        Some(cell) if state.units_at(cell).contains(&selected) => Some(selected),
        _ => Some(picked),
    }
}

/// The next selectable unit of the clicked cell's stack — the port of
/// `GameManager_ClickUnit` → `Access_GetSelectableUnit` (`game_manager.cpp:6283`,
/// `access.cpp:1131-1151`) with `Access_GetActiveUnitWithFlags`
/// (`access.cpp:1492-1531`).
///
/// C++ first rotates the selected unit to the **back** of the cell's
/// `Hash_MapHash` list (`Hash_MapHash.Remove(unit)` + `Add(unit, true)`), then
/// scans the list from the front, rotating to the back (`Remove` + `Add(..., true)`)
/// every unit that is not `SELECTABLE`, is `GROUND_COVER`, or is in `ORDER_IDLE`
/// (`access.cpp:1504`). The first acceptable unit becomes the new focus, so the
/// stack is walked cyclically downwards and the cell list stays rotated with the
/// focused unit in front. `GameManager_ClickUnit` switches only to a unit visible to
/// `unit1->team` (`game_manager.cpp:6285`); when the scan comes back to the selected
/// unit, `Access_GetSelectableUnit` restores the original order and the focus stays
/// (`access.cpp:1144-1147`).
///
/// The port keeps the `MapHash` order (the focus must not change the
/// snapshot/CRC), so instead of rotating the list the ring is walked from the unit
/// **after** `selected` and wraps around once — the same sequence the C++ rotation
/// produces, without the mutation. `None` — the cell has no other selectable unit,
/// or `selected` is not in the cell's list (the C++ scan does not reach it either in
/// that case: the tape/decal scan finds no other unit).
pub fn next_stacked_unit(state: StateRef<'_>, selected: UnitId, cell: Point) -> Option<UnitId> {
    let ids = state.units_at(cell);
    let count = ids.len();

    if count < 2 {
        return None;
    }

    // `Hash_MapHash.Remove(selected)` + `Add(..., true)`: the scan starts at the
    // unit that followed the selected one in the (unrotated) cell list.
    let start = ids.iter().position(|id| *id == selected)?;
    let owner_team = state.unit(selected)?.team;

    for step in 1..count {
        let id = ids[(start + step) % count];

        if id == selected {
            continue;
        }

        let Some(unit) = state.unit(id) else {
            continue;
        };

        // `((*it).flags & flags) && !((*it).flags & GROUND_COVER) &&
        // (*it).GetOrder() != ORDER_IDLE` (`access.cpp:1504`).
        if unit.flags & unit_flags::SELECTABLE == 0
            || unit.flags & unit_flags::GROUND_COVER != 0
            || unit.orders == UnitOrder::Idle
        {
            continue;
        }

        // `unit2->IsVisibleToTeam(unit1->team)` (`game_manager.cpp:6285`).
        if !unit.is_visible_to_team(owner_team) {
            continue;
        }

        return Some(id);
    }

    None
}

/// Whether the unit can receive a move order from the HUD.
///
/// Ground and sea — yes (`find_ground_path` route). Air ones need
/// `Paths_GetAirPath` with pixel geometry (`MovePathData::Air`), so the
/// HUD does not move them yet (see README, "Limitations").
pub fn unit_can_move(unit: &UnitInfo) -> bool {
    matches!(
        unit.environment(),
        Some(Environment::Ground | Environment::Sea | Environment::Amphibious)
    )
}

// ---------------------------------------------------------------------------
// App methods: selection, orders, End Turn
// ---------------------------------------------------------------------------

// Selection, orders and End Turn read/mutate only the facade and the UI state,
// never the transport policy — so they live in the dispatcher-agnostic `App<D>`
// surface (`game-universe-stage-c.md` §2). The generic `App::select_next_unit`
// calls `select_unit`, and the network driver sends the same queued orders.
impl<D: Dispatcher> App<D> {
    /// HUD state (selection, log, preview).
    pub fn hud(&self) -> &HudState {
        &self.hud
    }

    /// Editable HUD state.
    pub fn hud_mut(&mut self) -> &mut HudState {
        &mut self.hud
    }

    /// Whether `Shift` is pressed — C++ `GameManager_IsShiftKeyPressed` (cursor
    /// `CURSOR_WAY`, route by points).
    pub fn shift_pressed(&self) -> bool {
        self.hud.shift_pressed
    }

    /// Sets the `Shift` state (SDL modifier layer/QA).
    pub fn set_shift_pressed(&mut self, pressed: bool) {
        self.hud.shift_pressed = pressed;
    }

    /// Local player team (`player_team` of the match).
    pub fn player_team(&self) -> TeamId {
        self.state_ref().player_team()
    }

    /// The selected unit, if it still exists.
    pub fn selected_unit(&self) -> Option<&UnitInfo> {
        self.hud.selected.and_then(|id| self.state_ref().unit(id))
    }

    /// Selects a unit (a stale id is ignored on read).
    pub fn select_unit(&mut self, id: Option<UnitId>) {
        self.hud.select(id);
        // `WINDOW_CORNER_FLIC` portrait: the new unit immediately gets frame 0 of its FLC
        // (`GameManager_MenuUnitSelect` → `MenuCreateFlic`).
        self.refresh_portrait();
    }

    /// Takes the accumulated HUD orders for sending to the session.
    pub fn take_outgoing_orders(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.hud.pending)
    }

    /// Flushes the HUD command queue locally (demo mode without the network).
    ///
    /// This is the **command channel** with immediate application: every command
    /// already sits in [`hud::HudState::pending`] (built by the HUD, the menus or
    /// the build site), and the demo has no session driver to `submit` it, so it
    /// goes through the facade's immediate entry
    /// ([`GameUniverse::apply_now`]) — exactly like a packet from the network.
    /// Returns the number of applied commands.
    ///
    /// SDL/UI Stage B (B3): the immediate application is byte-equivalent to
    /// `submit` + the next `tick` for every command kind the UI puts here
    /// (`tests/channel_equivalence.rs`); `06` is not flushed through this method —
    /// the turn close uses `end_local_turn` (B1).
    pub fn flush_orders(&mut self) -> usize {
        let pending = std::mem::take(&mut self.hud.pending);
        let mut applied = 0;

        for command in pending {
            if self.apply_immediate(command) == max_core::events::ApplyOutcome::Applied {
                applied += 1;
            }
        }

        applied
    }

    /// End Turn of a demo (non-local, non-network) match.
    ///
    /// SDL/UI Stage B, B1 (owner decision 1): the demo path closes the turn through
    /// the facade's local-machine entry [`GameUniverse::end_local_turn`] — the same
    /// atomic operation a local match uses (immediate `06`, `enter_end_turn`, one
    /// run of the team-turn machine). It is **not** `submit(06)`: a queued `06` is
    /// applied inside the next `tick` and enters `EndTurn` again, which would shift
    /// the snapshot by a tick and close the wrong phase (stage-B §5 gate).
    ///
    /// The dispatcher gate inside the facade keeps a network match out of the
    /// machine (`Dispatcher::advances_turns`); a network match closes its turn
    /// through the barrier FSM, not through this method.
    ///
    /// `true` — the machine finished the match (`check_end_game_conditions` inside
    /// `finish_turn`); the log line reports it.
    ///
    /// The turn close waits for walking units (`max_core::ClosingTurn`): the
    /// movement budget paces them on every tick, and the machine runs on the tick that
    /// ends the walk, so the log line says that the turn is waiting for them.
    pub fn end_turn(&mut self) -> bool {
        let team = self.state_ref().player_team();

        // `GameManager_TurnTimerValue == 0`: this demo entry has no local turn clock
        // (no `LocalGame`), so the value is zero, as in a match with the turn limit
        // off (`settings["timer"] == 0`). The simulation reads it only at a blocked
        // route cell (`GroundPath::Execute`, `groundpath.cpp:415-423`).
        let timer_zero = self
            .local()
            .is_none_or(|local| local.setup.timer == 0 || local.timer_left <= 0.0);

        let over = if timer_zero {
            self.universe.end_local_turn_timed_out(team)
        } else {
            self.universe.end_local_turn(team)
        };
        let line = if over {
            "End Turn: game over".to_string()
        } else if self.universe.turn_close_pending() {
            "End Turn: waiting for units to finish moving".to_string()
        } else {
            format!("End Turn: turn {} begins", self.state_ref().turn_counter())
        };

        self.hud.push_log(line);
        over
    }
}

// The turn timer value is read by the panel for every application type; the local
// match is the only one that counts it (`App::local`, dispatcher-agnostic field).
impl<D: Dispatcher> App<D> {
    /// Remaining turn timer in seconds — `GameManager_TurnTimerValue`.
    ///
    /// C++ stores it as an integer number of seconds and decreases it by 1 per second
    /// (`GameManager_SyncTurnTimer`, `game_manager.cpp:5033`); the panel shows
    /// `"%2.2i:%2.2i"` of this value (`GameManager_DrawTurnTimer`). In the port
    /// the local match counts `f32` seconds ([`crate::local::LocalGame`]),
    /// so `ceil` is taken here — exactly the number C++ would show in
    /// the current second (`180.0 → «03:00»`, `179.4 → «03:00»`, `178.9 → «02:59»`).
    ///
    /// Network matches do not model the turn timer (in C++ it lives in
    /// `Remote_UpdatePauseTimer`): there the panel value remains, by default 0 —
    /// `GameManager_DrawTurnTimer(0)` → «00:00» in `COLOR_RED`.
    pub fn turn_timer_seconds(&self) -> u32 {
        if let Some(local) = self.local() {
            let seconds = local.timer_left.ceil();

            return seconds.clamp(0.0, 3599.0) as u32;
        }

        self.hud().panels.timer_seconds
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Everything [`render_hud`] needs: match state + UI state.
#[derive(Clone, Copy)]
pub struct HudView<'a> {
    /// Match state (units, map, resources).
    pub state: StateRef<'a>,
    /// Selection, log, preview, buttons.
    pub hud: &'a HudState,
    /// Camera: minimap/route line in screen coordinates.
    pub viewport: &'a Viewport,
    /// Local player team.
    pub team: TeamId,
    /// Status line (session/connection/error).
    pub status: &'a str,
}

/// Draws the HUD over the ready map frame.
///
/// Order: path preview → resource bar → log → bottom panel
/// (minimap, unit panel, buttons) → status line. Nothing panics:
/// all rectangles are clamped to the frame, outside the frame `RgbaBuffer::set`
/// returns `false`.
pub fn render_hud(buffer: &mut RgbaBuffer, view: &HudView<'_>) {
    let layout = hud_layout(buffer.width(), buffer.height());

    // Route arrows of the selected unit (`GameManager_RenderScanRangeIndicators`,
    // `game_manager.cpp:936-951`). The original has no other route preview: nothing is
    // drawn between the click and the path of the order, so the port draws nothing
    // either (the former polyline of the "order clicked" state is gone).
    let markers = view
        .hud
        .selected
        .and_then(|id| view.state.unit(id))
        .filter(|unit| crate::render::draws_unit_path(unit, view.team))
        .map(|unit| view.state.path_markers(unit))
        .unwrap_or_default();

    if !markers.is_empty() {
        // The HUD frame has no game palette in scope: the markers use the fixed
        // preview colors, the shape/color split comes from the simulation path.
        crate::render::draw_path_markers_hud(buffer, view.viewport, &markers);
    }
    // Resource bar.
    if !layout.top_bar.is_empty() {
        buffer.fill_rect(layout.top_bar, HUD_PANEL);
        buffer.fill_rect(
            PixelRect::new(
                layout.top_bar.ulx,
                layout.top_bar.lry() - 1,
                layout.top_bar.width,
                1,
            ),
            HUD_BORDER,
        );
        draw_line_limited(
            buffer,
            layout.top_bar.ulx + 4,
            layout.top_bar.uly + 3,
            layout.top_bar.width - 8,
            &resources_line(view.state, view.team),
            HUD_TEXT,
        );
    }

    // The message log and the status line are the port's own diagnostics
    // (`LOCAL · turn …`, `IN SESSION · … tick=… turn=…`, `PATH n steps`): they
    // are drawn only with the explicit `--debug-text` switch, so a normal run
    // shows the original screen without them.
    if crate::debug_text::enabled() {
        draw_log(buffer, &layout, view.hud);
    }

    // Bottom panel.
    if !layout.bar.is_empty() {
        buffer.fill_rect(layout.bar, HUD_PANEL);
        buffer.fill_rect(
            PixelRect::new(layout.bar.ulx, layout.bar.uly, layout.bar.width, 1),
            HUD_BORDER,
        );
    }

    draw_minimap(
        buffer,
        layout.minimap,
        view.state,
        view.viewport,
        view.team,
        view.hud.selected,
    );
    draw_unit_panel(buffer, &layout, view);

    let status = crate::debug_text::status(view.status);

    if !layout.status.is_empty() && !status.is_empty() {
        draw_line_limited(
            buffer,
            layout.status.ulx,
            layout.status.uly + 2,
            layout.status.width,
            status,
            HUD_TEXT_DIM,
        );
    }

    render_ui(buffer, &hud_ui(&layout, view.hud));
    draw_chat_input(buffer, &layout, view.hud);
}

/// Chat input line rectangle: the bar above the HUD bottom panel.
///
/// A separate function so that tests and drawing see the same rect.
pub fn chat_input_rect(width: u32, height: u32, layout: &HudLayout) -> PixelRect {
    let bar_width = width.max(1) as i32;
    let bar_height = height.max(1) as i32;
    let rect_height = (GLYPH_HEIGHT + 8).max(0);
    let rect_width = (bar_width - HUD_MARGIN * 2).clamp(0, 420);
    let above_bar = layout.bar.uly - rect_height - HUD_MARGIN;
    let max_y = (bar_height - rect_height).max(0);
    let y = above_bar.clamp(0, max_y);

    PixelRect::new(HUD_MARGIN, y, rect_width, rect_height)
}

/// Chat input line over the HUD: `Say: <text>_`.
///
/// Drawn last, so it is not overlapped by the log/buttons; while the input
/// is closed, it takes not a single pixel.
fn draw_chat_input(buffer: &mut RgbaBuffer, layout: &HudLayout, hud: &HudState) {
    if !hud.chat.is_active() {
        return;
    }

    let rect = chat_input_rect(buffer.width(), buffer.height(), layout);

    if rect.is_empty() {
        return;
    }

    buffer.fill_rect(rect, HUD_PANEL);
    stroke(buffer, rect, HUD_BORDER);

    let line = format!("Say: {}_", hud.chat.message());

    draw_line_limited(
        buffer,
        rect.ulx + 4,
        rect.uly + 4,
        rect.width - 8,
        &line,
        HUD_TEXT,
    );
}

/// UI state of the HUD buttons (End Turn / Menu) for [`render_ui`].
///
/// The theme has a transparent background: `render_ui` does not fill the frame and draws only
/// the buttons themselves over the map.
pub fn hud_ui(layout: &HudLayout, hud: &HudState) -> UiState {
    let theme = UiTheme {
        background: Rgba::TRANSPARENT,
        panel: Rgba::TRANSPARENT,
        ..UiTheme::default()
    };
    let widgets = HudButton::ALL
        .into_iter()
        .map(|button| Widget::Button(Button::new(button.label(), layout.button(button))))
        .collect();
    let mut ui = UiState::with_theme(widgets, theme);
    ui.hover = hud.hover_button.map(HudButton::index);

    ui
}

/// Team resource line: gold + total complex stocks.
pub fn resources_line(state: StateRef<'_>, team: TeamId) -> String {
    let index = usize::from(team.0);
    let units = state.team_units().get(index);
    let gold = units.map(|units| units.gold()).unwrap_or(0);
    let mut raw = 0i32;
    let mut fuel = 0i32;
    let mut complex_gold = 0i32;
    let mut power = 0i32;
    let mut workers = 0i32;
    let mut buildings = 0i32;

    if let Some(units) = units {
        for complex in units.complexes() {
            raw += i32::from(complex.raw);
            fuel += i32::from(complex.fuel);
            complex_gold += i32::from(complex.gold);
            power += i32::from(complex.power);
            workers += i32::from(complex.workers);
            buildings += i32::from(complex.buildings);
        }
    }

    format!(
        "TEAM {index}  GOLD {gold}  RAW {raw}  FUEL {fuel}  GOLD+ {complex_gold}  POWER {power}  WORKERS {workers}  BLD {buildings}"
    )
}

/// Panel lines of the selected unit: name/type, HP, ammo, order, cell.
pub fn unit_panel_lines(state: StateRef<'_>, id: UnitId) -> Vec<String> {
    let Some(unit) = state.unit(id) else {
        return vec!["(unit gone)".to_string()];
    };

    // `UnitInfo::GetName`: the user name or `"Type <unit_id>"` — the same caption
    // as the 1:1 panels ([`crate::panels::unit_name`]).
    let name = crate::panels::unit_name(unit);
    let max_hits = unit.base_values.get_attribute(ATTRIB_HITS);
    let max_ammo = unit.base_values.get_attribute(ATTRIB_AMMO);

    vec![
        format!("{name} [{:?}]", unit.unit_type),
        format!("HP {}/{}", unit.hits, max_hits.max(0)),
        format!("AMMO {}/{}", unit.ammo, max_ammo.max(0)),
        format!("ORDER {:?} {:?}", unit.orders, unit.state),
        format!("GRID {},{}  TEAM {}", unit.grid.x, unit.grid.y, unit.team.0),
    ]
}

/// Minimap cell color by its surface.
pub fn surface_color(surface: Surface) -> Rgba {
    TileStyle::default().base_color(surface).darken(5)
}

/// Draws the minimap 112×112 → `rect`: surface, camera, own team units.
///
/// Cells are sampled (`px * 112 / width`), so the minimap works at
/// any panel size, not only 112×112.
pub fn draw_minimap(
    buffer: &mut RgbaBuffer,
    rect: PixelRect,
    state: StateRef<'_>,
    viewport: &Viewport,
    team: TeamId,
    selected: Option<UnitId>,
) {
    if rect.is_empty() {
        return;
    }

    for py in 0..rect.height {
        for px in 0..rect.width {
            let tile_x = (px * i32::from(MAP_WIDTH) / rect.width) as i16;
            let tile_y = (py * i32::from(MAP_HEIGHT) / rect.height) as i16;
            let color = surface_color(state.map().surface.get(tile_x, tile_y));

            buffer.set(rect.ulx + px, rect.uly + py, color);
        }
    }

    // Camera view rectangle.
    if let Some(range) = viewport.visible_tiles() {
        let x0 = rect.ulx + range.x0 as i32 * rect.width / i32::from(MAP_WIDTH);
        let y0 = rect.uly + range.y0 as i32 * rect.height / i32::from(MAP_HEIGHT);
        let x1 = rect.ulx + (range.x1 as i32 + 1) * rect.width / i32::from(MAP_WIDTH);
        let y1 = rect.uly + (range.y1 as i32 + 1) * rect.height / i32::from(MAP_HEIGHT);
        let view = PixelRect::from_corners(
            x0.min(rect.lrx() - 1),
            y0.min(rect.lry() - 1),
            x1.max(x0 + 1).min(rect.lrx()),
            y1.max(y0 + 1).min(rect.lry()),
        );

        stroke(buffer, view, HUD_TEXT_DIM);
    }

    // Own team units (and the selected one — larger and in the team color).
    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        let px = rect.ulx + i32::from(unit.grid.x) * rect.width / i32::from(MAP_WIDTH);
        let py = rect.uly + i32::from(unit.grid.y) * rect.height / i32::from(MAP_HEIGHT);
        let color = team_color(unit.team);
        let radius = if selected == Some(id) { 1 } else { 0 };

        for dy in -radius..=radius {
            for dx in -radius..=radius {
                buffer.set(px + dx, py + dy, color);
            }
        }
    }

    stroke(buffer, rect, HUD_BORDER);
}

/// Cell center on the screen (in frame pixels).
pub fn tile_center(viewport: &Viewport, grid: Point) -> (i32, i32) {
    let rect = viewport.tile_rect(grid.x, grid.y);

    (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

/// Bresenham line (inclusive) in `color`; outside the frame — ignored.
pub fn draw_line(buffer: &mut RgbaBuffer, from: (i32, i32), to: (i32, i32), color: Rgba) {
    let (mut x, mut y) = from;
    let dx = (to.0 - from.0).abs();
    let dy = -(to.1 - from.1).abs();
    let step_x = if from.0 < to.0 { 1 } else { -1 };
    let step_y = if from.1 < to.1 { 1 } else { -1 };
    let mut error = dx + dy;

    loop {
        buffer.set(x, y, color);

        if x == to.0 && y == to.1 {
            break;
        }

        let doubled = 2 * error;

        if doubled >= dy {
            error += dy;
            x += step_x;
        }
        if doubled <= dx {
            error += dx;
            y += step_y;
        }
    }
}

/// 1 px frame along the rectangle edges.
fn stroke(buffer: &mut RgbaBuffer, rect: PixelRect, color: Rgba) {
    if rect.is_empty() {
        return;
    }

    buffer.fill_rect(PixelRect::new(rect.ulx, rect.uly, rect.width, 1), color);
    buffer.fill_rect(
        PixelRect::new(rect.ulx, rect.lry() - 1, rect.width, 1),
        color,
    );
    buffer.fill_rect(PixelRect::new(rect.ulx, rect.uly, 1, rect.height), color);
    buffer.fill_rect(
        PixelRect::new(rect.lrx() - 1, rect.uly, 1, rect.height),
        color,
    );
}

/// A text line clipped to `max_width` (monospace font).
fn draw_line_limited(
    buffer: &mut RgbaBuffer,
    x: i32,
    y: i32,
    max_width: i32,
    text: &str,
    color: Rgba,
) {
    let max_chars = (max_width.max(0) / GLYPH_WIDTH) as usize;

    if max_chars == 0 {
        return;
    }

    let line: String = text.chars().take(max_chars).collect();

    draw_text_line(buffer, x, y, &line, color);
}

/// Log panel: the last lines that fit into the rectangle.
fn draw_log(buffer: &mut RgbaBuffer, layout: &HudLayout, hud: &HudState) {
    let panel = layout.log_panel;

    if panel.is_empty() || hud.log.is_empty() {
        return;
    }

    buffer.fill_rect(panel, HUD_PANEL);
    stroke(buffer, panel, HUD_BORDER);

    let max_lines = ((panel.height - 8).max(0) / GLYPH_HEIGHT).max(1) as usize;
    let start = hud.log.len().saturating_sub(max_lines);

    for (row, (kind, line)) in hud.log.iter().skip(start).enumerate() {
        // An "AI thinking" line is diagnostics, not a game message: it stays muted so
        // it cannot be mistaken for a chat line or a turn report.
        let color = if kind.is_ai_thinking() {
            HUD_TEXT_DIM
        } else {
            HUD_TEXT
        };

        draw_line_limited(
            buffer,
            panel.ulx + 4,
            panel.uly + 4 + row as i32 * GLYPH_HEIGHT,
            panel.width - 8,
            line,
            color,
        );
    }
}

/// Selected unit panel (or a control hint without a selection).
fn draw_unit_panel(buffer: &mut RgbaBuffer, layout: &HudLayout, view: &HudView<'_>) {
    let panel = layout.unit_panel;

    if panel.is_empty() {
        return;
    }

    buffer.fill_rect(panel, HUD_PANEL);
    stroke(buffer, panel, HUD_BORDER);

    let lines = match view.hud.selected {
        Some(id) if view.state.unit(id).is_some() => {
            let mut lines = unit_panel_lines(view.state, id);

            // `PATH n steps` is a route diagnostic of the port, not original UI:
            // only with `--debug-text`.
            if crate::debug_text::enabled() {
                if let Some(preview) = view
                    .hud
                    .preview
                    .as_ref()
                    .filter(|preview| preview.unit == id)
                {
                    lines.push(format!("PATH {} steps", preview.len()));
                }
            }

            lines
        }
        // No control hints: the original game window has no instruction text
        // (the map area shows only the units and the message box), so this
        // fallback panel keeps a single neutral line (manual-run defect: debug
        // labels left over in the UI).
        _ => vec!["No unit selected".to_string()],
    };

    let max_lines = ((panel.height - 8).max(0) / GLYPH_HEIGHT).max(1) as usize;

    for (row, line) in lines.iter().take(max_lines).enumerate() {
        draw_line_limited(
            buffer,
            panel.ulx + 4,
            panel.uly + 4 + row as i32 * GLYPH_HEIGHT,
            panel.width - 8,
            line,
            HUD_TEXT,
        );
    }
}

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;
