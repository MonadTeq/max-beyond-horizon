# GPU anti-aliasing (FXAA/SMAA) — design and implementation

Version 1.2 (design by the Graphics Programmer · implementation by the
Developer) · 2026-11-30. Replaces `ssaa-design.md` (obsolete).

## Summary

| Question | Decision |
|---|---|
| Backend | **SDL3 GPU API (`SDL_gpu`)** — already in the MonadTeq 3.5.0 vendor + in `sdl3` 0.22.1 (`sdl3::gpu`). Not wgpu/glow. |
| Shader language | GLSL → **SPIR-V** (precompilation, `include_bytes!`), the Vulkan backend on Win/Linux. DXIL/MSL — later. |
| Pipeline | CPU frame `640·S` → upload → **AA pass(es)** → blit to the swapchain by `content_rect`. |
| Shaders | **FXAA** (1 pass) and **SMAA 1x** (3 passes + LUT `AreaTex`/`SearchTex`) — both implemented. |
| Parameter | `AaMode {Off,Fxaa,Smaa}`; `aa` is a parameter of the **output layer**, not of rendering. |
| Adapter | `display.gpu_adapter` + the `GPU adapter` row of the `Setup` dialog: SDL 3.5 exposes only the class (`high-performance`/`low-power`), the names come from a probe request. |
| Fallback | no device/shader/swapchain → SDL3 Canvas, `aa→Off` (with a log line). |

## Key decisions

1. **FXAA/SMAA at the render-frame resolution** (`640·S`), then a blit with the
   mode's filter — not after the upscale.
2. **`aa` is a pure output parameter**, not a render one: `render_frame_hd`
   draws `S`, `SdlWindow::present` chooses Canvas/FXAA/SMAA.
3. **PixelPerfect (S=1) does not enter the GPU path** (byte-for-byte Canvas).
4. **Uniform whole-frame**: the whole assembled frame (game + menu bar + open
   dropdown) is antialiased, not individual layers.
5. CPU-SSAA (`downscale_box`) removed from the presentation path and from the
   code.
6. **SMAA is the reference implementation** (SMAA 1x, preset HIGH) in three
   passes at the render resolution: edge detection → blending weights (LUT) →
   neighborhood blending. The LUTs are the official `AreaTex` (160×560 RG8) and
   `SearchTex` (64×16 R8), compiled in as bytes; the algorithm is the GLSL
   branch of `smaa.hlsl` (`SMAA_GLSL_4`), see §"SMAA (phase 2)".
7. **The AA device's adapter is selectable** (`display.gpu_adapter`, the
   `GPU adapter` row in `Setup`): SDL 3.5 does not expose an adapter index,
   only the class (`preferlowpower`), so the list is the adapter names obtained
   by trial-creating a device of each class, and a choice recreates the device
   on the required class (§"Selecting the GPU adapter").

## Implementation (how it works)

### Layers

| Layer | Module | What it does |
|---|---|---|
| pure | `max_render::gpu_aa` | `blit_regions` (clips `content_rect` to the swapchain), `FxaaParams`, `SmaaParams` (uniform blocks), `SMAA_*` (passes/LUT sizes), `FXAA_LUMA_THRESHOLD` |
| pure | `max_render::gpu_adapter` | adapter class, probe list by names, parsing of `display.gpu_adapter`, fallback |
| SDL | `max_render::gpu_present` | `GpuPresenter`: device, textures, FXAA/SMAA pipelines, LUTs, passes, blit, submit, adapter probe |
| SDL | `max_render::sdl_window` | backend selection: `aa=Off` → Canvas, otherwise GPU; fallback; `set_gpu_adapter` |
| application | `max_app::main::WindowPresentation` | `set_aa`/`apply_gpu_adapter` from CLI/jsonc/menu, the frame is always `S` |

`GpuPresenter::present(&RgbaBuffer, ScreenGeometry)` in one command buffer:

```text
wait_and_acquire_swapchain_texture
  copy pass:  upload RgbaBuffer → source texture (R8G8B8A8_UNORM, SAMPLER)
  aa = Fxaa:  render pass: fullscreen triangle, FXAA → aa texture
  aa = Smaa:  render pass 1: edge detection → edges
              render pass 2: blending weights (AreaTex/SearchTex) → weights
              render pass 3: neighborhood blending → aa texture
  blit:        aa texture → swapchain, content_rect, CLEAR (letterbox), S filter
  submit
```

Shaders: `game-client/crates/max_render/shaders/fxaa.vert`, `fxaa.frag`,
`smaa.vert`, `smaa_edge/blend/neighbor.frag` (GLSL 450, sources in the
repository), `smaa.hlsl` (the reference SMAA 1x as an include) and `*.spv`
(precompiled, compiled in via `include_bytes!`). The resource order is the
SDL3 GPU convention for SPIR-V: `set 2` — fragment samplers, `set 3` —
fragment uniform blocks; the uniform is filled by
`SDL_PushGPUFragmentUniformData(0, …)`.

The FXAA shader takes the texel step from the texture itself
(`1.0 / textureSize(...)`), not from a uniform — a lost/uninitialized
uniform then degrades quality (plane threshold `0`), but **does not turn the
pass into a frame copy**. The plane threshold itself
(`FXAA_LUMA_THRESHOLD = 1/32`) is the only content of its uniform block. For
SMAA the uniform holds the frame metrics (`1/w, 1/h, w, h`), and the same
values are used for all offsets; the search thresholds/steps are a
compile-time part of the HIGH preset.

### One swapchain per window (important)

SDL does not allow two swapchains on one native window: the Canvas-path
renderer occupies the window on creation, and after that
`SDL_ClaimWindowForGPUDevice` fails with `VK_ERROR_NATIVE_WINDOW_IN_USE_KHR`.
Therefore `SdlWindow` holds **exactly one** backend:

```rust
enum WindowOutput { Canvas(Canvas<Window>), Gpu { presenter, window }, Idle(Window), Taken }
```

A mode change releases the current backend (`release_backend`) and creates the
required one on the next frame; a resolution change recreates the window and
leaves it without a backend. `aa=Off` and the first frame after a switch go
through Canvas.

### SMAA (phase 2)

`AaMode::Smaa` — **three passes** at the frame resolution, each a fullscreen
triangle (`smaa.vert`, the same `draw_primitives(3,1,0,0)`):

```text
source ──smaa_edge.frag──▶ edges   (RGBA8; R = horizontal edge, G = vertical;
                                    flat fragments are discarded, the target is cleared to 0)
edges ──smaa_blend.frag──▶ weights (RGBA8; R/G = left/right weight, B/A = top/bottom;
                                    reads the LUTs AreaTex 160×560 RG8 and SearchTex 64×16 R8)
source + weights ──smaa_neighbor.frag──▶ target (RGBA8) ──blit──▶ swapchain
```

- The algorithm is the **reference SMAA 1x** (`shaders/smaa.hlsl`, preset HIGH:
  threshold 0.1, 16 search steps, diagonal detection, corner rounding 25)
  through its GLSL branch (`SMAA_GLSL_4`); the wrapper shaders only declare the
  resources, `SMAA_RT_METRICS`, and call the reference pass functions.
  Attribution and license — `shaders/SMAA_LICENSE.txt`.
- **The LUTs are the official data**: `AreaTex` (160×560, 2 channels) and
  `SearchTex` (64×16, 1 channel) from `iryoku/smaa`
  `Textures/AreaTex.h`/`SearchTex.h`, converted to raw bytes
  (`shaders/luts/*.bin`, 179 200 + 1 024 B) and compiled in with
  `include_bytes!`; the lengths are checked by a `const` assert and by unit
  tests (`gpu_aa_tests`).
- **Samplers**: point — for luma (exact texels) and `SearchTex`; linear — for
  edges/AreaTex (the reference takes bilinear samples at fractional offsets of
  −0.25 texel) and for the final blending. Each sampler slot has its own
  `Sampler`.
