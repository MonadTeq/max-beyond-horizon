# Manual run 2026-11-27: four defects (interception, wheel zoom, slider, cell 001-001)

Source: the owner's manual run (4 defects). Cross-check — `origins/max-cpp-port` (Klei Oracle),
`origins/max-original`/`origins/max-original-dasm` (Interplay Oracle); the oracles were not modified
(the autosave of QA runs `origins/max-original/save10.*` was restored to the committed state).

Each item follows the format: **Oracle** → **Divergence** → **Fix** → **Test** → **Outcome**.

---

## 1. Interception of a moving unit: the enemy fires, the unit STOPS

**Oracle.**

* Turn close: `GameManager_TeamTurnTurnBased`/`GameManager_TeamTurnConcurrent`
  (`origins/max-cpp-port/src/game_manager.cpp:488-490`, `:549-558`) —
  `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`;
  `GameManager_ProgressTurn` (`:2586`) is a full `GameManager_ProcessTick(false)`,
  and it calls `UnitsManager_ProcessOrders()` (`:5182`), i.e. every pass is
  movement + `UnitsManager_AssessAttacks` (reaction fire) + processing of
  `UnitEvent_UnitEvents` (emergency stops).
* `Access_AreTaskEventsPending` (`access.cpp:2269`): among others the
  `UnitsManager_DelayedAttackTargets` list (reaction exchange) and `ORDER_STATE_INIT`.
* Emergency stop: `Access_UpdateMapStatus` (`access.cpp:827-868`) sets
  `UnitEventEmergencyStop` on a moving unit that detected a dangerous enemy
  (`enemy_halt`); `UnitEventEmergencyStop::Process` (`unitevents.cpp:38`) →
  `UnitInfo::StopMovement` (`unitinfo.cpp:3222`) → `GroundPath::CancelMovement`
  (`groundpath.cpp:161`) → `UnitInfo::BlockedOnPathRequest()` (by default
  `mode = true`, `unitinfo.hpp:306`, `unitinfo.cpp:3628`) → `MoveFinished(true)`
  (`unitinfo.cpp:3654`) → `UnitsManager_AddToDelayedReactionList`
  (`unitinfo.cpp:3692-3694`): the stopped unit becomes a reaction target.
* Reaction: `UnitsManager_CheckReaction` (`units_manager.cpp:4709`) —
  `shots > 0`, no `delayed_reaction`, `Access_IsWithinAttackRange`,
  `Access_IsValidAttackTarget`, `UnitsManager_ShouldAttack` (`:4623`: the target is
  visible to the shooter); `UnitsManager_CheckDelayedReactions` (`:4888`) walks the
  teams and fires at targets from the list (including sentries — the second
  `IsTeamReactionPending` loop).

**Divergence.** The port had two defects.

