# GPU sprite pass design — instanced SDF drawing of class-A sprites

Version 0.1 (Graphics Programmer, design) · 2026-12-14. The **design** for the
Developer (v4 Flash) of the raw-GPU sprite pass: it moves the drawing of the
class-A unit sprites (units, buildings, vehicles and ground covers) off the CPU
`RgbaBuffer` onto the SDL3 GPU (Vulkan, SPIR-V), samples the already-authored SDF
fields, and feeds the result into the existing `GpuPresenter` AA/bloom chain.

This document is the raw-GPU pass that `docs/graphics/sdf-pipeline-design.md`
§3.3/§8.3 deliberately deferred ("the future raw-GPU sprite pass"). It consumes
that document's seam — the R8 field bank, `SdfField`/`HdSdfFrame`,
`RemasterCache::resolve_field`, `SdfTextureCache` and the `sdf_sprite.vert/frag`
shader contract — and designs the pass itself: VRAM, instancing/batching, the
shader hook-up, colour blending, Z-order, fallback and the `GpuPresenter`
composite. It does **not** re-open the SDF asset decisions (D1–D10 of that
document are settled).

Guardrails inherited from `remaster-hd.md` and `sdf-integration-impact.md` §1:

1. **Presentation only.** Nothing imports or mutates `max_core`; the simulation,
   `snapshot_bytes`/`state_digest`/CRC and the golden 1:1 set do not change by a
   byte.
2. **Integer zoom stays byte-for-byte.** At `zoom = 64·k` (k a power of two) the
   GPU pass reproduces the CPU `SpriteRenderer`/`HdSpriteRenderer` silhouette
   bit-for-bit — the "HD frame == ×S nearest upscale of the 1:1 frame" invariant
   is untouched. Only the **fractional** path is allowed to differ, and only by
   the one-source-texel SDF smoothing band.
3. **`S = 1` (PixelPerfect) never enters this module.** The 1:1 golden stays the
   historical CPU `SpriteRenderer` output.
4. **Per-asset fallback.** A unit with no GPU device, no SDF field, or no index
   texture falls back to the existing CPU draw — a partial remaster still renders.

---

## 0. Key decisions (the forks the Developer must not re-litigate)

| # | Decision | Rationale |
|---|---|---|
| D1 | **One instanced pipeline family, not a shader per sprite.** A 6-vertex unit quad + a per-instance vertex buffer (64 B/instance) drives every sprite; `u_sdf`/`u_index`/`u_lut` are the only per-batch samplers. | SDL3 GPU has no per-instance texture-array sampling in scope for v1; one quad keeps the vertex input state static. |
| D2 | **Consecutive-Z batching.** Instances are emitted in the exact `draw_order_layered` order and grouped into draw calls only over *consecutive* runs of the same batch key — never re-sorted by texture. | Texture-sorted batching reorders Z across sprites and breaks occlusion (a building must cover a tank). Correctness before draw-call count. |
| D3 | **Colour via index map + a 256×1 palette LUT on the GPU** (the `remaster-hd.md` fork-1 "palette LUT on the GPU"), with the pre-recolored `u_color` texture as the compatible mode. | Palette cycles then rewrite only a 1 KiB LUT texture per frame instead of re-uploading recolored RGBA8 per cycle frame (the biggest palette-cycle risk). |
| D4 | **The hard (integer) mode computes the nearest source texel in the fragment**, sampling the field at the exact texel centre, instead of trusting a linear UV rect + `step(0.5, ·)`. | A linear interpolation over an `S×S` block drifts off the texel centres by up to a sub-texel and can flip one edge pixel at a block boundary; the explicit floor reproduces `SpriteRenderer::source_coordinate` bit-for-bit (see §4.2). |
| D5 | **The shadow is a modulate-blend pass** (`src = ZERO`, `dst = SRC_COLOR`), not an alpha-over quad. | `Rgba::darken` is `dst *= factor`; a modulate blend expresses it with one pipeline and no read-back. |
| D6 | **Class B (explosions, projectiles, trails) shares the pass** as plain textured quads (no SDF, no modulate), drawn in the same Z stream. | Class B interleaves with class A in layer 0 (torpedoes/trails) and sits above it in layers 3/5; keeping it on the CPU would break Z-order across the GPU/CPU seam. |
| D7 | **The map area is composed on the GPU: `under → sprites → over`**, then blitted into the frame, then AA/bloom. | Sprites are strictly between the terrain/grid (under) and the map overlays (over); a single CPU buffer cannot express that split around a GPU layer. |
| D8 | **The GPU path is opt-in** behind a `present_sprites` route; the CPU `draw_units` stays the default until the integer-zoom A/B gate passes on the reference machine. | Keeps the golden 1:1/HD paths byte-identical while the pass is validated. |

