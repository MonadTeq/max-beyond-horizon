# Owner bug list — 2026-12-11: reports row marker & double-click, workshop timer, turn-start building report

Date: 2026-12-11. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: four owner items of 2026-12-11. For every item: the oracle rule with file:line, the
port status with file:line, and what to change. The summary table below is the short form;
the sections after it carry the evidence.

Terminology (per `object-classifier.md` / `glossary.md`): "row selector" = the selected-unit
mark of `GameManager_DrawUnitSelector`; "workshop" = the repair-shop screen
(`RepairShopMenu`, the `HANGAR`/`DOCK`/`DEPOT`/`BARRACKS` container screen); "INFO" =
`MESSAGE_BOX_INFO` (ordinary status text, `message_manager.hpp:37`).

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | Reports — the `Units` row selector overlaps the unit stats | `reportmenu.cpp:719-723` — the selector is `GameManager_DrawUnitSelector` over the icon cell only, x `[20,52]`, y `[uly+9,uly+41]` (the stats start at `ulx+117`) | `reports/draw.rs:700-729` `draw_row_selector` draws a full-row rectangle `(20, uly+4, 458, 42)` — it crosses the stats `x 137..280`, the cell `x 285..325` and the status `x 330+` | Draw the four corner-brackets of `GameManager_DrawUnitSelector` over the icon cell only (`CONTENT.ulx .. CONTENT.ulx+32`, `uly+9 .. uly+41`), not a full-width rectangle |
| 2 | Reports — double-click on a unit does not close + focus the unit | `reportmenu.cpp:1150-1152` (`SelectUnit` sets `exit_loop` on the already-selected row) and `:499-506` (on close, `GameManager_MenuUnitSelect` + `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`) | `reports/input.rs:75-79` returns `Close` on the repeated click (close works), but `ui/input_menus.rs:250-268` calls only `app.close_reports()`/`select_unit` — no camera centre | On close, `app.center_camera_on_unit(selected)` when the selection changed during the report (`menus_build.rs:76-83`) |
| 3 | Workshop — the turn timer is not vertically centred; button captions | `game_manager.cpp:2154-2188` — timer box `(524,10,62,24)`, `Text_TextBox(…, horizontal=true, vertical=true)` → text top y=17; captions are `GNW_TEXT_FONT_5` (10 px) at `repairshopmenu.cpp:163,438` | `panels/panel.rs:712-728` `draw_modal_turn_timer` draws at `rect.uly=10` (top-aligned, 7 px too high); captions already `GnwFontId::Font5` (`repairshopmenu/draw.rs:329,371`) | Vertically centre the timer text (`y = uly + (height + 1 − font.height()) / 2` → 17); keep captions at `Font5` (10 px), not `Font2` |
| 4 | Turn-start report of completed buildings (INFO) | `game_manager.cpp:8103-8181` `GameManager_ReportNewUnitsMessage` → `MESSAGE_BOX_INFO` `:8180`, called from `ProgressBuildState` `:8195-8197`; secondary "Finished building" hint `:7893-7933` | Already ported — `local.rs:161-231` `new_units_message` + `local/turn.rs:382-412` (`NoticeKind::UnitBuilt` → `Info`), and `panels/status.rs:211-243` `builder_status_message` | Nothing missing at the message level; pin the concrete scenario (which builder path / mode) if a specific case is still silent |

---

## 1. Reports — the `Units` row selector overlaps the unit statistics

### 1.1 Oracle rule

`ReportMenu::DrawUnits` (`reportmenu.cpp:674-730`) lays out one 50 px row per unit on top of
a 56 px slot (`row_limit = 448 / 8`, `:683`; `window_uly = 17 + (56 − 50) / 2 = 20`, `:691`).
The row's content is strictly columned:

