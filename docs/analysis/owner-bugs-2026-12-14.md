# Owner bug list — 2026-12-14: redundant Players name field, torn pipeline render, click under a pipe

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: three owner items of 2026-12-14. For every item: the oracle rule with file:line, the
port status with file:line, and what to change.

Terminology (per `object-classifier.md` / `glossary.md`): "pipeline"/"pipe" = the `CNCT_4W`
connector (a 1×1 `CONNECTOR_UNIT`) and the complex connectors drawn by
`UnitInfo::RenderWithConnectors`; the screen `SCR.0000.001.002` is **Game Setup: Options**
(`GameConfigMenu`, `OPTNFRM`), not the Players screen (`SCR.0000.001.002.001.001`,
`ChoosePlayerMenu`, `CHOSPLYR`) — see `game-assets/ui/screens/README.md`. "Setup" (where the
name is entered) is the `OptionsMenu`/Preferences dialog (`PREFSPIC`, `SCR.0000.004`).

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | Game Setup: Options shows a redundant `Name: Commander` field (the name is entered in Setup/Preferences) | Neither `GameConfigMenu` (`gameconfigmenu.cpp:51-343`) nor `ChoosePlayerMenu` (`chooseplayermenu.cpp:41-210`) draws a name field; the name lives in `OptionsMenu` → `"player_name"` (`optionsmenu.hpp:85`, `settings.cpp:90`) | `setup/rows.rs:203-220` `draw_options` drew `Name: {name}` — a self-described "Rust client extension"; editable via `setup/clicks.rs:9-14`, `setup/input.rs:53-85` | **fixed**: the field and its edit paths are removed (Resolution §1) |
| 2 | The pipeline (`CNCT_4W` chain) renders "torn" (segments do not join) | `UnitInfo::RenderWithConnectors` (`unitinfo.cpp:3151-3206`) draws the body then 8 connector frames `connector_image_base + 0,4,2,6,1,5,3,7` by the `connectors` mask; the mask is set bidirectionally by `UnitsManager_UpdateConnectors` (`units_manager.cpp:2051-2225`); per-frame hotspots join adjacent pipes | The mask/frame map was a 1:1 port; the tear was the **scale rounding** of the per-frame hot spot vs length (Resolution §2) | **fixed**: `scale_pixels` floors, `scale_length` ceilings; HD aligned (Resolution §2) |
| 3 | A selected land/sea unit clicking a pipe cell SELECTS the pipe instead of MOVING onto it | `GameManager_GetUnitActionCursor` (`game_manager.cpp:5976-5994`) checks `Access_IsAccessible(…SameClassBlocks…)` first; a `CNCT_4W` does not block a mobile unit (`access.cpp:216-226`), so the cursor is `CURSOR_UNIT_GO` → `ORDER_MOVE` (`:6892-6898`) | Cursor was correct (`cursor/mode.rs:223-334`), but `clicks_through_unit_to_move` (`ui/input_mouse.rs:349-383`) only "clicked through" `GROUND_COVER` | **fixed**: the `GROUND_COVER` gate is gone; the accessible-cell check decides (Resolution §3) |

---

## 1. Game Setup: Options — the redundant `Name: Commander` field

### 1.1 Oracle rule

The owner writes "PLAYERS SCR.0000.001.002", but `SCR.0000.001.002` is **Game Setup: Options**
(`GameConfigMenu`), the first screen of the four-step setup chain
(`game-assets/ui/screens/README.md:65-68`). The Players screen is the deeper
`SCR.0000.001.002.001.001` (`ChoosePlayerMenu`). Neither screen has a name field in the
oracle.

`GameConfigMenu` (`gameconfigmenu.cpp:51-343`) draws only the game settings: `Computer
Opponent`, the two timers, `Game Mode`, `Starting Credit`, resource levels and the victory
condition (`DrawPanels`, `:328-343`). There is no `TextEdit` and no `player_name` read — the
only text input on the screen is the victory-limit editor (`EventVictoryConditionPrefs`,
`:234-267`).

`ChoosePlayerMenu` (`chooseplayermenu.cpp:41-210`) draws only the four team rows (human /
computer / none buttons), the team flags and the clan emblems. No name is read or drawn
either.

The player name is a **settings string** `"player_name"` (`settings.cpp:90`), edited by the
`OptionsMenu` dialog on `PREFSPIC`:

```cpp
// optionsmenu.hpp:85
OPTIONS_BUTTON_DEF(OPTIONS_TYPE_EDIT_STR, _(f11f), "player_name", 25, 0, 0),
```

