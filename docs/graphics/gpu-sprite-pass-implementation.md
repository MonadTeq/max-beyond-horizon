# GPU sprite pass — implementation notes (P0–P7)

Developer notes for `docs/graphics/gpu-sprite-pass-design.md`. The design stays
the source of the decisions D1–D8; this page records what was implemented, the
defaults the owner asked to be written down, and the small implementation
deviations from the sketch.

## What landed

| Phase | Content |
|---|---|
| P0 | Instanced `sdf_sprite.vert` / `.frag` (64-byte instance, D4 exact-nearest `floor(rel / k)`, silhouette / pre-recolored RGB / index + 256×1 LUT, hard/smooth, MSDF `median()` hook), `sprite_shadow.frag`, `sprite_quad.frag`, `sprite_over.frag`; SPIR-V committed next to the sources (`max_render/shaders`). |
| P1 | `max_render::gpu_sprites`: `SpriteInstance` (64 B, `repr(C)`), `IndexTextureKey` with `Frame`/`Shadow` kinds, `SpriteDraw` / `SpriteDrawList`, `BatchKey`, consecutive-Z `batch_runs`, the pure `SpriteSource` seam. The three instanced `GraphicsPipeline`s and the static 6-vertex unit quad live in `gpu_present/sprite_pass.rs`. |
| P2 | `max_app` emitter (`render/sprite_emit.rs`) filled from `draw_units`: the same filtering, anchors, frame/connector/turret resolution and geometry as the CPU/HD path, written as `SpriteDraw` records instead of pixels. |
| P3 | `GpuPresenter::present_sprites`: `under → sprites → over → map blit → AA/glow → swapchain`; `SdlWindow::present_sprites`; the `sprites` stage in `FRAME_STAGES`. |
| P4 | `SpriteIndexCache` (body maps + shadow masks), `PaletteLutCache` (256×1 RGBA8, 1 KiB per recolor state), reuse of `SdfTextureCache`; every texture is uploaded once per key, a palette-cycle change writes only the new LUT. `HdStats.gpu_sprite_bytes`. |
| P5 | The integer-zoom A/B gate (`max_render/examples/gpu_sprites.rs`, default mode): the same unit scene through `HdSpriteRenderer` and `present_sprites`, compared byte-for-byte, including the shadow formula and the `Quad` fallback. The modulate shadow blend is replaced by an exact integer compute pass (`sprite_shadow.comp`) so the CPU `darken`/`mix` truncation is reproduced for every mask level. The example is split into child modules (`examples/gpu_sprites/{args,scene,gate,bench}.rs`). |
| P6 | The fractional smooth gate (`--fractional`): the GPU SDF frame is compared with the ordinary nearest draw and every changed pixel must lie in the one-source-texel band; the interior is identical and the smooth area stays within the partial-coverage band. The SDF UV now follows the CPU golden's `(pixel + 0.5) / (zoom / 64)` contract. |
| P7 | The `--bench` mode (108 units at `S = 2/4`) and the `--soak N` mode; the release numbers and the run commands are recorded in `docs/development/profiling.md`. |

## Defaults

1. **`--gpu-sprites` is opt-in.** The default is the CPU `draw_units` frame and
   the historical `present` entry point; the Canvas path (`aa = Off`,
   `bloom = off`) and the `S = 1` PixelPerfect frame are untouched. The flag is
   accepted only in the GUI mode and is switched off for `S = 1`.
2. **The pre-recolored `u_color` compatibility mode is kept.** The SDF shader
   still accepts `mode.x == 1` and reads RGB from `u_index` (binding 1) at the
   nearest texel. The emitter currently always uses the index+LUT route
   (`mode.x == 2`) or the solid silhouette (`mode.x == 0`).
3. **Shadows are GPU `Shadow` batches.** A shadow instance is emitted before its
   body (same order as `draw_unit_scaled`) with the modulate blend
   `(ZERO, SRC_COLOR, Add)` / `(ZERO, ONE, Add)`, so the shadow darkens the
   already-composed terrain/grid and keeps its place in the Z stream.
4. **Per-asset fallback to the CPU path.** No GPU device / shader / texture
   upload failure, or a missing source asset, disables the pass with a log line
   and presents the CPU frame instead. A frame without an SDF field is a `Quad`
   draw from the HD index map (or the 1:1 source frame); a frame without any HD
   map uses the 1:1 source frame as the index source. `S = 1` never enters the
   module.