---

## 1. Frame flow (one command buffer per frame)

Today: the CPU draws the whole frame into `RgbaBuffer`; `GpuPresenter::present`
uploads it and runs bloom mask → AA → bloom composite → blit.

With the sprite pass, the **map area** is assembled on the GPU from three layers,
and the rest of the frame is unchanged:

```text
CPU:
  frame  = FRAMEPIC identity (×S)            // window background, no map
  under  = terrain tiles + grid overlay      // map-area sized (MAIN_MAP × S)
  over   = toggle overlays + resource icons + build markers + ghost + path
  sprites= SpriteDrawList                    // Z-ordered unit instances (no pixels)
  foreground = panels + modals (composited into `frame` by the existing code)

GPU (GpuPresenter::present_sprites):
  upload frame           -> frame_tex
  upload under           -> map_tex            (COLOR_TARGET | SAMPLER, map-sized)
  sprite pass            -> map_tex            (alpha-over / modulate, Z-ordered)
  upload over            -> over_tex
  alpha-over pass        -> map_tex            (over_tex on top of sprites)
  blit map_tex into frame_tex at MAIN_MAP × S  (Filter::Nearest)
  bloom mask -> AA -> bloom composite -> blit frame_tex -> swapchain
```

Fullscreen mode (no chrome) is the same flow with `map_rect = whole frame`.

`GpuPresenter::present` (the existing entry point) stays byte-for-byte for
`aa = Off` + `bloom = off` (the Canvas path) and for the CPU-drawn map; the
sprite pass is an **additional** entry point, not a modification of the existing
one.

---

## 2. VRAM: sprite textures and SDF fields

### 2.1 SDF fields — reuse `SdfTextureCache` (exists)

`gpu_present/sdf.rs` already uploads each R8 UNORM field once, keyed by
`SdfTextureKey { sprite: u16, frame: u16 }`, bounded at 256 entries, `ClampToEdge`
linear sampler. The sprite pass calls `GpuPresenter::ensure_sdf_texture(key,
frame.field())` exactly as documented in `sdf-pipeline-design.md` §3.3. No change.

### 2.2 Index maps — new `SpriteIndexCache`

The HD index map (`HdIndexMap`, RGBA8 where `R` = palette index, `A` = coverage)
is the colour source for the GPU-LUT path (D3). It has **no recolor dependency**,
so like the field it is uploaded once per `(sprite, frame)`:

```rust
// max_render/src/gpu_sprites/textures.rs

/// Key of an uploaded index map: (sprite bank id, frame index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndexTextureKey { pub sprite: u16, pub frame: u16 }

/// Bounded cache of uploaded RGBA8 index maps (R=index, A=coverage), one per
/// (sprite, frame). Mirrors SdfTextureCache; evicts the oldest entry past `limit`.
pub struct SpriteIndexCache {
    entries: HashMap<IndexTextureKey, FrameTexture>,
    order: VecDeque<IndexTextureKey>,
    limit: usize,
}

impl SpriteIndexCache {
    pub const DEFAULT_LIMIT: usize = 256;
    pub fn ensure(&mut self, device: &Device, key: IndexTextureKey,
                  map: &HdIndexMap) -> Result<&Texture<'static>, GpuPresentError>;
    pub fn resident_bytes(&self) -> usize;   // W*H*4 per resident map
}
```

For class-B sprites and class-A frames without an HD index map, the **1:1 source
frame** is the fallback index source: upload the source sheet frame as an RGBA8
index map (index in `R`, coverage `255`/`0` in `A`) once per `(sprite, frame)`.
This is the per-asset fallback inside the GPU path and reuses the same
`IndexTextureKey`.

### 2.3 Palette LUT — `PaletteLutTexture`

The 256-entry `IndexPaletteLut` (already computed on the CPU as
`palette[brightness[team[index]]]` with cycles applied) is uploaded as a
**256×1 RGBA8** texture, one per distinct recolor state on screen:

```rust
/// Identity of one palette LUT: the recolor state (team, brightness, cycle frame).
pub type PaletteLutKey = HdRecolorState;

/// Uploads a 256×1 RGBA8 palette LUT for a recolor state (1 KiB). The LUT is
/// rebuilt and re-uploaded every frame: the cycle frame changes 2–10×/s and a
/// 1 KiB upload per distinct state per frame is negligible (≤ a few dozen KiB).
pub struct PaletteLutCache {
    textures: HashMap<PaletteLutKey, FrameTexture>,   // capped, e.g. 64
    // ... bounded FIFO ...
}
```

