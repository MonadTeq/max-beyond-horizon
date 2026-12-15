# Screen resolution management: the Klei oracle vs the BRH port

**Owner question:** what "screen resolution management" did Klei actually have,
and what is missing in our port (flags / UI / resize / fullscreen)?

**Answer in one line:** Klei's "resolution control" was **not a UI feature** —
it was a `settings.json` block read once at startup plus an `Alt+Enter`
fullscreen hotkey. There was no in-game resolution picker. Our port already
exceeds Klei on every axis except **multi-monitor selection** and Klei's
**free-form aspect-corrected resolution** (which we deliberately replaced).

**Scope:** Klei oracle `origins/max-cpp-port/` (read-only) — cited as
`file:line` against that root. "We" = the BRH Rust client under `game-client/`
— cited with the full path. All claims are source-referenced.

---

## 1. Klei — how the player changed resolution

### 1.1 The settings file is the only "resolution control" (`GRAPHICS_SETTINGS`)

Every display parameter lives in one `GRAPHICS_SETTINGS` section of
`settings.json`, defined in `settings.cpp:153-160`:

| Key | Default | Meaning |
|---|---|---|
| `display_index` | `0` | which monitor to open on |
| `screen_mode` | `2` | `0` windowed / `1` fullscreen / `2` borderless (`enums.hpp:212-216`) |
| `scale_quality` | `1` | `0` nearest / `1` linear / `2` (commented-out pixel-art) |
| `window_width` | `640` | back-buffer width (arbitrary) |
| `window_height` | `480` | back-buffer height (arbitrary) |
| `disable_ar_correction` | `0` | off switch for the aspect-ratio correction |
| `max_frame_rate` | `0` | `0` = use the display refresh, else a cap |

These are read **once at startup** in `Svga_SetupDisplayMode`
(`svga.cpp:68` for `display_index`, `svga.cpp:109-112` for the rest) and are
never re-read: nothing in the code calls `SetNumericValue` on any of them, so
**the player changes the resolution by editing `settings.json` and restarting**.

`screen_mode` maps to SDL3 window flags (`svga.cpp:116-133`): windowed uses no
flag, fullscreen uses `SDL_WINDOW_FULLSCREEN`, borderless uses
`SDL_WINDOW_FULLSCREEN | SDL_WINDOW_BORDERLESS`. The windowed size is the raw
`window_width × window_height` (`svga.cpp:135-136`).

`Svga_CorrectAspectRatio` (`svga.cpp:149-167`) then rewrites the buffer size:
it clamps height to ≥ 480 and — unless `disable_ar_correction` is set — forces
the buffer's aspect ratio to the display's. On a 16:9 desktop the default 480
height becomes ~853×480; on 1920×1080 it becomes full Full HD. So Klei's
"resolution" is **arbitrary and auto-corrected to the display**, not a fixed
set of sizes. The SDL3 renderer letterboxes this logical frame
(`SDL_SetRenderLogicalPresentation(..., LETTERBOX)`, `svga.cpp:191-194`).

### 1.2 No Options/Setup UI for resolution

The `OptionsMenu` table (`optionsmenu.hpp:70-107`) exposes **no** resolution,
screen-mode, scale-quality or display-index row. The only graphics-adjacent
control is the `enhanced_graphics` checkbox (`optionsmenu.hpp:73`), which is a
tile-fidelity toggle, not a resolution. `IsControlVisible` confirms the three
non-game controls are `enhanced_graphics` and the network address and port fields
(`optionsmenu.cpp:391-400`). So **there is no UI to pick a resolution in Klei**.

### 1.3 Runtime fullscreen toggle — `Alt+Enter` only