5. **Activation scope of the opt-in route.** The application route is enabled
   for an HD, windowed (`chrome_active`) match frame without the hot-seat turn
   notice. Full-screen frames, menus and dialogs keep the CPU frame. The P5
   integer-zoom A/B gate is green, but the default stays the CPU frame: flipping
   it remains the owner's open item 1 of the design (D8).

## Implementation deviations from the design sketch

* **Instance lanes `mode.z` / `mode.w` are used.** The design left them unused;
  the shader needs two per-instance values: the index-map texel scale
  (`1` for a 1:1 source frame, `S` for an HD ×S map) and the D4 divisor
  `k = zoom / 64`. The SDF field stays at 1:1, so its nearest source texel is
  `floor(rel / k)`; an index map is `floor(rel * scale / k)`. At integer HD zoom
  (`k == S`) the HD index map lands on `floor(rel)` and the source frame on
  `floor(rel / S)`, matching `hd_source_texel` / `source_coordinate`.
* **Vertex uniforms use `set 1`, fragment uniforms `set 3`** (the SDL3 GPU
  convention: set 0/1 are the vertex sampler/uniform sets, set 2/3 the fragment
  ones). The uniform block of all three fragment shaders is the 48-byte
  `SpriteFrame` (`frame`, `field`, `index`). The design's sketch placed the
  vertex uniform at set 0 and the fragment uniform at set 0; SDL3 reserves the
  sets as above.
* **`IndexTextureKey` carries a `kind`** (`Frame` / `Shadow`). A body index map
  and a shadow mask share `(sprite, frame)`, so the two maps must not collide in
  one cache. The design's two-field key could not name both.
* **The `over` composite uses `sprite_over.frag`** with the shared `fxaa.vert`
  fullscreen triangle instead of a per-sprite pass: it is a straight-alpha-over
  fullscreen draw into the map target.
* **The source frame texture carries `COLOR_TARGET | SAMPLER`** so the map
  target can be blitted into it; the AA/bloom passes still only sample it.
* **The map target's vertex uniform `frame.xy` is the map size**, because the
  emitter's rects are in map-local pixels and the map is blitted into the full
  frame at `map_rect` afterwards.
* **The identical-frame cache is not used by the opt-in sprite route.** The
  existing `last_upload` shortcut belongs to `present` (the CPU frame); the
  sprite route uploads the frame, the two map layers and the instance stream
  every presented frame. The P5/P7 measurement phases can add the sprite-input
  key to that shortcut.

## P5 shadow risk (resolved): the exact compute pass

The former modulate shadow pipeline (`ZERO, SRC_COLOR, Add`) multiplied the
destination by a floating-point factor and rounded to nearest, while the CPU
`Rgba::darken(5)` + `Rgba::mix` path computes the level-5 darkening and the mix
in truncating integer arithmetic. A manual smoke on the reference adapter
measured a 1-level difference on some channels (for example an under colour
`(50, 60, 70)` at mask level 64 became `(46, 56, 65)` on the GPU while the CPU
path gives `(46, 55, 64)`). No single blend factor can reproduce the CPU
formula for all channels and levels (the two floors depend on the channel and
on its remainder modulo 7).

P5 closes the risk by **replacing the blend with an integer-exact compute
pass**. `sprite_shadow.comp` runs at the shadow's exact Z position between the
sprite runs, loads the current map texel (`rgba8` read-write storage texture),
applies
`(c * (255 - level) + floor(c * 5 / 7) * level) / 255`
per channel with an unchanged alpha, and stores the result. The map target
gains `COMPUTE_STORAGE_SIMULTANEOUS_READ_WRITE` alongside `COLOR_TARGET` and
`SAMPLER`. The C++-side mirror is `max_render::gpu_sprites::shadow_apply`,
unit-tested against `Rgba::mix(Rgba::darken(SHADOW_BRIGHTNESS_LEVEL), level)` for
every channel value and every mask level. The A/B gate's scene deliberately
carries an intermediate-level shadow mask (0/64/128/192/255) as well as the
shipped binary masks, so the test would fail if the formula regressed to a
modulate approximation.

## P6 fractional smoothing gate

The SDF smooth path uses the CPU golden's UV contract
`u = ((pixel + 0.5) / (zoom / 64)) / field_size`, not the texel-centred
quad corners of the original shader sketch; the latter compresses the field by
one source texel across the sprite and shifts the contour at fractional zoom.
The hard/colour paths use integer source-texel division at every zoom, matching
`source_coordinate`/`hd_source_texel` exactly.

