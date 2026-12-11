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

// The `hud` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::hud::*` paths are unchanged.
mod air;
mod app;
mod draw;
mod notice;
mod orders;
mod state;
mod units;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::air::air_attacks_foreign_unit;
pub(crate) use self::air::air_hovers_over_own;
pub use self::air::air_move_over_foreign_unit;
pub use self::air::air_move_over_own_unit;
pub(crate) use self::air::air_ready_for_orders;
pub(crate) use self::app::NetworkTurnTimer;
pub use self::app::NETWORK_AI_TURN_SECONDS;
pub use self::draw::chat_input_rect;
pub use self::draw::draw_line;
pub use self::draw::draw_minimap;
pub use self::draw::hud_ui;
pub use self::draw::render_hud;
pub use self::draw::resources_line;
pub use self::draw::surface_color;
pub use self::draw::tile_center;
pub use self::draw::unit_panel_lines;
pub use self::notice::NoticeKind;
pub use self::orders::attack_cursor_active;
pub use self::orders::build_activate_order;
pub use self::orders::build_air_move_order;
pub use self::orders::build_attack_order;
pub use self::orders::build_builder_exit_click_order;
pub use self::orders::build_builder_exit_order;
pub use self::orders::build_ground_fire_order;
pub use self::orders::build_group_move_order;
pub use self::orders::build_move_order;
pub use self::orders::build_power_order;
pub use self::orders::build_route_plot_order;
pub use self::orders::builder_exit_zone_contains;
pub use self::orders::MoveOrder;
pub use self::state::HudState;
pub use self::units::next_stacked_unit;
pub use self::units::unit_at_grid;
pub use self::units::unit_at_screen;
pub use self::units::unit_at_screen_preferring_selected;
pub use self::units::unit_can_move;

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
    /// The strategic layer's switch/override line
    /// (`Strategy changed: …`, `Strategy override: …`): diagnostics of the driver, not a
    /// game event — owner decision 2026-12-06, every switch is visible
    /// (`docs/ai/strategic-layer-risks.md` §4).
    Strategy,
}

impl LogKind {
    /// Whether this entry is the model's own reasoning.
    pub const fn is_ai_thinking(self) -> bool {
        matches!(self, Self::AiThinking)
    }

    /// Whether this entry is a strategic-layer switch/override line.
    pub const fn is_strategy(self) -> bool {
        matches!(self, Self::Strategy)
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
    /// The press was the second press of a **real double click** (SDL
    /// `MouseButtonEvent::clicks >= 2`, or the 500 ms fallback detector). The QoL
    /// direct screen of the selected unit opens on such a press
    /// ([`crate::App::open_double_click_menu`]); a plain repeated click keeps the
    /// oracle's command menu.
    pub double_click: bool,
}

impl MultiSelectDrag {
    /// Drag threshold in pixels — `labs(dx) > 16 || labs(dy) > 16`
    /// (`game_manager.cpp:4283-4284`).
    pub const THRESHOLD: i32 = 16;

    /// Starts an armed drag (`RenderState = 1`).
    pub fn new(
        press_screen: (i32, i32),
        anchor: (i32, i32),
        unit: Option<UnitId>,
        double_click: bool,
    ) -> Self {
        Self {
            press_screen,
            anchor,
            current: None,
            unit,
            double_click,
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
    let log_width = (w - margin * 2).clamp(0, 320);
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

// ---------------------------------------------------------------------------
// App methods: selection, orders, End Turn
// ---------------------------------------------------------------------------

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

#[cfg(test)]
#[path = "hud_tests.rs"]
mod tests;
