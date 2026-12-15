# The M.A.X. Rust client's visuals: the 1:1 status with the original

**Snapshot date:** 2026-11-19 (§27) · **Workspace version:** 1.1.0 (sections §1–§11 —
the 2026-11-15/1.0.0 snapshot, §12 — the full sprite coverage) · **Task:** bring the
Rust client's visuals to 1:1 with the original M.A.X. (the reference — the C++
port in the same workspace).

The document records: what is already done, which data formats are parsed, what is
verified and by what exactly, what remains and in which order to do it. Intended
for the analysis of the next steps.

---

## 1. Brief status

| Visual element | State | Data source | Where in the code |
|---|---|---|---|
| The map surface (64×64 tiles) | **1:1** | `.WRL`: `tile_ids`, `tile_count`, the tile pixels, the palette | `max_render::terrain::TerrainAtlas` |
| Buildings (sprites) | **1:1** (34 types: all buildings and the wreckage) | `MAX.RES`: `HANGAR`, `DEPOT`, `POWERSTN`, … + the `S_*` shadows | `max_app::assets::UNIT_SPRITES` (all 93 `SC_UNITS` types) |
| The building animation (beacons, connectors) | **1:1** per the DOS footage: palette cycles (13–16/21–24 @6 fps etc.) + connectors by the mask; the body is static, the drill frames 1..15 are off until the mining footage (§26) | the oracle `World::InitColorCycles`/`UnitInfo::RenderWithConnectors` | `max_render::palette::ColorCycles`, `max_app::render::{connector_*, MINING_DRILL_FRAMES_ENABLED}` |
| Units (sprites, shadows, team colors) | **1:1** (92 types by sprites; the marker — only `MASTER`) | `MAX.RES`: `TANK`, `INFANTRY`, … + `S_*` + `D_*` (the turret, `angle_offsets`) | `max_render::sprite_atlas`, `max_assets::sprite`, `max_app::render::draw_unit_sprites` |
| The window and the interface frames | **1:1** | `MAX.RES`: `FRAMEPIC` (640×480, its own palette, RLE) | `max_app::chrome`, `max_render::layout` |
| The element layout (map/minimap/buttons) | **1:1** by the C++ port coordinates | `window_manager.cpp` `windows[]` | `max_render::layout` |
| The panel contents (portrait, statistics, buttons, timers) | **1:1** (the portrait — FLC at 15 FPS by a click/PLAY, stopped by default; 4 statistics lines — by the unit type, §17) | `FILES_OF/ON`, `PREF_OFF/ON`, `ENDTRN_U`, `TURNS`, `TIMER`, `XYPOS`, `UNITNAME`, `SURV_*`, `STAT_*`, `COLOR_*`, `HITS_*`, `AMMO_*`, `RANG_*`, `VISN_*`, `GRID_*`, `NAMES_*`, `ZOOMPNL1`, `ZOOMPTR`, `FIND_OFF`, `PREV_OF`, `UDONE_OF`, `NEXT_OF`, `HELP_OF`, `REPT_OFF`, `CHAT_OFF`, `MIN2X_OF`, `MINFL_OF` | `max_app::panels` |
| The minimap | **1:1** (the FOV mask, the camera frame, the unit dots, `2x`/`TNT`; the frame — from `FRAMEPIC`) | `.WRL::minimap()`, the window palette + `.WRL` 64…159, `RAWMSK*`/… | `max_app::panels::draw_minimap` |
| The unit command menu (the popup) | **1:1** (the `UNTBTN_U/D` buttons, the layout/labels/hotkeys; some items are disabled — the mechanic is not ported, §18) | `MAX.RES`: `UNTBTN_U`, `UNTBTN_D`; the labels — `language.json` | `max_app::unitmenu` |
| The font | **1:1 (raster GNW)** | `FONT1.FON`, `FONT2.FON`, `FONT5.FON` (the copies — `max_render/data/`), checked against the port's FreeType path | `max_render::text::gnw` |
| The resource/wreckage icons | **1:1** (`RAWMSK*`/`FUELMK*`/`GOLDMK*` + the small ones at `zoom ≤ 16`; `I_*` — the fallback) | `MAX.RES`: 99 markers; the wreckage — the `ALNTANK/ALNASGUN/ALNPLANE` sprites + the slab/bridge/buildings | `max_assets::markers`, `max_render::map_render::render_resource_icons_into` |
| The mouse cursor | **1:1 by format and context** (SDL `Cursor::from_surface` behind the `sdl` feature) | `MAX.RES`: 30 cursors (`HANDPTR`, `ARROW_*`, `PTR_PATH`…) | `max_assets::cursor`, `max_app::cursor` |
| The menus (main, create/join) | **1:1 (item E)** | `MAINPIC`/`PLANETSE`/`MULTGAME`, `BLANK_*`/`SBLNK_*`, `MNUBTN1..6U/D`, `BTNHIDE`, `BGRSCRN*`, `P_*`; the labels — GNW `FONT1/5` | `max_app::menu`, `max_app::ui` |
| The Preferences/Setup dialog | **1:1 (item P8)** — the `PREFSPIC` panel 400×422 at (120,29), the title, the `PRFDNE/PRFCAN/PRFHLP` buttons, the `PRFSLIT/PRFSLIDE` sliders, the `UNCHKED/CHECKED` checkboxes, the `PREFEDIT/PREFNAME` fields; opening from the `Setup` menu and the panel's `Preferences` button; `Done/Cancel/Help`, the modality | `optionsmenu.cpp/.hpp` (the `window_uly` layout, 36 options), `settings.cpp` defaults, `menu.cpp:2325/2331`, `saveload.cpp:547/920` (`IniPreferences`) | `max_app::preferences`, `max_app::ui`, `max_app::render::draw_preferences` |
| The window scaling | **1:1 (item F)** | the fixed 640×480 frame → an integer nearest-neighbour into a window of any size + letterbox; the inverse click mapping | `max_render::frame_scale`, `max_render::sdl_window` |
| The planet selection screen | **8×3 in the `PLANETSE` layout** on `SNOW_PIC + world/6` + names; the numeric input — the fallback | `MAX.RES`: `SNOW_PIC`/`CRTR_PIC`/`GREN_PIC`/`DSRT_PIC` (128×128) | `max_app::menu::draw_create_form`, `max_app::ui::{planet_grid_rect,draw_planet_picker}` |

Result: **in the game** (a session/`--new-game` at 640×480) the window, the map
and the panels already look like the original: the top buttons/counters, the
portrait (the unit FLC animation, 15 FPS, frame 0 in headless), the four
statistics lines, the toggle grid, the zoom, the coordinates, the unit
description, **the minimap with the FOV mask/unit dots/`2x`/`TNT`** and **the
real resource markers** are drawn at the C++ port's coordinates and resources,
the text — with the original GNW raster fonts, the cursors and the planet
selection grid are connected. **The menus (E)** were moved to
`MAINPIC`/`PLANETSE`/`MULTGAME` with the `BLANK_*`/`MNUBTN*` buttons and the GNW
labels, **the scaling (F)** — the fixed 640×480 frame, an integer upscale into a
window of any size and the inverse mouse coordinate mapping, the portrait
animation (FLC by a click), as well as the `Introduction` screen (the MVE video
`maxint.mve`) and `Credits` (the scrolling credits) — see §11 and §14.

---

## 2. Parsed data formats

### 2.1 The `.WRL` planet map

Parsing: `max_assets::wrl` (already existed, the renderer did not use it).

```
RES0/WRL:
  header (signature, layers, dimensions, offsets)
  minimap                  u8[?]              — the minimap picture (already parsed)
  tile_ids                 u16[W×H]           — the tile id per cell (row-major)
  tile_count               u16
  tiles                    u8[tile_count*4096] — the 64×64 tile pixels, the palette index
  palette                  u8[768]            — 256×RGB (can be 6-bit VGA)
  pass_table               u8[tile_count]     — surface[i] = PassData[pass_table[tile_ids[i]]]
```

- The tile size — `GFX_MAP_TILE_SIZE = 64` (`origins/max-cpp-port/src/gfx.hpp:28`), the
  original's render — `Gfx_DecodeMapTile` (`origins/max-cpp-port/src/gfx.cpp:125`).
- The pixels and `tile_ids` in C++: `World::GetTileBuffer()` / `GetTileIds()`
  (`origins/max-cpp-port/src/world.hpp:178-179`).
- Checked on `SNOW_1.WRL`: 112×112 cells, **337 unique tiles**, 1,380,352 bytes
  of pixels; the palette is 6-bit (channels ≤ 63), stretched to 8 bits.

### 2.2 The `MAX.RES` interface pictures

Parsing: `max_assets::image` (a new module, 394 lines).

**A simple image** (no own palette, the `COLOR.PAL` palette):

```
u16 width, u16 height, u16 ulx, u16 uly   (8 bytes)
u8  pixels[width*height]                  (palette indices)
```

- In C++ `struct ImageSimpleHeader` has size 9 (`resource_manager.hpp:44-52`):
  8 bytes of fields + `uint8_t transparent_color`. But
  `WindowManager_DecodeSimpleImage` (`window_manager.cpp:755`) takes the data
  from `&image->transparent_color`, i.e. from the **8th byte**: the struct's
  ninth byte is the first pixel, there is no separate transparency field in the
  file.
- Verified by arithmetic (everything matches exactly):
  | tag | size | parsing |
  |---|---|---|
  | `PANELTOP` | 40,877 | 8 + 171×239 |
  | `PANELBTM` | 41,219 | 8 + 171×241 |
  | `MNUBTN1U/D` | 4,368 | 8 + 109×40 |
  | `MNUBTN5U/D` | 1,928 | 8 + 48×40 |
  | `UNTBTN_U/D` | 890 | 8 + 42×21 |
  | `BTNHIDE` | 806 | 8 + 38×21 |
  | `MENU_ON/OFF` | 624 | 8 + 44×14 |

**A big image** (its own palette + RLE):

```
u16 ulx, u16 uly, u16 width, u16 height    (8 bytes)
u8  palette[3*256]                          (768 bytes, RGB)
u8  transparent_color                       (1 byte)
RLE by rows: i16 n;
    n > 0  -> the next n bytes are literal pixels
    n < 0  -> repeat the next 1 byte (-n) times
```

- `sizeof(ImageBigHeader) == 777` (`resource_manager.hpp:54-63`), the decoder —
  `WindowManager_DecodeBigImage` (`window_manager.cpp:615`), the load —
  `WindowManager_LoadBigImage` (`window_manager.cpp:659`).
- **The key feature (without accounting for it the image does not decode):**
  the encoder emits chunks **wider than the row**. For `FRAMEPIC` the first row:
  a literal 255 + a repeat 1616 at the width 640 → 1871 pixels per row. C++
  writes the chunk consecutively into the buffer (overflowing into the next
  rows), and the next row starts at its own start and **overwrites the tail**.
  The Rust decoder reproduces this 1:1 (the clipping at the buffer end, the row
  counter += the chunk length). Verified: the `FRAMEPIC` stream reads exactly to
  the record end (212,750 bytes of data per 640×480), the last 2 bytes C++ reads
  already past the resource border — in the port the frame remainder is filled
  with zeros.
- Parsed big images: `FRAMEPIC` 640×480, `DEPOTFRM`/`HANGRFRM` 640×480 (the
  dialog backgrounds), `P_DEPOT`/`P_HANGAR` 300×240 (the unit pictures in the
  dialogs), `SNOW_PIC` 128×128 (the planet thumbnail; in C++ — `SNOW_PIC +
  world/6`, `planetselectmenu.cpp:94`).

**A clarification (M-SP, 2026-11-15): the RLE starts at byte 776, not 777.**
In C++ `sizeof(ImageBigHeader) == 777` (`resource_manager.hpp:54-63`), but
`WindowManager_DecodeBigImage` takes the data from `&image->transparent_color`
(`window_manager.cpp:626`) — i.e. the first RLE word is read **from** the
struct's last byte and the one after it. Verified on the real resources
(`FRAMEPIC`, `ENDGAME1..9`): the decode at offset 776 gives a whole frame, at
offset 777 — a byte shift, "scanline" artifacts and a stream break.
`max_assets::image::BIG_HEADER` was fixed to 776 (the test
`chrome_draws_frame_and_reports_ready` and the new `sp-*` frame set pass); this
also fixed the game window chrome and the `ENDGAME*` victory screen backgrounds.

### 2.3 Building/unit sprites

- Multi-frame RLE sprites with `hotx/hoty`: `HANGAR` (10×42, 24,613 B), `DEPOT`
  (10×42, 20,594 B), `RADAR` (a sprite sheet), the shadows — separate `S_*`
  resources (78 tags).
- The shadow name rule: `S_` + the first 6 characters of the sprite name
  (`SPLYTRCK → S_SPLYTR`, `INFANTRY → S_INFANT`).
- **The full type coverage (2026-11-16).** `max_app::assets::UNIT_SPRITES` — a
  line-by-line port of `SC_UNITS` (`assets/PATCHES.RES`, `Units::LoadResource`):
  93 "type → `sprite`/`shadow`" records in the `UnitType` order. 92 bodies from
  `MAX.RES` load (all except `MASTER`) and 75 shadows (`SC_UNITS` declares 77,
  but `S_MASTER`/`S_SUBMAR` are absent from the archives); `D_*`
  (`Unit::GetFrameInfo()`) gives the turret bases/frame counts and
  `angle_offsets` for 11 types with `TURRET_SPRITE`/`SPINNING_TURRET`. The shared
  drawing — `max_app::render::draw_unit_sprites`: shadow → body → turret with
  the `angle_offsets[angle]` shift, the `zoom/64` scale; the HUD portrait uses
  it too, so the panels automatically show all types.
- **The absence of data in the game resources.** `MASTER` (`Master Builder`) is
  declared in `SC_UNITS`, but the `MASTER`/`S_MASTER` resource is neither in
  `MAX.RES` nor in `PATCHES.RES` (the game directory has an orphaned
  `MASTR17.SPW`, no reference to it in the archives): C++
  `UnitInfo::RenderSprite` checks `sprite_data != null` and draws nothing, the
  Rust client leaves the team marker — the only such type. `SUBMARNE` likewise
  lacks the declared `S_SUBMAR` — the submarine draws without a shadow, as in
  the original.
- 89 `I_*` tags — the building icons (sprite sheets: `I_DEPOT`, `I_RADAR`,
  `I_POWSTN`…; used in the build/upgrade menus, see
  `origins/max-cpp-port/src/resourcetable.cpp:118-119`). **On the map the resources are
  drawn not with `I_*`**, but with the `RAWMSK*`/`FUELMK*`/`GOLDMK*` markers
  (large 62×62, hotspot 31,31) and `SMRWMK*`/`SMFLMK*`/`SMGDMK*` (small 14×16,
  hotspot 7,8) — `Survey_RenderMarker` (`survey.cpp:32-82`): at `zoom > 16` the
  frame `min(amount,16)`, otherwise `amount-1`; `I_RAW`/`I_FUEL`/`I_GOLD` — the
  interface icons and the render fallback.
- 70 `P_*` tags — large 300×240 unit/building pictures (a big image), used in
  the dialogs and info panels (`resourcetable.cpp:223-225`); for `CORNER_FLIC`
  128×128 in C++ a separate animation (FLIC) is used, not `P_*` — this point
  needs a clarification at the portrait implementation.
- 30 cursor resources (`HIDDNPTR`, `HANDPTR`, `ARROW_N/NE/…/NW`, `MAP_PTR`,
  `MINI_PTR`, `PTR_PATH`, `PTR_HELP`…; `cursor.cpp:55-58`). Contrary to the
  first assumption, **there is no separate `u16 frame_count` in the file**: the
  cursor is a regular `ImageSimpleHeader` (8 field bytes, the 9th byte is the
  first pixel and the transparent index at the same time), and the animation
  frames are stacked vertically:

  ```
  i16 width, height, ulx, uly;      // 8 bytes, ulx/uly — the hotspot
  u8  pixels[width*height*frame_count]
  frame_count = 1;                  // C++: if width < height,
  if (width < height) {             // frame_count = height / width (integer),
      frame_count = height / width; // height /= frame_count
      height /= frame_count;
  }
  ```

  Examples: `ARROW_N` — 264 B (16×16, hotspot 7,1), `HANDPTR` — 332 B (18×18,
  0,1), `ENMY_PTR` — 1,229 B (37×33, 18,13), `PTR_PATH` — 5,298 B (10 frames of
  23×23, hotspot 13,13), `HIDDNPTR` — 9 B (1×1).

### 2.4 The window layout (the reference — `window_manager.cpp:51-110`)

The **640×480** window (`window_manager.hpp:27-28`). The `WINDOW_RECT(ulx, uly, lrx, lry)` coordinates:

| Window | Rectangle | Note |
|---|---|---|
| `WINDOW_MAIN_WINDOW` | 0,0 – 639,479 | the whole window |
| `WINDOW_MAIN_MAP` | 180,18 – 627,465 | **the 448×448 map area** (7×7 cells of 64) |
| `WINDOW_INTERFACE_PANEL_TOP` | 0,0 – 178,238 | the left panel (with `PANELTOP` in it) |
| `WINDOW_INTERFACE_PANEL_BOTTOM` | 0,239 – 178,479 | the left panel (with `PANELBTM` in it) |
| `WINDOW_ENDTURN_BUTTON` | 390,2 – 461,22 | deliberately overlaps the map by y |
| `WINDOW_TURN_COUNTER_DISPLAY` | 468,2 – 528,22 | the turn number |
| `WINDOW_TURN_TIMER_DISPLAY` | 534,2 – 594,22 | the timer |
| `WINDOW_TOP_INSTRUMENTS_WINDOW` | 384,0 – 639,24 | the top instrument block |
| `WINDOW_FILES_BUTTON` / `PREFS_BUTTON` | 17,4–83,21 / 86,4–152,21 | the top-left menus |
| `WINDOW_CORNER_FLIC` | 10,29 – 137,156 | the unit animation/portrait |
| `WINDOW_PLAY_BUTTON` / `PAUSE_BUTTON` | 146,123–164,140 / 146,143–164,161 | |
| `WINDOW_STAT_WINDOW` (+4 lines) | 10,173 – 162,220 | the statistics (lines of 10–11 px) |
| `WINDOW_CENTER/LOCK/PRE/DONE/NXT_BUTTON` | 4,227–23,249 … 125,228–162,249 | |
| `WINDOW_HELP/REPORTS/CHAT_BUTTON` | 21,250–45,273 / 51,252–98,270 / 102,252–149,270 | |
| Zoom: `ZOOM_PLUS/SLIDER/MINUS` | 2,275–19,288 / 20,275–149,288 / 150,275–169,288 | |
| `SURVEY/STATUS/COLORS` | 4,298–58,313 / 4,314–58,329 / 4,330–58,347 | the left column |
| `HITS/AMMO/RANGE` | 59,298–113,313 / 59,314–113,329 / 59,330–113,347 | the middle column |
| `SCAN/GRID/NAME` | 114,298–168,313 / 114,314–168,329 / 114,330–168,347 | the right column |
| `WINDOW_MINIMAP` | 15,356 – 126,467 | the 112×112 minimap |
| `WINDOW_2X_MINIMAP` / `TNT_MINIMAP` | 136,387–162,412 / 136,413–162,439 | |
| `WINDOW_COORDINATES_DISPLAY` | 242,456 – 331,476 | the cell coordinates |
| `WINDOW_UNIT_DESCRIPTION_DISPLAY` | 338,456 – 559,476 | the unit description |
| `WINDOW_BOTTOM_INSTRUMENTS_WINDOW` | 240,456 – 585,479 | the bottom block |
| Scroll bars (16 windows) | along the edges: y 0–8, y 472–479, x 0–8, x 632–639 | the map scroll |

The in-game background load: `ResourceManager_InitInGameAssets` →
`WindowManager_LoadBigImage(FRAMEPIC, window, …, palette_from_image=true)`
(`resource_manager.cpp:1137`, `:1169`) — i.e. **the whole interface chrome is
already drawn in `FRAMEPIC`**, and the map renders into `WINDOW_MAIN_MAP`.

### 2.5 The minimap, FOV and markers (a port of `game_manager.cpp`/`access.cpp`/`survey.cpp`)

- **The minimap frame is in `FRAMEPIC`**, not a separate resource. C++
  `ResourceManager_InitInGameAssets` saves the `WINDOW_MINIMAP` window snapshot
  into `ResourceManager_MinimapBgImage`, and `GameManager_RenderMinimap` puts it
  as the first layer. `RADAR` (60,449 B) is **the radar building sprite**: 20
  frames of 64×64 with the hotspot (32,32), it draws as a regular unit; it has
  nothing to do with the minimap. The check — the test
  `alien_derelict_sprites_are_loaded`.
- **The minimap palette** — the window system palette (`FRAMEPIC`), in which the
  indices 64…159 are replaced by the `.WRL` palette (`World::ApplyPaletteAndTints`,
  `world.cpp:329-334`, the `.WRL` palette is divided by 4 and stretched again at
  the output). So the minimap and the `I_*`/`RAWMSK*` markers use the `FRAMEPIC`
  palette, while the map tiles use the `.WRL` palette; they cannot be mixed.
- **FOV** (`Access_UpdateMinimapFogOfWar`, `access.cpp:896-910`): the
  `MinimapFov` layer = a copy of `Minimap`, then the cells with
  `heat_map.cells[i].complete == 0` run through
  `ResourceManager_DarkeningColorIndexTable`. The table is built from the
  palette (`world.cpp:493-508`): `max(7, c/4) * 31 / 63`, then `Color_MapColor`
  (skipping the indices 9…31 and 96…127). In Rust the heat map is already ported
  (`GameState::ai.heat_maps[team].cells()[i].complete`), so the mask is an exact
  port, not a unit heuristic.
- **The unit dots** (`DrawMap_RenderMiniMapUnitList`): only `visible_to_team`,
  `order != Idle`, `SELECTABLE`; `TNT` additionally keeps the units with
  `HAS_FIRING_SPRITE | FIRES_MISSILES`. The colors — the indices `1/2/3/0xFF/4`
  (red/green/blue/white/yellow), a 2×2 dot, in 2x for non-buildings — 1 cell.
- **`2x`** (`GameManager_RenderMinimap`): after drawing the window and the camera
  frame the 56×56 area from `offset/2 + GridCenterOffset` stretches to 112×112
  (the camera frame also scales); `GameManager_GetMinimapPosition` divides the
  click coordinate by 2 and adds the offset. `TNT` — a dot filter (see above),
  it does not change the minimap pixels themselves.

### 2.6 The menus: resources, coordinates and behavior (the reference — the C++ port)

**The main menu** (`menu.cpp::main_menu`):

| Element | Resource | Coordinates/size | Note |
|---|---|---|---|
| the background | `MAINPIC` | 640×480, its own palette | the M.A.X. logo is already drawn; `palette_from_image=true` sets the system palette |
| the title | GNW `FONT5`, `COLOR_GREEN` | (236,145) 172×15 | `draw_menu_title(window, _(35f9))` = "Main Menu" |
| the portrait | `P_*` (`P_TRANSP + Randomizer(67)`) | (16,182) 300×240 | in a static frame — `P_TANK`; the indices are read by the **window palette**, not their own |
| the portrait frame | `BGRSCRNL`/`BGRSCRNR` | (6,173)/(166,173), 160×259 | the frames first, then the portrait on top; `has_transparency=false` |
| the buttons | `BLANK_UP/DN` 200×29 | x=385, y=175+35·i (6 pcs.) | also `SBLNK_UP/DN` 100×30 for `Exit` at (435,420) |
| the labels | GNW `FONT1` | at the button center | `Fonts_GoldColor (165,175,199)`, pressed — `(5,56,199)` |
| the copyright | GNW `FONT5`, black | (10,469) 620×10 | `draw_copyright_label` |

The order/labels from `language.json` (en-US): `New Game`, `Load Game`,
`Multiplayer Game`, `Setup`, `Introduction`, `Credits`, `Exit`. In the Rust
client the actions exist for `New Game` → `CreateForm`, `Multiplayer Game` →
`JoinList` and `Exit` → exit; the other four print the status line "screen is
not ported yet".

**The game creation form** (`planetselectmenu.cpp` + `gamesetupmenu.cpp`):

- the `PLANETSE` background 640×480 (the palette matches `MAINPIC` byte for
  byte);
- the `Planet Select Menu` title (230,6) 180×20, the selected planet name
  (16,61) 149×19 — `FONT5`, green;
- the big planet picture `SNOW_PIC + world/6` at (26,98) 128×128 (`ulx/uly`
  from the resource header);
- the 8×3 grid of 24 planets fits into the 3×2 `PLANETSE` slot area (192,51)
  388×249, the cell 48×83; the labels — `FONT5`, the selected one — a red 2 px
  frame;
- the form fields (`Name`, `World`, `Timer`, `End Turn`, `Opponents`,
  `Password`) — 3×2 in the `PLANETSE` description (41,350) 559×59;
- the bottom button row `MNUBTN4U` (243,438) 109×40 "Random", `MNUBTN4U`
  (354,438) 109×40 "Cancel", `MNUBTN5U` (465,438) 48×40 "?",
  `MNUBTN6U` (514,438) 109×40 "Done" — the `planetselectmenu.hpp` coordinates.

**The game list** (`networkmenu.cpp::DrawJoinScreen`):

- the `MULTGAME` background 640×480 (the palette = `MAINPIC`);
- the host rows — the `MENU_ITEM_JOIN_TEXT_WINDOW` window (359,28) 209×160, 20
  px each, the `FONT5` `COLOR_GREEN` text, the separators `draw_line(...,
  COLOR_GREEN)`; the selected row is marked with `>` and an underline;
- the list frame — a black panel (355,24) 217×168 with an outline (in the
  original this is a dark `MULTGAME` window); `BTNHIDE` (38×21) at (528,4) —
  the "hide the list"/back button (in the C++ port the resource is unused: the
  `grep BTNHIDE` is empty);
- the buttons `MNUBTN3U` (243,438) 109×40 "Options" → refresh, `MNUBTN4U`
  (354,438) 109×40 "Cancel" → back, `MNUBTN5U` (465,438) 48×40 "?" → help,
  `MNUBTN6U` (514,438) 109×40 "Ready" → join (`networkmenu.hpp`, y=438).

**The palette and the font.** All the menu simple images (`BLANK_*`, `MNUBTN*`,
`BGRSCRN*`, `BTNHIDE`) index by the window system palette, i.e. the `MAINPIC`
palette; the `PLANETSE`/`MULTGAME` big images have the same palette. `P_TANK`'s
own palette differs (index 19 — magenta), so the portrait draws by the indices
through `MAINPIC` (as `palette_from_image=false` in C++). The titles —
`GNW_TEXT_FONT_5`, the button labels — `GNW_TEXT_FONT_1`.

### 2.7 The window scaling (item F)

**Option 1 was chosen**: the app always draws the 640×480 frame (all UI
coordinates are the C++ port constants), and it is output into the window by an
integer nearest-neighbour:

```text
scale    = min(window_w / 640, window_h / 480)   // 1..8
content  = 640·scale × 480·scale
offset   = ((window_w - 640·scale) / 2, (window_h - 480·scale) / 2)
frame_x  = (window_x - offset_x) / scale
frame_y  = (window_y - offset_y) / scale
```

At `scale = N` every frame pixel is exactly an `N×N` block (no interpolation),
around — black borders; a border click does not reach the frame. The SDL3 window
is created resizable; `--scale N` sets the multiplier, without the flag the
scale fits the desktop (integer, 1..4). Unlike C++ (`WindowManager_GetScale` +
the per-element `WindowManager_ScaleWindow`/`RescaleSimpleImage`), this gives a
strict "pixel-for-pixel" criterion without recomputing the element coordinates.

---

## 3. What is implemented (code)

| Module / file | Lines | Purpose |
|---|---|---|
| `max_assets/src/image.rs` | 394 | `SimpleImage`, `BigImage` (+ RLE with the chunks across the row), `ImageError`; 8 unit tests |
| `max_assets/src/cursor.rs` | 360 | `CursorDescriptor`/`CursorSet`: 30 cursors, the frames from `height/width`, the hotspot; 4 tests (including the real `MAX.RES`) |
| `max_assets/src/markers.rs` | 190 | `ResourceMarkers`: 99 `RAWMSK*`/`FUELMK*`/`GOLDMK*` markers + the small ones + the `I_*` fallback; 1 test on the real `MAX.RES` |
| `max_app/src/cursor.rs` | 350 | `CursorId` (30), `CursorContext`, `session_cursor`, `cursor_image` (palette → RGBA/hotspot); 4 tests |
| `max_render/src/terrain.rs` | 282 | `TerrainAtlas`: the `.WRL` palette (6→8 bits), the tile pixels, the blit with zoom; 4 tests |
| `max_render/src/layout.rs` | 125 | the 640×480 layout constants from `windows[]`; 3 tests (incl. the non-overlap with the map) |
| `max_app/src/chrome.rs` | 196 | `Chrome` (`FRAMEPIC` + `PANELTOP/PANELBTM`), `draw`, `blit_map`; 3 tests |
| `max_render/src/text/gnw.rs` | 788 | `GnwFont`/`GnwFontId`: the GNW `.FON` decoder, `draw_text_gnw`, `draw_text_gnw_shadowed`, centering; 10 tests (including the cross-check against the C++ reference) |
| `max_render/data/gnw_font_{1,2,5}.fnt` | 6932/4399/4868 | the original `FONT1/2/5.FON` (raster fonts, compiled in via `include_bytes!`) |
| `max_app/src/panels.rs` | 1700+ | `Panels`: 30+ panel pictures from `MAX.RES`, 27 buttons, the portrait, the statistics, the minimap (FOV/2x/TNT/dots/frame), the zoom, the coordinates; `PanelState` in `HudState`; 15 tests |
| `max_app/src/render.rs` | +60 | the "1:1 window" mode: the chrome + the map in `MAIN_MAP`; the resource markers instead of the dots, `RenderStats::resource_icons`; `draw_units` moved out |
| `max_render/src/map_render.rs` | +170 | `render_resource_icons_into`: the large/small markers, the `zoom/64` and `zoom/16` scales, the `I_*` fallback |
| `max_render/src/sdl_window.rs` | +80 | `set_cursor_rgba`: the `Cursor` cache by key, `Cursor::from_surface`, the hotspot |
| `max_app/src/ui.rs` | +330 | the 24-planet grid (`planet_grid_rect`/`planet_cell_rect`/`planet_cell_at`), `PLANET_NAMES`, the `SNOW_PIC` thumbnail drawing, the planet click; the numeric input — the fallback; 3 tests |
| `max_app/src/menu.rs` | 1400+ | **item E:** `MenuAssets` (`MAINPIC`/`PLANETSE`/`MULTGAME`, `BLANK_*`/`SBLNK_*`, `MNUBTN1..6U/D`, `BTNHIDE`, `BGRSCRN*`, `P_TANK`), drawing the main menu/form/list at the `menu.cpp`/`planetselectmenu.hpp`/`networkmenu.hpp` coordinates, the button/row/field hit-test; 7 tests |
| `max_render/src/frame_scale.rs` | 390 | **item F:** `FrameScale` — the integer `fit` of 640×480 into the window, `upscale` (the `N×N` blocks + borders), `window_to_frame`; 6 tests |
| `max_render/src/sdl_window.rs` | +110 | a resizable window, `new_scaled` (the auto-scale to the desktop), `present` nearest-neighbour into `content_rect`, `window_to_frame`, `poll_input` in the frame coordinates |
| `max_app/src/main.rs` | +25 | `--scale N`, the window = the frame × scale, the size/scale logs |
| `max_app/src/assets.rs` | +12 | `Assets.menu` (`MenuAssets::load`), a warning if the menu did not assemble |
| `max_assets/src/image.rs` | +50 | the RLE resync at a literal past the record border (otherwise `SNOW_PIC` decoded 20 rows short); the `snow_pic_decodes_all_rows` test |
| `max_app/examples/visual_ef.rs` | 190 | the E/F frames: the main menu, the form, the game list, the 2× upscale |
| `max_app/examples/visual_cd.rs` | 230 | the C/D frames: the game (markers/FOV/2x), the planet screen, the cursor contact sheet |
| `game-client/tools/font_vectors/main.cpp` + `vectors.txt`/`render.txt` | 388 + 34 KB | the reference generator: the C++ port's FreeType path and the `.FON` decoder, the byte-for-byte comparison |
| `max_app/examples/panel_frame.rs` | 80 | the 640×480 frame with a selected unit (the item-A proof) |
| `max_app/src/render.rs` | +82 | the "1:1 window" mode: the chrome + the map in `MAIN_MAP`; `draw_units` moved out |
| `max_app/src/ui.rs` | +25 | in a session with the active chrome the procedural HUD is not drawn — only the status line in the map corner |
| `max_app/src/assets.rs` | +7 | `Assets.terrain` and `Assets.chrome` |
| `max_app/src/lib.rs` | +5 | `AppConfig::default()` → **640×480** (the original's window) |
| `max_assets/examples/ui_images.rs` | 99 | a `FRAMEPIC`/`PANELTOP`/`PANELBTM` dump into BMP for the cross-check |
| `max_render/examples/terrain.rs` | 120 | rendering the whole map and a 1:1 fragment from `.WRL` into BMP |

The key APIs:

```rust
// the map
TerrainAtlas::from_wrl(&WrlMap) -> TerrainAtlas
TerrainAtlas::render_into(&mut RgbaBuffer, &Viewport) -> u32
TerrainAtlas::tile_pixel(tile_id, x, y) -> Option<Rgba>

// the UI pictures
SimpleImage::decode(&[u8]) -> Result<SimpleImage, ImageError>
BigImage::decode(&[u8])    -> Result<BigImage, ImageError>
BigImage::rgb(x, y)        -> Option<[u8; 3]>   // the palette from the picture itself

// the window
Chrome::load(&ResArchive) -> Option<Chrome>
Chrome::draw(&mut RgbaBuffer) -> u32
chrome::blit_map(&mut RgbaBuffer, &RgbaBuffer) -> u32   // into layout::MAIN_MAP

// the GNW font (the original raster one)
GnwFontId::{Font1,Font2,Font5}.font() -> &'static GnwFont
GnwFont::decode(&[u8]) -> Result<GnwFont, GnwFontError>
GnwFont::text_width(&str) -> i32, GnwFont::line_height() -> i32
text::draw_text_gnw(&mut RgbaBuffer, x, y, font, text, color) -> i32
text::draw_text_gnw_shadowed(buf, x, y, font, text, base, outline, shadow) -> i32
// The old 8×8 stayed the fallback: draw_text / draw_text_line / wrap_text.

// the panels on top of FRAMEPIC
Panels::load(&ResArchive) -> Option<Panels>
Panels::draw(&mut RgbaBuffer, &App) -> u32
panels::panel_button_at(x, y) -> Option<PanelButton>    // the chrome clicks
panels::screen_to_map(x, y) -> Option<(i32, i32)>      // (180,18) → (0,0)
panels::minimap_grid_at(x, y, w, h, &Viewport, two_x)  // a click → a cell (2x accounted)
panels::minimap_view(w, h) -> MinimapView              // World::CalculateMinimapScaling
panels::darkening_table(&PaletteRgba) -> [u8; 256]     // the FOV darkening
App::map_viewport() -> Viewport                        // 448×448 for the map
App::chrome_active() -> bool

// the cursors (format and context)
CursorSet::load(&ResArchive) -> CursorSet              // 30 resources
CursorDescriptor::decode(&[u8]) -> Result<...>         // the 8-byte header + frames
CursorId::ALL / CursorId::resource_name()
cursor_for_context(CursorContext) -> CursorId          // menu/panel/map/order
cursor_image(&CursorSet, &PaletteRgba, CursorId, frame) -> Option<CursorImage>
window.set_cursor_rgba(key, rgba, w, h, hot_x, hot_y)  // SDL3, the sdl feature

// resources and planets
ResourceMarkers::load(&ResArchive) -> ResourceMarkers  // 99 markers
map_render::render_resource_icons_into(dst, map, viewport, markers, palette, team, show_all)
Assets::planet_picture(Planet) -> Option<&BigImage>    // SNOW_PIC + world/6
ui::planet_cell_rect(w, h, index) / planet_cell_at(w, h, x, y) / planet_name(planet)

// the layout (max_render::layout)
WINDOW_WIDTH = 640, WINDOW_HEIGHT = 480, MAIN_MAP = (180,18,448,448)
MINIMAP = (15,356,112,112), END_TURN_BUTTON = (390,2,72,21), …
TURN_COUNTER = (468,2,61,21), TURN_TIMER, ZOOM_SLIDER, COORDINATES, …
```

---

## 4. Verification evidence

**Tests:** `576 passed, 0 failed` (`cargo test` in `rust:1.94.0-bookworm`, the
log `build/cargo-docker-ef-final3.log`); `cargo check --all-targets` — 0 errors;
`cargo check -p max_app --features sdl-from-source` — 0 errors (Linux, the full
X11/ALSA dev package set). Of them the new ones (item E/F): 7 `max_app::menu`
tests (`main_menu_layout`, `menu_assets_load`, drawing `MAINPIC`/`PLANETSE`/
`MULTGAME` + `MNUBTN`, the rectangle hit-test, the 8×3 grid), 3 `max_app::ui`
tests (`native_frame_menus_are_drawn_from_max_res`,
`main_menu_clicks_use_the_cpp_button_rectangles`,
`window_click_at_2x_lands_in_the_same_map_cell`), 6 `max_render::frame_scale`
tests (the 2×2 blocks, the letterbox, the inverse click 1280×960, the crop at a
window smaller than the frame), 1 `max_assets::image` test
(`snow_pic_decodes_all_rows`), plus the `max_app::assets`/`planet` tests.

**The artifact (Windows UI):** `bin/release/max_app-1.0.0-windows-x86_64-ui/`
- `max-brh.exe` — 5,423,616 B,
  sha256 `279e472dcc41e1747548a7e38d9c1b98738e861db913b9f1d1228ac858ff23c9`
- `zip` — 3,065,885 B,
  sha256 `d7415687a5d70381d30bf7ccd1bb2f67dc8afcabea993775fe22aca22b91f0d0`
- `SHA256SUMS` over 5 files — `OK`; `max-brh.exe --help` works, `--ui` opens (a
  640×480 window at `--scale 1`, 1280×960 at `--scale 2`), the `New Game` click
  in the 2× window opens the creation form (`build/frame-ef-main-windows*.png`,
  `build/frame-ef-create-windows*.png`).

**The images (in `build/`, not committed):**

| File | What it shows |
|---|---|
| `build/ui-framepic.png` | `FRAMEPIC`, decoded from `MAX.RES` (640×480) |
| `build/wrl-snow-map.png` | the whole `SNOW_1` map with the real tiles (337 tiles, 12,544 cells) |
| `build/wrl-snow-detail.png` | a 1:1 fragment (64 px/cell): snow, a rocky shore, water |
| `build/frame-original-terrain.png` | a 512×384 frame: the real tiles + the mine sprite |
| `build/frame-chrome2.png` | a 640×480 frame: `FRAMEPIC` + the map exactly in `MAIN_MAP` |
| `build/frame-panels.png` | **item A:** a 640×480 frame with a selected unit: the top buttons/End Turn/counters, the portrait, the 4 statistics lines, the grid, the zoom, the coordinates/description, the minimap |
| `build/frame-newgame-panels.png` | the same frame from `--new-game --width 640 --height 480` (the player's first unit selected) |
| `build/frame-panels-left.png` | the left panel of `frame-panels.png` at 2× (the label/statistics details) |
| `build/frame-windows-artifact.png` | the same frame drawn by the built `max-brh.exe` (the Windows UI artifact); pixel-for-pixel with the Linux frame |
| `build/frame-cd-game.png` | **item C/D:** 640×480: the `RAWMSK*`/`GOLDMK*` resource markers (not dots), the minimap with the FOV mask, the camera frame, the unit dots, the `2x`/`TNT` buttons |
| `build/frame-cd-game-2x.png` | the same frame in the `2x` mode (the minimap 56×56 → 112×112, the button pressed) |
| `build/frame-cd-game-minimap-4x.png` | a 4× minimap crop (the FOV drop and the red camera frame are visible) |
| `build/frame-cd-planets.png` | **item D:** the game creation form — the 24-planet grid on `SNOW_PIC + world/6`, the name under each, the red selected frame, the `World` field as the fallback |
| `build/frame-cd-cursors.png` | all 30 cursors from `MAX.RES` (a contact sheet: hotspot/frames/palette) |
| `build/frame-cd-windows.png` | the same game frame drawn by the built `max-brh.exe` (Windows UI) |
| `build/frame-ef-main.png` | **item E:** the 640×480 main menu on `MAINPIC`: 6 `BLANK_*` buttons + `Exit` `SBLNK_*`, the `P_TANK` portrait in the `BGRSCRN*` frames, the `FONT1` labels, hovering over `New Game` |
| `build/frame-ef-create.png` | **item E:** the creation form on `PLANETSE`: the big planet picture (26,98), the 8×3 grid, the 3×2 fields, the `MNUBTN4/5/6` buttons at y=438 |
| `build/frame-ef-join.png` | **item E:** the game list on `MULTGAME`: the (359,28) 209×160 frame, the 20 px rows, `BTNHIDE`, the `MNUBTN3/4/5/6` buttons |
| `build/frame-ef-main-2x.png` | **item F:** the same main menu frame after the 2× `FrameScale` — 1280×960, every pixel a 2×2 block |
| `build/frame-ef-main-windows.png`, `build/frame-ef-create-windows.png` | the same screens from the live `max-brh.exe --ui --scale 1` (the 640×480 client) |
| `build/frame-ef-main-windows-2x.png`, `build/frame-ef-create-windows-2x.png` | the live `--ui --scale 2` window (1280×960); a click in the 2× window opens the form — the inverse coordinate mapping works |
| `build/ui-chrome-session-final.png` | a live `--ui` session: the chrome + the map + the panels |
| `build/rle-FRAMEPIC.bmp` | an independent (Python) RLE emulation — the cross-check with the Rust decoder |

**The layout measurements** (by the `frame-chrome2.png` frame pixels): the map
occupies x 180…627, y 18…465 (448×448), to the left — the panel (`FRAMEPIC`), to
the right/below — the window frame; everything matches the C++ port's `windows[]`.

---

## 5. The plan items: status (A–F done)

### Item A. Filling the panels and the top row — **done**

The implementation — `max_app::panels` (`Panels::load`/`draw`), the coordinates
— from `windows[]`, the pictures — from `MAX.RES`, the labels — from
`language.json`, the colors — the `FRAMEPIC` palette indices (in the game the
system palette is its own, not `COLOR.PAL`; hence the `UiPalette` in
`panels.rs`).

1. **The top buttons and counters:** `FILES_OF/ON` (17,4) 67×18, `PREF_OFF/ON`
   (86,4) 67×18, `ENDTRN_U` (390,2) 72×21, `TURNS` (468,2) 61×21, `TIMER`
   (534,2) 61×21. The labels — `FontColor(0xA2,0xA7,0xE6)`, at End Turn —
   `(0xA0,0xA2,0xE6)` and `GNW_TEXT_FONT_5`. *A clarification against the
   plan:* `Files`/`Preferences` are `FILES_OF/ON` and `PREF_OFF/ON` (67×18,
   exactly the window), not `MENU_ON/OFF`; `UNTBTN_U/D` (42×21) and `BTNHIDE`
   (38×21) are not used for End Turn in the C++ port.
2. **The portrait** `CORNER_FLIC` (10,29) 128×128: the black background and the
   selected unit's FLC animation (`Unit::GetFlicsAnimation` → the `F_*` tag →
   `*.FLC` next to `MAX.RES`), the 1:1 frame without scaling, the indices — by
   the window palette (`FRAMEPIC`), as C++ (`load_flic_palette = 0`); the frame
   change once per 1/15 s (`GameManager_AdvanceFlic`), the looping
   (`animate = 2`), in headless/QA `dt = 0` — frame 0. **By default the
   animation is stopped** (`GameManager_PlayFlic = false`,
   `game_manager.cpp:3016`): a click on the portrait below the 14-px name strip
   toggles the rotation (`:6637-6642`), a click on the strip — the rename
   (`Gamemanager_FlicButton`, `:4088-4092`), the PLAY_OF/PAUSE_OF buttons —
   start/stop (`:1007-1010`); the frames run only at `settings["effects"]`
   (`:7042`). The selection removal — `MenuDeleteFlic` + a black window; for the
   22 types without `F_*` (the wreckage, explosions, missiles, `HARVSTER`,
   `WALDO`) and for `MASTER` (no `F_MASTER`) — the fallback: the sprite ×2. On
   top — the name and status (`GNW_TEXT_FONT_2`), as `MenuUnitSelect`/
   `UpdateInfoDisplay`.
3. **The statistics** `STAT_WINDOW` (10,173) 153×48: four 12-px lines
   (`WINDOW_STAT_ROW_1..4`), the `Hits/Ammo/Speed/Shots` values from `UnitInfo`
   (`ATTRIB_HITS/AMMO/SPEED/ROUNDS`), the colors — as
   `GameManager_DrawInfoDisplayRow` (red ≤ ¼, yellow ≤ ½, green otherwise).
4. **The toggle grid** 3×3 at (4,298)…(168,348): `SURV_*`, `STAT_*`, `COLOR_*`,
   `HITS_*`, `AMMO_*`, `RANG_*`, `VISN_*`, `GRID_*`, `NAMES_UP/DN` (55×16/18),
   the pressed state — `*_ON`/`*_DN`, the local flags
   `HudState::panels: PanelState`. *A clarification against the plan:* these are
   the `SURV_OFF/ON` etc. resources, not `MNUBTN*U/D` (those are the 109×40 main
   menu buttons).
5. **The zoom** `ZOOMPNL1` + `ZOOMPTR` at (20,275) 130×19 (the
   `GameManager_UpdateZoomSlider` offset formula), the `+`/`−` buttons (2,275)
   and (150,275) change `Viewport::set_zoom` by the step 8 in the 8…64 range; a
   slider click — `zoom_from_slider_x`.
6. **The bottom row:** `XYPOS` (242,456) 90×21 — `%03d-%03d` under the cursor
   (or the selected unit/camera center), `UNITNAME` (338,456) 222×21 — the
   selected/hovered unit's name. The font — `GNW_TEXT_FONT_5`.
7. **As a bonus:** `PLAY_OF`/`PAUSE_OF`, `FIND_OFF`/`LOCK_OF`/`PREV_OF`/
   `UDONE_OF`/`NEXT_OF`, `HELP_OF`/`REPT_OFF`/`CHAT_OFF`, `MIN2X_*`/`MINFL_*` and
   the `Prev/Done/Next/Reports/Chat` labels. `LOCK` — a latch
   (`GameManager_MenuClickLockButton`, `game_manager.cpp:3773-3790`): pins the
   selected enemy into `GameManager_LockedUnits` and turns on RANGE/SCAN if both
   are off; the pinned radii draw even after the selection change
   (`GameManager_RenderScanRangeIndicators`, `:961-987`). `REPT_OFF` opens
   `ReportMenu` (`REP_FRME`, `reportmenu.cpp`): the `Units`/`Casualties`/`Score`
   tabs (the unit statistics, the losses by type, the team scores and the
   50-turn graph), the filters and `Done`; the `Messages` tab is not ported
   (the port has no `MessageManager` log). `PLAY/PAUSE/PREV/DONE/NEXT/CHAT`
   still write "the screen is not ported" into the log. The GNW buttons (the
   panel, the main menu, the modal windows) act **on release** over the pressed
   button (`button.c:670-760`), and the `*D` picture follows the cursor
   (`:478-503`).

**The criterion:** the live session frame is compared with
`build/smoke-window.png` by the panel placement and content —
`build/frame-newgame-panels.png` (the `--new-game --width 640 --height 480`
frame, the first unit selected automatically), `build/frame-panels.png` (the
same frame from the `panel_frame` example, the camera on the unit) and
`build/frame-panels-left.png` (a 2× crop of the left panel).

### Item B. The original font — **done**

- In the C++ port `Text_SetFont(GNW_TEXT_FONT_1/2/5)` really selects the GNW
  font, but the bitmaps are not in `origins/max-cpp-port/src`: the port loads the
  **TTF resources** `FONT_1`/`FONT_2`/`FONT_5` from `PATCHES.RES` (not from
  `MAX.RES`) and rasterizes them with FreeType (`Text_LoadFontTTF`/
  `Text_BlitTTF`, `text.cpp:194-298`, `:485-544`). The TTFs are a conversion of
  the original raster `FONT1.FON`/`FONT2.FON`/`FONT5.FON` (the files next to
  `MAX.RES`).
- The **original `.FON`s** were found and parsed: a 28-byte header, 255 records
  `{u32 width; u32 offset}`, the bitmaps `ceil(width/8) × height`, MSB-first.
  The decoder — `max_render::text::gnw::GnwFont::decode`; the files themselves
  are compiled into `max_render/data/README.md`.
- The tool `game-client/tools/font_vectors` built the C++/FreeType reference and an
  independent `.FON` decoder: for ASCII **both paths give byte-identical
  bitmaps** of the strings `M.A.X.`, `Hits 15/15`, `End Turn`,
  `SURVEY STATUS COLORS`, `044-034` (all three fonts). The metrics: the heights
  16/9/10, `ascender` 13/7/8, the `advance` matches the glyph width (in
  `FONT_1` 4 characters diverge by 1 px due to the TTF hinting).
- The API: `GnwFontId::Font1/2/5`, `GnwFont::text_width/line_height`,
  `draw_text_gnw`, `draw_text_gnw_shadowed` (the shadow/outline as
  `Text_TextLine`), `draw_text_gnw_centered`. The old 8×8 `draw_text` is kept
  as the fallback and not removed.
- The test `text::gnw::tests::rendering_matches_the_cpp_reference_bitmaps`
  checks every pixel against `tools/font_vectors/render.txt`; the test
  `embedded_fonts_match_the_original_files` — against `origins/max-original/FONT*.FON`.
- **The label relief (emboss) — fixed.** `Text_TextLine` (`text.cpp:772-808`)
  draws the fill, then **overwrites** the pixel `(x+1, y+1)`: `outline` if there
  is also a fill, otherwise `shadow`. Inside the stroke the lower-right
  diagonal pixel becomes the outline — this is exactly the raised/relief look of
  the button labels. `draw_text_gnw_shadowed` first drew the outline/shadow
  **under** the fill (the `Text_Blit` order with `GNW_TEXT_OUTLINE`,
  `text.cpp:492-523`), so the font was flat. Now the oracle order (the fill →
  the shifted overwrite); a separate `draw_text_gnw_outlined` keeps the
  `Text_Blit` order (a copy under the fill). The regression test:
  `the_textline_relief_overwrites_the_lower_right_diagonal` — a byte model of
  `(x+1, y+1)` over the whole text frame.
- **The pressed-state label colors** (`Button::SetCaption`,
  `button.cpp:412-449`; `game_manager.cpp:7834-7846`): for the up picture
  `FontColor(0xA2, 0xA7, 0xE6)`, for the down picture `FontColor(0xA2, 0xA3, 0x24)`
  (End Turn — `(0xA0, 0xA2, 0xE6)` for both). The port drew the caption only in
  the up colors over both pictures; now `PanelButton::caption_colors(pressed)`
  switches the triple together with the picture (the tests
  `caption_colours_follow_the_drawn_picture`,
  `a_checked_toggle_paints_the_pressed_label_colours`).
- **The panel zoom** — not `GNW` buttons: `GameManager_ProcessInput`
  (`game_manager.cpp:6645-6679`) applies `Gfx_ZoomLevel ± 10` on
  `MOUSE_RELEASE_LEFT`, the slider — on `MOUSE_PRESS_LEFT` with the formula
  `64 - ((x - ulx - 14) * 60) / 99`; the slider pointer —
  `101 * (64 - zoom) / 60 + 14` (`:1731-1740`). The port acted on press with the
  step 8 and approximated the 8…64 scale; fixed (`session_panel_zoom_release`,
  `panels::zoom_*`; the `panel_controls.rs` integration test).
- **The story screen teletype** (`Text_TypeWriter_TextBoxMultiLineWrapText`,
  `menu.cpp:795/816`, `text.cpp:810-872`): character by character, 10 ms,
  `Text_TextLine` with `Fonts_BrightSilverColor` (`0xA2`/`0xAC`/`0xC7`). The
  release of the LMB that started the mission does **not** finish the page:
  during the typing the oracle has no registered buttons (`button_end_ok` is
  created after the teletype, `menu.cpp:816-826`), so `get_input()` returns no
  release. In the port `InputEvent::MouseRelease` hit the "any input finishes
  the page" branch and the teletype collapsed on the first frame after the
  click — a regression from adding the release event (8f770cb). Fixed; the
  tests `a_left_button_release_does_not_finish_the_typed_page`,
  `every_frame_draws_only_the_typed_prefix`.

**The criterion:** the typeface/metrics match the original — confirmed by the
byte-for-byte cross-check with the C++ path (FreeType) for ASCII.

### Item C. The minimap — **done**

- [x] the `.WRL` `minimap` layer draws in `WINDOW_MINIMAP` (15,356) 112×112,
  the scale/offset — `World::CalculateMinimapScaling`; the palette — the window
  system palette with the indices 64…159 from `.WRL`.
- [x] **The FOV mask** — an exact port of `Access_UpdateMinimapFogOfWar`: the
  unexplored cells (`heat_map.cells[i].complete == 0`) darken by the
  `DarkeningColorIndexTable` table (`max(7, c/4)*31/63` + `Color_MapColor`).
- [x] **The unit dots** (`DrawMap_RenderMiniMapUnitList`): the team color, 2×2,
  the `TNT` filter by `HAS_FIRING_SPRITE | FIRES_MISSILES`, in 2x non-buildings
  — 1 cell.
- [x] **`2x`**: the 56×56 area around `GridCenterOffset` stretches to the whole
  window, the click maps through `GameManager_GetMinimapPosition`; the camera
  frame scales together with the area (as in C++).
- [x] **The camera frame** — the red `draw_box` by the visible cells (`.9` on
  the right/bottom edge, as in C++).
- [x] **The minimap frame/background** — from `FRAMEPIC` (`MinimapBgImage`);
  the `MIN2X_OF/ON`, `MINFL_OF/ON` buttons draw on top. `RADAR` was parsed as a
  20-frame 64×64 radar-building sprite (not the minimap frame); the test
  `alien_derelict_sprites_are_loaded` pins this.
- [x] A minimap click centers the camera (in 1x and 2x), the test
  `minimap_click_maps_to_grid_and_accounts_for_2x`.

**The criterion:** `build/frame-cd-game.png` and `build/frame-cd-game-2x.png`:
the FOV drop, the red camera frame, the unit dots, the `2x`/`TNT` buttons;
`build/frame-cd-game-minimap-4x.png` — a 4× crop.

### Item D. The icons, cursors and the planet selection — **done**

- **The resource icons** — not the colored dots and not `I_*` on the map:
  `Survey_RenderMarker` uses `RAWMSK*`/`FUELMK*`/`GOLDMK*` (62×62, hotspot
  31,31) at `zoom > 16` and `SMRWMK*`/`SMFLMK*`/`SMGDMK*` (14×16) at
  `zoom ≤ 16`; the frame — `min(amount,16)` / `amount-1`. `I_RAW/I_FUEL/I_GOLD`
  stay the fallback if the marker is absent. The visibility —
  `entry.is_visible_to(team)` or the `SURVEY` button (`GameManager_MaxSurvey`).
  The test `resource_markers_are_drawn_from_max_res`.
- **The alien wreckage** — these are real `ALNTANK/ALNASGUN/ALNPLANE` units of
  the `ALIEN` team (the derelict LUT), plus `LRGSLAB`/`BRIDGE` and the
  `SHIELDGN`/`SUPRTPLT`/`RECCENTR` buildings; the sprites of all types are now
  in `UNIT_SPRITES` (93 types), the test `alien_derelict_sprites_are_loaded`.
- **The cursors** — `max_assets::cursor` (the `Cursor_Descriptor` decoder: the
  8-byte header, `frame_count = height/width`, the hotspot), loading 30
  resources (`HIDDNPTR`…`PTR_HELP`), `max_app::cursor` (the `CursorId` indices,
  the `CursorContext` context, `session_cursor`, `cursor_image`). In SDL —
  `set_cursor_rgba` (`Cursor::from_surface`, a key cache) behind the `sdl`
  feature; headless — only the context logic. The tests: the
  sizes/hotspot/frames of all 30 cursors
  (`real_max_res_cursors_match_the_cpp_descriptors`), the context
  (`context_switches_cursor_like_cursor_setcursor`), RGBA/animation.
- **The planet selection screen** — in `CreateForm` instead of the numeric field
  a 8×3 grid of 24 planets: the `SNOW_PIC + world/6` picture (128×128, 4
  groups), the planet name under it (`planetselectmenu.cpp:120-138`), the red
  selected frame, a mouse click changes `world`. The numeric input in the
  `World` field is kept as the fallback (Tab → digits/arrows). The tests
  `planet_click_changes_world_and_keeps_numeric_fallback`,
  `planet_grid_is_eight_by_three_and_inside_the_form`,
  `create_form_paints_planet_pictures_from_max_res`.

### Item E. The menus on the original resources — **done**

The implementation — `max_app::menu` (`MenuAssets::load`, `draw_main_menu`,
`draw_create_form`, `draw_join_list`, the `main_menu_at`/`create_button_at`/
`create_field_at`/`join_button_at`/`join_row_at` hit-tests), the screens in
`max_app::ui` switch to it at the 640×480 frame; without the assets the
procedural fallback stays (the headless tests and the small frames).

1. **The main menu** — `MAINPIC`, the `Main Menu` title (236,145) `FONT5` in
   green, the `P_TANK` portrait 300×240 at (16,182) in the `BGRSCRNL/R` frames
   (6,173)/(166,173), six `BLANK_UP/DN` buttons 200×29 at x=385 with the step 35
   (y=175…350), `Exit` `SBLNK_UP/DN` 100×30 at (435,420), the copyright
   (10,469) 620×10 `FONT5` in black. The labels — `GNW_TEXT_FONT_1`,
   `Fonts_GoldColor`; pressed (not hovered) — `*_DN` and
   `Fonts_DarkOrageColor`; the selected radio/toggle stays `*_DN`. The Rust
   client's actions: `New Game`, `Multiplayer Game`, `Exit`; the other four
   original buttons print "screen is not ported yet".
2. **The game creation form** — `PLANETSE`, the title and the planet name
   `FONT5` in green, the big `SNOW_PIC + world/6` picture at (26,98) 128×128,
   the 8×3 grid in the (192,51) 388×249 area (the cell 48×83, the `FONT5`
   labels, the selected one — a red 2 px frame), the 3×2 fields in the
   description (41,350) 559×59, the `MNUBTN4U`/`MNUBTN4U`/`MNUBTN5U`/`MNUBTN6U`
   buttons at (243/354/465/514, 438). A Random button click picks a
   deterministic "random" planet; the numeric `World` input stays the fallback.
3. **The game list** — `MULTGAME`, the black panel (355,24) 217×168 with an
   outline, the (359,28) 209×160 rows of 20 px (`FONT5`, `COLOR_GREEN`, the line
   separators), the selected row — `>` + an underline, `BTNHIDE` at (528,4) =
   back, the buttons `MNUBTN3U` (243,438) "Options" → refresh, `MNUBTN4U`
   (354,438) "Cancel" → back, `MNUBTN5U` (465,438) "?", `MNUBTN6U` (514,438)
   "Ready" → join.
4. **The mouse/keyboard** are kept: Up/Down/Tab/Enter, `c`/`j`/`q`, Esc — as
   before; the clicks at 640×480 go by the original rectangles, in the other
   frames — by the procedural layout (the fallback).

*Differences from the plan wording (checked against the oracle):* the main menu
background — `MAINPIC`, not `FRAMEPIC`; the main menu buttons — `BLANK_*`/
`SBLNK_*`, not `MNUBTN*`; `MNUBTN*` are used in the form/list bottom rows
exactly as in `planetselectmenu.hpp`/`networkmenu.hpp`; `BTNHIDE` is not used in
the C++ port (the `grep` is empty) and here it was applied as the "hide the
list" button.

**The criterion:** `build/frame-ef-main.png`, `build/frame-ef-create.png`,
`build/frame-ef-join.png`; the same screens from the live Windows artifact —
`build/frame-ef-main-windows.png`, `build/frame-ef-create-windows.png`.

### Item F. The window scaling — **done (option 1)**

**Option 1 was chosen**: the fixed 640×480 frame + the integer nearest-neighbour
upscale of the whole frame; the C++ per-element scaling
(`WindowManager_GetScale`/`ScaleWindows`/`RescaleSimpleImage`) is not needed,
because all UI coordinates stay the 640×480 constants, and the
"pixel-for-pixel" criterion is reached strictly: `scale = min(w/640, h/480)`,
every pixel → an `N×N` block, the borders are black.

- `max_render::frame_scale::FrameScale` — `fit`/`native`, `upscale` (the `N×N`
  blocks + letterbox), `frame_to_window`, `window_to_frame` (the inverse
  factor, `None` on the borders);
- `SdlWindow` — a resizable window, `new_scaled` (the 1..4 auto-scale to the
  desktop), `--scale N`, `present` outputs the texture nearest into
  `content_rect`, `poll_input` returns the **frame** coordinates, not the
  window's;
- at `--scale 2` the window is 1280×960, a click in it maps into the 640×480
  frame and lands in the same map cell; a black-border click is ignored;
- a window smaller than the frame does not shrink the picture but crops it at
  the center (keeping 1:1).

**The tests:** `double_upscale_replicates_every_pixel_as_a_two_by_two_block`
(640×480 → 1280×960, every pixel 2×2, no intermediate colors),
`clicks_in_a_1280x960_window_map_to_the_same_map_cell` (a 2× window → the same
cell (56,55)), `odd_window_letterboxes_and_centres_the_frame`,
`window_smaller_than_frame_crops_instead_of_shrinking`,
`window_click_at_2x_lands_in_the_same_map_cell` (`max_app::ui`).

**The criterion:** `build/frame-ef-main-2x.png` (1280×960) and the live windows
`build/frame-ef-main-windows-2x.png` / `create-windows-2x.png`; the `New Game`
click in the 2× window opens the form.

---

## 6. Risks and known limitations (realized or assumed)

1. **The RLE big image with the chunks across the row** — with a naive
   "per-row" decoder `FRAMEPIC` does not assemble (`RLE row 0: the position 255
   outside the row`). The solution reproduces C++ (see §2.2). Do not change
   without the cross-check against `build/ui-framepic.png`.
2. **The 8-byte simple image header**, not 9: `9 + w*h` does not fit
   `PANELTOP/PANELBTM` (`40878 ≠ 40877`). Do not "fix" it back.
3. **The big image stream tail**: the last 2 bytes C++ reads past the record
   border; in the port the frame remainder = zeros. On an image desync check
   this first.
4. **The mouse coordinates (closed).** With the chrome the map occupies (180,18)
   448×448, while the app `Viewport` is 640×480. Now the session input with the
   active chrome maps the screen coordinates into the map-local coordinates
   (`panels::screen_to_map`), and the panel clicks are handled before the map —
   including End Turn, which deliberately overlaps the map. The map camera
   (448×448) for the render and the input is the same (`App::map_viewport`), so
   a click at the map window center lands in the expected cell (the test
   `chrome_click_on_the_map_centre_selects_the_unit_under_it`), and the End
   Turn click does not go into the map
   (`chrome_end_turn_click_is_a_button_not_a_map_click`).
5. **`hud.rs` (74 KB) draws the procedural HUD**; in a session with the active
   chrome it is off. It must not be turned back on until its elements are moved
   to the original coordinates — otherwise the "two HUDs" again.
6. **The `FRAMEPIC` palette is its own** (not `COLOR.PAL`), 8-bit channels. Do
   not mix it with the sprite palette: the sprites take `COLOR.PAL` + the
   brightness LUT, while **all the UI** (the panel pictures and the text) takes
   the window system palette, i.e. the `FRAMEPIC` palette (`UiPalette` in
   `panels.rs`). The check: the index `0x02` in `COLOR.PAL` is purple, in
   `FRAMEPIC` — green (the Hits strip color), `0xA2` — the text.
7. **`P_*` 300×240** — the large unit/building pictures for the dialogs and the
   info panels (`resourcetable.cpp:223-225`), not the 128×128 portrait for
   `CORNER_FLIC`: there C++ has a separate FLIC animation (`flicsmgr`), the
   format is parsed in `max_assets::flic` (see §11).
8. **The cursors are not pure `SimpleImage` semantics**: they are an
   `ImageSimpleHeader` + vertically stacked frames, and `frame_count` is **not
   stored** but derived as `height / width` (integer). For `MINI_PTR` (15×16)
   this gives 1 frame of height 16, although the height is not a multiple of
   the width; a strict multiplicity check breaks loading 29/30. They lie in
   `MAX.RES` (30 resources), the palette — the window system palette, not
   `COLOR.PAL`.
9. **`RADAR` is not the minimap frame.** It is the radar building sprite: 20
   frames of 64×64, the hotspot (32,32), 60,449 B. The minimap frame is drawn
   in `FRAMEPIC` (`ResourceManager_MinimapBgImage` — the `WINDOW_MINIMAP`
   window snapshot). Do not
  substitute the frame with the `RADAR` sprite and do not look for a separate
  frame resource.
10. **The minimap palette is a hybrid.** The indices 64…159 come from `.WRL`
    (the channels `/4`, then `*4` at the output), the rest — from `FRAMEPIC`;
    the unit dot indices (`1/2/3/4/0xFF`) — from `FRAMEPIC`. If the minimap is
    drawn entirely with the `.WRL` palette, the indices 6/177…232 (the
    edges/unknown cells) and the dot colors become wrong. The test —
    `minimap_view_matches_calculate_minimap_scaling` +
    `darkening_table_halves_brightness_like_cpp`.
11. **The minimap buttons are already drawn in `FRAMEPIC`**, while the
    `MIN2X_OF`/`MINFL_OF` resource lies 4–5 px lower: if `*_OF` is blitted over
    the chrome, two "2x"/"TNT" show. The released state is taken from
    `FRAMEPIC`, `*_ON` draws on press; without the chrome (headless) `*_OF`
    draws too.
12. **The FOV is not a unit heuristic.** `World::GetMinimapFov` is only the
    starting layer; the darkening is done by `Access_UpdateMinimapFogOfWar` by
    `heat_map.cells[i].complete`. In Rust the heat map already exists, so the
    mask is 1:1; deriving the "known cells" from the unit positions would give
    a different picture.
13. **The menus are not `FRAMEPIC`.** In C++ the main menu background is
    `MAINPIC` (`palette_from_image=true` sets the system palette), the forms —
    `PLANETSE`, the game list — `MULTGAME`; `FRAMEPIC` is the match chrome. In
    `MenuAssets` `FRAMEPIC` stays only the fallback if a background is missing.
    Do not substitute `MAINPIC` with `FRAMEPIC`: a different picture and a
    simple-image palette.
14. **The main menu buttons are `BLANK_*`/`SBLNK_*`, not `MNUBTN*`.** `MNUBTN1..6`
    (109×40, `MNUBTN5` 48×40) — the `planetselectmenu`/`networkmenu`/
    `gamesetupmenu` bottom rows (y=438). `BTNHIDE` is not used in the C++ port
    at all (the `grep BTNHIDE` is empty), it is the original's resource; here it
    became the "hide the list" button.
15. **The menu big image palette.** `PLANETSE`/`MULTGAME`/`SNOW_PIC` match
    `MAINPIC` byte for byte, but `P_TANK` does not (its own palette's index 19
    is magenta, in `MAINPIC` — blue). C++ draws `P_*` with
    `palette_from_image=false`, i.e. with the system palette; so
    `draw_big_image_at` uses `menu.palette`, not `image.color`.
16. **The `SNOW_PIC` RLE.** Its stream has a literal 29744 past the record
    border; the old decoder cut **all** rows on it, and the planet stayed almost
    black (this was visible in the old `build/frame-cd-planets.png` version).
    Now on such a chunk only the current row cuts and the next one starts from
    the next word (the resync); for the other big images the result is byte for
    byte the same, the test `snow_pic_decodes_all_rows`. Do not "optimize" it
    back.
17. **The GNW font is Latin-1.** The em dash `—`, `…`, `’` draw as `?`;
    `menu::clean_status` replaces them with ASCII equivalents for the menu
    status strings. Write the new status strings in ASCII or through
    `clean_status`.
18. **The scale is integer only.** `FrameScale` does not interpolate: at a
    window not a multiple of 640×480 black borders remain; the border clicks do
    not reach the frame. A window smaller than the frame is cropped at the
    center, not shrunk. Do not change `scale` to fractional without reviewing
    the "pixel-for-pixel" criterion.
19. **`--scale`/the auto-scale.** Without the flag the window = 640×480×N,
    where N is the maximum integer fitting the main monitor's work area (1..4);
    `--scale 2` forces 1280×960. The SDL layer maps the clicks into the frame
    (`SdlWindow::window_to_frame`), so in `Screen`/HUD the coordinates are
    always 640×480.

---

## 7. How to reproduce the checks

```sh
# 1) the 1:1 window in the frame (without SDL): FRAMEPIC + the map
bin/release/max_app-1.0.0-windows-x86_64-ui/max-brh.exe --new-game --world 0 --seed 42 \
    --width 640 --height 480 --out build/frame-chrome2.ppm
powershell -File build/ppm2png.ps1 -Ppm build/frame-chrome2.ppm -Png build/frame-chrome2.png

# 2) the UI picture dump from MAX.RES (the cross-check with the original)
cargo run -p max_assets --example ui_images -- ../origins/max-original/MAX.RES build/ui

# 3) the whole map and a 1:1 fragment with the real tiles
cargo run -p max_render --example terrain -- ../origins/max-original/SNOW_1.WRL build/wrl-snow [cx cy]

# 4) the 640×480 frame with the panels and a selected unit (item A)
cargo run -p max_app --no-default-features --example panel_frame -- ../build/frame-panels.ppm
powershell -File build/ppm2png.ps1 -Ppm build/frame-panels.ppm -Png build/frame-panels.png

# 4.1) the C/D frames: markers/FOV/2x, the planet screen, the cursor sheet
cargo run -p max_app --no-default-features --example visual_cd -- ../build/frame-cd
# → build/frame-cd-{game,game-2x,planets,cursors}.ppm (PPM → PNG by any converter)

# 4.2) the E/F frames: the main menu, the PLANETSE form, the MULTGAME list, 2×
cargo run -p max_app --no-default-features --example visual_ef -- ../build/frame-ef
# → build/frame-ef-{main,create,join,main-2x}.ppm
powershell -File build/ppm2png.ps1 -Ppm build/frame-ef-main.ppm -Png build/frame-ef-main.png
powershell -File build/ppm2png.ps1 -Ppm build/frame-ef-main-2x.ppm -Png build/frame-ef-main-2x.png

# 4.3) the live Windows artifact frames: --ui --scale 1 and 2, the New Game click
powershell -File build/capture-ef.ps1
# → build/frame-ef-{main,create}-windows{,-2x}.png

# 5) the font reference: the C++ port's FreeType path vs the .FON (item B)
docker run --rm -v "D:/dev/max-port-debug:/src" \
    -w /src/game-client/tools/font_vectors rust:1.94.0-bookworm bash run.sh

# 6) the tests (exactly the release gate)
docker run --rm -v "D:/dev/max-port-debug:/src" -w /src/game-client \
    rust:1.94.0-bookworm bash -c \
    "apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null && cargo check && cargo test"

# 6.1) the SDL build (the window/cursors) — the full X11/ALSA dev set, see release-checklist §2.3

# 7) a live session in the window (--scale 2 — a 1280×960 window; without the flag — auto)
docker compose up -d --build                     # Horizon + headless
bin/release/max_app-1.0.0-windows-x86_64-ui/max-brh.exe --ui --scale 2 \
    --handshake-patches build/nonexistent.res --turn-wait 45
```

---

## 8. Repository state

Changed (not committed): `game-client/crates/max_app/src/{assets,cursor,lib,main,render,ui}.rs`,
`max_app/src/{hud,menu}.rs`, `max_render/src/{lib,frame_scale,layout,map_render,sdl_window,text}.rs`,
`max_assets/src/{image,lib}.rs`, `game-client/README.md`,
`docs/{visual-1to1-status,release-checklist}.md`.

New files (this iteration): `max_render/src/frame_scale.rs`,
`max_app/src/menu.rs`, `max_app/examples/visual_ef.rs`,
`build/capture-ef.ps1` (a test script, `build/**` is in `.gitignore`). Earlier
added: `max_assets/src/{cursor,markers}.rs`, `max_app/src/cursor.rs`,
`max_render/src/text/gnw.rs` (+ `max_render/data/gnw_font_*.fnt`),
`max_app/src/panels.rs`, `max_app/examples/{panel_frame,visual_cd}.rs`,
`game-client/tools/font_vectors/{main.cpp,run.sh,README.md,vectors.txt,render.txt}`.

Earlier committed: `6295a8e` (the Windows cross build + `build-windows.sh`),
`ba8279a` (the native Windows game build + `build-windows-ui.ps1`), plus the
`--turn-wait` and font fixes (the commits were made between the iterations).

---

## 9. Questions to resolve before the next stage

1. ~~**The scale:** the fixed 640×480 with the frame upscale or the per-element
   scaling as in C++?~~ Resolved: **option 1** — the fixed 640×480 frame, the
   integer nearest-neighbour into a window of any size and the inverse click
   mapping (`max_render::frame_scale`); the UI coordinates stay constants.
2. ~~**The font:** include the GNW bitmaps into the repository or draw an own
   one?~~ Resolved: the original `FONT*.FON` are compiled in (12 KB) and checked
   against the port's FreeType path; the 8×8 stayed the fallback.
3. ~~**The unit portrait:** FLIC or a static picture?~~ Resolved: **FLIC**
   (`PlayerCorner`/`flicsmgr`); implemented — see §11. The sprite ×2 stayed the
   fallback for the types without `F_*`.
4. ~~**The priority:** the panels (A) or the menus (E)?~~ The panels A, the font
   B, the minimap/icons/cursors/planets C/D, the menus E and the scale F are
   done; the FLIC portrait remained.
5. ~~**The minimap:** is the FOV mask needed and the `2x`/`TNT` behavior?~~
   Resolved: the FOV — an exact port of `Access_UpdateMinimapFogOfWar` by the
   heat map, `2x`/`TNT` — as `GameManager_RenderMinimap`/
   `DrawMap_RenderMiniMapUnitList` (see §2.5).

## 10. Item G. M-SP: the setup, a local match, the victory screen — **done** (2026-11-15)

A single game against the AI (1 human + 1–3 computers), the visuals by the C++
resources.

| Screen | Resources | Layout (C++) | Code |
|---|---|---|---|
| Options | `OPTNFRM` 640×480 | `game_config_menu_items[71]` + `game_config_menu_controls[51]`: 6 panels 200×190 at (6/216/426, 38/233), the 15 px labels, `draw_box(0xFF)` around the selected one | `max_app/src/setup.rs::draw_options` |
| Planet | `PLANETSE`, `SNOW_PIC+world/6`, `MNULAROU/MNURAROU`, `MNUBTN4/5/6` | the 112×112 slots at (192/330/469, 51/189), the name (16,61,150,20), the description (41,350,561,60), Random/Cancel/?/Done y=438 | `draw_planet` |
| Players | `CHOSPLYR`, `CH_HUM/CMP/NON_U/D`, `CH_TM1..4_U/D`, `CLN0..8LOGO` | 4×3 buttons 55×71 (175/285/394, 67+92·i), the flags 93×89 (495, 61+92·i), the selected clan emblem (41,40), the column titles (61/162/272/380/497, 31, 79/80×20) | `draw_players` |
| Clan | `CLANSEL`, `CH_CN1..8_U/D`, `CLN1..8LOGO`, `MNUBTN3..6U/D` | 8 cards 91×86 (46/201/355/510, 44/194), the names (32/188/344/497, 140/290), Random/Cancel/?/Done y=438 | `draw_clan` |

**The local match**: the `GameManager_TeamTurnTurnBased` loop (`manage_economy`
→ `Ai_BeginTurn` → the ticks until `end_turn_retry_counter > 120` → `06` → the
next team → `finish_turn`), the turn timer, the pause, End Turn. The frame — the
regular `render_frame` with the `FRAMEPIC` chrome (the 180,18 448×448 map, the
panels, the minimap).

**The victory/defeat screen**: `menu_draw_game_over_screen` 1:1 — the
`ENDGAME1..9` background, `Game Over` (100,10), 4 columns (80+110·i), the rows
116…326, `1st place`…`Eliminated`, `ENDARM` (273,458), `ENDOK` (293,458) + `OK`.

**Evidence**

* `cargo run -p max_app --no-default-features --example sp_frames -- ../origins/max-original ../build` →
  `build/sp-options.png`, `build/sp-planets.png`, `build/sp-players.png`,
  `build/sp-game.png`, `build/sp-victory.png`, `build/sp-defeat.png`;
* `cargo test -p max_app --test local_sp` — 12 tests: the setup from the UI
  (team_types/the planet/the timer), 5 turns against the AI (the alternation,
  the AI tasks and orders), the timer/pause, the victory at the AI elimination
  + the screen drawing, the `MXLS` container round-trip after a turn, the V70
  load into a local match;
* found and fixed along the way: **the big image decoder read the RLE from 777
  instead of 776** (see §2.2) — this fixed the `FRAMEPIC` chrome and the
  `ENDGAME*` backgrounds.

**Limitations**: Simultaneous Moves goes by the sequential team turns;
`GameState → V70` (writing) is absent — the local save is the `MXLS` container.
The clans (`ClanSelectMenu`) are not ported; the Help screens and
`ResearchMenu` are ported in P8 (§13).

## 11. Item H. The M-SP start phases and the logo/`?` alignment — **done** (2026-11-15)

### 11.1. The screen chain from C++

`menu_custom_game_menu` (`menu.cpp:2115`) after `ChoosePlayerMenu` calls
`GameManager_GameLoop(GAME_STATE_6_GAME_SETUP)` → `GameManager_GameSetup` →
`GameManager_InitGame` (`game_manager.cpp:3056`). There, for every **human**
team in the descending slot order (`for (i = PLAYER_TEAM_MAX - 1; i >=
PLAYER_TEAM_RED; --i)`, i.e. GRAY→BLUE→GREEN→RED)
`GameManager_PlayerMissionSetup(team)` runs:

| # | C++ screen | What it does | Condition |
|---|---|---|---|
| 1 | `CargoMenu` (`cargomenu.cpp`, the `CARGOPIC` background) — `GameManager_CargoSelection` | mobilization: buying the starting units for `team_gold = start_gold + Clans::GetCredits(clan)` | `team_gold != 0` (otherwise `GetMissionLoadout` right away) |
| 2 | `GAME_STATE_7_SITE_SELECT` — `GameManager_SelectSite` | the landing point choice: the 112×112 map at zoom 4 (4 px/cell), a click/`Enter`, `Esc` — cancel | always |
| 3 | `GameManager_HandleProximityOverlaps` | the close landing warnings | humans |

After the humans, the computer teams pick the points themselves
(`Ai_SelectStartingPosition`: 5×5 of land, ≥ `AI_SAFE_ENEMY_DISTANCE` from the
already picked ones) and the composition (`AiPlayer::RollTeamMissionSupplies`).
Only then `GameManager_PopulateMapWithResources` generates the resources (so on
the screen
of the landing there are no resources yet), and
`GameManager_ProcessTeamMissionSupplyUnits` lands the armies.

### 11.2. What was ported

| Screen | Resources/layout | Code |
|---|---|---|
| Mobilization | `CARGOPIC` 640×480; the Available (482,80,123,290, the 32 px ×9 rows) / Purchased (337,45,118,185, ×5) lists with the `I_*` icons (1:2 mobiles, 1:4 buildings); the `P_*` portrait 300×240 at (11,13) 1:1 (a 280×240 window) with the `GetDescription()` description (16,17 280×230, font 5 + an outline) and the `UnitStats_DrawStats` table (11,293,250,174, the 19 px rows, the `I_*` pips, the red lines); the list prices — the column 610..625; the upgrade column (283,293) and the prices (321,293) with `I_GOLD`; the gold strip (361,276,40,140, `VERTGOLD`); the cargo slider (421,301,20,115 `VERTRAW/FUEL/GOLD`) and the counter (421,276,20,10); `Cost`/`Credit`/`Cargo` (320/358/409,283,48×16); `Buy` (590,386,41,22), `Delete` (412,240,53,23), `Cancel` (357,452,62,23), `Done` (447,452,54,23), `Help` (420,452,26,23), `CRGTOG` (542,446,81,32), `BLDDES` (292,264,17,17), the arrows 471/491,387 and 327/348,240 | `max_app/src/mobilize.rs`, `max_app/src/cargo_unit_data.rs` |
| The point choice | the `MAIN_MAP` map area (180,18,448,448) = 112 × 4 px; **the real `.WRL` tiles** (`Gfx_DecodeMapTile`, the 0/21/42/63 sampling); the `"Select starting location."` window (one line, the map darkening by the palette, `Font5`); the point highlight — the **cursor** `UNIT_GO`/`UNIT_NO_GO`/`HAND` (`GameManager_GetWindowCursor`), not a drawn frame. The `MASTER` marker/survey circle/`BLDMRK*` are not drawn in the regular choice: C++ spawns `MASTER` only in the `GameManager_CheckLandingZones` branch | `max_app/src/landing.rs`, `max_render/src/terrain.rs` |
| The phase queue | the humans in the C++ order (the descending slot), mobilization → landing per each; `start_gold = 0` skips the mobilization | `max_app/src/pregame.rs` |

The formulas (byte-compatible with C++):
* the unit price — `Cargo_GetRawConsumptionRate(LANDPLT, 1)` (for `LANDPLT` = 3,
  `cargo.cpp:168`) × `ATTRIB_TURNS` of the team's **current** values (the `Clans`
  modifiers accounted, `unit_values::team_base_values`);
* the list row price — the `CONSTRCT` rate (2) for `STATIONARY`, `TRAINHAL` (1)
  for `COMMANDO`/`INFANTRY`, otherwise `LANDPLT` (3) × `turns`
  (`purchasetypeselector.cpp:40`);
* the cargo — 1 credit per 5 units, the `storage/5` capacity (`GOLDTRCK` — 0),
  the free loadout's `xfer_take_max` = its cargo/5 (`CargoMenu::Select`);
* the upgrade price — `UpgradeControl_CalculateCost` (`upgradecontrol.cpp:214`,
  the integer `pow(x,7.5)`; checked against the C++ vectors
  `tools/upgrade_vectors` and `tools/cargo_vectors`), the 1/2/5/10 step, the 800
  display limit;
* the point validity — `GameManager_IsValidStartingPosition`: the 4×4 cells
  `x-1…x+2`, `y-1…y+2` — exactly `LAND`;
* the landing — `deploy_starting_units_with` (the position/credits/loadout/
  upgrades per team) with the same RNG order (two slabs per team).

### 11.3. Visual fixes (task A)

* **The clan emblems**: `Button::Copy(CLNnLOGO, 41, 40)` puts the picture at the
  **anchor** point, and `WindowManager_DecodeSimpleImage` subtracts its own
  `ulx/uly` (`window_manager.cpp:784`). Added `menu::blit_simple_anchored`;
  applied on the `Players` screen (the 93×89 flags) and `Clans` (the 91×86
  cards). Before the fix the logo drew from `(41,40)` and went outside the
  button to the right-down.
* **The `?` sign**: checked against the C++ port's oracle frame (shot by the
  port itself with Alt+C, 640×480: `Players`) — the `?` caption in the `MNUBTN5`
  button (48×40) matches `Button::SetCaption`/`Text_TextLine`: `x = ulx + (48 −
  (Text_GetWidth+1))/2 = 484`, `y = uly + (40 − 16)/2 = 450`, the
  shadow/outline — as `Text_TextLine`. The port frame matched the oracle in
  this area pixel for pixel; the formula is locked by the unit test
  `menu::tests::quest_caption_is_centered_like_cpp`.

### 11.4. The simplifications (deliberate limitations)

* Mobilization — the full `CargoMenu` (P7): the lists, the icons, the cargo
  slider, the gold strip, the upgrades, the upgrade mode, the 1:1 `P_*`
  portrait, the unit descriptions (`GetDescription()`, 93 records in
  `data/cargo_unit_data.json`) and the `UnitStats_DrawStats` table with the icon
  grid. The turret-type icons (`TURRET_SPRITE`/`SPINNING_TURRET`) draw by two
  `I_*` frames with the `angle_offsets[2]` shift from `D_*`
  (`Unit::GetFrameInfo()`), as `ReportStats_DrawListItemIcon`; the same turret
  as a separate frame (`SpriteRenderer::draw_turret_scaled`) on the map, in the
  HUD portrait and the upgrade menu. `BuildMenu` uses the same `draw_icon`/
  `team_lut` for the list rows, and its portrait — the `P_*` big image 300×240
  at (11,13) without a crop (§24). The differences from the original: in
  `CargoMenu` the portrait is cropped by the 280×240 window (the C++ port's
  `CargoMenu` writes 300 px without the clip — the 20 right pixels go onto the
  background; `BuildMenu` draws all 300 px, as its `local_window`); the 24
  service types (the wreckage, explosions, projectiles, `HARVSTER`, `WALDO`)
  have no description in the original either, but they are unreachable in
  `CargoMenu`; the `Cost`/`Credit`/`Cargo` numbers are not drawn in the C++
  port (the labels stayed), the counters — on the gold strip and above the
  slider; `Help` opens `CARGO_SETUP` (P8, §13.2); no sounds play. The clan
  bonuses apply automatically (`unit_values::team_base_values`), the `SC_CLANS`
  clan credits are all = 0.
* The AI composition — the standard `SC_L0001` loadout (as a human who bought
  nothing); `AiPlayer::RollTeamMissionSupplies` is not ported.
* The landing screen — **1:1** by the map, the message and the cursor (the real
  `.WRL` tiles, `MessageManager_DrawMessage`, `GameManager_GetWindowCursor`).
  The remaining differences: the proximity check branch (`CheckLandingZones`/
  `HandleProximityOverlaps`) is not ported — with it there is no `MASTER` spawn,
  no its `DrawUnitSelector` marker, no `DrawCircle` survey circle and no
  `BLDMRK*` (in the regular choice C++ has none of them either, see the C++
  port frame `build/tmp/oracle-MAX0002.png`); `Cancel`/`Done` are removed — a
  click on a valid cell confirms the choice, `Enter`/`Esc` are kept.
* The phase `Cancel` returns to the `Players` screen (in C++ the cancel breaks
  the start and goes to the main menu).

### 11.5. Evidence

* `qa_run cargo-full.qa` → the `cargo-buy.png` frames (the purchase: icons,
  strips, prices), `cargo-upgrade.png` (the upgrade mode: 62 types, filters,
  arrows and upgrade prices), `cargo-upgraded.png` (after armor +1 and the
  cargo load); `assert cargo-mode/cargo-types/cargo-credits`; the references —
  `qa/golden/cargo/*.png`.
* `qa_run sp-full.qa` → the `clan.png` frames (the 8 clan logos at the card
  centers), `mobilize.png`, `mobilize-bought.png`, `landing.png`,
  `landing-cursor.png`; the base in `game-start.png` stands at the chosen cell
  (30,22), not in the starting quarter; `hs-2.qa` — the GREEN and RED phases in
  turn; `victory.qa`/`visual-screens.qa` updated (`golden/mobilize.png`
  re-shot with the icons and strips).
* `cargo test -p max_app --test start_phases` — the point applies (the base at
  the chosen cell), the mobilization changes the composition/credits/upgrades
  (the landed constructor gets `armor + 1`), the hot-seat phase order, the AI
  points, the old path without the phases did not change.
* `cargo test -p max_app --test cargo_vectors` — bit-for-bit with the C++
  vectors (`tools/cargo_vectors`): 15 purchase prices, 93 list prices, 7 upgrade
  mode list sets, the upgrade rows and costs of all 93 types; 0 divergences.
* `cargo test -p max_app --test cargo_render` — the icon drawing (both lists),
  the gold/cargo strips, the arrows, `CRGTOG`, the filters and the scroll by
  the changed frame pixels.
* `cargo test -p max_app --test landing_wrl` — the landing frame contains the
  real tiles: >40 colors in the map area, the cell pixels checked against the
  raw `SNOW_1.WRL` (the `Gfx_DecodeMapTile` formula), the `UNIT_GO` cursor draws
  in the frame; the fallback without `.WRL` does not fail.
* `cargo test -p max_core --test fog_of_war` — a unit is visible only to its own
  team; the scan reveals the enemy in the FOV and not outside; `AllVisible`;
  the stealth outside the FOV.
* Windows UI (`bin/release/max_app-1.1.0-windows-x86_64-ui`, MSVC + vcpkg SDL3):
  the real frame `build/landing-ui.png` — the real `.WRL` tiles, the
  `"Select starting location."` window, `CURSOR_UNIT_GO`; the build was rebuilt.

### 11.6. The fog of war on the map and the minimap — fixed

Before the fix `GameState::spawn_unit` repeated `UnitInfo::InitStealthStatus`
(`unitinfo.cpp:2796`) imprecisely: all non-stealth units got
`visible_to_team = true` **for all teams**. So on the map
(`DrawMap_RenderUnits`) and the minimap (`DrawMap_RenderMiniMapUnitList`) the
foreign bases and units were visible without the reconnaissance/radar.

Now:

* `combat::init_stealth_status(unit, all_visible)` — an exact port: the mines,
  infiltrators and submarines are invisible to everyone, the rest — only at
  `GameManager_AllVisible`, the own team sees always;
* `GameState::update_visibility_status(reset)` — a port of
  `Access_UpdateVisibilityStatus` (`access.cpp:880`): `InitStealthStatus`, the
  heat map clearing and the re-coverage by the scan of all units; called after
  the army landings (`game_manager.cpp:1965`);
* `App::draw_units` additionally hides `ORDER_IDLE`
  (`UnitInfoGroup::IsRelevant`), the foreign units — only at
  `is_visible_to_team`;
* the minimap uses the same flags (`panels::paint_minimap_units`).

The checks: `max_core/tests/fog_of_war.rs` (4 tests), the map and minimap render
tests; QA `sp-full`/`hs-2` PASS, in `game-start.png` and `hs-green-turn.png`
only the own dots stay on the minimap; golden `game.png`, `upgrade-done.png`,
`research-done.png` were re-shot (0 drift).

---

## 12. The full unit sprite coverage — **done** (2026-11-16)

`UNIT_SPRITES` was extended from 43 to **93** records — a line-by-line port of
`SC_UNITS` (`assets/PATCHES.RES`, `Units::LoadResource`): the `sprite`
(`Unit::GetSprite()`) and `shadow` (`Unit::GetShadow()`) fields in the
`UnitType` order. All the buildings, vehicles, infantry, fleet, aircraft,
aliens, mines, explosions and projectiles draw by the sprites on the map; the
team marker stayed only for `MASTER`.

| What | Value |
|---|---|
| Records in the table | **93** (all `UnitType` 0x00–0x5C, `UNIT_END`) |
| Bodies loaded | **92** (`MASTER` — no resource) |
| Shadows loaded | **75** (`SC_UNITS` declares 77; 16 types have `INVALID_ID`, `S_MASTER` and `S_SUBMAR` are absent from the archives) |
| The `D_*` turret | **11** types with `TURRET_SPRITE`/`SPINNING_TURRET`: `GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`, `TANK`, `SP_FLAK`, `FASTBOAT`, `BATTLSHP`, `ALNTANK`, `SCANNER`, `AWAC` |
| The marker | **1**: `MASTER` (`UNIT_TYPES_WITHOUT_SPRITE_DATA`) |

50 types missing from the old table were added:

* stationary/wreckage: `LRGRUBLE`, `SMLRUBLE`, `LRGTAPE`, `SMLTAPE`, `SMLSLAB`,
  `LRGCONES`, `SMLCONES`, `BLOCK`, `MININGST`, `LANDMINE`, `SEAMINE`,
  `LNDEXPLD`, `AIREXPLD`, `SEAEXPLD`, `BLDEXPLD`, `HITEXPLD`, `ARTYTRRT`,
  `ANTIMSSL`, `MASTER`;
* ground: `ARTILLRY`, `ROCKTLCH`, `MISSLLCH`, `SP_FLAK`, `MINELAYR`, `SCANNER`,
  `REPAIR`, `FUELTRCK`, `CLNTRANS`, `COMMANDO`;
* the fleet: `FASTBOAT`, `CORVETTE`, `BATTLSHP`, `SUBMARNE`, `SEATRANS`,
  `MSSLBOAT`, `SEAMNLYR`, `CARGOSHP`;
* aircraft/aliens: `BOMBER`, `AIRTRANS`, `AWAC`, `JUGGRNT`;
* projectiles/trails: `ROCKET`, `TORPEDO`, `ALNMISSL`, `ALNTBALL`, `ALNABALL`,
  `RKTSMOKE`, `TRPBUBLE`;
* `HARVSTER`, `WALDO`.

**What stayed a marker and why.** Only `MASTER` (`Master Builder`): in
`SC_UNITS` it has `sprite = "MASTER"`, `shadow = "S_MASTER"`, but neither of
these resources is in `MAX.RES` or in `PATCHES.RES` (the game directory has an
orphaned `MASTR17.SPW`, no reference to it from the archives). C++
`UnitInfo::RenderSprite`/`RenderShadow` check `sprite_data`/`shadow_data` for
`null` and draw nothing for such a type; the Rust client by its own rules shows
the team marker. `SUBMARNE` lacks the declared `S_SUBMAR` — the submarine draws
without a shadow, as in the original (both cases are listed in
`UNIT_TYPES_WITHOUT_SPRITE_DATA`/`UNIT_TYPES_WITHOUT_SHADOW_DATA`).

**The code and tests.**

* `max_app/src/assets.rs` — the 93-record table + `UNIT_TYPES_WITHOUT_*`;
  `assets::tests::unit_sprite_table_mirrors_sc_units` checks the table against
  `cargo_unit_data` (the JSON is generated from `SC_UNITS`),
  `every_unit_type_loads_its_body_and_shadow` — loading 92 bodies and 75
  shadows (77 declared, `S_MASTER`/`S_SUBMAR` absent),
  `turret_frames_cover_every_flagged_type` — 11 types with a turret and
  `angle_offsets`.
* `max_app/src/render.rs` — `draw_unit_sprites` (shadow → body → turret,
  `zoom/64`); the map and the HUD portrait (`panels.rs`) use one code.
* `max_app/tests/unit_sprites.rs` — 3 tests: a non-empty frame for every type
  (at zoom 32/64/128), the turret exactly on the flagged types, the 640×640 map
  frame with the units of all 93 types (`units_drawn=92`, `units_marker=1`),
  the HUD portrait for all types.

**QA.** `qa_run` — all 10 scenarios PASS. Golden was re-shot after the
deliberate visual change: `golden/game.png`, `golden/upgrade/upgrade-done.png`,
`golden/research/research-done.png` (in the frame the sprites appeared instead
of the markers
`MININGST`/`POWGEN` and the other types); the repeated cross-check — **0
drift**, the other frames did not change (`join-list`/`landing`/`main-menu`/
`mobilize`/`multiplayer`/`options`/`planet`/`players`/`winloss`,
`production/*`, `cargo/*` — 0 pixels). `soak-100.qa` and
`soak_headless --turns 120` — PASS.

**The full gate and the artifacts.** `bash cicd/ci.sh` (Docker,
`rust:1.94.0-bookworm`) — **CI OK in 577 s**: `cargo check/test` default +
`sound` + `--no-default-features`, `max-brh-server` (108 tests), all 10 QA
scenarios PASS, golden without drift, soak PASS (RSS +172 KiB). The artifacts
were rebuilt: `bin/release/max_app-1.1.0-windows-x86_64/` (headless, mingw),
`bin/release/max_app-1.1.0-windows-x86_64-ui/` (MSVC + SDL3.dll) and
`bin/release/max_app-1.1.0-linux-x86_64/` (SDL3 from source).

---

## 13. The post-landing camera centers on the mine — **done** (2026-11-16)

Before this snapshot `App::focus_player` centered the map on the **first unit of
the canonical walk** — `GROUND_COVER` (`SMLSLAB`/`LRGSLAB`), the cell one
down-left from the mine. Visually this gave a 64 px shift of the whole map (the
`MAIN_MAP` center fell on the slab, not the base), and in the game — "the unit
does not move": the clicks computed from the base landed on the neighboring
cell where the stationary mine stands; RMB answered "Unit cannot move
(air/stationary)", there was no preview.

Now `focus_player` is a line-by-line port of `GameManager_GetFirstRelevantUnit`
(`game_manager.cpp:3140`): `Access_GetFirstMiningStation` (the own team's mine
from `StationaryUnits`), then the first non-`ORDER_IDLE` unit in
`MobileLandSea` → `MobileAir` → `Stationary`. The centering —
`GameManager_CenterMainMapView`: the cell center (`grid*64+32`) into the map
area center, i.e. `MAIN_MAP` (180,18,448×448) → (404,242).

| What | Value |
|---|---|
| The match start frame | the mine (22,22) at (404,242), `Surveyor` (23,21) at (468,178) |
| The units at the start | 7 RED sprites: `MININGST`, `POWGEN`, `SMLSLAB`, `LRGSLAB`, `SURVEYOR`, `ENGINEER`, `CONSTRCT` (`units_drawn=7`, `units_skipped=0`) |
| The path preview | the green `PREVIEW_COLOR` line (120,255,152) in the map buffer and at the chrome (66 px per 1 step) |

**Evidence.** `max_app/tests/move_input.rs` (6 tests), the new scenario
`qa/scripts/move-input.qa` (the full click path, `assert selected`/
`unit-pos`/`preview`/`log=Move:`/`log=Cancelled`), the references
`golden/move-input/*` (5 frames) and the re-shot `golden/game.png` +
`golden/research/research-done.png`; `qa_golden_check` — 0 drift.

---

## 11. Item H. The FLIC portrait, `Introduction` and `Credits` — **done** (2026-11-17)

The last visual gaps are closed: the unit portrait animation and the
`Introduction`/`Credits` main menu screens.

### 11.1 The FLC decoder (`max_assets::flic`)

The format — Autodesk FLIC (the public spec): the 128-byte header
(`type = 0xAF12`, `frames`, `width/height`, `speed`, `oframe1/oframe2`), the
frames by the 16-byte header (`0xF1FA`, the chunk count), the chunks
`COLOR_256` (4), `DELTA_FLC`/`SS2` (7, the delta by words), `COLOR_64` (11),
`BLACK` (13), `BYTE_RUN` (15), `LITERAL` (16); `PSTAMP` (18) is skipped,
`DELTA_FLI` (12) is implemented for completeness (does not occur in the
resources). The oracle — `origins/max-cpp-port/src/flicsmgr.cpp`.

* The resources: 71 `F_*` records in `MAX.RES` — not pictures, but ASCIIZ file
  names (`fxagun.flc`, `tank03.flc`, …); the `.FLC`s themselves lie next to the
  archive. The decoder reads the files by the catalog index case-insensitively.
* The frames are delta-encoded → `Flic::decode_frame(n)` unfolds `0..=n`,
  `FlicPlayer` flips incrementally (as `flicsmgr_advance_animation`, including
  the return to frame 1 after the last at `animate = 2`).
* The palette chunks accumulate, but are not applied in the portrait (C++
  `load_flic_palette = 0` → the indices go through the `FRAMEPIC` window
  palette). The FLIC palette bytes in these files are 8-bit (C++ shifts them by
  2).
* The errors — by values (`FlicError`), no panic on broken data.

**The check.** `max_assets/tests/flic_assets.rs`: all 71 `flc-ref` records of
`MAX.RES` (the names/offsets checked against
`game-assets/manifest.csv`), every file parsed and decoded entirely —
1115 frames, of them 36 animated (30 frames), 35 static; the sizes 128×128
(except `SAVELOAD.FLC` 128×256), `speed` 67/71, the frame counts 1/30.
`max_assets/tests/flic_vectors.rs` checks **every frame of every file** against
C++ (`tools/flic_vectors`, FNV-1a-32) and 6 full frames bit-for-bit.

### 11.2 The portrait (`max_app::portrait`, `panels::draw_portrait`)

* The type → FLC mapping — from `SC_UNITS` (`flics_animation`, 71 types) through
  `cargo_unit_data::unit_flic`; `Assets::load` loads 70 FLCs (`MASTER` has no
  `F_MASTER`, as no sprite — the known data gap).
* The animation: `floor(elapsed · 15) % frames` (15 FPS as `TIMER_FPS_TO_MS(15)`),
  the looping; `dt = 0` in headless/QA — frame 0 (the goldens are
  deterministic), the GUI runs at `dt = 1/60`.
* A selection change recreates the animation from frame 0; the selection removal
  — a black window; the fallback — the old sprite ×2.
* The frame draws 1:1 (128×128) with the `FRAMEPIC` palette; the name/status —
  on top, as `MenuUnitSelect` + `UpdateInfoDisplay`.

### 11.3 `Credits` (`max_app::credits`)

A line-by-line port of `menu_credits_menu_loop`: the `CREDITS` background
640×480 with its own palette, the 450×230 area at (95,125), the 230+18-line
scroll buffer, a line appears every 20 steps at line 231 and moves up by 1
pixel per step, the step — `1000/speed` ms (default 10 ms, 100 steps/s), the
speed changes by ±9 (the `-`/`+` keys, in the original `KP-`/`KP+`), Esc/any
key — exit, the auto-close when `height_offset <= 125`. The table — 171 lines
from `menu.cpp` (65 `0xFF` titles + 106 `0x04` names, 58 empty separators), the
title texts — `language.json` en-US; the generator `tools/gen_credits_data.py`
→ `crates/max_app/data/credits.json`. The state is a pure function of the step
count, so the QA frame is deterministic.

### 11.4 `Introduction` (`max_app::intro`) — the MVE video

In C++ this is an MVE video: `Movie_PlayIntro` → `movie_run(INTROFLC, track,
INTROSUB)`, and `INTROFLC` is an ASCIIZ reference to `maxint.mve`; it plays
`mvelib32.c` (Interplay MVE, its own video codec and audio tracks). The MVE
decoder was ported into `max_assets::mve` (see §14): the screen decodes frame 0
on entry, plays at 15 FPS by `dt`, scales 432×320 into 640×474 with letterbox
(as `movie_cb_show_frame` + `cscale`) and returns to the menu at the video end
or on Esc/click (`mve_cb_ctl`). If `maxint.mve` is not next to `MAX.RES`, the
old stub with the `MLOGO`/`MAINPIC` background and the text stays — so the unit
tests without the data do not fail.

### 11.5 QA and artifacts

* `visual-screens.qa`: `menu intro` → `shot intro` (dt = 0, the first MVE
  frame) → `tick 210` → `shot intro-logo` (the Interplay logo, ~frame 52),
  `menu credits` → `tick 100` → `shot credits`, a click on the own Surveyor →
  `shot portrait` (14 frames, the references `golden/intro.png`,
  `golden/intro-logo.png`, `golden/credits.png`, `golden/portrait.png`).
* Only the frames with a selected unit were rebased:
  `move-input/game-selected`, `move-input/move-preview`,
  `move-input/game-after`, `upgrade/upgrade-done` (the portrait instead of the
  sprite); the rest 0 drift.
* `cargo test -p max_assets` (7 UNIT `flic`, 3 `flic_assets`, 2
  `flic_vectors`), `cargo test -p max_app` (`portrait` 6, `credits` 7).

---

## 13. ResearchMenu and the Help screens — **done** (2026-11-17)

The client's two last visual gaps are closed: the research screen (`RSRCHPIC`)
and the `HELPFRAM` help window for the `CARGO_SETUP`, `PLANET_SETUP`,
`NEW_GAME_SETUP`, `OPTIONS_SETUP` sections (as well as `RESEARCH_SETUP`,
`UPGRADES_SETUP`, `GAME_SCREEN_SETUP`).

### 13.1 The research screen (`max_app::researchmenu`)

The oracle — `researchmenu.cpp`. The `RSRCHPIC` window 360×331 is centered in
`WINDOW_MAIN_MAP`: `ulx = 180 + (447−360)/2 = 223`, `uly = 18 + (447−331)/2 = 76`
(`Window(RSRCHPIC, GameManager_GetDialogWindowCenterMode())`).

| Element | Coordinates (window) | As in C++ |
|---|---|---|
| The `Research Topics` title | (95,19) 170×13, center, `COLOR_GREEN` | `Text_TextBox(buffer, width, …, 95,19,170,13, COLOR_GREEN, true)` (vertical_align → +2) |
| The `Labs`/`Topics`/`Turns` labels | (23,52)/(184,52)/(282,52), the widths 125/90/60 | `Text_TextLine` (FONT1 in C++, here FONT5 — see the differences) |
| 8 topics | `uly = i·28 + 70` | `ResearchMenu_TopicLabels`/`TopicIcons`: Attack, Shots, Range, Armor, Hits, Speed, Scan, Cost |
| The arrows | `UPGLFT_U/D` (72,uly), `UPGRGT_U/D` (143,uly) 18×17 | disabled — `UPGLFT_X`/`UPGRGT_X`; the right one only at `free_capacity > 0`, the left one at `centers > 0` |
| The center counter | the (28,uly+3) 32×10 window, the number right-aligned | `ReportStats_DrawNumber(topic_value, 32, …)` |
| The turns to completion | the (293,uly+3) 40×10 window | `(centers + turns_to_complete − 1) / centers`; `turns` is counted by a temporary `UpdateResearchProgress(+1)` **on a copy** of the topic, the state is untouched |
| The slider | the (91,uly) 48×17 slot, `PRFSLIDE` 14×17 | `offset = 34·centers/active`; a click: `((x−91)·active + 24)/48` |
| The icon/label/`+N%` | (170,uly+7) center; (185,uly) 49×15; at the right x=278 | `+N%` = `research_level·10`; `Text_Blit` with the `0xA2` color |
| `Cancel`/`Help`/`Done` | (92,294)/(167,294)/(194,294) | `DPTBAYUP/DN` 75×25, `DPTHP_UP/DN` 31×26 |

**The allocation.** In C++ `free_capacity` starts at 0: all the powered centers
are already assigned to the topics. Decreasing a topic frees the centers
(`free_capacity += old − new`), increasing — spends. `Done`
(`ResearchMenu_OnClick_Done`) collects the desired center counts by the topics
and for every powered `RESEARCH` center: keeps it if its topic's goal has
room; otherwise moves it to the first topic with room (`allocation −1/+1`), and
if there is no room — `ORDER_POWER_OFF`. The port —
`GameState::set_research_allocation` (works for both the local and the network
match). Powering a center off writes the allocation off not at the `Done`
moment, but on the next tick (`process_order_power_off` →
`ResearchMenu_UpdateResearchProgress(-1)`) — as in C++. `ResearchMenu_NewTurn`
is already called from `GameState::finish_turn` (`advance_research`), so the
screen and the tick use the same `research_topics`.

**Opening.** In C++ the path — the research center popup
(`UnitsManager_Popup_OnClick_Research`, at `ORDER_POWER_ON`). The Rust client
has no unit popup menu, so the screen opens with the **`R`** key for the
selected powered own-team center (as `U` for the upgrades). The screen's `Help`
opens `RESEARCH_SETUP` over `RSRCHPIC`.

### 13.2 The Help screens (`max_app::helpmenu`)

The oracle — `helpmenu.cpp`, the data — `assets/help.json` (`Help::LoadFile`)
and `language.json` (`_(ceb6)` for the `Keys` button).

* The `HELPFRAM` window 301×231: in the setup menu — `(169,124)`
  (`((639−301)/2, (479−231)/2)`), in the game/`CargoMenu` — `(253,126)` (the
  `WINDOW_MAIN_MAP` center); this is `GameManager_GetDialogWindowCenterMode()`.
* The text: `FONT5` (10 px), `GNW_TEXT_OUTLINE | 0xFF` (white + a black
  outline), the `(20,20)` 265×160 area → 16 rows per page; if the text is
  shorter than the page, the block centers vertically (`DrawText`).
* The scroll: `PageUp`/`PageDown` by the 16-row step and the `BLDUP__U`/
  `BLDDWN_U` 18×17 buttons at (20,197)/(40,197); the buttons exist only at
  `rows > 16`.
* `Done` — `HELPOK_U/D` 65×24 at (120,193), the `_(4bfa)` label, `Enter`/`Esc`
  close; in the `GAME_SCREEN_SETUP` section `Done` shifts to (85,193), and
  `Keys` (`_(f0d6)`) at (155,193) switches the text to the `_(ceb6)` hint.
* The texts: the generator `game-client/tools/gen_help_data.py` reads
  `origins/max-cpp-port/assets/help.json` + `language.json` and writes
  `game-client/crates/max_app/data/help.json` — **32 sections, 661 records**
  (en-US, ASCII). The Rust client loads it with `include_str!` (as
  `credits.json`).
* The buttons that open the window (checked against C++): `?` on `Options`/
  `Planet`/`Players`/`Clan` (`GameConfigMenu::EventHelp`,
  `PlanetSelectMenu::EventHelp`, `ChoosePlayerMenu::EventHelp`,
  `ClanSelectMenu::EventHelp`), `Help` in
  `CargoMenu` (`_(CARGO_SETUP)`), `Help` in `ResearchMenu` (`RESEARCH_SETUP`),
  `Help` in `UpgradeMenu` (`UPGRADES_SETUP`), the `HELP_OF` panel
  (`GameManager_MenuClickHelpButton` → `GAME_SCREEN_SETUP`) and the `?` key in
  the game. The window is modal: `Screen::Help` stores the screen under it, in
  the game — `App::help_screen` over the game/`ResearchMenu`/`UpgradeMenu`.

### 13.3 The differences (deliberate)

* **The whole section text, not the paragraph under the cursor.** In C++
  `HelpMenu_Menu` turns on the "help mode": the player clicks a screen element,
  and the window shows one paragraph bound to the coordinates
  (`help.json::coordinates`). In the Rust client the `?`/`Help` button opens the
  window right away, so the **whole section text** shows in the file order (the
  paragraphs separated by an empty line). This keeps all the texts and makes
  the long sections (`CARGO_SETUP` — 99 rows, `OPTIONS_SETUP` — 62) scrollable;
  the record coordinates are kept in `data/help.json` for the future mode.
* The window palette — the `HELPFRAM` own palette (as with the Rust client's
  other big images); C++ draws `HELPFRAM` with the system palette, but the UI
  color indices in it are the same.
* The keys: in C++ the window has only `PageUp`/`PageDown`/`Enter`/`Esc`; here
  `↑`/`↓` (one row), `K` = `Keys`, `?` = close were added. In `ResearchMenu`
  `↑/↓` (the topic choice), `←/→`, `−/+`, `PageUp/PageDown`, `Enter`/`Esc`,
  `H`/`?` were added — otherwise the headless QA and a keyboard player cannot
  allocate the centers.
* `ResearchMenu` and `UpgradeMenu` send packet **09** (`Command::TeamState`, a
  broadcast): the center allocation/the team gold go through the command
  channel, as in C++ (`researchmenu.cpp:558-560`, `upgrademenu.cpp:97-101`);
  the layout — `protocol.md` §8.4, the equivalence gate — `channel_equivalence.rs`.
  The `V_M093`/`NDONE0`/`KCARG0` sounds do not play (the audio layer is
  separate).
* The unit popup menu is not ported: `R`/`U` replace the "Research"/"Buy
  Upgrade" items.

### 13.4 Evidence

* `qa_run research-help.qa` → **PASS**: 131 steps, 3430 frames; the
  `help-options`, `help-planet`, `help-newgame`, `help-cargo`, `help-research`,
  `help-game`, `help-game-keys`, `research-menu`, `research-plan` frames — the
  `golden/research-help/` references (9 PNG), `qa_golden_check` — 0 drift. The
  scenario checks: `assert help=open/help-section/help-row`, the scroll
  (`help-row=16/32`), the close and the screen return; opening `ResearchMenu`,
  `research-alloc attack=1` → `row 0 down` (free) → `row 1 up` → `Done` →
  `attack=0`, `shots=1`; after 16 turns `assert research shots>=1`, `attack=0`.
* `cargo test -p max_app`: `researchmenu` (10 UNIT: the layout, the topic
  order, the center count, `free_capacity`, the slider, `Done`/PowerOff, the
  turns, the determinism, the keys/clicks), `helpmenu` (9 UNIT: the four
  sections' texts, the scroll, the centering, the window positions, `Keys`, the
  clicks), `ui` (+3: `?` in the setup → `Screen::Help` → Esc, `R` + the
  allocation in a session, the `HELP_OF` panel → `GAME_SCREEN_SETUP`);
  `tests/qa_driver.rs` — the end-to-end `research-help.qa` run.
* `ci.sh`/GitHub CI: the `research-help.qa` scenario and the
  `golden/research-help` goldens were added to the QA stage.

**The residual differences**: the whole section text (see above), the sounds,
the `Research Complete` overlay on the centers (as in the C++ port — a static
frame).

---

## 14. The MVE intro and the second turret frame — **done** (2026-11-17)

The two last visual items are closed: the real `Introduction` video (`INTROFLC`
→ `maxint.mve`) and the confirmed second turret icon frame in `CargoMenu`/
`UpgradeMenu`.

### 14.1 Where the `angle_offsets` come from (not from `.SPW`)

The oracle check (`unit.cpp`, `reportstats.cpp`) and the resources:

* `angle_offsets[8]` is **not** part of the `.SPW` file and not part of the
  `I_*`/`TANK` sprite. They lie at the end of the `D_*` resource
  (`Unit::GetFrameInfo()`): 8 counters (`image_base/count`, `turret_*`,
  `firing_*`, `connector_*`) + 8 `(dx, dy): i8` pairs = 24 bytes. On the 11
  types with `TURRET_SPRITE`/`SPINNING_TURRET`; on the rest the resource is
  shorter (8 bytes).
* The `.SPW` files in the game directory are **RIFF/WAVE sounds**, not sprites
  (`origins/max-original-dasm/formats/spw.md` §1); the sprite frame tables lie in
  `MAX.RES` itself (`u16 image_count` + `u32 frame_offset[]`).
* The icon's second frame is the frame 1 of the `I_*` resource (not `D_*`). C++
  `ReportStats_DrawListItemIcon` draws frame 0, then for the turret types —
  frame 1 with the `angle_offsets[2] >> divisor` shift (`divisor` 1 for the
  mobiles, 2 for the stationary ones).

The Rust client does the same: `mobilize::CargoMenuAssets` loads `body =
frame(0)`, `turret = frame(1)` and `turret_offset =
FrameInfo::turret_offset(2)` from `D_*`; `mobilize::draw_icon` draws both
icons. In this snapshot the path already existed (commit `41d2d91`); the
coverage of **all 11** turret types in `tests/cargo_render.rs` was added (the
frame 1 presence and the shift match with `D_*`), plus the existing pixel test
"the tank turret in the list" (`>20 px`).

### 14.2 The MVE decoder (`max_assets::mve`)

The format (Interplay MVE, the oracle `mvelib32.c` + the public FFmpeg spec):

```text
file: the 20-byte signature "Interplay MVE File\x1A\0",
      u16 magic 0x001A, u16 version 0x0100, u16 checksum;
records: u16 size, u16 type (0 init_audio, 1 audio_only, 2 init_video,
      3 video, 4 shutdown, 5 end);
inside a record: u16 size, u8 opcode, u8 version, data.
```

The needed intro opcodes are implemented: `CREATE_TIMER` (2, 15 FPS:
`rate*divider = 66,664 µs`), `INIT_VIDEO_BUFFERS` (5, 432×320), `SET_PALETTE`
(12, 6-bit → `*4`), `SET_DECODING_MAP` (15, a nibble per block),
`VIDEO_DATA_11` (17). `maxint.mve` — **4391 frames**, 432×320, 8-bit indexed,
13 palette updates along the movie. The audio opcodes are read and skipped; the
`INTROSUB` subtitles are not overlaid (a deliberate limitation; the separate
`moviesubtitle.cpp` layer).

The video codec is an exact port of `nfPkDecomp`: 8×8 blocks, the map from the
nibbles (the low one — the left block), the codes 0x0…0xF: a copy of the
last/last-but-one frame, motion vectors, the 2/4/16/64-color templates. The
`nf_pk_lut_4/5/6` tables were carried over verbatim; the `0xA` branch was
repeated line by line (the right half write order matters in it), so the frames
match the C wrapper over `nfPkDecomp` **bit-for-bit**. `flags & 1` toggles the
double buffer, as `nfAdvance`; both buffers start at zeros (the determinism).

### 14.3 The `Introduction` screen

`IntroScreen::new(path)` opens `maxint.mve` and decodes frame 0 right away — so
`shot intro` is deterministic, and `dt = 0` gives a stop frame. In the GUI
`advance(dt)` runs at 15 FPS; the frame scales as `movie_cb_show_frame` +
`cscale` (432×320 → 640×474, the 3 px letterbox, nearest-neighbor). Esc/click
and the video end return to the main menu. If the file is missing — the old
`MLOGO`/`MAINPIC` stub, so the tests without the data work.

### 14.4 Evidence

* `max_assets::mve` (3 UNIT + the `mve_hashes` example): the metadata
  432×320/4391/15 FPS; the FNV-1a of the frames 0/50/100 = `74CDBDC5`/
  `22EB1E36`/`158D8E0D` (the reference was shot by the C wrapper over the
  oracle's `nfPkDecomp`); the full 4391-frame pass; the first frames' palette
  `[4,0,4]`, the final `[0,4,44]`.
* `tests/intro.rs` (3): `INTROFLC` → `maxint.mve`, frame 0 + the letterbox, a
  deterministic repeated render, `advance` (15 FPS) and Esc → `MainMenu`.
* `visual-screens.qa`: `shot intro` (dt = 0) + `tick 210` → `shot intro-logo`
  (the Interplay logo); the references `golden/intro.png`,
  `golden/intro-logo.png`, `qa_golden_check` — 0 drift (14 frames).
* `cargo test -p max_app --test cargo_render` — the icons of all 11 turret
  types: the turret frame + the `angle_offsets[2]` shift from `D_*`.

---

## 15. The visible movement, the building anchor and the power frames — **done** (2026-11-17)

Four regressions from the manual game: the units "did not move" visually, the
generator overlapped the mine, the powered generator and mine had no power
frame. The oracle — the C++ port (unchanged).

### 15.1 Why the movement was not visible

* The `max_core` simulation still does **one cell per tick** (`unit_order::
  unit_move` — the documented divergence from the pixel `UnitInfo::Move`). In
  the interactive local loop the tick goes **every frame** (`local_update` →
  `state.tick`), i.e. up to 60 cells/s.
* The old `App::update_visual_units` pulled the position to the simulation one
  at most at 12 cells/s and at a > 2.5-cell divergence did an instant snap to
  the target. The simulation outran the drawing by a cell per frame, so the
  sprite stayed in place and then shifted by a jump: the movement was
  invisible.
* In C++ the speed is set by `Paths_CalculateStep` (`max_velocity = 8` px/tick)
  and the ~30 Hz tick (`TickTimer`): 8 × 30 / 64 ≈ **3.75 cells/s**; one cell
  takes ~8 ticks, not one.

The fix (`max_app/src/lib.rs`): instead of the pulling the frame leads the
**actual route queue**. `update_visual_units` remembers the last simulation
cell (`visual_goals`), on its change appends the passed cells to
`visual_paths` and walks them at `VISUAL_CELLS_PER_SECOND` = 4 cells/s with a
constant `dt` budget. A jump > `VISUAL_TELEPORT_CELLS` (6) — a teleport/sync:
an instant snap. `dt = 0` (headless/QA) — the snapshot exactly by `grid` and
the queue reset, so the golden frames are deterministic, and
`snapshot_bytes`/CRC do not change. The visual state still does not enter the
simulation.

`local_update` moves the visuals both in the `Advancing` phase and with the
turn-transition window open (the simulation stands, the route plays out); on
pause — it stands.

### 15.2 The generator and the mine

The `deploy.rs` layout **matches C++**: `GameManager_GetStartPositionMiningStation`
→ the mine, then `GameManager_GetStartingPositionPowerGenerator`
(`point.x -= 1; point.y += 2`, the first available candidate to the north). On
the `move-input` starting map this is the mine `(22,22)` and the generator
`(21,23)` — **different cells**; `SMLSLAB` stands on the generator's cell,
`LRGSLAB` — on the mine's cell (as `DeployUnit`). The `spawn_unit`/RNG order did
not change, the layout's `snapshot_bytes` is the same.

The overlap was a **drawing error**: C++ `UnitInfo::SetPosition`
(`unitinfo.cpp:1301`) for `flags & BUILDING` shifts `x/y` by
`GFX_MAP_TILE_SIZE / 2 - 1 = +31` px from the cell center — a 2×2 building
(`MININGST`, `LRGSLAB`) draws in its own 2×2 rectangle. Rust drew everything
from the cell center, so the 116×108 mine sprite shifted half a cell up-left
and overlapped the generator's cell. Now the anchor is
`render::unit_anchor_world` (+31 for `BUILDING`), as `unit.x/y` in C++; the mine
and generator sprites no longer intersect (a regression test).

### 15.3 The powered building frames (generator/mine)

The oracle `UnitsManager_ProcessOrderPowerOn` (`units_manager.cpp:2945`) and
`UnitInfo::PowerDown` (`unitinfo.cpp:5123`):

* at `ORDER_POWER_ON` — `DrawSpriteFrame(image_base + 1)`;
* at the power off — `DrawSpriteFrame(image_base)`;
* for the mine `UnitInfo::UnitInfo` (`unitinfo.cpp:281`) sets
  `image_base = (team_clan - 1) * sizeof(uint16_t)` — 8 clan frame pairs (in
  `MININGST` 24 frames: 16 "clan × off/on" + 8 connectors), in `POWGEN` 6
  frames: 0/1 — off/on, 2…5 — the connectors.

There is **no** per-frame time animation for the **mines and plants** in C++:
`UnitInfo::Animate` adds only the draw bounds, `ProcessOrderPowerOn` calls
`DrawSpriteFrame` once. So the powered generator/mine "animation" is the
**second state frame** (the power indicator), which Rust did not select before.
`render::unit_frame_index` now: `image_base + angle`, and at `orders ==
PowerOn` — `+1`; `render::image_base_for` takes the mine's clan variant
(conservatively: `Random`/a zero base → clan 1). The simulation itself does not
change — `image_base` stays a save field, the frame choice is render-only.

Meanwhile **`RADAR`** (the only building with the `ANIMATED` flag) does have a
per-frame animation in C++: `UnitsManager_ProcessOrderSentry` does
`image_index + 1` every tick and after the last frame returns to `image_base`
(16 frames from `D_RADAR`). It was ported in §25 together with the interim full
frame cycle of the working mines/plants; `dt = 0` still gives the static C++
frame.

### 15.4 Evidence

* `tests/app.rs::movement_is_visible_between_frames_and_finishes_on_the_target_cell`
  — after a tick two frames with `dt = 1/60` differ in both the visual position
  and the frame pixels; at the route end the position equals the target cell;
  `snapshot_bytes` does not change between the frames.
* `tests/local_sp.rs::local_update_with_real_dt_animates_move_orders` — the same
  path through the interactive `local_update(dt)`: the route passes the
  intermediate positions and ends at the target.
* `tests/move_input.rs::generator_and_mining_station_are_on_different_cells_without_sprite_overlap`
  — the cells differ, the mine anchor `+31` (`unit.x` in C++), the sprites do
  not intersect, both powered buildings have the `image_base + 1` frame.
* `max_core::deploy::tests::power_generator_starts_next_to_the_mining_station_but_not_on_it`
  — the generator/slab coordinates exactly per C++.
* `tests/building_frames.rs` (8) — `POWGEN`: on/off = frames 1/0, the pixels
  differ; `MININGST`: clan 7 → the base 12, on = 13; `Random` → clan 1; a
  working mine flips the full C++ frame block, a powered-off one is static; a
  plant with a queue flips, without — no; `RADAR` cycles the 16 `D_RADAR`
  frames (see §25).
* QA: `move-input.qa` PASS; re-shot `golden/move-input/*`,
  `golden/visual-screens/{game,portrait}.png`,
  `golden/upgrade/upgrade-done.png`, `golden/research/research-done.png`,
  `golden/research-help/{help-game,help-game-keys,help-research,research-menu,
  research-plan}.png` — `qa_golden_check` **0 drift**. The other frames
  (menus/cargo/load) did not change.

---

## 16. The live input/movement diagnostics and the interactive landing — **verified** (2026-11-17)

The breakdown of the "the units do not move" complaint by the **live window**
trace (`MAX_DEBUG_INPUT=1`, the `eprintln` in `main.rs`/`ui.rs`) and the live
run `cicd/scripts/ui-test-move2.ps1` (`SendInput`, the focus check). The
oracle `origins/max-cpp-port` did not change.

### 16.1 "The generator stands on the mine's cell" — this is the slab, not the generator

The trace printed the unit type (`unit_type as u8`), not the id, and in it on
the landing cell stood `17@(22,22)` and `40@(22,22)`. These are **`LRGSLAB`
(0x11) and `MININGST` (0x28)**: C++ `GameManager_ProcessTeamMissionSupplyUnits`
(`game_manager.cpp:4996`) calls `UnitsManager_DeployUnit(LRGSLAB, …,
mining_station_location)`, i.e. the slab must share the cell with the mine. The
`POWGEN` generator (`2`) stands separately:
`GameManager_GetStartingPositionPowerGenerator` (`game_manager.cpp:1833`) —
`point.x -= 1; point.y += 2`, then the first available candidate to the north.

The live values (matching `deploy.rs`/C++):

| Run | the `MININGST` mine | the `LRGSLAB` slab | the `POWGEN` generator | Surveyor |
|---|---|---|---|---|
| `move-input` (QA/live, the default point) | `40@(22,22)` | `17@(22,22)` | `2@(21,23)` | `57@(23,21)` |
| the manual match from the previous session | `40@(72,40)` | `17@(72,40)` | `2@(71,41)` | `57@(73,39)` |

So "two units on the landing cell" is the mine + its slab (the C++ norm); the
regression test now also checks the cell composition, not only the `assert_ne!`
of the generator and mine cells.

### 16.2 The interactive landing flow

`App::new_game_on_surface` builds `TeamDeployment` from the landing phase
(`start_positions` → `new_game_config`) and calls
`deploy_starting_units_with`. In C++ the landing point before the landing goes
through `GameManager_PopulateMapWithResources` (`game_manager.cpp:4747`):
`FindValidStartingPosition` + `Optimize` of the materials/fuel — for **every**
playing team, including the human. Earlier Rust synchronized the final position
only for the AI-added points; now — for all `TeamDeployment`s. In the regular
flow the `LandingScreen` point is already valid
(`GameManager_IsValidStartingPosition`), so the layout and the goldens did not
change, but the flow no longer diverges from C++ at any future `Optimize` fix.

### 16.3 "RMB does not get through": the message did not confirm

The path `SDL MouseButtonDown(Right) → WindowInput::MouseRightClick →
InputEvent::RightClick → handle_session_input → session_chrome_right_click →
session_map_right_click` is correct. In the live run the event was there
(`[in] screen=InSession event=RightClick(532,178)`), but the previous scenario
confirmed the landing **by a map click** (`468,178`), not `Enter`: the point
ended up at `(72,40)`, the camera centered there, and the pixels computed from
`(22,22)` hit the mine/engineer. RMB on an own unit is **cancel** (`Cancelled`),
so the order never appeared.

What was added/fixed:

* `MAX_DEBUG_INPUT` now prints the real ticks: the local loop (`local_update`)
  increments `App::ticks`, as `App::tick`; earlier the trace always showed
  `tick 0` and could not confirm the movement.
* `[tick N]` contains `turn`, `phase`, `sel`, `preview=N` and for every unit
  `type@(grid)v(visual)`; `[rclick]` — `map/grid/viewport_origin/selected` and
  the result (`move` with `steps`, `cancel`, `cannot-move`, `no-path`, …).
  Without `MAX_DEBUG_INPUT` no output appears.
* `session_map_right_click` did not change the behavior: diagnostics only.

### 16.4 The live `ui-test-move2.ps1` run (SendInput)

The scenario: the menu → Options/Planet/Players → the `Done` mobilization → the
**`Enter`** landing (as `key ENTER` in `move-input.qa`) → LMB on the Surveyor →
RMB on a cell 2 cells away → End Turn → LMB on the target cell. Before every
click `GetForegroundWindow() == hwnd` is checked; the buttons — `SendInput`
(`MOUSEEVENTF_LEFTDOWN/UP`, `RIGHTDOWN/UP`).

The practical notes (accounted in the script):

* The `INPUT` union starts at the offset **8** (the `ULONG_PTR` alignment), not
  4: at `FieldOffset(4)` `SendInput` returns 2/`ERROR_SUCCESS`, but SDL3 receives
  not a single `MouseButton` (the type/flags land in the wrong place). At
  `FieldOffset(8)` (or `type, pad, MOUSEINPUT`) the clicks get through.
* The child process trace cannot be read with `File.ReadAllText` (the file is
  locked by the redirect); a `FileStream` with `FileShare.ReadWrite` is needed.
* `^\[tick` in `-match` does not work without `RegexOptions.Multiline`; use
  `(?m)^\[tick` in the wait.

The last run result (`build/ui-test-move2/`):

```
A: mining=40@(22,22)  generator=2@(21,23)  large-slab=17@(22,22)  surveyor=57@(23,21)
A: units at mining cell: 17,40
B: [in] … RightClick; [rclick] result=move selected=7 steps=2 to=(25,21)
B: green preview pixels in map area: 152
C: 57@(23,21) -> (25,21); vis 23,21 -> 23.8,21 -> 24.7,21 -> 25,21
PASS (the trace build/ui-test-move2/trace.log, the frames 01…11)
```

### 16.5 Evidence

* `tests/move_input.rs::interactive_landing_keeps_the_generator_off_the_mining_station_cell`
  — `PreGameFlow::commit_landing` → `start_positions` → `TeamDeployment` →
  `deploy_starting_units_with`: the mine `(20,20)`, the generator `(19,21)`, the
  slabs at their buildings; on the mine's cell exactly `{MININGST, LRGSLAB}`
  (without `POWGEN`).
* `tests/move_input.rs::rmb_then_end_turn_moves_the_unit_through_the_path_in_the_local_loop`
  — the real `handle_session_input` LMB/RMB in a local match
  (`start_local_game`), the green preview in the chrome frame, `local_update(dt)`
  passes the intermediate positions and ends at the target, the End Turn with
  the `END_TURN_BUTTON` button does not lose the order, after the AI turn —
  `grid`/`vis` at the target and a re-selection by the click.
* `cicd/scripts/ui-test-move2.ps1` — the live run with `SendInput`; PASS.
* QA: `move-input.qa` PASS; `golden/move-input/*` — 0 drift (the layout did not
  change, only the diagnostics and the landing point sync did).

## 17. The per-type statistics rows — **done** (2026-11-17)

The complaint: the mine's statistics panel (`WINDOW_STAT_WINDOW` (10,173)
153×48, the rows `WINDOW_STAT_ROW_1..4`) showed `Speed` — nonsense for a
stationary building. In Rust the panel always drew the fixed
`Hits/Ammo/Speed/Shots` from `UnitInfo`; the oracle `origins/max-cpp-port` did not
change.

### 17.1 How it works in C++ (`game_manager.cpp`)

`GameManager_UpdateInfoDisplay` (`game_manager.cpp:7667`) does **not** switch
by the unit class — the rows are selected by the `UnitInfo::base_values`
attributes, and `GameManager_DrawInfoDisplayRow` (`:7370`) draws a row only at
`base_value && factor`. So the mine has `ATTRIB_SPEED == 0` — the `Speed` row
is absent (the window background stays), not "0/0".

The base rows (`:7682-7731`):

| Row | Condition | Value | Base | factor |
|---|---|---|---|---|
| 1 | always | `unit->hits` | `ATTRIB_HITS` | 4 |
| 2 | `ATTRIB_ATTACK != 0` | `unit->ammo` | `ATTRIB_AMMO` (a foreign one — 0) | 1 |
| 2 | otherwise | `unit->storage` | `ATTRIB_STORAGE` (a foreign one — factor 0) | 1/2/3, for `RAW/FUEL/GOLD` — 10 |
| 3 | — | `unit->speed` | `ATTRIB_SPEED` | 1 |
| 4 | — | `unit->shots` | `min(ATTRIB_ROUNDS, ATTRIB_AMMO)` | 1 |

Then the overlays (the own team only):

* `DrawInfoDisplayType2` (`:7437`, at `ATTRIB_STORAGE == 0`): `Usage`/`Power`
  (row 2), `Total`/`Usage` by the complex's consumption and output (rows 3/4);
* `DrawInfoDisplayType3` (`:7581`, `GREENHSE`): `points` + the match `Total`
  points;
* `DrawInfoDisplayType1` (`:7509`, otherwise): `Usage`/`Teams` of the workers +
  `Total`/`Usage` by the complex;
* the complex stock (`:7744`: own, `STATIONARY`, `RAW/FUEL/GOLD`, storage > 0):
  `Total` (the `storage` sum / the `ATTRIB_STORAGE` sum of the complex's
  buildings) over row 3.

The value color (`:7388-7407`): red `≤ base/4`, yellow `≤ base/2`, green
otherwise (kept in [`StatRow::color`]); the labels — `language.json` (`c02c`
Hits, `5027` Ammo, `1274` Cargo, `c372` Speed, `2bce` Shots, `8d59/3aea/81c5/
160c` Usage, `848e` Power, `1e1a` Teams, `d28b/c9b3/d4ca/7be8/5f25` Total,
`c54a` points).
The port's deliberate limitations: the debug `GameManager_MaxSpy` (showing the
foreign units' panel) is not ported — the overlays draw only at
`unit.team == player_team`; in the `Type1/Type2` loops C++ temporarily counts
the production of an `ORDER_UPGRADE` unit by the previous order
(`SetOrder(prior)`/`SetPriorOrder`), here the same is done on a unit clone
without the state mutation.

### 17.2 What the panel shows by classes (the `panels::rows_for` port)

| Class (examples) | Row 1 | Row 2 | Row 3 | Row 4 |
|---|---|---|---|---|
| Mobile ground/sea with an attack (`TANK`, `SCOUT`, `INFANTRY`, `ARTILLRY`) | Hits | **Ammo** | **Speed** | **Shots** |
| Mobile without an attack (`SURVEYOR`, `SCANNER`, `MASTER`) | Hits | — (storage 0) | Speed | — |
| Builders/transports (`CONSTRCT`, `ENGINEER`, `BULLDOZR`, `SPLYTRCK`, `CARGOSHP`) | Hits | **Cargo** | Speed | — |
| Air (`FIGHTER`, `BOMBER`, `AWAC`; `AIRTRANS` with the 3 cargo) | Hits | — / **Cargo** | Speed | Shots / — |
| Turrets (`GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`) | Hits | **Ammo** | — (speed 0) | **Shots** |
| Mines (`LANDMINE`, `SEAMINE`) | Hits | — (ammo 0) | — | — |
| The mine, warehouses (`MININGST`, `ADUMP`, `FDUMP`, `GOLDSM`) | Hits | **Cargo** (`ATTRIB_STORAGE`) | **Total** (the complex stock) | — |
| Barracks/docks (`BARRACKS`, `DEPOT`, `HANGAR`, `DOCK`) | Hits | **Cargo** (they store units) | — | — |
| The "worker" plants (`TRAINHAL`, `RESEARCH`; `Type1`) | Hits | **Usage** (workers) | **Total** (workers) | — |
| The "energy" plants (`LIGHT/HEAVYPLT`, `AIRPLT`, `SHIPYARD`; `Type2`) | Hits | **Usage** (energy) | **Total** (consumption) | — |
| Power stations (`POWERSTN`, `POWGEN`) | Hits | **Power** (output) | **Total** (output) | **Usage** (consumption) |
| Energy consumers (`COMMTWR`) | Hits | **Usage** (energy) | **Total** (consumption) | — |
| The housing block (`HABITAT`) | Hits | **Teams** (workers) | **Total** (workers) | — |
| The player greenhouse (`GREENHSE`) | Hits | **points** | **Total** (the match points) | — |
| A foreign unit (any) | Hits | — (`Ammo` with the base 0 / `Cargo` with the factor 0) | Speed (if > 0) | Shots (if > 0) |

"—" — the row is not drawn (a zero base/`factor`), as in C++. The mine's row 3
is the complex stock `Total`, so the building has no `Speed`.

### 17.3 The code and tests

* `max_app::panels::rows_for` + `StatRow`/`StatLabel`
  (`crates/max_app/src/panels.rs`) — the public row-selection port; `draw_stats`
  draws only `Some(..)`, `StatRow::color` — the C++ thresholds.
* 10 `panels::tests` unit tests (mine/tank/turret/scout/plant/power station/
  housing block/foreign unit/colors + "Speed only at `ATTRIB_SPEED > 0`" over
  all 93 types), 2 frame tests `tests/stat_panel.rs` (a mine: 3 rows, a tank:
  4; a plant: `Usage`/`Total`), the regressions in `hud` (the bottom panel
  without Speed) and `mobilize` (`CargoMenu`: `UnitStats_DrawStats` does not
  draw Speed for buildings).
* QA: `visual-screens.qa` and `move-input.qa` — the new `mine-selected` frame
  (Hits 56/56, Cargo 0/25, Total 0/25, row 4 empty), `portrait` (Surveyor:
  Hits 16/16, Speed 7/7, the empty rows 2/4) — golden updated;
  `production.qa`/`cargo-full.qa` did not change (BuildMenu/CargoMenu close the
  panel/are already conditional).

---

## 18. The selected unit's command menu — **done** (2026-11-17)

The `UNTBTN_U`/`UNTBTN_D` popup over the map: C++
`GameManager_InitPopupButtons`/`DeinitPopupButtons`/`ProcessPopupMenuInput`
(`game_manager.cpp:3568/3664/2607`) + `UnitsManager_Popup_Init*`
(`units_manager.cpp:543-1352`) + the `UnitInfo::Init` table
(`unitinfo.cpp:454-582`). The code — `max_app::unitmenu`, the input — `ui.rs`
(`session_map_left_click`, `session_unit_menu_input`), the drawing —
`render::draw_unit_menu`.

### 18.1 The open trigger (exact, from C++)

The menu opens by **a repeated click on the already selected own unit**
(`GameManager_ClickUnit`: `unit1 == unit2` → `InitPopupButtons`). The first
click only selects. The right button does not open the menu (on the selected —
the `UnitStats_Menu` statistics, on another — the selection). The
`InitPopupButtons` conditions: the order is not `ORDER_DISABLE`, the unit is in
the map's visible part, for `MOBILE_LAND_UNIT` the state is not
`ORDER_STATE_UNIT_READY`, and `popup->init` registered ≥ 1 item. The opening
closes the selection preview and redraws the portrait/statistics
(`GameManager_MenuUnitSelect` — in the port the panel follows the selection
anyway).

The closing — everything that calls `DeinitPopupButtons` in C++: `Esc`
(`game_manager.cpp:5469`), a repeated unit click (`GameManager_ClickUnit`), a
click outside the menu, the right button on the map, the turn change
(`GameManager_UpdateGuiControl` → `hud.clear_interaction` + `close_unit_menu`).

**The deliberate divergence:** C++ opens the popup already at the *selection*
of a stationary unit (`GameManager_UnitSelect` → `InitPopupButtons`). In the
port the menu opens only by the repeated click — otherwise the existing golden
frames would change (`mine-selected` in `move-input.qa`/`visual-screens.qa`),
where a building is selected without the popup.

**QoL double click (owner decision 2026-12-11):** a **real** double click — two
left presses at the same place no more than 500 ms apart
(`SDL_HINT_MOUSE_DOUBLE_CLICK_TIME`, `SDL_MouseButtonEvent.clicks >= 2`, or the
window layer's fallback detector) — on a builder/factory, a repair shop or a mine
opens the screen of the oracle's first command item directly — `BuildMenu`,
`RepairShopMenu`, `AllocMenu` (`App::open_double_click_menu`,
`unitmenu::direct_screen`, the per-type item tables at `units_manager.cpp:816-1058`).
A plain repeated click (a second press after the 500 ms window) keeps the oracle's
command menu, so a click a second later no longer opens the direct screen. A unit
without such an item, or a state where the oracle would register
`stop`/`start`/`Launch` instead (a building builder, a powered-off shop/mine, a
`UNIT_READY` factory), keeps the command menu. The popup items remain reachable
with the menu closed through the global hotkeys
(`GameManager_ProcessPopupMenuInput`, `game_manager.cpp:2661-2692`), and the QA
`unit-menu open` command now calls `App::open_unit_menu` directly.

### 18.2 The layout (by the C++ code)

| Element | C++ | Value |
|---|---|---|
| the button picture | `UNTBTN_U`/`UNTBTN_D` | 42×21 (`MAX.RES`) |
| the window width | `image->width + 6` | 48 |
| the window height | `height * count + (count + 1) * 3` | `21n + 3(n+1)` |
| the left edge | `ulx = (unit->x + 32)` | the unit cell's right edge |
| the top | `uly = unit->y - height/2` | the cell center by Y |
| the right-edge shift | `ulx -= width + Gfx_ZoomLevel` | by the menu width + one cell |
| the button step | `uly += image->height + 3` | 24 px |
| the caption | `SetCaption(caption, -1, 2)` | `GNW_TEXT_FONT_2`, `COLOR_GREEN` (0x02), centered |
| the pressed item | `state[i]` → `image_up = UNTBTN_D` | `sentry` at `ORDER_SENTRY`, `repair`/`reload` in the cursor mode, `Auto`, `Manual`, the mines (`laying_state`) |

The window background is not painted: in C++ the popup draws right over the map
(the `WINDOW_POPUP_BUTTONS` window limits only the redraw area), the buttons —
42×21 pictures over the map. The caption is the same as in the original (en-US
from `language.json`: `_(b0b9)` Manual, `_(886b)` x-fer, `_(e08d)` enter,
`_(6c45)` stop, `_(7fef)` upgrade, `_(97a2)` Upg. All, `_(0cf6)`/`_(524e)`
sentry, `_(2b7d)` Done, `_(7e56)` remove, `_(0286)` Auto, `_(e183)` attack,
`_(9d39)` reload, `_(81df)` place, `_(a1a1)` repair, `_(b3ef)`/`_(7b6d)` Build,
`_(cced)` start, `_(7a07)`/`_(3f13)`/… stop, `_(2e00)` resrch, `_(1da0)` buy upg,
`_(33b7)` allocate, `_(200c)` activate, `_(8452)` load, `_(6d6a)` disable,
`_(a0fd)` steal).

The item order — `UnitsManager_RegisterButton`: a stable insert by the ascending
position character, `'0'` → `':'` (so "remove"/"place" are last); at equal
positions the registration order is kept (`'5'`: enter, then upgrade).

### 18.3 The item composition by type (the `UnitInfo::Init` table)

| Type (examples) | Items (besides the common ones) |
|---|---|
| tank, turrets, infantry, ships, aircraft (`TANK`, `GUNTURRT`, `INFANTRY`, …) | `attack`, `sentry`, `Done` |
| builders (`CONSTRCT`, `ENGINEER`) | `Build` (or `stop`, if `ORDER_BUILD` is in progress) |
| plants (`LIGHTPLT`, `LANDPLT`, `AIRPLT`, `SHIPYARD`, `TRAINHAL`) | `Build`, `start` (at `ORDER_HALT_BUILDING`) / `stop` |
| `SURVEYOR` | `Auto` |
| `SPLYTRCK`, `CARGOSHP` | `reload` |
| `MINELAYR`, `SEAMNLYR` | `place`, `remove` (mines) |
| `REPAIR` | `repair` |
| `CLNTRANS`, `SEATRANS`, `AIRTRANS`, `BARRACKS`, `DEPOT`, `HANGAR`, `DOCK` | `activate`, `load` |
| `MININGST` | `allocate`+`stop` (or `start` at the power off) |
| `POWERSTN`, `POWGEN` | `start`/`stop` (power) |
| `RESEARCH` | `resrch`+`stop` (or `start`) |
| `GOLDSM`, `COMMTWR` | `start`/`stop` + `buy upg` |
| `GREENHSE` | `start`/`stop` |
| `RECCENTR` | `start` (at `ORDER_POWER_OFF`) |
| `BULLDOZR` | `remove`/`stop` (clearing) |
| `MASTER` | (no `start` item: the master's site is not checked) |
| `ADUMP`, `FDUMP`, `FUELTRCK` | — |
| `COMMANDO` | `disable`, `steal`, `attack` |

The common ones (`UnitsManager_Popup_InitCommons`): `Manual` (simultaneous
moves only, ammo > 0, not an infiltrator), `x-fer` (the `RAW..GOLD` cargo, not
`CLEAR`/`BUILD`), `enter` (mobiles), `stop` (has a route), `upgrade`+`Upg. All`
(`STATIONARY` + something to improve: the `base_values` comparison against
`TeamUnits::current_values`), `sentry` (the `SENTRY_UNIT` flag, not an
infiltrator), `Done` (`SENTRY_UNIT`), `remove` (`STATIONARY`).

### 18.4 What each item does: implemented / disabled

| Item | C++ | Port |
|---|---|---|
| `Build` | `BuildMenu_Menu(unit)` | **implemented**: `App::open_build_menu` |
| power `start`/`stop` | `ORDER_POWER_ON`/`ORDER_POWER_OFF` (P1) | **implemented**: `hud::build_power_order` |
| `buy upg` | `UpgradeMenu(team, complex)` | **implemented**: `App::open_upgrade_menu` |
| `resrch` | `ResearchMenu_Menu(unit)` | **implemented**: `App::open_research_menu` |
| `sentry` | `ORDER_SENTRY` → otherwise `ORDER_AWAIT` (P1) | **implemented**: the 08 P1 packet |
| `stop` | `ORDER_AWAIT` + `ORDER_STATE_CLEAR_PATH` (P3) | **implemented** |
| `upgrade` | `SetParent(self)` + `ORDER_UPGRADE`/`INIT` (P2) | **implemented** (the core processor — TODO P3, as `UnitInfo::UpgradeInt` in the C++ port) |
| the `place`/`remove` mines | `ORDER_LAY_MINE` + `PLACING_MINES`/`REMOVING_MINES` (P1) | **implemented** |
| `enter` | `enter_mode` + `ORDER_MOVE_TO_UNIT` (P3) | **implemented** (the mode in `HudState.enter_mode`, reset after the click, as C++) |
| `repair` | the `cursor = 4` cursor, a click on an own one → `ORDER_REPAIR` (P2) with the parent | **implemented** (needs `storage`, the target not `ORDER_DISABLE`) |
| `reload` | the `cursor = 6` cursor, a click → `ORDER_RELOAD` (P2) | **implemented** |
| `Auto` | the `auto_survey` toggle (+ `Ai_EnableAutoSurvey`) | **implemented** (the `UnitInfo::auto_survey` field, as C++, locally) |
| `Manual` | the `disabled_reaction_fire` toggle | **implemented** (goes into the P1 `disabled_reaction_fire` field; in C++ the setting exists only in simultaneous moves — the port interface offers no such mode, so the item practically does not appear) |
| `Done` | `UnitsManager_PerformAction` | **implemented in the stack scope**: `Await`+`STATIONARY` → `ORDER_STATE_READY_TO_EXECUTE_ORDER`, the selection removal (`auto_select`); the turn confirmation is absent — the port's stack orders execute right away |
| `x-fer` | the `cursor = 3` cursor → `GameManager_TransferCargo` → `TransferMenu_Menu` + `ORDER_TRANSFER` (P3) | **implemented**: `App::open_transfer_menu` → `max_app::transfermenu` (the `XFERPIC` window), `GameManager_GetUnitWithCargoType`, `ProcessOrderTransfer`/`ProcessTransfer` in the core; see §29 |
| `attack` | the `targeting_mode` toggle | **done (B1, §33)**: aiming, `CURSOR_ENEMY`, the cell fire (`ORDER_FIRE`) |
| `load` | the `cursor = 7` cursor → `ORDER_LAND`/`MOVE_TO_UNIT` | **done (B1, §33)**: `ORDER_MOVE_TO_UNIT` receives the **passenger** (08/P3, `parent` = the transport), `ORDER_LAND`/`INIT` — at the cell match (08/P1, `Remote_Init`, `remote.cpp:661-724`); the transport's parent sets locally (`GameManager_Unit->SetParent`, `game_manager.cpp:6830`) — the P1 body has no parent field |
| `activate` | `RepairShopMenu_Menu` (the slot screen is not ported) | **done (§50)**: the `CLNTRANS`/`SEATRANS`/`AIRTRANS` transports — `RepairShopMenu::Activate` without the screen: `AIRTRANS` → `ORDER_UNLOAD` on its own cell; `CLNTRANS`/`SEATRANS` → the passenger choice + a disembark cell click (`CURSOR_ACTIVATE` → `ORDER_ACTIVATE`), `UnitsManager_ActivateUnit` places the unit at the given cell. For the buildings (`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`) the item stayed disabled |
| `allocate` | `AllocMenu_Menu` (the `ALLOCFRM` window) | **implemented**: `App::open_alloc_menu` → `max_app::allocmenu` (see §20) |
| plant `start` | `UnitInfo::BuildOrder` | **implemented**: P4 `ORDER_BUILD`/`INIT` (the queue and `build_time` travel in the P4 tail), see §21 |
| build `stop` | `GameManager_SelectBuildSite` (`game_manager.cpp:3529`) | **implemented**: P4 `ORDER_BUILD`/`BUILD_CANCEL` → `CancelBuilding` (a mobile builder — `AWAIT` and a clean queue; a plant — `HaltBuilding`), see §21 |
| the bulldozer (the clearing `stop`) | `GameManager_SelectBuildSite`, `Access_GetRemovableRubble` | **done (B1, §33)**: `ORDER_CLEAR` with the parent and the `build_time` 4/1 |
| the building `remove` | `UnitsManager_SelfDestructMenu` (the Arm/Cancel dialog) | **done (B1, §33)**: `SELFDSTR`/`SLFDOPN1..6`/`SLFDOK` → `ORDER_EXPLODE` |
| `Upg. All` | `UnitsManager_Popup_OnClick_UpgradeAll` (complexes/materials) | **done (B1, §33)**: the complex materials, P2 `ORDER_UPGRADE`/`EXECUTING_ORDER` |
| `disable`/`steal` | the infiltrator's cursors 8/9 | **done (B1, §33)**: `ORDER_AWAIT_DISABLE/STEAL_UNIT` + `stealth_dice_roll` |
| the master builder `start` | `FindValidPowerGeneratorPosition` | **disabled** (the item is not registered, as at `is_placeable == false`) |

A disabled item **stays in the list** (as a C++ button without a handler),
draws gray (`0xA2`) and does not fire; the reason — in `UnitMenuItem::note` and
in the HUD log on an activation attempt (the QA command).

### 18.5 Input

* the mouse: a click on the item button; a click outside the menu/right click —
  close;
* the keyboard: `toupper(the position character)` or `toupper(the caption's
  first letter)` — `GameManager_ProcessPopupMenuInput`; **the arrows and
  `Enter` do not work in the C++ popup** (no selection/highlight), so here they
  are also ignored without a reaction;
* `Esc` — close (not leaving the match);
* while the menu is open — modal: the map, the panels and the chat get no
  input.

### 18.6 The code, tests, QA

* `max_app::unitmenu` — `ItemId`/`UnitMenuItem`/`UnitMenu`, `items_for` (a port
  of `InitCommons` + `Init*` + the `UnitsManager_RegisterButton` sorting),
  `direct_screen` (the QoL double-click target by type), `layout`/`button_rect`/
  `item_at`/`key`/`menu_event`/`draw`, the `p1_order`/`p2_order`/`p3_order`
  orders, `cursor_mode_click`/`enter_mode_click`.
* `Assets::unit_menu` loads `UNTBTN_U`/`UNTBTN_D`; the absence — a warning in
  the asset report (the menu does not draw).
* Unit tests (`unitmenu::tests`): the item order/composition for a tank, a
  builder, a transport; `stop` only with a route; the pressed `sentry`; the
  layout geometry and the button step; the hotkeys; a disabled item does not
  fire; the `p1`/`p2`/`p3` orders and their application; the `repair`/`enter`
  clicks; a plant with a ready unit does not open the menu; the QoL
  `direct_screen` type table and its state gates.
* Frame tests (`tests/unit_menu.rs`, `tests/unit_menu/double_click.rs`): the
  repeated click opens the menu for a unit without a direct screen; the
  per-type items; `Esc` closes (and does not leave the match), the modality
  (a click on another unit closes the menu and does not change the selection),
  a click on the `sentry` item gives `ORDER_SENTRY`, a hotkey removes it,
  `Build` opens `BuildMenu`, a disabled item does not fire, the menu visibly
  changes the frame, the order processor levels (`P1/P2/P3`), the cursor
  `repair` and `enter`; a real double click (two presses within 500 ms) opens
  `BuildMenu` for the builders and factories, `RepairShopMenu` for the
  containers/transports and `AllocMenu` for a mine, and keeps the command menu
  when no direct screen applies; a second press after the 500 ms window keeps the
  command menu instead of the direct screen. The timing rule itself is unit-tested
  in `max_render::sdl_window` (`is_double_click`: 500 ms accepted, 501/600 ms
  rejected, the position radius and the SDL click counter).
* QA `qa/scripts/unit-menu.qa`: buying a tank and a builder in the
  mobilization → the landing → `select type Tank` → `unit-menu open` (the menu
  API, `App::open_unit_menu`) → the item checks → `unit-menu item sentry`
  (`assert unit-order=sentry`) → the re-open (the pressed item) → `key 8`
  (remove) → `Esc` → the modality → the builder menu → `Build` opens
  `BuildMenu`. The frames `unit-menu-tank-selected`, `unit-menu-tank`,
  `unit-menu-sentry-on`, `unit-menu-builder` — golden
  `qa/golden/unit-menu` (0 drift).

## 19. The unit angle along the movement — **done** (2026-11-17)

The symptom: a mobile unit's sprite could look 45° (or 90°) away from its
driving direction. The cause was not the sprite frame, but two places: (1) the
angle at the turn cell started changing later than in C++; (2) the visual frame
queue lags the simulation, and the frame read the **simulation** angle — by the
moment the sprite was still driving the old segment, the simulation had already
turned to the next cell.

### 19.1 How it works in C++ (the oracle)

| Step | Code | What it does |
|---|---|---|
| the direction table | `path.hpp:51` `DIRECTION_OFFSETS` | N, NE, E, SE, S, SW, W, NW = `(0,-1) (1,-1) (1,0) (1,1) (0,1) (-1,1) (-1,0) (-1,-1)` — the angle indices 0..7 |
| `(dx,dy) → angle` | `Paths_GetAngle` (`paths.cpp:219`) | 8 directions by the `x`/`y` signs; the diagonals — when both are non-zero |
| the turn | `Paths_UpdateAngle` (`paths.cpp:258`) | compares with the current one, picks the short side (`delta_a >= delta_b` → −1), makes **exactly one 45° step** and returns `true` |
| before the step | `GroundPath::Execute` (`groundpath.cpp:236/260`) | the angle = the current `PathStep` direction; if `Paths_UpdateAngle` returned `true` — the movement does **not start** this tick (the unit turns in place) |
| at the cell completion | `UnitInfo::Move` (`unitinfo.cpp:1835`) → `GroundPath::UpdateUnitAngle` (`groundpath.cpp:430`) | after `moved == GFX_MAP_TILE_SIZE`: if there is a next step, `Paths_UpdateAngle` to its direction — one 45° step starts **at the cell border** |
| the movement | `UnitInfo::Move` (`unitinfo.cpp:1781`) | `step_x/y = DIRECTION_OFFSETS[angle]` — the unit moves only in its angle's direction |
| the turret | `UnitInfo::UpdateAngle` (`unitinfo.cpp:1161`) | at a body turn by `image_diff` on `TURRET_SPRITE` the turret turns by the same step: `turret_angle = (turret_angle + image_diff) & 7` |
| the frame | `RenderWithConnectors` (`unitinfo.cpp:4838`) | the body `image_base + angle`; the turret `turret_image_base + turret_angle` with the `angle_offsets[angle]` shift |

An example on 8 cells: the unit faces north (0), the route east (2):
`0 → 1 → 2`, then the step; after the stop the angle stays 2 (the last
direction). On an L route (east ×2, then north) after the second eastern cell
the body is already `E → NE`, the next `Execute` finishes `NE → N` and only then
starts the north step.

### 19.2 What was ported

* `max_core::unit_order::paths_update_angle` — `Paths_UpdateAngle` 1:1 plus the
  turret link from `UnitInfo::UpdateAngle` (`TURRET_SPRITE`).
* `max_core::unit_order::ground_path_update_unit_angle` —
  `GroundPath::UpdateUnitAngle` (one step toward the next route step); called
  from `unit_move` after writing off the current `PathStep` — as
  `path->UpdateUnitAngle(this)` in C++.
* `ground_path_execute` already repeated `GroundPath::Execute`: first
  `paths_update_angle`, on a turn — `return false` without movement.
* `max_app::App::visual_angle` + `VisualStep.angle`: the visual queue stores the
  **segment's** direction (from the actual cell offset, `Paths_GetAngle`), not
  reading the simulation angle at the frame moment. While the sprite walks the
  segment, the frame takes its angle; when the queue is empty — the current
  `UnitInfo.angle`.
* `max_app::render::draw_unit_sprites_with_angle` /
  `unit_frame_index_for_angle`: the map draws the body `image_base +
  visual_angle` and the turret with the `angle_offsets[visual_angle]` shift;
  the HUD portrait and the tests — by `unit.angle` (the old calls' behavior is
  kept).
* The determinism: `angle` is part of `GameState::snapshot_bytes` (the state
  CRC), but **not** part of the packet-45 network CRC — exactly as
  `GameManager_GetUnitListChecksum` in C++; the snapshots of two runs match
  byte for byte, the turn side and the step count are deterministic.

### 19.3 Tests and QA

* `max_core::unit_order::tests`: `paths_angle_and_turn_match_cpp`,
  `ground_path_update_unit_angle_matches_cpp`,
  `body_turn_rotates_turret_like_cpp_update_angle`,
  `all_eight_directions_move_facing_the_step` (8 directions: the turn, a step
  only "forward", after the stop — the last direction),
  `turn_at_cell_boundary_precedes_the_next_step` (an L route and the cell
  border), `angle_updates_deterministically_in_snapshot` (2 runs, every tick's
  snapshot matches; an `angle` change changes the snapshot).
* `max_app::tests`: `visual_angle_stays_on_the_segment_being_animated` (while
  the sprite shifts along the axis, `visual_angle` equals the shift direction;
  at the turn the simulation is already `NE`, while the sprite still faces `E`);
  `unit_sprites::explicit_body_angle_selects_the_corresponding_sprite_frame`
  (an explicit angle = the `unit.angle` frame, different angles — different
  frames); `render::tests::frame_index_uses_the_given_body_angle_and_power_on_offset`.
* QA: `move-input.qa` after the east transition checks `assert angle=2` (the new
  driver command `assert angle=N`, 0..7); golden `move-input/*` — **0 drift**
  (the `dt = 0` scenarios do not interpolate the frame, so the references were
  not re-shot).
* Windows UI: `cicd/scripts/ui-test-move2.ps1` (a live window,
  SendInput, the `build/ui-test-move2/*.png` screenshots) — the movement run
  after the `cicd/scripts/build-windows-ui.ps1` build; the headless
  frames — `qa-out/move-input/*`.
* The headless artifact: `max_app --example angle_demo -- qa-out/angle` shoots
  `01-east-with-sim-ne.png` (the simulation is already NE, the sprite still
  moves east and faces E), `02-turn.png` (the in-cell turn) and
  `03-stopped-north.png` (the stop, angle 0); the example itself checks "the
  angle = the shift direction" and exits with code 1 at a mismatch.

## 20. The mine's production allocation (`Allocate`) — **done** (2026-11-18)

The `MININGST` command menu's `allocate` item used to be gray ("`AllocMenu_Menu`
is not ported"). Now it opens the production allocation dialog — a 1:1 port of
`allocmenu.cpp`.

### 20.1 How it works in C++ (the oracle)

| What | Code | Value |
|---|---|---|
| the window | `AllocMenu::AllocMenu` (`allocmenu.cpp:153`) | `ALLOCFRM` 640×480, `Window(ALLOCFRM, GetDialogWindowCenterMode())`; at `dialog_center_mode = 0` this is the `WINDOW_MAIN_MAP` center, and `win_move` (`gnw.c:663`) pins the 640×480 window to `(0,0)` — the dialog occupies the whole screen |
| the title | `_(c771)` | `Allocation Menu`, `Text_TextBox(230, 6, 180, 20)`, `FONT5`, `COLOR_GREEN`, centered |
| the labels | `_(8481)`, `_(1e19)`, `_(5ae6)`, `_(a80f)`, `_(5432)`, `_(04dd)`, `_(dff1)`, `_(e187)`, `_(89a3)` | `Raw`/`Usage`/`Reserve`, `Fuel`/`Usage`/`Reserve`, `Gold`/`Usage`/`Reserve` — 78×19 each at x = 42, `FONT5`, `COLOR_GREEN` |
| the sections | `MENU_CONTROL_DEF(…, 70/190/310, …)` | three sections (raw/fuel/gold), the 37 px bar step |
| the bars | `CargoBar::Draw`/`CargoBarData::Draw` (`:234-359`) | three 240×30 bars per section at (174, y): **production** (the `BARRAW`/`BARFUEL`/`BARGOLD` fill at `production·240/capacity` px + `BARTAPE` at the right at `(capacity − balance)·240/capacity`), **consumption** (`usage`, the `%i (%+i / turn)` caption), **the complex stock** (`complex_materials`, the `%i` caption); the caption — `FONT1`, the `0xFF` color, the `0x00` outline, the backing recolored by `Color_GenerateIntensityTable1(0, 0, 25, 1, 1)` (`Color_RecolorPixels`) |
| the arrows | `LFARO_OF`/`RTARO_OF` 28×29 at (139, y)/(421, y) | `−1`/`+1` unit (the cases `1002`/`1001`, `1005`/`1004`, `1008`/`1007`) |
| a bar click | `AllocMenu::OnClick*Bar` + `GetHorizontalBarClickValue` (`:592`) | `target = (capacity · (mouse_x − 174) + 120) / 240`; `materials = target − production`, clipped by `production.free_capacity`; `< 0` → `ReduceProduction`, `> 0` → `Optimize` |
| the buttons | `MNUBTN5U/D` 48×40 at (465,438) and `MNUBTN6U/D` 109×40 at (514,438) | `?` → `HelpMenu_Menu("ALLOCATE_SETUP")`, `Done` (`GNW_KB_KEY_RETURN`) and `Esc`/`KP_Enter` — close; **there is no `Cancel`** |
| the modality | `GameManager_DisableMainMenu`/`EnableMainMenu` around `AllocMenu::Run` | the map gets no orders |

**Where the value is stored.** Not in `TeamUnits` and not in percents: every
`MININGST` unit has three `uint8_t` counters — `raw_mining`, `fuel_mining`,
`gold_mining` and their sum `total_mining` (the `16`-unit limit), plus the cell
maxima `raw/fuel/gold_mining_max` (`unitinfo.hpp:434-440`). The dialog changes
them **live** (`UpdateRawAllocation`: `production += material;
complex->material += material`), `Done`/`Esc` only close the window. On the
exit `AllocMenu::Run` in the network calls `Remote_SendNetPacket_11`
(`remote.cpp:2195`), which sets `ORDER_NEW_ALLOCATE` on every complex mine
(packet **08**, the **P5** processor — four mining fields) and broadcasts the
complex state.

**The economy.** `Cargo_GetNetProduction(MININGST)` (`cargo.cpp:105-126`) at
`ORDER_POWER_ON`/`ORDER_NEW_ALLOCATE` gives `raw += raw_mining`,
`fuel += fuel_mining`, `gold += gold_mining` (for a computer — `×5/4`/`×6/4` by
the difficulty). `Access_UpdateResourcesTotal` (`access.cpp:912`) sums this over
the complex's buildings into `Complex::{material,fuel,gold,power,workers}`, and
`GameManager_ManageEconomy` (`game_manager.cpp:2058`) calls the recompute every
turn through `TeamUnits::OptimizeComplexes`. So the mine's share = the complex's
per-turn production.

### 20.2 What was ported

* `max_core::alloc` — `AllocMenu_Optimize`/`AllocMenu_ReduceProduction`/
  `AllocMenu::Balance` (the `Allocator` with the `cargo_material_type` mask),
  `Complex::GetCargoMining`/`GetCargoMinable`/`GetCargoInfo`,
  `Cargo_GetInventory`/`Cargo_GetCargoCapacity`, `Access_UpdateResourcesTotal`,
  `Survey_GetResourcesInArea(…, radius 1, limit 16)` (`mining_survey`). The cell
  measurement — as in C++: the sum of 4 cells, the limit **16** (not 255).
* `GameState::manage_economy` — `OptimizeComplexes` in the economy scope:
  `update_complex_resources(team)` → `Access_UpdateResourcesTotal` for every
  complex of the team (earlier there was a TODO here, and `Complex::material`
  stayed zero).
* `GameState::spawn_unit` — `UnitInfo::UnitInfo` (`unitinfo.cpp:316`): a
  building immediately gets **its own** complex (`AttachComplex(CreateComplex(team))`,
  `Complex::Grow`); `destroy_unit` — `DetachComplex` (`Complex::Shrink`, an
  empty complex is removed). Without this the mine had no `unit->GetComplex()`,
  and `allocate` could not open.
* `max_app::allocmenu` — the dialog: the layout/bars/arrows/buttons, the clicks,
  the keys (the Rust extension: `↑/↓` — the section, `←/→`, `−/+`, `H`/`?`),
  `Done`/`Esc`; `App::open_alloc_menu`/`close_alloc_menu`/`alloc_menu_set`/
  `alloc_menu_adjust`/`queue_alloc_orders`.
* The command menu's `allocate` item was enabled (`UnitMenuItem::enabled =
  true`).
* The modality: while the dialog is open, the map/panels get no orders; the
  match status line does not draw over the fullscreen `ALLOCFRM`.
* `Done`/`Esc` queue `ORDER_NEW_ALLOCATE` (**08/P5**) on every complex mine — as
  `Remote_SendNetPacket_11`; offline they apply right away (`App::flush_orders`),
  in the network they go by the packet.
* The determinism: the value lives in the unit fields, which are already part
  of `GameState::snapshot_bytes`/CRC (`crc.rs`) and the V70 save — no new
  snapshot field appeared, two runs give the same CRC.

**The deliberate divergences.** (1) The building connectors are not modeled, so
the complex in Rust = one building; in C++ the mine, the generator and the
slabs would merge into one complex, and `Total`/`Usage` would count over them
all. (2) `Balance` (the bar's second "tape") is called at the open and after
every change, not at every window redraw — the total production does not change
from this (C++ also does not change the total, only distributes the units over
the mines). (3) The `KCARG0` sound on an arrow click does not play (the
headless stack has no sound).

### 20.3 Tests and QA

* `max_core::alloc::tests` (9): the `CARGO_*` bits and names, the 16 measurement
  limit, `Optimize` up to the cell maximum and up to 16 units, `ReduceProduction`
  keeps `total_mining` in sync, `Cargo_GetNetProduction` counts the production
  only for a powered mine, `UpdateResourcesTotal` puts the production into the
  complex, a share change changes the income (raw ↔ gold), the `×5/4`/`×6/4`
  difficulty factor.
* `max_app::allocmenu::tests` (12): the layout/the `language.json` labels, the
  open conditions (only an active mine with a complex), the `±1` and the
  absolute level, the `GetHorizontalBarClickValue` formula, the `?`/`Done`/
  arrows/bar click hit tests, the keys, the `%i (%+i / turn)` caption format,
  the bar geometry, the determinism of two identical dialogs (including
  `state_checksum` and `snapshot_bytes`).
* `tests/alloc_menu.rs` (9 frame tests): the item enabled, the dialog opens from
  the menu and matches the C++ layout, the values change and survive the close,
  the `±1` arrows, the modality, the complex income influence on the next turn,
  the two-run determinism, the fullscreen frame, `ORDER_NEW_ALLOCATE` → P5.
* QA `qa/scripts/allocate.qa` (128 frames): the mine → the menu →
  `allocate` → `allocate set`/`row` → `Done` → `ORDER_NEW_ALLOCATE` → the tick
  returns `POWER_ON` → `end_turn` → `assert complex-raw>=4` → the re-open
  remembers the values. The frames `allocate-selected`, `allocate-menu`,
  `allocate-set` — golden `qa/golden/allocate` (0 drift).
* Windows UI (a live window): `cicd/scripts/ui-test-allocate.ps1` — the
  menu → a match, a mine click ×2 (the selection + the menu), the `allocate`
  item (`alloc=open` in the `MAX_DEBUG_INPUT` trace), the fullscreen dialog (the
  green title in the window frame), the modality (a map click), `RTARO_OF`
  (`+1`), `Done` (`alloc=closed`); the `build/ui-test-allocate/*.png`
  screenshots. The client build — `cicd/scripts/build-windows-ui.ps1
  -NoPackage`.
* The existing goldens (visual-screens/production/upgrade/research/cargo/
  move-input/unit-menu/research-help) — **0 drift**.

## 21. Building: `stop` cancels the construction, `start` continues it — **done** (2026-11-18)

### 21.1 As in C++ (the oracle)

| What | Code | Behavior |
|---|---|---|
| the builder popup composition | `UnitsManager_Popup_InitBuilders` (`units_manager.cpp:716`) | if `ORDER_BUILD` and the state is not `BUILD_CANCEL`/`BUILD_ABORT` — only `stop` is registered (`_(bf85)`, position `7`); otherwise — `Build` (`_(b3ef)`, position `1`). Both items call the one handler `UnitsManager_Popup_OnClick_BuildStop` |
| `Build` | `BuildMenu_Menu(unit)` | the order screen |
| `stop` | `GameManager_SelectBuildSite` (`game_manager.cpp:3529`) | if the unit is in `ORDER_STATE_SELECT_SITE` — remove the site "tape", clear the queue, return the previous order; otherwise `move_to = grid` and `UnitsManager_SetNewOrder(unit, ORDER_BUILD, ORDER_STATE_BUILD_CANCEL)` |
| the cancel | `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231`) | a mobile builder: `build_list.Clear()`, `build_time = 0`, the path removed, `ORDER_AWAIT`/`EXECUTING_ORDER`; a plant: `HaltBuilding`/`HaltBuilding2` + `EXECUTING_ORDER` (the queue and `build_time` kept) |
| the plant `start` | `UnitsManager_Popup_OnClick_BuildOrder` → `UnitInfo::BuildOrder` | `ORDER_BUILD` + `ORDER_STATE_INIT` + `StartBuilding` — continuing the stopped construction |

### 21.2 What worked incorrectly in the port

The `stop` items (on the builder and the plant) and `start` (on the plant) were
**gray** (`.disabled("GameManager_SelectBuildSite is not ported")` /
`("UnitInfo::BuildOrder ... is not ported")`). The build order itself worked —
but by the C++ logic `Build` disappears from the popup during `ORDER_BUILD` and
only `stop` stays: an inactive item ⇒ for an engineer/constructor after **the
very first** order the popup forever reduced to `stop` + `Done`, and a repeated
order (or its cancel) became impossible. The observed symptom: "the engineer
and the constructor cannot build anything".

### 21.3 What was done

* `unitmenu.rs`: on the builder and the plant `stop`/`start` are now **enabled**
  (the composition and captions — as in C++).
* `App::activate_unit_menu_item`: `stop` → P4 `ORDER_BUILD` +
  `ORDER_STATE_BUILD_CANCEL`; `start` → P4 `ORDER_BUILD` +
  `ORDER_STATE_INIT` (the order goes by the same packet-08 path as the other
  items; the payload level is picked by `Remote_Init` by the **new** order —
  `ORDER_BUILD`/`ORDER_CLEAR` is processor 4, `remote.cpp:686-692`, so the core
  rejected the P1 body as malformed and the wire cut it).
* The core already knew: `cancel_building` (`UnitInfo::CancelBuilding`) and
  `start_building` (`UnitInfo::StartBuilding`) — no new functions were needed.
* The tests: 2 unit (`unitmenu::tests`), the frame test
  `tests/unit_menu.rs::builder_stop_cancels_the_build_and_build_returns` (an
  order → `stop` → `AWAIT`, the queue empty, `Build` returned and enabled).
* QA `production.qa` was extended with the "order → `stop` → `AWAIT` → `Build`
  → a repeated order → the construction reaches the end" loop; golden
  `production/*` — **0 drift**.

### 21.4 What was verified and what remains

Verified headless (QA `production.qa` + probe scenarios, then the full docker
gate): the construction works for the **constructor** (the popup `Build` item
and the `B` key, the `(30,22)`, `(23,45)` landings and the default position,
Turn Based and Simultaneous Moves) and for the **engineer**; the `ORDER_BUILD`
order applies, the building appears after `ATTRIB_TURNS` turns, `stop` cancels
it, `Build` returns.

The deliberate divergences that remain: (1) the build site is picked
automatically (`find_build_site`, radius 8) — a map click does not set the
site; (2) `Alt-P`/the popup sounds are not ported. The construction site
(`PrepareConstructionSite` / `DeployConstructionSiteUtilities`) was ported as a
separate stage — see §22.

> **Update (2026-11-18, §23).** Item (1) is closed: after `Done` for a building
> the mobile builder turns on the site selection mode (`ORDER_STATE_SELECT_SITE`),
> the `GameManager_TempTape` ghost tape follows the cursor, LMB places the site
> at the chosen cell, Esc/RMB cancel; after the confirmation the builder stands
> in the tape center through `PositionInTape`. `find_build_site` stayed the
> fallback for the AI/tests (`BuildMenu::command` without an explicit cell).

## 22. The construction site: the site stands on the map until the finished building — **done** (2026-11-18)

### 22.1 As in C++ (the oracle)

| What | Code | Behavior |
|---|---|---|
| the site | `UnitInfo::StartBuilding` (`unitinfo.cpp:2751`) | a mobile builder: `DeployConstructionSiteUtilities(unit_to_build)`; the constructor then `ORDER_AWAIT_TAPE_POSITIONING`, the engineer — `ORDER_STATE_BUILD_IN_PROGRESS` + `DrawSpriteFrame(image_index + 16)` |
| the utility types/layout | `UnitInfo::DeployConstructionSiteUtilities` (`unitinfo.cpp:3802`) | a building (`flags & BUILDING`) → `LRGTAPE`+`LRGCONES`, otherwise `SMLTAPE`+`SMLCONES`; the cones and the tape on the `move_to` cell, angle 0; on `SURFACE_TYPE_WATER|COAST` the cones are **not** placed, the tape gets angle 1; `tape->SetParent(builder)` |
| the slab | `UnitInfo::PrepareConstructionSite` (`unitinfo.cpp:4122`) | if `flags & REQUIRES_SLAB`: `LRGSLAB` (a building) / `SMLSLAB`, the frame `Randomizer_Generate(image_count)` (5/1), `scaler_adjust = 4`, `UnitsManager_ScaleUnit(EXPAND)`; also removes `COMMANDO`/`SUBMARNE`/`CLNTRS` from the site |
| the growth | `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856`) | for the constructor `+8` every 2 frames (`image_index + 8`, `>= 40` → `-16`), for the engineer the working pose is constant; the building has no separate "build percentage" frame — the progress is visible only by the site and the builder's pose |
| the completion | `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3520`) + `UnitsManager_BuildingReady` (`units_manager.cpp:4183`) | the building `DeployUnit(GetConstructedUnitType(), …, utility_unit->x/y)`; `ORDER_IDLE`/`BUILDING_READY`; the tape/cones are removed by `Access_DestroyUtilities(..., remove_slabs = false, …)` — **the slab stays**; the building `ScaleUnit(EXPAND)`, the builder parent unbinds |
| the cancel | `UnitInfo::CancelBuilding` (`unitinfo.cpp:4269`) | `Access_DestroyUtilities(grid, true, …)` — the tape, cones and slab are removed |

### 22.2 What was done

* `max_core::production` — `deploy_construction_site` (a port of both
  functions): the large/small decals, the water/coast, the tape parent, the slab
  frame from the RNG, `scaler_adjust = 4` + `ScaleUnit(EXPAND)`. The order
  places the site synchronously (`ProductionManager::commit`), `start_building`
  (the order machine, the P4/AI path) calls the same; a repeated call is
  idempotent and does not move the RNG.
* `ProductionManager::spawn_new_unit` — the completion: the building on the
  site cell, `scale_unit(EXPAND)`, `access::destroy_utilities(...,
  remove_slabs = false)`; the tape/cones disappear, the slab stays. The cancel
  (`BuildCancel`/`HaltBuilding`) removes the whole site from `target_grid` (the
  port does not move the builder onto the cell).
* `max_app::render::unit_frame_index` — the builder's working pose (`+16`,
  `ORDER_BUILD`/`BUILD_IN_PROGRESS`) and the return to the base frame after the
  completion.
* `max_app::render::unit_frame_index_for_animation` +
  `App::build_animation_step` — the constructor's per-frame cycle
  (`UnitsManager_ProcessOrderBuild`): `index + 8`, and at `index + 8 >= 40` —
  `index - 16`, i.e. `+16 → +24 → +32 → +16`. The frame flips by the **real
  `dt`** (100 ms/frame, [`max_app::BUILDER_ANIM_FRAME_SECONDS`]; C++ switches on
  every second tick); `dt = 0` (QA/headless) — the build-start frame `+16`, so
  the golden frames are deterministic. For the engineer the cycle does not
  flip: it holds `+16`, as `StartBuilding`.
* `App::unit_growth_scale`/`App::unit_render_zoom` — the construction "growth"
  (`UnitsManager_ProcessOrderAwaitScaling` + `UnitInfo::RenderSprite`): the
  `2^-scaler_adjust` scale (1/16 … 1) applies to the sprite, shadow and turret
  through the reduced `zoom` (in C++ — the `Gfx_DecodeSpriteSetup` divisor). The
  initial scale is taken from the **simulation** `scaler_adjust`; the transition
  to the full size is smoothed by the real `dt` (`GROWTH_ANIM_SECONDS = 4 ×
  42 ms = 168 ms`, see §46.1), `dt = 0` — the full size.
* `max_app::hud::unit_at_screen` — the slab under the building (`GROUND_COVER`)
  does not take the click: first the non-`GROUND_COVER` is searched, as
  `Access_GetTeamUnit`.
* The site drawing — the shared sprite loop: the decals are `ORDER_AWAIT` (not
  `ORDER_IDLE`) and draw with the real `LRGTAPE`/`LRGSLAB`/`LRGCONES`.
  `App::draw_units` repeats `IsRelevant` (`unitinfogroup.cpp:59`) fully:
  `ORDER_IDLE` does not draw, and `GROUND_COVER` does not draw at `zoom < 8`.

### 22.3 Tests and QA

* `max_core/tests/production.rs` (6): the constructor's large site (the types,
  the cell, the angles, the parent, `scaler_adjust`, the RNG), the engineer's
  small one without the slab, the water/coast without the cones and with the
  tape angle 1, the completion (the tape/cones removed, the slab and the
  building in place, `EXPAND`), the cancel (the whole site removed), the layout
  and snapshot determinism.
* `max_app/src/render.rs` (unit): the `unit_frame_index_for_animation` cycle
  (`+16 → +24 → +32 → +16`, the `+8 >= 40` → `-16` wrap, the engineer's
  constant `+16`) and `scaler_scale` (`2^-n`).
* `max_app/tests/construction_animation.rs` (4, on the game data): two frames
  with `dt > 0` differ by the constructor's sprite frame, and `dt = 0` gives
  the same `+16` working pose; the `scaler_adjust = 4` slab in the first
  `dt > 0` frame is smaller than the full one (`< 1/2` of the pixels), after
  `GROWTH_ANIM_SECONDS` matches the full one, `dt = 0` — the full one right
  away; a unit without `scaler_adjust` does not scale;
  `growth_lasts_four_order_ticks` — four 42 ms ticks (§46.1).
* `max_app/tests/building_frames.rs` (+2): `ENGINEER`/`CONSTRCT` draw
  `image_base + angle + 16` in `BUILD_IN_PROGRESS` and the base frame after;
  all six decals (`LRG/SML` × `TAPE/SLAB/CONES`) have a non-empty sprite.
* `max_app/tests/construction_site.rs`: the 640×640 frame before/after the
  order — the site adds exactly 3 drawn units and >500 changed pixels; **each**
  decal is checked separately (hide → the frame changes: the tape, cones and
  slab give their own pixels); after the completion there is no tape/cones, the
  frame changes again.
* QA `production.qa`: `tick 1` after the repeated order → `assert site=large`
  (the tape+cones+slab on one cell) → `assert site=drawn` (the decals are
  really drawn: `LargeCones ~564 px`, `LargeTape ~1790 px`, `LargeSlab ~14043 px`)
  → `shot build-site`; then `anim 60` → `shot build-site-grow` (the slab starts
  at `2^-4`) and `anim 1000` → `shot build-site-grown` (the full size);
  `tick 6` → `assert unit-order=build` → `shot build-work-a`, `anim 150` →
  `shot build-work-b` (the constructor's working pose `+16` vs `+24`).
  `stop` → `assert site=none`; after 10 turns → `assert unit=Training Hall` +
  `assert site=none`. Golden `production/`: 7 frames (`build-site`,
  `build-site-grow`, `build-site-grown`, `build-work-a`, `build-work-b`,
  `buildmenu`, `buildmenu-factory`) — 0 drift; the other references are also
  0 drift (font/golden `research*` untouched).
* Windows UI (a live window): `cicd/scripts/ui-test-construction.ps1` —
  the menu → a match → the constructor found by the `MAX_DEBUG_INPUT` trace
  (type `49`) → the camera by a minimap click → `B` → Training Hall by the list
  arrows → `Done`; the trace showed `15@` (LRGTAPE), `17@` (LRGSLAB), `19@`
  (LRGCONES), the screenshots `03-construction-site.png` (the 2×2 site with the
  tape and the slab) and `04-construction-grown.png` (after the slab growth;
  the frames differ). The client build —
  `cicd/scripts/build-windows-ui.ps1 -NoPackage`.

### 22.4 The deliberate divergences

* The site is placed in `ProductionManager::commit`/`start_building`, not by a
  separate `TAPE_POSITIONING` tick; for the constructor the slab appears right
  away (in C++ — after 4 positioning frames). The types, cells, angles and the
  RNG order match. For the player a building order now goes through the site
  choice (§23): `BuildMenu::commit` does not place the site, `start_building`
  places it on the tick after the LMB — as C++ `PathBuild` → `ORDER_BUILD`/
  `INIT` → `StartBuilding`.
* The "growth": C++ decrements `scaler_adjust` by 1 per order-processing tick
  (4 steps, 4 × 42 ms = 168 ms), the port takes the **initial** `2^-scaler_adjust`
  scale from the state and brings it to 1 by the real `dt` over
  `GROWTH_ANIM_SECONDS` — visually this is the same growth, smoothed by the UI
  time. `dt = 0` (QA/headless) draws the full size right away, so the golden
  frames do not depend on the tick count before `shot`.
* The constructor's per-frame animation: C++ switches the frame on every second
  tick (`moved & 1`), the port — by the real `dt` (10 frames/s). The frame
  sequence and the wrap formula (`+8`, at `image_index + 8 >= 40` — `-16`) are
  exact; `dt = 0` — the `+16` working frame. The animation does not depend on
  the `effects` setting (it is not modeled as a UI option in the port).

## 23. The build site choice (`SELECT_SITE`): the ghost, LMB and the tape center — **done** (2026-11-18)

### 23.1 As in C++ (the oracle)

| What | Code | Behavior |
|---|---|---|
| the building order | `MobileBuildMenu::Build` (`buildmenu.cpp:872`) | `Builder_IsBuildable` + `UnitsManager_IssueBuildOrder(unit, &x, &y, type)`: four 2×2 anchors around the builder — `(x,y)`, `(x,y-1)`, `(x-1,y-1)`, `(x-1,y)` (all cover its cell); if it is a building (`base_unit.GetFlags() & BUILDING`) or `event_click_path_build` — `UnitsManager_SetNewOrderInt(unit, ORDER_BUILD, ORDER_STATE_SELECT_SITE)`, `GameManager_TempTape = UnitsManager_SpawnUnit(LRGTAPE or SMLTAPE, team, grid_x, grid_y, unit)` and the `_(06cb)` message; otherwise — `BuildOrder` right away on the builder's cell |
| the ghost | the same | the temporary **construction site tape** (`LRGTAPE`/`SMLTAPE`) — a real world unit, the parent — the builder; spawned at the current anchor and moved by `UnitsManager_MoveUnit` on the mouse move. There is no building ghost, no frame and no `BLDMRK*` |
| the cursor/validity | `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829`) | The constructor: the anchor by each axis — the cursor to the right → `builder.x`, to the left → `builder.x-1`, exactly on the line → the previous anchor (the same for `y`). Valid (`CURSOR_MAP2`) if `UnitsManager_MoveUnitAndParent` gave the `UnitsManager_IsAccessible` passability (2×2, `AccessModifier_SameClassBlocks`, the builder and the tape removed from the hash) **and** the 2×2 covers the cursor's cell; otherwise `CURSOR_UNIT_NO_GO` |
| the confirmation | `GameManager_PathBuild` (`game_manager.cpp:4566`) | LMB on `CURSOR_MAP2`: `move_to = TempTape->grid`, the tape is destroyed, `UnitsManager_StartBuild` → `BuildOrder` (`ORDER_BUILD`/`INIT`); on the next tick `UnitInfo::StartBuilding` places `LRGTAPE`+`LRGCONES`+`LRGSLAB` at `move_to` |
| the cancel | `GameManager_ManagePlayerAction` → `GameManager_SelectBuildSite` (`game_manager.cpp:3529`) | RMB on the map and LMB on an invalid cell: the tape is destroyed, `BuildList` is cleared, `SetOrder(prior)`/`SetOrderState(prior)` — no order |
| the tape center | `UnitInfo::PositionInTape` (`unitinfo.cpp:4414`), `GetTargetUnitAngle` (`4147`), `Paths_UpdateAngle` (`paths.cpp:258`) | After `StartBuilding` the constructor goes `ORDER_AWAIT_TAPE_POSITIONING`/`INIT → ENTER`: every tick `GetTargetUnitAngle` gives the diagonal to the 2×2 center (by the tape cell: both axes match — `SE`, only `x` — `NE`, only `y` — `SW`, otherwise `NW`). While `moved == 0`, `Paths_UpdateAngle` turns in place (up to 4 steps of 45°); once the angle matched, `moved` 1..4 and on every step `OffsetDrawZones(DIRECTION_OFFSETS[target_angle] * 8)` — the sprite shifts **in its angle's direction** by 8 px per tick (32 px total = half a cell) into the 2×2 center. At the completion: `RestoreOrders` into `ORDER_BUILD`/`BUILD_IN_PROGRESS`, `Paths_UpdateAngle(this, (angle + 1) & 7)` — a 45° turn to the working pose, `DrawSpriteFrame(image_index + 16)`. The builder's grid (`grid_x/grid_y`) does not change |

The keys: RMB and LMB on an invalid cell — the cancel (as above); Esc in C++
opens the exit menu (`OKCancelMenu`), not cancelling the choice.

### 23.2 What was done

* `max_core::production` — `is_site_accessible[_ignoring]` (a port of
  `UnitsManager_IsAccessible`, 2×2/1×1, without the "the cell is empty"
  requirement: C++ checks only `Access_IsAccessible`), `initial_build_site` (the
  four `IssueBuildOrder` anchors in the same order), `site_anchor_for_cursor`
  (the binding to the builder with the axis kept), `site_covers`.
* `max_core::access::is_accessible_ignoring` — C++ removes the builder from
  `Hash_MapHash` for the check duration (`MoveUnitAndParent`/`IssueBuildOrder`);
  the port skips its id in the loop without changing the state.
* `max_app::buildsite` — `BuildSiteSelect` (the builder, type, speed, anchor,
  cursor), `valid`/`cursor_id`/`status_line`, the `draw_ghost` ghost (the same
  `LRGTAPE`/`SMLTAPE` decal, frame 0), `tape_center_offset` (8 px × `moved` up
  to 4, the direction — **the unit's angle** `DIRECTION_OFFSETS[unit.angle]`,
  after `RestoreOrders` — the full 32 px by the entry angle with the C++
  `+1`-turn correction), `App::{open_build_site, confirm_build_site,
  cancel_build_site}`; the order goes by the shared
  `buildmenu::build_order_command` (the 08/P4 packet with `move_to` = the
  anchor).
* `max_core::unit_order::get_target_unit_angle` — an exact port of
  `UnitInfo::GetTargetUnitAngle`: for `TAPE_POSITIONING_ENTER` it looks for the
  tape on the builder's cell (`production::construction_utility`) and returns
  SE/NE/SW/NW by the 2×2 anchor; otherwise — the direction to the `target_grid`
  center. `position_in_tape` repeats the C++ loop
  `if (moved || !Paths_UpdateAngle(this, target_angle))`: the in-place turn,
  then four `moved` steps, at the completion — the `(angle + 1) & 7` turn (the
  working pose).
* `BuildMenu::site_selection_target` + `commit_build_menu`: for a building a
  mobile builder's `Done` opens the mode (the "choose a site" status), with no
  passable anchor the menu stays open with `NoSite` (C++ — "Invalid square");
  `BuildMenu::command_at` accepts an explicit cell, without it — the old
  `find_build_site` (the AI/tests).
* The input: `handle_session_input` → `session_build_site_input` — MouseMove
  moves the ghost (`GetBuilderUnitCursor`), LMB on the map confirms (on an
  invalid one — cancels, as C++), RMB/Esc cancel; the panel clicks go by the
  regular path (C++ does not turn off the main menu). The window cursor —
  `CursorContext::BuildSite` (`CURSOR_MAP2`/`CURSOR_UNIT_NO_GO`).
* The frame: `App::draw_build_site_ghost` (after the units, in both render
  branches) and the builder sprite shift in `draw_units` — `tape_center_offset`
  is added to the world anchor before the camera, so the scale/zoom are
  accounted as for a sprite.
* The mode is a UI state (`App::build_site`): not part of the snapshot/CRC/save,
  reset at the match exit/load.

### 23.3 Tests and QA

* `max_app/src/buildsite.rs` (unit, 9): the 2×2 anchor always covers the builder
  and the cursor; an anchor far from the builder is **invalid** (no remote
  building); the initial anchor — the first `IssueBuildOrder` candidate; the
  cursor/validity (water → `CURSOR_UNIT_NO_GO`); `tape_center_offset` =
  (−32,−32) for the right-bottom corner and exactly the tape center; the shift
  direction — **the unit's angle** (`DIRECTION_OFFSETS[angle]` for all 8
  angles, including (1,0)*8 facing east), not a fixed diagonal; the four 2×2
  corners give SE/NE/SW/NW and `DIRECTION_OFFSETS[angle] * 32` exactly to the
  center; `position_in_tape` first turns in place (moved = 0, no shift), then 4
  steps of 8 px and `NW→N` at the completion; a tape not covering the builder
  gives no shift.
* `max_app/tests/build_site.rs` (8): the ghost follows the mouse and changes the
  validity; the ghost is **drawn** in the frame after **both** `BuildMenu` open
  paths (the `B` key and the popup `Build` item); Esc cancels without an order
  and without a site; LMB places the site **at the given cell** (`site-pos`),
  the builder works at the tape center — a frame test by the sprite bbox; the
  same for the popup; the same sequence → the same digest and the same site;
  `builder_turns_to_the_tape_and_slides_diagonally_by_eight_pixels_per_tick` —
  the positioning frames: after the turn `angle=7`, the sprite bbox shifts by
  exactly (−8,−8) every tick, after four steps the tape center, then `angle=0`
  and the working pose.
* `unit_menu::builder_stop_cancels_the_build_and_build_returns` — an order
  through the cell confirmation (a building for the constructor).
* QA `production.qa`: `build done` → `assert build-site=open/valid` →
  `shot build-site-select` → `build cursor 30 21` → `assert build-site=invalid`
  → `shot build-site-invalid` → `key ESC` (cancel) → the order →
  `build place 28 20` → `tick 1` → `assert site=large` + `assert site-pos=28,20`
  → the per-frame positioning: `build-slide-turn` (`assert angle=7`,
  `build-center=no`), `build-slide-1..4` (the −8/−16/−24/−32 shift,
  `build-center=no/yes`) → the `stop` cancel → a repeated order through
  `build place near` → `assert site=drawn` → `assert build-center=yes` →
  `anim`/`shot` `build-work-a`/`build-work-b`. `research.qa`/
  `research-help.qa` got the `build place near` addition.
* The new QA commands: `build place X Y|near`, `build cursor X Y`; the checks
  `build-site=open|closed|valid|invalid`, `build-center=yes|no`,
  `site-pos=X,Y`, `angle=N` (`qa/scripts/README.md`).
* Golden: `production/` — 15 frames, of them the new `build-slide-turn` +
  `build-slide-1..4` and the re-shot `buildmenu`/`buildmenu-factory` (the icons
  and `P_*`), 0 drift; the game `build-ordered`/`build-site*`/`build-work-*` did
  not change. `research/` (1 frame) and `research-help/` (9 frames) — 0 drift.
* The live Windows run: `cicd/scripts/ui-test-construction.ps1` by
  default checks the **packaged** exe
  (`bin/release/max_app-*-windows-x86_64-ui/max-brh.exe`), `-OpenVia key|popup`
  — both `BuildMenu` open paths. The checks: `site=open` in the trace, the
  anchor covers the builder (`valid=1`), before the LMB the world has no
  `LRGTAPE` (15) / `LRGCONES` (19), after the LMB the site covers the builder,
  `05-builder-centered` — a bbox check: the builder sprite center vs the
  yellow-black tape center (the 10 px tolerance; ≤1.5 px on the runs). The
  frames — `build/ui-test-construction/` (key) and
  `build/ui-test-construction-popup/` (popup), the ghost — `03-site-select`, the
  diagonal slide — `03-slide-a..d`, the BuildMenu with the icons/portrait —
  `02-buildmenu`.

### 23.4 The deliberate divergences

* C++ spawns the temporary tape in the world (`GameManager_TempTape`); the port
  draws it as a UI ghost — the unit counter, CRC, save and the AI do not see
  the choice until the LMB.
* Esc cancels the choice (in C++ Esc opens `OKCancelMenu`); RMB and LMB on an
  invalid cell cancel as in C++.
* `GameManager_GetBuilderUnitCursor` for `ENGINEER` (a 1×1 tape, the
  row/column alignment, a linear path) is not ported: the engineer places the
  1×1 buildings right away on its own cell, as the C++ branch without
  `SELECT_SITE`.
* `GameManager_AutoSelectNext` is not called after the confirmation (as in the
  port's other orders); the `V_M049`/`SFX` sounds do not play in the mode.
* After the building completion C++ keeps the shifted `OffsetDrawZones` until
  the builder moves away (`Redraw`/`UpdateGridPosition`); the port resets the
  shift right away when the order stops being `ORDER_BUILD`.

### 23.5 Why the user did not see the ghost and the center (2026-11-18)

The symptoms recorded by the user: at the site choice the ghost does not show,
the builder does not stand at the site center. In the sources both paths
already converged into one `App::open_build_menu` → `BuildMenu` →
`open_build_site`, and `GetBuilderUnitCursor` held the 2×2 anchor around the
builder. The divergence was in the **artifact**: the previous live test ran
`build/win-msvc-target/release/max-brh.exe` (a fresh build), while the player
ran the packaged `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe`,
built **before** the `SELECT_SITE` mode. The old exe placed the site right away
on the auto-found cell (`find_build_site`, 2 cells from the builder), so there
was no "ghost", and the site did not cover the builder and `PositionInTape`
did not center it.

The fixes:

* `ui-test-construction.ps1` picks the **packaged** exe (the build target is
  only the fallback), so the live test cannot successfully finish on another
  build;
* the anchor invariant is also checked in the code:
  `BuildSiteSelect::is_valid_at` requires the 2×2 to cover the builder's cell;
  `tape_center_offset` does not shift the sprite if the tape does not cover it;
* the live test checks both paths (`key`/`popup`), the site absence before the
  LMB, the builder coverage after the LMB and the sprite bbox center;
* the packaged Windows UI was rebuilt (`build-windows-ui.ps1`), the
  `key`/`popup` runs on it — PASS.

### 23.6 The diagonal slide (2026-11-18)

The symptom: the builder "drove" into the site center by a straight or vertical
shift at the wrong sprite orientation. The cause — in the port `PositionInTape`
incremented `moved` right away, without `Paths_UpdateAngle`, and
`tape_center_offset` computed the direction by the cell difference without
turning the sprite. C++ (`unitinfo.cpp:4472-4482`) first turns the builder to
`GetTargetUnitAngle`, and only then `OffsetDrawZones(DIRECTION_OFFSETS[target_angle] * 8)`
moves the sprite by its angle. Now `position_in_tape` repeats this sequence, and
`tape_center_offset` takes `DIRECTION_OFFSETS[unit.angle]`; at the completion
the `(angle + 1) & 7` turn was ported. For a 2×2 tape `GetTargetUnitAngle`
regularly gives a diagonal (the builder is always inside the tape), so per
frame this is (−8,−8) per tick; the `tape_center_offset` function correctly
follows any angle — the test also checks (1,0)*8 for facing east. Golden:
`build-slide-turn` (after the turn, shift 0), `build-slide-1..4`
(−8/−16/−24/−32) — 0 drift.

## 24. `BuildMenu`: the icons, portrait, characteristics and price — **done** (2026-11-18)

### 24.1 As in C++ (the oracle)

| What | Code | Behavior |
|---|---|---|
| the list rows | `UnitTypeSelector::Draw` (`unittypeselector.cpp:269`), `BuildUnitTypeSelector::Draw` (`buildmenu.cpp:165`) | `ReportStats_DrawListItem(buffer, width, type, 0, i*32, width, 0xA2)`: the `I_*` icon with the hot point at the row's (16,16), the name `Text_TextBox(ulx + 35, uly, full - 35, 32)` vertically centered; the turns — `ReportStats_DrawNumber(... + 135, turns, 20)`, i.e. the right border 618 |
| the icon | `ReportStats_DrawListItemIcon` (`reportstats.cpp`) | `data.divisor = 2` for `STATIONARY` (buildings — `1 << 2 = 1:4`), otherwise 1 (`1:2`); frame 0 `GetIcon()` (`I_*`); for `TURRET_SPRITE`/`SPINNING_TURRET` — frame 1 with the `angle_offsets[2] >> divisor` shift; the team `color_index_table` recolor |
| the turns color | `BuildUnitTypeSelector::Draw` | `0xA2`, if the builder is `STATIONARY` or `storage >= turns * Cargo_GetRawConsumptionRate(builder, 1)`, otherwise `COLOR_RED` |
| the selection | `GameManager_DrawUnitSelector` (`game_manager.cpp`) | white 8 px corners in the 32×32 cell (offsetx=0, `scaled_size2 = 30`); not a fill and not a text color |
| the portrait | `AbstractBuildMenu::Draw` (`buildmenu.cpp:509-529`) | `WindowManager_LoadBigImage(base_unit.GetPortrait(), &local_window, window.width, false, true, -1, -1, false)`; `local_window.buffer = &window.buffer[11 + width*13]`, the `P_*` big image 300×240 at (11,13), the window palette (`CONBUILD`/`FACBUILD`), **without** the 280×240 crop (in `CargoMenu` — its own `unit_portrait_window` 280×240); at the absence — the 300×240 black `buf_fill` |
| the characteristics | `AbstractBuildMenu::Draw` (`buildmenu.cpp:531-536`), `UnitStats_DrawStats` (`unitstats.cpp:98`) | `stats_background` 11,293,250,174: `UnitStats_DrawStats(buffer, width, unit_type, unit->team, *UnitsManager_GetCurrentUnitValues(team, unit_type), 250, I_RAW, I_RAWE)` — the military rows, `Cargo`, `Prod./Uses`, `Armor/Hits/Scan`, `Speed`, `Cost`; the conditions by the base values, the numbers/deltas — by the current ones; the icons — `I_*` (pips), `Cost` — `I_RAW`/`I_RAWE` (the production is paid in raw; `I_GOLD`/`I_GOLDE` — only in `CargoMenu`) |
| the turns/price | `AbstractBuildMenu::Draw` (`buildmenu.cpp:545-660`), `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3393`) | 1×: `turns = GetTurnsToBuild(unit_type)`, `cost = turns * Cargo_GetRawConsumptionRate(builder, 1)`; 2×/4×: `unit->GetTurnsToBuild(unit_type, rate, &turns)` — every turn `min(rate, BuildMenu_GetMaxPossibleBuildRate(builder, remaining, storage))`, the rate sum and the turn count; `ATTRIB_TURNS` — the **current** values (the `CLAN_TRADEOFFS` clan ones and the research). For `TRAINHAL` the 2×/4× buttons are disabled, the rows do not draw; for a mobile builder the rows are hidden if `max_rate < rate` |
| the portrait/statistics choice | `AbstractBuildMenu::Select` / `FactoryBuildMenu::Select` | `Draw(selector->GetLast())` — the selected list row; for a plant — the active selector (the list or the `cargo_selector` queue) |

### 24.2 What was done

* `max_app::buildmenu` reuses the `CargoMenu` pattern:
  `mobilize::{draw_icon, team_lut, center_y, draw_text_right}` (`draw_icon`
  draws frame 0 + the turret frame with the shift and the team LUT — exactly
  `ReportStats_DrawListItemIcon`), `CargoMenuAssets::icons` (71 `I_*`) and
  `CargoMenuAssets::portrait` (the lazy 300×240 `P_*` cache).
* The list row: the 1:4 icon for the buildings at (483+16, 60+i*32+16), the name
  at x=518 (width 80, centered on the row), the turns at the right
  (`LIST_TURNS_RIGHT = 618`, `0xA2`/`COLOR_RED`), the white corners on the
  selected row. The plant queue — the same icon+name and corners
  (`UnitTypeSelector::Draw`).
* The portrait — `P_*` 300×240 at (11,13) (`PORTRAIT`), the `CONBUILD`/
  `FACBUILD` palette, without the crop; the type — the selected row (for a
  plant — the active list/queue). The builder sprite ×2 that used to draw was
  removed.
* The characteristics — `Mobilization::stats_rows_for(&base, &current, unit_type,
  cost_icon, cost_empty_icon)` + `mobilize::draw_stats` in `STATS`
  (11,293,250,174): exactly `UnitStats_DrawStats` with the `I_*` icons and the
  `Cost` row. The `Cost` row's icon pair — the arguments, as
  `UnitStats_DrawStats(..., icon_full, icon_empty)`: `CargoMenu` passes
  `I_GOLD`/`I_GOLDE` (a credit purchase), `BuildMenu` — `I_RAW`/`I_RAWE`
  (`buildmenu.cpp:536`, production for raw). The number itself is always
  `Cargo_GetRawConsumptionRate(builder, 1) * ATTRIB_TURNS`
  (`UnitStats_DrawCost`) regardless of the icons. The base/current values are
  taken from `state.team_units[team]`, so the clan modifiers and the research
  are already accounted.
* `Turns`/`Cost` — `max_core::production::turns_and_consumption` (an exact port
  of `UnitInfo::GetTurnsToBuild`): 1× — the turns and `turns * rate1`, 2×/4× —
  the rate sum with the speed fall at a warehouse shortage; the active build's
  `build_time` is used as the remainder. `BuildMenu::max_rate` for `TRAINHAL`
  = 1, the unavailable 2×/4× rows do not draw.
* `charge_units` now reduces the mobile builder's `storage` by the rate (C++
  `UpdateProduction`), so the real turns/price match the columns: the QA
  example — 40 raw, MININGST 2×: 4 turns of 8 + 4 turns of 2 = (8, 40).

### 24.3 Tests and QA

* `max_app/tests/build_menu_render.rs` (5): the icon in every visible row (the
  diff from the clean `CONBUILD` > 20 px, incl. the selected row with the
  corners); the RED/GREEN icon recolor (the diff > 50 px — the team slots as in
  `CargoMenu`); the portrait matches `P_MINING` pixel by pixel (>80 % of the
  pixels passed through the window palette) and differs from the background; a
  selected row/queue element change changes the portrait; the `STATS` table
  (11,293,250,174) is drawn, contains `Hits`/`Armor`/`Cost`, `Cost = 2 × 10 =
  20` with `I_RAW`/`I_RAWE` (raw; in `CargoMenu` — `I_GOLD`/`I_GOLDE`).
* `max_app::buildmenu` unit (10, +5): `rate_numbers` = `(4,12)/(2,24)/(1,36)`
  for HVP→TANK; `TRAINHAL` `max_rate=1`; CrimsonPath shortens SHIPYARD 20→15
  turns and the price 40→30; the numbers — of the plant's active selector (the
  selected queue/list), not always the queue head; `stats_rows_for` for a
  building — `Hits`/`Armor`/`Cost`, the `I_RAW`/`I_RAWE` icons.
* `max_core/tests/production.rs` (22, +2): `turns_and_consumption` for
  1×/2×/4×, the `build_time` remainder, Training Hall, a mobile builder with an
  empty warehouse; the SHIPYARD clan modifier; the real 2× run with 40 raw — 8
  turns, 40 gold, `storage=0`.
* QA `production.qa`: `shot buildmenu` (the constructor, `Mining Station` — the
  icons of all 15 rows, `P_MINING`, the characteristics, 12/24, 8/40) and
  `shot buildmenu-factory` (the plant, `Infiltrator` — `P_COMMAN`, the
  characteristics 6/1/4/12/2/8/4/5/9, 9/9, 2×/4× empty); golden
  `production/buildmenu*.png` re-shot, 0 drift. `research/`/`research-help/` —
  0 drift.

### 24.4 The deliberate divergences

* The description (`BLDDES`) is off by default (`show_description=false`), in
  C++ the static `button_description_rest_state` = `true`; the description
  overlay over the portrait is implemented (`mobilize::draw_description`,
  16,17,290×230).
* The unavailable 2×/4× buttons draw with the regular picture
  (`BLD2X_U`/`BLD4X_U`): there is no separate disabled resource
  (`BLD2X_X`/`BLD4X_X`) in `BuildMenuAssets`; the numbers/rows are hidden, the
  click/key do not fire.
* The economy — gold instead of the complex's raw (see `max_core::production`):
  additionally the mobile builder's warehouse decreases, as in C++, so the speed
  and turns match; the C++ branch "a computer and `opponent >= MASTER`"
  (`UpdateProduction` does not write off the warehouse) is not modeled.
* The background and buttons — `CONBUILD`/`FACBUILD`; the engineer's `Help`/
  `Build path` are not ported (as before).

---

## 25. The per-frame building and builder animation — **done** (2026-11-18)

The breakdown of the "the working mines, plants and builders look static"
complaint. The oracle `origins/max-cpp-port` did not change; below — what it really has.

### 25.1 What C++ animates over time

| Mechanism | Oracle | Formula / interval | Condition |
|---|---|---|---|
| the `ANIMATED` building (`RADAR`) | `UnitsManager_ProcessOrderSentry` (`units_manager.cpp:3029-3041`), called from `UnitsManager_ProcessOrder` (`3323`) | every tick: `if (image_index + 1 <= image_index_max) image_index += 1; else image_index = image_base;` — one frame per `UnitsManager_ProcessOrders` tick (~30 Hz), the block `image_base .. image_base + image_count - 1` | `flags & ANIMATED` **and** `settings["effects"]` (default 1), the `ORDER_SENTRY` order |
| the constructor | `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856-2868`) | on every **second** tick (`moved & 1`): `+8`; if `image_index + 8 >= 40`, instead `-16`. The start — `DrawSpriteFrame(image_index + 16)` from `StartBuilding` (`unitinfo.cpp:2789` / `PositionInTape` `4451`), the cycle `+16 → +24 → +32 → +16` | `CONSTRCT`, `ORDER_BUILD` / `ORDER_STATE_BUILD_IN_PROGRESS`, `effects` |
| the engineer | `UnitInfo::StartBuilding` (`unitinfo.cpp:2789`) | the constant working pose `image_index + 16`; no cycle | `ENGINEER`, `BUILD_IN_PROGRESS` |
| infantry/commandos moving | `UnitInfo::Move` (`unitinfo.cpp:1826-1833`) | `+8` per tick, then `image_base + angle` | `COMMANDO`/`INFANTRY` |

The key conclusion: **the mines and plants have no per-frame animation in C++**.
In `MININGST` the 24 tape frames = 16 body frames (8 clan `off`/`on` pairs: 0/1,
2/3, … 14/15) + 8 small drilling particle frames (16…23); `D_MINING.image_count
= 16`. `HANGAR`/`DEPOT`/`DOCK`/`TRAINHAL` — 2 state frames + 8 connectors
(`D_LRGBLD.image_count = 2`). `ProcessOrderPowerOn` (`units_manager.cpp:2945`)
draws `image_base + 1` once, `PowerDown` — `image_base`; `UnitInfo::Animate`
(`unitinfo.cpp:5056`) only adds the draw bounds for the shake effects. Of the 93
types `ANIMATED` exists only on `RADAR`, the explosions and the missile smoke.

Meanwhile C++ defines **the animation block** of any unit:
`image_index_max = image_count + image_index - 1`, where `image_index = image_base
+ angle` (`unitinfo.cpp:293`). It is exactly this block that the port's interim
rule for the working mines/plants flips (§25.2).

### 25.2 What was ported

* **`RADAR`** — the exact per-tick `ProcessOrderSentry` cycle: 16 frames
  (`D_RADAR.image_count`, not the sprite's 20 frames — the last 4 are
  connectors). Earlier the Rust render did not read `image_index` at all and
  always drew `image_base + angle`, so the animation was lost.
* **The full frame cycle of a working plant** — **an INTERIM rule** (until the
  working plant footage). The old two-state-frame alternation (`activity_step`,
  0.5 s) was **replaced**: while the plant works (`ORDER_BUILD` + a non-empty
  `build_list`), the frame flips over the C++ block `image_base + angle ..
  image_index_max` in a circle at the `RADAR` speed —
  `render::WORKING_BUILDING_ANIM_FRAME_SECONDS = 1/30` s per frame, as
  `ProcessOrderSentry`. **The mine no longer uses this cycle**: the DOS footage
  showed a static body in idle, see §26.
  * `render::working_building_frame_block(image_base, image_count,
    sentry_frames, angle)` computes `(start, len)`: `image_count` here is
    `D_*.image_count` (16 for `MININGST`, 2 for `D_LRGBLD`), and the tape length
    is a separate argument. The block never goes outside the `D_*` body frames
    (in `MININGST` the frames 16…23 are particles, in the plants 2…9 are
    connectors), so for the higher clans it shortens (clan 8: 14…15).
  * `render::FrameAnimation::work_step` — the cycle's frame number; step `0` —
    exactly the C++ static frame (`POWER_ON` → `image_base + 1`, a plant →
    `image_base`), so `dt = 0` (QA/golden) does not move the references.
  * The "one-line" handles: `WORKING_BUILDING_ANIM_FRAME_SECONDS` (the speed)
    and `WORKING_BUILDING_ANIMATION_ENABLED` (off → the previous static C++
    frame), both — `max_app::render`, re-exported at the `max_app` root.
* **The builder** — the old `+8`/`-16` cycle (`BUILDER_ANIM_FRAME_SECONDS`), the
  engineer holds `+16`. It is not duplicated by the building cycle and does not
  reset on other animations appearing.
* The frame clocks live in `App::frame_anims` (`HashMap<UnitId, FrameAnim>`),
  updated in `App::update_unit_animations(dt)`; `dt` clamps to 0.1 s, `dt = 0`
  clears the clocks. `snapshot_bytes`/CRC/save contain no clock field;
  `tests/building_animation.rs::animation_clock_does_not_change_the_snapshot`
  pins this.
* `settings['effects']` in the Rust port is a simulation field and `false` by
  default; the visual clocks count the effects as on (as the original's
  `effects=1` default), so the animation runs in QA/headless too.
* `dt = 0` (QA/headless) gives exactly the C++ static frame: a powered mine —
  `+1`, a plant with a queue — the base frame, `RADAR` — `image_base`, the
  builder — `+16`. So the goldens do not drift without a re-shot.

### 25.3 Tests and QA

* `max_app/tests/building_frames.rs` (8): a powered mine flips the `D_MINING`
  block (16 frames): the steps 1…14 — the next frames, the 15th — the block's
  first frame, the 16th — the C++ static frame again; a powered-off mine is
  static, `effects=false` — the static frame; a plant with a queue flips the
  two-frame block, without the queue it is static; `RADAR` cycles exactly 16
  `D_RADAR` frames; the builder holds `+16` / the `+24`/`+32` cycle.
* `max_app/tests/building_animation.rs` (4, on the game data): one 1/30 s tick
  moves the powered mine's frame, the second — another one, the full 16-frame
  turn and `dt = 0` return the static frame; a plant with a queue flips,
  without — no; `RADAR` changes the frame in 1/30 s; the `snapshot_bytes`
  before/after `dt` are identical.
* `max_app/tests/construction_animation.rs` (3) — the old constructor cycle and
  the construction "growth" still pass (the builder is untouched).
* QA `production.qa`: `factory-work-a`/`factory-work-b` (the plant state
  frames, the second — one cycle frame later), `build-work-a/b` (the builder,
  unchanged); QA `allocate.qa`: `mine-work-a`/`mine-work-b`.
  `qa_golden_check` — **0 drift** on all the references: the fixes touch only
  the working buildings, and their contribution is below the 1 % threshold (the
  maximum 0.664 % at `factory-work-b`), so no golden re-shot **was needed**.
* The artifacts: the headless frames — `game-client/qa-out/production/`,
  `game-client/qa-out/allocate/`; the Windows UI
  `max_app-1.1.0-windows-x86_64-ui` was rebuilt (see §25.5).

### 25.4 The deliberate divergences and open questions

* C++ does not animate the mines/plants over time; the full cycle is a port
  decision at the user's request. It uses only the tape's real frames (no
  invented sprites), is off at `dt = 0` and does not affect the
  simulation/CRC/save.
* **The open question (resolved by the DOS footage, §26):** for `MININGST` the
  `D_MINING.image_count = 16` block is 8 *clan* `off`/`on` pairs (the frames
  0/1, 2/3, … 14/15; the clan logos), not a per-frame animation of one mine;
  after them come 8 drilling particle frames (16…23). The footage showed that
  in idle the body is static (frame 0, powered — `+1`), and the frames 16…23
  are the **complex connectors**, drawn by the `connectors` mask (not "always 8
  particles"). The mine cycle was cancelled, the drill frames 1..15 are off via
  the `render::MINING_DRILL_FRAMES_ENABLED` constant until the active mining
  footage.
* The visual clocks run by `dt`, not by the simulation tick number: in the
  interactive mode `local_update` runs every frame, so the tempo matches C++
  (~30 Hz for `ProcessOrderSentry`), and the `anim` QA command can change only
  the frame without touching the match state.

### 25.5 The Windows UI artifact (rebuilt)

`cicd/scripts/build-windows-ui.ps1` (MSVC + SDL3 from vcpkg, the
`sdl-vcpkg,sound` features), the `bin/release/max_app-1.1.0-windows-x86_64-ui`
package:

* `max-brh.exe` — 6,441,472 B, sha256
  `91d10f26284efe47e1589690be3872c9cbafa2b4dfd149d4ad425791679bbe88`
  (PE32+ x64, Subsystem=2, `--help` worked);
* the zip — sha256
  `0da39fcddae96727664d50cc7091662d58b5cf0d7865ec94fdc035ee30621731`;
* next to it `SDL3.dll`, `README.txt`, `LICENSE`, `CHANGELOG.md`, `SHA256SUMS`.


---

## 26. The palette cycles, the static mine body and the connectors — **done** (2026-11-19)

By the DOS footage results (`origins/max-original-dasm/formats/unit-animation.md` §7)
the building animation was redone: the body frames no longer flip, the beacon
blinking is done by the **palette cycles**, and the mine's "particle" and
`POWGEN` "smoke" frames are the **complex connectors**.

### 26.1 What the footage showed (and what was clarified at the port)

| Question | Answer |
|---|---|
| The mine beacons | The `image_base + 1` frame contains 4 pixels in the **13–16** slots, a few more in **21–24**. The in-game window palette is `FRAMEPIC` (the 0–63/160–255 slots) + `.WRL` (64–159); `FRAMEPIC[13..16]` = yellow/orange/red/orange. `World::InitColorCycles` rotates 13–16 @6 fps → the 166.7 ms phase, the full 666.7 ms cycle. The drill indicator — the 21–24 slots, the same 6 fps (dark/orange/black; the AVI shows a red flash in this zone) |
| The mine body | Static: powered off — `image_base`, powered — `+1`; over ~118 s not a single `0 → 1 → … → 15` transition (§7.2) |
| The mine's "8 particles" | The frames **16…23** = `D_MINING.connector_image_base = 16`, `connector_image_count = 8`. These are connectors: drawn by `UnitInfo::RenderWithConnectors` by the `UnitInfo::connectors` mask. In a dense base all 8 bits are set on the mine — hence "all 8 at once" (§7.1). The frame hot points exactly match the sides: `(35,63)` — north-left, `(-43,35)` — east-top etc. |
| The `POWGEN` "4 smoke puffs" | The frames **2…5** = `D_SMLBLD.connector_image_base = 2`, `connector_image_count = 4` (the N/E/S/W pipes). **A clarification:** the "smoke" in §7.3 is the **engineer's selection frame** (`proof/powgen_smoke.png` — two crops with `Mk I Engineer 1` and the selection corners), not smoke; the real `POWGEN` in the f4 capture stands at (276,308) and its pipes do not animate. There is no smoke animation in the game data |
| The 1..15 "drill" frames | **There are no drill frames** (§44): the 16 `MININGST` body frames are 8 clan `off`/`on` pairs (`image_base = (clan-1)*2`, `unitinfo.cpp:281-283`); all have the same alpha silhouette, only the emblems and palette indices differ. `render::MINING_DRILL_FRAMES_ENABLED` stays `false`: enabling it would recolor the mine into a foreign clan. The activity gives the 21–24 indicator palette cycle |

### 26.2 What was ported

* **`max_render::palette::{ColorCycle, COLOR_CYCLES, ColorCycles, rotate_palette,
  single_slot_value}`** — a verbatim port of `World::InitColorCycles`
  (`world.cpp:542`) and `World::UpdateColorAnimations` (`world.cpp:190`):
  11 ranges (9–12 @9, 13–16 @6, 17–20 @9, 21–24 @6, 25–30 @2, 31 @6, 96–102 @8,
  103–109 @8, 110–116 @10, 117–122 @6, 123–127 @6), the left/right rotation by
  `rotate_direction`, the special single slot 31 (the green channel
  `63 → 31 → 15 → 7 → 63`). The clocks accumulate `dt` per cycle and make as
  many steps as the periods fit (the same tempo, no rounding drift).
* **The application — render-only.** `App::color_cycles`/`App::cycle_palette`
  live outside the snapshot/CRC; `App::update_color_cycles(dt)` is called from
  `App::update_visual_units`, `App::animated_palette()` hands the snapshot to
  the unit drawing. `dt = 0` (QA/headless) resets the clocks — the palette is
  the original, the goldens do not drift.
* **The sprite system palette** (`Assets::system_palette`): the slots 0–63 and
  160–255 — `FRAMEPIC`, 64–159 — `.WRL` (the `.WRL` components truncated to 6
  bits, as `palette[i] / 4` in `World::ApplyPaletteAndTints`). Earlier the
  sprites drew with `COLOR.PAL`, where the slots 9–31 are magenta stubs: the
  beacons were invisible, and the pixels in these slots gave magenta artifacts
  (visible in the old `POWGEN` goldens). `COLOR.PAL` stayed the brightness
  table source.
* **The connectors** (`render::{CONNECTOR_FRAMES, connector_frame_indices,
  connector_mask_for, drawn_connector_mask}`): the exact
  `UnitInfo::RenderWithConnectors` order (N_L, N_R, S_L, S_R, E_T, E_B, W_T, W_B;
  the offsets 0, 4, 2, 6, 1, 5, 3, 7), the connector shadow from the same `S_*`,
  the anchor — as for the body (the frame hot point sets the side). The mask —
  `unit.connectors` (a simulation field, V70/CRC) ∪ the frame-computed copy of
  `UnitsManager_UpdateConnectors` (`units_manager.cpp:2051`), while
  `max_core::unit_order::update_connectors` is a stub. Nothing is written into
  the match state.
* **The mine**: the body — the static state frame (`POWER_ON` → `+1`, otherwise
  `image_base`); the frames 1..15 — not a drill, but the clan pairs (8 clans ×
  `off`/`on`), so `render::MINING_DRILL_FRAMES_ENABLED` (false) is not enabled —
  §44. The working plant cycle (`WORKING_BUILDING_ANIMATION_ENABLED`) was later
  removed as not matching the oracle (§39, §44).
* `UnitSpriteStats::connectors` — the diagnostics: how many connector pixels
  were drawn.

### 26.3 Tests and QA

* `max_render::palette` +7 tests: the `COLOR_CYCLES` table (the
  order/directions/111/166/500/125/100 ms), `dt = 0` does not move the palette,
  the 6 fps phase = +1 slot per 166 ms, the full 4-step cycle returns the 13–16
  slots, every cycle has its own tempo and direction (9 fps left), the slot 31
  (63→31→15→7), `from_rgb8`.
* `tests/building_animation.rs` (5): the mine beacons change color by `dt` and
  do not change at `dt = 0`, the body is static at any `dt`, `dt = 0` returns
  the frame byte for byte, the connectors by the neighbor mask (mine/POWGEN)
  and their absence at a lone building, the snapshot does not change.
* `tests/building_frames.rs` (9): the mine is static (all `work_step` → `+1`/0,
  the clan shift), the 8 `D_MINING` connectors in the C++ order, the 4
  `D_SMLBLD` pipes, a plant with a queue still flips 2 frames, `RADAR` 16.
* QA: all 14 `qa_run` scripts — PASS; `qa_golden_check` — **0 drift after the
  re-shot**: 35 frames in `allocate` (3), `production` (15), `move-input` (6),
  `unit-menu` (4), `upgrade`/`research` (2), `research-help` (5) were updated —
  a 0.21–0.42 % pixel change (the beacons + the `POWGEN` pipes + the fixed
  palette of the slots 2–31), below the 1 % threshold, but re-shot deliberately.
  The docker gate `bash cicd/ci.sh` — **CI OK in 871 s**, all 4 stages PASS; in the
  container `qa_golden_check` gives **0 pixels** on all sets (the re-shot
  reproduces on Linux byte for byte), the soak `soak-100`/`soak_headless` (120
  turns) — PASS, the RSS stable (+156 KiB).
* The artifacts: the headless frames — `game-client/qa-out/allocate/mine-work-a.png`,
  `qa-out/production/factory-work-a.png`; Windows UI — see §26.4.

### 26.4 The artifacts

* **Headless, the palette cycle phases:** `cargo run -q -p max_app
  --no-default-features --example building_cycles -- qa-out/building-cycles`
  saves 5 640×480 PNGs: `mine-phase-0-static.png` (`dt = 0`, the static frame)
  and `mine-phase-1..4.png` (the 6 fps steps). Every phase changes 251 pixels
  (the mine beacons 13–16 + the drill indicator 21–24 + the `POWGEN` lights),
  the 4th phase is byte-equal to the static frame, `dt = 0` — too. The scene
  deliberately puts `POWGEN` right next to the mine: the `D_MINING`/`D_SMLBLD`
  pipe connectors are visible.
* **Headless, QA:** `game-client/qa-out/allocate/mine-work-a.png` — a powered mine:
  4 corner beacons and the `image_base + 1` body;
  `qa-out/allocate/allocate-selected.png` — `POWGEN` with the pipes.
* **Windows UI:** `cicd/scripts/build-windows-ui.ps1` (MSVC + SDL3 from
  vcpkg) → `bin/release/max_app-1.1.0-windows-x86_64-ui`: `max-brh.exe` —
  6,442,496 B, sha256
  `10e9e30e75e943d00a66aa26515d2dbbf0f77c76c49b23bbd611b4684893defc`
  (PE32+ x64, Subsystem=2, `--help` — OK); the zip — sha256
  `a85555e2f6ba17d6f6c1a943a1f6306dcecfd33335b708662d42201cac0487b6`.
* **Windows headless** (`cicd/scripts/build-windows.sh --no-wine`,
  mingw-w64 x86_64-pc-windows-gnu, `--no-default-features`): `max-brh.exe` —
  10,702,092 B, sha256
  `5f6f89f73cc056d2099cd5288a6659b37c06151eb29cf4af24845bdf1dbac01b`
  (PE32+ console, Subsystem=3, without the mingw runtime); the zip — sha256
  `855ea275ef4f38d109be73fb3a63190b7e0656dc922008638ee9e4ab89066038`.
  The summary hashes — `bin/release/SHA256SUMS-1.1.0.txt`.

## 27. The Preferences/Setup dialog (`OptionsMenu`) — **done** (2026-11-19)

**The oracle.** `origins/max-cpp-port/src/menu.cpp:2325` `menu_preferences_window(team)`
→ `OptionsMenu(team, PREFSPIC).Run()` (the panel `Preferences` button,
`GameManager_MenuClickPreferencesButton`, `game_manager.cpp:3918`);
`menu.cpp:2331` `menu_setup_window()` → `OptionsMenu(PLAYER_TEAM_RED, SETUPPIC)`
(the main menu `Setup` item). The layout and behavior — `optionsmenu.hpp/.cpp`,
the defaults — `settings.cpp` (the `SETUP`/`PREFERENCES`/`OPTIONS` sections),
`IniPreferences` — `save.md` and `saveload.cpp:547/920`.

**The window.** Both versions draw with the one `PREFSPIC` panel 400×422;
`Window(id)` in C++ centers it: `ulx = (640−400)/2 = 120`, `uly = (480−422)/2 =
29`. The title — `GNW_TEXT_FONT_5` at (108,12) 184×17 in green (`COLOR_GREEN`),
the text `Setup` (`_(7013)`) or `Preferences` (`_(f70f)`). The bottom row
buttons: `Done` — `PRFDNE_U/D` 62×23 at (215,383), `Cancel` — `PRFCAN_U/D` at
(125,383), `Help` — `PRFHLP_U/D` 25×23 at (188,383); the captions — `FONT5`,
`Fonts_GoldColor (165,175,199)` (in the constructor `Text_SetFont(FONT5)` is set
before the buttons are created). In the game the dialog is modal
(`OptionsMenu::Run` blocks the loop), so `App::local_update` does not run, and
the map/panels get no input.

**The layout** — verbatim `OptionsMenu::Init`: `window_uly` starts at 20, a
section adds `+20`, every option at `ulx = 25` — `+20`, `LABEL` after the draw
subtracts `20 − (Text_GetHeight() + 3) = 7` (`FONT5` — 10 px); the hidden
controls take no row. `SETUPPIC` exits at the `preferences` section, so the menu
has only the setup part; `PREFSPIC` shows setup + preferences + options (the
debug `invalid` section is not ported). The controls: the `Text_TextBox` caption
(`ulx`, `uly`, 185×20), the `PRFSLIT` groove 57×3 at
`x = ulx + Text_GetWidth(caption) + 10`, `y = uly + 8`, the `PRFSLIDE` slider
14×17 at `x = track + value·57/max − 7`; the `UNCHKED`/`CHECKED` checkbox 18×17
at `(ulx, uly)`, the caption at `(ulx+25, uly−2) 155×24`; the `PREFEDIT` field
60×19 (`PREFNAME` 187×17 for the name) at
`(ulx + width(caption) + 10, uly + (20−h)/2)`, the value centered in the `0xA2`
color.

**The options (all from the original).** `setup`: `Volume:`, `Enhanced graphics
(requires 16MB)` (Setup only), `Music`/`Disable Music`, `FX`/`FX Disabled`,
`Voice`/`Voice Disabled`, `Video`/`Disable Video`, `Auto-Save Enabled`,
`Host Address:`/`Host Port:` (Setup only), `Player Name:`. `preferences`:
`Animate Effects`, `Click to Scroll`, `Double Unit Steps`, `Track Selected
Unit`, `Halt movement when enemy is detected`, `Auto-Select Next Unit`, `Scroll
Speed`. `options`: `Turn Time:`/`End Turn Time:` (an int edit),
`Play Mode: %s`, `Computer Player(s): %s`, `Game ends at %i %s.` (read-only).
The captions — `language.json` (en-US), the defaults — `settings.cpp`.

**What really acts.**
* `effects` ("Animate Effects") — `App::update_unit_animations` does not flip
  the builder frames, the `ANIMATED` buildings (`RADAR`) and the working
  plants; `render::unit_frame_index_with_animation` receives `effects = false`,
  the frame is static — as `units_manager.cpp:2857/3030` and
  `unitinfo.cpp:5057`. The palette cycles (the beacons) are not gated by
  `effects` in C++ and keep running (checked `World::UpdateColorAnimations`,
  `game_manager.cpp:5161`).
* `disable_fx` ("FX Disabled") — the SFX sound on/off: `AudioPlayer::set_enabled`
  (in C++ `HaltSfxPlayback`); `fx_sound_level` — the volume
  (`AudioPlayer::set_volume`, `AUDIO_TYPE_SFX2`).
* `auto_save` — `App::autosave` (slot 10).
**Since B4 (2026-11-20) acting** (see §34): `click_scroll`, `quick_scroll`,
`fast_movement`, `follow_unit`, `auto_select`, `enemy_halt`,
`Turn Time`/`End Turn Time`, `Player Name`.
**What is only stored** (explicitly marked, not applied in the game):
`disable_music`, `disable_voice`, `disable_movie` and the Music/Voice/Video
levels (there is no music/voice/video in the sound layer), `enhanced_graphics`
(the render is always "enhanced"), `host_address`/`host_port` (the network is
set by the CLI).

**Saving.** `IniPreferences` (7 × `signed int`: `effects`, `click_scroll`,
`quick_scroll`, `fast_movement`, `follow_unit`, `auto_select`, `enemy_halt`)
writes into `SaveMeta::ini_preferences` at the match creation
(`save_meta_for_local_game_with`) and at every save/autosave
(`App::sync_save_meta`, as `SaveLoad_Save`); at a V70 load it applies back
(`SaveLoad_Load`, `saveload.cpp:920-934`). The full set — in `preferences.ini`
next to the saves (`<save_dir>/preferences.ini`, the analog of `settings.json`
in `FilePathGamePref`); the interactive client reads it at the start, QA — no
(the determinism).

**The `Cancel` difference from C++.** `OptionsMenu::ProcessKeyPress` at `Esc`
rolls back only the volumes and `disable_music/fx/voice/movie`
(`last_rest_state`), while the other checkboxes are already written into
`settings` and stay until the restart (but are not saved until `Done` is
pressed). Here `Cancel` returns the **whole** open snapshot — the behavior is
predictable for the player and matches the displayed state; `Done` is the only
write path of `preferences.ini`/`IniPreferences`.

**The check.** QA `preferences.qa`: `menu setup` → `SETUPPIC`,
`prefs open/toggle/set/done/cancel/help`, `assert prefs=…`, `prefs-value
NAME=N`, `prefs-effects/sound/audio`, `save_v70`; golden `golden/preferences`
(`main-menu`, `setup-dialog`, `prefs-dialog`, `prefs-effects-off`) — 0 drift.
Unit/integration: `max_app::preferences` (9 tests: the `PREFSPIC`/`SETUPPIC`
layout, the clicks/keyboard, `IniPreferences`, the file) and
`tests/preferences.rs` (6: opening from the menu and from the game, the
modality, `effects=off` → the static `RADAR` frames, the sound flag →
`AudioPlayer`, `IniPreferences` in the V70 round-trip, Cancel).

**The artifacts (2026-11-19).**
* **Windows UI:** `bin/release/max_app-1.1.0-windows-x86_64-ui.zip` — sha256
  `42f7be834946cf9dbecfea8e7f5557db4d402936d930f56debbfe664cfb68f15`;
  `max-brh.exe` 6,597,120 B, sha256
  `edcda45d00d0a99093e2367eeddf630d135eff046e9a2865748aeb3845caef57`
  (PE32+ x64, Subsystem=2, `--help` OK).
* **Windows headless:** `bin/release/max_app-1.1.0-windows-x86_64.zip` — sha256
  `bee54053dbc1230eb5e6bb9e282f1b9e03e57e5bcac1ab911007e65200dbc2d7`;
  `max-brh.exe` 10,867,626 B, sha256
  `54a8fefe4199d1ad4343f26fdc0eb048edc5c233693780dfe51735331103f0a5`
  (PE32+ console, Subsystem=3).
* The live test `cicd/scripts/ui-test-prefs.ps1` (an interactive desktop
  is needed; in the agent's headless session the `CopyFromScreen` screenshot is
  black — not counted as evidence).

## 28. The 1:1 completion, the instant slab and the builder hint — **done** (2026-11-19)

**The oracle.** `origins/max-cpp-port/src/unitinfo.cpp:3440` `UnitInfo::SpawnNewUnit`,
`:4122` `PrepareConstructionSite`, `:4414` `PositionInTape`, `:4488`
`ReturnToConstructionSite`; `units_manager.cpp:4183` `UnitsManager_BuildingReady`,
`:2908` `ProcessOrderActivate`, `:3407` `ActivateEngineer`, `:1945`
`SetNewOrderInt`; `taskcreatebuilding.cpp:912` `Activate`, `taskactivate.cpp:104`
`TaskActivate::Activate`; `game_manager.cpp:7893/8038`
`DrawBuilderUnitStatusMessage`/`DrawUnitStatusMessage`;
`message_manager.cpp:144/206` `DrawMessage`/`DrawMessageBox`;
`unitinfogroup.cpp:59` `IsRelevant`; `aiplayer.cpp:2828` `CheckEndTurn`;
the texts — `language.json` (`ee24`, `cdf8`, `af4a`, `276c`, `1200`, `74d3`,
`8c62`).

**The construction completion order (before → after).** Earlier:
`spawn_new_unit` immediately expanded the building (`ScaleUnit(EXPAND)`),
removed the tape and put the builder into `ORDER_AWAIT` — the builder stayed in
the 2×2 area and was overlapped by the building. Now — verbatim per C++:

1. `SpawnNewUnit` (`unitinfo.cpp:3520-3550`): the building
   `UnitsManager_DeployUnit(constructed, team, nullptr, tape.grid)`; then
   `utility_unit->SetParent(this)` + `this->SetParent(utility_unit)` (mutual
   parents), `SetOrderState(building, ORDER_STATE_BUILDING_READY)` through
   `SetNewOrderInt(building, ORDER_IDLE, …)`. In the port: the building gets
   `orders = Idle`, `state = BuildingReady`, `prior_orders = Await`,
   `parent_unit = builder`; the builder — `orders = Build`, `state = UnitReady`,
   `build_time = 0`, `build_list.Clear()` (`if (!path)`). The building is **not
   drawn** (`IsRelevant` skips `ORDER_IDLE`), the tape/cones/slab are in place.
2. `TaskCreateBuilding::Activate` → `TaskActivate`: `move_to` = the first
   passable cell around the building (`position = (grid_x − 1, grid_y +
   unit_size)` and the `DIRECTION_OFFSETS[0,2,4,6]` walk by `unit_size + 1`
   steps), then `SetNewOrder(builder, ORDER_ACTIVATE,
   ORDER_STATE_IN_TRANSITION)`. In the port this is done by
   `unit_order::start_leaving_site` from the branch
   `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` (C++ for the player waits for a click
   into the highlighted cell, `DrawMap_RenderBuildMarker`, but the window is one
   tick; the port activates right away, so the behavior does not depend on the
   player's actions).
3. `ProcessOrderActivate`/`IN_TRANSITION` for `CONSTRCT` →
   `ORDER_AWAIT_TAPE_POSITIONING`/`ORDER_STATE_TAPE_POSITIONING_DEINIT`;
   `PositionInTape`: the `Paths_UpdateAngle` turn to `GetTargetUnitAngle` (for
   `DEINIT`/`LEAVE` — by `move_to`, four diagonal corners), then four 8 px
   ticks (`OffsetDrawZones`); at the completion `RestoreOrders` and
   `grid_x = x / GFX_MAP_TILE_SIZE` — the cell is recomputed from the pixel
   position (the 32 px entry + the 32 px exit), so the builder stays on the
   tape's cell but closer to the target.
4. `ActivateEngineer`: `Access_DestroyUtilities(builder.grid, …)` (the
   tape/cones), the `prior = AWAIT` and `ORDER_MOVE`/`INIT` orders to the exit
   cell; the path is laid by `Paths_RequestPath`, then the regular
   `UnitInfo::Move`.
5. `UnitsManager_BuildingReady` (every tick for a building in
   `ORDER_IDLE`/`BUILDING_READY`): if the builder is outside the building
   footprint (2×2, `GetBounds`) — `Access_DestroyUtilities` over the four cells
   (`remove_slabs = false` ⇒ the slab stays), `RestoreOrders`,
   `scaler_adjust = 4`, `SetParent(nullptr)`, `ScaleUnit(EXPAND)` — the building
   "grows" over 4 ticks, `Access_UpdateMapStatus`. While the builder walks
   (`ORDER_MOVE` not in `EXECUTING_ORDER`) — the building waits. The port
   repeats this in `unit_order::building_ready`, including
   `ReturnToConstructionSite` for a builder that returned into the footprint
   (without speed it does not repeat — otherwise a live-lock), and the building
   destruction if the builder died on the site.

**The instant slab.** `PrepareConstructionSite` places `LRGSLAB` at the order
moment; in C++ `StartBuilding` goes on the next tick (`GameManager_PathBuild` →
`BuildOrder` → `ORDER_BUILD`/`INIT`), so the one-tick difference is not
observed. In the port the "map click" path (`build place` → the 08/P4 packet)
applies right away (`events::apply_command`), so the site is placed right
there: `LRGTAPE` + `LRGCONES` + `LRGSLAB` (the slab frame from
`Randomizer_Generate(image_count)`) are visible on the confirmation frame,
without `tick`. `start_building` on the next tick is idempotent
(`deploy_construction_site` checks the tape on the cell).

**The builder hint.** `GameManager_UnitSelect`/`ClickUnit` →
`GameManager_DrawUnitStatusMessage` → for `ORDER_BUILD`/`CLEAR`/
`HALT_BUILDING*` → `GameManager_DrawBuilderUnitStatusMessage` →
`MessageManager_DrawMessage(MESSAGE_BOX_INFO, MESSAGE_BOX_MODELESS)`:
* `ORDER_STATE_UNIT_READY`, a mobile one — "Finished building %s.  To move the %s
  out of the construction site, click on a square with a symbol in it."
  (`_(276c)`), a plant — `_(1200)`/`_(74d3)`/`_(8c62)` (by the building kind);
* `ORDER_HALT_BUILDING*` — "Was building %s, with %i turns to completion."
  (`_(cdf8)`);
* otherwise — "Currently building: %s.
Turns to completion: %i." (`_(ee24)`), where the turns are counted by
  `UnitInfo::GetTurnsToBuild` (the port — `production::turns_and_consumption`);
* `BULLDOZR` — "Number of turns to clear site: %i." (`_(af4a)`).

The window — at the map area start: `(map.ulx, map.uly + 10)`, the width = the
longest line + 20, the height `20 + 10·rows`, the word wrap
(`MessageManager_WrapText(text, width − 20)`); the background — the
`MESSAGE_BOX_INFO` darkening table (`max(7, c/4)·31/63` and the nearest palette
color), the text — `GNW_TEXT_FONT_5` with the outline/shadow. It lives until a
map click/selection change (`MessageManager_ClearMessageBox`), as in C++.

**The turn-8 hang.** The cause — not the construction, but the AI turn end:
`AiPlayer::CheckEndTurn` used the static check
`TaskManager::has_pending_work` ("there are unfinished tasks"), and the
`CreateBuilding` task waited for a builder that ran out of the turn's speed, so
the AI turn did not close (the QA ran 12,000 frames until turn 8's `end_turn`).
Now `tasks_pending` is the same flag as in C++: `Ai_SetTasksPendingFlag` from
`UnitsManager_ProcessOrder*`, `UnitInfo::ExecuteMove`, `PositionInTape`; the
reset — `Ai_ClearTasksPendingFlags` at the `UnitsManager_ProcessOrders` start.
The port-specific flag calls ("build: delayed tasks", "Building ready") were
removed — C++ has none.

**The check.** QA `production.qa`: `assert site=large`/`site=drawn` right after
`build place` (the instant slab, `shot build-placed`), `assert hint=Currently
building: Training Hall` + `assert hint=Turns to completion: 9` (`shot
build-hint`), after 10 turns — `assert build-ready=yes` + `assert
builder=inside` + `assert site=large` (`shot build-done-waiting`), `tick 1` →
`assert unit-order=activate` (`shot build-done-leaving`), `tick 16` →
`assert builder=outside` + `assert site=none` + `assert build-ready=no` (`shot
build-done`); the turn-8 `end_turn` — 516 frames instead of 12,000. Golden
`production/` re-shot (22 frames, including the five new ones), 0 drift;
`research.qa` and `research-help.qa` got the `tick 30` +
`assert build-ready=no`/`builder=outside` before selecting the finished center,
their goldens re-shot. UNIT: `max_core/tests/production.rs`
(`completion_waits_for_the_builder_to_leave_before_the_building_appears`,
`completion_sequence_is_deterministic`) and `max_app::buildsite`
(`tape_center_offset` for DEINIT/LEAVE). SOAK: `soak-100.qa` (100 turns, 17,123
frames) and `soak_headless --turns 120` — PASS.

**The artifacts (2026-11-19).**
* **Windows UI:** `bin/release/max_app-1.1.0-windows-x86_64-ui.zip` — sha256
  `1980087878ff65440f429217c3de5d22365e36a9d9daa5f4f997a6a2891dcf70`;
  `max-brh.exe` 6,628,864 B, sha256
  `32fb612c08f173ffe2631c4a76181d05f1dc8bdce89de53fb7f96b4d5e8820a9`
  (PE32+ x64, Subsystem=2 GUI, SDL3.dll next to it; the build
  `cicd/scripts/build-windows-ui.ps1`, MSVC+vcpkg, `--help` OK).
* **Windows headless:** `bin/release/max_app-1.1.0-windows-x86_64.zip` — sha256
  `451bab19510943621cfe987731563b9659c9bffe1ae8bc9a507fe986ed562b63`;
  `max-brh.exe` 10,861,522 B, sha256
  `743364ffeff523f986cc81c7de25ac2e95111bd7b7213fb068cb7b2e2b38e1f3`
  (PE32+ x64, Subsystem=3 console; the build
  `cicd/scripts/build-windows.sh --no-wine`).
* The CI gate `bash cicd/ci.sh` — **successful** (799 s): the steps 1/4 (cargo
  check+test: default/sound/no-default), 2/4 (Horizon), 3/4 (15 QA scripts + 9
  golden checks), 4/4 (soak-100 + soak_headless). No live interactive window run
  in this session (the agent's headless session: `CopyFromScreen` gives a black
  frame — not evidence); the visual part is confirmed by the QA/golden frames.

## 29. X-FER (`TransferMenu` + `ProcessOrderTransfer`) — **done** (2026-11-19)

The command menu's `x-fer` item was gray: the mechanic was neither in the UI nor
in the core. Now the transfer is 1:1.

| What | C++ | Port |
|---|---|---|
| the menu item | `UnitsManager_Popup_InitCommons` (`units_manager.cpp:550`): the `RAW..GOLD` cargo, the order ≠ `CLEAR`/`BUILD`, `pressed = cursor == 3` | `unitmenu::init_commons` — without `.disabled`; the pressed state sets in `App::open_unit_menu` from `HudState.cursor_mode` |
| the handler | `UnitsManager_Popup_OnClick_Transfer` (`:518`): the `cursor = 3` toggle, `targeting_mode/enter_mode = 0` | `activate_unit_menu_item` — the same (the field in `HudState`) |
| the target choice | `GameManager_TransferCargo` (`game_manager.cpp:4634`): the target is not `ORDER_DISABLE`; at an equal cargo — the target itself, otherwise `GetUnitWithCargoType(complex, cargo)` for a stationary complex building; `SetParent` | `transfermenu::resolve_target` + `App::open_transfer_menu` (the parent sets right away, as C++) |
| the window | `TransferMenu` (`transfermenu.cpp:148`): `XFERPIC` 308×162 at the `WINDOW_MAIN_MAP` center (249,160) | `max_app::transfermenu`, the same coordinates (including the C++ borders: `(448−1−w)/2`) |
| the numbers/bars | `TransferMenu_GetUnitCargoInfo`: the complex (`Complex::GetCargoInfo`) for a foreign complex, otherwise `storage`/`ATTRIB_STORAGE`; `total = min(target_free, source)`; `source_free = min(source_free, target_materials)` | `TransferMenu::new`, `transfer_menu_cargo_info` (the core) |
| the bar | `LimitedScrollbar` (`scrollbar.cpp:298`): `zero_offset = −target_materials`, `give_max = total`, `take_max = −source_free`; the click `(w/2 + capacity·x)/w + zero_offset`, the `[zero_offset, free_capacity]` and `[take_max, give_max]` clips; the `LoadHorizontalBar` fill (the right `fill` px `SMBR*`) | `click_value`/`set_amount`/`adjust`/`bar_fill`/`draw_horizontal_bar` |
| the buttons | `XFRCAN/XFRHLP/XFRDNE` (82/147/174,125), `XFRLFT/XFRRGT` (17/278,89), the `XFRLFARO`/`XFRRTARO` arrow (141,43; `rest_state = total >= 0`) | the same rectangles/resources |
| the help | `Shift+/` → `HelpMenu_Menu("TRANSFER_SETUP")` | `HelpSection::Transfer`, `?`/`Shift+/`, after the close the X-FER window stays |
| the exit | `Done`/`Enter`/`KP_Enter` → the value, `Esc`/`Cancel` → 0 | `TransferAction::{Confirm,Cancel}`; `Enter`/`Esc`, the buttons |
| the order | `unit1->transfer_cargo = amount; SetNewOrder(ORDER_TRANSFER, INIT)` — the **08/P3** packet | `transfermenu::transfer_order` → `PayloadP3 { parent_unit, transfer_cargo }`, `App::confirm_transfer` |
| the execution | `UnitsManager_ProcessOrderTransfer` → `UnitInfo::ProcessTransfer` (`unitinfo.cpp:5294`): the sign sets the direction, `TransferRaw/Fuel/Gold`, at a `storage` shortage — `Complex::Transfer`, then `RestoreOrders` | `max_core::transfer::{process_transfer, transfer_cargo_kind, complex_transfer, transfer_cargo}`; `unit_order::process_order_transfer` re-reads the unit after the processor |
| the close | `~TransferMenu` → `EnableMainMenu(SelectedUnit)` → `MenuUnitSelect` removes `cursor/enter_mode` | `cancel_transfer`/`confirm_transfer` reset `HudState.cursor_mode`/`enter_mode` |

The port of `GameManager_GetUnitWithCargoType` —
`max_core::transfer::find_unit_with_cargo_type` (the `UnitsManager_StationaryUnits`
order); the "out of the complex" direction — `Complex::Transfer` distributes the
write-off over the buildings in the same order, so the result is deterministic.

**The tests.** `max_core::transfer::tests` (8: the `TransferCargo`
fill/drain/limit, `Complex::Transfer` in the list order and with the overflow,
`ProcessTransfer` both ways + `RestoreOrders`, `TransferMenu_GetUnitCargoInfo`);
`max_core/tests/transfer.rs` (12: the end-to-end transfer through `process_order`,
the `ADUMP/FDUMP/GOLDSM`=50 capacities, the mining → mine → warehouse flow, the
surplus loss, the fuel/gold without a warehouse, the determinism);
`max_app::transfermenu::tests` (10: the number/bar/click/key formulas, the
layout, `resolve_target` with the target substitution, the P3 order);
`max_app/tests/transfer.rs` (5: the item enabled, the window opens by a target
click and transfers 5/3, the cancel, the help, the window frame).

**QA.** `qa/scripts/xfer.qa` (1332 frames): the mine menu → `x-fer` →
a constructor click → the values/bar/`±1`/limit → the modality → `TRANSFER_SETUP`
→ `Done` (08/P3) → `tick 1` → `storage` 45 → the reverse `−3` → 42 → `Cancel`
without changes. Golden `qa/golden/xfer/` — `xfer-menu.png`,
`xfer-set.png`, `xfer-help.png`; `unit-menu-builder.png` re-shot (the x-fer item
became available).

## 30. The complex stock and the warehouses — **done** (2026-11-19)

`UnitInfo::UpdateProduction` in the port did not distribute the complex stock
over the warehouses (`// TODO(P3): moving the cargo from the complex into
storage`), and `Resupply`/`Reload` were stubs. So the mine production did not
reach `ADUMP`/`FDUMP`/`GOLDSM` and the capacity limit did not act.

| What | C++ | Port |
|---|---|---|
| the capacities | `ATTRIB_STORAGE` from `SC_ATTRI`: `ADUMP`/`FDUMP`/`GOLDSM` = **50**, `MININGST` = **25**, `CONSTRCT` = 60, `SPLYTRCK`/`FUELTRCK`/`GOLDTRIK` = 50 | the `BASE_UNIT_VALUES` table (already correct; pinned by the test `dump_capacities_match_cpp_attribute_storage`) |
| the production | `Access_UpdateResourcesTotal` (`access.cpp:912`): `Σ (Cargo_GetNetProduction(unit,false) + Cargo_GetInventory(unit))` over the complex's buildings | `max_core::alloc::update_resources_total` — unchanged |
| the warehouse distribution | `UnitInfo::UpdateProduction` (`unitinfo.cpp:3004`): `storage = min(complex.material, ATTRIB_STORAGE); complex.material -= storage` (and fuel/gold) | `GameState::update_production` — the new step 5 |
| the order | `ManageEconomy`: `OptimizeComplexes` (the recompute) → `UpdateProductions` (the distribution) → `Resupply` | `GameState::manage_economy` — the same order |
| the overflow | the remainder over the `ATTRIB_STORAGE` sum stays in the complex field and is lost at the next `Access_UpdateResourcesTotal` (a one-turn cache) | the same; the test `mining_overflow_is_lost_when_complex_capacity_is_exhausted` |
| without a warehouse | `raw` is limited by the mine's own warehouse (25), `fuel`/`gold` have nowhere to go — they are lost | the same; the test `fuel_and_gold_income_need_their_own_storage_buildings` |
| the rest of `UpdateProduction` | `COMMTWR` +5 team gold per turn, `GREENHSE` `++storage`/`++team_points`, a mobile builder pays in raw (`Cargo_GetRawConsumptionRate`) | implemented 1:1 (with the C++ condition about the AI difficulty `opponent >= MASTER` and `turns <= 1`) |
| the supply | `UnitInfo::Resupply`: `materials.raw > 0` → `ammo = ATTRIB_AMMO`, `Complex::Transfer(-1,0,0)`; `Reload` — the same | `GameState::resupply`, `process_order_reload` (through `complex_transfer`) |

**The tests.** `max_core/tests/transfer.rs::{dump_capacities_match_cpp_attribute_storage,
mining_income_is_pulled_into_the_mine_and_then_the_dump,
mining_overflow_is_lost_when_complex_capacity_is_exhausted,
fuel_and_gold_income_need_their_own_storage_buildings, storage_economy_is_deterministic,
transfer_cargo_kind_never_exceeds_storage_capacity}`;
`max_core::transfer::tests::transfer_cargo_kind_distributes_overflow_across_members`.
QA: `xfer.qa` asserts `unit-storage` before/after the transfer; `allocate.qa` —
that the per-turn production lands in the mine's `storage`
(`UnitInfo::UpdateProduction`), not staying in the complex cache.

**The deliberate limitations.** The building merge into a complex by the
connectors (`TestConnections`) is still not counted in the port (see §20): in
the QA and tests the complex is assembled explicitly. **A clarification
(2026-11-21, §40): the connector merge is already ported 1:1 — this paragraph
stays as the §30 historical record.** `ProductionManager_OptimizeProduction`
(the building power-off at a negative balance) stays a TODO —
`update_complex_resources` recomputes the stocks but does not manage the orders;
this does not affect the warehouse limits, which were the task's subject.

**The artifacts and gates (2026-11-19, X-FER + warehouses).**
* The CI gate `bash cicd/ci.sh` — **successful** (889 s): the steps 1/4 (`cargo
  check`+`test` default/sound/no-default; 343 `max_app` UNIT tests, 243
  `max_core`), 2/4 (Horizon), 3/4 (16 QA scripts, including `xfer.qa` — PASS
  1332 frames; 11 golden checks, including `golden/xfer` — 0 drift), 4/4
  (`soak-100` + `soak_headless --turns 120`: PASS, the RSS stable).
* **Windows UI:** `bin/release/max_app-1.1.0-windows-x86_64-ui/` —
  `max-brh.exe` 6,612,480 B, sha256
  `3a7994d531a2d469f2de6b89e26a89ce5e3250b3ae0eae81144bd4fa8e96bce9`;
  `max_app-1.1.0-windows-x86_64-ui.zip` sha256
  `d4cc8be4ddb2b4b1cef6cf0744ef8630aeae87742b8498f6a23c2f74858abcb3`
  (PE32+ x64, Subsystem=2 GUI, SDL3.dll next to it; `build-windows-ui.ps1`,
  MSVC+vcpkg, `--help` OK).
* **Windows headless:** `bin/release/max_app-1.1.0-windows-x86_64/` —
  `max-brh.exe` 10,928,081 B, sha256
  `540ad93caf80d1f5662c0998bcd6b61f56ac5303caa56c96dd7199d2fc7c9bd4`;
  `max_app-1.1.0-windows-x86_64.zip` (4,082,276 B) sha256
  `743114bbce67a3a1b5a9184b815114a5c116c183045425d03266704d3dffd56f`
  (PE32+ x64, Subsystem=3 console; `build-windows.sh --no-wine`).
* The oracles (`origins/max-cpp-port`, `origins/max-original`, `origins/max-original-dasm`) were not
  modified; `origins/max-original/save10.*`, which the QA save scenarios write into the
  data directory, were returned to the initial state.
## 31. A1–A3: the builder leaving by the player's order, the turn timer, the End Turn button — **done** (2026-11-20)

**The oracle.** `origins/max-cpp-port/src/unitinfo.cpp:3440` `UnitInfo::SpawnNewUnit`
(:3520-3592 — a mobile builder), `:4414` `PositionInTape`, `:4488`
`ReturnToConstructionSite`; `units_manager.cpp:2834` `ProcessOrderBuild`
(`:2891` `UNIT_READY`), `:2908` `ProcessOrderActivate`, `:3407`
`ActivateEngineer`, `:4183` `UnitsManager_BuildingReady`, `:1945`
`SetNewOrderInt`; `game_manager.cpp:6879-6890` (a player click → `ORDER_ACTIVATE`),
`:3977` `MenuClickEndTurnButton`, `:2407-2492` `GameManager_UpdateGui`,
`:7834-7883` the button captions, `:7860-7883` the baked End Turn caption,
`:2133-2223` `DrawTurnCounter`/`DrawTimer`/`DrawTurnTimer`, `:2241`
`DrawDisplayPanel`; `window_manager.cpp:104-105` (`WINDOW_TURN_COUNTER_DISPLAY`
468,2…528,22 and `WINDOW_TURN_TIMER_DISPLAY` 534,2…594,22), `:54`
`WINDOW_ENDTURN_BUTTON` 390,2…461,22; `button.cpp:392/419` `SetRestState`/
`SetCaption`; `drawmap.cpp:47-49/304-351/353-389` the build markers
(`BLDMRK1..5`, `DrawMap_RenderBuildMarker`, `DrawMap_RedrawUnit`);
`taskcreatebuilding.cpp:670/912` (`Activate`), `taskactivate.cpp:34-201`
(`TaskActivate_IsComplete`/`Activate`); `resourcetable.hpp:300-304`
(`ENDTRN_U`, `R_ENDT_D`, `G_ENDT_D`, `B_ENDT_D`, `W_ENDT_D`), `:260` `TIMER`;
`color.h:36-39` (`COLOR_RED` = 1, `COLOR_GREEN` = 2, `COLOR_BLUE` = 3);
`text.cpp:700-808` (`Text_TextBox` with `vertical_align = true`, `Text_TextLine`);
`fonts.cpp`/`TEXT_FONT_META` (`GNW_TEXT_FONT_5` = 10 px).

**A1. The builder leaves — only by the player's order.** In C++ `SpawnNewUnit`
(a mobile builder) places the building on the tape cell in `ORDER_IDLE`/
`ORDER_STATE_BUILDING_READY` (the building is **not drawn**:
`UnitInfoGroup::IsRelevant` skips `ORDER_IDLE`) and leaves the builder in
`ORDER_BUILD`/`ORDER_STATE_UNIT_READY`; the mutual parents —
`this->SetParent(&*utility_unit)` and `utility_unit->SetParent(this)`.
`UnitsManager_ProcessOrderBuild`/`UNIT_READY` does only
`if (unit->path) BuildNext else Animate` — **no leaving**. The player initiates
the leaving: `game_manager.cpp:6879-6890` — for a selected unit in
`ORDER_STATE_UNIT_READY` a cell click sets `move_to_grid` = the click cell and
`UnitsManager_SetNewOrder(ORDER_ACTIVATE, ORDER_STATE_IN_TRANSITION)`; for the
AI the same is done by `TaskCreateBuilding::Activate` → `TaskActivate`
(`taskactivate.cpp:104-167`: the first passable cell around the building,
`Access_IsAccessible(..., AccessModifier_SameClassBlocks)`). Then
`ProcessOrderActivate`/`IN_TRANSITION` → `AWAIT_TAPE_POSITIONING`/
`TAPE_POSITIONING_DEINIT` → `PositionInTape` (the turn to `move_to`, four 8 px
steps, the cell recompute `grid_x = x / GFX_MAP_TILE_SIZE`) → `ActivateEngineer`
(`Access_DestroyUtilities(grid, false, false, false, false)` — the tape and
cones, `ORDER_MOVE`/`INIT`) → `ORDER_MOVE`; `UnitsManager_BuildingReady` at the
builder's exit from the 2×2 footprint removes the utilities over the four cells
(`remove_slabs = false` — the slab stays), `RestoreOrders`,
`scaler_adjust = 4`, `ScaleUnit(EXPAND)`.

The port earlier activated the builder itself (the `ORDER_BUILD`/`UNIT_READY`
branch called `start_leaving_site`) — per the user this is not the original.
Now:

1. `unit_order::process_order_build`/`UnitReady` — as C++: only `path`/the
   animation, no order (30 ticks in the test do not reveal the building and do
   not remove the site).
2. `production::builder_awaiting_exit` — "the builder waits" (`ORDER_BUILD`/
   `UNIT_READY` + the parent building `ORDER_IDLE`/`BUILDING_READY`).
3. The player: `hud::build_builder_exit_order` (08/**P3**, `order = ACTIVATE`,
   `state = IN_TRANSITION`, `move_to` = the click cell, `parent_unit` = the
   building) from `ui::session_map_right_click` — before `build_move_order`, no
   path is built (C++ does not build it either). `App` shows the markers
   (`DrawMap_RenderBuildMarker`).
4. The AI: `ai::tasks::create::create_building_activate` sets
   `op_state = MOVING_OFF_SITE` and calls `unit_order::issue_builder_exit` (the
   `TaskActivate` equivalent, the target — `production::builder_exit_cell`);
   the task finishes when the builder left (as `taskcreatebuilding.cpp:847-854`).
   Without this a solo AI would wait for the "player" forever — the test
   `ai_builder_leaves_the_finished_site_and_the_building_appears`.
5. The `BLDMRK1..5` markers (`render::build_marker_cells` +
   `render::draw_build_markers`): the cells around the selected unit's
   **parent**, only the passable ones; the frame changes by the visual clocks
   (`BUILD_MARKER_FRAME_SECONDS` = 0.1 s; C++ — every 3 map draws, `dt = 0` in
   the QA — the static frame 0).

**A2. The turn timer.** C++ draws it through `GameManager_DrawTurnTimer`
(`mode = false` by default in `game_manager.hpp:60`) →
`GameManager_DrawDisplayPanel` (`MENU_DISPLAY_CONTROL_TURN_TIMER`): the
`WINDOW_TURN_TIMER_DISPLAY` window (534,2…594,22, 61×21), the `TIMER` resource
61×21, `Text_SetFont(GNW_TEXT_FONT_5)`,
`Text_TextBox(..., ulx = 0, uly = 0, width = 61, height = 21, color, true)`
(`horizontal_align = true`, `vertical_align = true` by default, `text.hpp:34-35`),
the text `sprintf("%2.2i:%2.2i", turn_time / 60, turn_time % 60)` — **the turn
time remainder** in minutes:seconds with the leading zeros (`%2.2i` — the
precision 2), the `0xA2` color, at `turn_time <= 20` — `COLOR_RED` (`0x01`),
including zero (the timer off). The value — `GameManager_TurnTimerValue`
(`GameManager_SyncTurnTimer`, `game_manager.cpp:5033`: whole seconds, once a
second); a computer turn starts at `settings["endturn"]`, but not below 45 s
(`game_manager.cpp:2426-2475`). The geometry was checked against the DOS
original frame (`build/anim-dos/avicap/f1/f_0001.png`, "01:41"): the ink
x 551…575, y 9…15 — matches the port pixel for pixel (the test
`panels::tests::timer_text_geometry_matches_the_dos_frame`). Earlier nobody
filled `PanelState::timer_seconds` — the panel always showed "00:00" in the
wrong color; now `App::turn_timer_seconds()` returns the live value (`ceil`),
including the AI turn.

**A3. End Turn pressed and captioned in the team color.** `GameManager_UpdateGui`
(`game_manager.cpp:2437-2481`) on a human turn calls
`GameManager_MenuClickEndTurnButton(true)`, on a computer turn —
`MenuClickEndTurnButton(0)`; the function (`:3977`) does
`CopyDown(R_ENDT_D + GameManager_ActiveTurnTeam)`, `Disable/Enable` and
`SetRestState(!rest_state)`, i.e.: **a human turn** — the released `ENDTRN_U`
with the `FontColor(0xA0, 0xA2, 0xE6)` caption (`:7836-7839`), **a computer
turn** — the pressed `R_ENDT_D/G_ENDT_D/B_ENDT_D/W_ENDT_D` (for the gray team
`0xFF`) with the baked "End Turn" caption `FontColor(team + 1, team + 1, 0x3F)`
(`:7860-7883`). In hot-seat both humans have the button released;
`TEAM_TYPE_REMOTE` does not change the state (in the port it shows released —
see the limitations). The implementation: `panels::end_turn_pressed`/
`end_turn_caption_color`, `Panels::end_turn_down` (`R_ENDT_D..W_ENDT_D`),
`draw_caption_colored` (the caption position `x = (72 - (Text_GetWidth + 1)) / 2`,
`y = (21 - 10) / 2` — as `Button::SetCaption` and `Text_TextBox` with the
centering).

**The check.** QA: `production.qa` — the completion → `assert build-ready=yes` +
`builder=inside` + `site=large` (the `build-done-waiting` frame with the
markers) → `move near` (the **player's** order) → `assert unit-order=activate`
(the `build-done-leaving` frame) → `tick 12` → `assert builder=outside` →
`tick 16` → `assert site=none` + `build-ready=no` (the `build-done` frame);
`research.qa` and `research-help.qa` got `select type Constructor` + `move near`
before the ticks; `ai-turn.qa` (new, was declared in `ci.sh` but absent) —
`assert endturn=normal` (my turn) → `click 426 12` → `tick 1` →
`assert team=GREEN` + `assert endturn=pressed` + `wait 2000` →
`assert endturn=normal`/`team=RED`/`turn>=2`, the frames
`ai-turn-human-normal`/`ai-turn-ai-pressed`/`ai-turn-human-again` (in the AI
turn frame: the pressed button with the **green** caption and the **00:45**
timer). The new assert `assert endturn=pressed|normal` (`panels::end_turn_pressed`
— the same function that draws the button). UNIT: `max_core/tests/production.rs`
(`completion_waits_for_the_builder_to_leave_before_the_building_appears` — 30
wait ticks without an order, then `issue_builder_exit` and the reveal;
`completion_sequence_is_deterministic`), `max_core/tests/ai_p6.rs` (the AI
leads the builder away and the building appears), `max_app/src/panels.rs` tests
(the timer format/color/geometry, `end_turn_*`), `max_app/tests/app.rs`
(`chrome_timer_shows_the_turn_timer_value_with_the_cpp_colors`,
`chrome_end_turn_is_pressed_with_the_team_color_on_an_ai_turn` — three phases,
`chrome_build_markers_are_drawn_around_the_finished_site`). Golden re-shot
(`--update`) for all sets: 87 references, including the new `golden/ai-turn`;
the repeated run — 0 drift.

**The deliberate limitations.** `TEAM_TYPE_REMOTE` in C++ does not touch the
button (the previous team's look stays); the port shows it released, because it
does not store the button state between the frames — in a network match the
opponent's turn runs as `Remote`, and the "pressed" look stays only for a
computer. The port does not model the network match's turn timer (in C++ it
lives in `Remote_UpdatePauseTimer`/`Remote_PauseTimeStamp`): the panel shows
"00:00" in `COLOR_RED` — exactly what C++ draws at `GameManager_TurnTimerValue
= 0`. The build markers blink by the visual clocks (10 frames/s), not by the C++
draw counter: the port's frame rate is not 30 Hz, at `dt = 0` the frame is
static (the goldens are deterministic).

**The artifacts and gates (2026-11-20, A1–A3).**
* The CI gate `bash cicd/ci.sh` — **successful** (1625 s; a cold cargo cache: the
  crates were re-downloaded and SDL3 built from source): the step 1/4 (`cargo
  check`+`test` default/sound/no-default), 2/4 (Horizon `cargo test
  --workspace`), 3/4 — **17 QA scripts** (`sp-full`, `hs-2`, `visual-screens`,
  `victory`, `production`, `save-load`, `upgrade`, `research`, `edge-cases`,
  `cargo-full`, `move-input`, `research-help`, `unit-menu`, `allocate`,
  `preferences`, `xfer`, `ai-turn` — all PASS; `production.qa` 5835 frames,
  `ai-turn.qa` 298) and **12 golden checks, 87 references, 0 drift** (visual
  15, production 27, upgrade 3, research 2, cargo 5, move-input 6,
  research-help 9, unit-menu 4, allocate 5, preferences 4, xfer 4, ai-turn 3),
  4/4 (`soak-100` — 49,484 frames, `soak_headless --turns 120` — 119,297
  frames, the RSS stable, PASS). Along the way `ci.sh` was fixed: it referenced
  `ai-turn.qa`, which was not in the tree (the 3/4 step would fail), and the
  file lay in the working directory with CRLF (WSL/Git Bash `set -o pipefail`
  → "invalid option name"); now the scenario exists and `*.sh` is LF again (as
  `.gitattributes` requires).
* **Windows UI:** `bin/release/max_app-1.1.0-windows-x86_64-ui/` — `max-brh.exe`
  6,646,272 B, sha256
  `d67e1e21f5b8e22aef950ed226e94bbe0ea865ae21e2c5d5e072fabb93c197fb`;
  `max_app-1.1.0-windows-x86_64-ui.zip` 3,596,564 B, sha256
  `c6c165cbae2455d2fc1583d2d2e04e12e0cc36789c1f71d6719be3af6eff6c5d`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it; `build-windows-ui.ps1`,
  MSVC+vcpkg, `--help` OK).
* **Windows headless:** `bin/release/max_app-1.1.0-windows-x86_64/` —
  `max-brh.exe` 10,913,045 B, sha256
  `b78405a01ceef7fafc4ad72c5d0fd804b88d30886f0044e979159736a80aee5e`;
  `max_app-1.1.0-windows-x86_64.zip` 4,078,385 B, sha256
  `a0771d65682436a231002427a6ceac4da57d04188bdb3d07c976ce584cd92092`
  (PE32+ x64, Subsystem=3 console; `build-windows.sh --no-wine`).
* The oracles (`origins/max-cpp-port`, `origins/max-original`, `origins/max-original-dasm`) were not
  modified; `origins/max-original/save10.*`, which the QA save scenarios write into the
  data directory, were returned to the initial state.

## 32. A4–A9: the constructor at the tape center, the build markers, the resource knowledge, RADAR, the selector — **done** (2026-11-20)

**The oracle.** `unitinfo.cpp:281-294` (the constructor's
`image_base`/`image_index`/`image_index_max`), `:1301` `SetPosition`,
`:3440-3592` `SpawnNewUnit`, `:3536-3592` a mobile builder, `:3783-3794`
`RestoreOrders`, `:4414-4483` `PositionInTape`, `:4488`
`ReturnToConstructionSite`, `:5056-5092` `Animate`; `units_manager.cpp:1945-1975`
`SetNewOrderInt`, `:2412-2421` the starting orders (`RADAR` → `ORDER_SENTRY`),
`:3029-3041` `ProcessOrderSentry`, `:3120` `ProcessOrderIdle` → `:4183-4252`
`BuildingReady`; `drawmap.cpp:47-49` `DrawMap_BuildMMarkDelayCounter`/
`DrawMap_BuildMarkImages`, `:293-302` `DrawMap_Callback1`, `:304-337`
`DrawMap_RedrawUnit`, `:339-351` `DrawMap_Callback2`, `:353-390`
`DrawMap_RenderBuildMarker`, `:781-834` `DrawMap_RenderUnit` (+
`GameManager_DrawUnitSelector`), `:1065-1096` `DrawMap_RenderSurveyDisplay`,
`:1098-1170` `DrawMap_RedrawDirtyZones`; `game_manager.cpp:222`/`:1189-1192`
`GameManager_MarkerColor`, `:744-836` `GameManager_DrawUnitSelector`,
`:991-995` `GameManager_RenderSurveyIndicator`, `:3985-3990`
`MenuClickSurveyButton`, `:7165` `GameManager_IsSurveyorSelected`;
`access.cpp:341-351` `Access_IsSurveyorOverlayActive`, `:762-768`
`Access_UpdateMapStatus`, `:950-984` `Access_GetModifiedSurfaceType`;
`survey.cpp:32-82` `Survey_RenderMarker`, `:84-121` `Survey_SurveyArea`,
`:123-155` `Survey_RenderMarkers`; `enums.hpp:40-43` `HASH_TEAM_*`,
`:105-145` `ORDER_STATE_*`; `unitinfogroup.cpp:59-71` `IsRelevant`; the
resources `BLDMRK1..5` (62×62, hotspot 31,31), `RAWMSK*`/`FUELMK*`/`GOLDMK*`
(38×38, hotspot 19,19), `D_RADAR` (`image_base = 0`, `image_count = 16`, the
connectors 16..19).
**A4. The builder at the tape center.** C++ `PositionInTape` moves the
builder's `x`/`y` by 8 px × 4 ticks to the 2×2 center and **does not return**
them: `SpawnNewUnit` moves it into `ORDER_BUILD`/`UNIT_READY`, but the pixel
stays at the center; the first reset — `TAPE_POSITIONING_DEINIT`/`LEAVE` by the
player's order (a click, A1). The port's `buildsite::tape_center_offset` for
`UNIT_READY` returned `0`, the sprite jumped to the site corner (the
`build-done-waiting` frame before the fix). Now `BUILD_IN_PROGRESS`, `UNIT_READY`
and `ACTIVATE`/`IN_TRANSITION` hold `(±32, ±32)`, and `ACTIVATE`/
`BUILD_IN_PROGRESS` (the state already after the exit) — `0`.

**A5. The `BLDMRK1..5` markers.** The check: C++ draws 12 cells **around** the
2×2 site (the start `(parent.x − 1, parent.y + 1)`, for a building `+1` by `y`,
N/E/S/W by 3 cumulative steps, only the passable ones), the 62×62 picture with
the hotspot (31,31) at the cell center, the frame changes every 3 map draws (5
frames). The port matched by the cells; the exact cell-set test was added and
the guarantee that the site's own cells are not marked. `build-done-waiting`
after A4/A8 shows a ring around the site, and at its center — the builder with
the selection frame.

**A6. The resource knowledge.** `Survey_SurveyArea` is called from
`Access_UpdateMapStatus` for `SURVEYOR`/`MINELAYR`/`SEAMNLYR`/`COMMANDO` when
adding the coverage. The `grid ± 1` walk, `AIR` is skipped, **only `SURVEYOR`**
sets `CargoMap |= hash_team_id` (`|=` — the knowledge is not removed). The
port: `GameState::survey_area` (in `update_map_status_unit`, before the
`ORDER_IDLE`/`SELECTABLE` checks), `ResourceMapEntry::with_team_visible`; the
bit order was fixed (`RED = 0x2000` = bit 13, `GRAY = 0x0400` = bit 10 — as
`HASH_TEAM_*`), earlier it was reversed. The drawing (`draw_resource_icons`) —
only at `panels.survey` (the button) **or** the selected surveyor
(`selected_surveyor_active`), the mask — the team bit, the `MAXSURVEY` cheat
(`0xFFFF`) is not enabled in the port. The icons draw **after** `draw_units` —
over the buildings (the `RenderMapTiles → RenderUnits → RenderSurveyIndicator`
order), and the build markers — last (`RedrawDirtyZones`).

**A7. RADAR.** `UnitsManager_DeployUnit` puts `RADAR` into `ORDER_SENTRY`;
`SpawnNewUnit` moves the building into `IDLE`/`BUILDING_READY` through
`SetNewOrderInt` (prior = `SENTRY`), after the builder leaves `RestoreOrders`
returns `SENTRY`, and `ProcessOrderSentry` flips the 16 frames. The port
hardcoded `prior_orders = AWAIT`, so the built radar did not animate. Now the
prior is kept (`unit_order::set_new_order_int`), the frame is
`image_base + (angle + step) % image_count`. `dt = 0` returns `image_base`.

**A8. The unit selector.** The `GameManager_DrawUnitSelector` port (three
nested corner frames, `double_marker = true`, `size1` 32/16, `size2` 128/64,
the "half-size" 64/32, the clip to the map area), the color —
`GameManager_MarkerColor` (`0xFF` or `0x00`) with the `^= 0xFF` alternation and
the 210 ms blink (`TIMER_FPS_TO_MS(24) * 5`). Drawn for the selected unit in the
unit pass, as in `DrawMap_RenderUnit`, both in the windowed and in the
fullscreen fallback frame; for buildings the corners are twice as long. At
`dt = 0` the color `0xFF` — the goldens are deterministic.

**The shared fixes.** `UnitInfo::new` now starts in `ORDER_AWAIT`/
`ORDER_STATE_EXECUTING_ORDER`, as the C++ constructor (`unitinfo.cpp:201-204`);
earlier it was `AWAIT`/`INIT`, so `RestoreOrders` returned the building into
`AWAIT`/`INIT`. The `tools/sim_vectors` vectors were regenerated (`state`/
`prior_state` = `0x01`) — the only changed `replay_digest` line.
`NewGameReport::resources_crc` is taken right after the map generation (before
the surveyor landing), so the P2 generation vector does not mix with the
accumulated knowledge.

**The check.** QA: `production.qa` — `assert build-center=yes` and
`assert unit-selector=yes` on the "builder waits" frame; `visual-screens.qa` —
`assert survey-overlay=no/yes` (the SURVEY button), `assert resource-icons>=1`,
`assert unit-selector=yes` (the selected surveyor), the new `survey` and
`survey-button` frames. UNIT/frame tests: `max_core/tests/survey.rs` (5),
`max_core/tests/production.rs::a_built_radar_restores_its_sentry_order`,
`max_app/tests/app.rs` (5: the tape center, the marker ring, the icons over the
buildings, the selector and the blink, the radar rotation), `buildsite::tests`
(UNIT_READY and IN_TRANSITION). Golden was re-shot deliberately: the frames
with a selected unit changed (the selector; `portrait`, `mine-selected`,
`move-input/game-*`, `move-preview`, `production/build-*`, `unit-menu/*`,
`xfer/*`, `upgrade-done`, `allocate/*`, `research-plan`) and
`build-done-waiting` (the builder at the center); `golden/survey.png`,
`golden/survey-button.png` were added. The repeated check — 0 drift.

## 33. B1/B2/B3 + D1/D3: the unit menu items, Help paging, the engineer cursor, the sounds, Alt+P — **done** (2026-11-20)

The plan's items B1–B3 and D1/D3 (`visual-1to1-plan.md`) are closed. Below —
what exactly is in the C++ oracle and what was ported; every line with the
file/line reference.

### B1. The unit menu items

| Item | C++ (the oracle) | What was done |
|---|---|---|
| `attack` | `UnitsManager_Popup_OnClick_TargetingMode` (`units_manager.cpp:617`), `GameManager_GetMilitaryCursor` (`game_manager.cpp:6150`), `GameManager_SetUnitOrder` (`:6360`) | the `targeting_mode` toggle (`HudState::targeting_mode`), the pressed `UNTBTN_D` look; in the aiming mode the `CURSOR_ENEMY`/`CURSOR_UNIT_NO_GO` cursor, a click on an enemy — `ORDER_MOVE_TO_ATTACK` (as before), a click on an empty cell in range — `ORDER_FIRE`/`INIT` with `fire_on` (`hud::build_ground_fire_order`) |
| `load` | `UnitsManager_Popup_OnClick_Load` (`units_manager.cpp:1011`), `GameManager_ProcessMouse` CURSOR_LOAD (`game_manager.cpp:6807-6842`), `GameManager_GetWindowCursor` (`:4416-4518`) | the cursor mode 7, `unitmenu::load_mode_click`: `ORDER_MOVE_TO_UNIT` receives the **passenger** (08/P3, `parent` = the transport), `ORDER_LAND`/`INIT` — at the cell match (08/P1, `Remote_Init`, `remote.cpp:661-724`; `App::load_mode_click` sets the parent locally, as `SetParent` in `:6830`); `AIRTRANS` flies to the target cell; `load_mode_applies` for the `CURSOR_LOAD` cursor |
| `disable`/`steal` | `UnitsManager_Popup_OnClick_Disable/Steal` (`:921/910`), `GameManager_StealUnit`/`DisableUnit` (`:4680/4696`), `UnitsManager_IsValidStealthTarget` (`:1370`) | the cursor modes 9/8, the `is_valid_stealth_target` port, the `ORDER_AWAIT_DISABLE_UNIT`/`AWAIT_STEAL_UNIT` + `INIT` order (08/P3) with `parent` and `stealth_dice_roll` (`Randomizer_Generate(101)`) |
| the bulldozer `remove`/`stop` | `UnitsManager_Popup_OnClick_StopRemove` (`:1082`), `Access_GetRemovableRubble` (`access.cpp:1817`), `GameManager_SelectBuildSite` (`game_manager.cpp:3549`) | `unitmenu::removable_rubble` (SMLRUBLE/LRGRUBLE + the 2×2 passability), `parent = the rubble`, `build_time = 4/1`, `ORDER_CLEAR`/`INIT`; `stop` — `ORDER_BUILD`/`BUILD_CANCEL` |
| the building `remove` | `UnitsManager_Popup_OnClick_Remove` (`:506`), `UnitsManager_SelfDestructMenu`/`ActiveMenu` (`:292`/`:233`) | the new `selfdestruct.rs` module: the `SELFDSTR` window (174×82 at (317,201)), `Arm`/`Cancel` (`SLFDAR/SLFDCN`), the `SLFDOPN1..6` frames at 48 ms, `OK` (`SLFDOK`) → `ORDER_EXPLODE`/`EXPLODE`; `Esc` — the cancel |
| `Upg. All` | `UnitsManager_Popup_OnClick_UpgradeAll` (`:414`), `UnitInfo::GetUpgradeCost` (`unitinfo.cpp`), `Complex::GetCargoInfo` | `unitmenu::upgrade_all_orders`: all the own type/team stationary units with `is_upgrade_available`, the complex materials (`complex.material`, recomputed by `OptimizeComplexes`), `ORDER_UPGRADE`/`EXECUTING_ORDER` (P2, `parent = self`), the `_(a0ee)`/`_(8967)`/`_(2693)` messages with the Roman mark (`roman_version`) |
| `activate` | `RepairShopMenu_Menu` (`repairshopmenu.cpp:144-1141`), `RepairShopMenu::Activate` (`:661-690`), `GameManager_GetAirUnitCursor` (`game_manager.cpp:5937-5962`), `UnitsManager_ActivateUnit` (`units_manager.cpp:3826-3913`) | **done for the transports (§50)**: the 6-slot screen (the portrait, statistics, `Activate/Reload/Repair/Upgrade`, the arrows, the raw strip) is not ported, so `App::activate_unit_menu_item` repeats only `RepairShopMenu::Activate`: `AIRTRANS` — `ORDER_UNLOAD`/`INIT` with the passenger parent (the unload on its own cell); `CLNTRANS`/`SEATRANS` — `Access_FindReachableSpot` as the admission, then the passenger choice (`GameManager_EnableMainMenu`) + the `_(755b)` hint; a click on a cell near the transport — `CURSOR_ACTIVATE` → `ORDER_ACTIVATE`/`EXECUTING_ORDER` to the transport (08/P3, `parent_unit` = the passenger), `UnitsManager_ActivateUnit` places the unit at the given cell. For the buildings (`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`) the item is disabled — the reason is in `UnitMenuItem::note` |
| the master `start` | `UnitsManager_Popup_InitMaster`/`FindValidPowerGeneratorPosition` (`:1240`/`:1134`) | **the item is not registered**: the `POWGEN` site check + the `LRGTAPE` spawn are not ported (as at `is_placeable == false`) |

### B2. Help paging (1:1)

* `HelpMenu_Menu` (`helpmenu.cpp:315`): the `?`/`Help` button turns on the help
  **mode** — the `CURSOR_HELP` cursor (`cursor.rs`), no window yet;
* a click on an element: `HelpMenu_ScaleCursor` (`:412-471`) maps the frame
  point into the `help.json` system (the game tools → 250/473, 448/473,
  498/11, 565/11, 426/11, 610/11; the map — unchanged), then `Help::GetEntry`
  (`help.cpp:140`) takes the **first** record covering the point;
* the window (`HelpScreen`) shows exactly the record's text; `PageUp/PageDown`,
  the arrows, the `BLDUP__/BLDDWN` buttons, `Done` (`HELPOK`), `Keys`
  (`_(ceb6)`) — as in C++; `Esc`/`Done` close the window and return to the
  mode, `Esc`/RMB/`?` in the mode turn it off;
* a click on an empty place neither opens the window nor turns off the mode
  (C++: an empty text — no window is created, `HelpMenu_Menu` keeps looping);
* the "record navigation" is choosing an element by the click: different
  records of one section give different windows (`help entry NAME` in the QA
  clicks at the record center).

### B3. The engineer's site cursor

* `GameManager_GetBuilderUnitCursor`, the `ENGINEER` branch
  (`game_manager.cpp:5854-5909`): the 1×1 tape stands **on the cursor's cell**
  (not bound to the builder), valid only on its row/column
  (`grid_x == unit_grid_x || grid_y == unit_grid_y`) and on a passable cell
  (`UnitsManager_MoveUnitAndParent`);
* the `Path` button (`BLDPTH_U/D`, 63×23 at (347,427), `buildmenu.cpp:836-839`,
  `event_click_path_build` in `MobileBuildMenu::Build` `:921`) — only for
  `ENGINEER`: `Build()` with `ORDER_STATE_SELECT_SITE`;
* the port: `production::engineer_site_covers`, `BuildSiteSelect::is_engineer`
  (the anchor = the cursor), `BuildMenu::site_selection_target(state,
  force_path)`, `BuildMenuAction::PathBuild`, `App::commit_build_menu_path`;
* **the deliberate difference**: `UnitsManager_StartBuild`
  (`units_manager.cpp:1516`) resets the engineer's `move_to` to its own cell,
  which would zero the `Path` choice; the port places the site on the chosen
  cell (otherwise the `Path` item has no meaning), the engineer walks to it by
  the regular movement order.

### D1. The menu/popup/build/transport sounds

The new `sfx.rs` module — the "event → `MAX.RES` resource" table (the source —
the C++ `PlaySfx`/`SetSfx` calls): `KCARG0` (the map `game_manager.cpp:6711`,
the popup item by a key `:2689`, the help element choice `helpmenu.cpp:331`,
the menu rows `gameconfigmenu.hpp`), `NDONE0` (the confirmations/`Done`),
`NCANC0` (the cancel/unavailable action), `MBUTT0` (the panels
`game_manager.cpp:5446/5692/5713`, the main menu `menu.cpp:2182`), `NHELP0`
(the setup Help screens), `NHUMN0`/`NCOMP0`/`NNONE0`/`NCLAN0`
(`chooseplayermenu.hpp:59-74`), `V_M049` (the site placement
`game_manager.cpp:4569`), `V_M210`/`V_M085`/`V_M224` (the repair/refuel/transfer
`:4626/4609/4675`), as well as `GameManager_PlayUnitStatusVoice`
(`:7943-8036`) — including `V_M093` for a powered Research Center.

`App::play_sfx` accumulates a `HudState`-level queue, `main.rs` plays it through
the existing `AudioPlayer` with the `Preferences` accounted: the effects —
`!disable_fx` (the shared `set_enabled`), the voices — `!disable_voice`
(`Preferences::voice_enabled`), the volumes — `fx_sound_level`/`voice_level`
(the layer was already in `main.rs`). The mouse popup in C++ is without `Sfx`
(the `InitPopupButtons` buttons have no `SetSfx`), but an item chosen **by a
key** plays `KCARG0`; the port interface plays `KCARG0` for both variants (the
deliberate UX deviation).

### D3. Alt+P

* `GNW_KB_KEY_LALT_P` → `PauseMenu_Menu` (`game_manager.cpp:5542`,
  `menu.cpp:1747`): for the game outside the main menu — `DialogMenu_Menu(_(f9bb))`;
* the new `dialog.rs` module — a `DialogMenu` port (`dialogmenu.cpp:148-204`):
  the `HELPFRAM` window at the map center, the `FONT5` text at (20,14) 265×175
  with the centering, `OK` (`HELPOK`, `_(ae0b)`), the `BLDUP__/BLDDWN` scroll at
  >17 rows;
* `Alt+P` (the SDL `keymod` → `WindowKey::Alt` → `Key::Alt`) opens the dialog
  and stops the local match's ticks/timer (`LocalGame::paused`); `Enter`/`OK`
  or `Esc` close and return the previous pause state;
* the sounds: the open `MBUTT0`, `OK` `NDONE0`, `Esc` `NCANC0`.

### Tests, QA and frames

* unit/integration: `max_app::helpmenu` (a record by the point, the game
  panels, the pages), `max_app::dialog`, `max_app::selfdestruct`, `max_app::sfx`,
  `max_app/tests/unit_menu_actions.rs` (9: targeting, load, steal/disable, the
  bulldozer, `Upg. All`, the self-destruct, `Alt+P`, the sounds, `V_M093`),
  `max_app/tests/transport`/`transfer` (the help mode), `buildsite`/`buildmenu`;
* QA: `unit-menu.qa` (the new items, `spawn`, `selfdestruct …`, `complex raw`,
  `teamvalues`, `cursor=…`, `targeting=…`), `research-help.qa` (the help mode,
  a record by the click, `help entry/click/close`, `help-entry`),
  `preferences.qa` (`PREFS_MENU_SETUP` through the mode, `Alt+P`),
  `unit-menu.qa`/`preferences.qa` frames re-shot;
* the new references: `golden/unit-menu/{unit-menu-targeting,unit-menu-load,
  unit-menu-infiltrator,self-destruct-arm,self-destruct-armed}.png`,
  `golden/preferences/pause-dialog.png`,
  `golden/research-help/help-options-playmode.png`; the `help-*` frames changed
  (the window shows one record) and `unit-menu-*` (`attack` is no longer gray).

### What remains

* `RepairShopMenu` (`activate`) — the slot screen is not ported; the transports
  are closed through `RepairShopMenu::Activate` (§50), for the buildings
  (`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`) the item is still disabled;
* the master builder (`start`) — the `POWGEN` site check is not ported;
* the music (`disable_music`) and the MVE audio — D2/C3.

## 34. B4: the Preferences settings now act — **done** (2026-11-20)

The plan's item B4 is closed: `click_scroll`, `quick_scroll`, `fast_movement`,
`follow_unit`, `auto_select`, `enemy_halt`, `Turn Time`/`End Turn Time`,
`Player Name`. Below — the C++ oracle line and the port place for every
setting; everything applies from the dialog (`OptionsMenu`) right away and
saves into `preferences.ini` / the V70 `IniPreferences`.

| Setting | C++ (the oracle) | Port |
|---|---|---|
| `click_scroll` | `GameManager_SetGridOffset` (`game_manager.cpp:6351-6357`): the offset is taken only at `click_scroll == 0` **or** the LMB held | `scroll::ScrollState::step` + `App::update_scroll`: at `click_scroll` the scroll goes only "on hold", otherwise on hover; the panel buttons (`End Turn`/`Files`/`Preferences`) have the priority, as the `windows[]` order in `GameManager_ProcessInput` (`:6527-6563`) |
| `quick_scroll` | `GameManager_ZoomMainMapView` (`:1711-1721`) → `GridStepLevel`; `ScrollMainMapView` (`:1652-1677`) accumulates `ScrollRate += GridStepLevel * ScrollRateLimit` | the camera step = `quick_scroll` **screen** pixels per 30 Hz frame (`grid_step` reduces with the world↔screen translation); the fraction carries over, `ScrollRateLimit ≤ 1.5` (`:1636-1650`); in `Scroll Speed` 4..128 |
| `fast_movement` | `UnitInfo::Move` (`unitinfo.cpp:1742`): `velocity += FastMovement ? 2 : 1`; `Paths_CalculateStep` (`paths.cpp:297`): `max_velocity` 16 instead of 8 | the movement budget (`max_core::game`) ×2: 8-9 pixels per pass instead of 4-5 (`DRAIN_UNITS_PER_TICK` → `movement_units_per_tick`), a cell takes ~7.5 ticks; the step/movement-point count does not change. The frame route-fallback scales the same speed (`visual_target` = `x/y`, so at a moving route it is not used) |
| `follow_unit` | `UnitInfo::FollowUnit` (`unitinfo.cpp:3597-3606`): turn-based / the team's turn / the turn finished, the unit visible and outside the map window → `MAP_VIEW_CENTER` | `App::follow_selected_unit`: `PlayMode::TurnBased || team == player || finished_turn`, `visible_to_team`, `!map_viewport().is_tile_visible` → `center_on_grid`; called after the local match tick (and in the network `UiSessionSink` frame) |
| `auto_select` | `GameManager_AutoSelectNext` (`game_manager.cpp:1779-1792`), `IsInteractable` (`:3230-3265`), `SelectNextUnit` (`:1544-1566`) | `App::auto_select_after_tick` (the pre-tick order snapshot): the `MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` completion or the selected one's death → if the unit is not interactable, `select_next_unit`; `is_interactable` — a port of the conditions (`speed`, `shots` + an enemy within `RANGE`, `BUILD/SELECT_SITE`), `next_valid_unit` — `Access_IsValidNextUnit`/`Access_SeekNextUnit` in the `Access_UnitsLists` order + the `GetFirstRelevantUnit` fallback. After `BuildMenu` — `App::auto_select_after_order` (`units_manager.cpp:825-826`). In a network match the hook is in `App::tick` |
| `enemy_halt` | `Access_UpdateMapStatus` (`access.cpp:827-868`): an enemy of a class the unit/group can attack was detected, `order != ORDER_AWAIT` → `UnitEventEmergencyStop` | `max_core`: the `GameState::enemy_halt` field (in C++ — `settings`, in the port — the simulation input); `access::target_class` — a port of `Access_GetTargetClass` (`:724`); in `GameState::update_map_status_unit` the `enemy_target_class` accumulates and `UnitEvent::EmergencyStop` sets (handled by `process_orders` → `stop_movement`). The core defaults to `false` (the unit tests), `App` writes the value from `Preferences` at the start/load — the `settings.cpp` default `enemy_halt=1` |
| `timer`/`endturn` | `GameManager_UpdateGui` (`game_manager.cpp:2416-2476`): `settings["timer"]` for a human turn (0 — no limit), `settings["endturn"]` for the AI (`< 45 → 45`) | `App::start_local_game` synchronizes `Preferences` with the setup screen (as the `GameConfigMenu` Done, `gameconfigmenu.cpp:134-141`), the in-game `Preferences` updates `LocalGame::setup.timer/endturn` — the new turn takes them from the same fields; `SaveLoad_Load` returns the timers from the save (`saveload.cpp:1175`), `sync_save_meta` writes the current ones into V70 |
| `Player Name` | `menu.cpp:1944` — the human team name from `settings["player_name"]`; `OptionsMenu` `PREFSPIC` binds the field to `menu_team_name_setting[team]` (`optionsmenu.cpp:172-181`) and on Done writes both `player_name` and the team name (`:548-560`); the victory screen — `menu.cpp:189`, the save — `saveload.cpp:426` | the setup form takes the name from `Preferences`; `open_preferences` shows **the current team's name**, Done → `LocalGame::rename_team` (right away in the HUD log, on the victory screen `winloss::display_name` and in the V70 save); `MXLS` v4 stores the team names |

### The differences and limitations (deliberate)

* the window layer (`max_render::sdl_window`) has no `MouseButtonUp` — the
  "held LMB" for `click_scroll` is modeled by the `scroll::CLICK_HOLD_SECONDS`
  impulse (one click — several scroll frames). The multi-selection
  (`RenderState == 2`), at which C++ ignores `click_scroll`, is not ported;
* `fast_movement` in C++ also changes the pixel `max_velocity` (the tick
  tempo), but in the port the simulation step is a cell per tick, so the
  setting affects only the visual speed; the movement points and the step count
  are the same;
* `is_interactable` instead of `Access_FindReachableSpot` checks an enemy within
  the `RANGE` radius (the squared distance) — the same idea, without the
  reachable-cell search;
* `auto_select` fires at the route/build order completion; C++ also calls it
  after `PowerUp`/sabotage/destruction — these places in the port are still
  without the selection (the network/`Sabotage` are separate tasks);
* `enemy_halt` — the only B4 setting affecting the simulation; it is not part
  of `snapshot_bytes` (as the C++ `settings`), but its effect is visible in the
  unit state and, hence, in the CRC;
* network matches: `click_scroll`/`quick_scroll`/`follow_unit` work in the
  `UiSessionSink` frame, `auto_select` — in `App::tick`; the network timers are
  set by the lobby (`ini_timer`), not by the local Preferences (as the C++
  packet 07). The network chat still signs with the slot names
  (`hud::team_name`), not the team names: in C++ `Remote_ReceiveNetPacket_18`
  takes `menu_team_name_setting`, but `max_app::net` has no team names (they
  live in the `max_net` lobby) — a separate name-passing task.

### Tests, QA and frames

* `max_app/tests/preferences_behavior.rs` (8): on/off for `click_scroll`,
  `quick_scroll`, `fast_movement` (the sprite path comparison), `follow_unit`,
  `auto_select`, `enemy_halt` (reaches `GameState`), the timers (a new turn =
  60 s), `Player Name` (the log, the team name, the victory screen, the V70
  title);
* `max_core/tests/enemy_halt.rs` (4): `EmergencyStop` sets/does not set,
  `StopMovement` really removes the order, `ORDER_AWAIT`/`REMOTE` are untouched;
* `max_app::scroll` (9): the `WINDOW_SCROLL_*` window table, the panel button
  priority, the `SetGridOffset` directions, the `quick_scroll` step, the
  fraction carry, the hold impulse;
* QA: `preferences.qa` — `prefs set/toggle` for all settings, `prefs-text`
  (`player_name`), `assert prefs-value NAME>=N`, the re-open after Done; the new
  frame `golden/preferences/prefs-b4-settings.png`; `prefs-dialog`,
  `prefs-effects-off`, `setup-dialog` were re-shot (the name field now has the
  team/QA-player name — deliberately, the drift was 222 px = 0.07 %);
* the golden set (all 12 directories) was re-checked — drift 0; soak-100 and
  `soak_headless --turns 120` pass.

## 35. The A1/A4 regression: a site click must select the builder — **done** (2026-11-20)

**The symptoms (a live game, `dt > 0`).** After the completion there are no
`BLDMRK1..5` markers, no "Finished building …" hint, and the builder cannot be
led off the site — the right click answers "Unit cannot move (air/stationary)",
the building does not appear. The QA (`production.qa`, `dt = 0`) passed: it
selects the builder with the `select type Constructor` command, not by a map
click.

**The cause.** The `dt` value is not the cause: `App::local_update` calls
`GameState::tick` **once per frame** both at `dt = 0` and at `dt > 0`; `dt`
moves only the visual clocks (`update_visual_units`/the animation frames). The
interactive path difference is in the **input**. `PositionInTape`
(`unitinfo.cpp:4414`) keeps the builder at the tape center after the completion
too: `buildsite::tape_center_offset` (A4) returns `(±32, ±32)` for
`BUILD_IN_PROGRESS`/`UNIT_READY`/`IN_TRANSITION`, so the builder sprite draws in
the **corner of four cells** of the 2×2, while its `grid` stays one of them.
The player clicks the sprite — lands on the neighboring site cell where the
decals lie. `hud::unit_at_screen` (a port of `Access_GetTeamUnit`,
`access.cpp:1804`) took the first **non**-`ORDER_IDLE` unit of the cell and
returned `LRGCONES`/`LRGSLAB`. In C++ this is impossible: the decals are not
`SELECTABLE` (the first pass does not take them), while the tape is `SELECTABLE`,
and `Access_GetTeamUnit` returns `unit->GetParent()` — the builder.

**What was fixed.**

1. `hud::unit_at_screen` = the verbatim `Access_GetTeamUnit` + `Access_GetEnemyUnit`
   (`access.cpp:1804`/`:1731`): the own ones — `SELECTABLE`,
   `order != ORDER_IDLE`, first without `GROUND_COVER` and the tapes, then any
   `SELECTABLE`; the foreign ones — mirrored, the mines (`LANDMINE`/`SEAMINE`) —
   the `GROUND_COVER` exception; a found tape (`LRGTAPE`/`SMLTAPE`) returns the
   builder parent. So a click on any site cell is a click on the builder: the
   markers and the hint appear, the right click issues `ORDER_ACTIVATE`.
2. The C++ player path was closed: LMB on a cell "next to the building"
   (`GameManager_IsUnitNextToPosition`, `game_manager.cpp:3208` — the
   `grid-1 … grid+size` rectangle, for 2×2 this is 4×4, i.e. the ring of "cells
   with a symbol") issues `ORDER_ACTIVATE`/`ORDER_STATE_IN_TRANSITION`
   (`GameManager_GetBuilderUnitCursor` `:5832-5843` → `:6879-6890`):
   `hud::builder_exit_zone_contains` + `hud::build_builder_exit_click_order`,
   called from `ui::session_map_left_click` before the selection removal.
   Earlier LMB on the ring only removed the selection, although the `_(276c)`
   hint asks to click exactly the "cell with a symbol".
3. The right click (the port convention) on the ring works as before —
   `hud::build_builder_exit_order`; both paths are tested.

**The check (necessarily `dt > 0`).** The new
`max_app/tests/build_lifecycle_interactive.rs` (4 tests, all frames —
`local_update(1.0/60.0)`):

* `interactive_build_cycle_with_real_dt_marks_and_reveals_on_left_click` and
  `…_on_right_click` — the full cycle: the `ORDER_BUILD`/P4 order →
  `PositionInTape` ENTER → the progress acceleration (`build_time = 1`) →
  `local_end_turn()` → `GameState::finish_turn` → `ProductionManager::spawn_new_unit`
  on the AI turn frame → the builder `ORDER_BUILD`/`UNIT_READY` inside the 2×2
  footprint, the building `ORDER_IDLE`/`BUILDING_READY`, the tape/cones in
  place, **0 markers** before the click; a click on the **drawn** builder (the
  screen point of the tape center) → the builder selected, the "Finished
  building Training Hall" hint, the frame contains `BLDMRK*`; a click on a free
  ring cell → `ORDER_ACTIVATE`/`IN_TRANSITION` → ≤1200 frames → the building
  `AwaitScaling`/`EXPAND` (`scaler_adjust = 4`), the builder outside the 2×2,
  the tape/cones removed, the slab stayed, the markers went out;
* `clicking_the_site_decal_returns_the_builder` — a click on every decal
  (`LRGTAPE`/`LRGCONES`/`LRGSLAB`) returns the builder; the ring — `None`;
  `LRGTAPE` `SELECTABLE`, the cones/slab — not;
* `builder_exit_click_zone_is_a_four_by_four_block_around_the_site` — the
  `GameManager_IsUnitNextToPosition` geometry.

Separately checked that the tests catch the defect: the old `unit_at_screen`
version at the same screen point returns `LargeCones`, the new one —
`Constructor`. `hud::tests::ground_cover_slab_under_a_building_does_not_steal_the_click`
stays green (the building is still prior to the slab).

**The gates.** `bash cicd/ci.sh` — **successful** (1111 s): the step 1/4 (`cargo
check`+`test` default/sound/no-default, including the 4 new tests), 2/4
Horizon, 3/4 — 17 QA scripts PASS (`production.qa` 5835 frames) and **12 golden
checks, drift 0** (the drawing did not change), 4/4 soak (`soak-100` 49488
frames, `soak_headless` 120 turns / 119303 frames). Windows UI was rebuilt
(`cicd/scripts/build-windows-ui.ps1`):
`bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` 6,663,168 B, sha256
`11411d2461824033d8bf3a2c09d2b9abefd3bb5d6f9a903cff950a3cc09d1813`;
`max_app-1.1.0-windows-x86_64-ui.zip` sha256
`3ac71b1392eb7f05e33509083394324fbd40ea2ec2724500159be19160f5633d`
(PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it). Docs: `CHANGELOG.md`
("Fixed") and this section.

## 36. Turn Based: the AI turn end after the combat + the projectile/explosion animation — **done** (2026-11-20)

**The symptoms.** In a match with `PlayMode = TURN_BASED` (the Options "Turn
Based" item) the AI turn does not end: after a missile/torpedo shot or a unit
death the game stands until the emergency `LOCAL_AI_TICK_LIMIT` (12,000 frames,
~200 s at 60 Hz). Visually — a stop on the first turn. In parallel there was no
shot/hit animation: the projectile did not fly, the explosion did not appear,
and the effect units stayed on the map.

**The reproduction.** `combat-tb.qa` (Turn Based, turn 1, `spawn` a missile
unit and the target, the attack click, `end_turn`) before the fix: `end_turn` =
**12,000 frames**. The UNIT test
`max_core/tests/turn_based_combat.rs::turn_based_ai_turn_ends_after_its_missile_impact`
failed with `Rocket: Move/ExecutingOrder` on the launch cell and `counter = 0`
(`Ai_CheckEndTurn` was never called).

**The causes — three divergences from the oracle.**

1. **The projectile speed.** `UnitInfo::PrepareFire` (`unitinfo.cpp:4749-4803`)
   creates `ROCKET`/`TORPEDO`/`ALNMISSL` as a unit with `speed = 0` from
   `SC_ATTRI` — this is an effect. C++ `AirPath::Execute` (`airpath.cpp:186-199`)
   checks `speed == 0 || engine == 0` **inside** `if (unit->flags &
   MOBILE_AIR_UNIT)`; `unit_order::air_path_execute` applied the check to
   everyone. The projectile moved into `ORDER_STATE_EXECUTING_ORDER` on the
   start cell and never moved again, while `UnitsManager_ProcessOrder`
   (`units_manager.cpp:3268-3271`) set `UnitsManager_OrdersPending` for
   `MISSILE_UNIT` every tick — `Ai_CheckEndTurn` was never called.
2. **`ANIMATED` by the wrong flags.** `UnitsManager_StartExplosion`
   (`units_manager.cpp:3915-4004`) calls `DeployUnit(unit_type, team, …,
   flags=the class)`, and `UnitInfo` gets `ANIMATED` from `SC_UNITS`;
   `UnitsManager_DeployUnit` (`:2390-2393`) moves such a unit into
   `ORDER_EXPLODE`/`ORDER_STATE_DESTROY`. `GameState::spawn_unit` checked
   `ANIMATED` only in the calling layer's explicit flags → `LNDEXPLD`/
   `AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD` were born in
   `AWAIT/EXECUTING_ORDER` and stayed on the map forever (no frames, no
   removal).
3. **The dead parent.** `UnitsManager_ProgressExplosion`
   (`units_manager.cpp:4006-4032`) at `image_index == image_index_max / 2`
   releases the `parent` and, if `parent->hits == 0`, calls
   `UnitsManager_BuildClearing(parent, true)` — it removes the dead one.
   `unit_order::progress_explosion` did not do this: the destroyed unit stayed
   in `ORDER_STATE_DESTROY` forever (also `OrdersPending` every tick). It is
   exactly this path that `combat-tb.qa` reproduces: the AI tank kills the
   missile unit, and before the fix `end_turn` ran 12,000 frames.

**The port.**

* `unit_order::air_path_execute` — the guard only for `MOBILE_AIR_UNIT`
  (`speed == 0 || engine == 0`); the projectiles fly by `m_length` (in the port
  — one cell per tick, as the other air paths, see the `unit_order.rs` header).
* `GameState::spawn_unit` — `merged_flags & ANIMATED` (the `SC_UNITS` flags +
  the calling layer) move the effect into `ORDER_EXPLODE`/`DESTROY`; for
  `SPINNING_TURRET` `image_index_max` counts by the turret frames
  (`units_manager.cpp:2443-2450`).
* `unit_order::progress_explosion` — at half the animation the `parent_unit` is
  released, and the dead one (`hits == 0`) is removed by
  `GameState::destroy_unit` (the `BuildClearing` port in the `DestroyUnit`
  scope; the rubble/complex links — the `destroy_unit` TODO).
* `max_core::frames` — a port of `Unit::GetFrameInfo()` over the 93 `D_*`
  resources: `image_base`, `image_count`, the turret frames. `UnitInfo::new`
  sets `image_index = image_base + angle`, `image_index_max = image_count +
  image_index - 1` (`unitinfo.cpp:276-294`); for `COMMANDO`/`INFANTRY` — `103`,
  at death — the own 8-frame animation `image_base = 168 + (angle/2)*8`
  (`units_manager.cpp:3932-3946`). The explosion flips `image_index 0..13`
  (LND/AIR/SEA), `0..27` (BLD), `0..4` (HIT) by a frame per two ticks
  (`moved & 1`, `ProgressExplosion`) and is removed at `image_index == max`.
* `render::unit_frame_index_with_animation` — for `flags & EXPLODING` the frame
  is taken from `unit.image_index` (`UnitInfo::Render`), not from the static
  `image_base + angle`.
* `start_explosion` copies the dead one's `visible_to_team` onto the effect: the
  explosion belongs to the target's team, and in C++
  `DeployUnit(..., skip_map_status_update = true)` does not recompute the heat
  map, so without the transfer the attacker did not see
  the hit.

**The check (everything in Turn Based).**

* `max_core/tests/turn_based_combat.rs` (3): the AI turn closes after the
  missile impact (< 300 ticks, no effects on the map, the target damaged);
  every target class gives its own explosion (`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/
  `BLDEXPLD`), the frames flip, the effect disappears; a miss → `HITEXPLD`
  (`image_index_max = 4`) and the removal.
* `max_app/tests/turn_based.rs` (3): the first turn — the player fires a
  missile and presses `end_turn`, the AI turn returns in < 3000 frames, no
  projectile and no explosion stay on the map; hot-seat (2 humans + a computer)
  with the "Begin turn" windows; 4 SP rounds without hangs.
* `max_app/tests/unit_sprites.rs::frame_info_table_matches_game_data` — the
  `max_core::frames` table checked against the real `D_*` (93 types, except
  `MASTER` without a sprite in the archives).
* QA `combat-tb.qa`: `spawn` a missile unit and a tank, `click enemy` (the new
  QA command — a click on a foreign unit = the attack order),
  `assert unit-order=fire`, the frames
  `fired/rocket/impact/explosion/explosion-mid/explosion-end`,
  `assert endturn-frames<2000` (169 frames). QA `sp-tb.qa`: Turn Based with two
  computers, `RED → GREEN → BLUE → RED`, `assert endturn-frames<3000`
  (658/1022/1029 frames). Golden: `golden/combat-tb/` (8 frames, including the
  `HitExplosion` flash), `golden/sp-tb/` (3).
* Soak: `SoakOptions::play_mode` (default `TurnBased`), `soak_headless
  --mode tb`; `soak-100.qa` is already Turn Based.

**The gates.** `bash cicd/ci.sh` — **successful** (1258 s): the step 1/4 (`cargo
check`+`test` default/sound/no-default, including the new tests), 2/4 Horizon,
3/4 — **19** QA scripts PASS (including `sp-tb.qa` 2719 frames and
`combat-tb.qa` 193 frames) and **14** golden checks (2 new: `sp-tb/`,
`combat-tb/`), drift 0; 4/4 soak — `soak-100.qa` 49,488 frames and
`soak_headless --turns 120 --mode tb` (120,517 frames, 27.6 s). Windows UI +
headless were rebuilt; `CHANGELOG.md`, this section, `PLAN-production.md` P11,
`qa/scripts/README.md`.

**The artifacts (2026-11-20).**

* **Windows UI:** `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe`
  6,667,264 B, sha256
  `c6540efded5035357a26b16050b733c281989539d328286fb08a065398b69fa5`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it); the zip sha256
  `983085ec857849c39b7304ee7d757a728afacf413840f1e9e77a0d6fb441667a`.
* **Windows headless:** `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe`
  11,009,453 B, sha256
  `0f4146c3e8436a8f63f6053c0b957ae5573e1150419dffbaa46726a0c7ab4829`
  (PE32+ x64, Subsystem=3 console); the zip sha256
  `7a3ab1b29e477b6d0d2db12bf4e2a16ac30e967ddeeb40788359698ce83fcc78`.
* **QA:** `combat-tb.qa` — 193 frames, 8 PNG, golden 0 drift; `sp-tb.qa` —
  2719 frames, 3 PNG, golden 0 drift; `soak_headless --turns 120 --mode tb` —
  PASS (120,517 frames, 29.9 s, RSS +336 KiB).



## 37. The builder leading-off, the projectile trail and the shot flash — **done** (2026-11-20)

**The symptoms.** (1) A builder led off an unfinished site by the player walked
away, while the construction continued: `ProgressBuildState` spent the raw and
finished the building without the player. (2) There was no visible trail behind
the missile/torpedo — in the original `RKTSMOKE`/`TRPBUBLE` stretch behind the
projectile. (3) At the shot a tank/gun did not show the flame frame
(`firing_image_base`), although the `D_*` stock is already parsed and exported.

### 37.1 As in C++ (the oracle)

| What | Code | Behavior |
|---|---|---|
| the builder leading-off | `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231-4298`), the `!STATIONARY` branch | `build_list.Clear()`, `build_time = 0`, `Access_DestroyUtilities(grid_x, grid_y, true, false, false, false)`, `path = nullptr`, `moved = 0`, `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER`; the materials are not returned |
| when this happens for the player | `UnitsManager_Popup_OnClick_BuildStop` (`units_manager.cpp:857`) → `GameManager_SelectBuildSite` (`game_manager.cpp:3529-3560`): `move_to = grid` and `UnitsManager_SetNewOrder(unit, ORDER_BUILD, ORDER_STATE_BUILD_CANCEL)`; `ProcessOrderBuild`/`BUILD_CANCEL` (`units_manager.cpp:2875-2879`) calls `CancelBuilding` |
| a map click during the construction | `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829-5934`), the `else` branch (`:5927-5931`): for `BUILD_IN_PROGRESS` the cursor is `CURSOR_UNIT_NO_GO`, i.e. a movement order on the map is **impossible**; `GameManager_ProcessInput`/`WINDOW_MAIN_MAP` (`:6705-6965`) in this case only removes/changes the selection |
| a new order by another path | `UnitsManager_SetNewOrderInt` (`units_manager.cpp:1945-1982`): the order does not check the construction — the caller (the network/AI/group) must remove it; the port does this in the shared order-change point |
| the site utilities | `Access_DestroyUtilities` (`access.cpp:1583-1627`) | the tape/cones are always removed; the slabs — at `remove_slabs`; the road/rubble/connectors — by their flags. `CancelBuilding` passes `true, false, false, false` |
| the projectile trail | `AirPath::Execute` (`airpath.cpp:175-360`), `:229-232`; `Paths_DrawMissile` (`:362-406`) | at the `MISSILE_UNIT` exit from the cell (`grid_x || grid_y`) and `IsVisibleToTeam(GameManager_PlayerTeam)` it places **three** units on the left cell: `ROCKET` → `RKTSMOKE`, `TORPEDO` → `TRPBUBLE`; `DeployUnit(..., skip_map_status_update = true)`; `OffsetDrawZones` spreads the draw zones over 0/⅓/⅔ of the segment (the `x/y` themselves — the cell center) |
| the particle life | `UnitInfo` + `UnitsManager_DeployUnit` (`units_manager.cpp:2390-2393`), `UnitsManager_ProgressExplosion` (`:4006-4032`) | `ANIMATED` from `SC_UNITS` moves the effect into `ORDER_EXPLODE`/`ORDER_STATE_DESTROY`; `moved & 1` → `image_index + 1`; the removal at `image_index == image_index_max` (`D_RKTSMOKE` 5 frames → 4, `D_TRPBUBLE` 3 → 2); `TRPBUBLE` also has `GROUND_COVER` (the draw layer) |
| the shot flash | `UnitInfo::PrepareFire` (`unitinfo.cpp:4709-4822`), `ProgressFire` (`:4824-4866`) | `firing_recoil_frames = 3` (×5 `ANTIAIR`, ×2 `SP_FLAK`/`FASTBOAT`; 8 `COMMANDO`/`INFANTRY`); the turret — `DrawSpriteTurretFrame(turret_angle + firing_image_base)`, the body — `DrawSpriteFrame(angle + firing_image_base)`, the infantry — `unit_angle + 104`; every tick the counter decrements, for the AA guns the turret switches `±8`, at zero — the regular frame and `RestoreOrders` |
| the frame data | `Unit::GetFrameInfo` (`unit.cpp:51-76`), `unitinfo.hpp:426/454` | `firing_image_base`/`firing_image_count` from `D_*`; `D_TANK` has the base 16 (8 frames), `D_INFANT` the count 0 — the infantry uses the hardcoded 104+ |

### 37.2 What was done

* **The construction cancel.** `max_core::unit_order::{active_build_site,
  cancel_build_for_new_order}` — a port of `CancelBuilding` for a mobile
  builder. Called from `GameState::set_order` (the AI/group/direct path) and
  from the **08** (`events::apply_packet_08`) and **38** (`apply_packet_38`)
  packet reception before the new order applies, so the cancel is identical on
  all lockstep peers. After the cancel `prior` = `AWAIT`/`EXECUTING_ORDER`
  (packet 08 brings the old `BUILD` in `prior_order` — otherwise `RestoreOrders`
  would return the empty construction). The regular `stop`
  (`ORDER_BUILD`/`BUILD_CANCEL`) goes by the old order-machine path; there and
  in `ProcessOrderHaltBuilding` the `Access_DestroyUtilities` flag set was fixed
  to match C++ (`true, false, false, false`) (it was `true, true, true, true` —
  the rubble/road/connectors were removed). The HUD prints
  `Build cancelled at (x, y)` and plays the cancel sound.
* **The projectile trail.** `unit_order::spawn_missile_trail` is called from
  `unit_move` at the `MISSILE_UNIT` cell change: three `RKTSMOKE`/`TRPBUBLE`
  particles on the left cell, the flags from `SC_UNITS` (through `spawn_unit` →
  `ORDER_EXPLODE`/`DESTROY`), the `image_index_max` from `max_core::frames`, the
  0/⅓/⅔ spread — in the particles' pixel `x/y`
  (`render::effect_pixel_anchor`); the visibility — from `InitStealthStatus`
  (the own team), as `skip_map_status_update = true` in C++, so the foreign
  trails do not draw. The frames flip by the existing `progress_explosion` (a
  frame per two ticks, the removal at the last one). The spawn is not bound to
  `GameManager_PlayerTeam`: in C++ this is a local UI field, and depending on it
  would desync the client states (DESIGN §6.1); in a single game the behavior
  matches (the own projectile is always visible).
* **The shot flash.** `max_app::render::{firing_frame_active,
  firing_body_frame_index, firing_turret_frame_index}` — a port of the
  `firing_image_base`/`firing_image_count` frame choice from `D_*` (already
  exported into `game-assets/units` as `firing/`): the body
  `angle + firing_image_base`, the turret `turret_angle + firing_image_base`,
  the special `COMMANDO`/`INFANTRY` queue (`104 + angle + 8·(8 − recoil)`), the
  `±8` switch for `ANTIAIR`/`SP_FLAK`/`FASTBOAT` by the counter parity. Wired
  into the shared `draw_unit_sprites_with_animation` point (the map, the
  portrait, the tests); the counter — a state field
  (`firing_recoil_frames`), so the flash is deterministic and part of the
  snapshot/CRC. `dt = 0` (QA/headless) does not change the golden frames.

### 37.3 Tests

* `max_core/tests/builder_cancel.rs` (4): `set_order(Move)` cancels the
  construction, packet **38**, packet **08** (and `prior` is no longer `BUILD`),
  the regular `BUILD_CANCEL` removes the site exactly once; after the cancel 12
  production turns do not release the building.
* `max_core/tests/turn_based_combat.rs` (+2): per every left cell — exactly
  three particles of the right type (`RKTSMOKE` 5 frames / `TRPBUBLE` 3 frames,
  the `image_index_max` 4/2), the `EXPLODING|ANIMATED|MISSILE_UNIT` flags
  (+`GROUND_COVER` for the bubbles), the position — the left cell with the `x`
  spread, the removal after the animation; the trail CRC determinism.
* `max_app/tests/build_lifecycle_interactive.rs` (+1): a live Turn Based match
  — the `Training Hall` order, the RMB leading-off, the site and slab removed,
  the queue/progress empty, the production turn does not finish the building.
* `max_app/tests/unit_sprites.rs` (+1): the frames from `D_TANK`/`D_ARTILLRY`/
  `D_ANTIAI`/`D_SP_FLAK`/`D_INFANT` — the body, the turret, the special infantry
  queue, the `±8` for the AA guns, the return to the regular frame after the
  recoil; the shot frame drawing differs from the regular one.
* QA: `combat-tb.qa` — `assert firing=on` (tick 6), `assert trail=on` and
  `assert unit-count RocketSmoke>=3` (tick 8), the new frames
  `combat-tb-trail`, `combat-tb-tank-fired`, `combat-tb-tank-restored`;
  the new `build-cancel.qa` — `assert building=on` → `move near` →
  `assert site=none`, `assert building=off`,
  `assert unit-count Training Hall=0` after the turn. The new QA asserts:
  `firing=on|off`, `building=on|off`, `trail=on|off`, `unit-count NAME<op>N`.

### 37.4 The check and artifacts

* Golden: `golden/combat-tb` regenerated (11 frames: the trail and the tank
  flash added), the new `golden/build-cancel` (3 frames); the other 13 sets —
  **0 drift**.
* The frames: `combat-tb-tank-fired.png` — the `firing_image_base` flame at the
  selected tank (unlike `combat-tb-tank-restored.png`, where the frame is
  regular); `combat-tb-trail.png` — the `RKTSMOKE` puff behind the missile;
  `build-cancel-moved.png` — the site removed, the builder ordered.
* **The full docker gate** `bash cicd/ci.sh` — **successful, 1230 s**:
  * 1/4 `cargo check`+`test` (default SDL3-from-source, `--features sound`,
    `--no-default-features`) — 372 max_app unit tests and all the integration
    ones, including `build_lifecycle_interactive` (5), `unit_sprites` (6),
    `builder_cancel` (5), `turn_based_combat` (5);
  * 2/4 `max-brh-server` — `cargo test --workspace` — successful;
  * 3/4 — **20** QA scripts PASS (including `combat-tb.qa` 273 frames/11 PNG
    and the new `build-cancel.qa` 300 frames/3 PNG) and **15** golden checks,
    drift **0**;
  * 4/4 soak — `soak-100.qa` 49,488 frames, `soak_headless --turns 120 --mode
    tb` — 120,517 frames, 26.48 s, 41 units, `early_end=false`.
* **Windows UI** (`cicd/scripts/build-windows-ui.ps1`):
  `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,666,752 B,
  sha256 `c4e1fa10a62a2b716888b9b12139693d7ae9b56162027e2c2b4666c2d03be06f`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it); the zip sha256
  `4c5b3e40407d35ee4b4aad0260e2cfd0ac5fbdb360cf2b8d7c7b4c4fda4002aa`.
* **Windows headless** (`cicd/scripts/build-windows.sh`):
  `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` — 10,999,961 B, sha256
  `eb2c38a804fe2bad8ab8a2dd5b61790298e6248cc929341a43e9b1411015bddb` (PE32+
  x64, Subsystem=3 console); the zip sha256
  `caaca3de895d1b353344ce8d9c4893a96651c70c71eb701cb662676a5fe4221b`;
  the wine smoke (`--help` + `--demo 1 tick`) — OK.

### 37.5 The deliberate divergences

* **A map click with the builder in `BUILD_IN_PROGRESS`.** In C++ the cursor is
  `CURSOR_UNIT_NO_GO` (`GameManager_GetBuilderUnitCursor`,
  `game_manager.cpp:5927-5931`), and no order is issued: leaving is possible
  only through the popup `stop`. The task statement requires "the leading-off
  cancels the construction", so the port issues the movement order, and the
  core before applying it calls `CancelBuilding` — the semantics is the same
  (the site is removed, the progress resets, the materials are not returned),
  but the action is available in one click. In the network/AI the order goes by
  the same path and cancels the construction on all peers.
* **`ORDER_CLEAR` (the bulldozer).** C++ `UnitsManager_CaptureUnit`/
  `DisableUnit` call `CancelBuilding` for `ORDER_CLEAR` too, but in the port
  `ProcessOrderClear` is still without the progress/tape (`TODO(P3/P5)` in
  `unit_order.rs`), so the new hook cancels only `ORDER_BUILD`
  (`active_build_site`); the bulldozer's `stop`/`disable` go by the old paths.
* **`GameManager_PlayerTeam` in the trail spawn.** The particles are always
  placed (at the cell change), not only when the projectile is visible to the
  local player: this field is the client's UI, and using it in the simulation
  would desync the lockstep. The particle visibility — `InitStealthStatus` (the
  own team), so the foreign trails do not draw.


## 38. The construction economy, the rubble, the 3×3 buttons and the cursor table — **done** (2026-11-21)

Four defects from the QA breakdown, all — 1:1 per the C++ oracle `origins/max-cpp-port`
(the oracle did not change).

### 38.1 The construction economy: the resource does not go negative, the completion is correct
**As in C++ (the oracle).**

* `Cargo_GetRawConsumptionRate(unit_type, speed_multiplier)` (`cargo.cpp:140`):
  `TRAINHAL` — 1, `CONSTRCT`/`ENGINEER` — 2, `SHIPYARD`/`LANDPLT`/`AIRPLT`/
  `LIGHTPLT` — 3 at 1×; at 2× the multiplier 4, at 4× — 12.
* `BuildMenu_GetTurnsToBuild` (`buildmenu.cpp:688`) — `ATTRIB_TURNS` plus the
  difficulty correction for a computer; `BuildMenu_GetMaxPossibleBuildRate`
  (`buildmenu.cpp:729`) cuts 2×/4× by the builder's warehouse.
* `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`): at `build_rate == 1` the
  order is **not issued** if `storage < rate(1) * turns` — the `_(c529)`
  message.
* `UnitInfo::UpdateProduction` (`unitinfo.cpp:2904-2915`): for a mobile ground
  builder in `ORDER_BUILD` `build_rate = min(build_rate, max_rate)`, then
  `storage -= Cargo_GetRawConsumptionRate(unit_type, build_rate)`.
* `GameManager_SpawnNewUnits` (`game_manager.cpp:8076-8094`): at
  `build_time <= build_rate` — `build_time = 0` and `SpawnNewUnit` (the
  completion), otherwise `build_time -= build_rate`.

**The port's previous behavior.** The turn cost was written off the **team
gold** (`production::charge_units`), while `UnitInfo::UpdateProduction` in
`game.rs` in parallel did `unit.storage.wrapping_sub(cost)` — the builder's
warehouse took huge positive or negative values, and the construction was paid
with a resource the constructor does not have. At zero gold the construction
stopped for good: no resource, no progress, the building never appears.

**What was done.**

* `game::update_production` (`unitinfo.cpp:2904`): the rate is written off the
  **builder's warehouse**, `wrapping_sub` was replaced with the
  `storage >= cost` check; at a shortage the warehouse does not change, and the
  unit gets the transient `UnitInfo::build_paused` flag (not part of the
  save/CRC). The rate is pre-cut by `BuildMenu_GetMaxPossibleBuildRate`.
* `production::charge_units`: a mobile builder no longer pays in gold; an
  unpaid turn gives the `ProductionEventKind::PausedNoResources` event and does
  not move `build_time`. The plants keep the old "gold" gate (`PausedNoGold`) —
  this is the port's deliberate abstraction for the stationary industry
  (described in the `production.rs` header).
* `production::spawn_units` moves/finishes the construction only for the paid
  units; the completion — exactly `build_time <= build_rate` (`SpawnNewUnit`).
* `ProductionManager::commit` repeats the `MobileBuildMenu::Build` check:
  `BuildError::NotEnoughMaterials` ("not enough raw materials on hand").
* `production::can_afford_turn` accounts for the mobile builder's warehouse.

### 38.2 The rubble after a ground unit death

**As in C++.** `UnitsManager_BuildClearing(unit, mode)`
(`units_manager.cpp:3646-3805`) is called from `UnitsManager_ProgressExplosion`
(`units_manager.cpp:4021`) at half the explosion animation and:

1. `rubble_type = LRGRUBLE` for `BUILDING`, otherwise `SMLRUBLE`, but only if
   `mode` (a death, not a removal), the type is not `COMMANDO`/`INFANTRY`, there
   is no `CONNECTOR_UNIT`/`HOVERING` and the cell is **fully on land**
   (`Access_IsFullyLandCovered`, `access.cpp:1049`);
2. `cargo_amount = GetNormalRateBuildCost() / 2` (+ `storage` for the raw);
3. `Access_DestroyGroundCovers(unit)`, then `UnitsManager_DestroyUnit`;
4. for buildings — `Access_DestroyUtilities(grid, true, …)`;
5. `UnitsManager_DeployUnit(rubble_type, team, grid, Randomizer_Generate(image_count))`,
   `rubble->storage = cargo_amount`. Mines leave no rubble
   (`units_manager.cpp:3720`).

The clearing: `UnitsManager_Popup_OnClick_StopRemove`
(`units_manager.cpp:1092-1113`) sets `bulldozer->build_time = 4` (a structure)
or `1` (a unit) and `ORDER_CLEAR`/`INIT`; the `UnitInfo::SpawnNewUnit`
`BULLDOZR` branch (`unitinfo.cpp:3441-3487`) demolishes the rubble in the
footprint, takes its cargo and returns the bulldozer to `ORDER_AWAIT`.

**The defect.** `destroy_unit` only removed the unit — no rubble appeared at
all; `ProcessOrderClear` was a stub, so there was nothing to clear.

**What was done.**

* `access::build_clearing(state, id, mode)` — a port of
  `UnitsManager_BuildClearing` (the type by the size, the cargo, the RNG frame,
  the ground cover and building utility removal).
* `unit_order::progress_explosion` calls `build_clearing(parent, true)` instead
  of `destroy_unit` — as C++ at `image_index_max / 2`.
* `production::finish_bulldozer_clearing` — a port of the `UnitInfo::SpawnNewUnit`
  `BULLDOZR` branch: demolishing `SMLRUBLE`/`LRGRUBLE` (for the large one —
  2×2), the cargo transfer, `ORDER_AWAIT`; `spawn_units` now skips a bulldozer
  with `build_time > 0` and an empty queue.

### 38.3 The 3×3 buttons on the left panel: the centering and behavior

**As in C++.**

* The captions: `Button::SetCaption(caption, x, y, …)` (`button.cpp:412-449`)
  builds `Rect bounds = {0, 0, width - x, height - y}` and centers the string
  **in it**: `Text_TextLine` (`text.cpp:772-783`) — `x = (swidth -
  (Text_GetWidth + 1)) / 2` (the shift only at `spacing > 0`),
  `y = ((height - y) - Text_GetHeight()) / 2`. The `Rect` has `uly = 0`, so
  `+ r->uly` in `button.cpp:433` adds nothing: `y` is part of the **compressed**
  centering area, not a shift. The offsets —
  `GameManager_MenuItemLabelOffsets` (`game_manager.cpp:275-278`): for the 3×3
  `x = 2`, `y = 2` (SURVEY/STATUS/HITS/AMMO/SCAN/GRID) or `y = 4`
  (COLORS/RANGE/NAMES); the font `FONT_2`.
* The behavior: every button — `CTInfo::display_button_*` and
  `SetRestState(rest_state)` (`GameManager_MenuClick*Button`,
  `game_manager.cpp:3800-3990`): SURVEY — the resource icons
  (`GameManager_RenderSurveyIndicator`), STATUS — the `IL_DSBLD`/`IL_SPEED`/
  `IL_SHOTS` icons (`DrawMap_RenderStatusDisplay`, `drawmap.cpp:444`), COLORS —
  the team color frame on the mobile units (`drawmap.cpp:581`), HITS/AMMO — two
  strips under the unit at `zoom > 8` (`drawmap.cpp:605-669`), RANGE/SCAN — the
  `ATTRIB_RANGE`/`ATTRIB_SCAN` circles (`GameManager_RenderScanRangeIndicators`,
  `game_manager.cpp:933-960`), GRID — the cell grid in the surface color
  (`DrawMap_RenderSimpleGridOverlay`/`…ComplexGridOverlay`, `drawmap.cpp:922/956`),
  NAME — the unit name (`DrawMap_RenderNamesDisplay`, `drawmap.cpp:747`).

**The previous behavior.** The first port centered the caption in the button's
**full** rectangle (`(height - font)/2 + y`), so the 3×3 captions shifted 1-2 px
down and 1 px right; the `x = 2` offset was ignored. Of the nine buttons only
SURVEY really worked — the rest changed the flag but drew nothing.

**The regression (2026-11-30).** In `caption_position()` the `y` offset stayed
added after the centering (`… / 2 + offset_y`), although the formula above has
no it: all the panel buttons' captions stood `y` pixels below the oracle
(FILES/PREFERENCES +2, SURVEY/STATUS/HITS/AMMO/SCAN/GRID +2, COLORS/RANGE/NAMES
+4). The single source of truth — `max_render::text::button_caption_position`
(the exact `button.cpp:433` formula), the X-FER menu uses it too
(`Button::SetCaption(caption, 1, 2)` — the same "shift instead of compression"
error).

**What was done.**

* `PanelButton::caption_offset()` — the 1:1 `(x, y)` table;
  `PanelButton::caption_position()` — the exact `SetCaption` formula;
  `Panels::draw_caption_colored` draws by it (the single source of truth).
* The new `max_app::overlays` module: GRID (the simple and "complex" surface
  color grid), COLORS, STATUS (the icons from `MAX.RES`, loaded in `Panels`),
  HITS, AMMO, RANGE, SCAN, NAMES — with the same geometry formulas as C++
  (`DrawMap_RenderUnitDisplays`/`Gfx_RenderCircle`/`DrawMap_RenderTextBox`).
* `SURVEY` stayed on the old resource icon layer; all nine buttons still toggle
  by the click (`ui::session_panel_button`).

### 38.4 The cursor table

**As in C++.** `GameManager_GetWindowCursor` (`game_manager.cpp:4215-4564`) —
the branch order: outside the map → `HANDPTR`; the turn end/a foreign turn →
`FRND_PTR`/`UNIT_NGO`; the unit does not take orders → `FRND_PTR`/`UNIT_NGO`;
an interrupted group order → the same; a ground builder's
`ORDER_BUILD`/`AWAIT_TAPE_POSITIONING` → `GameManager_GetBuilderUnitCursor`
(`:5829`); `ORDER_IDLE` → `GameManager_GetAirUnitCursor` (`:5937`, `ACTVTPTR`);
`ORDER_STATE_EXECUTING_ORDER` + a valid target → `GameManager_GetMilitaryCursor`
(`:6150`: `ENMY_PTR`/`PTR_FTRG`/`DISBLPTR`/`STEALPTR`/`UNIT_NGO`);
`targeting_mode` → `ENMY_PTR`/`UNIT_NGO`; `enter_mode` → `UNIT_GO`/`UNIT_NGO`;
by the class: air → `FRND_LOD`/`FRND_PTR`/`WAY_PTR`/`UNIT_GO`; land/sea →
`GameManager_GetUnitActionCursor` (`:5976`: `UNIT_GO`/`WAY_PTR`, `FRND_XFR` at
`unit->cursor == CURSOR_ARROW_NE`, `FRND_FIX` at `CURSOR_ARROW_E`, `PTR_RLD` at
`CURSOR_ARROW_S`, `FRND_LOD` at `CURSOR_ARROW_SW`); stationary → `FRND_LOD` by
the building type (`DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`), `FRND_XFR`/`PTR_RLD` by
the cursor mode, otherwise `FRND_PTR`/`UNIT_NGO`.

**The previous behavior.** `session_cursor` accounted only for "menu/panel →
HANDPTR", "the map without a selection → MAP_PTR", "over an own/foreign one →
FRND/ENMY", `targeting_mode` and the `load` mode. The X-FER (`FRND_XFR`),
repair (`FRND_FIX`), reload (`PTR_RLD`), `PTR_FTRG`, `WAY_PTR`, `ACTVTPTR`
cursors, as well as the building loading, were not selected at all — X-FER
showed the regular arrow.

**What was done.**

* `cursor::window_cursor(app, grid)` — the full `GameManager_GetWindowCursor`
  port together with `builder_unit_cursor`, `air_unit_cursor`,
  `unit_action_cursor`, `military_cursor`, `is_unit_next_to_position`,
  `ready_to_take_orders`, `is_valid_transfer_target`, `is_group_order_interrupted`.
* The cursor mode is taken from `HudState::cursor_mode` (a port of
  `UnitInfo::cursor`), `targeting_mode`/`enter_mode` — from the HUD (a port of
  the `UnitInfo` fields).
* `HudState::shift_pressed` + `App::set_shift_pressed` — `CURSOR_WAY` by
  `GameManager_IsShiftKeyPressed` (the SDL input layer does not pass the
  modifiers yet; the flag sets from the outside).
* `CURSOR_MAP` is no longer selected on the map: in C++ `GetWindowCursor` has no
  such branch, `MAP_PTR` is only the `Cursor_DefaultWindowCursorLut` record,
  which `GameManager_ProcessInput` always overrides.

### 38.5 Tests

* `max_core/tests/construction_economy.rs` (6): the raw instead of the gold, the
  warehouse does not go negative, the pause without spending and progress, the
  completion exactly at `build_time <= build_rate`, `NotEnoughMaterials` at the
  shortage, the plant gate, the resume after the delivery.
* `max_core/tests/rubble.rs` (7): `SMLRUBLE` behind a tank, no rubble for the
  infantry and on the water, `LRGRUBLE` behind a building, `mode = false`
  without the rubble, the determinism (the frame + the digest), the bulldozer
  clearing with the cargo transfer.
* `max_app/tests/cursor_table.rs` (12): the cursor per every mode (X-FER,
  repair, reload, load, targeting, the military far-target, air/`WAY_PTR`, the
  builder).
* `max_app/src/panels.rs` (+2): the 1:1 `caption_offset` by the C++ table and
  the exact caption centering (`y = 298 + 4` for the SURVEY/HITS/SCAN row,
  `330 + 6` for COLORS/RANGE/NAMES).
* `max_app/src/overlays.rs` (+3): the `world.cpp:536-539` grid colors, the
  `Gfx_RenderCircle` circle outline, the strip fill.
* `max_app/tests/*` after the fixes: 377 lib tests + all the integration ones —
  successful; `max_core` — 245 + 14 sets.

### 38.6 QA and artifacts

* The new **`panels.qa`**: the Tank mobilization (there are RANGE/SCAN/HITS/
  AMMO), turning on all nine buttons in turn by a panel click, `assert
  panel=NAME:on|off` (the new assert), `assert overlay>0` / `assert overlay=0`
  (the new assert — `RenderStats::overlay_pixels`) and 12 frames; the scenario
  **PASS**, the new `golden/panels` reference (12 PNG).
* `combat-tb` — the only drift (`combat-tb-after-ai.png`, 1.17 %): on
  the frame the killed AI unit's rubble appeared; the reference was regenerated
  deliberately. The other 14 sets — **0 drift**.
* The `panels-combined`, `panel-names`, `panel-status` etc. frames show the
  grid, the team frames, the hits/ammo strips, the names and the status icons.
* The new QA asserts: `assert panel=survey|status|colors|hits|ammo|range|scan|
  grid|names:on|off`, `assert overlay>=N`.

### 38.7 The full gate and artifacts

* **The full docker gate** `bash cicd/ci.sh` — **successful** (1284 s the first run,
  843 s the final one on the warm cache):
  * 1/4 `cargo check` + `cargo test` (default SDL3-from-source, `--features
    sound`, `--no-default-features`) — 377 max_app lib tests and all the
    integration ones (including `cursor_table` 12), `max_core` 245 + 14 sets
    (including `construction_economy` 6 and `rubble` 7);
  * 2/4 `max-brh-server` — `cargo test --workspace` — successful;
  * 3/4 — **21** QA scripts PASS (including the new `panels.qa`: 5 frames/12
    PNG) and **16** golden sets, drift **0**;
  * 4/4 soak — `soak-100.qa` 49,488 frames, `soak_headless --turns 120 --mode
    tb` — 120,826 frames, 28.65 s, 41 units, `early_end=false`, the RSS stable
    (the +84…+124 KiB growth between the runs — the allocator variation).
* **Windows UI** (`cicd/scripts/build-windows-ui.ps1`):
  `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,680,576 B,
  sha256 `8a4f320e728da42b17bb5da2b4d7000812d558f763ae1aa1c7420fcd08c6fb10`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it); the zip sha256
  `e232c0a155e6575af5dbec39a735bb0d882bc1078bddabc1cb8dcbbab589c7d2`.
* **Windows headless** (`cicd/scripts/build-windows.sh`):
  `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` — 11,034,212 B, sha256
  `7f08129d39dbef34843d9321c0b76eb0f042e9d71b85c200602a03cc85c183d2`;
  the zip sha256 `52b10483d530f3c180fc88db898311be8a28cd2a22f94dc7fd337faca1bf776f`;
  the wine smoke (`--help` + `--demo 1 tick`, the digest `0x6BB9`) — OK.

---

## 39. The plants produce on materials, the plant animation as in the original, COLORS — the team color — **done** (2026-11-21)

Three Turn Based defects found after 011629f. The oracle — `origins/max-cpp-port`
(unchanged), the data — `origins/max-original/MAX.RES`/`COLOR.PAL`, the spec
`origins/max-original-dasm/formats/unit-animation.md`, the save `save10.dta`.

### 39.1 The plants produced nothing: they paid in gold instead of materials

**C++.** A plant spends **materials** (`Cargo_GetRawConsumptionRate`,
`cargo.cpp:140`), not the team credits:

* `UnitInfo::StartBuilding` (`unitinfo.cpp:2755-2760`):
  `complex->material -= Cargo_GetRawConsumptionRate(unit_type, GetMaxAllowedBuildRate())`,
  `complex->power -= ...`, `complex->workers -= ...`;
* `Cargo_GetNetProduction` (`cargo.cpp:88-95`): while `ORDER_BUILD` and the
  state is not `ORDER_STATE_UNIT_READY`, in the complex balance every turn
  `raw -= Cargo_GetRawConsumptionRate(unit, GetMaxAllowedBuildRate())`;
* `ProductionManager::ValidateIndustry` (`production_manager.cpp:673-707`):
  `total.raw < 0` → `UnitsManager_SetNewOrder(unit, ORDER_BUILD,
  ORDER_STATE_BUILD_ABORT)`; `ProductionManager_UpdateIndustryOrders`
  (`production_manager.cpp:467-492`) later resumes `ORDER_HALT_BUILDING_2` when
  the materials appeared;
* `GameManager_SpawnNewUnits` (`game_manager.cpp:8076-8094`):
  `build_time <= build_rate` → `build_time = 0`, `SpawnNewUnit()`;
* the queue: `FactoryBuildMenu::Build` (`buildmenu.cpp:1171-1203`) puts the
  whole `build_queue` into `build_list`, `build_time = GetTurnsToBuild(head)`,
  `SetBuildRate`, `BuildOrder()`.

**The port before the fix.** `production.rs::charge_units` wrote
`cost_per_turn = Cargo_GetRawConsumptionRate` off the **team gold** (the
abstraction introduced in 011629f), while the C++ `GameManager_ManageEconomy`
does not touch the gold for the production. In a real match the credits after
the mobilization are usually zero → every turn `PausedNoGold`, `build_time` does
not move: "the plant is on, but the units are not produced". That was the
defect.

**Done.** `max_core::production`:

* `team_raw_materials(state, team)` — the `storage` sum of the **stationary**
  buildings with `CARGO_TYPE_RAW` (`victory::cargo_type_of`: the mine, `ADUMP`,
  the greenhouse, the barracks). In C++ this is `Complex::material` +
  `Complex::Transfer` (`complex.cpp:161-189`); the connectors do not merge in
  the port (§20), so the base warehouse is counted as the team;
* `spend_team_raw_materials` — the same write-off in the
  `UnitsManager_StationaryUnits` order (`Complex::Transfer`), without going
  negative;
* `charge_units` for a plant: `cost = Cargo_GetRawConsumptionRate(builder,
  build_rate)`, not enough — `PausedNoMaterials` (the new variant instead of
  `PausedNoGold`), the order stays in the queue, `build_time` does not move;
* `can_afford_turn` for a plant — the materials, for a mobile builder — its
  warehouse (as before);
* the team gold is **not written off** for the production under any conditions.

The order is the old one and matches C++: `commit` (P4: `ORDER_BUILD`/`INIT`,
`build_time`, `build_rate`, `build_list`) → `start_building`
(`ORDER_STATE_EXECUTING_ORDER`) → every turn `charge` → `SpawnNewUnits`
(`build_time <= build_rate` → `SpawnNewUnit`, the queue `Remove(0)`,
`repeat_build` → `PushBack`).

### 39.2 The powered plant animation: a static body, the blinking — the palette

**C++.** The plants do not flip the frames over time: `TRAINHAL`/`LIGHTPLT`/
`LANDPLT`/`AIRPLT`/`SHIPYARD` in `MAX.RES` have exactly **two** body frames
(`image_base` — off, `image_base + 1` — working) and 8 connector frames.
`UnitInfo::StartBuilding` (`unitinfo.cpp:2789`) draws `image_base + 1`,
`SpawnNewUnit` — `image_base` (`unitinfo.cpp:3507`), `CancelBuilding` —
`image_base` (`unitinfo.cpp:4246`). The visible "blinking" is given by the
**palette cycles** `World::InitColorCycles` (`world.cpp:542-557`): the `+1`
frame uses the slots 9–12 (9 fps), 13–16 (6), 17–20 (9), 21–24 (6), 25–30 (2).
The DOS footage (`unit-animation.md` §7.2/§7.3) confirmed: the building bodies
do not flip at rest, the beacons/indicators blink by the palette.

**The port before the fix.** `WORKING_BUILDING_ANIM_FRAME_SECONDS = 1/30`
flipped the plant's frame block on every tick — too fast and not matching the
original; besides, the working plant drew frame 0 (off), because `+1` was added
only at `ORDER_POWER_ON`.

**Done.** The building per-frame cycle mechanism was removed
(`WORKING_BUILDING_ANIMATION_ENABLED`/`WORKING_BUILDING_ANIM_FRAME_SECONDS`/
`working_building_frame_block`/`FrameAnimation::work_step`).
`render::factory_on_frame_active` = a plant in `ORDER_BUILD` without
`UNIT_READY`/`BUILD_CANCEL`/`BUILD_ABORT`; `unit_frame_index_for_angle` for such
a plant takes `image_base + 1`, for a ready/stopped one — `image_base`. The
blinking — the existing 1:1 palette cycles (`max_render::palette::COLOR_CYCLES`,
11 ranges at 2/6/8/9/10 fps, `dt = 0` does not rotate). The frame tests compare
the **periods**: over 1/30 s the frame and palette do not change, over 1 s the
cycles make 9/6/9/6/2/6/8/8/10/6/6 steps.

### 39.3 COLORS: the team color (red/green/blue/gray), not the derelict

**C++.** `DrawMap_RenderUnitDisplays` (`drawmap.cpp:581-598`): at
`GameManager_DisplayButtonColors` and `!(unit->flags & STATIONARY)` around the
unit `DrawMap_RenderColorsDisplay` (`drawmap.cpp:511`, 4 lines along the
footprint) draws in `COLOR_RED (1)`/`COLOR_GREEN (2)`/`COLOR_BLUE (3)`/`0xFF`/
`COLOR_DERELICT (0xA9)`. The color is chosen by the `HASH_TEAM_*` bits in
`unit->flags`; the `UnitInfo` constructor (`unitinfo.cpp:179`) adds
`UnitsManager_TeamInfo[team].team_units->hash_team_id`, and that is set on the
slots in `ResourceManager_InitTeamUnits` (`resource_manager.cpp:969-981`):
RED 0x2000, GREEN 0x1000, BLUE 0x800, GRAY 0x400, ALIEN/derelict 0x8000.
`team_clan` has nothing to do with the frame color — it sets the mine's clan
frames (`unitinfo.cpp:282`, `image_base = (team_clan - 1) * 2`) and the trade
modifiers (`clans.cpp`).

**The port before the fix.** `overlays::team_frame_color` read `HASH_TEAM_*`
from `unit.flags`, but the port never set these bits → **all** the frames drew
in the derelict 0xA9 color.

**Done.** `overlays::team_color_index(team)` repeats the C++ slot→color mapping
(`max_core::team::hash_team_id`), `team_frame_color` first accounts for the
`flags` bits (the loaded V70 saves come this way), otherwise takes the same
mapping from `unit.team`. The stationary buildings are still skipped
(`!(flags & STATIONARY)`). The bits are deliberately not written into the new
units' `flags`: the flag set is part of the canonical digest, the reference C++
vector (`tools/sim_vectors`) was built without them — visually and by the
meaning the mapping is equivalent.

### 39.4 Tests

* `max_core/tests/production.rs` (28):
  +`factory_produces_with_zero_gold_and_pauses_until_materials_return` (0
  credits, 1 material → a turn, the pause, the delivery → `SpawnNewUnit`),
  +`team_raw_materials_sums_raw_stationary_storage` (ADUMP+the mine, the fuel
  warehouse and the tank do not count), +`team_hash_ids_match_the_cpp_color_slots`;
  the plant tests were moved from the gold to the materials
  (`factory_queue_spawns…`, `repeated_build…`, `two_speed_build…`, `cancel…`,
  `missing_materials_pause…`, `finish_turn…`, the determinism).
* `max_core/tests/construction_economy.rs` (6):
  `factory_pays_base_materials_and_never_goes_negative` — 0 credits, the
  warehouse 1 → a turn, the pause without the minus, the order intact.
* `max_app/tests/building_animation.rs` (5):
  `factory_with_a_queue_holds_its_on_frame_and_blinks_only_via_the_palette` —
  over 1/30 s the frame does not change (the "too fast" regression), over 1/6 s
  the palette stepped, over 1 s the steps 9/6/9/6/2/6/8/8/10/6/6, `UNIT_READY`
  → frame 0.
* `max_app/tests/building_frames.rs` (9):
  `working_factory_holds_the_on_frame_and_an_idle_factory_is_off` — the `+1`/
  `0`/`0` frames for the working/ready/stopped one, the 10 tape frames (2
  bodies + 8 connectors), the frames differ.
* `max_app/tests/overlay_colors.rs` (2): 4 teams draw 4 different colors
  (per-frame, before/after the COLORS on), ALIEN → 0xA9, a stationary plant
  gets no frame, the `HASH_TEAM_*` bits from the save are accounted.
* `max_core` — 245 lib + 14 sets; `max_app` — 377 lib + all the integration
  ones (33 sets) successful.

### 39.5 QA and golden

* `production.qa` — the plant part was extended: after 2 turns
  `assert unit=Infantry`, `assert gold>=150` (the credits are not spent — the
  plant pays in materials) and `select type Mining Station` +
  `assert unit-storage>=1`; the `factory-work-a/b` comments — the static body +
  the palette cycles. The scenario PASS.
* The references were deliberately updated for the fixed behavior:
  `golden/production/factory-work-a.png`, `factory-work-b.png` (the
  `image_base + 1` frame, without the flipping) and
  `golden/panels/panel-colors.png`, `panels-combined.png` (the team color
  instead of the derelict).
* All 21 QA — PASS; golden: 16 sets, drift **0**. The residual 0.6 % in
  `mine-selected`/`portrait`/`survey`/`survey-button` — the stale panel
  captions since 011629f (the text, not the map), below the 1 % threshold and
  unrelated to this task.

### 39.6 The full gate and artifacts

* **The full docker gate** `bash cicd/ci.sh` — **successful**, `CI_EXIT=0` (921 s on
  the final tree; 833/1203 s — the previous runs):
  * 1/4 `cargo check` + `cargo test` (default GUI/SDL3-from-source, `--features
    sound`, `--no-default-features`): `max_app` 377 lib tests + 33 integration
    sets (including the new `overlay_colors` 2 and `building_animation` 5),
    `max_core` 245 lib + 14 sets (including `production` 27 and
    `construction_economy` 6); `max_assets` 10 + `max_render` 85 + the
    doc-tests — all successful;
  * 2/4 `max-brh-server` — `cargo test --workspace` — successful;
  * 3/4 — **21** QA scripts PASS (including the updated `production.qa`:
     5835 frames, 27 PNG, the plant releases the infantry, the gold untouched)
    and **16** golden sets, drift **0**;
  * 4/4 soak — `soak-100.qa` 49,813 frames; `soak_headless --turns 120 --mode
    tb` — 120,826 frames, 28.55 s, 41 units, `early_end=false`, RSS +116 KiB
    (stable).
* **Windows UI** (`cicd/scripts/build-windows-ui.ps1`, MSVC + vcpkg
  SDL3): `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,680,064 B,
  sha256 `34abcd8dcda9fd7ad9c434c9360f8d0488d88d86b070e8112e5014f40d05a3a4`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it); the zip sha256
  `bc0880e83ed434b392e0cdc5741bf3a89f190235b51042f9261b1b84b771c412`;
  `--help` OK.
* **Windows headless** (`cicd/scripts/build-windows.sh`, the mingw-w64
  Docker cross): `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` —
  11,040,032 B, sha256
  `06df484484aedb1d26084e33d9ef6eeb101893293b13787521a98a00676799db`;
  the zip sha256
  `43d7b0021a3e02d79e05448b51d8dac7f0bdbc2a518ef19c12414680bbfb778e`;
  the wine smoke `--help` + `--demo SAVE1.CAM --turns 1` — OK, `units=312`,
  `state_digest=0x6BB9`, `state_checksum=0x408A`, `replay_crc=0x5561` (the
  digest did not change: the unit flags were untouched).

### 39.7 The deliberate divergences

* The building complexes do not merge by the connectors (`TestConnections`), so
  the plant's materials are taken from the team's shared warehouse, not from
  the complex; in C++ at a broken link the plant would stop. The rate formula,
  the write-off moment, the pause/resume and the spawn — 1:1.
* The whole `ProductionManager` (the energy/workers, `OptimizeIndustry`, the
  mine redistribution) stays a TODO: `ValidateIndustry` also checks `power`/
  `workers`, the port — only the materials. The energy in C++ is managed by the
  generator power-on, not by a production refusal.
* The port's plant releases the unit onto the neighboring cell and immediately
  starts the next one from the queue; C++ holds the ready unit inside
  (`ORDER_IDLE`/`STORE`) until the player's order and only then starts the next
  queue position (`UnitsManager_ActivateUnit`). The simplification predates
  this task.

---

## 40. The complexes and connectors 1:1, the AWAC plant from the complex stock, the explicit-only construction cancel — **done** (2026-11-21)

Three Turn Based defects from the user report. The oracle — `origins/max-cpp-port`
(unchanged), the data — `origins/max-original/MAX.RES`, QA — `qa`.

### 40.1 How C++ models the complex, connectors and capacities

**The graph.** `UnitInfo::connectors` (`unitinfo.hpp:468`) — 8 direction bits
(`CONNECTOR_NORTH_LEFT` … `CONNECTOR_WEST_BOTTOM`) plus the service
`CONNECTION_BEING_TESTED` (`0x400`). `UnitInfo::IsComplexMember`
(`unitinfo.hpp:255`) — `(flags & (CONNECTOR_UNIT | BUILDING | STANDALONE)) &&
!(flags & GROUND_COVER) && id != NO_ID`. `Access_GetTeamBuilding`
(`access.cpp:2157`) looks for a team building on the cell with
`GetOrder() != ORDER_IDLE` and `IsComplexMember()` — so a building finished on
the site (`ORDER_IDLE`/`BUILDING_READY`) joins the complex only after
`UnitsManager_BuildingReady` (RestoreOrders).

**The connection.** `UnitsManager_UpdateConnectors`
(`units_manager.cpp:2051-2225`) for the eight directions:
`NORTH_LEFT (gx, gy-1)`, `SOUTH_LEFT (gx, gy+size)`,
`NORTH_RIGHT/SOUTH_RIGHT (gx+1, …)` — only for `BUILDING`,
`EAST_TOP (gx+size, gy)`, `WEST_TOP (gx-1, gy)`, plus
`EAST_BOTTOM/WEST_BOTTOM` for buildings. The own unit gets the direction bit;
the neighbor — the paired bit: for `CONNECTOR_UNIT`/`STANDALONE` always the
"left/top" variant, otherwise the choice between the two pair variants by
whether the neighbor matches the building on the adjacent cell
(`Access_GetTeamBuilding`) — i.e. a long building connects "along its long
side". Then `AttachToPrimaryComplex()` and `Access_UpdateResourcesTotal(complex)`.

**The merge.** `UnitInfo::AttachToPrimaryComplex` (`unitinfo.cpp:2054-2131`)
iterates the neighboring complexes and takes the **smallest** `Complex::id` (or
`TeamUnits::CreateComplex`, if there are no neighbors), then
`UnitInfo::AttachComplex` (`unitinfo.cpp:1978-2052`) recursively re-binds the
building and the whole connected subgraph: `Complex::Grow` of the new one,
`Complex::Shrink` of the old one (at zero buildings `TeamUnits::RemoveComplex`).
The recursion stops at a building already bound to the target complex.

**The split.** `UnitInfo::DetachComplex` (`unitinfo.cpp:2275-2313`) removes the
building, marks it `CONNECTION_BEING_TESTED`, finds the first unchecked
neighbor — its group stays in the old complex (`TestConnections`,
`unitinfo.cpp:2133-2203`, recursively marks the group), the other unchecked
groups get `CreateComplex` + `AttachComplex`, then `Access_UpdateResourcesTotal`
for the new and the "main" groups. The detached building is temporarily bound
to the new complex (`complex = new_complex`), so the `AttachComplex` recursion
does not cover the whole old graph through its bits.
`UnitsManager_RemoveConnections` (`units_manager.cpp:1556-1709`) is called
before a building destruction/transfer: first `DetachComplex`, then the
neighbors' paired bits are removed by the same rules.

**The stock and capacity.** `Complex::GetCargoInfo` (`complex.cpp:136-147`) —
the `Cargo_GetInventory`/`Cargo_GetCargoCapacity` sum of all the complex's
buildings (`Cargo_GetInventory`, `cargo.cpp:30` — `storage` by the cargo type;
`Cargo_GetCargoCapacity`, `cargo.cpp:50` — `ATTRIB_STORAGE`). `Complex::Transfer`
(`complex.cpp:178-203`) changes the `material/fuel/gold` cache and distributes
the difference over the members' warehouses in the `UnitsManager_StationaryUnits`
order through `TransferCargo` (`complex.cpp:149`, the `ATTRIB_STORAGE` limit).
`Access_UpdateResourcesTotal` (`access.cpp:912-934`) recomputes the cache every
turn: `Cargo_GetNetProduction(unit, false) + Cargo_GetInventory(unit)`;
`UnitInfo::UpdateProduction` (`unitinfo.cpp:2904-2960`) then distributes the
cache over the warehouses (`storage = min(complex->field, ATTRIB_STORAGE)`,
`complex->field -= storage`).

### 40.2 The defect and the fix

**The port (§20/§30/§39).** Every building got **its own** complex
(`spawn_unit` → `AttachComplex(CreateComplex)`), `UpdateConnectors` was a stub
(`unit_order.rs`), `DetachComplex` — only `Shrink`. So the plant did not see the
`ADUMP`/mine standing nearby: its complex cache counted only itself. In §39
this was compensated by the "team shared warehouse"
(`production::team_raw_materials`), which contradicts the oracle: the plant pays
with **its own** complex's raw, and a foreign warehouse (without the connectors)
does not pay for the construction.

**Done.** The new `max_core/src/complex.rs` module: `unit_size`,
`team_building_at`, `connected_building`, `update_connectors`, `attach_complex`,
`attach_to_primary_complex`, `test_connections`, `first_untested_connection`,
`detach_complex`, `remove_connections` — a line-by-line port of the listed
functions (including the detached building's temporary binding in
`DetachComplex`). The call points: `spawn_unit` (after `Hash_MapHash.Add` and
`update_map_status`, if the order is not `ORDER_IDLE`), the
`ORDER_AWAIT_SCALING`/`EXPAND` completion
(`unit_order::process_order_await_scaling`), the order change at the `EXPAND`
stage (`GameState::set_order` and packet 08 — as
`UnitsManager_NewOrderWhileScaling`), `GameState::destroy_unit`
(`UnitsManager_RemoveConnections` → the complex split and the neighbor bit
removal).

The economy: `production::complex_raw_materials` (the complex's raw) and
`spend_complex_raw_materials` (the write-off from the complex **members'**
warehouses in the `UnitsManager_StationaryUnits` order, without the minus — the
QA requirement). `charge_units`/`can_afford_turn` no longer use
`team_raw_materials` (the function was removed).
`UnitInfo::StartBuilding`/`ValidateIndustry` in C++ write off the same way; the
complex cache (`Access::UpdateResourcesTotal`) in the port counts the same sum,
but the building plant's `raw` consumption is subtracted in the
`ProgressBuildState` phase (`cargo_get_net_production_for_total` returns it into
the cache), so as not to write the rate off twice and not to go negative;
`power`/`life` stay C++-exact in the cache (the port does not validate them
yet).

Along the way `spawn_unit` repeats `UnitsManager_DeployUnit`
(`units_manager.cpp:2382-2384`): the new unit's warehouse is empty, except the
`GAME_STATE_12_DEPLOYING_UNITS` phase. Earlier a just built `ADUMP`/`FDUMP`/
`GOLDSM` appeared filled and gave unjustified raw into the complex stock. The
landing sets the cargo explicitly (`deploy_team_supplies`), the tests — too.

The determinism: `GameState::snapshot_bytes` (and hence the `crc::state_digest`
CRC) now contains `UnitInfo::complex` and `TeamUnits::complexes` (id, material,
fuel, gold, power, workers, buildings); `UnitInfo::connectors` was already
there. The complex split/merge changes both the snapshot and the CRC.

### 40.3 The AWAC finishes from the complex's shared stock

The scenario: `AIRPLT` + two `ADUMP`s adjacent (`(12,10)`/`(13,10)`), 80 raw.
`UpdateConnectors` merges them into one complex, `complex_raw_materials = 80`.
The test `production.rs::awac_completes_from_the_merged_complex_pot`: the AWAC
order at 4×, the first turn — 36 (`3 × 12`), the second — 12 (the
`build_time = 2` remainder cuts `GetMaxAllowedBuildRate` to 2×), `SpawnNewUnit`
releases the AWAC, 32 stays in the stock. Without the connected warehouse the
plant stands on `PausedNoMaterials`, even if the team has raw
(`factory_without_connected_storage_pauses...`) — as `ValidateIndustry` in C++.

### 40.4 The construction cancel — explicit only

`GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5927-5931`): for
`BUILD_IN_PROGRESS` the cursor `CURSOR_UNIT_NO_GO`, no movement order on the map
is created; the exception — `UNIT_READY` (`CURSOR_UNIT_GO`, the ordered
leaving, A1). The cancel — `UnitsManager_Popup_OnClick_BuildStop` →
`ORDER_BUILD`/`BUILD_CANCEL` → `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231`).
The 2de7085 port cancelled the construction at any new order
(`cancel_build_for_new_order` in the 08/38 packets and `set_order`) — this
contradicted the oracle and was rolled back: the function was removed, `ui.rs`
at an RMB during the construction issues no order and prints
"Cannot move while building … use stop". The finished site is untouched: a
click on a nearby cell issues `ORDER_ACTIVATE`/`IN_TRANSITION`. The plant
`stop` is still `HALT_BUILDING` (the order lives, the continuation — `start`).

### 40.5 Tests and QA

* `max_core` — 249 lib tests (including `complex.rs`: the neighbor merge, the
  connector chain, the destruction split, the complex snapshot/CRC) + 14 sets.
  The new ones: `production.rs::awac_completes_from_the_merged_complex_pot`,
  `construction_economy.rs::factory_pays_the_connected_complex_materials_and_never_goes_negative`,
  `factory_without_connected_storage_pauses_even_with_team_materials`,
  `transfer.rs::xfer_takes_materials_from_the_whole_connected_complex`,
  `builder_cancel.rs` (move/08/38 do not cancel the construction; the explicit
  `stop` — cancels).
* `max_app` — 377 lib + 32 integration sets: the interactive
  `right_click_while_building_is_no_go_and_keeps_the_site` (the
  `CURSOR_UNIT_NO_GO` cursor, no order, the site/slab intact), `unit_menu` —
  the explicit `stop` through the popup;
  `cursor_table::builder_in_build_progress_is_unit_no_go`.
* QA: `production.qa` builds an `ADUMP` adjacent to the shop and the mine and
  puts 60 raw into the complex stock (`complex raw`, now `Complex::Transfer`
  over the warehouses), then the Infantry is released from the complex;
  `build-cancel.qa` was rewritten: `move near refused` (NO_GO) + the explicit
  `stop`; `xfer.qa` — the shared stock: `spawn at 29 22 ADump` adjacent to the
  mine, `complex raw 100` (the ADUMP gets 50 from the shared stock), then the
  old 5/3 transfer through `TransferMenu`. For the precise placement the QA
  command `spawn at X Y NAME` was added.
  All 21 QA PASS; 16 golden sets, drift 0 (re-shot
  `golden/production/factory-work-a|b`, `production-done`,
  `golden/build-cancel/*` — 4 frames, `golden/xfer/menu|selected|set`).

### 40.6 The gate and artifacts

* **The full docker gate** `bash cicd/ci.sh` — **successful**, `CI_EXIT=0`, 925 s
  (the final tree; the first run — 1276 s):
  * 1/4 `cargo check` + `cargo test` (default GUI/SDL3-from-source, `--features
    sound`, `--no-default-features`): `max_core` 249 lib + 14 sets (including
    `complex` 4), `max_app` 377 lib + 32 integration sets (including
    `right_click_while_building_is_no_go_and_keeps_the_site`),
    `max_assets` 10, `max_render` 85, the doc-tests — all successful; `max_net`
    86 (on the Windows host one enet test `service_with_zero_timeout…` fails due
    to the environment, in the Linux gate — successful);
  * 2/4 `max-brh-server` — `cargo test --workspace` — successful;
  * 3/4 — **21** QA scripts PASS (`production.qa` 5835 frames/27 PNG,
    `build-cancel.qa` 299 frames/4 PNG, `xfer.qa` 1332/4) and **16** golden
    sets, drift **0** (including the updated `production/` 27 frames and
    `build-cancel/` 4 frames);
  * 4/4 soak — `soak-100.qa` 49,813 frames; `soak_headless --turns 120 --mode
    tb` — 120,826 frames, 35.04 s, 41 units, `early_end=false`.
* **Windows UI** (`cicd/scripts/build-windows-ui.ps1`, MSVC + vcpkg
  SDL3): `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,704,128 B,
  sha256 `e32900333dc453d19b632140cceeadf5016f344bdc461ad70dddd67e97718f9c`
  (PE32+ x64, Subsystem=2 GUI, `SDL3.dll` next to it); the zip sha256
  `7a3272d9fef47f391cb901de3bf2106f63efa0fcd976524b533944fd54045ffc`;
  `--help` OK.
* **Windows headless** (`cicd/scripts/build-windows.sh`, the mingw-w64
  Docker cross): `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` —
  11,054,858 B, sha256
  `6efb8c6570234157c7462ccfd22655767c627e484fcdd6e2a6ec1ec008ab8d7e`;
  the zip sha256
  `8bc03237573551466e47a1b679e0b9f5357ada134126b73899216f3776a38cd4`;
  the wine smoke `--help` + `--demo SAVE1.CAM --turns 1` — OK, `units=312`,
  `state_digest=0x733D` (the snapshot now contains the complexes),
  `state_checksum=0x408A`, `replay_crc=0x5561`, `snapshot=788740B`. The
  `--help`/`--demo` check — through the `bcryptprimitives` shim.

### 40.7 The deliberate divergences (the §39.7 update)

* The complexes now merge by the connectors 1:1 (§40.2), so the §39.7 item "the
  plant's materials are taken from the team's shared warehouse" no longer
  acts: the plant pays from its own complex.
* The `raw` write-off moment of a building plant: C++ accounts it in
  `Access_UpdateResourcesTotal` (through `Cargo_GetNetProduction`), the port —
  in `ProductionManager::charge_units` (`ProgressBuildState`), with the pause
  instead of the negative `storage`; the total per-turn consumption is the
  same.
* The `Power`/`workers` (`Cargo_ApplyUnitConsumption`) are not validated in the
  port yet (`OptimizeIndustry` — TODO); `raw` — validated.
* The port's plant still releases the unit onto the neighboring cell and
  immediately takes the next queue position (C++ holds the ready unit inside
  until the player's order) — the simplification predates this task.

---

## 41. The AIRPLT unit exits by the order, the pixel missiles, the X-FER arrow, the combat sounds — **done** (2026-11-21)

Four Turn Based defects from the user report. The oracle — `origins/max-cpp-port`
(unchanged), the data — `origins/max-original/MAX.RES` / `assets/PATCHES.RES`, QA —
`qa`.

### 41.1 The built aircraft stands ON the plant until the player leads it out

**As in C++.** `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3489-3520`), the
`flags & STATIONARY` branch:

```cpp
factory_unit = UnitsManager_DeployUnit(GetConstructedUnitType(), team, GetComplex(),
                                       position_x, position_y, 0, false, true);  // :3491
factory_unit->SetParent(this);                       // :3495 — the unit's parent — the plant
factory_unit->SetOrder(ORDER_IDLE);                  // :3496
factory_unit->SetOrderState(ORDER_STATE_STORE);      // :3497 — "in the hold"
factory_unit->scaler_adjust = 4;                     // :3500 — compressed, not drawn
build_list.Remove(0);                                // :3504
if (repeat_build) build_list.PushBack(&factory_unit->unit_type);
SetParent(factory_unit.Get());                       // :3513 — the PLANT's parent — the unit
storage = 1;                                         // :3515
orders = ORDER_BUILD; state = ORDER_STATE_UNIT_READY; // :3517-3518
```

`position_x/position_y` — the plant's `this->grid_x/grid_y` (`:3488-3489`), no
free nearby cell is searched. The ready unit is `ORDER_IDLE`, so
`Access_GetTeamUnit` (`access.cpp:1813`) does not select it, and
`UnitInfoGroup::IsRelevant` does not draw it; the plant's `storage = 1` — a
counter.

**How the player leads it out.**
* a repeated plant click: `UnitsManager_Popup_InitFactories`
  (`units_manager.cpp:869-872`) sees `ORDER_STATE_UNIT_READY` and calls
  `UnitsManager_Popup_PlaceNewUnit` (`:833-855`) — the menu does **not open**,
  `GameManager_EnableMainMenu(parent)` selects the ready unit (`parent` — the
  one whose parent is the plant);
* a nearby cell click: `GameManager_GetAirUnitCursor` (`game_manager.cpp:5937-5962`)
  gives `CURSOR_ACTIVATE`, and `GameManager_ManagePlayerAction` (`:6918-6926`)
  issues the **plant** `ORDER_ACTIVATE`/`ORDER_STATE_EXECUTING_ORDER`;
* `UnitsManager_ActivateUnit` (`units_manager.cpp:3826-3913`): `client =
  unit->GetParent()`, the cell check, `--unit->storage`,
  `unit->SetParent(nullptr)`, then `if (build_list.GetCount() > 0)`
  `ORDER_BUILD` + `build_time` + `StartBuilding()` (`:3843-3848`) — **here** the
  next queue order starts; the aircraft gets `ORDER_MOVE`/`INIT`, `move_to` =
  the click, `ScaleUnit(EXPAND)` (`:3859-3867`) and takes off (`ExecuteMove` →
  `ORDER_TAKE_OFF`), a ground one — is moved to the click cell
  (`UnitsManager_UpdateMapHash`, `:3873`);
* the AI: `TaskCreateUnit::BeginTurn` (`taskcreateunit.cpp:147-155`) hangs
  `TaskActivate`, which looks for the first passable cell around the plant
  (`taskactivate.cpp:104-167`) and issues the same order
  (`unit_order::issue_factory_exit`).

**The defect.** `production::spawn_new_unit` searched a free nearby cell
(`find_spawn_cell`) and placed the unit on the ground; the plant immediately
started the next order (the "auto-start"), while
`ORDER_ACTIVATE`/`UnitsManager_ActivateUnit` were TODO(restore orders). The
aircraft appeared on the ground next to the AIRPLT and exited without an order.

**What was done.**
* `production::spawn_new_unit` (the `is_factory` branch): the spawn **on the
  plant's cell**, `orders = ORDER_IDLE`, `state = ORDER_STATE_STORE`,
  `scaler_adjust = 4`, `parent = the plant`; the plant gets `parent = the
  unit`, `storage = 1`, `Build`/`UnitReady`; the queue auto-start was removed
  (it is now in `ActivateUnit`);
* `unit_order::activate_unit` — a port of `UnitsManager_ActivateUnit` (air:
  `Move`/`Init` + `ScaleUnit(EXPAND)`, ground: `UpdateGridPosition` to the
  click cell, `ScaleUnit(EXPAND)`; a refusal — `RestoreOrders`, the plant stays
  `UNIT_READY`);
* `unit_order::issue_factory_exit` + `activation_exit_cell` — the AI path
  (`TaskActivate`), used by `TaskCreateUnit` in the `ACTIVATING` state
  (`ai/tasks/create.rs`);
* `hud::build_activate_order` (the **08/P3** packet, `parent_unit` = the ready
  unit) + the RMB branch in `ui.rs` — the player path up to `CURSOR_ACTIVATE`;
* `hud::build_air_move_order` — the aircraft now moves by the `ORDER_MOVE`/`INIT`
  order (the 08/P3 packet), the `AirPath` path is counted by the simulation
  (`unit_can_move` deliberately excludes `MOBILE_AIR_UNIT` — the ground
  `Packet38Move` does not fit it);
* `App::open_unit_menu`: a plant in `UNIT_READY` does not open the menu, but
  selects the ready unit (`Popup_InitFactories` → `PlaceNewUnit`) and prints
  the hint;
* the AI no longer issues tasks to a unit "in the hold" (`Idle`/`Store`):
  `TaskManager::find_task_for_unit` — as C++ (`GetOrder() != ORDER_IDLE`).

**The tests.** `max_core/tests/production.rs`:
`air_plant_keeps_the_built_fighter_on_its_cell_until_activated` (the unit on
the plant's cell, `parent`, `Store`, `scaler_adjust`, after
`issue_factory_exit` — `HOVERING` and the cell exit), `air_plant_unit_stays_inside_without_a_launch_order`,
`repeated_build_keeps_producing_after_the_unit_is_launched`.
`max_app/tests/airplant_launch.rs` (6 tests): the `ORDER_ACTIVATE` packet
targets the plant and carries the unit in `parent_unit`, a click inside the 2×2
issues no order, no order builds for a ground unit, `App::apply` + `App::tick`
lead the fighter out (`HOVERING`, the cell changed, `parent` removed),
`open_unit_menu` selects the unit.

**QA.** `production.qa` after `assert unit=Infantry` now checks
`factory-ready=yes` + `unit-stored=Infantry` (the `factory-unit-ready` frame),
then `unit-menu open` (selects the unit, the menu does not open) →
`launch near` → `assert unit-order=await` + the `factory-unit-launched` frame →
`factory-ready=no`, `unit-stored=none`. The new QA commands: `launch near|grid
X Y`, `assert factory-ready=yes|no`, `assert unit-stored=NAME|none`.

### 41.2 The missiles fly a pixel STRAIGHT LINE, not by the cells

**As in C++.** `AirPath::Execute` (`airpath.cpp:175-295`) for `MISSILE_UNIT`:

```text
m_step_x += m_delta_x;                          // :219-220
position_x = (m_step_x >> 16) + m_start_x;      // :222-223
grid_x = (position_x >> 6) - unit->grid_x;      // :226-227
if (grid_x || grid_y) Paths_DrawMissile(unit, position_x, position_y);  // :229-232
unit->OffsetDrawZones(offset_x, offset_y);      // :240 — unit->x/y := position
unit->grid_x = unit->x >> 6;                     // :241-242
--m_length;                                      // :244
if (m_length == 0) Paths_FinishMove(unit);       // :281-283
```

`m_start_*` — the launch cell center pixel, `m_delta_*` — the 22-bit step
fraction (`AirPath::AirPath`, `:54-55`: `(distance << 22) /
euclidean_distance`), `Paths_GetMissilePath` (`units_manager.cpp:4759-4774`)
sets `length = distance / 4`. `Paths_DrawMissile` (`:362-406`) places three
particles on the "old pixel → new pixel" segment (`scaled = (position -
unit->x) << 16 / 3`), `Paths_FinishMove` (`:408-420`) lands the hit
`parent->Attack(grid)` and destroys the projectile.

**The defect.** The port led the projectile as a unit: `air_path_execute` →
`IN_TRANSITION` → `unit_move` (one cell per tick by `DIRECTION_OFFSETS[angle]`),
i.e. along the 8-direction broken line; the trail was placed by the cell
centers.

**What was done.** `unit_order::missile_path_execute` — the per-pixel step per
C++ (`m_step`, `position`, `OffsetDrawZones`, `grid >> 6`, `Paths_DrawMissile`,
`m_length`, `Paths_FinishMove`), called from `path_execute` for `MISSILE_UNIT`;
`spawn_missile_trail` accepts the pixel segment and places the particles on it;
`render::missile_pixel_anchor` draws the projectile by `unit.x/y` (as
`UnitInfo::Render`), not by the cell interpolation.

**The tests.** `max_core/src/unit_order.rs`: `missile_flies_a_pixel_straight_line`
(the diagonal dx=3, dy=4: all points ≤1.5 px from the line),
`missile_trail_particles_lie_on_the_line`,
`missile_impact_uses_the_engine_cell_and_destroys_the_round` (the explosion on
the target cell, the damage). `turn_based_combat.rs` (5 tests) — the
trail/frames/determinism.

**QA.** The new `missile-line.qa` scenario (the diagonal −3/+4, 5 cells) +
golden `qa/golden/missile-line` (4 frames) and the new check
`assert missile-line` (the projectile deviation from the line ≤ 1.5 px).
`combat-tb.qa` no longer depends on the exact aiming tick count: the new
`wait firing` command scrolls the frames to the shot frame.

### 41.3 The X-FER arrow shows the transfer direction

**As in C++.** `TransferMenu::UpdateIndicators` (`transfermenu.cpp:94-96`):
`button_arrow->SetRestState(total_materials_transferred >= 0)`. The button was
created as `Button(XFRLFARO, XFRRTARO, 141, 43)` (`:239`), i.e. `up =
XFRLFARO` (the left arrow), `down = XFRRTARO` (the right arrow), and
`win_set_button_rest_state` (`button.c:1022`) at `rest_down != 0` draws
`b->down`. So at a positive sum (the transfer from the source to the receiver;
the source is drawn left, the receiver right) — the arrow points **right**.

**The defect.** The port drew the opposite: `amount >= 0` → `XFRLFARO`.

**What was done.** `TransferMenu::arrow_points_right()` (`amount >= 0`) + the
`arrow_right`/`arrow_left` choice in `draw`; the resource comments were fixed.
**The tests/frames.** `transfermenu::tests::arrow_points_from_source_to_target`
(give/0/take). Golden `xfer/` was regenerated (`xfer-menu`, `xfer-set`,
`xfer-selected`, `xfer-help`) — the arrow turned around.

### 41.4 The shot, hit and explosion sounds

**As in C++.** `SoundManager::PlaySfx(UnitInfo*, Unit::SfxType)`
(`sound_manager.cpp:413-490`) takes `Unit::GetSoundEffect(sound)`
(`Unit::m_sound_effects`, the parse — `ParseSoundEffects`, `units.cpp:228-290`):
first `units[TOKEN].sound_effects`, otherwise `default_sound_effects`, the
volume `volume` → `volume / 100` (`:479-482`). The calls:
* `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`) — `SFX_TYPE_FIRE`;
* `UnitsManager_StartExplosion` (`units_manager.cpp:3922`) — `SFX_TYPE_HIT`
  (the unit survived), `:3929` — `SFX_TYPE_EXPLOAD` (destroyed).
`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`/`BLDEXPLD`/`HITEXPLD` have no own sounds —
`GEN_XPLD` plays (the volume 80), for a tank — `TANK14/15/16`, for the
infantry — `INFAN14/15/16`.

**The defect.** The port had not a single combat sound: the simulation did not
report the shot/hit, `AudioPlayer` played only the UI sounds.

**What was done.**
* `max_core`: `UnitSound { unit, unit_type, kind }` + `UnitSoundKind { Fire,
  Hit, Explode }` in `GameState.unit_sounds`; filled in `combat::prepare_fire`
  and `unit_order::start_explosion`, taken by `GameState::take_unit_sounds()`
  (not part of the digest/CRC — as `production_events`);
* `max_app`: `data/unit_sfx.json` (the generator `tools/gen_unit_sfx.py`, 93
  types × 3 sounds, a port of `ParseSoundEffects`) + `sfx::unit_sound`/
  `sfx::combat_sound`; `AudioBackend::play_scaled` (the `volume / 100` gain over
  the shared `FX` volume) and `AudioPlayer::play_gain`;
* `App::collect_combat_sounds` after every tick (`App::tick`,
  `App::local_update` — both the player and the AI turn), the
  `App::take_unit_sounds` queue;
* `main.rs` plays the queue through `AudioPlayer::play_gain`, the switch —
  `Preferences::sound_enabled` (`!disable_fx`).

**The tests.** `max_app/tests/unit_sounds.rs` (5): `TANK14/15/16` from the
table, the `GEN_XPLD` default for `LNDEXPLD`, the 0.6/0.8 gain, the mock
`AudioBackend` receives the tags and gain (including the off sound), `App::tick`
fills the frame queue. `audio.rs`: `play_gain_forwards_the_unit_volume_to_the_backend`,
`plays_preloaded_clip_once_and_looping` (gain 1.0). `sfx.rs`: 4 table tests.

### 41.5 The gate and artifacts

* `cargo test --no-default-features` (max_core 252 + all the integration ones,
  max_app 380+); `--features sound` — the same tests (the sound only through
  rodio);
* QA: all 22 `ci.sh` scenarios (including the new `missile-line`) + 17 golden
  frame sets (16 directories + `golden/*.png` for `visual-screens`); the output
  — `game-client/qa-out/`;
* Windows UI (`cicd/scripts/build-windows-ui.ps1`, MSVC + vcpkg SDL3
  3.4.20, `--features sdl-vcpkg,sound`):
  `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,773,760 B,
  sha256 `3a9ca7cbf9bf263057d44815f80a5c8acf146f4142547363af86b32f1afa7ae8`
  (PE32+ Subsystem=2 GUI), the zip sha256
  `baa02f80a700c6e0e5b1d97c2cf2de91307cc7fb68eccf60d3ccbc8512e55e3c`;
  `--help` — OK.
* Windows headless (`cicd/scripts/build-windows.sh`, mingw-w64 in
  Docker): `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` — 11,088,700 B,
  sha256 `ecd15bf3de5766ce0bed916fe37408e3fd6914e1e91074195b61be1ced882feb`;
  the zip sha256 `d59465749620a8289f3ffc845e93a266b5ad7e2539ae450d6cc9b7f01cb25eef`;
  the wine smoke (`--help` + `--demo SAVE1.CAM --turns 1`) — OK: `units=312`,
  `state_digest=0x733D`, `state_checksum=0x408A`, `replay_crc=0x5561`,
  `snapshot=788740B` (the save digest did not change — the new sound events and
  `unit_sounds` are not in the snapshot).
* the full docker gate `bash cicd/ci.sh` — **PASS** (1277 s: `cargo check/test`
  default+sound+headless, Horizon, 22 QA scenarios + 17 golden sets, the soak
  100/120).

### 41.6 The deliberate divergences (the §40.7 update)

* The plant no longer releases the unit onto the neighboring cell and no longer
  takes the next queue position right away — now `UnitsManager_ActivateUnit`
  does this. The §40.7 item about this simplification is removed.
* The combat sounds play without the distance attenuation and without the
  panning (`GetDistanceAttenuation`/`GetPanning`, `sound_manager.cpp:486-489`):
  there is one camera, the effect is already set by the `FX` setting. —
  **removed (2026-11-30):** the volume counts by `GetDistanceAttenuation`/
  `GetZoomAttenuation` (`sound_manager.cpp:483-484/853-870`); the panning
  (`GetPanning`) is still not modeled (the client has no stereo map image), see
  `CHANGELOG.md`.
* The constant sounds (`SFX_TYPE_IDLE`/`DRIVE`, the engine loops) do not play in
  the port — only the transient combat ones. — **removed (2026-11-30):**
  `idle`/`drive`/`building` go by the loops (`sfx_types.infinite_looping`,
  `sound_manager.cpp:468`), `stop` — once.

## 42. The complex energy, the plant start and the shortage message — **done** (2026-11-21)

Three Turn Based economy defects from the user report. The oracle —
`origins/max-cpp-port` (unchanged), the data/QA — `origins/max-original`/`qa`.

### 42.1 The plant does not start without the energy and the other resources

**As in C++.** `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) for
`flags & STATIONARY` writes off the complex stock right away:

```cpp
complex->material -= Cargo_GetRawConsumptionRate(unit_type, GetMaxAllowedBuildRate()); // :2757
complex->power    -= Cargo_GetPowerConsumptionRate(unit_type);                        // :2758
complex->workers  -= Cargo_GetLifeConsumptionRate(unit_type);                          // :2759
...
GameManager_OptimizeProduction(team, &*complex, true, true);                          // :2765
```

`GameManager_OptimizeProduction` (`game_manager.cpp:2555-2584`) at any negative
`material/fuel/gold/power/workers` calls `ProductionManager_OptimizeProduction`
(`production_manager.cpp:830-901`). It first tops up the energy by the
producers and the mining redistribution, and if the deficit stays —
`ValidateIndustry` (`:677-711`) sets `ORDER_STATE_BUILD_ABORT`, and
`UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2900-2904`) cancels the
order. The plant energy — `Cargo_ApplyUnitConsumption` (`cargo.cpp:132-138`):
`power -= 1` for every plant, `life -= 1` for `TRAINHAL`/`GREENHSE`/`RESEARCH`
(`Cargo_GetLifeConsumptionRate`, `cargo.cpp:235-255`).

**The defect.** The port checked only the raw at the start
(`complex_raw_materials`) and did not look at `power`/`workers`: the plant
started and built without a single `POWGEN`/`POWERSTN`, even if the whole
complex consumed more than it gave.

**What was done.**
* the new `max_core::power` — `complex_totals` (the C++ `ProductionManager`
  ctor, `production_manager.cpp:84-160` + `Access_UpdateResourcesTotal`,
  `access.cpp:912-934`), `optimize_complex` (a port of
  `OptimizePowerProduction`/`OptimizePowerConsumption`/`CheckPowerNeed`/
  `ValidateIndustry`);
* `ProductionManager::commit` for a plant temporarily sets `ORDER_BUILD`, runs
  the optimization on the first turn and at this order's pause **does not issue
  the order**: `BuildError::NotEnoughPower`/`NotEnoughFuel`/`NotEnoughWorkers`/
  `NotEnoughMaterials` (the raw is also checked), `build_list` and the queue
  are kept, `build_time = 0`;
* `GameState::manage_economy` runs `optimize_complex` before and after
  `update_production` (`teamunits.cpp:170-175` → `GameManager_ManageEconomy`,
  `game_manager.cpp:2058-2076`), `ProductionManager::progress` — before the
  write-off and after `SpawnNewUnits` (`GameManager_ProgressBuildState`,
  `:8183-8204`);
* an already running construction at a shortage **pauses** (`build_paused`),
  not cancels: this is the QA contract requirement (the resource does not go
  negative), unlike the C++ `BUILD_ABORT`; `cargo_get_net_production` at the
  pause does not write off `raw/power/life`.

### 42.2 The buildings consume energy; at a deficit they power off

**As in C++.** `ProductionManager::OptimizePowerConsumption`
(`production_manager.cpp:551-562`) walks the producers, and
`UpdateUnitPowerConsumption` (`:164-186`) powers off the excess and on the
missing `POWERSTN`/`POWGEN`. The consumers are extinguished by
`ProductionManager_OptimizeProduction` (`:830-901`) in the
`OptimizeAuxilaryIndustry(RESEARCH)` → `GREENHSE` → `COMMTWR` →
`OptimizeIndustry` (the constructions through `ValidateIndustry`) →
`OptimizeMiningIndustry` (`:729-790`) order. The workers are given by `HABITAT`
(`UpdateUnitLifeConsumption`, `:366-380`). A producer without fuel does not
work: `CheckPowerNeed` (`:642-664`), `POWGEN` — 2 fuel/turn, `POWERSTN` — 6
(`cargo.cpp:183-201`).

**The defect.** There were no power-offs at all: `total.power < 0` did not
affect the orders, the mines/research/greenhouses worked without the energy
accounting.

**What was done.**
* `optimize_complex` powers on/off the producers by the current demand and the
  fuel stock (deterministically: `POWERSTN` before `POWGEN`, inside a type —
  the `UnitsManager_StationaryUnits` order);
* at a deficit it extinguishes the powered consumers exactly in the C++ order
  `RESEARCH` → `GREENHSE` → `COMMTWR` → `MININGST`, one per iteration; `HABITAT`
  powers on at `life < 0`;
* at the recovery the **generators** power on automatically; the powered-off
  consumers C++ does not power back on (the player's or the AI's `power on`
  does) — the port repeats the rule, see §42.6;
* the state — the `PowerOn/PowerOff` orders + `Complex::{power,workers}` — is
  part of the snapshot/CRC (`GameState::snapshot_bytes`,
  `crc::replay_digest_bytes`) without new fields; `build_paused` — a
  resource-derived flag, not in the digest.

### 42.3 The top shortage message

**As in C++.** `ProductionManager::ComposeIndustryMessage`
(`production_manager.cpp:308-330`) assembles the strings from `language.json`:
for the selected unit — "Cannot turn %s on, %s needed." (`cdcc`/`0aea`/…), for
the rest — "More %s needed, %s turned off./on." (`b9d9`/`d25b`); the first
non-selected unit adds the "Adjustments made:" prefix (`b441`).
`DrawResourceMessage` (`:792-804`) sends the buffer into
`MessageManager_DrawMessage(..., MESSAGE_BOX_NOTICE, MODELESS)`; the material
is chosen by the deficit — `raw material`, `fuel`, `gold`, `power`, `workers`
(`ValidatorIndustry` `:686-694`, `ValidateAuxilaryIndustry` `:398-429`).

**The defect.** There was no message: `compose_message` was absent, `hud.hint`
was filled only by the builder hint.

**What was done.**
* `power::IndustryOutcome::message` — the exact C++ English strings with the
  "Adjustments made:" prefix when the first action does not refer to the
  selected unit;
* `GameState::industry_message` (a report, not in the snapshot) accumulates
  over the turn; `App::local_finish_round`/`local_next_team` set it into
  `hud.hint` (the map's top line, the `MessageManager` analog), the message
  resets after the turn change;
* `ProductionEventKind::PausedNoPower/Fuel/Workers/Gold` — for the HUD log; the
  `assert hint=…` QA command now also catches this message.

### 42.4 Tests, QA and references

* `max_core/tests/power_economy.rs` (10): the start refusal without `power`/
  `workers`/`raw`; the power-off order `RESEARCH` before the mine; powering off
  the mine itself when there is nothing else to extinguish; the auto-on/off of
  `POWGEN` by the demand and fuel; the pause and resume of the running
  construction; the exact message text ("More power needed, Training Hall
  turned off."); the `complex fuel`/`gold`; the energy snapshot+CRC; the
  two-run determinism.
* `max_core/src/power.rs` (2): the `inventory + net` balance over the complex,
  powering on the second generator under the building plant's demand.
* Updated `max_core/tests/production.rs`, `construction_economy.rs`,
  `transfer.rs` — the plant/mine complexes get `POWGEN`/`FDUMP`/`HABITAT`
  (without them the C++ rule now correctly does not let build/mine).
* QA: `production.qa`, `research.qa`, `research-help.qa` put the energy and
  workers adjacent to the complex; the new QA-only command `complex fuel|gold N`
  (as `complex raw N`, the C++ `Complex::Transfer`). All 22 `ci.sh` scenarios —
  PASS; golden `production` (5 frames), `research` (1) and `research-help` (5)
  were regenerated: the frame now has the new `POWGEN`/`FDUMP`/`HABITAT`, and
  the research center now draws powered (earlier it went to `POWER_OFF`
  without the energy).
* `cargo test` max_core: 254 unit + `power_economy` 10, `production` 30,
  `construction_economy` 7, `transfer` 13 and the other integration ones —
  successful; max_app: 383 unit + 10 main + the integration ones
  (default/sound/headless) — successful (see §42.5).

### 42.5 The gate and artifacts

* the full docker gate `bash cicd/ci.sh` — **PASS** (944 s):
  * `cargo check`/`cargo test` game-client in three configurations (default =
    GUI/SDL3 from source, `--features sound`, `--no-default-features`);
  * `cargo test --workspace` Horizon;
  * all 22 `ci.sh` QA scenarios (including the changed `production`, `research`,
    `research-help`) — PASS; 17 golden sets (incl. production 29,
    research-help 10 frames) — without drift;
  * the soak: `soak-100.qa` (100 turns, 49,813 frames) and `soak_headless` (120
    turns, 120,826 frames, 28.58 s, 41 units) — PASS.
* Windows UI (`cicd/scripts/build-windows-ui.ps1`, MSVC + vcpkg SDL3
  3.4.20, `--features sdl-vcpkg,sound`):
  `bin/release/max_app-1.1.0-windows-x86_64-ui/max-brh.exe` — 6,798,848 B,
  sha256 `0488fa855c0e180dd7b2863242424c66ffa5c83c68e510e82fa9c89a9f91a892`
  (PE32+ Subsystem=2 GUI), the zip sha256
  `967efecb7911db2ec60e402376a82949975470a0564692524f38ffdf16ee56aa`;
  `--help` — OK.
* Windows headless (`cicd/scripts/build-windows.sh`, mingw-w64 in
  Docker): `bin/release/max_app-1.1.0-windows-x86_64/max-brh.exe` — 11,105,591 B,
  sha256 `e80d83c1ae47a492bee175ad66229ff2378f71ac57b541be07014dc981241bc8`;
  the zip sha256 `890b26de786cf6c956dbce33631adb7a19936e95ccfd60e3d4c736f6def03d41`.
  The native `--help` — OK (exit 0); the native `--demo SAVE1.CAM --turns 1` —
  `units=312`, `state_digest=0x733D`, `state_checksum=0x408A`,
  `replay_crc=0x5561`, `snapshot=788740B` — the save digest **did not change**
  (the new energy fields are the existing `UnitInfo::orders` and
  `Complex::{power,workers}`; `industry_message` is not in the snapshot).
  The wine smoke (`--help` + `--demo`, the `bcryptprimitives` test shim) — OK.

### 42.6 The deliberate divergences (the §41.6 update)

* The exact `OptimizePowerProduction` arithmetic with `count` was replaced by
  the observationally-equivalent deterministic "stations → generators" choice
  (`power::settle_producers`); `OptimizeCargoProduction` (the mining
  redistribution for the fuel) is not ported — at a fuel shortage the producer
  does not power on.
* A running construction at a shortage pauses, not cancels (`ValidateIndustry`
  → `BUILD_ABORT` in C++): the QA contract forbids the resource going negative
  and the queue loss.
* The consumers powered off due to the deficit do not power on automatically
  (C++ also does not power them on); the generators recover automatically.
* `build_paused` — a port field (C++ has none): a resource-derived state, not
  in the snapshot/CRC; after a save load it recomputes at the nearest
  `manage_economy`.

## 43. The debug Preferences section (`invalid`, B6) — implemented, the acceptance is QA/owner's

### 43.1 The oracle

`origins/max-cpp-port/src/optionsmenu.hpp` (`options_menu_buttons`, the lines 70–107)
and `optionsmenu.cpp` (`Init`, `InitCheckboxControl`, `InitEditControl`); the
key values — `settings.cpp` (`DEBUG`/`TEAMS`); the effects — `game_manager.cpp:3025`
(`GameManager_RealTime`), `game_manager.cpp:3925-3943`
(`GameManager_MenuClickPreferencesButton`), `units_manager.cpp:3436/4493` and
`unitinfo.cpp:3639/3691` (`disable_fire`).

The `invalid` section — six controls after the section marker:

| Key | Control | Range | Meaning |
|---|---|---|---|
| `disable_fire` | `Disable Fire` (`d5fa`), a checkbox | 0/1 | the reaction fire and the attack evaluation are off (the simulation) |
| `real_time` | `Real Time` (`6a65`), a checkbox | 0/1 | a path step does not spend `speed` (`GameManager_RealTime`, the simulation) |
| `red_team_player` | `Red Team` (`3bda`), a field | 0–3 | who controls the team (`TEAM_TYPE_NONE..TEAM_TYPE_REMOTE`) |
| `green_team_player` | `Green Team` (`3bb7`), a field | 0–3 | the same |
| `blue_team_player` | `Blue Team` (`11a8`), a field | 0–3 | the same |
| `gray_team_player` | `Gray Team` (`75a0`), a field | 0–3 | the same |

The oracle gate: the section builds only at `#if !defined(NDEBUG)` and
`settings["debug"]`; then `window_uly` starts at `-20`, and the
`play_mode`/`opponent`/`victory_limit` captions are skipped — so the six rows
fit above the dialog buttons.

### 43.2 The implementation (`max_app::preferences`)

* The `Preferences` fields: `debug`, `disable_fire`, `real_time`,
  `team_players: [TeamKind; 4]`; the `preferences.ini` keys match
  `settings.cpp`, the team values write as 0–3. The V70 `to_ini`/`apply_ini`
  did not change — still seven fields there.
* `PrefKey::{DisableFire, RealTime, RedTeamPlayer, GreenTeamPlayer,
  BlueTeamPlayer, GrayTeamPlayer}`: the team fields' `range()` — `(0, 3)`,
  `is_edit` for the four fields, `is_checkbox` for `disable_fire`/`real_time`;
  the names match the oracle keys (the QA `prefs toggle/set`).
* `layout(variant, debug)` repeats `OptionsMenu::Init`: `y = -20` for `PREFSPIC`
  at the enabled gate, the three caption skip, `invalid` — not a stop. The test
  `debug_layout_matches_the_cpp_window_uly_algorithm`: 313/313/333/333/353/353,
  the last row above the buttons (383), the list length 26; `SETUPPIC` — still
  14.
* `DEBUG_SECTION_BUILT = cfg!(debug_assertions)` (the `#if !defined(NDEBUG)`
  analog) plus `settings["debug"]` (`Preferences::debug`). The switch —
  `debug=1` in `preferences.ini` (the interactive start reads the file,
  `main.rs`); the QA driver does not read the defaults.
* The drawing — the shared `draw_row` (the `UNCHKED`/`CHECKED` checkboxes, the
  `PREFEDIT` fields, the `FONT5` captions); no separate canvas/panel was added.

### 43.3 The "presentation / simulation" separation (C3)

* `debug` — a pure UI state: decides whether the section builds; not in the
  snapshot/CRC.
* `disable_fire`, `real_time`, `team_players` — simulation ones: at the dialog
  close (`Done` and `Cancel`) `App::install_debug_preferences` sets them through
  the facade's narrow install API (`GameUniverse::{set_disable_fire,
  set_real_time, set_team_type}`), by the `enemy_halt` pattern, without writing
  `GameState` from the UI. The dialog-open values are taken from the installed
  state (`StateRef::{disable_fire, real_time, team.team_type}`), so `Cancel`
  returns exactly what was working.
* `adopt_universe` applies `disable_fire`/`real_time` to a new match
  (`GameManager_InitGame`, `game_manager.cpp:3025`); the team types at the
  start are taken from `LocalSetup::team_types` (the Players screen) — as in
  C++.
* The digest: `snapshot_bytes` contains `disable_fire`/`real_time`
  (`game.rs:2830-2833`) and `team_type` (`game.rs:2853`), so installing the
  debug toggle **moves** the CRC by design (C++ carries `real_time`/
  `disable_fire` in the match start packet, `remote.cpp:2469-2471`); the
  `debug` gate does not touch the digest.

### 43.4 Gates and tests

* `cargo check --workspace` — green.
* `cargo test -p max_app` — 717 tests in 39 targets, 0 failures; `cargo test -p
  max_core` — 836 tests in 52 targets, 0 failures (B6: 5 unit in
  `preferences.rs` and 5 integration in `tests/preferences.rs`).
* `qa_run preferences.qa` — PASS (6 frames); `qa_golden_check` over
  `qa/golden/preferences` — PASS (0.445 % on the four frames — the old
  drift below the 1 % threshold; the new run's frames are byte-equal to the
  pre-change run).
* `check_render_readonly.py` — PASS; `check_comments_language.py` — PASS.

### 43.5 The deliberate divergences

* `disable_fire` in C++ is read "live" at every use, here it sets at the dialog
  close: the dialog is modal (the match ticks stand), in the game this is
  indistinguishable.
* `TEAM_TYPE_ELIMINATED` (4) is unreachable from the dialog — the oracle range
  0–3.
* The section is not part of the `.qa` scenario: the driver does not read
  `preferences.ini`, so the gate turns on only in the interactive run; the
  coverage — the unit and integration tests, including the panel drawing.

---

## 44. C1/C2: the mine "drill" frames and the plant cycle — closed per the oracle (2026-11-24)

The plan items C1/C2 are closed as **not needing an animation**: the oracle and
the `MAX.RES` data have no such frames. The check — by the C++ port
(`origins/max-cpp-port`, commit `711b3de`: the oracle has no `frames.cpp` file and no
`MINING_DRILL_FRAMES_ENABLED` constant) and by the reference decoder
`origins/max-original-dasm/tools/spw_parser.py`.

### 44.1 The mine (`MININGST`) — 8 clan pairs, not a drill

* `UnitInfo::UnitInfo` (`unitinfo.cpp:281-283`): `image_base = (team_clan - 1) *
  sizeof(uint16_t)` — **8 clan variants of 2 frames** (`off`/`on`).
  `D_MINING.image_count = 16`; `image_index_max = image_count + image_index - 1`
  (`unitinfo.cpp:293`), so "the 16-frame block" is exactly the clan pairs.
* The `MAX.RES:MININGST` decode: the frames 0..15 — 116×108, hot=(58,55), all
  with the **same alpha silhouette** (6577 opaque pixels, the same run count),
  only the palette indices differ. The pairs 0/1, 2/3, …, 14/15 — the `off`/`on`
  states of one clan (77–133 differing pixels), the even frames — 8 different
  clan emblems (the visual check: `build/c12_analyze/mine_clans_labeled.png`).
* The frames 16..23 — the connectors (`D_MINING.connector_image_base = 16`),
  not the "drilling particles" (§26; `origins/max-original-dasm/formats/unit-animation.md`
  §9).
* C++ does not flip the mine body: `ProcessOrderPowerOn` draws `image_base + 1`,
  `PowerDown` — `image_base`; `ProcessOrderSentry` (`units_manager.cpp:3029`)
  does `image_index + 1` only for `ANIMATED` (of the buildings — `RADAR`). The
  §7.2 DOS footage saw not a single `0 → 1 → … → 15` transition over ~118 s.
* So `render::MINING_DRILL_FRAMES_ENABLED` stays `false`: enabling it would draw
  the mine with another clan's emblem. The mine's visible activity — the drill
  indicator palette cycle (the slots 21–24, 6 fps), already ported.

### 44.2 The plant — the static state frame + the palette cycles

* `UnitInfo::StartBuilding` (`unitinfo.cpp:2768`) for a stationary plant draws
  `image_base + 1` and holds it for the whole `ORDER_BUILD`;
  `SpawnNewUnit`/`CancelBuilding` (`unitinfo.cpp:3517/4262`) return
  `image_base`. There is no per-frame time cycle.
* In `MAX.RES` the plants have exactly 2 body frames + 8 connectors
  (`D_TRAINHAL.image_count = 2`, `max_core::frames::UNIT_FRAME_INFO`); the
  visible "blinking" is given by `World::InitColorCycles` (`world.cpp:542`, the
  slots 9–30, 2/6/9 fps).
* The interim "1 frame per 1/30 s" formula was removed earlier (CHANGELOG,
  §39); the current code and tests pin the static frame.

### 44.3 What changed

* `render::MINING_DRILL_FRAMES_ENABLED` — the documentation was rewritten: the
  constant stays `false` and explains why the drill frames do not exist (the
  value and the behavior did not change).
* The stale comments about the "interim frame cycle" of the working
  mines/plants were removed (`render.rs`, `lib.rs`).
* The new test lock `building_frames::
  mining_station_body_frames_are_eight_clan_pairs_not_a_drill_cycle`: the same
  alpha of all 16 frames, 8 unique emblems, the `off`/`on` pairs,
  `image_base = (clan-1)*2`, and any frame counter gives only `+1`.
* `building_animation::animation_clock_does_not_change_the_snapshot` was
  extended with a working plant: the `snapshot_bytes` before/after `12 × 0.1 s`
  match, `unit_animation` = `default` for both the mine and the plant.

### 44.4 Gates and tests

* `cargo check --workspace` — green.
* `cargo test -p max_core -p max_app` — green (the counts — in the session
  report).
* `qa_run production.qa` / `ai-turn.qa` / `allocate.qa` — PASS;
  `qa_golden_check` over these sets — PASS, the frames are **byte-for-byte**
  equal to the pre-change run (the residual 0.171–0.608 % — the old environment
  drift, unrelated to the fix).
* `check_render_readonly.py` — PASS; `check_comments_language.py` — PASS.
* `snapshot_bytes` does not change — the 44.3 test lock.

### 44.5 The deliberate divergence from the task statement

The C1 item was stated as "enable `MINING_DRILL_FRAMES_ENABLED`", but enabling
it contradicts the oracle and would worsen the 1:1 visuals (recoloring the mine
into a foreign clan). The decision: the constant stays `false`, the question is
closed by the documentation and the test lock. If the owner needs a
**synthetic** drill animation (not from the original) — that is a separate
product decision; the current implementation has none.

---

## 45. C3/C4/D2: the MVE audio and subtitles, the 0x06/0x10 formats, the music — **done** (2026-11-24)

Three independent substeps; each fails safely and visibly, not blocking the
others.

### 45.1 C3 — the audio track and the `INTROSUB` subtitles

* **The audio.** `max_assets::mve` decodes the track together with the frames:
  `ALLOC_AUDIO_BUFFERS` (0x03) sets the format (channels/rate/bits/the delta
  compression), `AUDIO_FRAME` (0x08) and `SILENCE_FRAME` (0x09) carry one audio
  frame each, `SYNCH_AUDIO` (0x04) — the sync marker. The decompression — an
  exact port of `sndDecompM16`/`sndDecompS16` (`snd_8to16`), the track choice —
  `rm_track_bit & opcode->mask` (`movie_run(..., track, ...)`). `MveInfo::audio`
  — the format, `MveDecoder::take_audio()` — the PCM16 chunks,
  `decoder_with_track(n)` — the language.
* **The subtitles.** `max_app::subtitles` reads `INTROSUB` from `MAX.RES` (the
  body — the ASCIIZ name of a JSON file next to `MAX.RES`,
  `moviesubtitle.cpp:74-100`), parses `{"subtitle": {"<lang>": [{start, end,
  caption}]}}` with the `en-US` fallback, looks for the line as the oracle
  (`upper_bound` by `start`, the exclusive `end`). If the resource is absent —
  the sidecar `<mve>.json` (the port asset layout, `maxint.json`). The render —
  `MovieSubtitle::RenderSubtitle`: the GNW font 5, two lines by
  `FindBestSplitPoint`, centered by X, 90 % of the video height, the 16 px
  bottom margin, the white text with the 8-direction black outline; drawn
  inside the letterbox rectangle.
* **The integration.** `IntroScreen::with_media(path, subtitles)`; `main.rs`
  drains `take_audio()` after every `advance` and puts the chunks into
  `AudioPlayer::play_pcm` (the gain — `movie_level/100`, the switch —
  `disable_movie`); on leaving the screen the voice stops. The format/bitrate
  and the line count print into the menu status line, the errors — into the
  log.

### 45.2 C4 — the MVE formats 0x06 and 0x10

* The oracle distinguishes three video opcodes: 0x06 → `nfDecomp`, 0x10 →
  `nfDecompChg`, 0x11 → `nfPkDecomp` (`mvelib32.c`, the enum
  `MVE_OPCODE_DECOMP_VIDEO0/1/2`). In the Klei port `nfDecomp`/`nfDecompChg`
  are `\todo` stubs, and the M.A.X. data (MAXINT/MAXMVE1/MAXMVE2) contain only
  0x11; so the 0x06/0x10 implementation follows the documented Interplay/FFmpeg
  contract, while 0x11 stays bit-for-bit as before (the reference frame hashes
  0/50/100 did not change).
* **0x06**: the raw 8×8 blocks (64 indices per block), no decoding map.
* **0x10**: the change map (0x0E) — 1 bit per block, the zero-bit blocks are
  copied from the previous frame (after `nfAdvance` it is in `prv`), the
  changed ones decode by the same block codec by the map 2 (0x0F). The double
  buffering — by `flags & 1`, as in 0x11.
* The frame format is now stored in `FrameSpec`/`MveInfo::video_formats`
  (`MveInfo::video_format` = the first frame's format), so the mixed containers
  decode by the frame format, not the file one.
* The new errors `MissingChangeMap`/`BadChangeMap`; a short stream/map — a
  value error, without a panic.

### 45.3 D2 — the music

* `max_app::music::MusicDirector` — the presentation layer: the `MAIN_MSC` menu
  (`main.cpp:43`), in a match — the planet track `world/6 + SNOW_MSC` with the
  shuffle over the `MAIN_MSC..BKG9_MSC` playlist (`game_manager.cpp:1967/3422`,
  `SoundManager::UpdateMusic`), the victory/defeat — `WINR_MSC`/`LOSE_MSC`
  (`menu.cpp:476/479`). The rotation — a deterministic xorshift, **not** the
  simulation RNG.
* **Through GameEvent.** The director receives only `&[GameEvent]` from the
  separate `App::take_music_events()` cursor (`EventStream`, owner decision 6)
  and never sees `GameState`/`GameUniverse`: the match reaction —
  `GameEvent::Turn`, the outcome — `TurnNotice.status` (`WinLossState::Won/Lost`
  of the local team). `EventStream` is not part of `snapshot_bytes`/CRC.
* The `*.MSC` files are regular PCM16 WAV (stereo 22050 Hz, the `WAV_HDR` check
  in `wav.rs`, 13 files next to `MAX.RES`: MAIN, BKG1–6, SNOW/CRTR/GREN/DSRT,
  WINR, LOSE; `BKG7..9` are absent from the retail data — silence, not a
  crash). The `MAX.RES` references (`MAIN_MSC` → `main_msc.msc`) assemble
  together with the `.spw`.
* `disable_music` stops the track, `music_level` — a separate volume (not
  dependent on `FX`); all — `Preferences::music_enabled/music_volume`.
* `AudioPlayer`: the `.msc` indexing, `play_music/stop_music/set_music_volume`,
  `music_playing`, the streaming voice for the movie chunks (`play_pcm/stop_pcm`,
  `RodioBackend`: the separate music and movie sinks); without the `sound`
  feature or without a device — a no-op, the game works.

### 45.4 The fallback (owner conditions #1, #5)

* No `maxint.mve` → the old `MLOGO`/`MAINPIC` stub; no audio in the MVE → the
  empty `take_audio`, the screen plays; no `INTROSUB`/JSON → `SubtitleError`
  into the log and the menu status line; no `*.MSC` → `MusicDirector` prints
  the visible diagnostics (`messages()`/`last_error()`), no music is requested.
* `main.rs` prints `UI: subtitles: …`, `UI: music: …`, `UI: <note>` and puts
  the summary into `UiContext::media_status` (the menu status line). The QA run
  without the data — the same path, without a panic (`tests/media_presentation.rs`).

### 45.5 Not in the CRC (owner condition #2) and the independence (#3, #4)

* `tests/media_presentation.rs`: the `snapshot_bytes`/`state_digest` match (a)
  for an `App` with and without the loaded assets, (b) for two identical
  matches where one plays the intro (video+audio+subtitles) and the music
  director reading the events. `tests/music.rs`: the `App` with the drained
  music cursor and the control `App` without the drain give the same bytes.
* C3/C4 live in `max_assets`/`intro`, D2 — in `max_app::music`/`audio`;
  independent: any layer's failure — the diagnostics, not a block of the
  others.

### 45.6 Gates and tests

* `cargo check --workspace` — green; `cargo check -p max_app --features sound`
  — green.
* `cargo test -p max_assets -p max_core -p max_app` — **99 sets, 1654 tests, 0
  failures** (incl. `mve` 11, `intro` 6, `music` 5+5, `subtitles` 5,
  `media_presentation` 3).
* `qa_run visual-screens.qa` + `qa_golden_check` — **PASS** (17 frames,
  `intro`/`intro-logo` — 0 pixels of drift).
* `check_render_readonly.py` — PASS (6 modules, 0 mutable references);
  `check_comments_language.py` — PASS.
* The validation — without a commit (per the session spec).

### 45.7 The 0x06/0x10 reservation

The M.A.X. data has not a single 0x06/0x10 frame, so checking them bit-for-bit
against the oracle is impossible (in the C++ port these are stubs). The
implementation and tests (`decodes_raw_video_data_06`,
`decodes_change_map_video_data_10`, `video_data_10_without_change_map_is_an_error`,
`video_data_10_with_a_short_change_map_is_an_error`,
`truncated_raw_video_is_an_error_without_a_panic`) pin the format contract; when
a real 0x06/0x10 container appears, the frame cross-check against a reference
is needed.

## 46. The manual run: the "growth" speed, the green "ready" label, the turn start announcements — **done** (2026-11-24)

Three visual defects from the manual run (QA, `plans/qa-backlog.md` §3).

### 46.1 The building "growth" speed

**The oracle.** `UnitsManager_ProcessOrderAwaitScaling`
(`units_manager.cpp:3159-3173`) decrements `scaler_adjust` by 1 per
order-processing tick; `UnitInfo::RenderSprite` (`unitinfo.cpp:3085`) draws
`2^-scaler_adjust`. The tick is set by `GameManager_IsTickDue`
(`game_manager.cpp:5103`): `TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))`,
where `TIMER_FPS_TO_MS(fps) = 1000/fps` (`timer.h:27`) → **42 ms**. From
`scaler_adjust = 4` (`UnitInfo::PrepareConstructionSite`, `unitinfo.cpp:4141`)
to 0 — four ticks, i.e. **168 ms**.

**The divergence.** `GROWTH_ANIM_SECONDS` was 1 s — about 6 times slower than
the oracle.

**The fix.** `max_app::{ORDER_TICK_SECONDS, GROWTH_ANIM_STEPS,
GROWTH_ANIM_SECONDS}`: the tick period 42 ms, four steps, the duration
`4 × 42 ms = 168 ms`; the steps are still smoothed by the real `dt`.

### 46.2 The blinking green "ready" label over the building

**The oracle.** `DrawMap_RenderNamesDisplay` (`drawmap.cpp:747-777`), three
branches:

1. a powered `RESEARCH` with a finished topic — `_(e3a4)` "%s research
   completed";
2. `ORDER_STATE_UNIT_READY` — `DrawMap_UnitCompletionLabels`
   (`_(d7d0)/(2ec0)/(7c23)`, en-US "New %s available"): the plant that produced
   a unit and the builder that finished a building; at
   `parent->flags & STATIONARY` the text moves onto the building;
3. `GameManager_DisplayButtonNames` — the unit name in yellow.

The branches 1–2 do not depend on the NAME button and draw in
`GNW_TEXT_OUTLINE | 0x1F`: the palette slot 31, whose palette cycle
`World::InitColorCycles` (`world.cpp:551`) rotates the **green channel**
`63 → 31 → 15 → 7` at 6 Hz — this is the original's blinking.

**The divergence.** The port drew only the name (branch 3) and only with the
NAME button on; there was no "ready" label at all.

**The fix.** `max_app::overlays::{unit_ready_label, ready_label_color,
draw_unit_label}`: the three branches in the C++ order; the text wraps by the
words in the unit frame (`Text_SplitText`/`Text_TextBox`, `autofit`), at a space
shortage the line is cut by the frame edge; the color — the slot 31 of the
**rotated** palette (`App::animated_palette`), at `dt = 0` — the cycle's start
phase (63, the bright green).

### 46.3 The turn start announcement

**The oracle.** `GameManager_UpdateGui` → `GameManager_ProgressBuildState`
(`game_manager.cpp:8183`) → `GameManager_SpawnNewUnits` (the built counters) →
`GameManager_ReportNewUnitsMessage` (`:8103-8181`): the modeless
`MESSAGE_BOX_INFO` window — "Begin turn N." and the enumeration of what was
produced over the turn ("a new %s"/"%i new %s", the " and "/", " glue, " is/are
available this turn."). For `GAME_STATE_10_LOAD_GAME` `ProgressBuildState` is
not called — no window.

**The divergence.** The port wrote the events only into the HUD log, which in
the mode
of the real interface (`FRAMEPIC`) is not drawn — the announcement was not
visible.

**The fix.** `max_app::local::new_units_message` forms the 1:1 text (the type
order — by the ascending `unit_type`, as it comes out of the C++ counter
assembly); `App::report_turn_start_events` puts it into the window over the map
(`hud.set_hint`, the same `MessageManager_DrawMessage`) and into the log;
`announce = false` at the save load. The names — the UFN canon, the plural —
`max_app::unit_names::unit_plural_name` (the uncountable `Infantry`/`Barracks`/
`Artillery` as in the oracle's `plural_name`).

### 46.4 Tests and QA

* `max_app/tests/construction_animation.rs` (+`growth_lasts_four_order_ticks`):
  the growth duration equals `4 × 42 ms`, at 160 ms the growth is not finished
  yet, at 168 ms the frame matches the full size; (4 tests).
* `max_app/tests/unit_ready_label.rs` (6, on the game data): the plant and
  builder label (the text and the target), no label for a foreign team and for
  a unit in the stock, the finished research, the slot-31 green channel blink.
* `max_app/tests/turn_announcement.rs` (8): the announcement text for 0/1/2/3
  types, the uncountable names, no announcement for the pauses and the
  bulldozer, the plural forms.
* `production.qa`: `assert hint=Begin turn`, `assert hint=A new Training Hall is
  available this turn`, `assert hint=A new Infantry is available this turn`,
  the new `factory-unit-label-blink` frame (`anim 200` — the second blink
  phase); `ai-turn.qa`: `assert hint=Begin turn`.
* Golden was re-shot for the affected frames (`production`, `ai-turn`; in the
  other sets the frames without the announcement/label did not change).

---

## 47. The AWAC/scanner radar and the visible enemy inspection — **done** (2026-11-25)

Two visual/UI defects from the manual run 1.2. The cross-check — `origins/max-cpp-port`
(the oracles did not change), the changes are presentation-only: the
snapshot/CRC are unaffected.

### 47.1 The AWAC and mobile scanner radar rotation

**The oracle.**

* `UnitsManager_ProcessOrder` (`units_manager.cpp:3263-3266`) on **every**
  order-processing tick calls `unit->SpinningTurretAdvanceAnimation()` for the
  units with the `SPINNING_TURRET` flag, if the order is not `ORDER_DISABLE`
  and `settings["effects"]` is on;
* `UnitInfo::SpinningTurretAdvanceAnimation` (`unitinfo.cpp:3891-3898`):
  `turret_image_index + 1`, and after `image_index_max` — `turret_image_base`
  (the full turn);
* `UnitsManager_DeployUnit` (`units_manager.cpp:2443-2450`) for
  `SPINNING_TURRET` sets `image_index_max = turret_image_base +
  turret_image_count - 1`, i.e. exactly the `D_*` frames flip;
* the render — the separate turret frame `turret_image_index` with the
  `angle_offsets` shift (`UnitInfo::Render`/`RenderWithConnectors`,
  `unitinfo.cpp:3143/3199`); `UnitInfo::UpdateAngle` does not touch the turret
  of the `SPINNING_TURRET` units (only `TURRET_SPRITE`, `:1178-1181`).

In `SC_UNITS` exactly two units carry the flag: `AWAC` (`D_AWAC`: the base 8,
30 frames) and `SCANNER` (`D_SCANNER`: the base 8, 16 frames). Their turret is
the rotating radar on the back/roof; there are no stationary buildings with
this flag.

**The divergence.** The port never moved `turret_image_index`, and
`render::draw_unit_sprites_with_animation` always drew the turret as
`turret_image_base + turret_angle`. The AWAC and mobile scanner radar stood
still.

**The fix** (presentation-only, the simulation is not written):

* `render::FrameAnimation::turret_step` — the radar frame counter;
  `App::update_unit_animations` moves it by the real `dt` with the period
  `SPINNING_TURRET_ANIM_FRAME_SECONDS = ORDER_TICK_SECONDS` (42 ms — the same
  `UnitsManager_ProcessOrder` tick as for `ProcessOrderSentry`), at the C++
  conditions: `SPINNING_TURRET` && the order ≠ `ORDER_DISABLE` && `effects`;
* `render::spinning_turret_animation_active` — the same C++ conditions;
* `render::spinning_turret_frame_index` — `turret_image_base +
  ((turret_angle + turret_step) % turret_image_count)`; at `dt = 0` it matches
  the old `turret_image_base + turret_angle` frame, so the golden frames do
  not drift;
* the screen snapshot takes the same frame for the turret shadow (`S_*`);
* the simulation fields `turret_image_index` and `image_index_max` stay as in
  the C++ save; the animation is not part of the snapshot/CRC.

**The data.** In `D_AWAC`/`D_SCANNER` every radar pose is recorded twice (30
records → 15 different pictures; 16 → 8), so visually the pose changes every
other tick — this is the original's data, not a port error.

**The tests.** `max_app/tests/spinning_turret_animation.rs` (3, on the real
data): the 30 AWAC and 16 scanner frames flip, the turn is periodic,
`turret_image_index` and `snapshot_bytes` do not change, `ORDER_DISABLE` and
`effects = false` stop the clocks, `dt = 0` — the static C++ frame; the unit
test `render::tests::spinning_turret_walks_through_its_d_resource_frames` — the
exact indices and the border transition.

### 47.2 The visible enemy unit characteristics inspection

**The oracle.**

* `GameManager_UpdateSelection` (`game_manager.cpp:6292-6298`): the enemy unit
  under the cursor is handled by `GameManager_UnitSelectOther` (`:6229-6244`)
  when the click is not an attack; `Access_GetEnemyUnit` (`access.cpp:1731`)
  and `UnitSelectOther` require `IsVisibleToTeam` (the debug `GameManager_MaxSpy`
  — the exception, not implemented in the port);
* `GameManager_GetMilitaryCursor` (`:6150-6227`) distinguishes the attack and
  the selection: `CURSOR_ENEMY` (in range, has ammo), `CURSOR_FAR_TARGET` (a
  mobile out of range → `ORDER_MOVE_TO_ATTACK`), otherwise `CURSOR_UNIT_NO_GO`
  (no weapon, 0 ammo, an invalid target, `delayed_reaction`, out of range for
  `STATIONARY`);
* `GameManager_MenuUnitSelect` (`:7141`) → `GameManager_UpdateInfoDisplay`
  (`:7667`) draws the portrait (`MenuCreateFlic`) and the four statistics rows
  **only** at `IsVisibleToTeam(player)`; the foreign data is hidden by the rows
  themselves: `ammo` with the base 0, `cargo` with the factor 0 (`:7688-7720`);
* the command menu does not open for a foreign unit
  (`GameManager_InitPopupButtons` is available only to the own team,
  `:6253-6258`).

**The divergence.** The port always sent the enemy click to
`hud::build_attack_order`; the enemy could not be selected for the panel, so
`WINDOW_CORNER_FLIC` and its statistics rows were never filled. A side effect:
the right click with a selected enemy could issue `ORDER_MOVE`/`ORDER_ACTIVATE`,
and the `O` key — toggle the foreign unit's power.

**The fix.**

* `hud::attack_cursor_active` — a port of `GameManager_GetMilitaryCursor`:
  `delayed_reaction == 0`, `weapon == 2`, `ammo > 0`, `Access_GetAttackTarget`
  finds exactly this visible target (`get_attack_target`), in range — the
  attack, out of range — only for a non-`STATIONARY`;
* `ui::session_select_enemy` — a port of `UnitSelectOther`/`MenuUnitSelect`:
  the visibility check, the command menu close, `hud.select`, the `Selected …`
  log; the `DrawUnitStatusMessage` hint for a foreign unit is not set (in C++
  it is also only for the own team);
* `panels::draw_stats`/`draw_portrait` additionally check
  `IsVisibleToTeam(player)` — the `DrawStats`/portrait by the visibility (as
  `GameManager_UpdateInfoDisplay`), a hidden enemy is not kept in the panel;
* `hud::build_power_order` rejects a foreign unit;
* the right click with a selected enemy issues no orders
  (`CURSOR_UNIT_NO_GO`), the selection stays;
* the fog: an invisible enemy is still not selected for the inspection, but the
  port's documented simplification stays (`hud::unit_at_screen` does not filter
  the visibility) — with an own selected unit a click on such an enemy goes by
  the old attack path.

The panel rows for a foreign unit were already ready in `panels::rows_for`
(§17.2: `Hits`, the empty `Ammo`, `Speed`, `Shots`) — now they are reachable by
the selection.

**The modal `UnitStats_Menu` window (2026-11-26).** `unitstats.cpp` was ported:
RMB on the **selected** unit (own or a visible foreign one) opens the `STATS`
window 640×480 — the `P_*` portrait 300×240 at (11,13), the name
(`Text_TextBox` 336,60), the `GetDescription()` description (345,90,270,117),
the `Unit Status Screen` title (`_(94b7)`, green, 327,7), the
`UnitStats_DrawStats` table (11,293) with the `I_*` pips and `I_RAW`/`I_RAWE`
at `Cost`, the `Done` (484,452) and `Help` (457,452) buttons. `Esc`/`Enter`/
`Done` close the window, `?`/`Help` open `STATS_SETUP` over it (as
`HelpMenu_Menu` from `UnitStatsMenu::Run`). RMB on another own unit — only the
selection (`GameManager_UnitSelect`), on an empty cell — the mode reset. The
implementation — `max_app/src/unitstats.rs`, `App::open_unit_stats`/
`unit_stats`.

**The tests.** `max_app/tests/enemy_unit_panel.rs` (3, on the real data): a
click on a visible enemy selects it (without the attack order) and fills the
rows/portrait; an invisible enemy is not selected and the panel is empty; an
attacked enemy still gets `ORDER_MOVE_TO_ATTACK`. The window —
`unitstats::tests` (4), `tests/mouse_input_regressions.rs` (5), QA
`move-input.qa` (`unit-stats=open/closed`, golden `move-input/unit-stats.png`).

### 47.3 The validation

* `cargo check --workspace` — green;
* `cargo test -p max_app --no-default-features` — green (483 lib + all the
  integration ones, including the 6 new);
* `qa_run visual-screens.qa` + `panels.qa` — PASS, `qa_golden_check`:
  `visual-screens` 20/20 and `panels` 12/12 frames, 0 pixels of divergence
  (`dt = 0` in the QA gives the static C++ frame, as before);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

## 48. The real-time AI turn by the `endturn` timer (the 1:1 oracle), the counter — the fallback — **done** (2026-11-25)

**The symptom.** In a local real-time match ("Simultaneous Moves", the default
mode on the setup screen) the computer turn closed by the port trigger
`end_turn_retry_counter > 120` — in about 121 ticks (≈2 s at 60 Hz) instead of
the `settings["endturn"]` window. The AI did not manage to work its turn: some
orders, the target approach and the shots broke off, so over the same time
interval the AI spent fewer shots/ammo than the oracle, and the panel timer
("00:45") had nothing to do with the turn close.

**The oracle.**

* `GameManager_HandleTurnTimer` (`origins/max-cpp-port/src/game_manager.cpp:893-916`):
  outside `PLAY_MODE_TURN_BASED` the turn timer is taken from
  `ResourceManager_GetSettings()->GetNumericValue("endturn")`; a value below 15
  is raised to 15 while there is an unclosed computer turn (`:897-905`), then
  `GameManager_UpdateTurnTimer(true, timer_setting)`.
* `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828-2848`): `RefreshOrders`
  (`finished_turn` + `GAME_STATE_9_END_TURN`) at `end_turn_retry_counter > 120`
  is called **only** for `PLAY_MODE_TURN_BASED`, `GAME_STATE_9_END_TURN` or the
  demo (`:2843-2848`). In real time the AI does **not close the turn itself** —
  it keeps acting until the timer expires.
* `GameManager_UpdateGui` (`game_manager.cpp:2470-2474`): on a computer turn in
  Turn Based `ini_timer_setting = settings["endturn"]`, but not below 45 s —
  this is the panel value (`00:45`).
* `settings.cpp:118`: `{"endturn", {45, "OPTIONS"}}` — the default 45 s; the
  setup screen range — `ENDTURN_VALUES = [0, 15, 30, 45, 60, 75, 90]`
  (`setup.rs`), 15 — the minimal non-zero one.

**The fix.** `max_app/src/local.rs`:

* `App::local_endturn_seconds()` reads `settings["endturn"]` from **the same
  source as the oracle**: the live `Preferences` (the settings file that the
  Preferences dialog edits, the default 45 from `settings.cpp:118`), not the
  hardcode and not the "frozen" `LocalSetup`. The floors — as in the oracle:
  `max(endturn, 15)` in real time (`ENDTURN_MIN_SECONDS`) and `max(endturn, 45)`
  in Turn Based (`ENDTURN_TURN_BASED_MIN_SECONDS`).
* The window is fixed at the AI turn start (`LocalGame::ai_window_ticks =
  endturn × SIMULATION_HZ`, 60 Hz — the fixed simulation step), i.e. it is read
  at the same moment the oracle sets `GameManager_TurnTimerValue`.
* `local_clock`, the `AiTurn` branch: **the main trigger — the timer**
  (`ai_ticks + 1 >= ai_window_ticks`), and `end_turn_retry_counter > 120` stays:
  (a) the main Turn Based trigger, as in the oracle, (b) **the fallback at the
  absent setting** (`End Turn: None`, `endturn <= 0`) — then the window is not
  set and the counter closes the turn. The wording is pinned in the `local.rs`
  header and in the constant docs: "the main one — the endturn timer; the
  counter — the fallback at the absent settings".
* The emergency `LOCAL_AI_TICK_LIMIT` (12,000) is kept as the last protection
  against a hung turn; the diagnostics (`tracing::warn`/`debug`) show the tick,
  the window and the counter.
* The `timer_left` during the AI turn derives from the same window
  (`window − ai_ticks`), so the panel and the trigger do not diverge both in
  the QA (`dt = 0`, one tick per frame) and in the window (the 1/60 s step).

**The deliberate divergence (owner decision).** `End Turn: None` (`endturn = 0`)
in the port means "no setting" → the AI turn is closed by the counter (the
owner condition 2: the counter — the fallback at the absent settings). The
oracle in this case would raise the value to 15 s (`HandleTurnTimer`); the port
follows the owner's explicit rule, not the silent 15-second timer.

**The shots/ammo gate (condition 4).** `max_app/tests/ai_turn_timer.rs` (6
tests, on the real data): the `combat-tb` scenario — the RED missile unit fires
at the neighboring GREEN tank, on its turn the AI spends its shot budget. The
checks:

* the 45 s window = **2700 ticks**, the 15 s window = **900 ticks** (and
  `max(endturn, 15)` for a value below the floor); Turn Based closes by the
  counter (`end_turn_retry_counter = 121`; the turn length ≥ 121 ticks, because
  the `OrdersPending` ticks do not move the counter); without the setting
  (`End Turn: None`) — the same counter fallback;
* over the same interval — the same shots: 15 s and 45 s give **2 shots**
  (the ticks 20 and 34), **2 ammo** (14 → 12), **0 reloads**; this is the
  `TANK` per-turn budget (`rounds = 2`, `UnitInfo::PrepareFire` writes off 1
  ammo and 1 shot per shot), i.e. 1:1 with the oracle; a longer window does
  **not** add shots;
* the AI keeps acting after the 121st tick (the squad/task state at tick 121 ≠
  at the 45-second window end) — the old counter trigger would cut the turn.

**The clock divergence (known, not introduced by this change).** The window is
set in seconds and translated into ticks by the port's fixed `SIMULATION_HZ =
60` step (`presentation.rs`: "the original game ticks at the 60 Hz frame
rate"). The release-build oracle gates the heavy tick
`TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))` ≈ 42 ms (`game_manager.cpp:5103`,
`ticktimer.cpp`), i.e. ~24 ticks/s; in a debug build the gate always passes the
tick. This does not affect the shot/reload budget (it is limited by `shots` per
turn), but the movement/construction over the same seconds in the port go by
the 60 Hz grid. If the owner demands the 1:1 release-oracle tick frequency too
— that is a separate simulation step/gate task (it will shift all the QA
frames and CRC timings).

**The CRC/snapshot.** The `GameState` fields did not change: `ai_window_ticks` —
the app state (as `timer_left`/`ai_ticks`), not part of `snapshot_bytes`/CRC.
Only the **behavior over time** changes: after the same tick count the local
match state differs (the AI managed more), because the turn is no longer cut at
the 121st tick.

**The QA frames (condition 3).** `ai-turn.qa` was moved to "Simultaneous Moves"
(the real mode) and extended: `tick 200` → `assert phase=ai` (by the 200th tick
the `> 120` counter would already fire), `tick 700` → the `ai-turn-ai-timer`
frame with the **00:30** timer (15 s of 45 s), `wait 4000` until the turn
return; the 45 s window = 2700 ticks. **The frames were updated, since the AI
closes the turn by the endturn timer (the 1:1 oracle), not by the counter; the
owner decision 2026-11-25.** Golden `golden/ai-turn/` was re-shot
(`qa_golden_check --update`): 4 references, of them the new `ai-turn-ai-timer`;
`ai-turn-human-normal`/`ai-turn-ai-pressed`/`ai-turn-human-again` matched the
old ones (the camera view — the human's base, the AI actions outside the
frame). `combat-tb.qa` (Turn Based) did not change: the counter there is the
oracle trigger; 11 references, 0 drift.

**The validation (2026-11-25).**

* `cargo check --workspace` — green;
* `cargo test -p max_core -p max_app --no-default-features` — green (118 sets,
  1759 tests), incl. the 6 new `max_app/tests/ai_turn_timer.rs`;
* `qa_run ai-turn.qa` — PASS (2705 frames, 4 PNG), `qa_golden_check` — 4/4, 0
  pixels; `qa_run combat-tb.qa` — PASS (299 frames, 11 PNG), golden — 11/11, 0
  pixels;
* `rustfmt --check` for the changed files — clean; the oracles `origins/max-cpp-port/`
  and `origins/max-original/` did not change (the `save10.*` artifacts the tests write
  were restored).

## 49. The 2026-11-26 manual run: the mouse (LMB/RMB/minimap), the submarine mask, the bridge, the debug text — **done**

Seven manual run defects; the first three — the mouse mapping regressions from
the commit `7f50d20` (LMB = selection/order, RMB = inspection/statistics).

### 49.1 The Scout could not attack — `InitMilitary`

**The oracle:** `unitinfo.cpp:499-522` — `SCOUT` is in
`UnitsManager_PopupCallbacks[3]` (`InitMilitary`), `SCANNER`/`GOLDTRCK` — in
`[1]` (`InitCommons`, `:546-549`). **The root:** `unitmenu::init_kind` did not
list `Scout` (and `Battleship`), while `Scanner` was mistakenly counted as
military: the Scout popup assembled as `InitCommons` without the `attack` item
— the aiming mode could not be turned on. **The fix:** `Scout` was added to
`InitMilitary`, `Scanner`/`GoldTruck` — to `InitCommons`
(`unitmenu.rs:374-390`). **The tests:**
`unitmenu::tests::scout_menu_is_military_and_scanner_is_commons`,
`tests/mouse_input_regressions.rs::scout_popup_has_attack_and_toggles_targeting`,
`scout_left_click_attacks_a_visible_enemy` (LMB on a visible enemy → 08/P3).

### 49.2 RMB on the selected unit did not open the full characteristics — `UnitStats_Menu`

**The oracle:** `game_manager.cpp:6747-6753` — `UnitStats_Menu(&*GameManager_SelectedUnit)`
at `SelectedUnit == unit || == unit2`; the `STATS` window 640×480
(`unitstats.cpp:460-590`): the `P_*` portrait (11,13) 300×240, the name
(336,60), the description (345,90,270,117), the "Unit Status Screen" title
(327,7), the `UnitStats_DrawStats` table (11,293), `Done` (484,452) and `Help`
(457,452). **The root:** the port had no modal window: RMB wrote a log line.
**The fix:** `max_app/src/unitstats.rs` (the state, input, drawing, the `Arc`
portrait), `App::open_unit_stats`/`unit_stats`, `Assets::unit_stats`
(`STATS`/`BLDONE`/`BLDHLP`), `HelpSection::Stats` → `STATS_SETUP`; the modal
input and both draw branches (with and without `FRAMEPIC`). Opens both for the
own and for the inspected visible foreign unit; RMB on another own unit — only
the selection. **The tests:** `unitstats::tests` (4),
`hud::tests::right_click_selects_a_unit_and_shows_stats_without_a_menu`,
`tests/mouse_input_regressions.rs` (3: own, foreign, "another unit"), QA
`move-input.qa` (`assert unit-stats=open/closed`, golden
`move-input/unit-stats.png`).

### 49.3 The minimap did not issue the movement order

**The oracle:** `game_manager.cpp:6681-6703` — LMB on the minimap centers the
camera; `MOUSE_RELEASE_RIGHT` takes the cell `GameManager_GetMinimapPosition`,
at `CURSOR_UNIT_GO`/`CURSOR_WAY` and `state != ORDER_STATE_UNIT_READY` issues
`ORDER_MOVE` (`ORDER_STATE_INIT`/`MOVE_INIT`). **The root:**
`session_chrome_right_click` returned `None` for the whole minimap area (an
early stub), the order did not build. **The fix:** `session_minimap_right_click`
— the cell through `panels::minimap_grid_at` (accounts `2x`), the
`CURSOR_UNIT_GO` cursor by `Access_IsAccessible` (an aircraft — the
`GetAirUnitCursor` branch, `ORDER_IDLE` — no-go), then the same order as LMB on
the map (the shared `session_map_order_at`). **The tests:**
`tests/mouse_input_regressions.rs::minimap_right_click_orders_the_selected_unit_to_move`,
QA `move-input.qa` (`rclick 38 377` → `assert preview`/`assert log=Move:`, after
`end_turn` the unit is on the ordered cell).

### 49.4 The speed consumption was not synced with the sprite movement

**The oracle:** `Paths_CalculateStep` (`paths.cpp:328-345`) decrements
`unit->speed` by `normalized_cost` at the cell pass; `GameManager_UpdateInfoDisplay`
draws `unit->speed` — the number falls together with the sprite. **The root:**
the port's simulation runs a cell per tick ahead of the frame; the panel read
`unit.speed` directly and the number zeroed before the sprite arrived. **The
fix:** `VisualStep.speed` + `App::visual_speeds`; at a route step appearance it
attaches `last_speed - unit.speed` (the delta remainder — to the last step),
`App::displayed_speed` = `unit.speed` + the sum of the not-yet-passed steps
(limited by the base), `panels::rows_for_with_speed` substitutes it into the
`Speed` row. A frame state, not in the CRC. **The test:**
`tests::displayed_speed_follows_the_visual_route_not_the_tick`.

### 49.5 The underwater unit mask under the water did not match the original

**The oracle:** `World::ApplyPaletteAndTints` (`world.cpp:329-331`):
`WindowManager_ColorPalette[i] = palette[i] / 4` for `i` from `64*3..160*3` —
**the same slot index**. The `SUBMARNE` underwater mask draws with the indices
123–127 (`CLNTRANS` — 123–126), i.e. the world palette slots (the water). **The
root:** `Assets::load` copied the `.WRL` palette with the `(index - 64) * 3`
shift, i.e. the slot 123 got the slot 59 color — the submarine mask (and the
`CORVETTE` wake, and a few `SCOUT`/`SHIELDGN` pixels) came out earthy-brown
instead of water. **The fix:** `system_palette_bytes` copies by the same index.
**The test:** `assets::tests::system_palette_world_slots_use_the_same_index`
(the synthetic + the real `SNOW_1.WRL`: the slots 123–127 are blue). **Golden:**
`unit-menu` was re-shot — `CLNTRANS` in the frame shows the underwater mask
(the water colors); the other sets — within 1 %.

### 49.6 The bridge did not rise over the ship

**The oracle:** `UnitInfo::IsBridgeElevated` (`unitinfo.cpp:3030`) and
`ORDER_STATE_ELEVATE`/`LOWER` (`units_manager.cpp:2732-2763`) move
`image_index` over the bridge frames; `UnitInfo::Render` (`unitinfo.cpp:3141`)
draws exactly `image_index`. **The root:** the simulation raised the bridge
(checked by a test), but `render::unit_frame_index_for_angle` always computed
`image_base + angle` — the frame did not change, the bridge looked lowered.
**The fix:** for `BRIDGE` at `IsBridgeElevated` the stored `image_index` draws
(the clamp by the frame count). **The tests:**
`unit_order::tests::ship_raises_the_bridge_and_it_lowers_after_it_passes` (the
ship raises the bridge, passes, the bridge lowers),
`render::tests::elevated_bridge_draws_its_stored_elevation_frame`.

### 49.7 The debug labels in the UI

**The root:** in the 640×480 frame over the map the service line
`LOCAL · turn N · … · LMB select/move · RMB select/cancel · End Turn` drew (in
the network — `IN SESSION · … · tick=… turn=…`); in the fallback panel — the
`LMB/RMB/Esc` hints. **The fix:** `render_session` no longer draws the status
line over the map (the original has none; the diagnostics stay in the
log/console); the control hints were removed from the fallback panel. The menu
status lines (`MAIN_STATUS` etc.) — the original ones, kept. **Golden:**
`move-input` (6 frames) and `visual-screens` (5 map frames) were re-shot: the
difference is exactly 1442–1543 pixels — the removed line.
### 49.8 The validation (2026-11-26)

* `cargo check --workspace` — green;
* `cargo nextest run -p max_core -p max_app --no-default-features` — 1858/1858;
* `qa_run move-input.qa` — PASS (7 PNG), `qa_golden_check` 7/7 — 0 pixels;
  `qa_run visual-screens.qa` — PASS (20 PNG), golden 20/20 — 0 pixels;
  `unit-menu`/`panels`/`sp-full`/`edge-cases` — PASS, golden within the
  tolerance (`unit-menu` re-shot due to the `CLNTRANS` mask);
* the behavior changes legally: the debug label removed, the sprite palette
  fixed — **the CRC/snapshot do not change** (all of the above — UI/render;
  the bridge state and `image_index` were already in the CRC);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change (`save10.*`
  restored after the QA runs).

## 50. The transport Activate: the player picks the drop cell (CLNTRANS/SEATRANS) — **done** (2026-11-26)

**The defect.** For a loaded transport the `activate` item was enabled only for
`AIRTRANS` (the unload on its own cell), for `CLNTRANS` (Personnel Carrier) and
`SEATRANS` it stayed gray: "`RepairShopMenu_Menu` is not ported". The player
could not drop the infantryman/tank onto the chosen cell — only `load`
(board).

**The oracle (Klei = the structure, Interplay = the primary behavior).**

* `UnitsManager_Popup_OnClick_Activate` (`units_manager.cpp:997-1009`) →
  `RepairShopMenu_Menu` for the non-combat "repair" units
  (`CLNTRANS`/`SEATRANS`/`AIRTRANS`) and the buildings
  (`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`).
* `RepairShopMenu::Activate` (`repairshopmenu.cpp:661-690`), the **non**-air
  branch: `Access_FindReachableSpot(target_unit->GetUnitType(), target_unit,
  &grid_x = repairshop->grid_x, &grid_y = repairshop->grid_y, 1,
  repairshop->flags & BUILDING, 0)` — only the "is there a nearby cell"
  admission; on success `repairshop->FollowUnit(); MessageManager_DrawMessage(_(755b),
  MESSAGE_BOX_INFO, …); GameManager_EnableMainMenu(target_unit);` — **the
  passenger itself becomes selected**, not the transport
  (`GameManager_MenuUnitSelect`, `game_manager.cpp:7141-7255`). On failure —
  `_(a1f0)` ("Unable to activate unit at this site."), the selection stays on
  the transport.
* The `Access_FindReachableSpot` start cell (`access.cpp:458-473`) —
  `(grid−1, grid−1)`, then N/E/S/W by `exclusion + 2i` steps: for a 1×1
  transport this is exactly the 8 neighboring cells.
* The player click: for a selected `ORDER_IDLE` unit `GameManager_GetWindowCursor`
  (`game_manager.cpp:4362`) goes into `GameManager_GetAirUnitCursor`
  (`:5937-5962`) — `CURSOR_ACTIVATE` for a cell in the
  `GameManager_IsUnitNextToPosition(parent, …)` rectangle (`:3208`,
  `grid−1 … grid+size`), accessible for the **passenger**
  (`Access_IsAccessible`, `SameClassBlocks`); any other cell —
  `CURSOR_UNIT_NO_GO`.
* A `CURSOR_ACTIVATE` click (`game_manager.cpp:6936-6946`):
  `parent->move_to_grid_x/y = GameManager_MousePosition;
  parent->SetParent(GameManager_SelectedUnit);
  UnitsManager_SetNewOrder(parent, ORDER_ACTIVATE, ORDER_STATE_EXECUTING_ORDER)`
  — the **transport** gets the order (08/P3: `parent_unit` = the passenger,
  `move_to` = the click cell).
* `UnitsManager_ActivateUnit` (`units_manager.cpp:3826-3913`): `client =
  unit->GetParent()`, the `!Paths_IsOccupied(move_to) &&
  Access_IsAccessible(client->type, …)` check, `--unit->storage`,
  `unit->SetParent(nullptr)`, `UnitsManager_UpdateMapHash(client, move_to)`,
  `SetSpriteFrameForTerrain`, `InitStealthStatus`, `ScaleUnit(EXPAND)`; a
  refusal — `unit->RestoreOrders()`.

The drop — **one unit per activation**: `RepairShopMenu` shows the stored unit
slots (`RepairShopMenu::Init`, `repairshopmenu.cpp:527-538` — `Access_IsHeldByUnit`
over `UnitsManager_MobileLandSeaUnits`/`MobileAirUnits` with `Begin()`), and
`Activate` releases exactly the chosen slot. The mobile unit list — `PushFront`
(`UnitInfo::AddToDrawList`), so the first slot is the last stored unit; a
repeated activation takes the next slot and drops the next one. The AI path
(`TaskTransport_FinishTransport`, `tasktransport.cpp:718-756`) issues the same
`ORDER_ACTIVATE`; in the port it already worked (`ai/tasks/move_tasks.rs`).

**The root.** The port had no player path: (1) the `activate` item was off for
`CLNTRANS`/`SEATRANS`; (2) there was no passenger-as-active-unit choice; (3) a
click on a cell near the transport with the passenger selected (`ORDER_IDLE`)
fell into the ground `build_move_order` and could issue the **passenger**
`ORDER_MOVE` out of the hold instead of the transport's `ORDER_ACTIVATE`.

**The fix.**

* `max_core::unit_order::stored_passenger` — the first unit in the hold
  (`ORDER_IDLE`, `parent = the container`), as the `RepairShopMenu` slot order
  (`repairshopmenu.cpp:737-745`); `max_core::unit_order::transport_drop_possible`
  — a port of `Access_FindReachableSpot` (mode 0) with `range = 1`,
  `exclusion = is_building`; both available through `StateRef`
  (`stored_passenger`, `transport_drop_possible`).
* `unitmenu.rs`: `activate` is enabled for `AIRTRANS`/`CLNTRANS`/`SEATRANS`
  while `storage > 0`; for the buildings (`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`) it
  stayed off (the slot screen is not ported). The texts — `_(755b)`/`_(a1f0)`
  from `assets/language.json` (`SELECT_DROP_SQUARE`, `UNABLE_TO_ACTIVATE`).
* `App::activate_unit_menu_item`, `activate`: `AIRTRANS` — the old
  `ORDER_UNLOAD`/`INIT`; `CLNTRANS`/`SEATRANS` — the `transport_drop_possible`
  check, then `select_unit(the passenger)` and the `_(755b)` hint
  (`MESSAGE_BOX_INFO`); a refusal — `_(a1f0)` with `MESSAGE_BOX_NOTICE`, the
  selection does not change.
* `ui::session_map_order_at`: for a selected `ORDER_IDLE` unit with a parent
  (a plant/transport passenger) the only allowed order is the activation, as
  the `CURSOR_UNIT_NO_GO` in the oracle: without this a click on a far cell
  issued the passenger `ORDER_MOVE` out of the hold.

**The tests.**

* `max_core::unit_order::tests::personnel_carrier_activate_sets_the_passenger_down_on_the_chosen_cell`
  — `ORDER_ACTIVATE` places the infantryman onto the given cell, the hold
  frees, the transport returns to `AWAIT`;
* `repeated_activate_unloads_the_stored_units_one_by_one` — two stored units
  drop one by one, each onto its own given cell (the slot order — as in
  `RepairShopMenu`: the draw list head);
* `sea_transport_activate_sets_the_passenger_down_on_the_shore` — the same path
  for `SEATRANS` (a tank onto the shore);
* `transport_activate_keeps_the_passenger_aboard_on_an_impassable_cell` — the
  water for a ground passenger: `RestoreOrders`, the hold occupied;
* `max_app/tests/transport_unload.rs`:
  `personnel_carrier_activate_drops_the_unit_on_the_clicked_cell` — the full
  player path (the menu → `activate` → the passenger choice + `_(755b)` → the
  cell click → the transport's `ORDER_ACTIVATE` → the tick → the unit on the
  cell) + the frame check that the released unit is **drawn** on the drop cell;
  `sea_transport_activate_sets_the_unit_down_on_the_shore` — the water as the
  drop cell is rejected (the `ORDER_IDLE` protection), the shore is accepted.

**The behavior and CRC.** Only the player path changes (the
order/choice/hint): the simulation already knew `ActivateUnit` (the AI path).
The snapshot changes only if the player really activates the transport (as in
the oracle), in the QA scenarios without the activation — it does not.

### 50.1 The validation (2026-11-26)

* `cargo check --workspace` — green;
* `cargo nextest run -p max_core -p max_app --no-default-features` — 1877/1877;
* `qa_run move-input.qa` — PASS (7 PNG), `qa_golden_check` 7/7 — 0 pixels;
  `unit-menu.qa` — PASS (9 PNG), golden 9/9 — 0 pixels (the empty-hold
  transport menu did not change);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change (`save10.*`
  restored after the QA runs).

## 51. The 2026-11-26 manual run (second): the RMB deselect, RepairShopMenu, the clan bonuses — **done**

Three manual run defects. The primary source — the Interplay Oracle
(`origins/max-original/`, `origins/max-original-dasm/`), the structure/names — the Klei Oracle
(`origins/max-cpp-port/`).

### 51.1 RMB on an empty cell did not remove the focus (the deselect)

**The symptom.** After selecting a unit/building the right click on an empty
map cell kept the selection (and the portrait/statistics panel) in place — the
"focus reset" was possible only with `Esc`.

**The oracle.** `game_manager.cpp:6747-6776` (the `MOUSE_RELEASE_RIGHT` branch
at `unit == nullptr && unit2 == nullptr`) — `targeting_mode = 0`,
`enter_mode = 0`, `cursor = CURSOR_HIDDEN`; at the same time
`GameManager_ManagePlayerAction()`. The `GameManager_SelectedUnit` removal
itself — `GameManager_MenuUnitSelect(nullptr)` (`game_manager.cpp:7247-7253`):
`MenuDeleteFlic`, `FillOrRestoreWindow(CORNER_FLIC/STAT_WINDOW, COLOR_BLACK)`,
`DeinitPopupButtons`, `GameManager_SelectedUnit = nullptr`. The message window
clear for a map click — `game_manager.cpp:6714-6716`.

**The root.** `ui::session_map_right_click` called only
`HudState::cancel_order_modes()` (the modes) and printed `Cancelled`; the
selection and portrait were untouched. The module comment even pinned this as
the norm ("C++ has no right click deselect") — a divergence from the oracle.

**The fix.** In the same branch — `App::select_unit(None)` +
`HudState::clear_interaction()` (the selection, the route preview,
`cursor/enter/targeting`, the hint) and `refresh_portrait` (the portrait/panel
clear). `HudState::cancel_order_modes` stayed as "the modes only" and was
documented. LMB on an empty cell still does nothing (`CURSOR_UNIT_NO_GO`). The
state — UI-only, not in the snapshot/CRC.

**The tests.** `hud::tests::right_click_on_a_free_cell_deselects_and_cancels_the_modes`
(renamed from `…_keeps_the_selection`), the new
`right_click_on_a_free_cell_deselects_a_building` (a building), the existing
`right_click_selects_a_unit_and_shows_stats_without_a_menu` (RMB on a unit —
the statistics).

### 51.2 `activate` unloaded the first stored unit — no choice screen

**The symptom.** For a transport/garage/hangar/dock the `activate` item
activated the hold's "first" unit right away; choosing a specific one was
impossible. For the buildings the item was off at all ("RepairShopMenu is not
ported").

**The oracle.** `UnitsManager_Popup_InitRepairShops` (`units_manager.cpp:1022-1033`)
registers `activate` always (`RegisterButton(..., false, …)`), the handler —
`UnitsManager_Popup_OnClick_Activate` (`:997-1009`) → `RepairShopMenu_Menu`
(`repairshopmenu.cpp:735`). The screen (`repairshopmenu.cpp:363-563`) builds
the `Access_IsHeldByUnit` slots over the mobile lists (`:527-538`), 6 slots (4
for `HANGAR`, `:382`), every slot has its own `Activate` button (`DPTBAY_U/D`,
`_(2443)`, `:165-171`), the slot `Activate` — `RepairShopSlot_OnClick_Activate`
(`:737-745`) → `RepairShopMenu::Activate` (`:661-690`): `AIRTRANS` —
`ORDER_UNLOAD`/`INIT`, the rest — `Access_FindReachableSpot`, the passenger
choice (`GameManager_EnableMainMenu`) and `_(755b)`. The pages —
`unit_slot_index` (`:918-942`), `Done` — `:908`, the help — `:944`
(`TRANSFER_SETUP` in the `default`).

**The fix.** The new `max_app/src/repairshopmenu.rs` module: the slot state
(`RepairShopMenu`, the `Access_IsHeldByUnit` order, 6/4 slots), the slot and
button geometry 1:1 with `:384-424` (+ `DONE_RECT 511,372`, the arrows
`504/530,426`, the help `584,426`), the input (a slot `Activate` click, the
page arrows, `Done`, `?`, `Esc`/`Enter`; `1..6` — the headless extension), the
`DEPOTFRM`/`HANGRFRM` 640×480 drawing with the slot text rows (the name,
`Hits`, `Ammo`/`Cargo` — instead of the `ReportStats` icons, pinned in the
module header). `App`: `open_repair_shop_menu`/`repair_shop`/
`close_repair_shop_menu`/`repair_shop_input`/`repair_shop_activate` (moving the
old `activate` logic onto the chosen unit); `unitmenu` enables the item for all
repair shops, at `ORDER_POWER_OFF` — the power (`Popup_OnClick_Activate`); `ui`
— the modal `session_repair_shop_input` branch; `render` — `draw_repair_shop`;
`Assets` — `RepairShopAssets` (`DEPOTFRM`/`HANGRFRM`/`DPT*`).
**The tests.** `repairshopmenu::tests` (4: the slot/page layout/the slot click
and keys/types), `tests/repair_shop_menu.rs` (3: **choosing the hold's second
unit unloads exactly it**, the modality and `Done`, `HANGAR` — 4 slots),
`tests/transport_unload.rs` (updated for the screen),
`tests/unit_menu_actions.rs::air_transport_activate_unloads_the_cargo`,
`tests/unit_menu.rs::{depot_activate_opens_the_repair_shop_list,
disabled_item_does_not_act}`, `unitmenu::tests` (the item enabled).

**The behavior and CRC.** The UI path: the orders are the same as in the oracle
(`ORDER_UNLOAD`, `ORDER_ACTIVATE`), so the snapshot changes only when the
player really unloads a unit — as in C++. The QA scenarios without the
activation do not change.

### 51.3 The clan selection screen had no bonus description

**The symptom.** Under the clan cards — only the chosen clan name and the hint
"Unit bonuses are applied…"; the bonuses themselves were not shown.

**The oracle.** `ClanSelectMenu::DrawClanUpgrades` (`clanselectmenu.cpp:165-220`):
`Clans::GetDescription` (`SC_CLANS` `description.en-US`) — in green in the
`clan_select_menu_screen_text[0]` = `(41,350)-(610,409)` area; below — the
bonus table: for every `unit_id` from `UNIT_START..UNIT_END` and
`ATTRIB_TURNS_TO_BUILD..ATTRIB_COUNT` it prints `{+delta} {attribute}` comma
separated, the unit — `GetSingularName`, the format `" {unit}: {bonuses}."`,
the `0xA2` color.

**The root.** The `SC_CLANS` texts were not loaded into the client (this was
recorded as a known limitation in `plan-modes.md`); `draw_clan` drew the hint.

**The fix.** `setup.rs`: `CLAN_DESCRIPTIONS` (8 `description.en-US` from
`SC_CLANS`), `CLAN_ATTRIB_DISPLAY` (the `Clans::ATTRIB_*` order → the
`_(6976)`…`_(e9d8)` names), `clan_description`, `clan_bonus_text` (by
`CLAN_TRADEOFFS`, the unit names — `unit_user_friendly_name`),
`MSG_NO_CLAN_CHOSEN` (`_(7f53)` for `Random`); `draw_clan` draws the
description and bonuses (the `menu::wrap_gnw_text` wrap, up to 3 rows).

**The tests.** `setup::tests::clan_bonuses_are_the_sc_clans_tradeoffs_in_oracle_order`
(The Chosen, Axis Inc., Musashi — the exact strings; `Random` — empty).

**Golden.** The `golden/sp-full/clan.png` frame contains the new bonus area and
was re-shot (a legal behavior change; `move-input`/`visual-screens` are
unaffected).

### 51.4 The validation (2026-11-26)

* `cargo check --workspace` — green;
* `cargo nextest run -p max_core -p max_app --no-default-features` — green;
* `qa_run move-input.qa`/`visual-screens.qa` + `qa_golden_check` — PASS, 0
  pixels of divergence;
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

## 52. The 2026-11-26 manual run (third): the focused aircraft occupies a cell with a unit — **done**

### 52.1 The focused aircraft could not occupy a cell with a ground/water unit

**The oracle.** `GameManager_GetWindowCursor` (`game_manager.cpp:4434-4465`):
for the selected air unit the `case MOBILE_AIR_UNIT` branch returns
`CURSOR_UNIT_GO`, if the cell has no **own** `SELECTABLE` unit
(`team_unit == nullptr`; otherwise `CURSOR_FRIEND` — `Access_GetTeamUnit`,
`access.cpp:1804`, requires `GetOrder() != ORDER_IDLE`) and the click did not
become `CURSOR_ENEMY`/`CURSOR_FAR_TARGET` (`:4366-4382` — only at
`Access_IsValidAttackTarget`, `access.cpp:1968-1993`: a flying aircraft has
targets by the weapon type, a landed one has none at all). The left button with
`CURSOR_UNIT_GO` issues `ORDER_MOVE`/`ORDER_STATE_INIT` (`:6892-6898`), and
`Access_IsAccessible` does not block the aircraft with a ground/sea unit: the
class check compares "air with air" (`access.cpp:131-137`,
`AccessModifier_SameClassBlocks`), and `Paths_GetAirPath` (`paths.cpp:97`) — a
straight line without obstacle avoidance. The oracle result: the aircraft
hovers over the unit cell (the "air over ground/water" stack in `Hash_MapHash`).

**The root.** In the port a click on a foreign unit always went to the
"attack/inspection" branch (`session_map_left_click`): for a visible but
weapon-invalid target (`attack_cursor_active == false`) the focus jumped to the
foreign unit (`session_select_enemy`), no movement order. The port led the own
unit per the oracle (`clicks_through_unit_to_move`: `GROUND_COVER`/`LANDPAD` →
`CURSOR_UNIT_GO`, otherwise the selection).

**The fix.** `hud::air_move_over_foreign_unit` (the oracle predicate) + the
branch in `session_map_left_click` before "attack/inspection": the focused
aircraft (`is_air`, not `ORDER_IDLE` — otherwise `GameManager_GetAirUnitCursor`,
`:5937-5962`) over a visible foreign unit that is not a valid target
(`is_valid_attack_target`) gets the movement order (`Move (air)`), the focus
stays on the aircraft. `targeting_mode`/`enter_mode` (`:4384`/`:4416`) keep the
priority; a fogged (invisible) foreign unit stays on the old attack branch —
the port's documented simplification (the C++ `Access_GetEnemyUnit` does not
see it).

**The tests.** `max_app/src/hud_tests.rs::aircraft_moves_over_a_foreign_ground_unit_only`
(the predicate rules), `max_app/tests/mouse_input_regressions.rs::
aircraft_left_click_hovers_over_a_foreign_ground_unit` (the mouse path:
`Move (air)`, `move_to`, the flight and the shared stack with the tank),
`aircraft_left_click_on_an_own_unit_selects_it_instead_of_moving` (the control:
`CURSOR_FRIEND` on an own unit; replaced in §52.3 after the owner
confirmation).

**The CRC.** The fix is input-layer only: the simulation (`is_accessible`,
`AirPath`) already allowed the movement, `snapshot_bytes`/CRC do not change;
golden `move-input` — without drift (0.184 % on `game-turn2`, below the 1 %
threshold).

### 52.2 The validation (2026-11-26)

* `cargo check --workspace` — green;
* `cargo nextest run -p max_core -p max_app --no-default-features` — 1910/1910;
* `qa_run move-input.qa` + `qa_golden_check` — PASS, 7 frames, the maximum
  0.184 %;
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

### 52.3 A clarification (2026-11-26): the focused aircraft also hovers over ITS OWN units/buildings

**The oracle.** `GameManager_GetWindowCursor` (`game_manager.cpp:4434-4465`):
in the `case MOBILE_AIR_UNIT` branch after the load (`CURSOR_ARROW_SW`,
`:4442-4454`) there is the check `if (team_unit &&
team_unit->GetUnitType() != LANDPAD && !(team_unit->flags & GROUND_COVER))` →
`CURSOR_FRIEND` (`:4456-4457`). `team_unit` — `Access_GetTeamUnit(grid,
GameManager_PlayerTeam, SELECTABLE)` (`access.cpp:1804-1839`): an own unit with
`SELECTABLE` (`0x400000`) and `GetOrder() != ORDER_IDLE`; a building fits
(`MININGST` has the flags `0x01604210` — `STATIONARY` `0x200` + `SELECTABLE`).
`CURSOR_FRIEND` in `GameManager_ProcessMouse` gives `GameManager_UpdateSelection`
+ `GameManager_ClickUnit` (`:6844-6852`/`:6265-6268`), which **selects** the own
unit — no order.

Meanwhile the flight itself onto the own unit/building cell is allowed by the
oracle: `Access_IsAccessible` (`access.cpp:107-137`) for `MOBILE_AIR_UNIT`
returns `0` only at another **air** unit on the cell
(`AccessModifier_SameClassBlocks` compares "air with air"); a ground/water unit
and a `STATIONARY` building keep `result = 4`. `Paths_GetAirPath`
(`paths.cpp:97`) — a straight line without the obstacle avoidance. The manual
(the Interplay Oracle) directly allows any cell: "they can fly to any square
within their range, whether over land or sea. They can also "park" in any
square" (`game-assets/text/manual.txt:3365-3367`).

**The divergence.** The port copied the `CURSOR_FRIEND` selection for the own
units in any context: the focused aircraft over the own tank/ship/building
selected the target instead of hovering. The owner confirmed that in the
original the aircraft hangs over its own.

**The "select the own" vs "move over it" border.** The movement (the hover) —
only when the focus is an air unit (`MOBILE_AIR_UNIT`, not `ORDER_IDLE`) and
the cell has an own `SELECTABLE` **non-air** unit or a `STATIONARY` building.
The selection stays for:
* an own **aircraft** on the cell — air over air blocks `SameClassBlocks`
  (`access.cpp:131-137`), the click selects it (`CURSOR_FRIEND`);
* the aircraft's own cell — it is already there, the click opens the
  menu/stack (`GameManager_ClickUnit`, `:6265-6290`);
* `LANDPAD` and `GROUND_COVER` (`ROAD`/`BRIDGE`/`WTRPLTFM`) — the old
  `clicks_through_unit_to_move` path;
* the active `cursor_mode` (repair/reload/load/X-FER), `targeting_mode` and
  `enter_mode` — prior to the class branch (`:4384`/`:4416`, the load
  `:4442-4454`);
* an aircraft "not ready for orders" (the `:4305-4338` branch: `ORDER_MOVE` in
  a non-`EXECUTING` state, `FIRE`/`EXPLODE`/`DISABLE`/`LOAD`/`AWAIT_SCALING`/
  `DESTROY`) — the `CURSOR_FRIEND` cursor, the click stays the selection;
* any own unit when the focus is **not** an aircraft — the selection did not
  change.

**The fix.** `hud::air_hovers_over_own` (the shared body) +
`hud::air_move_over_own_unit` (the oracle predicate) + the branch in
`session_map_left_click` after the cursor modes: `ORDER_MOVE`/`INIT`
(`Move (air)`, `:6892-6898`), the focus stays on the aircraft.
`cursor::window_cursor` in the same situation returns `CURSOR_UNIT_GO`/
`CURSOR_WAY` (Shift) instead of `CURSOR_FRIEND` — the cursor matches the click
action. The fix is input/presentation-layer only.

**The tests.** `max_app/src/hud_tests.rs::
aircraft_hovers_over_its_own_ground_unit_and_building` (the predicate rules:
the own ground/water unit, the own building — yes; the own aircraft, the own
cell, `ORDER_IDLE`, a foreign unit — no),
`max_app/tests/cursor_table.rs::
air_cursor_over_own_ground_unit_and_building_is_unit_go` (the cursor, including
Shift), `max_app/tests/mouse_input_regressions.rs::
aircraft_left_click_hovers_over_an_own_ground_unit`/`..._over_an_own_building`
(the mouse path: `Move (air)`, `move_to`, the flight and the shared stack), the
controls `aircraft_left_click_on_an_own_aircraft_still_selects_it` (the own
aircraft — the selection) and `ground_selection_of_an_own_unit_is_unchanged`
(without the aircraft in focus the selection is the old one).

**The CRC.** The simulation (`is_accessible`, `AirPath`) already allowed the
movement, so `snapshot_bytes`/CRC do not change; golden `move-input` — 7/7, the
maximum 0.184 % (`game-turn2`, below the 1 % threshold).

### 52.4 The validation (2026-11-26)

* `cargo check --workspace` — green;
* `cargo nextest run -p max_app --no-default-features` — 965/965;
* `qa_run move-input.qa` + `qa_golden_check` — PASS, 7 frames, the maximum
  0.184 %;
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

### 52.5 A clarification (2026-11-26): the combat aircraft attacks the enemy, Manual — the hover

**The oracle. "Combat/non-combat".** The criterion — the `ATTRIB_ATTACK`
attribute (`object-classifier.md`: `attack > 0` — combat, `attack = 0` —
non-combat). C++ carries it into the `UnitInfo::weapon` field: `weapon = 2`, if
`GetAttribute(ATTRIB_ATTACK) != 0`, otherwise `0`
(`origins/max-cpp-port/src/unitinfo.cpp:304-308`). The attack cursor:
`GameManager_GetWindowCursor` calls `GameManager_GetMilitaryCursor`
(`game_manager.cpp:4366-4382`, `:6150-6227`) only at
`Access_IsValidAttackTarget` (`access.cpp:1968-1993`); in range this is
`CURSOR_ENEMY` (`:6854-6862`), out of range — `CURSOR_FAR_TARGET`/
`ORDER_MOVE_TO_ATTACK` (`:6864-6868`). The raw air branch `case MOBILE_AIR_UNIT`
(`:4441-4464`) without a valid target returns `CURSOR_UNIT_GO` — the movement
order (the hover).

**The oracle. `Manual`.** The `_(b0b9)` "Manual" menu item registers only in
`PLAY_MODE_SIMULTANEOUS_MOVES` at `ammo > 0` and not for an infiltrator
(`UnitsManager_Popup_InitCommons`, `units_manager.cpp:544-548`); the handler
`UnitsManager_Popup_OnClick_Manual` (`:532-541`) toggles
`disabled_reaction_fire`, the status — `_(c35e)` "Reaction Fire Off"
(`game_manager.cpp:7634-7636`). This is the "manual" in the orders: the disabled
return fire. In the port the flag already travels in P1
(`max_app/src/lib.rs:2436-2459`) and is available through the menu in SimMoves
(`unitmenu::init_commons`).

**The divergence.** The port ignored `disabled_reaction_fire` at the click: the
combat aircraft over a visible enemy always went into the attack, and over a
type-invalid target (e.g. FIGHTER on TANK) — into the hover
(`CURSOR_UNIT_GO`). By the decision
of the owner the rule is different: a **combat** aircraft (`weapon == 2`) by
default offers the attack on any visible enemy (in range — `CURSOR_ENEMY`, out
of range — `CURSOR_FAR_TARGET`/`ORDER_MOVE_TO_ATTACK`), and hovers over an
enemy only in `Manual`; a **non-combat** aircraft (`weapon == 0`) hovers over
any unit, own or foreign. This is a deliberate extension of the raw C++ branch
`:4441-4464` (it gives `CURSOR_UNIT_GO` at the absent valid target) — as the
hover over the own in §52.3.

**The fix.** `hud::air_attacks_foreign_unit` — a combat aircraft, the `Manual`
off, a visible foreign target (not `CNCT_4W` and not `GROUND_COVER`, except the
mines: `game_manager.cpp:4371-4372`); `hud::air_move_over_foreign_unit` — the
same readiness condition, but without the attack (non-combat or `Manual`, or a
terrain object); the shared readiness was moved out into `hud::air_ready_for_orders`
(the C++ `:4305-4338` branch, now shared with §52.3). In `session_map_left_click`
(the foreign unit branch) the following were added: (1) the "the aircraft is
not ready for orders" guard — the visible enemy is only inspected
(`CURSOR_UNIT_NO_GO`, `:6903-6930`); (2) the combat aircraft attack branch
(`build_attack_order` → `ORDER_MOVE_TO_ATTACK`); (3) the old hover branch.
`cursor::window_cursor` in the same situation returns `CURSOR_ENEMY`/
`CURSOR_FAR_TARGET` instead of `CURSOR_UNIT_GO`. Input and cursor only:
`snapshot_bytes`/CRC do not change.

**The tests.**
`max_app/src/hud_tests.rs::aircraft_attacks_a_foreign_unit_by_default_and_hovers_in_manual_or_non_combat`
(the predicates: combat → attack, Manual → hover, non-combat → hover,
fog/idle/own — neither); `max_app/tests/cursor_table.rs::
air_cursor_over_a_foreign_enemy_is_an_attack_for_an_armed_aircraft` (the
`ENMY_PTR`/`PTR_FTRG` cursor, Manual and non-combat — `UNIT_GO`);
`max_app/tests/mouse_input_regressions.rs::
combat_aircraft_left_click_attacks_a_foreign_unit` (the mouse: `Attack:`, the
`MOVE_TO_ATTACK` order with `enemy_unit`),
`..._manual_aircraft_left_click_hovers_over_a_foreign_unit` (`ORDER_MOVE` onto
the enemy cell), `..._manual_menu_item_turns_reaction_fire_off_and_allows_the_hover_click`
(the real SimMoves menu path: Manual → the flag → the click → the hover; three
toggles), `..._aircraft_left_click_hovers_over_a_foreign_ground_unit` (moved to
the non-combat `AIRTRANS`, so as not to conflict with the new rule). The old
own-unit/building tests did not change.

**The validation (2026-11-26).**

* `cargo check --workspace` — green;
* `cargo nextest run -p max_app --no-default-features` — 969/969;
* `qa_run move-input.qa` + `qa_golden_check` — PASS, 7 frames, the maximum
  0.184 % (`game-turn2`);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

---

## 53. The pixel unit movement — the "jerky movement" defect (2026-11-27)

**The symptom.** After the movement budget (`c8f906b`) the simulation moved by
whole cells (1 cell per 15 ticks), while the sprite drew at the sim position:
the unit jumped over the cell centers every 0.25 s. The air unit jumped by 16
px once per ~4 ticks.

**The oracle (unchanged).** `UnitInfo::Move` (`unitinfo.cpp:1730-1892`): `x/y`
advances by `velocity` pixels per tick (up to `max_velocity` 8, `fast_movement`
×2), `grid_x = x >> 6` recomputes at the cell border crossing, at `moved == 64`
the cell completes (`path->UpdateUnitAngle`, `IN_PROGRESS`), the sprite draws at
`x/y`. `AirPath::Execute` (`airpath.cpp:219-244`): `m_step += m_delta`,
`position = (m_step >> 16) + m_start`, `grid = x >> 6` — the straight pixel
steps (16 px along the dominant axis).

**The fix.**

* `max_core::game` — the budget stays 4 cells/s (`MOVEMENT_CELLS_PER_SECOND`,
  `DRAIN_UNITS_PER_PIXEL = 15`, `DRAIN_UNITS_PER_TICK = 64`), but it paces
  **pixels**: `movement_pixels` gives 4-5 whole pixels per pass (8-9 at
  `fast_movement`), `spend_movement` writes off by the fact; the credit
  accumulates for no more than two ticks (`DRAIN_CREDIT_CAP`), so a block gives
  no burst. The budget and the air substep are outside the snapshot.
* `unit_order::unit_move` — `x/y += DIRECTION_OFFSETS[angle] * pixels`, `moved`
  0..64, `grid = x >> 6` at the cell border (the reactions/interception there),
  the cell end — `SetPosition` (the exact center); a stop in the cell middle
  finishes it to the center and does not turn the step back.
* `unit_order::air_path_execute` — the `AirPath` step is spread over the ticks
  through `game::AirCredit` (the same `m_delta` fixed-point integration as in
  `m_step`), `grid = x >> 6`, the segment end — the target cell center;
  `Paths_TakeStep` is still once per cell.
* `max_app` — `visual_target` = `x/y / 64` for all units, `unit_anchor_world` =
  the pixel (`visual * 64`), the sprite = the sim pixel on every frame; the
  missiles stay on the interpolated cell (their flight is not paced). The frame
  start point — `x/y` even without `update_visual_units` (the `visual_target`
  fallback).

**The CRC.** The intermediate `x/y` — the snapshot fields; besides them, a
moving unit at a fixed moment differs in `moved`, `in_transit` and (at the
border) `grid`. The re-pin: `recon` (`phase5_ai_determinism.rs`,
`ai-port-status.md`), the `SAVE1.CAM` demo digest (`max_app`), the other AI
scenarios did not change.

**The tests.**

* `max_core/tests/pixel_movement.rs` — the ground route: the 4-5 px step, no
  cell jumps, through the non-centers, the arrival at the center; the air: the
  axis step ≤ 5 px, no old 16-px step, the arrival at the center; the
  interception — at the cell border (`moved` 32..63).
* `max_app/tests/pixel_motion_frame.rs` — the frame one: the sprite = `x/y` on
  every frame, the step ≤ 5 px (ground and air), the arrival at the cell
  center.
* The frame expectations were updated (`visual_position` is now `x/y / 64`):
  intercept-*, app, move_input, local_sp, vision_scan, visual_sync_snap, the
  render/lib tests.

**The validation.**

* `cargo check --workspace` — green;
* `cargo nextest run --workspace --no-default-features` — 2528 passed, 6
  skipped;
* `qa_run move-input.qa` — PASS (5437 frames, 7 frames); `qa_golden_check` —
  PASS, the maximum 0.370 % (`game-turn2`, the 1 % threshold);
* `qa_run combat-tb.qa` — PASS (489 frames, 11 frames); `qa_golden_check` —
  PASS, the maximum 0.357 % (`combat-tb-explosion-end`);
* `host-smoke.ps1 -Clients 2` and `-Clients 3` — PASS (10 turns, `desyncs=0`,
  `barrier_timeouts=0`, the shared `shared:` CRC matched);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change.

*A note on the goldens:* the static HUD areas give the same 637 pixels
(0.207 %) both in `move-input` and in `combat-tb` — a drift unrelated to the
movement (it matches between the different scenarios), below the threshold;
the movement/explosion frames — ≤ 0.370 %.

## 54. Three oracle fixes: the `BUILD_CANCEL` staging, the portrait status, the infiltrator by default — **done** (2026-11-29)

The oracle — `origins/max-cpp-port/src` (Interplay — the primary behavior, Klei — the
structure); the oracles did not change.

### 54.1 `BUILD_CANCEL`: `move_to = the own cell` before the order

**The oracle.** `GameManager_SelectBuildSite` (`game_manager.cpp:3548-3552`):
in the "not `SELECT_SITE`" branch first `unit->move_to_grid_x/y =
unit->grid_x/y`, then `UnitsManager_SetNewOrder(unit, ORDER_BUILD,
ORDER_STATE_BUILD_CANCEL)`. Both paths go through this function: the popup
`stop` (`UnitsManager_Popup_OnClick_BuildStop`, `units_manager.cpp:698-714`)
and the bulldozer `stop` (`UnitsManager_Popup_OnClick_StopRemove`,
`:1082-1121`). The cell really travels in the packet: `ORDER_BUILD` — the
processor 4 (`Remote_Init`, `remote.cpp:686-692`), and
`Remote_OrderProcessor3_Write` writes `move_to_grid_x/y` (`:446-447`); at the
reception it is used by `UnitInfo::CancelBuilding` (`unitinfo.cpp:4280-4284`)
for `ORDER_AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_DEINIT`. The same
preparation exists in the AI: `TaskCreateBuilding::AbandonSite`
(`taskcreatebuilding.cpp:133-138`).

**The divergence.** The `stop` item comments already referenced `move_to = own
cell`, but the code sent `order_for_unit(...)` without the staging: the P4 tail
got the unit's **old** target (`order_data.move_to` — e.g. the site cell), and
after the reception `target_grid` kept pointing at the site.

**The fix.** `App::build_cancel_order` (`max_app/src/lib.rs`) — the exact C++
order: read `grid`, write `order_data.move_to = grid`, then assemble
`ORDER_BUILD`/`BUILD_CANCEL`. Both menu items (`StopBuild`, `StopRemove`) call
it instead of the direct `order_for_unit`. The cell stages locally (as
`unit->move_to_grid_x = ...` in C++), the packet carries it in the P4 tail.

**The test.** `max_app/tests/unit_menu_actions.rs::
build_and_clear_menu_items_queue_the_p4_processor` — before the plant and
bulldozer `stop` a deliberately foreign cell is put into `order_data.move_to`;
it is checked that `p4.p3.move_to == unit.grid` (and `!= stale`), and after the
reception — `order_data.move_to` and `target_grid`. Without the staging the
test fails at `p4.p3.move_to`.

**The site removal is unaffected.** `process_order_build`/`BuildCancel` removes
the utilities at `target_grid` (`unit_order.rs`), and after the staging this is
the builder's cell. For a 2×2 (a construction site) the builder's cell is one
of the site's four cells, and the tape/cones/slab are registered in `MapHash`
on all four (`GameState::spawn_unit` → `footprint`), so `Access_DestroyUtilities`
(`access.cpp:1583-1627`, one cell) finds and removes them; `build-cancel.qa`
passes (`assert site=none`).

### 54.2 The unit status in the corner portrait

**The oracle.** `GameManager_GetUnitStatusMessage` (`game_manager.cpp:7610-7649`)
— the table of 32 strings by `ORDER_*` (`language.json` `en-US`: `1f51`…`c331`),
plus `ORDER_DISABLE` → `54ba` "Disabled 1 turn." / `45e4` "Disabled %i turns."
for everyone except `PLAYER_TEAM_ALIEN`, and for the own
`ORDER_AWAIT`/`ORDER_MOVE` — `auto_survey` → "Surveying" (`2a38`),
`disabled_reaction_fire` → "Reaction Fire Off" (`c35e`), `laying_state` 2/1 →
"Placing mines"/"Removing mines" (`bd3a`/`361e`); the last matching one wins.
It is drawn by `GameManager_UpdateInfoDisplay` (`:7677-7678`):
`win_print(..., 128, ulx, uly + Text_GetHeight(), GNW_TEXT_FONT_2 | 0xA2)` —
the second `WINDOW_CORNER_FLIC` row (128×128, (10,29)), under the name.

**The divergence.** `panels::draw_portrait` drew the second row hardcoded as
"Awaiting" (at `hits > 0`) or "Destroyed", so the current order (`Moving`,
`Building`, `Disabled`, "Reaction Fire Off", …) was never shown.

**The fix.** `panels::unit_status_message(unit, player_team)` — a port of the
table, the special cases and the priorities (the strings — the `en-US` from
`language.json`, including the original's odd pairs: `ORDER_UPGRADE` →
"Repairing", `ORDER_LAY_MINE` → "Transferring"). `draw_portrait` draws it with
the same font/color as C++.

**The tests.** `max_app/tests/portrait_status.rs`: 32 table cases, the
`disabled_turns_remaining` counter, the priorities and the "own team only" for
the overrides, plus the frame test — the second `CORNER_FLIC` row differs for
`AWAIT` and `BUILD` (with the old "Awaiting" the frames matched).

**The presentation.** The simulation/snapshot/CRC do not change; the golden
drift — only the status text (see `qa/plans/golden-triage.md`).

### 54.3 The infiltrator: the default cursor and action — `DISABLE`, for a broken mobile — `STEAL`

**The oracle.** `GameManager_GetMilitaryCursor` (`game_manager.cpp:6150-6227`),
the `COMMANDO` branch without `targeting_mode` (`:6171-6187`): at
`unit->cursor` `CURSOR_ARROW_NW` (=9, disable) **or** `CURSOR_HIDDEN` (=0, the
default value) and a valid target — `CURSOR_DISABLE`; at `CURSOR_ARROW_W` (=8,
steal) or `CURSOR_HIDDEN` — `CURSOR_STEAL`. The checks —
`UnitsManager_IsValidStealthTarget` (`units_manager.cpp:1370-1396`): the
disable rejects an already broken target (`target_order != ORDER_DISABLE`), the
steal requires a **mobile** (`!(flags & STATIONARY)`) without a transport
cargo. `CURSOR_HIDDEN` passes both branches, the disable checks first, so by
default: break; an already broken mobile — steal. LMB routes by
`Cursor_GetCursor()` (`game_manager.cpp:6779-6960`): `CURSOR_STEAL` →
`GameManager_StealUnit` (`:6952`), `CURSOR_DISABLE` → `GameManager_DisableUnit`
(`:6956`); `GameManager_StealUnit`/`DisableUnit` (`:4680/4696`) set
`ORDER_AWAIT_STEAL_UNIT`/`ORDER_AWAIT_DISABLE_UNIT` + `INIT`, `parent = the
target`, `stealth_dice_roll = Randomizer_Generate(101)`.

**The divergence.** The cursor (`cursor::window_cursor` →
`cursor::military_cursor`) already counted per the oracle, but the **click**
went by another path: without the explicit 8/9 mode (the `steal`/`disable` menu
items) it fell into `hud::attack_cursor_active` (for the unarmed infiltrator —
`false`) and further into the enemy inspection. The cursor promised "break",
the click only selected the target.

**The fix.** `ui::session_stealth_click` — the shared `StealUnit`/`DisableUnit`
path (the roll + the P3 order, as before for the 8/9 modes);
`ui::stealth_cursor_over` takes the cursor of the same `cursor::window_cursor`
function (a port of `Cursor_GetCursor()`), and the enemy click in the default
mode performs `Disable`, and for an already broken mobile — `Steal`. The
explicit 8/9 modes were kept (the forced menu action). `cursor::window_cursor`
was made generic over `Dispatcher`, so it can be called from the shared input.
Along the way `cursor::military_cursor` gets the live `targeting_mode` from
`HudState` (the C++ `SelectedUnit->targeting_mode`, `:6171`): the
`UnitInfo::targeting_mode` field is a save copy and does not update in the
game, so in the aiming mode the infiltrator would still get `CURSOR_DISABLE`.

**The tests.** `max_app/tests/spy_cursor.rs` (a real map, the
`handle_session_input` mouse path): the `CURSOR_DISABLE` cursor on the
neighboring enemy and `CURSOR_STEAL` on the broken mobile; the click gives
`AWAIT_DISABLE_UNIT` (`parent = the target`, the infiltrator stays selected)
and `AWAIT_STEAL_UNIT` respectively; in the aiming mode there is no stealth
cursor and no stealth order; a broken **stationary** building is not a steal
target — the click goes by the regular path (the inspection).

**The behavior/CRC.** In a local match the new order — the regular P3 order,
i.e. a legal behavior change; the `crc` pins did not move (the infiltrator does
not act in the golden/CRC scenarios).

### 54.4 The validation

* `cargo check --workspace` — green;
* `cargo nextest run -p max_core -p max_app --no-default-features` — 2189
  passed, 0 skipped (1 flaky of the `p2p` network test, re-passed by the retry);
* `qa_run` — PASS on 23 scenarios: `build-cancel`, `production`,
  `visual-screens`,
  `move-input`, `unit-menu`, `panels`, `allocate`, `xfer`, `sp-full`, `reports`,
  `preferences`, `hs-2`, `victory`, `upgrade`, `research`, `edge-cases`,
  `cargo-full`, `research-help`, `ai-turn`, `sp-tb`, `combat-tb`,
  `missile-line`, `story-screens` (`save-load`/`soak-100` were not run: the
  first writes saves into `origins/max-original/`, the second is long and unrelated to
  the fixes);
* `qa_golden_check`: the official gate (`visual-screens` + `preferences`) —
  PASS; `build-cancel` 0.370…0.924 %, `allocate` — 0 px after the re-pin,
  `visual-screens`/`move-input`/`unit-menu`/`panels`/`xfer`/`reports`/
  `research`/`upgrade`/`cargo`/`research-help`/`ai-turn`/`hs-2`/
  `story-screens`/`combat-tb` — PASS. The red **pre-existing** sets (on HEAD
  too): `production/build-site-invalid|select` 1.995/2.034 % (the same pixels
  before and after), `sp-full/game-moved|options` 1.928/1.966 % (HEAD
  1.896/1.966; +96 px — the status), `sp-tb-turn1` 2.285 % (HEAD 2.253; +96
  px), `edge-unicode-name` 1.988 % (0 px of difference), `missile-line-1|2`
  2.264/2.495 % (HEAD 2.240/2.470; +76 px), `missile-line-impact` 2.640 %
  (0 px), `victory-options` 1.812 % (0 px) — see
  `qa/plans/golden-triage.md`;
* CRC: the `BUILD_CANCEL` staging changes `order_data.move_to`/`target_grid`
  after the `stop` (these are the snapshot fields) — a legal behavior change;
  no CRC pin moved (the pinned scenarios do not run `stop`). The infiltrator
  order — the regular P3 (the `crc` scenarios do not run it);
* the oracles `origins/max-cpp-port/` and `origins/max-original/` did not change (the
  `origins/max-original/` saves were hash-checked before/after the QA).

## 55. Five oracle fixes: the click-move, "Casualties", the disable/capture notices, the unit and turn-start sounds — **done** (2026-11-29)

### 55.1 The click-move: the order only on the LMB release

**The oracle.** `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`) on
the LMB press only cocks the box (`GameManager_RenderState = 1`, both
`GameManager_MultiSelectBounds` corners — the press pixel); the map action —
the `WINDOW_MAIN_MAP` branch at `!(MouseButtons & (MOUSE_PRESS_LEFT |
MOUSE_PRESS_RIGHT))` (`:6705-6964`), i.e. on the release; a drag over 16 px
turns the release into `Access_MultiSelect` (`:6513-6525`, `:4280-4303`).

**The divergence.** The port performed the whole map action on the **press**
(the documented fork "the QA channel does not send the release"). The symptom:
with a selected unit the box start from an empty cell issued `ORDER_MOVE` to
the press cell — the focused unit drove to the box corner.

**The fix.** `ui::session_map_left_press` (the press: only
`begin_multi_select`) and `ui::session_multi_select_release` (the release):
`RenderState == 2` — the box (`Packet57GroupSelect::Box`, without an order),
`RenderState == 1` and the release cell matches the press cell — the map
action (`session_map_left_click`), otherwise nothing. The live window gets
`MouseRelease` from SDL3 (`max_render::sdl_window`, `Event::MouseButtonUp`),
`qa_run` sends the full click (`press + release`).

**The test.** `max_app/tests/click_release.rs` (4): the press issues no order
and does not select, the release on the same cell — the order; the drag — only
the group, without `Move:`; the press and release on different cells below the
threshold — nothing.

### 55.2 The report's "Casualties" tab

**The oracle.** `ReportMenu::DrawCasualties` (`reportmenu.cpp:732-785`) draws a
row per unit type and each team's loss count from `CTInfo::casualties`; the
counters themselves are filled by `UnitsManager_DestroyUnit`
(`units_manager.cpp:2233-2272`) — only at `count_casualty = true`
(`UnitsManager_BuildClearing` passes its `mode`, `:3646-3805`), with the
`!EXPLODING && !MISSILE_UNIT && SELECTABLE` filter, and together with the
transport cargo (one nesting level).

**The divergence.** The table drawing existed, but `GameState::destroy_unit`
contained `TODO(P3): … loss statistics` — the counters were always zero, the
tab empty.

**The fix.** `access::count_destroyed_casualties` (+`add_casualty`) is called
from `build_clearing` at `mode`; `TeamInfo::casualties` was already in the
snapshot/CRC, so the AI scenario pin `combat` was re-shot (`COMBAT_CRCS` →
`0x5D58/0x8129/0xE4B7`, `ai-port-status.md`), `state_checksum` did not change.

**The test.** `max_core::access::tests` (2: a unit and a transport with the
nested transport cargo), `max_app/tests/reports.rs::a_destroyed_unit_fills_the_casualties_report`
(the empty table → the destruction → the type row and the changed frame).

### 55.3 The enemy unit disable/capture notice

**The oracle.** A successful capture/disable is reported by
`GameManager_NotifyEvent` (`game_manager.cpp:3445-3527`): to the infiltrator —
"%s has been captured!" (`_(3206)`, `V_M243`) / "%s has been disabled!"
(`_(20c3)`, `V_M249`); to the victim — "Enemy unit captured." (`_(8c00)`,
`V_M239`) / "Enemy unit disabled for %i turn(s)." (`_(ea13)`/`_(836d)`,
`V_M244`, `units_manager.cpp:4418-4433`).

**The divergence.** The simulation applied the capture/disable without an
event for the client — the player saw and heard nothing.

**The fix.** `max_core::game::SabotageReport` (the attacker, the victim, the
type, the capture/disable, the turn count) — the `GameState::sabotage_reports`
queue (as `spotted_reports`, outside the snapshot/CRC) → `GameEvent::Sabotage`
→ `App::report_sabotage`: the log line, the `MESSAGE_BOX_NOTICE` in the window
over the map and the voice (`Sfx::CaptureAttacker/CaptureVictim/
DisableAttacker/DisableVictim`).

**The test.** `max_core::combat::tests::capture_and_disable_report_the_outcome`,
`max_app/tests/sabotage_notice.rs` (4: the enemy disable, the own disable, the
capture, the snapshot).

### 55.4 The movement, building work and turret sounds

**The oracle.** `UnitInfo::Move` (`unitinfo.cpp:1749-1758`; the aircraft —
`airpath.cpp:215/266`) plays `SFX_TYPE_DRIVE` while the route has steps, and
`SFX_TYPE_STOP` on the last one; `UnitsManager_ProcessOrderBuild`
(`units_manager.cpp:2856-2872`) — `SFX_TYPE_BUILDING` for the builder in
`ORDER_STATE_BUILD_IN_PROGRESS`; `ORDER_STATE_ATTACK_BEGINNING` (`:2817-2822`)
— `SFX_TYPE_TURRET`. All three — **only for `GameManager_SelectedUnit`**;
`drive`/`stop`/`building` are persistent sounds, so `PlaySfx`
(`sound_manager.cpp:429-435`) starts them once per the type change and does
not play the default sound.

**The divergence.** `unit_sfx.json` had only `fire`/`hit`/`expload`; the
engine/build/turret did not sound.

**The fix.** The generator `tools/gen_unit_sfx.py` (the path to
`origins/max-cpp-port/assets/PATCHES.RES` was fixed) was extended with the
`idle/drive/stop/building/turret` kinds and `data/unit_sfx.json` was rebuilt;
`UnitSoundKind` was extended; `max_app::unitsfx::SelectedUnitSounds` — the
presentation state machine (the persistent type, the build/aim entry), the
sounds go into the same frame `CombatSfx` queue as the combat. The simulation
did not change.

**The test.** `max_app::unitsfx::tests` (6) and
`max_app/tests/unit_move_sounds.rs` (2: the selected Surveyor — `SURVY5`, then
`SURVY7` once; the unselected one is silent).

### 55.5 The turn start announcement voice

**The oracle.** `GameManager_ReportNewUnitsMessage` (`game_manager.cpp:8103-8181`):
the announcement is voiced only if the produced unit has
`BuildMenu_GetTurnsToBuild > 1` (`flag`, `:8116-8118`): `PlayVoice(V_M215,
V_F217)` for one (`:8162-8164`) and `PlayVoice(V_M206, V_F207)` for several
(`:8170-8172`).

**The divergence.** The port built the announcement text and showed the window
(`local::new_units_message`, §46.3), but there was no sound.

**The fix.** `local::turn_announcement_voice` (by the same events and
threshold) → `Sfx::TurnNewUnit`/`TurnNewUnits` (`V_M215`/`V_M206`; `PlayVoice`
picks the male/female variant randomly — the port plays the first id).

**The test.** `max_app/tests/turn_announcement.rs::the_turn_announcement_is_voiced_for_long_build_units`
(the singular/plural, a short build — the silence, the pauses do not count).

### 55.6 The validation

* `cargo check --workspace` — green;
* `cargo nextest run -p max_app --no-default-features` — 1211 passed, 0
  skipped;
* `cargo nextest run -p max_core --no-default-features` — 999 passed (the
  `COMBAT_CRCS` re-pin, see 55.2);
* `qa_run` + `qa_golden_check` — see the task report
  (sp-full/sp-tb/combat-tb/move-input/unit-menu/production/reports/ai-turn/
  hs-2/edge-cases).

## 56. Two oracle fixes: the hand cursor over the portrait and the report row statistics — **done** (2026-12-01)

The source: two remarks from the owner's manual run (1 — "over the unit
portrait the pointer must be a hand: this is the clickable rename/animation
zone", 2 — "the reports must count the production buildings, mines and power
generators, as in the original"). The cross-check — `origins/max-cpp-port` (the Klei
Oracle; the Interplay Oracle — `origins/max-original`/`origins/max-original-dasm`); the
oracles did not change. The format: **Oracle** → **Divergence** → **Fix** →
**Test**.

### 56.1 The hand cursor over the corner portrait

**The oracle.** `GameManager_ProcessInput` (`game_manager.cpp:6430-6468`) finds
the top window under the mouse (the `WINDOW_POPUP_BUTTONS … WINDOW_COUNT` walk)
and takes the cursor from `Cursor_GetDefaultWindowCursor(window_index)`; the
`Cursor_DefaultWindowCursorLut` table (`cursor.cpp:63-73`) returns `CURSOR_HAND`
to all windows except `WINDOW_MAIN_MAP` (`CURSOR_MAP`) and the scroll bars. The
portrait — `WINDOW_CORNER_FLIC`, the index 6 in `window_manager.hpp:30-91`
(the `WINDOW_RECT(10, 29, 137, 156)` window, `window_manager.cpp`), its LUT
record — `CURSOR_HAND`. The window is interactive: the top 14 px — the
`Gamemanager_FlicButton` button (`game_manager.cpp:4088-4092`), its `RFunction`
opens the rename (`:3992-4030`), and the left release below the strip toggles
the FLC playback (`:6637-6642`).

**The divergence.** `cursor::session_cursor` returned `CURSOR_HAND` only to the
panel and minimap buttons, and everything else outside the map —
`CURSOR_UNIT_NO_GO` (the "ban", the 2026-11-26 defect fix for the
non-interactive indicators). The portrait fell into this "ban", although this
is a window with a button and a clickable animation.

**The fix.** `max_app/src/cursor.rs`: with the active 1:1 chrome and the hit
inside `layout::CORNER_FLIC` — `(CursorId::Hand, 0)` (a comment with the oracle
references). The "ban" rule for the non-interactive indicators was kept.

**The test.** `max_app/tests/playtest_fixes.rs::the_cursor_is_a_hand_over_the_corner_portrait`:
the rename strip, the animation zone and both corners of the
`(10,29)-(137,156)` window — the hand; the `STAT_WINDOW` under the portrait —
still the "ban". The mutation control: without the fix the test fails at the
first point (`UNIT_NO_GO` instead of `HAND`).

### 56.2 The `Units` row statistics — all the unit categories

**The oracle.** `ReportMenu::DrawUnits` (`reportmenu.cpp:674-730`) per the unit
row calls `ReportStats_Draw(&units[i], window.id, &bounds)` with the window
`ulx + 117 … ulx + 260`, the height 50 px (`:703-708`). `ReportStats_Draw`
(`reportstats.cpp:508-612`) divides the window into four rows
(`ReportStats_DrawRowEx`, `:196-211`, the `0x3C` color — the line under the
rows 0–2) and draws:

* the base rows — `Hits`, `Ammo` (combat) or `Cargo` (warehouses/transport),
  `Speed`, `Shots` (`:512-552`);
* over them — the category rows: the power and its balance over the complex
  (`ReportStats_DrawCommonUnit`, `:360-418`), the workers/life support
  (`ReportStats_DrawStorageUnit`, `:420-477`), the eco-sphere points
  (`ReportStats_DrawPointsUnit`, `:479-506`), the mine/warehouse complex stock
  (`:564-610`).

**The divergence.** The port drew an invented compact row `Hits h/m  Cargo
a/t`, cut at 140 px. The plants, mines, power generators and research centers
had none of their data (`Usage` of the power/workers, `Power`, the complex
`Total`, `points`), and the mine row was cut (`Cargo 12/`).

**The fix.** `max_app/src/panels.rs`: `report_rows_for` — the
`ReportStats_Draw` rows (four [`StatRow`]) without the port's factory `USAGE`
superstructure (it stays for the corner panel), `stat_row_rect` — the
`ReportStats_DrawRowEx` geometry, `draw_stat_rows` — the row drawing with the
`SI_*`/`EI_*` pips (`draw_stat_row` became `pub(crate)`); `rows_for_with_speed`
got the shared `unit_rows` with the superstructure flag. `max_app/src/reports.rs`:
the `Units` row block — `UNIT_STATS` (117…260, 50 px), four rows
(`panels::draw_stat_rows`) and the `0x3C` lines under the rows 0–2
(`draw_stats_rules`). The data reads from the state — the snapshot/CRC are
unaffected.

**The test.** `max_app/tests/reports.rs` (integration, through
`App`/`GameUniverse`):

* `the_units_report_rows_carry_the_category_statistics` — the generator
  `Power 1/1`, the plant `Usage 1/1` per the oracle, the research center
  `Usage 1/1` (workers), the mine `Cargo 0/25` + the complex `Total`, the
  powered-off eco-sphere without the points row;
* `the_units_report_rows_of_a_charged_greenhouse_are_the_points_rows` —
  `points 10/10` + `Total`;
* `the_units_report_rows_of_a_tank_are_the_four_base_rows` —
  `Hits`/`Ammo`/`Speed`/`Shots`;
* `the_units_row_statistics_block_matches_the_oracle_bounds` — the bounds
  117…260, 50 px, four rows without overlaps; to the right — the cell and
  status columns.

### 56.3 The references and validation

* `scripts/reports.qa` — PASS; `qa_golden_check` over `golden/reports`:
  `reports-units`/`reports-filters` 2.895 % → **0 px** after the re-pin,
  `reports-casualties`/`reports-score` — 0 px (untouched). The triage record —
  `qa/plans/golden-triage.md` (2026-12-01).
* `cargo check --workspace` — green; `cargo nextest run -p max_app` — **1289
  passed, 0 skipped** (the `qa_golden_check` gate — exit 0).
* `move-input`, `visual-screens`, `panels`: the reference pixels did not change
  (the portrait cursor does not draw in the frame).
