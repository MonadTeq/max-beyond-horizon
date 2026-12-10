# Automatic render scale S — rule and implementation

Version 0.3 · 2026-12-10 · owner decision. Implemented by the Developer.
(0.1 — 2026-11-30: auto-S without an upper bound; 0.2 — auto capped at `×2`;
0.3 — the automatic mode is pixel-perfect: HD is an explicit choice only.)

## Decision (v0.3): auto mode is 1:1

The owner removed the HD default on 2026-12-10. A launch that names no
presentation switch now starts **`S = 1`** (the `640×480` frame), and HD is a
deliberate choice: `display.scale: 2`/`4`, `--hd`, `--hd-scale N`, a standard HD
`--resolution`/`display.resolution` target, or a target picked in the `Setup`
dialog. The shipped `settings.jsonc` pins `display.scale: 1`, so a fresh install
never loads the HD layers unless the player asks for them.

The automatic mode still exists (it is the code path of a file that does not name
`display.scale`), but its multiplier is now **always `1`**:
`ADAPTIVE_MAX_SCALE = 1`, and `adaptive_scale`/`adaptive_scale_for_window`
return `RenderScale::PixelPerfect` for every drawable, including a 4K one. A
window larger than `640×480` upscales the pixel-perfect frame with the nearest
neighbour (the historical SDL path); a window smaller than the frame downscales
it with the linear filter (see "k < 1" below).

## Why the automatic rule used to pick `×2` — and why it no longer does

The v0.2 rule chose the largest `S ∈ {1, 2}` whose `640·S × 480·S` frame covered
the 4:3 content area of the window at `k <= 1` and stayed below the exclusive
`2×content` bound. On any window larger than `640×480` that meant `S = 2`: the
remaster was presented by default. The measured CPU frame (`adaptive-scale.md`
v0.2, release build of this machine, `hd_frame_bench`):

| `S` | frame | CPU frame | fps |
|---:|---|---:|---:|
| 1 | 640×480 | 5.5 ms | 183 |
| 2 | 1280×960 | 18.9 ms | 52.8 |
| 4 | 2560×1920 | 66.8 ms | 15.0 |

(The R0 reference: 5.5 / 21.4 / 83.4 ms — the same ratios; `r0-measurements.md`
§1.3.)

`S = 2` costs ~3.4× the CPU frame of `S = 1`. In a network match the frame is
presentation-paced (`net/frame.rs`: one drawn frame and one simulation tick per
`FRAME_INTERVAL`, 60 Hz), so the HD frame is the dominant cost of the session
(see `net-performance.md`). That is the performance reason behind the owner
decision: the default presentation is the cheap, byte-for-byte 1:1 path, and HD
is paid for only when it is explicitly selected.

## Switching S on the fly

`WindowPresentation::sync_auto_scale` is called after polling the window events
(both in the menu and in a session). In auto mode the rule is re-evaluated on a
resize, `Alt+Enter`/`--fullscreen` and a monitor change; with the v0.3 rule the
answer stays `1`, so no HD layer is loaded and no frame buffer is reallocated.
An explicit `Setup` choice (Resolution/Antialiasing) is a real switch: it pins
`S` for the rest of the run and stops the automatic rule until the next launch.

`S = 1` forcibly disables anti-aliasing and the glow (the pixel-perfect frame and
its golden stay byte-for-byte); returning to an explicit HD target restores the
requested modes.

## `k < 1`: downscale geometry

`FractionalFrameScale` no longer clamps `k >= 1` (the earlier decision of
2026-11-28 "downscale not supported" was reversed on 2026-11-30). The content is
the frame **reduced** by a uniform fit and centered; there is no cropping:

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
non-injective. The gate of this mode: every output pixel yields a valid frame
pixel, `frame_to_window(f)` lies within the content rectangle and
`window_to_frame(frame_to_window(f)) >= f`; the bars/outside the window are
`None`. A click in the reduced frame remains a click in the logical 640×480
(after division by `S`).

In auto mode `k > 1` is the normal case on a modern desktop (the `640×480` frame
is enlarged); `k < 1` remains possible for a resized window smaller than the
frame and for the `Setup` target `1920×1080` (`S = 2`, the `1280×960` frame is
enlarged — `k = 1.125`).

## Filter at `k < 1`

A genuine downscale cannot be output with nearest: thinning out a supersample
produces aliasing. Therefore at `k < 1` the final blit is **linear**:

* Canvas: `SDL_SCALEMODE_LINEAR` (`FilterMode::Linear` → `ScaleMode::Linear`);
* GPU-FXAA: `Filter::Linear` for the blit into the swapchain.

At `k >= 1` the policy is the previous one: `Nearest` in pixel-perfect,
`PixelArt` in HD; the FXAA pass is still only before the blit. The single point
of filter choice is `FilterMode::for_presentation(render_scale, downscales)` and
`ScreenGeometry::downscales()`; see `scaling-quality.md`.

## Presentation only

`S` lives in the output layer: it does not reach `App`, `Screen`, the
simulation, `snapshot_bytes`/`state_digest` or the 1:1 golden. The 1:1 golden
(QA explicitly `S = 1`) is drawn into the same `640×480` frame as before, and the
default launch now renders exactly that frame.

## Gates

1. **The 1:1 golden does not change** — `S = 1`, `k = 1`, the `Nearest` filter;
   `qa_run` + `qa_golden_check` — 0 drift.
2. **Host-smoke/headless are not affected** — the window does not take part in
   the headless paths.
3. **The automatic rule is 1:1** — a unit table of content areas and drawables
   (0×0, 640×480, 1280×960, 1920×1080, 2560×1440, 4K) returns
   `RenderScale::PixelPerfect`, and `ADAPTIVE_MAX_SCALE == 1` (the automatic
   mode can never turn HD back on).
4. **HD stays an explicit choice** — `--hd-scale 2`/`4`, `display.scale: 2`/`4`,
   the standard HD targets and the `Setup` dialog all resolve to their `S`.
5. **k < 1 geometry** — the round-trip properties above, the bars → `None`.
6. **Filter** — `k < 1` → `Linear` (Canvas and GPU), `k >= 1` → `Nearest`/
   `PixelArt`; the SDL 3.4 boundary for pixel-art does not change.
7. **VRAM at S = 4** — `hd_frame_bench --scale 4` fits the `420 MiB` quota
   (`max_app::hd::vram_quota`), but `×4` is only reachable explicitly.
8. **Live smoke** — a launch without switches starts 1:1 (no HD layer is
   loaded and no reallocation happens on a resize); an explicit `--hd` launch
   loads the HD layers.