- icon `ReportStats_DrawListItemIcon` at `(window_ulx + 16, window_uly + 25)` (`:694-695`);
- display name `Text_TextBox(…, window_ulx + 35, …, 80, 50, …)` (`:701`);
- **statistics** `ReportStats_Draw(…, bounds)` with `bounds = (window_ulx + 117 … window_ulx + 260, 50 px)` (`:703-708`) — i.e. `x` from `20 + 117 = 137` to `20 + 260 = 280`;
- cell `"%i,%i"` at `window_ulx + 265` (`:712-714`);
- status `UpdateSelectedUnitStatus(…, window_ulx + 310, …, width − 310, …)` (`:716-717`).

The selected-row mark is the icon selector, confined to the icon cell (`reportmenu.cpp:719-723`):

```cpp
// reportmenu.cpp:719-723
if (GameManager_SelectedUnit == units[i]) {
    GameManager_DrawUnitSelector(window.buffer, window.width, window_ulx, window_uly + 9, window_ulx,
                                 window_uly + 9, window_ulx + 32, window_uly + 41,
                                 (units[i].flags & BUILDING) ? 0x40000 : 0x20000, units[i].flags & BUILDING);
}
```

`GameManager_DrawUnitSelector` (`game_manager.cpp:744-836`) draws the **four corner brackets**
of a square whose box is `x ∈ [window_ulx, window_ulx + 32]`, `y ∈ [window_uly + 9, window_uly + 41]`
(`offsetx = window_ulx`, `item_height = window_ulx + 32`, `height = window_uly + 9`,
`top = window_uly + 41`). With `window_ulx = report_screen_image->GetULX() = 20`, the mark spans
`x 20..52` — it never reaches the statistics (`x 137..280`).

### 1.2 Port root

`reports/draw.rs:700-729` replaces the icon selector with a full-row rectangle:

```rust
// reports/draw.rs:700-702
pub(crate) fn draw_row_selector(frame: &mut RgbaBuffer, uly: i32, palette: &UiPalette) -> u32 {
    let color = palette.rgba(0x02);
    let rect = PixelRect::new(CONTENT.ulx, uly + 4, CONTENT.width - 1, 42);
```

`CONTENT = (20, 17, 459, 448)` (`reports.rs:95`), so the rectangle is `x 20..478` ×
`y uly+4..uly+46`. It is drawn over the statistics (`x 137..280`), the cell (`x 285..325`)
and the status (`x 330+`), which is the "marker rides over the unit's figures" defect.

### 1.3 What to change

Replace `draw_row_selector` with the corner-bracket mark of `GameManager_DrawUnitSelector`
over the icon cell only: box `x [CONTENT.ulx, CONTENT.ulx + 32]`, `y [uly + 9, uly + 41]`
(`reportmenu.cpp:719-723`). The four brackets are drawn by the same
`draw_line`/`report_line` primitive already used by `draw_row_selector`; only the geometry
(and the bracket shape, not a closed rectangle) changes. The mark must not extend past
`CONTENT.ulx + 32` on the right.

---

## 2. Reports — double-click on a unit should close the screen and centre on it

### 2.1 Oracle rule

There is no timer-based double-click; "double-click" is **a second click on the already
selected row**. `ReportMenu::SelectUnit(index)` (`reportmenu.cpp:1148-1175`) closes the
window when the clicked row is already the selected unit:

```cpp
// reportmenu.cpp:1150-1152
if (GameManager_SelectedUnit == units[index]) {
    exit_loop = true;
} else {
    // ... GameManager_SelectedUnit = units[index]; ...
}
```

After the `Run` loop (`reportmenu.cpp:495-506`) the screen re-centres the map on the unit
when the selection changed during the report:

```cpp
// reportmenu.cpp:499-506
if (selected_unit != GameManager_SelectedUnit) {
    GameManager_MenuUnitSelect(&*GameManager_SelectedUnit);
    if (GameManager_SelectedUnit != nullptr) {
        GameManager_UpdateMainMapView(MAP_VIEW_CENTER, GameManager_SelectedUnit->grid_x,
                                      GameManager_SelectedUnit->grid_y);
    }
}
```

So: first click selects the unit, the second click (on the now-selected row) closes, and the
close path calls `GameManager_MenuUnitSelect` + `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`
to focus the map on it (`selected_unit` is the unit captured at `Run()` entry, `:408`).