`--fractional` (default `zoom = 160`, ×2.5) compares the GPU smooth SDF frame
with the CPU ordinary nearest draw. Every changed pixel must lie in the
`±0.5 · SDF_MAX_WIDTH` (≤ one source texel) band of at least one SDF draw; the
interior is byte-identical, the band is non-empty, and the smooth area stays
within the partial-coverage band. The committed `qa/golden/sdf` set (50 frames,
including the ×2.5 `ordinary`/`sdf` pairs) is unchanged and checked with
`sdfgen golden`; the triage entry records 0 px drift.

## P7 perf and soak

The release bench (108 units, 30 samples, i9-9900K / RTX 3080 Ti) gives GPU/CPU
ratios of 0.526 at `S = 2` and 0.378 at `S = 4` in the recorded run (repeated
runs: 0.514–0.577 and 0.243–0.378) — the GPU sprite pass is not slower than the
CPU draw. The CPU cell is the CPU frame composition while the GPU cell includes
the layer uploads and the swapchain present, so the comparison is conservative.
The full table and methodology are in `docs/development/profiling.md` § "GPU
sprite pass bench".

The `--soak N` example mode presents N frames of the pass with stable resident
cache bytes (1 000 frames: 166 880 B before and after at `S = 2`). The
application soak is the release `maxgame --hd --gpu-sprites` session
(`--resolution 1280x960`) driven through the real in-game UI: the session
started and ran for 10+ minutes (about 35 000 ticks, 27 threads and 681 handles
throughout), the working set stayed in 473.5–479.6 MB and private bytes in
564.2–570.1 MB over a 30-second sample, no panic occurred and no GPU-sprite
fallback line was logged. The source-level presentation soak does not touch the
simulation, CRC or snapshot.

## Texture caches

* `SdfTextureCache` (existing) — R8 UNORM, one upload per `(sprite, frame)`.
* `SpriteIndexCache` — RGBA8 (`R = palette index / shadow level`, `A =
  coverage`), one upload per `(sprite, frame, kind)`, bounded FIFO (256).
* `PaletteLutCache` — 256×1 RGBA8, one upload per distinct
  `HdRecolorState` (team, brightness, cycle signature), bounded FIFO (64);
  `IndexPaletteLut::colors()` is the payload, already cycle-rotated on the CPU,
  so palette cycles have the CPU semantics.
* The GPU caches are only resident after `--gpu-sprites` frames;
  `HdPresenter::set_gpu_sprite_bytes` records the index-map/LUT size for
  `HdStats` and the VRAM telemetry (the decoded R8 fields stay in `sdf_bytes`).

## Gates

P0–P7 keep the simulation, CRC/snapshot and the 1:1 golden untouched
(presentation only). The manual GPU gates (skip without a window/GPU):

```sh
cd game-client
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 4
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --fractional
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --fractional --png-dir ../qa/out/gpu-sprites-ab
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --bench
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --soak 1000
```

The `gpu_sprites` example requires `sdl-from-source`: it links the vendored
SDL3 exactly like the `release-ui.bat` build (the bare `sdl` feature has no
`SDL3.lib` search path on Windows). The fractional gate writes the
owner-facing A/B frames into `qa/out/gpu-sprites-ab` (override with
`--png-dir DIR`): `sdf.png` (GPU smooth SDF), `ordinary.png` (CPU nearest
reference) and `diff.png` (per-channel absolute difference, ×8 gain).

Results on the reference adapter: integer A/B 0 differing pixels at both
scales; fractional gate 0 changed pixels outside the one-source-texel band
(859 changed pixels of 1 228 800 inside a 2 256-pixel band at `S = 2`,
0.0699 %, area delta 97.055 of 1 572 partial pixels); at `zoom = 96` the same
gate reports 428 differing pixels of 1 228 800 (0.0348 %) and 0 outside the
band; P7 bench ratios 0.526 (`S = 2`) and 0.378 (`S = 4`) in the recorded run
(repeated runs 0.514–0.577 and 0.243–0.378); soak caches stable.
`sdfgen golden` reports 50/50 frames matched, 0 px drift.

## Run diagnostics (`--gpu-sprites`)

The application reports the route state on the console and in
`logs/maxgame.log`:

* `engaged` — the GPU device exists and the sprite pass presented a frame; the
  line carries the adapter name and the sprite-instance count of the frame
  (logged once and again only when the count changes);
* `fallback (CPU)` — the route did not run: `S = 1`, a missing GPU device, a
  texture-preload error or a present error; the reason is printed and the CPU
  frame is presented.

The manual 2026-12-14 release session (`maxgame --hd --gpu-sprites` on the
RTX 3080 Ti) logged `engaged` with 18 sprite instances in the frame; a
`--gpu-sprites` run without `--hd` logged the `S = 1` fallback.