The GPU pass resolves, per batch, the LUT of the batch's recolor state and binds
it at `set = 2, binding = 2`. `IndexPaletteLut::colors()` (256 `Rgba`) is the
upload payload, already cycle-rotated on the CPU (the same snapshot the 1:1
`SpriteRenderer` uses) — the palette-cycle semantics are therefore **identical to
the CPU path** and the LUT rewrite replaces the per-cycle recolored-texture
re-upload.

### 2.4 VRAM accounting

`HdStats` gains `gpu_sprite_bytes` (resident index maps + LUTs, summed with the
existing `sdf_bytes`) so the R0 quota (`105 MiB` at `S = 2`, `420 MiB` at `S = 4`)
stays the single gate. The recolored-texture cache (`HdSpriteCache`) is **not**
used by the GPU-LUT path and its `cache_bytes` contribution shrinks accordingly.

---

## 3. The draw pass: instancing and batching

### 3.1 Instance record

One 64-byte instance per sprite draw (16 `f32`, std140-aligned):

```rust
// max_render/src/gpu_sprites/instance.rs

/// One sprite draw in the instanced pass (64 bytes, `#[repr(C)]`).
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct SpriteInstance {
    /// Destination rect in frame pixels: x0, y0, x1, y1.
    pub rect: [f32; 4],
    /// Linear UV rect for the smooth path (texel-centred corners): u0, v0, u1, v1.
    pub uv: [f32; 4],
    /// x: colour source (0 = silhouette, 1 = pre-recolored texture, 2 = index+LUT);
    /// y: edge mode (0 = hard/nearest, 1 = smooth SDF); z, w: unused.
    pub mode: [f32; 4],
    /// Silhouette RGBA (team colour), used when mode.x == 0.
    pub silhouette: [f32; 4],
}
```

Vertex buffers:

- **Slot 0 (vertex rate, static, 6 vertices):** `a_corner` (vec2) — the two unit
  triangles `(0,0)(1,0)(1,1)` / `(0,0)(1,1)(0,1)`. Created once; no index buffer.
- **Slot 1 (instance rate, `VertexInputRate::Instance`, `instance_step_rate = 1`):**
  the `SpriteInstance` stream, uploaded per frame from a transfer buffer.

Vertex input state (SPIR-V locations):

| location | attribute | slot | rate |
|---|---|---|---|
| 0 | `a_corner` (vec2) | 0 | vertex |
| 1 | `i_rect` (vec4) | 1 | instance |
| 2 | `i_uv` (vec4) | 1 | instance |
| 3 | `i_mode` (vec4) | 1 | instance |
| 4 | `i_silhouette` (vec4) | 1 | instance |

Draw: `bind_vertex_buffers(0, [quad, instances])` then
`draw_primitives(6, instance_count, 0, 0)`.

### 3.2 Primitive kinds and pipelines

Three pipelines, one shared instanced vertex shader, three fragment shaders:

| kind | fragment | blend (colour / alpha) | sampler set 2 |
|---|---|---|---|
| `Shadow` | `sprite_shadow.frag` | `(ZERO, SRC_COLOR, Add)` / `(ZERO, ONE, Add)` | b0 = shadow mask (R8) |
| `Sdf` | `sdf_sprite.frag` | `(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, Add)` / `(ONE, ONE_MINUS_SRC_ALPHA, Add)` | b0 = SDF field, b1 = index/colour, b2 = LUT |
| `Quad` | `sprite_quad.frag` | same as `Sdf` | b1 = index/colour, b2 = LUT |

`Shadow` is a modulate (darken) pass; `Sdf` and `Quad` are straight-alpha-over
passes. All three share the same instance buffer and the same Z-ordered stream;
the render pass switches pipelines when the kind changes (the blend state is a
pipeline property, so the switch is mandatory at a `Shadow ↔ body` boundary).

### 3.3 Batch key and consecutive-Z grouping

The batch key is the set of textures a draw binds, plus the recolor state:

```rust
/// Everything that changes a pipeline's bound samplers mid-pass.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatchKey {
    Shadow { mask: IndexTextureKey },
    Sdf { sdf: SdfTextureKey, index: IndexTextureKey, lut: PaletteLutKey },
    Quad { index: IndexTextureKey, lut: PaletteLutKey },
    Silhouette { sdf: SdfTextureKey },   // Sdf with mode.x == 0
}
```

The emitter writes instances in `draw_order_layered` order. The presenter walks
that order and starts a new draw call **only when the batch key changes**; it
never sorts by key. Draw calls = number of key *runs* in the Z stream, bounded by
the on-screen sprite count (a few hundred) — fine for Vulkan on a 60 fps budget.

---

## 4. Shader hook-up

The shipped `sdf_sprite.frag` (G2) is evolved, not replaced: the coverage math,
the `median()` MSDF hook and the hard/smooth modes are kept; only the colour
sources grow to three, and the hard mode gains the exact-nearest sample.

### 4.1 Vertex shader (`sdf_sprite.vert`, instanced)

```glsl
#version 450
// Instanced SDF sprite vertex shader. A 6-vertex unit quad + per-instance rect.
layout(set = 0, binding = 0) uniform SpriteFrame {
    vec4 frame;   // xy = frame size in pixels (640·S, 480·S); zw = (0, 0)
    vec4 field;   // xy = field/index size in source texels (W, H); zw = (k, 0)
                  //      k = zoom / 64 (integer) — the nearest-texel divisor
} u_frame;