### 2.2 Port root

`reports/input.rs:60-83` does close on the repeated click:

```rust
// reports/input.rs:75-79
if selected == Some(id) {
    return ReportAction::Close;
}
return ReportAction::SelectUnit(id);
```

But the action dispatcher (`ui/input_menus.rs:250-268`) never centres the camera:
`SelectUnit(id)` runs `app.select_unit(Some(id))` + `session_show_unit_status` (no centre),
and `Close` runs only `app.close_reports()`. The `App::center_camera_on_unit` helper that
mirrors `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)` already exists
(`menus_build.rs:76-83`) but is not called from the reports close path.

### 2.3 What to change

When the reports screen closes after the selection changed during the report, call
`app.center_camera_on_unit(selected)` (mirror `reportmenu.cpp:499-506`). Concretely: remember
`hud.selected` at `open_reports` (or capture it in the `Close` arm) and, on `Close`, if it
differs from the currently selected unit, centre on the selected unit. The first click's
`SelectUnit` arm may stay as is; the centre must happen on close (Done/Esc/Enter/double-click),
matching the oracle's single post-loop centre.

---

## 3. Workshop — turn timer not vertically centred; button captions

### 3.1 Oracle rule

**Timer.** The workshop screen draws no timer of its own; the countdown is `GameManager_DrawTimer`
(`game_manager.cpp:2141-2191`), drawn over the top (modal) window while the turn timer ticks
(see also `hangar-buildmenu-dblclick-oracle.md` §4.3). Its geometry is:

```cpp
// game_manager.cpp:2154-2188
bounds.ulx = 524; bounds.uly = 10; bounds.lrx = bounds.ulx + 62; bounds.lry = bounds.uly + 24; // 62×24 at (524,10)
...
Text_SetFont(GNW_TEXT_FONT_5);
Text_TextBox(window.buffer, window.width, text, bounds.ulx, bounds.uly,
             bounds.lrx - bounds.ulx, bounds.lry - bounds.uly, color, true);
```

`Text_TextBox` (`text.cpp:700-743`, declared `text.hpp:34-35` with `vertical_align = true`
default) vertically centres the line: with `font_height = Text_GetHeight() = 10`
(`GNW_TEXT_FONT_5` = 10 px, `text.cpp:107`) and one row,

```cpp
// text.cpp:716-718
if (vertical_align) {
    uly += ((height + 1) - (font_height * row_count)) / 2;   // ((24+1) - 10*1)/2 = 7
}
```

so the text top is at `y = 10 + 7 = 17` (horizontally centred by `horizontal_align = true`).

**Captions.** Every button caption on this screen is `GNW_TEXT_FONT_5` (10 px). The slot
buttons set the font before `SetCaption` (`repairshopmenu.cpp:161-163`), the menu-level
buttons before theirs (`repairshopmenu.cpp:434-438`); `Button::SetCaption` centres the line in
the caption box (`button.cpp:419-450`, `uly_caption = ((height − Text_GetHeight()) / 2) + r->uly`
`:433`). There is no smaller font here — `GNW_TEXT_FONT_2` (9 px) is the report-stats row font
(`reportstats.cpp:259`), not the shop captions.

### 3.2 Port root

**Timer.** `panels/panel.rs:712-728` draws the modal countdown at `MODAL_TURN_TIMER`
`(524,10,62,24)` (`max_render/src/layout.rs:102`) but only horizontally centres it:

```rust
// panels/panel.rs:715-726
let rect = layout::MODAL_TURN_TIMER;
let width = font.text_width(&text) + 1;
let x = rect.ulx + (rect.width - width).max(0) / 2;
draw_text_gnw(frame, x, rect.uly, font, &text, ...);   // rect.uly = 10, no vertical centring
```

The text is drawn at `y = 10` (top-aligned) instead of `y = 17`, i.e. 7 px too high.

