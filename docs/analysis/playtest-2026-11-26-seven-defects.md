# Manual run 2026-11-26: seven defects (explosions, unit route, menu, cursors, missiles, effects) — **done**

Source: the owner's manual run (7 defects). Cross-check — `origins/max-cpp-port` (Klei Oracle) and
`origins/max-original`/`origins/max-original-dasm` (Interplay Oracle); the oracles were not modified.

Each item follows the format: **Oracle** → **Divergence** → **Fix** → **Test**.

---

## 1. The explosion animation of buildings/units is too fast

**Oracle.** `UnitsManager_ProgressExplosion` (`origins/max-cpp-port/src/units_manager.cpp:4006-4036`):
the frame advances only at `moved & 0x01`, i.e. **once per two order-processing ticks**;
the tick is set by `GameManager_IsTickDue` (`game_manager.cpp:5103`):
`TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))` and `TIMER_FPS_TO_MS(fps)=1000/fps`
(`timer.h:27`) → 42 ms. So a frame lives `2 × 42 ≈ 83 ms`: `LNDEXPLD` (14 frames,
`frames.rs`) — `28 × 42 ≈ 1.17 s`, `BLDEXPLD` (28 frames) — ~2.3 s.

**Divergence.** The port's simulation step is a fixed 60 Hz
(`max_app/presentation.rs:26-29`), and `progress_explosion` advanced the frame at
`moved & 1`, i.e. once per two **of its own** steps: 28 × 16.7 ≈ 0.47 s — 2.5 times
faster than the original.

**Fix.** `unit_order::EXPLOSION_FRAME_STEPS = 5` (one frame per five 60 Hz steps
= the same ~83 ms); `progress_explosion` compares `moved % EXPLOSION_FRAME_STEPS`.
The same counter is used by the `INFANTRY`/`COMMANDO` death animation
(`units_manager.cpp:3932-3946`) and the `RKTSMOKE`/`TRPBUBLE` particles — they slowed
down the same way.

**CRC.** `moved`/`image_index` and the effect lifetime are part of the snapshot:
combat scenarios change `state_checksum`/digests (`factory`, `combat` in
`phase5_ai_determinism.rs` re-pinned, recorded in `ai-port-status.md`). Golden
`combat-tb`/`missile-line` re-shot.

**Test.** `max_core/tests/phase2_frames.rs::explosion_frames_advance_every_five_ticks_and_despawn`
(13 `LNDEXPD` frames = 65 steps, `removed_at == 65`), `phase2_unit_order`, `turn_based_combat`,
`unit_order_tests::explode_of_dying_infantry_reaches_destroy`, `game_tests::scripted_combat_replay_is_deterministic`.

## 2. Unit route: move hint arrows and auto-movement

**Oracle.** `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:936-951`):
`unit->path->Draw(unit, window)` for the selected own visible unit;
`GroundPath::Draw` (`groundpath.cpp:436-556`) computes the remaining movement points
(`limited_speed = speed*4 + move_fraction`, diagonal — ×1.5) and draws
`Paths_DrawMarker` (`paths.cpp:376-395`) in **green** (`COLOR_GREEN`) while this
turn's points last, and in **blue** (`COLOR_BLUE`) for the cells of later turns; the
marker is a triangle of three lines per the `Paths_8DirPointsArrayMarkerA/B/C` tables
(`paths.cpp:37-44`). `AirPath::Draw` (`airpath.cpp:297-360`) — the same for air.
An order given on the own turn is executed at the end of the turn: `GameManager_ProcessTick`
(`game_manager.cpp:5144`) calls `UnitsManager_ProcessOrders` only when
`GameState != GAME_STATE_11_TURN_ACTIVE`.

**Divergence.** The port had no arrows — only a green line after the click
(`hud::draw_path_preview`), with no "this turn / later turns" split and no drawing
of an already placed route.

**Fix.** `unit_order::path_markers` (a port of `GroundPath::Draw`/`AirPath::Draw`,
the `PATH_MARKER_POINTS` tables), the `StateRef::path_markers` facade;
`render::draw_path_markers` draws the triangles in the window palette colors
(`COLOR_GREEN` = slot 2, `COLOR_BLUE` = slot 3) with the C++ zoom scale
(`offset * zoom / 64`); `render::draws_unit_path` repeats the oracle's conditions.
Drawing is enabled both in the 1:1 window (`render_map`) and in the procedural HUD
(`hud::render_hud`, colors `PREVIEW_COLOR`/`PREVIEW_COLOR_BLUE`). The line after the
click remained only as a transition until the tick applies the order.