layout(location = 0) in vec2 a_corner;        // vertex rate
layout(location = 1) in vec4 i_rect;          // instance rate: x0,y0,x1,y1
layout(location = 2) in vec4 i_uv;            // instance rate: u0,v0,u1,v1
layout(location = 3) in vec4 i_mode;          // instance rate: color src / edge
layout(location = 4) in vec4 i_silhouette;    // instance rate: rgba

layout(location = 0) out vec2  v_uv;
layout(location = 1) out vec2  v_pixel;
layout(location = 2) out vec4  v_rect;
layout(location = 3) out flat vec4 v_mode;
layout(location = 4) out flat vec4 v_silhouette;

void main() {
    vec2 p = mix(i_rect.xy, i_rect.zw, a_corner);
    vec2 ndc = (p / u_frame.frame.xy) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, 1.0 - ndc.y, 0.0, 1.0);   // SDL3 GPU viewport flip
    v_uv = mix(i_uv.xy, i_uv.zw, a_corner);
    v_pixel = p;
    v_rect = i_rect;
    v_mode = i_mode;
    v_silhouette = i_silhouette;
}
```

### 4.2 Fragment shader (`sdf_sprite.frag`) — hard mode is exact-nearest

```glsl
#version 450
layout(set = 0, binding = 0) uniform SpriteFrame { vec4 frame; vec4 field; } u_frame;
layout(set = 2, binding = 0) uniform sampler2D u_sdf;    // R8 UNORM, linear
layout(set = 2, binding = 1) uniform sampler2D u_index;  // RGBA8: R=index, A=coverage
layout(set = 2, binding = 2) uniform sampler2D u_lut;    // RGBA8 256x1 palette

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec2 v_pixel;
layout(location = 2) in vec4 v_rect;
layout(location = 3) in flat vec4 v_mode;
layout(location = 4) in flat vec4 v_silhouette;
layout(location = 0) out vec4 o_color;

const float COLOR_SILHOUETTE = 0.0, COLOR_TEXTURE = 1.0, COLOR_INDEX_LUT = 2.0;
const float EDGE_HARD = 0.0, EDGE_SMOOTH = 1.0;
const float CONTOUR = 0.5, SPREAD = 8.0;

// The nearest source texel of a fragment, bit-identical to
// SpriteRenderer::source_coordinate at integer zoom: src = dest * 64 / zoom.
// `u_frame.field.z == zoom / 64` (integer, power of two), so `rel / k` is exact
// and `floor` reproduces the integer division; the +0.5 half-pixel is absorbed.
vec2 nearest_texel() {
    vec2 rel = v_pixel - v_rect.xy;
    return floor(rel / u_frame.field.z);
}

float coverage() {
    float sd;
    if (v_mode.y == EDGE_HARD) {
        vec2 src = nearest_texel();
        vec2 uv = (src + 0.5) / u_frame.field.xy;   // exact texel centre
        sd = texture(u_sdf, uv).r;                  // linear at a centre = verbatim
        return step(CONTOUR, sd);
    }
    sd = texture(u_sdf, v_uv).r;                    // linear at the interpolated uv
    float w = max(fwidth(sd), 1.0 / 255.0);
    w = min(w, 1.0 / (2.0 * SPREAD));
    return smoothstep(CONTOUR - 0.5 * w, CONTOUR + 0.5 * w, sd);
}

vec3 color() {
    if (v_mode.x == COLOR_SILHOUETTE) return v_silhouette.rgb;
    vec2 src = nearest_texel();
    vec2 uv = (src + 0.5) / u_frame.field.xy;       // nearest, never filtered
    if (v_mode.x == COLOR_INDEX_LUT) {
        float idx = texture(u_index, uv).r;         // palette index
        return texture(u_lut, vec2((idx * 255.0 + 0.5) / 256.0, 0.5)).rgb;
    }
    return texture(u_index, uv).rgb;                // COLOR_TEXTURE (pre-recolored)
}

