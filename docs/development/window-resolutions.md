# Standard window resolutions — plan

Version 0.1 (Graphics Programmer design) · 2026-11-28. Implemented by the Developer.

## Model

The target resolution = the size of the WINDOW in dots (not of the render frame). The logical frame is 640×480 forever; the render frame is 640·S × 480·S; the window opens at exactly W×H; the frame is fitted with a fractional scale (4:3). For 16:9 — black bars on the left/right (letterbox/pillarbox). The render S of an explicit target: the rule «the largest S∈{1,2,4} with fit≥1». A launch without an explicit target — auto mode with its own rule (`adaptive-scale.md`).

## Table (9 targets)

| Target | S | k | Content | Bars | Filter | AA |
|---|---|---|---|---|---|---|
| 640×480 | 1 | 1.0 | 640×480 | — | nearest | Off |
| 800×600 | 1 | 1.25 | 800×600 | — | nearest | Off |
| 1024×768 | 1 | 1.6 | 1024×768 | — | nearest | Off |
| 1280×960 | 2 | 1.0 | 1280×960 | — | pixelart | Off/FXAA |
| 1280×720 | 1 | 1.5 | 960×720 | sides 160 | nearest | Off |
| 1366×768 | 1 | 1.6 | 1024×768 | sides 171 | nearest | Off |
| 1600×900 | 1 | 1.875 | 1200×900 | sides 200 | nearest | Off |
| 1920×1080 | 2 | 1.125 | 1440×1080 | sides 240 | pixelart | Off/FXAA |
| 1920×1440 | 2 | 1.5 | 1920×1440 | — | pixelart | Off/FXAA |

## Key decisions

1. `FractionalFrameScale` (new, exact integer) next to `FrameScale` (do not change): fit/offset/content_rect/window_to_frame; the equality invariant with FrameScale on integer cases (the guarantor of the golden 1:1).
2. `ScreenGeometry.fit` — fractional layout; the legacy accessors remain.
3. `TargetResolution` (enum 9 + legacy 2560×1920): width/height/render_scale/is_wide/parse.
4. The filter — by mode: **nearest** in PixelPerfect (S=1), **pixelart** in Hd
   (SDL ≥ 3.4, otherwise nearest with a log message; owner decision 2026-11-28,
   `scaling-quality.md`), linear is not used for upscaling; on downscale
   `k < 1` the blit is **linear** (v0.2, `adaptive-scale.md`). FXAA — in the
   render frame, the blit into content_rect: for Canvas the filter of the mode,
   for the GPU path nearest at `k >= 1` and linear at `k < 1`.
5. Parameter: `--resolution WxH` (9 values), `settings.jsonc display.resolution` (semantics: the target window size), Setup — 9 positions. Priority CLI > jsonc > default. Conflicts (--resolution+--scale, +--hd-scale S mismatch, display.scale↔resolution) — visible errors.
6. **Default launch without flags (2026-11-30) — HD ×2.** `settings::DEFAULT_RENDER_SCALE = RenderScale::Hd2`, `VideoChoice::default()` — `1280×960` (an exact ×2 frame, `k = 1`, no bars), the window — auto-fitting to the desktop (the previous rule). In the `settings.jsonc` template `display.scale` is **commented out**: a launch without presentation switches is auto mode (`adaptive-scale.md`), where `S` follows the window; `DEFAULT_RENDER_SCALE` is the starting multiplier until the window is measured. Pixel-perfect remains explicit (`--hd-scale 1`, `--resolution 640x480`, `display.scale = 1`) and the byte-for-byte golden 1:1 reference; the QA driver sets `S = 1` explicitly. The obsolete `--scale N` (`N>0`) does not change: it is a pixel-perfect window `640·N × 480·N` (S=1), `--scale 0` — auto at the current S.

## Stages (Developer)

E0: window_resolution.rs + FractionalFrameScale + ScreenGeometry (pure max_render) → E1: SDL constructors → E2: settings/CLI/priorities → E3: Setup dialog (9 positions) → E4: gates + docs.

## Gates

A: the table == the rule; equality with FrameScale; the geometry of the 9 targets (round-trip, bars → None); 640×480 byte-for-byte; parsing/errors; priority/conflicts; the dialog cycle. B: integration (a W×H window, SetVideo). C: the golden 1:1 does not change. D: FXAA blit tests. E: manual (9 resolutions + 150% DPI).

## Owner forks (decision 2026-11-28)

1. Legacy «2560x1920» — a **hidden alias** (S=4).
2. Setup dialog — a **cyclic cell**.
3. Downscale k<1 — **not supported** (a separate phase). *Cancelled 2026-11-30:
   supported as adaptive supersampling, see `adaptive-scale.md`.*
4. DPI≠100% — a **fractional fill** (no bars).
5. The term «letterbox» is retained (the side bars of 16:9).

## Auto mode: adaptive S (decision 2026-11-30)