- **Formats**: the intermediate targets are RGBA8 (as in the reference, weights
  0..1); the LUTs are `R8G8_UNORM`/`R8_UNORM`. One uniform block for all passes:
  `SmaaParams { vec4 metrics }` (1/w, 1/h, w, h), 16 B std140.
- **Cost** (measured with `gpu_aa --bench`, RTX 3080 Ti, release,
  offscreen+fence): the SMAA chain **0.134 ms** at `S=2` (3 passes ≈ 0.045 ms)
  and **0.161 ms** at `S=4` (≈ 0.054 ms); FXAA — 0.031/0.038 ms. That is, SMAA
  costs ~0.10 ms more than FXAA, which is 0.8 % of the 60 Hz budget, and it
  **does not drop fps** (the full report is in `profiling.md` §"AA bench").
- Configuration: `--aa smaa` / `display.aa` (the Setup dialog no longer edits
  anti-aliasing; its `Filter` row replaced the AA row);
  `SdlWindow::aa()` returns the effective mode (after a fallback — `Off`).
- The LUTs are loaded **once** per device (a separate command buffer on the
  first SMAA frame), the edges/weights textures are recreated together with the
  frame.

## Selecting the GPU adapter

The AA device is a Vulkan device; SDL 3.5 (the vendor) does not expose physical
device enumeration or an adapter index, only the property
`SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN` (the class). The
implementation is as follows:

| Layer | What it does |
|---|---|
| `max_render::gpu_adapter` (pure) | `GpuAdapterClass {HighPerformance,LowPower}`, `GpuAdapters` (names by class), parsing of `display.gpu_adapter` (`auto`/name/class token), the fallback rule |
| `GpuPresenter::probe_adapters` | creates and immediately destroys a device of each class, reads the name (`SDL_PROP_GPU_DEVICE_NAME_STRING`, added in the `sdl3` vendor fork) |
| `SdlWindow` | `probe_gpu_adapters` (cached per window), `set_gpu_adapter(class)` → `release_backend()`, i.e. the next device is created on the selected class |
| `max_app` | `display.gpu_adapter` in jsonc, the `GPU adapter` row in `Setup` (cyclic: `Auto` + names), `apply_gpu_adapter` + `settings::save_gpu_adapter` |
| `settings.jsonc` | `"gpu_adapter": "auto"` by default; writing preserves the file's comments |

When the probe runs: **lazily** — on the first opening of the `Setup` dialog
(the name list) or at startup if `display.gpu_adapter` is set by **name** (the
name has to be matched to a class). `auto` and a class token need no probe, so
an `aa = Off` run (including the golden 1:1 `S = 1`) **creates no GPU devices at
all** — the output-layer contract is preserved.

Limitation (documented): on a machine with two discrete GPUs the second one
cannot be selected — SDL 3.5 picks the adapter with the larger VRAM itself;
two classes are enumerated. An unknown name in the file is a visible fallback
to `high-performance` with a line in the log, and the launch does not fail. On
the reference machine the probe yields
`NVIDIA GeForce RTX 3080 Ti` (high-performance) and `Intel(R) UHD Graphics 630`
(low-power); choosing `low-power` does create a device on the Intel
(verified with `gpu_aa --adapter low-power --dump` and by launching the client
with `display.gpu_adapter = "Intel(R) UHD Graphics 630"`: the log
`SDL: GPU-устройство AA создано на адаптере Intel(R) UHD Graphics 630` (quoted
log, RU) is printed).

### Why Vulkan only

The device is created with `ShaderFormat::SPIRV` (owner decision), so SDL
selects the Vulkan backend; DXIL/MSL would require a second copy of the shaders
and are outside the scope of this phase.

## Spike (stage 1)

Verified on the MonadTeq **SDL 3.5.0** vendor (`vendor/SDL`, commit
`c8da179`) with the Rust client `sdl3` 0.22.1 → `sdl3-sys` 0.7.3
(**bindings 3.4.20**):

