# Presentation shaders (FXAA/SMAA/bloom/SDF)

The sources and **precompiled** `.spv` that are compiled into
`max_render::gpu_present` through `include_bytes!`. The client build needs no GLSL compiler;
`build.rs` watches these files, so a rebuilt `.spv`
really gets into the binary. The `sdf_sprite` pair and the new
`sprite_shadow`/`sprite_quad`/`sprite_over` shaders implement the raw-GPU sprite
pass of `docs/graphics/gpu-sprite-pass-design.md` (the G2 SDF contract evolved
into the instanced pass; see `docs/graphics/gpu-sprite-pass-implementation.md`).

| File | What it is |
|---|---|
| `fxaa.vert` / `fxaa.frag` | the single FXAA pass (`AaMode::Fxaa`) |
| `smaa.vert` | the shared fullscreen triangle of the three SMAA passes |
| `smaa_edge.frag` | SMAA pass 1 — edge detection (luma, point sampler) |
| `smaa_blend.frag` | SMAA pass 2 — blending weights (linear; the `AreaTex`/`SearchTex` LUTs) |
| `smaa_neighbor.frag` | SMAA pass 3 — neighbor blending |
| `smaa.hlsl` | the **reference** SMAA 1x implementation (the `SMAA_GLSL_4` branch), pulled in through `#include` |
| `SMAA_LICENSE.txt` | the reference SMAA license (MIT-like, with attribution) |
| `luts/area_tex.bin` | `AreaTex` 160×560, RG8 (179 200 B) |
| `luts/search_tex.bin` | `SearchTex` 64×16, R8 (1 024 B) |
| `bloom.vert` | the shared fullscreen triangle of the seven bloom passes |
| `bloom_bright.frag` | bloom B1/B1f — the emissive masks (fire+turquoise+fuel / flashes) + regions (§2.5) + the downscale to ¼ (`BrightParams`) |
| `bloom_blur.frag` | bloom B2/B3 — the separable Gaussian, the direction in the `BlurParams` uniform |
| `bloom_composite.frag` | bloom B4 — the additive composite of the frame and the two blurred masks (`BloomCompositeParams`, `BLOOM_FUEL`) |
| `sdf_sprite.vert` / `sdf_sprite.frag` | the instanced SDF sprite pass (`gpu-sprite-pass-design.md` §4): 64-byte `SpriteInstance`, integer-nearest source texels at every zoom, a smoothstep + `fwidth` band capped at one source texel in smooth mode (the CPU golden UV contract), silhouette / pre-recolored RGB / index + 256×1 LUT colour sources, MSDF `median()` hook; the optional ScaleFX branch (`pixelart-upscaling.md` §4) applies the index-domain corner chamfer in hard mode over a 1:1 source index map when `SpriteFrame.index.z` is `UPSCALE_SCALEFX`, with the LUT after the upscale |
| `sprite_shadow.comp` | the exact shadow compute pass: the CPU `Rgba::darken(5)` + `Rgba::mix(level)` integer formula on the current map texel, bound as a read-write storage texture (replaces the modulate blend whose rounding could not be byte-identical) |
| `sprite_quad.frag` | the plain class-B / no-field fallback: nearest index + LUT (or silhouette) with the map `A` coverage as alpha |
| `sprite_over.frag` | the alpha-over composite of the `over` map layer, sharing `fxaa.vert` |

## Regenerating SPIR-V

`glslangValidator` is required (the Vulkan SDK or the Khronos glslang release; since 16.x
the binary is called `glslang`, the flags are the same). The SMAA wrappers use
`#include "smaa.hlsl"` (`GL_GOOGLE_include_directive`), so the shader directory
is passed through `-I`.

```sh
cd game-client/crates/max_render/shaders

glslangValidator -V --target-env vulkan1.0 -o fxaa.vert.spv fxaa.vert
glslangValidator -V --target-env vulkan1.0 -o fxaa.frag.spv fxaa.frag

glslangValidator -V --target-env vulkan1.0 -I. -o smaa.vert.spv smaa.vert
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_edge.frag.spv smaa_edge.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_blend.frag.spv smaa_blend.frag
glslangValidator -V --target-env vulkan1.0 -I. -o smaa_neighbor.frag.spv smaa_neighbor.frag

# The factory-light bloom (bloom-design.md §8)
glslangValidator -V --target-env vulkan1.0 -o bloom.vert.spv bloom.vert
glslangValidator -V --target-env vulkan1.0 -o bloom_bright.frag.spv bloom_bright.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_blur.frag.spv bloom_blur.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_composite.frag.spv bloom_composite.frag

# The raw-GPU sprite pass (`docs/graphics/gpu-sprite-pass-design.md` P0)
glslangValidator -V --target-env vulkan1.0 -o sdf_sprite.vert.spv sdf_sprite.vert
glslangValidator -V --target-env vulkan1.0 -o sdf_sprite.frag.spv sdf_sprite.frag
glslangValidator -V --target-env vulkan1.0 -o sprite_shadow.comp.spv sprite_shadow.comp
glslangValidator -V --target-env vulkan1.0 -o sprite_quad.frag.spv sprite_quad.frag
glslangValidator -V --target-env vulkan1.0 -o sprite_over.frag.spv sprite_over.frag
```

