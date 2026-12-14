# Widescreen map and presentation filter — design

Version 0.1 (Graphics Programmer, design) · 2026-12-14. The **design** for the
Developer (v4 Flash) of the two presentation features that `docs/analysis/
klei-graphics-improvements.md` §7 isolated as the only genuinely new *capability*
of the Klei port over the DOS original: **(1)** a widescreen tactical map (more
visible tiles + the chrome re-placed along the edges) and **(2)** a user-selectable
whole-frame `nearest`/`linear` present filter. Both are **presentation-only,
opt-in**; the pixel-perfect `S = 1` 640×480 frame stays the default and stays
byte-for-byte.

The oracle for both features is `origins/max-cpp-port/src/` (read-only):
`svga.cpp:149-192` (aspect-ratio correction + letterbox), `window_manager.cpp:200-453`
(`WindowManager_ScaleWindows`, the per-element re-layout) and `:872-886`
(`WindowManager_GetScale`), `svga.cpp:208-224` + `settings.cpp:156`
(`scale_quality`). All line numbers cite that tree.

Guardrails inherited from `remaster-hd.md`, `scaling-quality.md`,
`window-resolutions.md` and `klei-graphics-improvements.md`:

1. **Presentation only.** Neither feature imports or mutates `max_core`; the
   simulation, `snapshot_bytes`/`state_digest`/CRC and the golden 1:1 set do not
   change by a byte.
2. **`S = 1` (PixelPerfect) is the default** and stays byte-for-byte; widescreen
   and the linear filter are explicit, opt-in choices (owner decision 2026-12-10
   for HD; the same opt-in principle is extended to these two features here).
3. **The art is never stretched.** The chrome is re-placed at 1:1 size; the only
   place a bilinear tap is allowed is the *final* swapchain blit (feature 2), and
   only when the user asked for it — never in the tile/sprite samplers.

---

## 0. Key decisions (the forks the Developer must not re-litigate)

