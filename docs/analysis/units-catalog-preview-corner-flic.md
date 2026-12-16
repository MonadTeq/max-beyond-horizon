# Units catalog — the "Preview" column (the in-game top-left corner portrait)

**Question.** The owner wants a `Preview` column in `game-website/content/units.md`
equal to "the unit images from the top-left preview in the game". This document
defines exactly what that image is, which resource produces it, its in-game size
and frame, how it differs from the `P_*` portrait already shown in the `Image`
column, and where to generate it from.

## Conclusion (TL;DR)

The "top-left preview in the game" is the **`WINDOW_CORNER_FLIC` window** — the
HUD corner portrait at screen **(10,29), 128×128** (`max_render::layout::CORNER_FLIC`).
It renders the selected unit's **`F_*` FLC animation** (`Unit::GetFlicsAnimation()`),
**not** the `P_*` portrait and **not** the `A_*` armory portrait.

* Resource: **`F_*` FLC** — a `*.FLC` next to `MAX.RES`, referenced by the `F_*`
  ASCIIZ record. 70 unit/building types have one; `MASTER`, `HARVSTER`, `WALDO`
  do not (and none of the 20 effects do).
* In-game frame: the FLC frame is blitted **1:1, top-left-anchored, onto a black
  128×128 canvas**, and its pixel indices go through the **window palette
  (`FRAMEPIC`)**, not the FLC's own `COLOR_256` palette (`load_flic_palette = 0`).
* Playback is **stopped by default on frame 0** (15 FPS, toggled by a click below
  the 14 px name strip). A faithful static "Preview" is therefore **frame 0**.
* There is **no `UnitInfo_Render` function** (the name from the task is a guess;
  zero matches in the port and the oracle). The real chain is
  `GameManager_MenuUnitSelect` → `GameManager_MenuCreateFlic` →
  `flicsmgr_construct`; the Rust draw is `panels::draw_portrait`.

## 1. What the top-left preview is

In the original and in the port, the left HUD panel holds a corner window
`WINDOW_CORNER_FLIC` (index 6 of `window_manager.hpp:30-91`):

* Rust layout — `game-client/crates/max_render/src/layout.rs:157-158`:
  `pub const CORNER_FLIC: PixelRect = PixelRect::new(10, 29, 128, 128);`
* Size constant — `origins/max-cpp-port/src/flicsmgr.hpp:27`:
  `#define FLICSMGR_FLIC_SIZE (128)`.
* Panel description — `game-client/crates/max_app/src/panels.rs:9-11`: "the
  `CORNER_FLIC` portrait (10,29) 128×128 — the unit FLC animation … without
  FLC/selection — a black background (or a static sprite ×2 as a fallback)".

The window is filled with `COLOR_BLACK` and then shows the `F_*` animation of the
currently selected unit.

## 2. The render chain (file:line)

Oracle (`origins/max-cpp-port/src/game_manager.cpp`):

* `GameManager_MenuUnitSelect(UnitInfo* unit)` — `:7141`; on selection it takes
  `window = WindowManager_GetWindow(WINDOW_CORNER_FLIC)` (`:7175`) and calls
  `GameManager_MenuCreateFlic(unit->GetUnitType(), window->window.ulx, window->window.uly)`
  (`:7177`).
* `GameManager_MenuCreateFlic` — `:6990`; allocates a `FLICSMGR_FLIC_SIZE` (128)
  buffer (`:6998-6999`) and constructs the animation with
  `flicsmgr_construct(base_unit.GetFlicsAnimation(), &sw, sw.width, 0, 0, 2, 0)`
  (`:7011`) — `animate = 2` (looping), `load_flic_palette = 0` (window palette).
* `flicsmgr_construct` — `origins/max-cpp-port/src/flicsmgr.cpp:415`; on the no-FLC
  path it fills the 128×128 bound with black (`:443-448`). The palette chunks
  `COLOR_256`/`COLOR_64` update a palette **only if `load_flic_palette` is set**
  (`:255`, `:263`), so the frame indices are colored by the **window palette**.

Rust port:

* `game-client/crates/max_app/src/portrait.rs` — the whole module documents the
  behaviour (`:1-37`) and implements `PortraitAnim` (frame rate `PORTRAIT_FPS = 15`,
  `:48`; name strip `NAME_STRIP_HEIGHT = 14`, `:53`).
* `game-client/crates/max_app/src/panels/panel.rs:401-499` — `draw_portrait`:
  fills `layout::CORNER_FLIC` with black (`:411-413`), then blits the current FLC
  frame 1:1 at the window's top-left using the window palette (`:427-451`); the
  fallback for no-FLC types is a static sprite ×2 (`:452-499`).
* `game-client/crates/max_app/src/cargo_unit_data.rs:127-134` — `unit_flic`
  returns the `F_*` tag (`Unit::GetFlicsAnimation()`).
* `game-client/crates/max_app/src/assets.rs:523-550` — the `F_*` → `Arc<Flic>` map
  and `flic(unit_type)`.
* `game-client/crates/max_app/src/assets/load.rs:361-398` — loads the `*.FLC`
  files referenced by the `F_*` records.

## 3. Size / frame / palette