SPIR-V 1.0 (`--target-env vulkan1.0`) — the minimum for Vulkan 1.0; the `-V` flag
is mandatory (SPIR-V, not OpenGL SPIR-V).

The resource order is the same for all passes (the SDL3 GPU convention): `set 2` —
fragment samplers (FXAA/SMAA edge — 1, SMAA blend — 3, bloom B1/B1f/B2/B2f —
1, bloom B4 — 3, SDF sprite — 3: `u_sdf` + `u_index` + `u_lut`,
shadow — compute `set 0` sampler, `set 1` read-write storage texture,
`set 2` uniform; quad — 2, map overlay — 1), `set 3` — the uniform block
(`BlurParams` 32 B std140, `BrightParams` **112 B** (4 int + `vec4 map[1]` + `vec4 fuel[5]`),
`BloomCompositeParams` 16 B, `SpriteFrame` 48 B: `frame`, `field`, `index`; `index.z` is the fragment-side sprite upscale mode: `0` none, `1` ScaleFX).
The exact shadow compute pass uses its own 64 B `ShadowPass` block
(`rect`, `map`, `mask`, `zoom` as `ivec4`). The instanced sprite vertex shader
takes `set 1` (`SpriteFrame`: 48 B; set 0/1 are the vertex sampler/uniform
sets, set 2/3 the fragment ones; its `frame` lane is the map size). The old G2
`SdfSpriteParams` block (`silhouette`/`mode`/`width`) is replaced by the
per-instance mode/silhouette lanes of the 64-byte `SpriteInstance`.
The bloom emissive constants
(fire `(180,100,0)`, turquoise `(20,96,132)`, flashes `(252,252,144)`,
`(252,252,0)`, `(252,168,0)`, `(252,68,0)`, fuel `(108,168,12)`,
`(92,156,8)`, `(128,184,24)`, `BLOOM_EPS` = 3/255) are duplicated in
`max_render::bloom` — that is the `bloom_tests` test lock, they may be changed only
as a pair. The mask regions (`bloom-design.md` §2.5) — `BloomRegions` in the same module:
a map-content rect for fire/turquoise/flashes and the three `BARFUEL` + `VERTFUEL` +
`SMBRFUEL` bars for fuel, normalized `[x0,y0,x1,y1]`; a tap color test
passes only inside a region of its own class.

## The SMAA LUTs

`area_tex.bin` and `search_tex.bin` — the raw bytes of the official `AreaTex.h` and
`SearchTex.h` from `iryoku/smaa` (`Textures/`). Formats: RG8 (two bytes per texel)
and R8 (one byte) respectively, row order top to bottom, as in the source
array.

Rebuilding from the source `.h` (the `areaTexBytes[]` / `searchTexBytes[]` hex arrays):

```python
import re, pathlib
def parse(path, name):
    text = pathlib.Path(path).read_text(encoding="utf-8", errors="replace")
    body = re.search(r"unsigned char " + name + r"\[\]\s*=\s*\{(.*?)\};", text, re.S).group(1)
    body = re.sub(r"/\*.*?\*/", " ", body, flags=re.S)
    return bytes(int(v, 16) for v in re.findall(r"0x([0-9a-fA-F]{1,2})", body))

pathlib.Path("area_tex.bin").write_bytes(parse("AreaTex.h", "areaTexBytes"))
pathlib.Path("search_tex.bin").write_bytes(parse("SearchTex.h", "searchTexBytes"))
```

The sizes are checked at compile time (a `const`-assert in `gpu_present`) and in
`gpu_aa_tests`: 160·560·2 = 179 200 and 64·16 = 1 024 bytes.

## Verification after regeneration

```sh
# a manual gate: Off/FXAA/SMAA + an AA-target dump for per-pixel comparison
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --dump smaa.ppm
# bloom: an A/B dump of the composite target (off vs on) and the chain cost
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --aa smaa --bloom on --dump bloom.ppm
# the pass cost at S=2/S=4 (AA and bloom; the bloom gate ≤ 0.5 ms at S=4)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
```

The gates and numbers are pinned in `docs/development/gpu-aa-design.md`,
`docs/development/bloom-design.md` and
`docs/development/profiling.md`.