**Observation (out of scope).** In the port `GameStateType::TurnActive` is never set
(`game.rs`), so the simulation step processes orders during planning too: the unit
starts walking right after the click instead of at the end of the turn. This is a
separate divergence of the turn model from the whole order loop — it needs a separate
task (it affects all scenarios, CRC and golden); here the routes and the order
execution at turn close are covered by a test, but the `TurnActive` gating did not change.

**Test.** `max_app/tests/playtest_fixes.rs::route_arrows_split_this_turn_from_later_turns`
(12 cells, some green, some blue, the destination always green, all arrows pointing
east, the frame contains slots 2 and 3 colors);
`an_ordered_route_survives_the_turn_end_and_is_walked` (after the click the arrows
appear, End Turn does not lose the order, the unit walks the route).

## 3. Map scroll did not close the command menu

**Oracle.** `GameManager_UpdateMainMapView` (`game_manager.cpp:1745-1775`): after a
**successful** `MAP_VIEW_ZOOM`/`MAP_VIEW_CENTER`/`MAP_VIEW_SCROLL`,
`GameManager_DeinitPopupButtons(false)` is called (`:1769`).

**Divergence.** The port closed the command menu only on Esc/a menu item; the map
scrolled under the hanging buttons.

**Fix.** `App::deinit_popup_buttons()`; calls — in `update_scroll` (only when the
camera actually moved), in `follow_selected_unit`, in minimap clicks (both HUD
modes) and in the panel zoom/center buttons (`ui.rs`).

**Test.** `playtest_fixes.rs::scrolling_the_map_closes_the_unit_menu`,
`a_hover_without_scrolling_keeps_the_menu_open`, `zooming_closes_the_unit_menu`.

## 4. The hand cursor over clickable menu elements

**Oracle.** `Cursor_GetDefaultWindowCursor` (`cursor.cpp:57-73`) — all windows
(menus, panels, popups) give `CURSOR_HAND` (`HANDPTR`); only the map
(`CURSOR_MAP`) and scroll bars have their own cursors; `popupmenu.cpp:40` —
`Cursor_SetCursor(CURSOR_HAND)`.

**Divergence.** The unit/building command popup hangs **over the map window**, and
`session_cursor` returned the map cursor (`UNIT_GO`/`MAP`) for it instead of the hand.

**Fix.** `cursor::open_window_cursor`: the command popup (`UnitMenu::rect`) — the hand
over an available item; modal windows (`BuildMenu`, `TransferMenu`, `AllocMenu`,
`UpgradeMenu`, `ResearchMenu`, `UnitStats`, self-destruct, pause, save-load,
preferences, help) — the hand over the whole window (as `Cursor_SetCursor(CURSOR_HAND)`
in the menu constructors).

**Test.** `playtest_fixes.rs::the_cursor_is_a_hand_over_enabled_menu_items_and_no_go_over_disabled`,
`the_cursor_is_a_hand_over_panel_buttons_and_no_go_over_inactive_areas`.

## 5. The forbidden cursor over non-interactive elements

**Oracle.** The forbidden look is `CURSOR_UNIT_NO_GO` (`UNIT_NGO`, a red sign);
C++ returns it for unavailable actions (`GameManager_GetWindowCursor`,
`game_manager.cpp:4242-4310`: `CURSOR_UNIT_NO_GO` for an invalid order).

**Divergence.** Over the popup's inactive items and over the window's non-interactive
zones (statistics, log, coordinates, turn counter) the port showed the hand/map cursor.

**Fix.** An unavailable popup item (`UnitMenuItem::enabled == false`) →
`CursorId::UnitNoGo`; a point outside the map and outside the buttons/minimap in the
1:1 window → `CursorId::UnitNoGo` (interactive elements are only the panel buttons,
the minimap, the HUD buttons and popups).

**Test.** the same two cursor tests (the `disabled` branch and the `STAT_WINDOW` zone).

## 6. Missiles fly backwards