`OptionsMenu` (`optionsmenu.cpp:42`) is the `PREFSPIC` window — the **Setup/Preferences**
dialog (`SCR.0000.004`), opened from the main menu (`menu.cpp:2326`
`OptionsMenu options_menu = OptionsMenu(team, PREFSPIC)`). In a single game the human team's
name is substituted from `player_name` at match start (`menu.cpp:1944-1946`). So the name is
entered once, in Setup, and never re-entered on the Options or Players setup screens.

### 1.2 Port root

`draw_options` (`setup/rows.rs:203-220`) draws an extra name field at the bottom of the
`OPTNFRM` screen, and the code says outright that it is a client addition:

```rust
// setup/rows.rs:203-205
// Player name field: a Rust client extension of the single-player screen, so
// the network `Options` sub-screen (no `name`) leaves the area untouched.
if let Some(name) = view.name {
    frame.fill_rect(NAME_FIELD, Rgba::BLACK);
    let name = if view.name_editing { format!("Name: {name}_") } else { format!("Name: {name}") };
    draw_text_gnw(frame, NAME_FIELD.ulx + 4, NAME_FIELD.uly + 5, GnwFontId::Font5.font(), &name, palette.rgba(GREEN));
}
```

The whole chain of the extension:

- `NAME_FIELD = PixelRect::new(16, 444, 320, 22)` (`setup.rs:247`);
- `OptionsView { name, name_editing }` (`setup/options_view.rs:41-44`), populated for the
  single-player form (`options_view.rs:73-74`);
- click-to-edit (`setup/clicks.rs:9-14`: a click on `NAME_FIELD` sets `editing_name = true`);
- key editing (`setup/input.rs:53-85`: `Escape`/`Enter` stop editing, `Backspace` pops,
  `Key::Char` pushes up to 24 chars into `setup.player_name`).

The oracle's `OptionsMenu`/`PREFSPIC` dialog is the port's `preferences` module; its `Player
Name:` row is `preferences.rs:421`, bound to `PREFSPIC`/`player_name` (`preferences/app.rs:206`).

### 1.3 What to change

Delete the extension and restore the `OPTNFRM` screen 1:1:

1. remove the drawing block `setup/rows.rs:203-220` (and the `NAME_FIELD` constant
   `setup.rs:247`);
2. drop `OptionsView::name`/`name_editing` (`setup/options_view.rs:41-44,73-74`) and the
   `name` argument of `draw_options`;
3. drop the edit paths — `setup/clicks.rs:9-14` and the `editing_name` arms of
   `setup/input.rs:53-85` (and the `editing_name` field itself).

The name stays in `preferences` (`Player Name:`) and is carried into the match via
`setup.player_name` as before; nothing else reads `OptionsView::name`. This is presentation
only — no simulation state, snapshot or CRC pin changes.

---

## 2. Pipeline (`CNCT_4W`) — the "torn" render

### 2.1 Oracle rule

A pipeline is a chain of `CNCT_4W` connectors; the pipes that join them are the **complex
connector frames**, not a separate "pipe" sprite. `DrawMap_RenderUnit`
(`drawmap.cpp:781-787`, `mode = true`) calls `UnitInfo::RenderWithConnectors`
(`unitinfo.cpp:3151-3206`):

```cpp
// unitinfo.cpp:3154-3196 (abridged)
RenderShadow(position, image_index, bounds);   // body shadow
RenderSprite(position, image_index, bounds);   // body
if (connectors) {
    if (connectors & CONNECTOR_NORTH_LEFT)  { RenderShadow(position, connector_image_base + 0, …); RenderSprite(… + 0, …); }
    if (connectors & CONNECTOR_NORTH_RIGHT) { … connector_image_base + 4 … }
    if (connectors & CONNECTOR_SOUTH_LEFT)  { … connector_image_base + 2 … }
    if (connectors & CONNECTOR_SOUTH_RIGHT) { … connector_image_base + 6 … }
    if (connectors & CONNECTOR_EAST_TOP)    { … connector_image_base + 1 … }
    if (connectors & CONNECTOR_EAST_BOTTOM) { … connector_image_base + 5 … }
    if (connectors & CONNECTOR_WEST_TOP)    { … connector_image_base + 3 … }
    if (connectors & CONNECTOR_WEST_BOTTOM) { … connector_image_base + 7 … }
}
```