| Aspect | Value |
|---|---|
| Window | `WINDOW_CORNER_FLIC` = (10,29) **128×128** |
| Resource | `F_*` FLC (`Unit::GetFlicsAnimation()`), `*.FLC` next to `MAX.RES` |
| Frame placement | 1:1, top-left-anchored on a black 128×128 canvas (`draw_portrait`, `panel.rs:439-449`) |
| Palette | **window palette (`FRAMEPIC`)** — `load_flic_palette = 0` (`game_manager.cpp:7011`, `flicsmgr.cpp:255/263`) |
| Frame rate | 15 FPS (`GameManager_AdvanceFlic`, `TIMER_FPS_TO_MS(15)`), stopped by default |
| Play/pause | click below the 14 px name strip toggles playback (`game_manager.cpp:6637-6642`) |
| Fallback (no FLC) | black in the original; the port draws a static sprite ×2 on black (`panel.rs:452-499`) |

The FLC frame's native width/height comes from its header (at most 128×128); the
remaining right/bottom of the 128×128 window stays black.

## 4. Difference from the `P_*` portrait (and the `A_*` armory portrait)

Three distinct resources exist; only one is the in-game top-left preview:

| Resource | Size | Where it is drawn | Is it the top-left preview? |
|---|---|---|---|
| `P_*` portrait | 300×240 big image | main menu (`menu.rs:8`), `BuildMenu` (`buildmenu.rs:54`), `CargoMenu`/mobilize (`mobilize.rs:26`), `UpgradeMenu` | **No** — pre-game/out-of-game screens |
| `F_*` FLC | ≤128×128 (window 128×128) | `WINDOW_CORNER_FLIC` in the in-game HUD | **Yes** |
| `A_*` armory portrait | 128×128 (aircraft 200×128) | `RepairShopMenu` slots (`cargo_unit_data.rs:112-119`) | No |

The current `Image` column of `units.md` links `images/units/<ID>.png`, which is
the **`P_*` portrait** (`game-assets/ui/units/README.md` §"Frames"). The new
`Preview` column must be the **`F_*` FLC frame 0**, rendered through the window
palette — a different, smaller, animated resource.

## 5. Where to generate from

Source data: the `F_*` FLC files (`origins/max-original/*.FLC`, the files the
`F_*` records in `MAX.RES` point at). `game-assets/units/manifest.csv` already
lists, per type, the `flics` tag, `flc_file` and `flc_frames` (30 for mobile
units, 1 for buildings; `MASTER`/`HARVSTER`/`WALDO` have `flc_present=0`).

The exporter `qa/tools/max-resources-exporter` already decodes the FLCs, but its
`animation/` PNGs are **not** the in-game appearance:

* `export/animations.rs:38-45` writes `frame_NNN.png` with the FLC's **own
  `COLOR_256` palette** (`flic_frame_image(frame, &flic_palette(&frame.palette))`,
  `render.rs:111-126`).
* The game instead colors the same indices through the **window palette
  (`FRAMEPIC`)** (`render.rs:45-59` already provides `window_palette` and uses it
  for the `P_*` portrait). Reusing `animation/frame_000.png` would therefore
  reproduce the FLC's internal palette, not the in-game corner portrait.

To generate the `Preview` images pixel-faithfully:

1. Decode `F_*` via `max_assets::flic` (`Flic::decode_all`), take **frame 0**.
2. Map the frame indices through `window_palette(FRAMEPIC)`, not the FLC palette.
3. Place the frame 1:1 **top-left** on a black **128×128** canvas (mirrors
   `draw_portrait` and the `COLOR_BLACK` fill).

The exporter is the natural home for this path (it already loads `FRAMEPIC` and
`window_palette`, `export.rs:378-389`); a small addition next to
`export/animations.rs` can emit `i/preview/<ID>.png` alongside the existing
`i/<ID>.png` (portrait) and `i/sprite/<ID>.png`. An animated `*.gif` (frame
sequence, 15 FPS) is an optional richer variant, but the owner asked for images,
and the in-game default is the frozen frame 0.

## 6. Scope in the catalog

The `Preview` column is meaningful for the **Units** and **Buildings** tables
(the 73 `UNT.*` + `BLD.*` rows):

* 70 rows — a `F_*` FLC; `Preview` = frame 0 through the window palette.
* 3 rows (`UNT.0001 MASTER`, `UNT.0037 HARVSTER`, `UNT.0038 WALDO`) — no `F_*`;
  the in-game fallback is a black window (port: static sprite ×2). Mark as
  `no preview` / `TODO`, mirroring the existing `no frame` badge.

The 20 **Effects** have no `F_*` and are never the selected unit of the corner
portrait, so their table does not get a real preview; the column is `—` there.

## References

* Oracle — `origins/max-cpp-port/src/game_manager.cpp:6990-7021, 7141-7184`,
  `origins/max-cpp-port/src/flicsmgr.cpp:243-285, 415-458`,
  `origins/max-cpp-port/src/flicsmgr.hpp:27`, `window_manager.hpp:30-91`.
* Rust — `game-client/crates/max_render/src/layout.rs:157-158`,
  `game-client/crates/max_app/src/portrait.rs`,
  `game-client/crates/max_app/src/panels/panel.rs:401-499`,
  `game-client/crates/max_app/src/cargo_unit_data.rs:107-134`,
  `game-client/crates/max_app/src/assets.rs:523-550`.
* Assets/exporter — `game-assets/units/manifest.csv`,
  `game-assets/units/README.md`,
  `qa/tools/max-resources-exporter/src/render.rs:45-71,111-126`,
  `qa/tools/max-resources-exporter/src/export/animations.rs:38-45`,
  `qa/tools/max-resources-exporter/src/export.rs:378-389`.
* Catalog — `game-assets/ui/units/README.md`, `game-website/content/units.md`.