The table rule above applies only to an **explicitly chosen** target
(`--resolution`/`display.resolution`/Setup): the target sets the exact window
size and `S`, and this is a deliberate user choice. A launch **without**
presentation switches (`--resolution`, `--hd`, `--hd-scale`, `--scale N`,
`display.scale`, `display.resolution`, `window.scale`, a Setup choice) is the
**AUTO mode**: the window picks the largest `S ∈ {1,2}` whose render frame
covers the content area of the window at `k <= 1` (1:1 or downscale), with
protection against overspending «less than 2× the content along each axis».
Auto-S is capped at `×2` (a `×4` CPU frame ~67 ms/15 fps); a window larger than
the `×2` frame stretches it, and `S = 4` remains an explicit choice
(`--hd-scale 4`, `display.scale: 4`). The rule is recomputed on resize and on
entering/leaving fullscreen, the HD layers are reloaded. Full description —
`adaptive-scale.md`. For the standard targets the answers of the rule coincide
with the table at 4:3 (`1024×768` → S=2 in auto, `S=1` in the table — the
difference is deliberate: auto prefers supersampling, an explicit target — the
historical 1:1).

## Implementation (2026-11-28)

Stages E0–E4 are done; the 1:1 reference of the game frame does not change.

| Stage | What was done | Where |
|---|---|---|
| E0 | `TargetResolution` (9 + legacy): `width`/`height`/`render_scale`/`is_wide`/`parse`; `FractionalFrameScale` (`fit`/`offset`/`content_rect`/`window_to_frame`/`frame_to_window`, exact integer); `ScreenGeometry::fit` — fractional layout, the legacy accessors are retained | `game-client/crates/max_render/src/window_resolution.rs`, `frame_scale.rs`, `presentation.rs` |
| E0 tests | A1: the table == the rule «max S with fit≥1»; A2: equality with `FrameScale` on integers; A3: the geometry of the 9 targets (round-trip, bars → `None`); A4: 640×480 — identity | `window_resolution_tests.rs`, `frame_scale_tests.rs`, `presentation_tests.rs` |
| E1 | `SdlWindow::new_with_resolution` / `reopen_with_resolution` (a window of exactly W×H dots, `S` from the target; a shared helper with `reopen_with_render_scale`) | `max_render/src/sdl_window.rs` |
| E2 | `--resolution WxH`; `settings.jsonc display.resolution` — the target window size; priority CLI > jsonc > default; conflicts (`--resolution`+`--scale`, an S mismatch with `--hd-scale`, `display.scale`↔`resolution`, `display.resolution`+`window.scale`) — visible errors; `WindowPresentation::apply_video` | `max_app/src/main.rs`, `settings.rs` |
| E3 | `Setup → Resolution` — a cyclic cell over the 9 (click/Space/Left-Right, the caption `WxH`); letterbox and S=1-AA hints; QA mirrors (`ui.rs`, `qa/runner.rs`, `qa_driver.rs`) | `max_app/src/preferences.rs`, `ui.rs` |
| E4 | `presentation_gate` — 9 profiles (snapshot/digest == 1:1); `window_presentation` — a window WxH, `SetVideo` does not touch the game session; FXAA blit tests (scaling of a fractional source into `content_rect`) | `max_app/tests/presentation_gate.rs`, `window_presentation.rs`; `max_render::gpu_aa` |
| E5 (2026-11-30) | Auto mode: `adaptive_scale` (the rule), `PresentationSettings::auto_scale`, `WindowPresentation::sync_auto_scale` on resize/fullscreen; downscale `k < 1` in `FractionalFrameScale` (without crop); the `FilterMode::Linear` filter at `k < 1` (Canvas `ScaleMode::Linear`, GPU `Filter::Linear`) | `max_render/src/adaptive_scale.rs`, `frame_scale.rs`, `presentation.rs`, `render_scale.rs`, `sdl_window.rs`, `gpu_present.rs`; `max_app/src/settings.rs`, `main.rs` |

Gates per DoD: 640×480 byte-for-byte (A4 + `upscale_does_not_touch_the_source_frame`
+ golden 1:1); each of the 9 targets — a correct window/`content_rect`/letterbox;
clicks in the bars → `None`; determinism (`presentation_gate`); FXAA is compatible
with the fractional blit. Auto mode: the rule examples (`1024×768` → S=2,
`1280×960` → S=2, fullscreen `1920×1080` → S=2, `2560×1440` → S=2, `640×480` → S=1;
`S = 4` is never chosen automatically), the geometry round-trip at `k < 1`, the
linear downscale filter, VRAM at explicit S=4 within the quota, auto mode fps ~53
at S=2.

## Zoom towards the cursor (owner decision 2026-12-01)

Zooming in (increasing `zoom`) moves the camera **towards the cell under the
mouse cursor**: the cell the cursor pointed at, at maximum zoom (1:1, `zoom 64`),
stands **at the cell centre** in the frame. Zooming out (`zoom` decreasing) is
unchanged — this is the original's standard zoom around the view centre
(`GameManager_UpdateMainMapView(MAP_VIEW_ZOOM, …)` changes only `Gfx_ZoomLevel`,
`game_manager.cpp:1699-1707`).