1. `GameState::finish_end_turn_movement` called only `unit_order::process_order`
   for the closing team's units and **did not process `unit_events`** and did not run
   `combat::assess_attacks`. The `UnitEventEmergencyStop` set on entering the enemy
   zone sat in the queue until the next tick: the unit walked the WHOLE route, and at
   the destination `MoveFinished(true)` added it to the target list — the enemy fired
   at the destination point (symptom: "it reaches the destination and explodes at the
   final point, ignoring the attack").
2. `events::process_unit_event` called only the unit-level `stop_movement`
   (`BlockedOnPathRequest`/`MoveFinished` without game state), so even a processed
   stop **did not add the unit to `UnitsManager_DelayedAttackTargets`**: the stop
   happened, but there was no reaction at all.
3. Beyond the oracle's `enemy_halt` (a stop on *detecting* an enemy) there was no
   interception at the moment when an already scouted enemy puts a moving unit into
   its **kill zone** and sees it: `enemy_halt` fires only on a *new* cell reveal
   (`HeatMap::Add` → `Access_OnCellRevealed`), while `UnitsManager_CheckReaction`
   for such an enemy would already be true.

**Fix.**

* `max_core/src/events.rs:96` — `process_unit_event` repeats the oracle's path:
  `StopMovement`; on a stop out of `ORDER_STATE_IN_PROGRESS` —
  `add_to_delayed_reaction_list` (the analog of `MoveFinished(true)`), `Ai_CheckMines` and
  `Ai_EvaluateAttackTargets`.
* `max_core/src/game.rs:2059` (`finish_end_turn_movement`) — every pass is now a full
  order pass (`process_orders`): movement, `AssessAttacks`, processing of
  `UnitEvent_UnitEvents`; the stop is applied before the next cell. The loop predicate
  (`task_events_pending`, `:2130`) is narrowed to the closing team's routes that are
  currently being walked (`path.is_some()` + `IN_PROGRESS`/`IN_TRANSITION`): the
  reaction exchange is resolved on the next order pass (after 1 tick), as before — this
  keeps the shot/AI-turn timings (`ai_turn_timer`, `combat-tb`), while the stopped unit
  is already in the target list and the enemy fires exactly at the stop cell. The
  difference from the oracle is recorded in a doc comment.
* `max_core/src/game.rs:996` (`check_movement_interception`) — on a cell change of a
  moving unit, the enemy's reaction from its lists is checked
  (`MobileLandSea`/`MobileAir`/`Stationary`): `shots > 0`, no `delayed_reaction`, the
  unit is visible to this team, within `ATTRIB_RANGE`, a valid target, `ShouldAttack` →
  `EmergencyStop` is set (deduplicated). Gated by `enemy_halt` and `disable_fire`;
  missiles (`MISSILE_UNIT`) are not intercepted.
* The simulation changes (CRC): stops/reactions that did not exist before were added.
  The existing CRC references and goldens are unaffected because no golden scenario
  contains a turn-edge interception; verified by a full run.

**Test.** `max_core/tests/intercept_reaction.rs` (3):

* `the_turn_close_stops_a_mover_in_the_enemy_range_and_fires_at_the_halt_cell` —
  a RED tank walks 8 cells toward a GREEN tank: `end_local_turn` stops it at
  `20 − ATTRIB_RANGE` (not at the destination), then `AssessAttacks` deals damage
  exactly at the stop cell;
* `a_scouted_enemy_still_intercepts_the_mover` — the enemy is already scouted
  (`SpotByTeam`), the oracle's `enemy_halt` is silent; the interception still fires;
* `enemy_halt_off_lets_the_mover_reach_the_destination` — control: with the setting
  off, the route is walked to the end (the pre-fix behavior).

**Outcome.** The unit stops on entering a visible enemy's kill zone, the enemy opens
fire at the stop cell. Tests green; QA `combat-tb`/`move-input` PASS, golden without
a re-pin.

---

## 2. Map zoom with the mouse wheel

**Oracle.** `GameManager_ProcessInput` (`origins/max-cpp-port/src/game_manager.cpp:6404-6414`):
at `GameManager_IsMainMenuEnabled` — `mouse_get_wheel_delta(&dx, &dy)`, at
`dy != 0` → `GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, Gfx_ZoomLevel + dy, …)`.
`mouse_get_wheel_delta` (`mouse.c:323-325`) returns the accumulated "clicks" ×
`mouse_wheel_sensitivity` (default 3, `settings.cpp:109`);
`mouse_add_wheel_event` (`:312`) quantizes the float delta with a remainder
(`mouse_quantize_wheel_axis`, `:302`). Clamp — `GameManager_ZoomMainMapView`
(`game_manager.cpp:1699-1700`): `MainmapZoomLimit…64` (in the port `MIN_ZOOM…64`).
The real zoom is `MAP_VIEW_ZOOM`: it closes the command popup
(`GameManager_DeinitPopupButtons`, `:1769`).

**Divergence.** The wheel event never reached the UI: `WindowInput`/`InputEvent` had
no wheel, `SdlWindow::poll_input` ignored `SDL_EVENT_MOUSE_WHEEL`, the camera had no
handler.

**Fix.**

* `max_render/src/sdl_window.rs` — `WindowInput::MouseWheel { notches }`,
  quantization `quantize_wheel_axis` (`:176`, the analog of `mouse_quantize_wheel_axis`),
  handling of `Event::MouseWheel` (`:1135`);
* `max_app/src/main.rs` — `WindowInput::MouseWheel → InputEvent::MouseWheel`;
* `max_app/src/ui.rs` — the `InputEvent::MouseWheel(i32)` variant (`:185`),
  `session_mouse_wheel` (`:3684`): `zoom + notches * WHEEL_ZOOM_STEP` (3),
  clamp `MIN_ZOOM…64`, `deinit_popup_buttons` only on an actual change;
* `max_app/src/panels.rs:1489` — `WHEEL_ZOOM_STEP = 3`.

The wheel is handled before the command popup check (as C++ at `IsMainMenuEnabled`),
but after the modal windows (`DisableMainMenu` swallows it).

**Test.** `max_app/tests/playtest_fixes.rs::the_mouse_wheel_zooms_the_map` — one click
down −3, up +3, upper clamp 64, lower `MIN_ZOOM` (8), the popup closes;
`max_render/src/sdl_window_tests.rs::wheel_deltas_quantize_into_notches_with_a_remainder`
— the quantization remainder (¼+¼+¼+¼ = 1 click), negative direction, 2 clicks per
event.

**Outcome.** The wheel zooms the map 1:1 with the oracle; the simulation behavior is
unchanged (CRC unaffected).

---

## 3. Zoom slider calibration

**Oracle.** `GameManager_UpdateZoomSlider` (`game_manager.cpp:1731-1740`):
`offset = ((lrx − ulx − width) × (64 − zoom)) / 60 + width / 2`, then
`WindowManager_LoadSimpleImage(ZOOMPTR, offset + window.ulx, window.uly + 1, true)`.
`WindowManager_DecodeSimpleImage` (`window_manager.cpp:784-785`) subtracts the image's
own hotspot: `ulx -= image->ulx; uly -= image->uly;`. `ZOOMPTR` (`MAX.RES`) — 25×14,
hotspot `ulx = 12`; so the slider's center/hotspot lands exactly at
`window.ulx + offset`, and the image's left edge is 12 px to the left.

**Divergence.** The port took the formula correctly (`zoom_slider_offset` =
`101·(64−zoom)/60+14`), but blitted `ZOOMPTR` at `ZOOM_SLIDER.ulx + offset` **without
subtracting the hotspot** (unlike `DecodeSimpleImage`). The slider stood 12 px to the
right of the track position; in the far-left position (zoom 64) it looked "shifted
to the right".

**Fix.** `max_app/src/panels.rs:1516` — `zoom_pointer_position(zoom, pointer_ulx,
pointer_uly)` = `(slider.ulx + offset − pointer_ulx, slider.uly + 1 − pointer_uly)`;
the drawing (`:1100`s) uses it with the resource's real `ulx/uly`.

**Test.** `max_app/src/panels_tests.rs::zoom_pointer_hot_spot_lands_on_the_slider_position`:
the hotspot `left + 12` equals `slider.ulx + zoom_slider_offset(64)` (and a click on
it gives 64), the slider is fully inside the 130 px window at zooms 8/32/64.

**Outcome.** The slider matches the track position and the inverse transform
`zoom_from_slider_x`. Presentation; the golden drift is only the slider area
(0.066–0.370 % at the 1 % threshold).

---

## 4. Cell 001-001 is visible in the map window (not under the panel)

**Oracle.** `WindowManager_ScaleWindows` (`window_manager.cpp:202-230`):
`WindowManager_MapWidth/MapHeight` — the size of `WINDOW_MAIN_MAP` inside the screen
(448×448 at (180,18) in a 640×480 window). `GameManager_CenterMainMapView`
(`game_manager.cpp:1680-1696`) clamps the center by `WindowManager_MapWidth/Height`,
and `GameManager_UpdateMapDrawBounds` (`:1568-1626`) — by the map's pixel borders:
the left/top edge `ulx = 0`, i.e. the first cell starts exactly at the edge of the
map window.

**Divergence.** The app camera (`Viewport`) was stored and clamped as 640×480 — over
the whole frame. At zoom 64 the frame half-width is 320 world-px = 5 cells, so the
far left/top center position is 320, while `map_viewport()` (448×448) with the same
center gives origin 96: the first 1.5 map cells never reached the map window — cell
001-001 "went under the panel".

**Fix.**

* `max_render/src/viewport.rs:168` — `Viewport::set_view_size(w, h)`: the camera's
  visible area is separated from the frame size; `origin`/`clamp_center`/`visible_tiles`
  use it (`:176`, `:260`, `:352`), `scaled` scales together with the frame;
* `max_app/src/lib.rs:3640-3650` — after asset loading with the active 1:1 chrome,
  view = 448×448 (`WINDOW_MAIN_MAP`), otherwise — the configured frame. The camera can
  reach origin (0,0) and the right/bottom edge (origin = 7168 − 448).

**Test.**

* `max_render/src/viewport_tests.rs::a_smaller_map_view_lets_the_camera_reach_the_map_edge`
  — center 224, origin (0,0), the first cell at (0,0), the last one ends at 448;
* `max_app/tests/map_camera.rs` — with real assets (`init_assets`, `chrome_active`):
  scrolling to the edge → `map_viewport().origin() == (0,0)`, cell `tile_rect(0,0)`
  fully inside `MAIN_MAP`; at the opposite edge the last cell ends exactly at the map
  window border.

**Outcome.** Cell 001-001 is visible in the top-left corner of the map window; the
camera reaches all four edges. Presentation; golden unchanged (scenarios are not at
the map edge).

---

## Validation

* `cargo check --workspace` — green.
* `cargo nextest run -p max_core -p max_app --no-default-features` — **1991 tests,
  0 failures** (max_core 953, max_app 1038).
* QA (golden threshold Δ > 30 / 1 %):

| scenario | `qa_run` | golden |
|---|---|---|
| `move-input` | PASS (5429 frames, 7 PNG) | PASS, 0.066–0.370 % (slider) |
| `combat-tb` | PASS (448 frames, 11 PNG) | PASS, 0.186–0.207 % (slider) |
| `panels` | PASS | PASS, 0.447–0.906 % (0.478 % — a pre-existing reference divergence + the slider) |
| `sp-tb` | PASS | PASS, 0.131 % (slider) |
| `ai-turn` | PASS | PASS, 0.725–0.895 % (0.709 % — pre-existing + the slider; gameplay unchanged: 0.186 % between runs) |

* No golden re-pin was performed: all scenarios are below the 1 % threshold. The
  drift is the deliberate slider shift (12 px) plus the pre-existing stale difference
  of `panels`/`ai-turn` (verified by comparing with the previous `qa/out/*`).
* CRC: item 1 — a legitimate behavior change (stops/reactions that did not exist
  before); the specific golden/CRC-reference scenarios do not contain a turn-edge
  interception, so the references were not re-pinned. Item 2 — input, does not change
  the simulation; items 3–4 — presentation.
* The oracles were not modified; the autosave of QA runs in `origins/max-original/save10.*`
  was restored to the committed state.
* **Without a commit** (per the task).