void main() {
    float alpha = coverage();
    o_color = vec4(color(), alpha);                 // straight alpha over
}
```

Notes for the Developer:

- **Hard mode is exact by construction (D4).** `nearest_texel` uses the same
  integer formula as `sprite_atlas::source_coordinate`; `u_frame.field.z = zoom/64`
  is a power of two, so `rel/k` is exact in f32 and `floor` never flips a boundary
  pixel. This is what makes the integer path byte-for-byte with the CPU, and it
  supersedes the G2 note that relied on a linear UV rect landing on texel centres.
- **Colour is never filtered.** The index/colour texture is sampled at the nearest
  texel centre; the SDF alpha alone carries the edge. Filtering the palette index
  would blend indices (wrong colours) and filtering RGB would bleed team colours.
- **`u_lut` index is `idx * 255`**, not `idx * 256`, because the 256×1 LUT row
  stores entry `e` at `u = (e + 0.5)/256`; the CPU must round-trip `Rgba` exactly.
- **MSDF forward-compat** keeps the `median()` hook from the shipped shader; the
  `coverage()` `texture(u_sdf, ·).r` read is the single place a future
  `rgb8_snorm` field changes.

### 4.3 `sprite_shadow.frag` (modulate) and `sprite_quad.frag` (plain)

- `sprite_shadow.frag` samples the shadow mask (`R` = darkening level) at the
  nearest texel and outputs `factor = 1.0 - level/255.0 * (1.0 - DARKEN)`, where
  `DARKEN = 5.0*32.0/224.0` (the `Rgba::darken(SHADOW_BRIGHTNESS_LEVEL)` factor),
  RGB = `factor`, A = 1. The modulate blend (`ZERO`, `SRC_COLOR`) yields
  `dst *= factor`, exactly `draw_shadow_scaled`'s
  `color.mix(color.darken(5), level)`.
- `sprite_quad.frag` outputs `vec4(lut[index], coverage)` sampled from the index
  map at the nearest texel — the plain class-B / no-field class-A fallback, alpha
  over. It is the GPU equivalent of `draw_texture_scaled` (nearest, coverage = the
  index map `A` channel).

### 4.4 SPIR-V

Compiled once with `glslangValidator` to SPIR-V 1.0 and embedded via
`include_bytes!`, exactly like the FXAA/SMAA/bloom shaders (`shaders/README.md`
documents the regeneration commands). The build never compiles GLSL.

---

## 5. Z-order

`draw_units` already computes, per unit, `unit_draw_layer` (layer/sub-layer from
`render/layers.rs`) and sorts by `draw_order_layered` — the key
`(layer, sub_layer, y, x)`. The GPU emitter reuses that order **verbatim**:

- For each unit in `draw_order_layered` order, emit the shadow instance then the
  body instance(s) (connector frames, then turret), preserving the
  `draw_unit_scaled` shadow→body order per unit.
- The `under` (terrain/grid) is below all sprites; the `over` (toggle/resource/
  build/ghost/path) is above all sprites — exactly the current `draw_map_hd`
  sequence, with the sprite layer peeled out between the grid and the overlays.

No new Z logic is introduced; the existing `DrawLayer`/`draw_order_layered`
contract is the single source of truth (D2's consecutive-Z grouping never
re-sorts it).

---

## 6. CPU emitter (`max_app`) and structures

`draw_units` is split into an **emitter** (computes anchors/frames/zoom/colour and
fills a `SpriteDrawList`) and a **CPU fallback** (the existing draw path). The
frame-index, team, brightness, cycle-frame and angle resolution is shared with
`draw_unit_sprites_with_animation` and `draw_unit_sprites_with_animation_hd`
unchanged — only the pixel-writing is replaced.

```rust
// max_app/src/render/sprites.rs (additions)

/// One resolved unit-sprite draw the GPU pass will execute.
pub struct SpriteDraw {
    pub prim: SpritePrim,             // Shadow | Sdf | Quad
    pub rect: (i32, i32, i32, i32),   // dest rect in frame pixels (ulx, uly, x1, y1)
    pub sdf: Option<(u16, u16)>,      // (sprite id, frame) when prim == Sdf
    pub index: (u16, u16),            // (sprite id, frame) of the index map
    pub mode: SdfEdgeMode,            // Hard (integer zoom) | Smooth (fractional)
    pub color: ColorSource,           // Silhouette(Rgba) | IndexLut(HdRecolorState) | Texture(HdSpriteKey)
}