The `connectors` bitfield is `ConnectorDirectionType` (`enums.hpp:259-269`). It is filled by
`UnitsManager_UpdateConnectors` (`units_manager.cpp:2051-2225`): for each neighbour found via
`Access_GetTeamBuilding` (`access.cpp:2157`) it sets the bit **on the unit and on the
neighbour**, so both ends of a pipe draw their half. A 1×1 `CNCT_4W` (`CONNECTOR_UNIT` without
`BUILDING`) uses `unit_size = 1` (`:2056`) and only the four "left/top" bits
`NORTH_LEFT/SOUTH_LEFT/EAST_TOP/WEST_TOP` (`:2073-2089`, `:2091-2107`, `:2147-2181`).

The `CNCT_4W` sprite is `D_SMLBLD` (`game-assets/units/CNCT_4W/unit.json`:
`connector_image_base = 2`, `connector_image_count = 4`): body frames 0/1 (a 10×10 junction,
hotspot 4,4) and connector frames 2…5 — the four pipes with per-frame hotspots that place each
pipe so adjacent connectors meet at the cell boundary (`sprites/sprite.json`: north `10×28
hoty=32`, east `26×10 hotx=-6`, south `10×26 hoty=-6`, west `28×10 hotx=32`). The body anchor
is the cell center (`UnitInfo::SetPosition`, `unitinfo.cpp:1302`: `grid * 64 + 32`).

### 2.2 Port root

The port is a 1:1 port of this mechanism (already verified in
`visual-1to1-status.md` §26 and §40):

- the frame map — `render.rs:193-202` `CONNECTOR_FRAMES` (offsets `0,4,2,6,1,5,3,7`);
- frame selection — `render/frames.rs:209-235` `connector_frame_indices`
  (`connector_image_base + offset`, bounded by `connector_image_count`);
- the mask — `render/frames.rs:275-328` `connector_mask_for` / `drawn_connector_mask`
  (`unit.connectors ∪` a frame recompute of `UnitsManager_UpdateConnectors`); the simulation
  side that sets `unit.connectors` is `complex.rs:547-697` `update_connectors`;
- drawing — `render/sprites.rs:459-472` (the connector loop inside
  `draw_unit_sprites_with_animation`), each connector drawn at the body anchor with its **own**
  hotspot via `SpriteRenderer::draw_unit_scaled` (`sprite_atlas.rs:350-351`, `frame.hotx/hoty`).

The connectors are drawn with the stored mask even when the frame recompute returns 0, so a
fresh simulation and a loaded V70 save draw identically (`drawn_connector_mask`,
`render/frames.rs:326-328`). The geometry is continuous: an east pipe reaches the cell edge
(`hotx = -6`, width 26 → `center+6 .. center+32`) and the neighbour's west pipe starts at the
same edge (`hotx = 32`, width 28 → `center-32 .. center-4`), so the segments meet exactly.

### 2.3 What to change

No code divergence was found in the drawing path — the pipeline is a 1:1 port, and the mine /
`POWGEN` pipe goldens already cover the same `D_SMLBLD`/`D_MINING` connector frames (§26.3). A
"torn" pipeline is therefore most likely one of two things, and both need a **concrete frame**
before any code change:

1. **The click bug (§3), not the render.** With a unit selected, hovering a pipe already shows
   the move cursor, but clicking it *selects* the pipe; a player reading the pipeline as "broken
   to interact with" may report it as a render defect. Fix §3 first.
2. **A missing mask in a specific state.** The pipe segments appear only while the connector's
   `orders != Idle` and its `connectors` bits are set. A connector that ended up `ORDER_IDLE` is
   skipped by `draw_units` (`render/units.rs:112`) and its frame recompute returns 0
   (`team_building_at`, `render/frames.rs:242-255`), leaving isolated 10×10 junctions with no
   pipes — visually a "torn" pipeline. Reproduce with a saved match that contains a connector
   chain and assert each connector's `orders`/`connectors` before blaming the renderer.

QA repro: build a `CNCT_4W` chain (or load a save that has one), screenshot the frame, and
check the pipes against the oracle geometry above; report the `orders`/`connectors` of every
connector in the chain.

**Pinned frame (Resolution §2).** The chain renders continuously at the 1:1 zoom (the mask
and the frame map are correct), but tears at the **half-cell zooms**: a debug frame at zoom 16
showed the pipe as dashes, and the cause is the scale rounding of the per-frame hot spot vs
the frame length, not the mask. The fix and its tests are in Resolution §2.

---

## 3. Click under a pipe — the pipe is selected instead of the unit moving

