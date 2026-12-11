//! HUD state and its transitions.
//!
//! Split from `hud` under HR-2.2; behaviour-neutral.

use super::*;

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
    /// Background style of [`Self::hint`] — one of the three owner notification
    /// classes (`NotificationStyle`): negative (white on semi-transparent red),
    /// informational (white on semi-transparent dark) or warning (white on
    /// semi-transparent orange). UI state, not part of the snapshot/CRC.
    pub hint_style: crate::panels::NotificationStyle,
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
    /// Pending double-click marker of the window layer:
    /// `Some((x, y))` — the next left press at `(x, y)` is the second press of a
    /// real double click (SDL `MouseButtonEvent::clicks >= 2`, or the 500 ms
    /// fallback detector). The marker arrives **before** its press and is taken by
    /// it ([`Self::take_double_click`]); a marker without a press is dropped by the
    /// next one. UI state: not part of the snapshot/CRC.
    double_click: Option<(i32, i32)>,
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
            hint_style: crate::panels::NotificationStyle::Info,
            locked_units: Vec::new(),
            rename: None,
            multi_select: None,
            double_click: None,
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

    /// Writes a canonical strategic-layer line (`Strategy changed: …` /
    /// `Strategy override: …`) to the log as its own entry.
    ///
    /// The line is diagnostics of the driver (`docs/ai/strategic-layer-risks.md` §4,
    /// owner decision 2026-12-06): it is not a `Command` and not a chat line, and the
    /// driver drains each line exactly once ([`max_drivers::PlayerDriver::take_strategy_log`]),
    /// so no de-duplication is needed here. The canonical format is kept verbatim.
    pub fn push_strategy_line(&mut self, line: &str) -> bool {
        if line.is_empty() {
            return false;
        }

        self.log.push_kind(LogKind::Strategy, line);

        true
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

    /// Shows a hint above the map with one of the three notification styles.
    pub fn set_hint(&mut self, text: impl Into<String>) {
        self.set_hint_styled(text, crate::panels::NotificationStyle::Info);
    }

    /// Shows a hint with an explicit [`crate::panels::NotificationStyle`] — the
    /// owner class of the event (negative/informational/warning).
    pub fn set_hint_styled(
        &mut self,
        text: impl Into<String>,
        style: crate::panels::NotificationStyle,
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
    /// at press (`GameManager_SelectedUnit`); `double_click` carries the QoL marker
    /// of [`Self::take_double_click`].
    pub fn begin_multi_select(
        &mut self,
        press_screen: (i32, i32),
        anchor: (i32, i32),
        unit: Option<UnitId>,
        double_click: bool,
    ) {
        self.multi_select = Some(MultiSelectDrag::new(
            press_screen,
            anchor,
            unit,
            double_click,
        ));
    }

    /// Records the double-click marker of the window layer for the press that
    /// follows (`InputEvent::MouseDoubleClick`).
    pub fn note_double_click(&mut self, x: i32, y: i32) {
        self.double_click = Some((x, y));
    }

    /// Takes the double-click marker for the left press at `(x, y)` — the press
    /// consumes it, and a marker of another point (a lost press) is dropped.
    pub fn take_double_click(&mut self, x: i32, y: i32) -> bool {
        let double_click = self.double_click == Some((x, y));
        self.double_click = None;

        double_click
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

        if drag.current.is_some()
            || dx > MultiSelectDrag::THRESHOLD
            || dy > MultiSelectDrag::THRESHOLD
        {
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