| Check | Result |
|---|---|
| `SDL_GPU` in the vendor build | the built SDL's CMakeCache: `SDL_GPU:BOOL=ON`, `SDL_VULKAN:BOOL=ON` |
| Creating a "SPIR-V only" device | `ShaderFormat(2)` = SPIRV; a Vulkan driver |
| Window claim / swapchain | `B8g8r8a8Unorm`, 91 frames presented in the spike |
| FXAA pipeline from SPIR-V | created and executed (see the gates) |
| SMAA pipeline from SPIR-V (3 passes + LUT) | created and executed; the `--aa smaa` dump compared with `--aa off` pixel by pixel (2026-11-30) |
| Adapter probe (two devices) | `NVIDIA GeForce RTX 3080 Ti` (high-performance) and `Intel(R) UHD Graphics 630` (low-power); AA works on both (2026-11-30) |
| ABI 3.4.20 ↔ 3.5.0 | **no divergences found**: the GPU API functions in use are stable in 3.x, all calls succeeded |

The version divergence (bindings 3.4.20, library 3.5.0) is deliberate and the
same as for the rest of the client (`vendor/README.md`): SDL keeps the
ABI stable within a major version. If a particular GPU API call fails —
escalation, synchronization to `sdl3-sys` 3.5.x as a separate task.

## Gates (DoD)

Automatic (`cargo nextest run -p max_render -p max_app --no-default-features`,
without a GPU/window):

| Gate | Where |
|---|---|
| PixelPerfect 1:1 byte-for-byte (aa=Off, S=1) | the existing golden-CRC/QA + `render_tests` |
| `aa=Off` (HD) == the current HD frame | `hd_presentation::the_hd_frame_is_the_current_hd_frame` |
| snapshot/CRC do not depend on aa | `presentation_gate::antialiasing_does_not_change_the_snapshot_or_digest` |
| `AaMode` = off/fxaa/smaa, `2`/`4` — an error | `render_scale_tests`, `main_tests`, `settings_tests` |
| clipping of the blit regions (letterbox/crop/swapchain smaller than the frame) | `gpu_aa_tests` |
| the FXAA uniform block = 16 bytes std140 | `gpu_aa_tests` |
| SMAA: 3 passes, uniform 16 B, LUT sizes | `gpu_aa_tests` (`SMAA_PASSES`, `SmaaParams`, `SMAA_*_TEX_*`) |
| the SMAA LUT blobs match the declared sizes | a `const` assert in `gpu_present` + `gpu_aa_tests` |
| `S=1` forcibly Off | `settings_tests::pixel_perfect_forces_antialiasing_off` |
| adapter: name/class/fallback | `gpu_adapter_tests` |
| `display.gpu_adapter` in jsonc (parsing) | `settings_tests::the_settings_file_carries_the_gpu_adapter` |
| writing `display.gpu_adapter` preserves the file's comments | `settings_tests::writing_the_gpu_adapter_preserves_the_jsonc_layout` |
| the setting survives a restart (round-trip) | `settings_tests::the_gpu_adapter_survives_a_round_trip_through_the_file` |
| the `GPU adapter` row in `Setup` (cycle, click, inert without a probe) | `preferences_tests::the_gpu_adapter_row_*` |

Manual (needs a GPU device; `nextest` does not run it headless) — the
**synthetic FXAA/SMAA test and perf bench**: `crates/max_render/examples/gpu_aa.rs`.

```sh
# interactive gate: F switches Off → FXAA → SMAA
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
# dump the AA target for a pixel-by-pixel Off/FXAA/SMAA comparison
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --aa smaa --dump smaa.ppm
# the AA cost at S=2 and S=4 (Off/FXAA/SMAA)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
# adapter selection (class) and a check that AA works on it
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --adapter low-power --aa smaa --dump intel.ppm
```