/// The Z-ordered unit-sprite layer of one frame.
pub struct SpriteDrawList {
    pub draws: Vec<SpriteDraw>,       // in draw_order_layered order
}
```

The emitter walks the same visible/`presented_visible`/`hull_sprite_drawn`
filtering as `draw_units`, resolves `image_base`/`body_angle`/`animation`/
`connectors`/`turret` identically, and for each resolved frame:

- **Silhouette** (`is_silhouette_zoom(zoom)`): `prim = Sdf`, `color = Silhouette`,
  the team colour from `Gfx_TeamColorIndexBase` (the same value
  `draw_frame_silhouette_scaled` paints).
- **Class A with a field** (`bank.sdf_frame(i).is_some()`): `prim = Sdf`, `mode`
  from whether `zoom % 64 == 0` (`Hard`) or not (`Smooth`).
- **Class A without a field / class B**: `prim = Quad`.
- **Shadow** (`shadow_at(i)` / `hd_shadow(i)`): a `Shadow` draw before the body,
  with the `shadow_render_offset` shift (the exact `draw_unit_scaled` geometry).

The geometry (rect, uv, k) is computed with the **existing** pure helpers so the
GPU and CPU paths cannot diverge:

```rust
// Reused verbatim from sprite_atlas.rs / hd_sprites.rs:
let (ulx, uly) = (anchor.0 - scale_pixels(hot.0, zoom), anchor.1 - scale_pixels(hot.1, zoom));
let (w, h) = (scale_length(frame.w, zoom), scale_length(frame.h, zoom));
// SDF field is authored 1:1, so its dest rect uses the 1:1 length rule, NOT hd_length:
let rect = (ulx, uly, ulx + w, uly + h);
let uv = (0.5 / W, 0.5 / H, 1.0 - 0.5 / W, 1.0 - 0.5 / H);   // texel-centred corners
let k = zoom / 64;                                            // nearest-texel divisor (u_frame.field.z)
```

---

## 7. `GpuPresenter` integration

```rust
// max_render/src/gpu_present.rs / gpu_sprites.rs (additions)

impl GpuPresenter {
    /// The GPU map/sprite route: under → sprites → over → frame blit → AA/bloom.
    ///
    /// `frame` is the full window frame (FRAMEPIC + foreground UI, no map);
    /// `under`/`over` are map-area-sized layers; `sprites` is the Z-ordered
    /// instance list; `map_rect` is the map area in frame pixels (MAIN_MAP × S).
    pub fn present_sprites(
        &mut self,
        window: &Window,
        frame: &RgbaBuffer,
        under: &RgbaBuffer,
        over: &RgbaBuffer,
        sprites: &SpriteDrawList,
        map_rect: (i32, i32, i32, i32),
        geometry: ScreenGeometry,
    ) -> Result<(), GpuPresentError>;

    /// The sprite-pass textures/pipelines, built lazily on the first GPU sprite frame.
    fn ensure_sprite_pass(&mut self, map_w: u32, map_h: u32) -> Result<(), GpuPresentError>;

    /// Emits the Z-ordered sprite draws into `map_tex` (alpha-over / modulate).
    fn sprite_passes(
        &self,
        command_buffer: &CommandBuffer,
        sprites: &SpriteDrawList,
        map_tex: &FrameTexture,
    ) -> Result<(), GpuPresentError>;
}
```

Pipeline construction follows `device.rs`: one instanced `GraphicsPipeline` per
primitive kind, `ColorTargetDescription` with the per-kind `ColorTargetBlendState`,
`VertexInputState` with the two `VertexBufferDescription`s (slot 0 vertex-rate,
slot 1 instance-rate). The `map_tex` target is `COLOR_TARGET | SAMPLER`,
`FRAME_FORMAT` (RGBA8), `LoadOp::LOAD` for the sprite pass (it draws over the
uploaded `under`) and `CLEAR` only where a stage needs it.

The `last_upload` frame-cache optimization carries over: when the `under` bytes,
the `SpriteDrawList` (hashable) and the palette-cycle signature are all unchanged,
the sprite pass and the AA passes are skipped and only the blit repeats (the
presenter's existing "identical frame" shortcut, now keyed on the sprite inputs
too).

Telemetry: add `"sprites"` to `FRAME_STAGES` (Ar10/R8) so the CPU cost of the
sprite command recording is exported alongside `upload`/`fxaa`/`smaa`/`bloom`/
`blit`.

---

## 8. Fallback

Ordered, per-frame, per-asset:

1. **No GPU device** (Vulkan missing, surface claim fails) → the whole frame is
   the existing CPU path; `present` (not `present_sprites`) runs, `aa = Off` +
   `bloom = off` stays the Canvas path.
2. **No SDF field / no HD index map for a frame** → `prim = Quad` with the 1:1
   source index map (uploaded once); the sprite still draws on the GPU, byte-exact
   at integer zoom (nearest + coverage).
3. **No sprite data at all** (`MASTER`, a type without a body resource) → the
   existing team-marker CPU draw, as today.
4. **`S = 1` (PixelPerfect)** → never enters this module; `render_frame` stays
   byte-for-byte.

The CPU `SpriteRenderer`/`HdSpriteRenderer` remain the golden reference and the
last-resort fallback; they are not deleted.

---

## 9. Phases (implementation plan for the Developer)

1. **P0 — skeleton + shaders.** `gpu_sprites` module (empty), the instanced
   `sdf_sprite.vert`/`.frag`, `sprite_shadow.frag`, `sprite_quad.frag` + SPIR-V.
   `gpu_sprites` compiles under the `sdl` feature only.
2. **P1 — instance buffer + pipelines.** `SpriteInstance`, the static quad buffer,
   the per-frame instance upload, the three pipelines and their blend states; a
   unit test for the 64-byte `#[repr(C)]` layout and the blend-state enums.