| # | Decision | Rationale |
|---|---|---|
| D1 | Widescreen = a **wide logical frame** `(W, H)`, not a window-size patch. The map window is recomputed from `(W, H)` and the chrome is anchored to the frame edges. | This is exactly Klei's `WindowManager_ScaleWindows` model at `scale = 1`; it is the only way to show *more tiles* rather than *bigger tiles*. |
| D2 | The map window is `(180, 18) … (W−13, H−15)` — width `W−192`, height `H−32` (Klei's formula at scale 1, `window_manager.cpp:209-230`). | Preserves the original margins (left panel 178 + gap, top strip 18, right 12, bottom 14) while the interior grows. |
| D3 | **Two width rules** are designed, one recommended now: **W1 (aspect-fit)** keeps `H = 480` (7 rows) and widens only; **W2 (full-area, Klei-faithful)** lets `H` grow with the window at `S = 1`. | W1 is clean and stretch-free; W2 reproduces Klei's 23×15-class tile count but forces a chrome-fill fork (§F1.2). |
| D4 | Widescreen defaults to **off**; `--widescreen`/`display.widescreen` enable it; `"auto"` = on for wide targets. | Matches "pixel-perfect 1:1 stays default, widescreen opt-in". |
| D5 | The present filter is a **binary user choice** `nearest` (default) / `linear`, applied to the final blit at `k ≥ 1`. | This is Klei's `scale_quality` 0/1 (`svga.cpp:208-224`); our default is `nearest` (crisp), Klei's is `linear`. |
| D6 | The linear filter **re-opens** guardrail 5 of `remaster-hd.md` ("linear excluded"), as an opt-in. It is a deliberate owner re-decision, not a bug. | `scaling-quality.md` excluded *upscale*-linear on 2026-11-28; this feature restores it behind an explicit switch. |
| D7 | Downscale `k < 1` stays `Linear` regardless of the user choice (super-sampling, `scaling-quality.md` v0.2). The user filter governs `k ≥ 1` only. | Shrinking a super-sampled frame point-sampled aliases; that is a different path from the upscale choice. |

---

## F1. Widescreen tactical map

### F1.1 Model

The client's render frame is `640·S × 480·S` today, the map window
`layout::MAIN_MAP` = `(180, 18) 448×448` = 7×7 cells (`layout.rs:19`), and the
camera `Viewport` clamps to `view_size` (`viewport.rs:168`, `MIN_ZOOM = 8`,
`MAX_ZOOM = 128`). The frame is fitted to the window uniformly, letterboxed on
16:9 (`frame_scale.rs`, `window_resolution.rs`), so a Full-HD window shows the
same 7×7 map with black side bars — it does **not** widen the map.

Widescreen replaces the fixed 4:3 logical frame with a **wide logical frame
`(W, H)`**:

- `W ≥ 640`, `H ≥ 480`; the map window is `(180, 18) … (W−13, H−15)`, i.e.
  **width `W−192`, height `H−32`** (Klei's leftover at `scale = 1`,
  `window_manager.cpp:209-230`).
- The camera keeps the same world↔screen math; only `Viewport::set_view_size`
  receives the wide map size, so `visible_tiles()` returns more cells. No change
  to `MIN_ZOOM`/`MAX_ZOOM`/`DEFAULT_ZOOM` (zoom is still 64px/cell at 1:1).
- The render frame becomes `W·S × H·S`; `S` is orthogonal (more pixels per tile,
  not more tiles).

The number of visible tiles is `⌊(W−192)/64⌋ × ⌊(H−32)/64⌋` (a partial edge tile
is allowed and clipped, exactly as the grid already closes at the window edge,
`viewport.rs:502-548`).

### F1.2 Two width rules (fork)

**W1 — aspect-fit (recommended now).** `H = 480` is fixed; `W = round(480 · Ww/Hw)`
where `Ww×Hw` is the window target. The 480-row chrome fits exactly (no vertical
gap, no stretch); only the map widens. It composes cleanly with `S` and the
fractional fit (`FractionalFrameScale` just fits a `W×480` frame instead of
`640×480`). The tile count is **aspect-driven**, independent of window size:

| Aspect | `W` | Map window | Tiles |
|---|---|---|---|
| 4:3 | 640 | 448×448 | 7×7 (identity) |
| 16:10 | 768 | 576×448 | 9×7 |
| 16:9 | 854 | 662×448 | 10×7 |
| 21:9 | 1120 | 928×448 | 14×7 |

**W2 — full-area, Klei-faithful (escalation).** `H = Hw` (window height) at
`S = 1`; `W = Ww`. Tiles stay 64 px on screen (1:1 zoom into a big buffer —
exactly Klei's "Full HD = software renderer into a 1920×1080 buffer"). The map
grows in both dimensions:

| Target (S=1) | Map window | Tiles |
|---|---|---|
| 1280×720 | 1088×688 | 17×10 |
| 1366×768 | 1174×736 | 18×11 |
| 1600×900 | 1408×868 | 22×13 |
| 1920×1080 | 1728×1048 | 27×16 |

Klei shows **23×15** at 1920×1080 because it *stretches* the 178-px left panel to
~400 px (`WindowManager_ScaleResources`, `cscale`); we keep the chrome 1:1, so we
get **27×16**. The cost of W2 is that a `480`-row chrome does not fill a
`H > 480` frame: the left panel (0,0,178,479) and the bottom strip leave an
uncovered band below `y = 479`. Klei fills it by stretching the chrome. We reject
stretching (guardrail 3), so W2 needs a **chrome-fill fork**: either (a) accept a
dead band below the left panel (map fills the rest), or (b) re-author a taller
`PANELBTM`/side strip. **W1 avoids the question entirely** and is recommended for
the first phase; W2 is gated on the owner's chrome decision.

### F1.3 Chrome re-placement (per-element, 1:1, no stretch)

Mirrors `WindowManager_ScaleWindows` at `scale = 1` (`window_manager.cpp:232-453`):

| Element | 640×480 anchor | Widescreen anchor |
|---|---|---|
| Left panel `PANELTOP`/`PANELBTM` (178 wide) | (0,0,178,238) / (0,239,178,479) | unchanged (top-left) |
| **Map** `WINDOW_MAIN_MAP` | (180,18,627,465) | (180,18) → (W−13, H−15) |
| Right cluster: End Turn, turn counter, timer, right scroll | x 390…639, 632…639 | anchored to right edge `x = W` (offset preserved) |
| Top instruments window (384,0,639,24) | right-aligned | right-aligned to `W` |
| Bottom strip: coordinates + unit description (242…585, y 456) | centered under map | centered under the **wide** map: `x = 180 + (map_width − width)/2` |
| Minimap + 2x/TNT (15,356,112,112) | in left panel | unchanged (left panel) |
| Scroll strips + corners (8 px) | frame edges | re-derived for `(W, H)` |

Dialogs/menus centered in `WINDOW_MAIN_MAP` (help, chat, transfer, research,
self-destruct, allocation, …) must center in the **wide** map rect; the minimap
"view rectangle" overlay must track the wider visible area; the zoom anchor and
`panels::screen_to_map` must use the wide rect. All of these read
`layout::MAIN_MAP` today, so the implementation seam is the same `WideLayout` map
rect plumbed through `App`/`Panels` context (§Plan).

### F1.4 Flags and settings

- CLI: `--widescreen` (boolean → on). Optionally `--widescreen auto`.
- `settings.jsonc` `display.widescreen`: `false` (default) | `true` | `"auto"`
  (`"auto"` = enable when the target/desktop aspect `> 4:3`, i.e.
  `TargetResolution::is_wide()`).
- `Setup → Widescreen` row (cyclic Off / On / Auto) — optional phase.
- Priority `CLI > jsonc > default Off`, consistent with the existing
  `display.*` handling in `max_app/src/settings/presentation.rs`.
- Conflicts: with W1 there is none (`S` stays free). With W2, `--widescreen` and
  an HD switch are **orthogonal but trade the same budget** — see the risk §Risks;
  for v1 W2 is not wired, so no conflict path exists yet.

### F1.5 Klei correspondence

| Klei | file:line | Our widescreen |
|---|---|---|
| Arbitrary logical resolution, AR-corrected to the display | `svga.cpp:149-167` | wide logical frame `(W,H)` of the target aspect (W1) or the window itself at S=1 (W2) |
| `WindowManager_GetScale = height/480` (landscape) | `window_manager.cpp:872-886` | not used: we keep `scale = 1` for the chrome (no stretch) |
| Map window = leftover, widens with resolution (7×7 → 23×15) | `window_manager.cpp:209-230` | map = `(W−192)×(H−32)`, 7×7 → 10×7 (W1) / 27×16 (W2 @Full HD) |
| Per-element UI re-placement + `cscale`/`RescaleSimpleImage` stretch | `window_manager.cpp:200-453`, `grbuf.c:142-183` | re-placement only, **no** `cscale` stretch (guardrail 3) |
| Letterbox via `SDL_LOGICAL_PRESENTATION_LETTERBOX` | `svga.cpp:191-192` | `FractionalFrameScale` fills the wide frame — no letterbox on the wide axis |

---

## F2. Presentation filter (nearest / linear)

### F2.1 Model

Klei has one knob, `scale_quality` (`svga.cpp:208-224`): `0 → SDL_SCALEMODE_NEAREST`,
`1 → SDL_SCALEMODE_LINEAR`, default `1` (linear, `settings.cpp:156`), applied once
to the final present texture. We already have the machinery
(`FilterMode::{Nearest,PixelArt,Linear}` in `render_scale.rs:178-218`,
`presentation_scale_mode`/`scale_mode_for_filter` in `sdl_window/present.rs:32-66`),
but `Linear` is reachable only for the downscale `k < 1` super-sampling path —
upscale-linear is excluded (`scaling-quality.md`, owner decision 2026-11-28).

This feature adds a **binary user choice**:

- `nearest` (default) — the current behavior: `Nearest` at `S = 1`, `PixelArt`
  at HD, crisp pixel art (our pixel-perfect ethos).
- `linear` — the whole-frame bilinear upscale at `k ≥ 1`, i.e. Klei's
  `scale_quality = 1`. This **softens** the pixel art; it is an explicit,
  opt-in trade-off, and the frame itself is still drawn 1:1 (only the swapchain
  blit filters), so the render frame, the snapshot/CRC and the golden 1:1 are
  unchanged.

At `k < 1` (adaptive downscale) the blit stays `Linear` regardless of the choice
(D7) — that path is super-sampling, not upscaling.

### F2.2 Where it lives

| Layer | Change |
|---|---|
| `max_render::render_scale` | add `PresentationFilter { Nearest, Linear }` (default `Nearest`, `parse`/`label`); extend `FilterMode::for_presentation(render_scale, downscales, presentation_filter)`: `downscales → Linear`; else `Linear` if the user asked, else `render_scale.filter()`. |
| `settings.jsonc` | `display.filter`: `"nearest"` (default) / `"linear"`. |
| `max_app::settings` / `settings/presentation.rs` | `display.filter` field, `CliPresentation.filter` (`--filter nearest|linear`), `PresentationSettings.filter`, `resolve()` with `CLI > jsonc > default Nearest`. |
| `SdlWindow` (`sdl_window/present.rs`) | store `presentation_filter`; `present_canvas` passes the resolved filter to `presentation_scale_mode` (the `Linear → ScaleMode::Linear` mapping already exists). |
| `GpuPresenter` (`gpu_present.rs`, `gpu_aa::blit_regions`) | the swapchain blit takes the filter: `Filter::Linear` at `k ≥ 1` when `linear` is chosen (SDL GPU has only Nearest/Linear, no PixelArt — `scaling-quality.md` §PIXELART). |

### F2.3 Klei correspondence

| Klei | file:line | Our filter |
|---|---|---|
| `scale_quality 0 = NEAREST` | `svga.cpp:210` | `display.filter: "nearest"` (our default) |
| `scale_quality 1 = LINEAR` (default) | `svga.cpp:213`, `settings.cpp:156` | `display.filter: "linear"` (opt-in; **our** default is nearest) |
| `2 = PIXELART` commented out | `svga.cpp:217-219` | `PixelArt` stays our internal HD default, not a user choice |

---

## Risks

1. **`layout::MAIN_MAP` is hardcoded in ~40 files** (drawing, input, dialogs,
   bloom regions, QA driver, ~15 integration tests). The wide map rect must be a
   resolved value plumbed through `App`/`Panels` context, with `MAIN_MAP` kept as
   the 640×480 default so the 1:1 path is byte-for-byte. This is the dominant
   cost of feature 1.
2. **W2 chrome-fill** (stretch vs dead band vs re-authored art) is unresolved —
   W1 sidesteps it; W2 is blocked on that owner decision.
3. **S-vs-area trade-off.** `S = 2/4` spends the pixel budget on tile detail;
   widescreen spends it on tile count. At a fixed window they conflict
   (Full HD + `S = 2` = ~12×7 tiles, not 27×16). W1 keeps them orthogonal; the
   HD+widescreen combination needs an explicit owner rule.
4. **CPU perf.** More visible tiles = more `Gfx_DecodeMapTile` calls per frame
   (W2 @Full HD ≈ 27×16 = 432 tiles vs 49). Fine at `S = 1`, but a measurement
   is required before W2 (HR-5.3).
5. **Geometry.** The logical frame size changes from 640×480 to `(W,H)`:
   `ScreenGeometry::frame_size()`/`window_to_frame` must map to the wide frame,
   or mouse hit-testing lands on wrong cells (the `S`-applied-twice defect class
   of `presentation.rs:278-308`).
6. **Linear filter re-opens a settled decision** (guardrail 5, 2026-11-28). The
   owner must re-affirm it as opt-in; the golden 1:1 must remain the *render
   frame* (unfiltered) so `nearest` stays byte-for-byte and `linear` differs only
   in the swapchain.
7. **Partial edge tiles** and the grid at non-cell-aligned widths (W1/W2 both)
   — already handled by `grid_lines` closing at the window edge, but the wider
   view must be re-tested against `visible_tiles()`.

---

## Plan (Developer)

Feature 1 (widescreen), W1 first:

1. `max_render::widescreen` (`WideLayout`): `frame (W,H)`, `map`, per-element
   panel rects, `native()` = 640×480 identity, `for_aspect(Ww,Hw)` = W1; pure
   tests (tile-count table, identity at 4:3, margins).
2. Plumb the resolved map rect through `App`/`Panels` (drawing + input +
   dialogs + minimap view + zoom anchor), replacing `layout::MAIN_MAP` reads;
   `MAIN_MAP` stays the default.
3. `ScreenGeometry`/`SdlWindow` support a `W×480` logical frame (fit + mouse).
4. Flags/settings: `--widescreen`, `display.widescreen` (`false|true|"auto"`),
   `resolve()` priority + conflicts; `Setup` row (phase 2).
5. Gates (§Gates); perf measurement of the wide frame.

Feature 2 (filter):

6. `PresentationFilter` + `FilterMode::for_presentation` 3-arg form + tests.
7. `display.filter` / `--filter` / `resolve()`.
8. `present_canvas` + `GpuPresenter` blit honor the filter; `nearest` stays
   byte-for-byte.

## Gates

- **Default byte-for-byte.** Widescreen `Off` and filter `nearest` reproduce the
  1:1 640×480 golden exactly; `presentation_gate` and the golden set unchanged.
- **Determinism.** `snapshot_bytes`/`state_digest` do not depend on widescreen or
  the filter (`presentation_gate::widescreen_does_not_change_the_snapshot_or_digest`,
  `filter_does_not_change_the_snapshot_or_digest`).
- **W1 geometry.** 4:3 = identity; 16:9/16:10/21:9 give the §F1.2 tile counts;
  clicks map to the wide frame, bars → `None`.
- **Filter.** `nearest` = current frame; `linear` differs only in the swapchain
  blit (render frame identical); downscale `k < 1` stays linear.
- **Perf.** a wide-frame measurement is committed before W2 is enabled (HR-5.3).

## Reference summary

`max_render/src/{layout,viewport,render_scale,frame_scale,presentation,window_resolution,
sdl_window,sdl_window/present,gpu_present,gpu_aa}.rs`;
`max_app/src/{settings,settings/presentation,settings/file,preferences}.rs`,
`max_app/src/{panels,chrome,render/screen,world}.rs`; `settings.jsonc`;
`docs/development/{remaster-hd,scaling-quality,window-resolutions}.md`;
`docs/analysis/klei-graphics-improvements.md`;
the oracle `origins/max-cpp-port/src/{svga,window_manager,settings}.cpp`.