### 3.1 Oracle rule

With a ground/sea unit selected, the cursor over a cell is decided by
`GameManager_GetUnitActionCursor` (`game_manager.cpp:5976-6082`). The **accessibility check
comes first**:

```cpp
// game_manager.cpp:5981-5994 (abridged)
if (Access_IsAccessible(unit1->GetUnitType(), GameManager_PlayerTeam, grid_x, grid_y,
                        AccessModifier_SameClassBlocks | flags)) {
    if (unit2 && (unit2->flags & MOBILE_AIR_UNIT)) {
        result = CURSOR_FRIEND;              // own air unit under the cursor → select
    } else if (unit1->GetOrder() == ORDER_CLEAR) {
        result = CURSOR_UNIT_NO_GO;
    } else if (GameManager_IsShiftKeyPressed) {
        result = CURSOR_WAY;
    } else {
        result = CURSOR_UNIT_GO;             // ← move onto the cell
    }
} else if (unit2) {
    // ... load / transfer / repair / reload, otherwise CURSOR_FRIEND (select)
}
```

A `CNCT_4W` does **not** block a mobile unit. `Access_IsAccessible` (`access.cpp:107-256`)
returns 0 on the `SameClassBlocks` arm only for an occupant with `MOBILE_SEA_UNIT |
MOBILE_LAND_UNIT` (`:141-143`); a connector has `CONNECTOR_UNIT | STATIONARY`, so it falls into
the `STATIONARY` switch and its case blocks only another connector (or an enemy non-mobile
non-platform/bridge/road) — a mobile land/sea unit passes through (`access.cpp:216-226`,
`break` → result stays 4). The cell is therefore accessible, the cursor is `CURSOR_UNIT_GO`, and
the LMB is a move:

```cpp
// game_manager.cpp:6870-6898 (abridged)
case CURSOR_UNIT_GO:
case CURSOR_WAY:
    …
    GameManager_SetUnitOrder(ORDER_MOVE, …, &*GameManager_SelectedUnit, MousePosition.x, MousePosition.y);
```

So: pipe never blocks movement, and movement wins over the pipe's own `SELECTABLE` click.

### 3.2 Port root

The **cursor** is already correct. `window_cursor` (`cursor/window.rs:293-303`) routes a
ground/sea/amphibious unit to `unit_action_cursor` (`cursor/mode.rs:223-334`), which checks
`is_accessible(…SameClassBlocks…)` first and returns `UnitGo` for an accessible cell
(`mode.rs:232-248`). `is_accessible` (`access/passability.rs:53-222`) is the 1:1 port of
`access.cpp:107-256`: a connector has no `MOBILE_*` bits (`Environment::classify_flags` →
`None`), so it never trips the `SameClassBlocks` arm (`passability.rs:126-140`) and its case
(`:194-204`) does not return 0 for a mobile unit.

The **click** diverges. `session_map_left_click` resolves the clicked unit
(`ui/map_click.rs:70-77`) and, for an own unit, asks `clicks_through_unit_to_move`
(`ui/map_click.rs:285-289`). That predicate uses a narrower `GROUND_COVER`-only rule:

```rust
// ui/input_mouse.rs:364-382 (abridged)
let ground_cover = clicked_unit.flags & GROUND_COVER != 0;
…
if selected_unit.is_air() { return ground_cover || is_landing_pad; }
if !ground_cover
    || !(selected_unit.is_ground() || selected_unit.is_sea() || selected_unit.is_amphibious())
{
    return false;                          // ← a pipe (no GROUND_COVER bit) → false
}
state.is_accessible(selected_unit.unit_type, team, clicked_unit.grid, SAME_CLASS_BLOCKS) != 0
```

A `CNCT_4W` connector has flags `SELECTABLE | UPGRADABLE | STATIONARY | CONNECTOR_UNIT`
(`access/unit_types.rs:125`, `0x0040_4208`) — no `GROUND_COVER`. So the predicate returns
`false`, `map_click.rs:285-289` falls through, and the click reaches `session_focus_unit`
(`map_click.rs:467`) — the pipe is **selected** instead of the unit moving onto it.

### 3.3 What to change

Make the click predicate mirror `unit_action_cursor` for the mobile case: for a ground/sea/
amphibious unit, "click through to move" whenever the cell is accessible, not only when the
clicked unit is ground cover.

Concretely, in `clicks_through_unit_to_move` (`ui/input_mouse.rs:349-383`):

