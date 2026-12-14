# GPU sprite pass — implementation notes (P0–P4)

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
   notice. Full-screen frames, menus and dialogs keep the CPU frame; this is a
   conservative first step while the P5 integer-zoom A/B gate is still ahead.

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

## Known risk for the P5 gate (shadow rounding)

The modulate shadow pipeline (`ZERO, SRC_COLOR, Add`) multiplies the destination
by a floating-point factor and round-to-nearest, while the CPU
`Rgba::darken(5)` + `Rgba::mix` path computes the level-5 darkening and the mix
in truncating integer arithmetic. A manual smoke on the reference adapter
measured a 1-level difference on some channels (for example an under colour
`(50, 60, 70)` at mask level 64 becomes `(46, 56, 65)` on the GPU while the CPU
path gives `(46, 55, 64)`). The D4 nearest-texel rule of the sprite body is
exact; the shadow modulation is not byte-identical to the CPU `mix`. The P5
integer-zoom A/B gate must either accept this one-level shadow difference, move
the shadow pre-pass to the CPU (`under` pre-pass), or replace the blend with an
integer-exact formulation. This is recorded before the gate rather than being
discovered by it.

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

P0–P4 keep the simulation, CRC/snapshot and the 1:1 golden untouched
(presentation only). The integer-zoom A/B gate of P5
(`max_render/examples/gpu_sprites.rs`) and the fractional smoothing/visual A/B of
P6 are the next phases and are **not** part of this change.