The one *runtime* control is the hotkey: `Alt+Enter` →
`Svga_ToggleFullscreen` (`input.cpp:306-310`). `Svga_ToggleFullscreen`
(`svga.cpp:565-650`) toggles among the configured mode pairs — windowed ↔
fullscreen, or windowed ↔ borderless (`svga.cpp:571-576`) — resizes the window,
re-centers it, updates the mouse mode (`mouse_set_fullscreen_mode`,
`svga.cpp:642`) and re-scales the hardware cursor (`svga.cpp:645`). It does
**not** persist the new mode back to `settings.json`.

### 1.4 Window resize — SDL scales, the game does not re-render

On `SDL_EVENT_WINDOW_RESIZED` / `SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED` Klei only
re-scales the cursor (`Cursor_UpdateScale`, `input.cpp:285-288`). The back
buffer (`Svga_ScreenWidth/Height`) is fixed at init, so a manual resize merely
stretches/letterboxes the already-rendered frame through SDL's logical
presentation — there is no surface re-creation and no game re-layout.

---

## 2. Our port — what exists

### 2.1 CLI flags (`parse_cli`)

`main.rs:236-267` defines the presentation switches; `parse_util.rs:267-306`
documents them:

- `--resolution WxH` — nine standard window targets + hidden `2560x1920` alias
  (`window_resolution.rs:62-97`); opens exactly `W×H`, derives `S` from the
  target, mutually exclusive with `--scale` (`parse_util.rs:287-294`).
- `--scale N` — legacy `640·N × 480·N` pixel-perfect window (`0` = fit desktop)
  (`parse_util.rs:267-269`).
- `--hd` / `--hd-scale 2|4` — HD remaster frame (`S = 2`/`4`; `1` = pixel-perfect)
  (`parse_util.rs:272-286`).
- `--filter nearest|linear` — final swapchain blit filter
  (`parse_util.rs:300-305`).
- `--widescreen off|on|auto` — wide tactical-map frame W1
  (`parse_util.rs:306-310`).
- `--fullscreen` — open borderless desktop fullscreen (`Alt+Enter` toggles at
  runtime) (`parse_util.rs:270-271`).
- plus `--aa`, `--bloom*`, `--fps` (presentation, not resolution).

### 2.2 `settings.jsonc`

`settings.rs:398-447`: `display.{scale, resolution, aa, bloom*, gpu_adapter,
filter, widescreen}` and `window.{scale, fullscreen}`. Priority is
**CLI > settings.jsonc > default** (`settings.rs:56-76`). Auto mode (nothing
named) resolves to pixel-perfect `S = 1` (`adaptive_scale.rs:37-52`).

### 2.3 Setup dialog — a real resolution UI (port-only)

The `Setup` dialog (`SETUPPIC`) has a **port-only** video block
(`preferences.rs:25-52`) with three cyclic-button rows (`preferences/video.rs`):
`Resolution` (over the nine targets), `Filter` (`nearest`/`linear`), and
`GPU adapter` (over the probed adapters). A resolution choice is applied
**at once** (reopens the window at the exact size and re-resolves the wide
frame from the launch widescreen switch); the in-game `PREFSPIC` variant has no
video rows (`preferences.rs:25-26`, `preferences/app.rs:291`). The video rows
never rewrite `settings.jsonc` (`settings.rs:73-76`), except the `GPU adapter`
row, which persists `display.gpu_adapter`.

### 2.4 Window resize

`Resized` / `PixelSizeChanged` / `DisplayChanged` recompute the geometry via
`refresh_layout` (`sdl_window/input.rs:413-418`); the fixed 640×480 (or
wide/HD) frame is re-fitted fractionally and re-presented each loop. This is
more than Klei's cursor-only resize handling.

### 2.5 Fullscreen toggle

`Alt+Enter` → `toggle_fullscreen` (`sdl_window/input.rs:237-240`,
`sdl_window/input.rs:299-304`), and `--fullscreen` opens in it
(`sdl_window/state.rs:254-321`). Equivalent to Klei's `Svga_ToggleFullscreen`,
but as a **two-state** borderless toggle rather than Klei's three-state
`screen_mode`.