An `S=2` frame with hard geometry (a circle, a 45° line, 1 px stripes, flat
blocks, a rectangle bar); `F` switches the mode on the fly. Verified (the AA
target dumps compared pixel by pixel):

- the edges of the circle and of the 45° line get intermediate levels (FXAA and
  SMAA work); SMAA has a wider and softer profile (diagonals, corner rounding);
- flat areas (the block interior, the background) are **byte-for-byte** as with
  `off`;
- the frame orientation is not inverted (the SDL3 GPU viewport is flipped:
  `y=+1` is the top; the best `off`/`smaa` dump alignment is the offset `(0,0)`);
- on another adapter (`low-power` = Intel UHD 630) the same frame differs from
  the NVIDIA version by at most 1 level of an 8-bit channel (sampler rounding),
  i.e. the pipeline does not depend on the device.

Fallback: when the device/shader is unavailable, one line is printed —
`SDL: GPU-сглаживание недоступно (…) — сглаживание переключено на off` — and
the frame goes through Canvas.

## Performance

The design goal: `S=2 + FXAA < 1 ms` on the GPU — met with margin. The
measurement is `gpu_aa --bench` (the offscreen chain + fence, see
`profiling.md` §"AA bench"; `hd_frame_bench` measures only the CPU frame `S`
and does not depend on `aa`):

| S | AA chain | one pass | share of the 16.67 ms budget |
|---|---|---|---|
| 2 | FXAA 0.03 ms / SMAA 0.14 ms | 0.03 / 0.045 ms | 0.2 % / 0.8 % |
| 4 | FXAA 0.03–0.08 ms / SMAA 0.16 ms | 0.03–0.08 / 0.054 ms | 0.2–0.5 % / 1.0 % |

The CPU path is unchanged: the `S` frame and its time are the same as before
GPU-AA; antialiasing has left the CPU (the `S·aa` box filter was an order of
magnitude more expensive). The main loop's 200 fps limit (`FrameLimiter`) does
not affect AA — the limiter sits after `present`.

## Owner forks (decision 2026-11-27)

1. **Replace SSAA** with GPU-AA (`AaMode → Off/Fxaa/Smaa`).
2. **A clean break** for `--aa` (off|fxaa|smaa; 2|4 — an error).
3. **Vulkan + SPIR-V only**; DXIL later.
4. **FXAA now**, SMAA — phase 2 — **closed 2026-11-30** (SMAA 1x, 3 passes +
   LUT, see above).
5. **The AA device's adapter is selectable** (2026-11-30):
   `display.gpu_adapter` + the `GPU adapter` row in `Setup`, the choice
   survives a restart.

## Shader regeneration

The `.spv` files are committed; the build needs no GLSL compiler (`build.rs`
watches `shaders/*`). Rebuilding (the SMAA wrappers use
`#include "smaa.hlsl"`, so the shader directory's `-I` is needed):

```sh
glslangValidator -V --target-env vulkan1.0 -o fxaa.vert.spv fxaa.vert
glslangValidator -V --target-env vulkan1.0 -o fxaa.frag.spv fxaa.frag

# SMAA: one vertex shader and three passes
glslangValidator -V --target-env vulkan1.0 -I. -o smaa.vert.spv smaa.vert
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_edge.frag.spv smaa_edge.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_blend.frag.spv smaa_blend.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_neighbor.frag.spv smaa_neighbor.frag
```

SMAA sources: `smaa.hlsl` is the reference SMAA 1x implementation (the
`SMAA_GLSL_4` branch), `SMAA_LICENSE.txt` is its license (MIT-like, with
attribution). The LUTs `shaders/luts/area_tex.bin` (160×560 RG8) and
`search_tex.bin` (64×16 R8) are raw bytes from the official
`Textures/AreaTex.h`/`SearchTex.h` (`iryoku/smaa`); to rebuild: `python -c`
parsing of the hex arrays (see `shaders/README.md`).

SPIR-V 1.0 (checked by `words[1] == 0x00010000`) — the minimum for Vulkan 1.0.