3. **P2 — the emitter.** Split `draw_units`; produce `SpriteDrawList` and keep the
   CPU draw as the `else` branch. Pure (`max_core`-free) unit tests over the
   existing 93-type fixture prove the emitter resolves the same frames/anchors as
   `draw_unit_sprites_with_animation`.
4. **P3 — `present_sprites` composite.** The `under → sprites → over → blit →
   AA/bloom` command sequence in `gpu_present`; `ensure_sprite_pass`; telemetry
   stage.
5. **P4 — texture caches.** `SpriteIndexCache` + `PaletteLutCache`; VRAM
   accounting in `HdStats`.
6. **P5 — integer-zoom A/B gate.** `max_render/examples/gpu_sprites.rs`
   (`--scale 2|4`, `--dump`) renders the same scene through the CPU draw and the
   GPU sprite pass and asserts byte-for-byte equality at integer zoom, headless-
   skipped without a GPU (the `gpu_aa` example's methodology). This gate must be
   green before the opt-in flag flips default.
7. **P6 — fractional smoothing.** Enable `SdfEdgeMode::Smooth` at fractional zoom;
   visual A/B (User agent) and a `--dump` PPM comparison of the one-texel band.
8. **P7 — perf + soak.** `hd_sprite_bench` (fps not worse than the CPU path at the
   same `S`), VRAM/quota soak; record in `docs/development/profiling.md` (HR-5.3).

Each phase is one conventional commit (see §13).

---

## 10. Tests and gates

By type per `docs/development/test-organization.md`:

- **Unit (`#[cfg(test)]`):** `SpriteInstance` layout/alignment; batch-key grouping
  (consecutive-Z, never re-sorted); `nearest_texel` vs
  `sprite_atlas::source_coordinate` over every `(dest, zoom, W)` in the fixture;
  the shadow `factor` formula vs `Rgba::darken`.
- **Integration (`tests/`, GPU required, skipped headless):** the byte-for-byte
  integer-zoom A/B (CPU `RgbaBuffer` vs GPU read-back) over the class-A fixture;
  the fractional edge stays within the one-source-texel band.
- **Golden/CRC (`qa/`):** unchanged — the GPU pass is presentation and does not
  touch `snapshot_bytes`/`state_digest`/the 1:1 golden.
- **Presentation gates (`max_app/tests/hd_presentation.rs`):** extended so the
  GPU-sprite HD frame at integer zoom still equals the nearest `×S` upscale of the
  1:1 frame (`hd_unit_sprites_equal_the_upscaled_1to1_drawing`).

---

## 11. Volume estimate

| Scope | Files | ≈LOC (non-test) |
|---|---|---|
| `gpu_sprites` (instance, batch, textures, pass) | 4–5 (`max_render/src/gpu_sprites/*.rs`) | ~900 |
| shaders (`sdf_sprite` instanced, `sprite_shadow`, `sprite_quad`) + SPIR-V | 6 + `.spv` | ~180 |
| `gpu_present` edits (present_sprites, ensure, telemetry stage) | 2 | ~350 |
| `max_app` emitter (split of `draw_units`) | 2 (`render/sprites.rs`, `render/units.rs`) | ~400 |
| `HdStats`/`hd.rs` VRAM accounting | 2 | ~60 |
| example `gpu_sprites.rs` + bench | 2 | ~300 |
| **Total (implementation, before tests)** | ~17 files | **~2200** |

Note `max_render/src/gpu_present.rs` is already 680 lines; the new code goes into
child modules to stay under the HR-2.2 800-line bound per file.

---

## 12. Risks

1. **Palette cycles (highest).** The cycle frame changes 2–10×/s. Mitigated by
   D3 (GPU LUT): only a 1 KiB LUT is rewritten per distinct state per frame; the
   recolored-texture re-upload path is removed. Residual risk: LUT upload ordering
   vs the cycle clock must use the same `rotate_palette` snapshot the 1:1 path
   uses, or beacons blink out of phase in HD.
2. **Integer-zoom byte-exactness.** The hard path is exact only because the
   fragment reproduces `source_coordinate` with a power-of-two divisor (D4).
   A regression to a linear UV rect + `step` would flip one edge pixel at block
   boundaries. The P5 A/B gate is the guard.
3. **Z-order under batching.** Any future "sort by texture" optimization reorders
   sprites and breaks occlusion. D2 forbids it; the P2 tests lock the Z order.
4. **The CPU↔GPU composite seam (D7).** The `under`/`over` split of `draw_map_hd`
   is the largest non-shader refactor and the most likely place to reintroduce a
   byte difference (e.g. a `LOAD` vs `CLEAR` off-by-one at the map edges). The
   integer-zoom A/B gate must cover the full map, not just one sprite.
5. **VRAM.** Index maps (RGBA8 ×S) are the same size as the CPU recolor cache it
   replaces; the LUTs are negligible. The R0 quota is unchanged but the accounting
   moves (`cache_bytes` → `gpu_sprite_bytes`); a miscount silently shifts the
   quota gate.
6. **Determinism of the GPU result.** Vulkan rasterization of two triangles and an
   exact `f32` `floor` are deterministic on one adapter, but the *adapter* is the
   player's choice. The golden is still the CPU frame; the GPU frame is
   presentation-only and is not fed into any CRC. The P5 gate runs on the
   reference adapter, not in headless CI.
7. **`u_lut` index rounding.** `idx * 255` vs `idx * 256` (the 0.5-texel inset)
   is a one-line bug that recolors every sprite. Covered by a unit test against
   `IndexPaletteLut::color`.

---

## 13. Commit

One commit per phase, Conventional Commits, EN imperative (HR-4.4/HR-5.4):

```
feat(graphics): add GPU sprite pass design
feat(gpu-sprites): add instanced SDF sprite pipeline and texture caches
feat(gpu-sprites): emit Z-ordered sprite draw list from draw_units
feat(gpu-sprites): composite the sprite layer into the AA/bloom frame
```

---

## 14. R0–R7 mapping

- **R0** — VRAM: the sprite pass reuses the R0 quota; `HdStats.gpu_sprite_bytes`
  and the `sprite_bench` re-measure it (§2.4, §12.5).
- **R4** — the GPU pass is the R4 "fork 1 palette LUT on the GPU" actually
  shipped: index-domain recolour via `u_index` + `u_lut` replaces the CPU recolor
  cache on the GPU path (D3); the CPU `HdSpriteRenderer` stays as fallback.
- **R7** — mode switch and DoD: the pass is opt-in (D8), `S = 1` never enters it,
  and the integer-zoom byte-for-byte gate extends the R7 golden
  (`hd_unit_sprites_equal_the_upscaled_1to1_drawing`) to the GPU path (§10).
- **Post-R7 raw GPU backend (`remaster-hd.md` fork 2)** — this pass is that
  phase's first milestone; the map-compositor split (D7) is the seam the later
  terrain/UI GPU phases build on.

---

## 15. Open items for the owner (do not decide silently)

1. **Activation default (D8).** The design keeps the CPU path the default until
   the P5 gate passes on the reference adapter. Confirm whether the GPU sprite
   pass should auto-enable (and under which flag, e.g. `--gpu-sprites`) once the
   gate is green, or stay opt-in.
2. **`COLOR_TEXTURE` (pre-recolored) support.** The shader keeps the G2
   pre-recolored `u_color` mode for compatibility; the GPU path recommends the
   index+LUT mode (D3). Confirm whether the recolored `HdSpriteCache` can be
   deprecated on the GPU path, or must remain for a future non-index texture.
3. **Shadow on the GPU (D5).** Shadows are drawn by the sprite pass (modulate) so
   Z-order holds. If the owner prefers keeping shadows on the CPU (they darken the
   terrain), the `under` layer must include a shadow pre-pass — confirm the split.

---

## Reference summary

`docs/graphics/sdf-pipeline-design.md` (G1–G5), `docs/graphics/sdf-*.md`
(classification, spec, integration), `docs/development/remaster-hd.md` (R0–R7,
fork 1/2), `docs/development/gpu-aa-design.md`, `docs/development/bloom-design.md`;
`max_render/src/gpu_present*.rs`, `max_render/src/hd_sprites*.rs`,
`max_render/src/sprite_atlas.rs`, `max_render/src/viewport.rs` (DrawLayer/
`draw_order_layered`), `max_render/shaders/sdf_sprite.*`,
`max_app/src/render/{units,screen,sprites,layers}.rs`, `max_app/src/hd.rs`;
the `sdl3` GPU surface in `vendor/sdl3-fork/src/sdl3/gpu/` (vertex buffers,
`draw_primitives`/`draw_indexed_primitives`, `ColorTargetBlendState`,
`push_*_uniform_data`, `set_scissor`).