```rust
// air selected — unchanged (land on ground cover / a landing pad)
if selected_unit.is_air() {
    return ground_cover || is_landing_pad;
}
// ground / sea / amphibious: the cell is a move target when it is accessible.
// `is_accessible` already returns 0 for a building, an own same-class unit and a
// landed aircraft; a connector (pipe), road, bridge, water platform, rubble, slab
// and WALDO stay passable. An own **air** unit in the cell (hovering — it does not
// block) still selects (`CURSOR_FRIEND`, game_manager.cpp:5983-5984).
if !(selected_unit.is_ground() || selected_unit.is_sea() || selected_unit.is_amphibious()) {
    return false;
}
if clicked_unit.is_air() {
    return false;
}
state.is_accessible(
    selected_unit.unit_type,
    team,
    clicked_unit.grid,
    max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
) != 0
```

The `is_accessible` check already reproduces the oracle's "building blocks, pipe does not"
result, so removing the `ground_cover` gate fixes the pipe case without changing the existing
road/bridge/platform behaviour. Keep the `clicked_unit.is_air()` early return so a hovering
own aircraft is still selected rather than walked under (`game_manager.cpp:5983-5984`). This is
presentation/input only — no simulation state, snapshot or CRC pin changes.

Regression lock (QA): with a tank/scout selected, click a cell occupied by an own `CNCT_4W`
connector — the unit must receive `ORDER_MOVE` onto the pipe cell (and then walk onto it), and
the pipe must not become the selected unit; a click on an own building must still select the
building.

---

## Resolution (Developer, 2026-12-14)

All three items are fixed; the gate: `cargo nextest run --profile ci` green, the affected
goldens re-pinned, `cargo fmt --check`/`clippy` green, no CRC/simulation field changed.

1. **The Options name field is gone.** `setup/rows.rs` no longer draws it, `setup/clicks.rs`
   and `setup/input.rs` no longer edit it, and `NAME_FIELD`/`editing_name`/`OptionsView::name`
   are removed. The name stays in `Preferences` (`PREFSPIC`, `player_name`), where the oracle
   keeps it; `setup.player_name` still carries the value into the match.
   Golden re-pinned: `qa/golden/options.png` (the only checked frame that contained the
   field; the `players.png` frame is 0 px). Unit test:
   `setup::tests::the_options_screen_has_no_player_name_field`; the non-ASCII name half of
   TC-1111 moved to `preferences_tests::player_name_edit_rejects_non_ascii_without_panicking`.

2. **The pipeline seam was a scaling bug, not a mask bug.** The mask and the frame indices
   were already the 1:1 port (§2.2). The tear came from scaling the frame **hot spot** and
   the frame **length** independently with a truncating division:
   `scale_pixels(-6, 16) = -1` (trunc toward zero) while `scale_length(26, 16)` floored
   `6.5` to `6`. The east pipe of one connector and the west pipe of the next therefore
   stopped one pixel apart at the half-cell zooms (zoom 8/16, also at other odd levels) and
   touched only at 32/64. `max_render::sprite_atlas` now floors a (negative) hot spot
   (`scale_pixels`, Euclidean division) and ceilings a frame length (`scale_length`), which
   makes the two destination rectangles meet (they may overlap by one pixel); the HD
   adapter (`hd_sprites::hd_length`/`hd_pixels`) uses the same rules so the two paths stay
   byte-identical. The 1:1 `zoom = 64` geometry is unchanged.
   Tests: `max_app/tests/pipeline_render.rs` draws the real `D_SMLBLD` chain at every zoom
   8..=64 and rejects a transparent column;
   `max_render::sprite_atlas::tests::adjacent_frames_with_a_negative_hot_spot_never_leave_a_seam`
   locks the scale rule without game data; the new golden `qa/golden/pipeline/pipeline.png`
   (`qa/scripts/pipeline.qa`, zoom 16) is the owner's frame.

3. **A click on a pipe now moves the selected mobile unit.**
   `clicks_through_unit_to_move` (`ui/input_mouse.rs`) mirrors
   `GameManager_GetUnitActionCursor`: for a ground/sea/amphibious selection the cell is a
   move target whenever `is_accessible(…SameClassBlocks…)` admits it, not only for
   `GROUND_COVER`. A pipe (no `GROUND_COVER`) is passable, so LMB issues `ORDER_MOVE`; a
   building still blocks and selects, and an own air unit over the cell still selects.
   Tests: `max_app/tests/pipe_click.rs` (the pipe click moves the tank and keeps the
   selection; a building click still selects the building).