**Oracle.** `UnitInfo::PrepareFire` (`unitinfo.cpp:4749-4788`):
`unit_angle = UnitsManager_GetFiringAngle(...)` — **16 directions** (`units_manager.cpp:1767`,
0..15), for `ALNMISSL` additionally `× 2` (`:4783-4785`, `D_ALNMISSL` — 32 frames);
`UnitsManager_DeployUnit(..., unit_angle, ...)` → `UnitInfo::UnitInfo` stores the angle
as is (`unitinfo.cpp:188`) and draws `image_index = image_base + angle` (`:285`).
`UnitInfo::Attack` divides the angle by two for the target (`:2730`). The projectile
does not turn: `AirPath` takes `m_angle = unit->angle` (`airpath.cpp:52-59`),
`Paths_UpdateAngle` returns `false` on a match.

**Divergence.** The port stored `particle.angle = angle & 0x07`: the firing angle
collapsed into 8 directions, a shot to the south (8) was drawn with the "north"
frame (0) — the projectile flew backwards; `Attack` received `angle / 2` of the
truncated angle. Additionally `render::unit_frame_index_for_angle` masked the angle
`% 8`, and `App::visual_angle` replaced the projectile angle with the 8-direction
angle of the visual segment.

**Fix.** `combat::prepare_fire` stores the 16-direction angle as is;
`unit_frame_index_for_angle` uses the angle without the mask (the frame
`image_base + angle`, as C++, with the `min(last)` clamp); `util::visual_angle` for
`MISSILE_UNIT` always returns the launch angle (the projectile does not turn).

**Test.** `max_core/src/combat_tests.rs::a_projectile_keeps_the_sixteen_direction_firing_angle`
(4 sides + diagonal + `ALNMISSL` = 16), `max_core/tests/turn_based_combat.rs`
(trails/determinism), QA `missile-line` (`assert missile-line`: deviation ≤ 1.5 px).

## 7. Effects count as units in the radar

**Oracle.** `UnitInfo::SpotByTeam` (`unitinfo.cpp:2833-2834`) calls `RadarPing()`,
and `UnitInfo::RadarPing` (`unitinfo.cpp:3711-3717`) filters the notification:
`orders != ORDER_BUILD && orders != ORDER_CLEAR &&
(!(flags & STATIONARY) || unit_type == LANDMINE || unit_type == SEAMINE) && (flags & SELECTABLE)`
→ `GameManager_NotifyEvent(this, 0)` = "Enemy %s in radar range."
(`game_manager.cpp:3446-3469`). Effects (`LNDEXPLD`…`HITEXPLD`, `RKTSMOKE`,
`TRPBUBLE`, wreckage) have `STATIONARY` in `SC_UNITS` and lack `SELECTABLE`
(`access.rs::UNIT_TYPE_PROPERTIES`, `0x0000_0206`).

**Divergence.** The port sent the `EnemySpotted` report for **every** `SpotByTeam`
of the player's team: every queue/explosion produced an "'explosion'/'bubbles' unit
in radar range" message (visible in the old golden `combat-tb-trail.png`:
"Enemy HITEXPLD in radar range.").

**Fix.** `ai::radar_ping_reports` — an exact port of the `RadarPing` predicate;
`GameState::spot_by_team` pushes `spotted_reports` only under it.

**Test.** `max_core/tests/enemy_halt.rs::spotted_effects_do_not_ping_the_radar`
(7 effect types) and `a_spotted_enemy_tank_still_pings_the_radar` (a combat unit —
does ping).

---

## Validation

* `cargo check --workspace` — green.
* `cargo nextest run -p max_core -p max_app --no-default-features` — **1868 tests, 0 failures**
  (the network `p2p::gate_g_*` — a known flaky, passed on retry).
* QA: all 23 scenarios in `qa/scripts/*.qa` — **PASS**; `combat-tb`/`move-input` — PASS,
  golden `combat-tb`, `missile-line`, `move-input`, `unit-menu`, `panels` — 0 pixels of drift.
* Golden re-pin with justification: `combat-tb` (11 frames) and `missile-line` (3 frames) —
  the explosion frames changed (defect 1), the projectile orientation changed (defect 6)
  and the false radar notification disappeared (defect 7); `combat-tb-trail` shows the
  disappearance of "Enemy HITEXPLD in radar range.".
* `check_render_readonly.py` — PASS (the render layer is read-only).
* **Out-of-scope note:** golden `sp-tb-turn1` gives a 1.03 % drift **regardless** of these
  fixes (checked by rolling back `EXPLOSION_FRAME_STEPS`, the `RadarPing` filter, the
  render angle mask and the route arrows one by one — the drift does not change); the
  reference was not re-shot so as not to mask a separate frame problem.