---

## 3. Gap table

| Klei | file:line | ours |
|---|---|---|
| Resolution comes from `settings.json` `GRAPHICS_SETTINGS` (`window_width`/`window_height`) | `settings.cpp:157-158`, `svga.cpp:111-112` | `settings.jsonc` `display.resolution` + `--resolution` (nine targets) — `settings.rs:404`, `main.rs:259` |
| Arbitrary free-form resolution, **aspect-corrected to the display** | `svga.cpp:149-167` | **No** — fixed 640×480 logical frame + fractional/HD fit; widescreen W1 replaces AR correction (deliberate, see `klei-graphics-improvements.md` §6) |
| `display_index` — multi-monitor selection | `settings.cpp:153`, `svga.cpp:68-79` | **Missing** — no display/monitor setting or UI row (only `display.gpu_adapter`, the Vulkan adapter) |
| `screen_mode` 0/1/2 = windowed/fullscreen/borderless, persisted | `settings.cpp:154`, `svga.cpp:116-133` | `window.fullscreen` bool + `--fullscreen` (borderless only) — `settings.rs:446`, `main.rs:240` |
| `scale_quality` 0/1 = nearest/linear present filter | `settings.cpp:156`, `svga.cpp:208-224` | `--filter nearest|linear` / `display.filter` — `main.rs:265`, `settings.rs:434` |
| `Alt+Enter` fullscreen toggle (runtime, not persisted) | `input.cpp:306-310`, `svga.cpp:565-650` | Same — `sdl_window/input.rs:237-240`, `:299-304` |
| Window resize → SDL letterbox only (cursor re-scale), no re-render | `input.cpp:285-288`, `svga.cpp:191-194` | Resize → `refresh_layout` + fractional re-fit, re-presented — `sdl_window/input.rs:413-418` |
| **No** in-game resolution/UI picker (only `enhanced_graphics`) | `optionsmenu.hpp:70-107` | **Yes** — `Setup` video rows: `Resolution` + `Filter` + `GPU adapter` — `preferences/video.rs` |

---

## 4. Conclusion

**What "working resolution control" meant at Klei:** a launch-time
configuration block (`GRAPHICS_SETTINGS` in `settings.json`) that named the
monitor, the window mode, the scale filter and an arbitrary window size, plus
an `Alt+Enter` fullscreen hotkey. The "resolution" was auto-corrected to the
display's aspect ratio and letterboxed by SDL. There was **no UI**, and no
runtime re-layout on resize — a resize just re-scaled the same finished frame.

**Our port already has more than Klei:** flags (`--resolution`/`--scale`/
`--hd`/`--hd-scale`/`--filter`/`--widescreen`/`--fullscreen`), a config file,
a real `Setup`-dialog resolution picker, a working resize path, and the
`Alt+Enter` toggle. Nothing in Klei's *resolution* control is broken in our port.

**What to add (only if parity/completeness is wanted):**

1. **Multi-monitor selection (the one genuine Klei capability we lack).**
   Klei has `display_index` (`svga.cpp:68-79`); we have none. Add
   `display.monitor` (0-based display index) + a `Monitor` row in the `Setup`
   video block, and pass it to the SDL window open.
2. **Fullscreen as a UI row (completing our own video block, beyond Klei).**
   Fullscreen is currently reachable only through `--fullscreen`,
   `window.fullscreen` and `Alt+Enter`. A `Fullscreen` cyclic/checkbox row in
   the `Setup` video block would make it discoverable; Klei never had such a
   row, so this is a port enhancement, not a parity fix.
3. **No action — free-form/AR-corrected resolution.** Klei's arbitrary
   aspect-corrected buffer is already a recorded, deliberate divergence
   (`klei-graphics-improvements.md` §6): our `--resolution` nine-target model
   + widescreen W1 is the replacement. Do not re-add AR correction.
