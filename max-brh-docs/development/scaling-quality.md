# Scaling blur — analysis and plan

Version 0.2 (Graphics Programmer / Developer) · 2026-11-30.
(0.1 — 2026-11-28: exclusion of upscale-linear and PixelArt.)

> **v0.2 — adaptive S and a linear downscale.** The owner's decision of
> 2026-11-30 (`adaptive-scale.md`) added a second filtering case: when the
> render frame is **larger** than the content area of the window (`k < 1`,
> adaptive supersampling), the final blit is **linear** — otherwise decimating
> the supersample with nearest gives aliasing. This does not cancel decision
> 0.1: upscale-linear at `k >= 1` is still excluded, and the `Nearest`
> (pixel-perfect) / `PixelArt` (HD) policy is unchanged.

## Where the blur arises (the single point)

**The final window blit.** In v0.1 there was a bilinear `Linear` here in Hd: at
any `k ≠ 1` the whole finished frame was stretched (`sdl_window.rs present_canvas`,
`gpu_present.rs` blit). Policy 0.1 removed this: at `k >= 1` the blit is nearest
(PixelArt in HD), so 1920×1080 (S=2, k=1.125), 1920×1440 (k=1.5) and a manual
resize do not blur. v0.2 leaves exactly one linear case to the blit — the
**downscale** `k < 1` (adaptive S), where linear filtering is the supersampling
itself.

**NOT blur:** tile sampling (`render_tile_into`/`render_tile_cpp_into` —
nearest), sprites (`scale_pixels = v·zoom/64` — nearest), HD layers (nearest on
the CPU) — all bit-for-bit with the oracle, must not be changed. Grain when
zooming out (zoom-out) is the dropping of texels, not blur.

## PIXELART in the vendor

- SDL 3.5.0: `SDL_SCALEMODE_PIXELART` is present (since 3.4.0), all backends.
- sdl3-sys 0.7.3: the binding is present.
- **sdl3 0.22.1: the variant is absent** — a vendor patch of the crate was
  made: `max-brh-vendor/sdl3-fork` (enum + `From`/`TryFrom`, following
  `sdl3-src-fork`; wired in through `[patch.crates-io]`).
- GPU API: there is no PIXELART (only Nearest/Linear) — shader emulation =
  phase 2; therefore the FXAA path blits Nearest at `k >= 1` and Linear at
  `k < 1` (v0.2).

## The new policy (recommendation)

1. **Exclude Linear from the UPSCALE**: all assets are pixel art; at `k >= 1`
   linear is useless at 1:1 and harmful when stretching; the "softness" comes
   from FXAA before the blit. **The v0.2 exception** — the downscale `k < 1`
   (see below): there linear is supersampling, not stretching.
2. Canvas: Hd → **PixelArt** (more even at fractional k), PixelPerfect →
   **Nearest**; guard against SDL < 3.4 (fallback Nearest).
3. GPU (FXAA): blit → **Nearest** at `k >= 1`; **Linear** at `k < 1` (v0.2).
4. Do not touch the CPU samplers.

## Owner forks (decision 2026-11-28)

1. **Linear is excluded completely** (Nearest/PixelArt remain).
2. HD Canvas — **PixelArt** (sdl3 vendor patch).
3. PixelPerfect — **Nearest** (as now).

## Owner forks (decision 2026-11-30)

4. **The downscale `k < 1` is supported** (adaptive S, `adaptive-scale.md`),
   and its blit is **Linear**: supersampling must be filtered. This refines
   item 1: it is **upscale**-linear that is excluded, not linear compression.

## Stages (Developer)

1. `FilterMode {Nearest, PixelArt}` + `filter()` (delete Linear). *v0.2
   returns `Linear` only for the downscale (stage 5).*
2. Canvas mapping + sdl3 vendor patch + SDL<3.4 fallback.
3. GPU blit Nearest.
4. Gates: PixelPerfect byte-for-byte; HD without blur when zooming; non-integer k (1366×768, 1920×1080+FXAA) — sharpness, block unevenness ≤1 px is acceptable.
5. (v0.2) Adaptive S (`adaptive-scale.md`) + `Linear` at `k < 1`: Canvas
   `ScaleMode::Linear`, GPU `Filter::Linear`; `k >= 1` — policy 1–3.

## Implementation (2026-11-28)

The policy is implemented. Presentation only: the simulation,
`snapshot_bytes`/`state_digest` and the 1:1 golden do not change.

| Stage | What was done | Where |
|---|---|---|
| 1 | `FilterMode { Nearest, PixelArt }`, `Linear` removed; `RenderScale::filter()` → PixelPerfect: `Nearest`, Hd2/Hd4: `PixelArt`; `FilterMode::ALL`/`label()`; unit tests for the full mapping and the SDL 3.4 boundary | `max-brh/crates/max_render/src/render_scale.rs`, `render_scale_tests.rs` |
| 2 | Vendor patch of `sdl3` 0.22.1: `ScaleMode::PixelArt` + `From`/`TryFrom` (the only diff); wiring via `[patch.crates-io] sdl3 = "../max-brh-vendor/sdl3-fork"` | `max-brh-vendor/sdl3-fork/` (`src/sdl3/render.rs`, `FORK.md`), `max-brh/Cargo.toml` |
| 3 | Canvas: `FilterMode` → `ScaleMode` in `present_canvas`, a runtime guard "SDL ≥ 3.4, otherwise Nearest + a line in the log (one per process)"; GPU-FXAA: the blit into the swapchain is always `Filter::Nearest` | `max_render/src/sdl_window.rs`, `gpu_present.rs` |
| 4 | Docs: guardrail 5, the "Filter" column of the resolution table, the implementation status | `remaster-hd.md`, `window-resolutions.md`, `scaling-quality.md` |
| 5 (v0.2) | Downscale `k < 1`: `FilterMode::Linear` + `FilterMode::for_presentation(render_scale, downscales)`; Canvas → `ScaleMode::Linear`, GPU-blit → `Filter::Linear`; `ScreenGeometry::downscales()`; at `k >= 1` — the previous policy | `max_render/src/render_scale.rs`, `sdl_window.rs`, `gpu_present.rs`, `presentation.rs`; `max_app/src/main.rs` (adaptive S) |

### Gates

- **PixelPerfect 1:1** — byte-for-byte: the path is still nearest, `Linear`
  never entered it; the golden frames (`max-brh-qa/golden/`) are not
  regenerated.
- **HD at integer k** (`1280×960`, `1920×1440`) — `PixelArt` == `Nearest`: the
  `S×S` blocks are whole, the frame is identical to the historical nearest
  upscale.
- **HD at fractional k** (`1920×1080`, k=1.125; `1366×768`) — even blocks
  without bilinear blur; block unevenness ≤ 1 px is acceptable.
- **FXAA** — smoothing only before the upscale, the blit into `content_rect`
  is always nearest at `k >= 1`: double filtering (FXAA + linear) no longer
  exists.
- **Downscale `k < 1` (v0.2)** — the frame is drawn larger than the content
  area and reduced **linearly**: there is no decimation aliasing, the picture
  is sharper than a stretched one. At `k >= 1` the filter does not change, so
  this gate does not affect pixel-perfect and the HD upscale.
- **Determinism** — the filter lives in the presentation layer,
  `presentation_gate` and `state_digest` do not depend on it.
- **Rollback** — SDL < 3.4 (system-SDL3/`sdl-vcpkg`) yields `Nearest` with a
  log line, the window does not fail and the game does not change.