**Captions.** `repairshopmenu/draw.rs` already renders both the slot buttons
(`draw_slot_button`, `:329`) and the `…All`/`Done` buttons (`draw_all_button`, `:371`) in
`GnwFontId::Font5`. The earlier divergence recorded in
`hangar-buildmenu-dblclick-oracle.md` §4.2 (Font1/Font2) has since been fixed; the current
captions match the oracle's 10 px. No `Font2` (9 px) change is warranted.

### 3.3 What to change

1. Vertically centre the modal timer text in `draw_modal_turn_timer`: compute
   `y = rect.uly + (rect.height + 1 − font.height()) / 2` (with `font.height() = 10`,
   `rect.height = 24` → `y = 17`), then draw at `(x, y)`. This mirrors
   `Text_TextBox(…, vertical_align = true)`.
2. Keep the button captions at `GnwFontId::Font5` (10 px). The oracle uses 10 px
   (`repairshopmenu.cpp:163,438`), so a switch to `Font2` (9 px) would diverge.

---

## 4. Turn-start report of completed buildings (INFO)

### 4.1 Oracle rule

At the start of a team's turn `GameManager_ProgressBuildState` (`game_manager.cpp:8183-8207`)
runs `GameManager_SpawnNewUnits` (`:8076-8094`) over the ground-cover, land/sea, stationary
and air lists. A construction with `build_time <= build_rate` completes (`SpawnNewUnit()`),
and its `GetConstructedUnitType()` — the **finished building's** type for a mobile builder, the
produced unit's type for a factory — is counted (`:8080-8088`). For the local player the counts
are reported (`:8195-8197`):

```cpp
// game_manager.cpp:8195-8197
if (UnitsManager_TeamInfo[team].team_type == TEAM_TYPE_PLAYER || GameManager_PlayerTeam == team) {
    GameManager_ReportNewUnitsMessage(unit_counters);
}
```

`GameManager_ReportNewUnitsMessage` (`:8103-8181`) builds

- `_(9733)` `"Begin turn %i.\n"` (`:8176`);
- per type, `_(c64e/8d3e/9df3)` `"a new %s"` or `_(5e9c/6fe5/2488)` `"%i new %s"`
  (`:8123-8135`), glued by `_(e3ee)` `" and "` / `_(0a07)` `", "` (`:8137-8151`);
- `_(a8bd)` `" is"` / `_(2cd0)` `" are"` + `_(e3cd)`/`_(9753)` `" available this turn."`
  (`:8155-8174`);

and draws it with the INFO class (`:8180`):

```cpp
// game_manager.cpp:8180
MessageManager_DrawMessage(message, MESSAGE_BOX_INFO, MESSAGE_BOX_MODELESS, false, true);
```

So a finished building is announced as, e.g., `"Begin turn 5.\nA new Power Generator is
available this turn."` — `MESSAGE_BOX_INFO`, modeless, saved to the log (`save_to_log = true`).

A separate, selection-time hint `GameManager_DrawBuilderUnitStatusMessage`
(`game_manager.cpp:7893-7933`) shows `_(1200/74d3/8c62)` `"Finished building %s. To move the %s
out of the factory, …"` / `_(276c/d82e/01d0)` `"… out of the construction site, …"` when the
player selects the builder in `ORDER_STATE_UNIT_READY` — also `MESSAGE_BOX_INFO` (`:7932`).

### 4.2 Port status

Both messages are already ported:

- the turn-start report — `local.rs:161-231` `new_units_message` (counts
  `ProductionEventKind::Spawned | BuildingDone`, builds the same `Begin turn N.\n… available
  this turn.` string) and `local/turn.rs:382-412` `report_turn_start_events`, which shows it via
  `set_notice(message, NoticeKind::UnitBuilt)` (`:403`); `NoticeKind::UnitBuilt → NotificationStyle::Info`
  (`hud/notice.rs:81-86`), the `MESSAGE_BOX_INFO` class, and also `push_log`s it (`save_to_log`);
- the selection-time hint — `panels/status.rs:211-243` `builder_status_message`
  (`FINISHED_FACTORY` / `FINISHED_CONSTRUCTION`, wired through `ui/map_actions.rs:135`).

