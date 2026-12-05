# Adaptive render scale S — rule and implementation

Version 0.2 · 2026-11-30 · owner decision. Implemented by the Developer.
(0.1 — 2026-11-30: auto-S without an upper bound; 0.2 — auto is capped at `×2`.)

## Problem

`S` was fixed (the default `×2`, `DEFAULT_RENDER_SCALE`), while the window and
the fullscreen mode only **stretched** the finished frame: at 1440p/4K the
`1280×960` frame (or `640×480` in pixel-perfect) was enlarged by the nearest
neighbour — the picture became pixelated, the interface was drawn at a
resolution that fell short of the monitor.

## Auto-mode limit: no higher than `×2` (v0.2)

The v0.1 rule climbed up to `×4` and on a window larger than `1280×960`
(fullscreen `1920×1080`/`2560×1440`, a maximized window) chose `S = 4`. The CPU
renderer draws `2560×1920` in **~67 ms** — that is **~15 fps**: the picture and
the animations stutter. Before the fix the same window ran at `S = 2` (`~19 ms`,
**~53 fps**). Therefore the automatic rule **does not go above `×2`**:

* `S = 4` remains an **explicit choice** — `--hd-scale 4`, `display.scale: 4`,
  the legacy target `2560×1920` (not offered in `Setup`);
* the auto mode, on encountering a window larger than the `×2` frame,
  **stretches** it (`k > 1`) — the sharpness is lower than with `×4`, but the
  frame fits the budget (~53 fps); this is the same scenario as the default
  before 444b77d.

Frame measurements (release, this machine; `hd_frame_bench`):

| `S` | frame | CPU frame | fps |
|---:|---|---:|---:|
| 1 | 640×480 | 5.5 ms | 183 |
| 2 | 1280×960 | 18.9 ms | 52.8 |
| 4 | 2560×1920 | 66.8 ms | 15.0 |

(The R0 reference: 5.5 / 21.4 / 83.4 ms — the same ratios; `r0-measurements.md`
§1.3.)

## Decision: the adaptive S rule

**Only in AUTO mode.** AUTO is a launch in which no presentation switch is
named: no `--hd`, `--hd-scale`, `--resolution`, `--scale N`, `display.scale`,
`display.resolution`, `window.scale`, and no `Resolution` choice in the `Setup`
dialog. `--fullscreen` and `--aa` do not name a scale, so they do not disable
AUTO.

At startup, on a window resize and on entering/leaving fullscreen mode the
window's **content area** is taken — the largest 4:3 rectangle that fits into
the drawable (exactly the area the frame occupies; for a 16:9 window it is
`1440×1080`, not the whole drawable). On it the **largest** `S ∈ {1, 2}` is
chosen for which the following hold at the same time:

```text
frame_w = 640·S,  frame_h = 480·S
cover:          frame_w >= content_w  AND  frame_h >= content_h          (k <= 1)
oversampling:   frame_w <  2·content_w  AND  frame_h <  2·content_h      (strict)
```

The first condition — the frame fits the content without stretching: `k <= 1`
(1:1 or downscale). The second — protection against overspend: the frame must
not be twice (or more) larger than the content along each axis; the boundary is
**strict**, because a frame exactly twice as large is the next multiplier, and
the smaller `S` is taken. That is exactly why `640×480` gives `S = 1` (and not
the exactly two-fold `×2`), while `1280×960` gives `S = 2` (exactly 1:1, without
supersampling).

`k` — the uniform fractional frame fit coefficient:
`k = min(content_w / frame_w, content_h / frame_h)`.

### Examples (100 % DPI)

| Window | 4:3 content | S | k | Frame |
|---|---|---|---|---|
| 640×480 | 640×480 | 1 | 1.0 | 640×480 |
| 1024×768 | 1024×768 | 2 | 0.8 | 1280×960 ↓ |
| 1280×960 | 1280×960 | 2 | 1.0 | 1280×960 |
| 1920×1080 (fullscreen) | 1440×1080 | 2 | 1.125 | 1280×960 ↑ |
| 2560×1440 (fullscreen) | 1920×1440 | 2 | 1.5 | 1280×960 ↑ |
| 1366×768 | 1024×768 | 2 | 0.8 | 1280×960 ↓ |

`↓` — downscale (supersampling): the frame is drawn larger and reduced on
output; `↑` — upscale of the `×2` frame (the price of the `S <= 2` limit).

### Windows without a suitable S

If no multiplier passes both conditions, the one closest to 1:1 is taken:
`S = 1` for a content area smaller than half of the 640×480 frame (downscale
only), `S = 2` for a window larger than the `×2` frame (including 4K:
`1280×960 → 2880×2160`, `k = 2.25`). The latter is a deliberate price of the CPU
budget: `×4` is not chosen automatically (see "Auto-mode limit"). This is a
presentation fallback, it does not break the interface.

## k < 1: downscale geometry

`FractionalFrameScale` no longer clamps `k >= 1` (the earlier decision of
2026-11-28 "downscale not supported" was reversed on 2026-11-30). The content is
the frame **reduced** by a uniform fit and centered; there is no more cropping:

```text
content_w = min(out_w, round(out_h · frame_w / frame_h))
content_h = min(out_h, round(out_w · frame_h / frame_w))
offset    = ((out - content) / 2)
```

The mapping is the same exact integer one:

```text
frame_to_window(f) = offset + ceil(f · content / frame)   (clamped into content)
window_to_frame(w) = floor((w - offset) · frame / content)
```

At `k >= 1` the invariant `window_to_frame(frame_to_window(f)) == f` is
preserved byte-for-byte (golden 1:1). At `k < 1` the mapping is inevitably
non-injective: one output pixel represents one frame pixel, and some frame
pixels are not displayed. The gate of this mode: every output pixel yields a
valid frame pixel, `frame_to_window(f)` lies within the content rectangle and
`window_to_frame(frame_to_window(f)) >= f`; the bars/outside the window are
`None`. A click in the reduced frame remains a click in the logical 640×480
(after division by `S`).

Downscale in auto mode remains: it arises for a content area of
`641…1280 × 481…960` (`S = 2` is larger than the window). On windows larger than
`1280×960` auto mode, conversely, stretches the `×2` frame.

## Filter at k < 1

A genuine downscale cannot be output with nearest: thinning out a supersample
produces aliasing. Therefore at `k < 1` the final blit is **linear**:

* Canvas: `SDL_SCALEMODE_LINEAR` (`FilterMode::Linear` → `ScaleMode::Linear`);
* GPU-FXAA: `Filter::Linear` for the blit into the swapchain.

This is **not** the upscale-linear that was excluded on 2026-11-28: that was
about stretching a finished pixel-art frame (`k > 1`), here it is about
compressing a supersample. At `k >= 1` the policy is the previous one:
`Nearest` in pixel-perfect, `PixelArt` in HD; the FXAA pass is still only before
the blit. The single point of filter choice is
`FilterMode::for_presentation(render_scale, downscales)` and
`ScreenGeometry::downscales()`; see `scaling-quality.md`.

## Switching S on the fly

`WindowPresentation::sync_auto_scale` is called after polling the window events
(both in the menu and in a session). If the drawable has changed (resize,
`Alt+Enter`/`--fullscreen`, a monitor change) and the rule produced a different
`S`:

1. `SdlWindow::set_render_scale(S)` — recalculation of the layout **without**
   recreating the OS window and the `EventPump`;
2. the HD layers of the new `S` are reloaded (`load_hd_presenter`, as in
   `apply_video`), the old ones are freed;
3. the frame buffer `640·S × 480·S` is reallocated;
4. `S = 1` forcibly disables AA; returning to HD restores the requested mode;
5. the log line `UI: адаптивный масштаб <старый> -> <новый> на лету` is printed
   (quoted log, RU).

Switching happens only on a real change of the drawable: `sync_auto_scale`
compares the chosen `S` with the current one and does nothing when they are
equal, so there are no repeated reloads of the HD layers and no jitter at the
threshold. The only boundary where `S` changes is the content `640×480`
(S=1↔S=2); it does not coincide with typical window sizes and is reached only by
a deliberate resize.

AUTO is enabled only at launch; any choice in `Setup` (`Resolution`/
`Antialiasing` via `apply_video`) is explicit, so it disables the adaptive mode
until the next launch without explicit switches.

## Presentation only

`S` lives in the output layer: it does not reach `App`, `Screen`, the
simulation, `snapshot_bytes`/`state_digest` or the 1:1 golden. The 1:1 golden
(QA explicitly `S = 1`) is drawn into the same `640×480` frame as before.

## Gates

1. **The 1:1 golden does not change** — `S = 1`, `k = 1`, the `Nearest` filter;
   `qa_run visual-screens` + `qa_golden_check` — 0 drift.
2. **Host-smoke/headless are not affected** — the window does not take part in
   the headless paths.
3. **The S rule** — a unit table of examples (1024×768 → 2, 1280×960 → 2,
   fullscreen 1920×1080 → 2, 2560×1440 → 2, 640×480 → 1), the strict "twice"
   boundary, a fallback for tiny/large windows; **auto-S is never equal to
   `S = 4`** (a sweep of 0…8000 × 0…6000), and `S = 4` is reachable only by an
   explicit choice.
4. **k < 1 geometry** — the round-trip properties above, the bars → `None`.
5. **Filter** — `k < 1` → `Linear` (Canvas and GPU), `k >= 1` → `Nearest`/
   `PixelArt`; the SDL 3.4 boundary for pixel-art does not change.
6. **VRAM at S = 4** — `hd_frame_bench --scale 4` fits the `420 MiB` quota
   (`max_app::hd::vram_quota`). An explicit `S = 4` stays within the quota but is
   not chosen in auto mode.
7. **Live smoke** — resize/`Alt+Enter` change `S` (the log line), screenshots.
8. **Auto-mode fps** — a typical window (1280×960…2560×1440) runs at `S = 2`:
   a CPU frame of ~19 ms (~53 fps), not ~67 ms (~15 fps) at `S = 4`.