### Scope

| Source `zoom`+ | Cursor at the moment of the step | Behaviour |
|---|---|---|
| wheel over the map | in the map window, the cell inside the map | sliding towards the cell centre |
| wheel over a panel/outside the frame | outside the map window | standard: zoom around the centre |
| zoom slider (press/drag) | on the slider (outside the map) | standard |
| panel `+`/`−` (on release) | on the button (outside the map) | standard |
| keys (`=`/`KP+`; the oracle's `−`/`KP−`) | over the map | sliding towards the cell centre |

«The cell under the cursor» — the same one that the coordinate line of the panel
shows (`Panels::cursor_grid`): the map window `WINDOW_MAIN_MAP` (180,18) 448×448
in the 1:1 frame, the whole frame — in fullscreen/HD mode; the cell is checked
against `MAP_WIDTH`×`MAP_HEIGHT`.

### Step formula

`z` — the current scale, `z'` — the new one, `T` — the centre of the cell under
the cursor in world pixels (`grid·64 + 32`). Per step the camera `C` covers **the
same fraction of the remaining path to the target as the fraction of the
remaining zoom path**:

```
k = (z' − z) / (64 − z)          // fraction of the remaining zoom covered by the step
C ← C + k · (T − C)              // replacement, without error accumulation
```

- At `z' = 64` (`k = 1`) the camera lands **exactly** on the centre `T`: the
  series does not converge asymptotically but arrives. For a 448×448 window the
  series 16 → 64 with the pointer 3 cells from the centre ends with an offset of
  `0 px` from the cell centre.
- Intermediate steps: `ΔC = (T − C)·Δz/(64 − z)` — an equal world offset per zoom
  level. One wheel notch (+3) moves the camera by the same distance at any `z`,
  so the last step does not «jump», and the series is uniform (in the
  `build/zoom-anchor` example — 12 px per notch at any zoom).
- The division is integer with truncation: a step never overshoots the target, and
  at 1:1 it equals the full difference (exact arrival).
- `T` is clamped to the admissible map centre **at the new zoom**
  (`Viewport::clamped_center`): at the map edge the centre of a boundary cell
  lies outside the range `[H', MAP−H']`, and the camera stops at the nearest
  admissible centre — it does not go outside the map. For a corner cell at 1:1
  this is `(224, 224)` instead of `(32, 32)`: the edge clamp is stronger than
  the unreachable target.
- There is no special case «the target is already centred»: `k` does not change,
  the camera stays in place (`ΔC = 0`), so the same code serves both a distant
  and a coinciding target.

### Why the target is fixed for a series

If «the cell under the cursor» is recomputed at every step, the target **drifts
away**: the camera pan shifts the world under the motionless cursor pixel, and
the cell under the cursor jumps forward. Measured on the series 40 → 64 (a
448×448 window, the pointer 2.5 cells to the right of the centre): by 1:1 the
camera goes 3 cells forward along `x` and 1 along `y` from the initial cell —
«centre on the pointer cell» stops holding. Therefore `App` keeps a `ZoomAnchor` —
the cell fixed at the first step of the series: the continuation proceeds only
from exactly the state (the same `zoom`, the same camera centre, the same cursor
point) that the previous step left. A cursor move, camera motion between the
steps and zooming out end the series; the next step fixes the cell under the
cursor anew.

### Implementation

| What | Where |
|---|---|
| A pure step towards the cell, the fraction of the remaining zoom, target clamping | `max_render/src/viewport.rs`: `Viewport::zoom_in_to_cell`, `clamped_center` |
| Cursor → cell, fixing the target of the series, a single entry point for all sources | `max_app/src/lib.rs`: `App::cursor_map_point`, `ZoomAnchor`, `App::zoom_to` |
| Wheel/slider/panel `+`/`−`/keys | `max_app/src/ui.rs`: `session_mouse_wheel`, `session_panel_zoom_drag`, `session_panel_button`, `session_panel_zoom_release`, `session_keyboard_zoom` |
| Gates | `max_render/src/viewport_tests.rs` (the formula, uniformity, arrival, edge, zoom out, HD), `max_app/tests/zoom_anchor.rs` (real input, a new series on a cursor move, panel/slider, CRC/HD), `max_app/tests/zoom_keys.rs` (keys: a series up to 64) |
| Live frames | `max_app/examples/zoom_anchor_frames.rs` → `build/zoom-anchor/{before,step04,step08,step12,after,before-hd,after-hd,before-after,off-map}.png` |

The camera is presentation only: `viewport` and `ZoomAnchor` are part of neither
`snapshot_bytes` nor `state_digest`, therefore the golden 1:1 and the CRC do not
change (the `zoom_anchor` gates); the HD frame — the same logical camera via
`Viewport::scaled(S)`, the target remains the centre of the window also in `×S`
pixels.