There is no message-level gap: the completed-building announcement (and its INFO class) exists.

### 4.3 What to change

Nothing at the message level. If a specific case is still silent in practice, pin the exact
scenario first (builder type, turn mode, hot-seat vs simultaneous) — the likely remaining
suspects are a `BuildingDone` event that is not emitted for one builder path (e.g. a
connector/road/water-platform completion, `unitinfo.cpp:3552-3582`, which the port may route
differently) or a plural-name mismatch. Verify against a real frame with a constructor
finishing a building before changing code.

## Developer resolution (2026-12-11)

Implemented in `game-client/crates/max_app`; the oracles (`origins/max-cpp-port/`,
`origins/max-original/`) were read only and not modified. No simulation state,
snapshot or CRC pin changed — all four items are presentation/UI.

| # | Status | Change |
|---|---|---|
| 1 | Fixed | `reports::draw::draw_row_selector` now draws the four 8 px corner brackets of `GameManager_DrawUnitSelector` in the 30×30 icon-cell box at `(CONTENT.ulx, uly + 9)`, colour `0xFF`, instead of the full-row rectangle (`reportmenu.cpp:719-723`, `game_manager.cpp:744-836`). |
| 2 | Fixed | `ReportsMenu::selected_at_open` captures `GameManager_SelectedUnit` at open (`reportmenu.cpp:408`); `App::close_reports` calls `App::center_camera_on_unit` only when the selection changed (`:499-506`). The `Close` action of `session_reports_input` reaches it, so the double-click, `Done`, `Esc` and `Enter` paths all centre. |
| 3 | Timer fixed; captions unchanged | `panels::draw_modal_turn_timer` applies the `Text_TextBox` vertical offset `((24 + 1) − 10) / 2 = 7`, so the text top is `17` (`game_manager.cpp:2154-2188`, `text.cpp:716-718`). The button captions stay `GNW_TEXT_FONT_5` (10 px, `repairshopmenu.cpp:161-163`, `:434-438`): `FONT2` is 9 px **uppercase only** and is the report-stats row font (`reportstats.cpp:259`), not a shop-caption font. A smaller caption would be a deliberate oracle divergence and needs an owner decision, so it was not applied. |
| 4 | Fixed — the analysis's "nothing missing" was wrong for the tick-driven close | `GameUniverse::tick` moves the state's production/research reports into the shared event buffer after the rules phase. When the closing team is still walking, the turn machine runs **inside** that tick, so `start_team_turn` appends the new team's reports after the state was drained: `report_turn_start_events` saw an empty state list and announced only `Begin turn N.`. A dedicated `App::turn_report_events` cursor now supplies those reports; the state list and the cursor are merged (a close between ticks still uses the state). |

### Item 4 — root cause and evidence

The gap is not in the message text or the `INFO` class; it is the **transport**
of the report. In `local/turn.rs::report_turn_start_events` the port read only
`GameUniverse::take_production_events` (the state queue). The facade already
drains that queue into `GameEvent::Production` on every `tick`
(`universe_lifecycle.rs` phase 5), and an end-of-turn close with pending movement
runs the team-turn machine from that same tick. The report therefore arrived on
the bus and never in the state.

Evidence: `qa/scripts/production.qa` (strengthened in this change) now asserts
`hint=A new Training Hall is available this turn` at turn 11 and
`hint=A new Infantry is available this turn` at turn 13; both were plain
`Begin turn N.` before the fix. The regression is locked by
`build_lifecycle_interactive::interactive_build_cycle_with_real_dt_marks_and_reveals_on_left_click`
(it fails with the cursor merge removed, passes with it) and by the strengthened
`production.qa` assertions.

### Item 3 — the caption instruction

The owner wording ("button font even smaller") was checked against the oracle
and the port: every caption on the shop screen is already the oracle's
`GNW_TEXT_FONT_5` (10 px), and there is no smaller ported GNW font with lowercase
(`FONT2` is a 9 px uppercase font). Per the analysis (`§3.3`) the captions were
left unchanged; changing them is a separate deliberate deviation from the
oracle, not a port fix.
