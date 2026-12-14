# SDF pipeline design — build-time generator, runtime shader, integration, tests

Version 0.1 (Graphics Programmer, design) · 2026-12-14. The **design** for the
Developer (v4 Flash) of the signed-distance-field layer of class-A sprites. The
specs this design fixes come from the Analyst's four documents under
`docs/graphics/sdf-*.md` (`sdf-asset-spec.md`, `sdf-sprite-classification.md`,
`sdf-tooling-analysis.md`, `sdf-integration-impact.md`); the code facts come from
`docs/development/remaster-hd.md`, `docs/development/hd-art-production.md`,
`max_render/src/hd_sprites*`, `max_render/src/sprite_atlas.rs`,
`max_render/src/gpu_present.rs` and `max_assets/src/remaster.rs`.

The framing guardrail is the one from `sdf-integration-impact.md` §1: **the SDF
is an additive presentation layer.** `S = 1` (PixelPerfect) and the integer `×S`
HD path never sample the field; the byte-for-byte golden and the
"HD frame == ×S nearest upscale of the 1:1 frame" invariant are untouched. The
field is consumed only by the future raw-GPU path at fractional scale and by the
team-colour silhouette mode. This design wires the **asset, the loader, the VRAM
cache and the shader contract** so that the future pass has nothing to guess; it
does **not** ship the raw-GPU sprite pass itself (that stays a post-R7 phase, per
`remaster-hd.md` fork 2).

---

## 0. Key decisions (the forks the Developer must not re-litigate)

| # | Decision | Rationale |
|---|---|---|
| D1 | **Monochrome SDF, 1 channel, R8 UNORM.** No MSDF for v1. | Pixel-art corners are 90° pixel steps; MSDF preserves smooth *vector* corners only (`sdf-tooling-analysis.md` §3). |
| D2 | **Field authored at 1:1 source resolution, spread 8 px.** Rejected: 64×64-for-128×128. | A half-res field erodes 1-px pixel-art features (`sdf-asset-spec.md` §2). |
| D3 | **Signed-distance convention: `inside > 0`, `outside < 0`; normalized `q = round((d + 8)/16 · 255)`, `0.5` = contour.** | Matches G4 (`> 0.5` inside, `< 0.5` outside) and `sdf-asset-spec.md` §2/§5. |
| D4 | **Two-pass 8SSEDT (Felzenszwalb–Huttenlocher squared EDT), single-threaded, `f64`.** | Deterministic, pinned in `qa/tools/` via `Cargo.lock` (`sdf-tooling-analysis.md` §5); `f64` avoids f32 cross-platform drift; `thread_count = 1` removes scheduling from the output. |
| D5 | **`sdf_sprite_<RES>_<FRAME:03>_x1`** — the field is emitted **once at `x1`**, not triplicated at `x1/x2/x4`. | The field is scale-independent (1:1). The `x<S>` suffix is kept in the tag grammar for namespace uniformity, but v1 writes only `x1`; emitting three byte-identical copies of the same field would triple storage for zero benefit. A future per-scale field (e.g. an MSDF at ×2) re-enables the scale suffix. |
| D6 | **The field carries coverage only; colour stays in the index channel.** | Colour = `palette[brightness[team[index]]]` + cycles, recolored on the CPU exactly as today (`sdf-integration-impact.md` §2). |
| D7 | **Transport = R8 UNORM KTX2 + Zstandard, lossless.** Reused from `remaster-encode`'s `Codec::Rgba` path, generalized to one channel. | A lossy ETC1S/UASTC pass would shift distances (`sdf-asset-spec.md` §2). |
| D8 | **The field is consumed by a linear `ClampToEdge` sampler; the hard threshold is exact at integer texel centres.** | Linear sampling at a texel centre returns the texel value verbatim, so one sampler serves both the hard (integer) and smooth (fractional) modes. |
| D9 | **SDF never introduces runtime booleans or hole masks.** Destruction stays a sprite swap (`sdf-integration-impact.md` §3). | |
| D10 | **No outlines/glow in v1.** The 8 px spread is for edge anti-aliasing only (`sdf-asset-spec.md` §6). | |

---

## 1. G1 — build-time generator (`sdfgen`)

A new Cargo project `qa/tools/sdfgen/` (its own `Cargo.lock`, committed — the
same determinism posture as `qa/tools/remaster-encode` and `qa/tools/art-bank`).
It links `max_assets` by path so the coverage mask it consumes is decoded by the
**same decoder the renderer uses** — bit-exact with `COVERAGE_CHANNEL`
(`max_assets::sprite::decode_sprite`, `max_assets::res::ResArchive`).

### 1.1 Input — the 1:1 coverage mask

The generator's input is the **coverage mask of the 1:1 source frame**: for
`sprite::decode_sprite(MAX.RES.read(<RES>))?`, frame `i`, the mask is
`frame.pixels[y * w + x].is_some()` (`true` = covered/opaque, `false` =
transparent). This is exactly the `A` channel `max_render::hd_sprites` reads as
`COVERAGE_CHANNEL`, so the SDF contour is, by construction, the drawn silhouette.

The task names the input "`game-assets/sources`"; no such directory exists today.
This design introduces the frozen coverage-mask source bank at
`game-assets/hd/sdf-sources/` (a more specific name consistent with the existing
`hd/sources_x<S>` convention, and the "sources" the task refers to):

```text
game-assets/hd/sdf-sources/            # committed, one 8-bit grayscale PNG per class-A frame
  sdf_sprite_TANK_000_x1.png
  sdf_sprite_TANK_001_x1.png
  ...
game-assets/hd/sdf/                    # generated, committed (deterministic, small)
  sdf_sprite_TANK_000_x1.ktx2
  ...
  sdf-manifest.json
game-assets/hd/meta/
  sdf-recipe.json                      # spread=8, resolution=1:1, algorithm, zstd level, tool versions
  sdf-sources.sha256                   # freeze list of every coverage PNG (sha256sum format)
```

The PNG intermediate exists for the same reason as `art-bank`'s `sources_x*`:
it is the **frozen, hashable source** the determinism gate re-derives from, and it
is what an artist inspects (a 1-bit-ish mask, `255` = covered, `0` = transparent).
The PNG round-trip is lossless for an 8-bit grayscale mask.

Class-A scope (`sdf-sprite-classification.md` §3): the **80** body-resource
`UnitType`s, frames = hull (805) + turret (118) + firing (224) + connector (188),
plus the class-A ground-cover frames; `MASTER` has no sprite (skip); shadows are
excluded (they are binary masks). `sample` writes exactly this inventory.

### 1.2 The algorithm — two-pass 8SSEDT

```rust
// qa/tools/sdfgen/src/field.rs  (deterministic, single-threaded, f64)

/// Spread in source pixels; the field normalizes [-SPREAD, +SPREAD] -> [0,1].
pub const SPREAD: f64 = 8.0;

/// Large finite non-site cost. Must be finite: with `f64::INFINITY` the
/// parabola-intersection step computes `INF - INF = NaN` for two consecutive
/// non-sites and corrupts the lower envelope. Any real squared distance is
/// `<= (W-1)^2 + (H-1)^2`, far below 1e20, so the sentinel never wins a
/// genuine minimum.
pub const SITE: f64 = 1e20;

/// One-pixel (4-neighbour) squared-Euclidean distance transform, lower-envelope
/// form of Felzenszwalb-Huttenlocher (2012). `src[i] == 0.0` marks a site,
/// `src[i] == SITE` marks a non-site; `dst[i]` receives the squared distance to
/// the nearest site.
pub fn edt_1d(src: &[f64], dst: &mut [f64]) {
    let n = src.len();
    let mut v = vec![0_usize; n];
    let mut z = vec![0.0_f64; n + 1];
    let mut k = 0;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;

    for q in 1..n {
        let fq = src[q] + (q * q) as f64;
        let mut s = (fq - (src[v[k]] + (v[k] * v[k]) as f64))
            / (2.0 * (q - v[k]) as f64);
        while s <= z[k] {
            k -= 1;
            s = (fq - (src[v[k]] + (v[k] * v[k]) as f64))
                / (2.0 * (q - v[k]) as f64);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }

    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let d = q as f64 - v[k] as f64;
        dst[q] = d * d + src[v[k]];
    }
}

/// Signed distance of a binary coverage mask: `> 0` inside, `< 0` outside,
/// `0` at the contour midpoint. Returns the **quantized** R8 field.
pub fn sdf_field(coverage: &[bool], w: u32, h: u32) -> Vec<u8> {
    let n = (w * h) as usize;
    let inf = SITE;   // finite sentinel, see `edt_1d`

    // Site cost arrays: g_in[i] == 0 on covered pixels, g_out[i] == 0 outside.
    let mut g_in = vec![inf; n];
    let mut g_out = vec![inf; n];
    for (i, &c) in coverage.iter().enumerate() {
        if c { g_in[i] = 0.0; } else { g_out[i] = 0.0; }
    }

    // Pass 1: rows. Pass 2: columns (transposed). Squared EDT is separable.
    let mut r_in = vec![inf; n];
    let mut r_out = vec![inf; n];
    let mut c_in = vec![inf; n];
    let mut c_out = vec![inf; n];
    for y in 0..h as usize {
        edt_1d(&g_in[y * w as usize..][..w as usize], &mut r_in[y * w as usize..][..w as usize]);
        edt_1d(&g_out[y * w as usize..][..w as usize], &mut r_out[y * w as usize..][..w as usize]);
    }
    for x in 0..w as usize {
        let (mut col_in, mut col_out) = (vec![inf; h as usize], vec![inf; h as usize]);
        for y in 0..h as usize {
            col_in[y] = r_in[y * w as usize + x];
            col_out[y] = r_out[y * w as usize + x];
        }
        let (mut d_in, mut d_out) = (vec![0.0; h as usize], vec![0.0; h as usize]);
        edt_1d(&col_in, &mut d_in);
        edt_1d(&col_out, &mut d_out);
        for y in 0..h as usize {
            c_in[y * w as usize + x] = d_in[y];
            c_out[y * w as usize + x] = d_out[y];
        }
    }

    // Signed: inside positive (distance to the nearest outside), outside negative.
    let mut field = vec![0_u8; n];
    for i in 0..n {
        let sd = c_out[i].sqrt() - c_in[i].sqrt();
        let v = ((sd + SPREAD) / (2.0 * SPREAD)) * 255.0;
        field[i] = (v.round_ties_even() as i64).clamp(0, 255) as u8;
    }
    field
}
```

Notes for the Developer:

- `edt_1d` takes `&[f64]` slices; the two-pass structure above is shown row/column
  oriented. The second pass is a transpose + `edt_1d` per column — the standard FH
  decomposition is exact for 2D Euclidean distance.
- `round_ties_even` is Rust's `f64::round_ties_even()`; pin it so the quantization
  is deterministic even when a distance lands exactly on a `.5` boundary.
- With a lone covered pixel in a 3×3 empty mask: centre `sd = +1` → `q = 143`;
  the four 4-neighbours `sd = -1` → `q = 112`; the four corners `sd = -√2` →
  `q = 105`. These exact numbers are a ready golden vector for the unit test.

### 1.3 Transport — R8 UNORM KTX2 + Zstandard

The generator writes a KTX2 whose level is a Zstandard frame over the raw R8
texels (`W·H` bytes). Reuse `ktx::texture2::Texture2` with
`ktx::VkFormat::R8_UNORM` and `deflate_zstd(19)` exactly like `remaster-encode`'s
`encode_rgba_zstd` (which uses `VkFormat::R8G8B8A8_UNORM`). If the pinned
`ktx-rs = 4.4.4` does not expose `R8_UNORM`, hand-roll the container — the header
is 80 bytes and the reader already ignores the DFD:

| Offset | Field | Value |
|---|---:|---|
| 0..12 | identifier | `AB 4B 54 58 20 32 30 BB 0D 0A 1A 0A` |
| 12 | `vkFormat` | `9` (`VK_FORMAT_R8_UNORM`) |
| 16 | `typeSize` | `1` |
| 20 / 24 | `pixelWidth` / `pixelHeight` | `W`, `H` |
| 28..39 | depth/layers | `0` |
| 36 | `faceCount` | `1` |
| 40 | `levelCount` | `1` |
| 44 | `supercompressionScheme` | `2` (`KTX_SS_ZSTD`) |
| 48..79 | dfd/kvd/sgd offsets+lengths | `0` (no DFD) |
| 80..104 | level index | `byteOffset`, `byteLength`, `uncompressedByteLength = W·H` |
| 104.. | level data | zstd frame of the R8 texels |

Zstd level `19`, single-threaded — the same constant `remaster-encode` records
(`ZSTD_LEVEL = 19`). The reader inflates with `ruzstd::FrameDecoder` (already a
`max_assets` dependency).

### 1.4 CLI

```
sdfgen sample    [--root DIR] [--out DIR]
sdfgen generate  [--sources DIR] [--out DIR] [--verify]
sdfgen freeze    [--root DIR]
sdfgen check     [--root DIR]
sdfgen reproduce [--root DIR] [--out DIR]
```

- `sample` — `ResArchive::open(<root>/origins/max-original/MAX.RES)`, decode every
  class-A sprite resource, write the per-frame coverage mask as an 8-bit grayscale
  PNG `sdf_sprite_<RES>_<FRAME:03>_x1.png` into `--out` (default
  `game-assets/hd/sdf-sources/`), and write `game-assets/hd/meta/sdf-recipe.json`
  (spread, resolution, algorithm, `zstd_level`, `sdfgen` version + dependency
  versions). Needs the licensed `MAX.RES` — a **local/dev step**, not CI.
- `generate` — for each coverage PNG: `sdf_field` → R8 UNORM KTX2 → write
  `sdf_sprite_<RES>_<FRAME:03>_x1.ktx2` into `--out` (default `game-assets/hd/sdf/`),
  plus `sdf-manifest.json` (tag → `{path, width, height, sha256, spread}`). With
  `--verify`, generate every file twice in-process and fail on a byte difference.
- `freeze` — write `game-assets/hd/meta/sdf-sources.sha256` (SHA-256 of every
  coverage PNG), accepting hand edits to the source masks without re-running the
  generator (mirrors `art-bank freeze`).
- `check` — verify the freeze list (no missing/changed/unfrozen source), re-derive
  every field, compare its SHA-256 against `sdf-manifest.json`, and print a
  markdown report (one line per gate); **exit non-zero on a hard-gate failure**.
  Runs without `MAX.RES` — the coverage PNGs are committed.
- `reproduce` — re-derive the whole field bank into a scratch directory and compare
  every file's SHA-256 (insurance against encoder/dependency drift, mirrors
  `art-bank`'s `reproduce ×4`).

`sample` and `generate` print markdown reports (the project convention, as in
`remaster-encode`).

### 1.5 Determinism contract and CI integration

- `Cargo.lock` committed; `thread_count = 1`; `f64` arithmetic; `round_ties_even`;
  pinned `ktx-rs`/`image`/`ruzstd`/`sha2` versions recorded in `sdf-recipe.json`.
- `ci.sh` — add a **stage 5/5** (no `MAX.RES` needed, the coverage PNGs are
  committed):

```bash
# SDF field bank: deterministic re-derive + freeze verification.
step "5/5 SDF field bank: sdfgen check + reproduce"
docker run --rm \
    -v "$ROOT:/src" \
    -v "$ROOT/build/cargo-home:/cargo-home" \
    -e "CARGO_HOME=/cargo-home" \
    -w /src/qa/tools/sdfgen \
    "$RUST_IMAGE" bash -c \
    'cargo run -q --release -- check && cargo run -q --release -- reproduce'
```

- `cicd/scripts/nightly.sh` step 3/4 — add `(cd "$ROOT/qa/tools/sdfgen" && cargo
  test --release)` next to `art-bank`/`remaster-encode`.

---

## 2. G2 — runtime shader (`sdf_sprite.vert` / `sdf_sprite.frag`)

Shaders live in `game-client/crates/max_render/shaders/`, compiled to SPIR-V 1.0
with `glslangValidator` per `shaders/README.md` (the build embeds `.spv`, never
compiles GLSL). Resource layout follows the existing SDL3 GPU convention:
**set 0 = vertex stage, set 2 = fragment samplers, set 3 = fragment uniform block**.

### 2.1 Vertex shader

```glsl
#version 450
// SDF sprite vertex shader (docs/graphics/sdf-pipeline-design.md G2).
// A unit quad (a_corner in [0,1]^2) from a small vertex buffer; the CPU computes
// the destination rect and the field UV rect. SDL3 GPU flips the viewport, so
// `y = +1` is the top of the target (same convention as fxaa.vert).

layout(set = 0, binding = 0) uniform SpriteRect {
    vec4 frame;   // xy = frame size in pixels, zw = (0,0)
    vec4 pos;     // destination rect in frame pixels: x0,y0,x1,y1
    vec4 uv;      // field UV rect: u0,v0,u1,v1 (texel-centred by the caller)
} u_rect;

layout(location = 0) in vec2 a_corner;   // 0..1 unit quad corner
layout(location = 0) out vec2 v_uv;

void main() {
    vec2 p = mix(u_rect.pos.xy, u_rect.pos.zw, a_corner);
    vec2 ndc = (p / u_rect.frame.xy) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, 1.0 - ndc.y, 0.0, 1.0);   // viewport flip
    v_uv = mix(u_rect.uv.xy, u_rect.uv.zw, a_corner);
}
```

### 2.2 Fragment shader

```glsl
#version 450
// SDF sprite fragment shader (docs/graphics/sdf-pipeline-design.md G2).
// Reads a monochrome R8_UNORM signed-distance field (0.5 = contour), applies a
// hard threshold (integer zoom) or smoothstep+fwidth (fractional zoom), and
// blends with the colour: a solid silhouette uniform, or a recolored RGBA8
// colour texture (team/brightness/palette cycles arrive pre-recolored on the CPU).

layout(set = 2, binding = 0) uniform sampler2D u_sdf;    // R8_UNORM distance, 0.5 = contour
layout(set = 2, binding = 1) uniform sampler2D u_color;  // RGBA8 recolored sprite (mode 1)

layout(set = 3, binding = 0) uniform SdfSpriteParams {
    vec4 silhouette;   // rgb = solid team colour; a = global alpha multiplier
    vec4 mode;         // x: colour source (0 silhouette, 1 colour texture)
                       // y: edge mode (0 hard, 1 smooth)
                       // z: edge threshold (0.5)
                       // w: spread in source pixels (8.0)
    vec4 width;        // x: max smoothing width in normalized units (0 = derive)
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

const float COLOR_SILHOUETTE = 0.0;
const float COLOR_TEXTURE    = 1.0;
const float EDGE_HARD        = 0.0;
const float EDGE_SMOOTH      = 1.0;

float coverage() {
    float sd = texture(u_sdf, v_uv).r;   // 0.5 = contour, inside > 0.5

    if (u_params.mode.y == EDGE_HARD) {
        // Integer zoom: byte-exact with the binary coverage (linear sampling at
        // a texel centre returns the texel value verbatim).
        return step(u_params.mode.z, sd);
    }

    // Fractional zoom: clamp the AA band to one source texel.
    float w = max(fwidth(sd), 1.0 / 255.0);                 // >= one field step
    float cap = u_params.width.x > 0.0
        ? u_params.width.x
        : 1.0 / (2.0 * u_params.mode.w);                    // 1/16 at spread 8
    w = min(w, cap);
    return clamp((sd - u_params.mode.z + 0.5 * w) / w, 0.0, 1.0);
}

void main() {
    float alpha = coverage();

    if (u_params.mode.x == COLOR_TEXTURE) {
        o_color = vec4(texture(u_color, v_uv).rgb, alpha);
    } else {
        o_color = vec4(u_params.silhouette.rgb, alpha * u_params.silhouette.a);
    }
}
```

### 2.3 Sampler contract

- `u_sdf` — **linear** sampler, `ClampToEdge`. v1 ships one field per frame
  (flat by tag, no runtime bin-packing — `sdf-asset-spec.md` §4 reserves the
  texture-array alternative for later). Clamp-to-edge outside the frame returns
  `0`, which is the correct "far-outside" value of the normalized field.
- `u_color` — the existing point sampler for the hard recolored sprite; linear for
  a fractional-sampled colour texture (same choice as SMAA's point/linear pair in
  `gpu_present.rs`).
- At **integer zoom** the CPU builds `u_rect.uv` so `v_uv` lands on **texel
  centres** (`uv = (x + 0.5) / W`), and the hard threshold reproduces the binary
  silhouette byte-for-byte (`sdf-integration-impact.md` §5). This is the
  "PixelPerfect / HD-golden" invariant applied to the SDF path itself.

### 2.4 MSDF forward-compat (reserved for a future 3-channel field)

The pipeline is monochrome now, but the shader's single `.r` read is the one place
a 3-channel field would change. The reserved path: an `msdf` mode reads
`vec3 d = texture(u_sdf, v_uv).rgb; float sd = median(d);` (the classic MSDF
`median()`), with the same hard/smooth threshold afterwards. The generator's
`format: r8_unorm` in `sdf-recipe.json` is the hook for a future `format: rgb8_snorm`.
No code for this in v1; the uniform block's `mode.w`/`width` fields are already
shape-agnostic.

---

## 3. G3 — integration points

### 3.1 `max_assets::remaster` — tag + R8 decode + resolve

```rust
// max_assets/src/remaster.rs  (additions)

/// VK_FORMAT_R8_UNORM — the vkFormat of the SDF field container.
const VK_FORMAT_R8_UNORM: u32 = 9;

/// Manifest tag of a class-A SDF field. The field is authored at 1:1, so the
/// scale suffix is fixed to `x1` for v1 (decision D5); the `<S>` slot in the tag
/// grammar stays reserved for a future per-scale field.
pub fn sdf_sprite_tag(resource: &str, frame: u16) -> String {
    format!("sdf_sprite_{resource}_{frame:03}_x1")
}

/// A decoded single-channel signed-distance field: R8 UNORM, `0.5` = contour,
/// row-major, one byte per texel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdfField {
    width: u32,
    height: u32,
    distance: Vec<u8>,
}

impl SdfField {
    pub fn from_distance(width: u32, height: u32, distance: Vec<u8>) -> Option<Self>;
    pub fn width(&self) -> u32;
    pub fn height(&self) -> u32;
    pub fn distance(&self) -> &[u8];              // row-major, W*H bytes
    pub fn sample(&self, x: u32, y: u32) -> Option<u8>;   // normalized via /255 at the GPU
}

/// Decodes an R8 UNORM + Zstd KTX2 level; `Ok(None)` for a non-R8 container so it
/// composes with the existing [`decode_ktx2`] dispatch (mirror of
/// [`decode_rgba8_ktx2`], but `VK_FORMAT_R8_UNORM` and a `W*H` byte payload).
fn decode_r8_ktx2(bytes: &[u8], entry: &RemasterEntry)
    -> Result<Option<SdfField>, RemasterError>;
```

`RemasterCache` gains one method, symmetric to `resolve`:

```rust
impl RemasterCache {
    /// Resolves `tag` to a decoded R8 field, or `None` — the caller then falls
    /// back to the original/HD index path. Never panics.
    pub fn resolve_field(&self, tag: &str) -> Option<SdfField>;
}
```

No manifest schema change is needed: the SDF tag is an ordinary manifest key, the
`.ktx2` file name carries the tag, and `decode_r8_ktx2` branches on the container's
`vkFormat` exactly as `decode_rgba8_ktx2` already does. `sdfgen generate` stages the
field `.ktx2` + their manifest entries into the same remaster root
(`target/remaster/` by default, `--out` configurable) so one root, one manifest and
one loader serve all layers.

### 3.2 `max_render::hd_sprites` — the SDF frame, loaded once

Extend `HdSpriteBank` with a third per-frame vector (bind to the existing
`atlas/hd_sprites` pipeline, decision D5):

```rust
// max_render/src/hd_sprites/ (additions to bank.rs + a new field.rs child module)

/// An SDF frame: the R8 field (1:1 = source resolution) + the source hot spot.
/// The hot spot is the ORIGINAL hot spot verbatim — the field is authored at 1:1,
/// unlike the HD index map which scales the hot spot by ×S.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdSdfFrame {
    field: SdfField,
    hotx: i16,
    hoty: i16,
}

impl HdSdfFrame {
    pub fn new(field: SdfField, hotx: i16, hoty: i16) -> Self;
    pub fn field(&self) -> &SdfField;
    pub fn hot_spot(&self) -> (i16, i16);
    pub fn width(&self) -> u32;
    pub fn height(&self) -> u32;
}

// In HdSpriteBank:
pub struct HdSpriteBank {
    // ... existing fields ...
    /// `source.len()` entries: `Some` — the SDF field for that frame index.
    sdfs: Vec<Option<HdSdfFrame>>,
}

impl HdSpriteBank {
    // In `load`, inside the existing per-frame loop, after the shadow:
    let sdf_tag = sdf_sprite_tag(resource, frame_index);
    let sdf = cache.resolve_field(&sdf_tag)
        .map(|field| {
            let hot = frame.map(|f| (f.hotx, f.hoty)).unwrap_or((0, 0));
            HdSdfFrame::new(field, hot.0, hot.1)
        });
    sdfs.push(sdf);

    pub fn sdf_frame(&self, index: usize) -> Option<&HdSdfFrame>;
    pub fn sdf_frame_count(&self) -> usize;
}
```

**Decode-once guarantee:** the field has **no recolor dependency**, so it is decoded
exactly once per frame inside `load` and held by the bank (no per-team/per-cycle
variant). This is the CPU-side half of "load once".

### 3.3 `max_render::gpu_present` — the VRAM cache (upload once)

`GpuPresenter` already owns the `Device` and already creates `TextureFormat::R8Unorm`
textures (the SMAA `SearchTex`). Add a bounded upload cache keyed by `(sprite, frame)`
so the field is uploaded to VRAM once per frame and reused across every draw of that
frame (all teams, brightness levels, cycle frames share one field):

```rust
// max_render/src/gpu_present.rs  (addition; a new child module `sdf` re-exported)

/// Key of an uploaded SDF field: (sprite bank id, frame index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SdfTextureKey { pub sprite: u16, pub frame: u16 }

/// Bounded cache of uploaded R8 field textures (load-once in VRAM).
pub struct SdfTextureCache {
    entries: HashMap<SdfTextureKey, FrameTexture>,
    order: VecDeque<SdfTextureKey>,
    limit: usize,
}

impl SdfTextureCache {
    pub const DEFAULT_LIMIT: usize = 256;   // fields are 1 B/texel — small
    pub fn new() -> Self;
    pub fn with_limit(limit: usize) -> Self;

    /// Uploads `field` once and returns the cached `Texture` (R8_UNORM, nearest
    /// for the hard mode / linear for the smooth mode — one linear sampler per
    /// the G2 contract). Evicts the oldest entry past `limit`.
    pub fn ensure(&mut self, device: &Device, key: SdfTextureKey, field: &SdfField)
        -> Result<&Texture<'static>, GpuPresentError>;

    pub fn resident_bytes(&self) -> usize;   // W*H per resident field (VRAM accounting)
}
```

The future raw-GPU sprite pass resolves `bank.sdf_frame(i)`; `None` → it falls back
to the existing `HdSpriteRenderer` / `SpriteRenderer` path (per-asset fallback,
decision D7 of the remaster). `Some(frame)` → `sdf_cache.ensure(device, key,
frame.field())` + the G2 pipeline with either the recolored colour texture or the
silhouette uniform. `HdStats` gains an `sdf_bytes` field (sum of `SdfField::distance()`
lengths of resident banks) counted toward the VRAM quota gate, so the R0 quota
(105/420 MiB) stays the single check.

### 3.4 `max_app::hd::HdPresenter` — wiring

- `HdSpriteBank::load` already runs inside `HdPresenter::load`'s per-sprite loop, so
  the SDF frames are loaded with zero extra loop structure.
- `HdStats` and `sprite_cache()` are extended with `sdf_bytes` /
  `sdf_frame_count`, reported in `HdPresenter::stats()`.
- No change to the shipped `render_frame_hd` path: `S = 1` and the integer `×S` path
  never call `sdf_frame` (guardrail D1/`sdf-integration-impact.md` §1).

---

## 4. G4 — tests

Tests by type per `docs/development/test-organization.md` (unit in `#[cfg(test)]`,
integration in `tests/`, golden in `qa/`, CI via `cargo nextest`).

### 4.1 Unit — `qa/tools/sdfgen/src/field.rs` (`#[cfg(test)]`)

- `the_contour_is_at_0_5_and_inside_is_above_outside_is_below`: a lone covered
  pixel in a 3×3 mask → centre `q = 143` (`> 0.5` inside), the four 4-neighbours
  `q = 112` (`< 0.5` outside), corners `q = 105`; the hard threshold `step(0.5, ·)`
  over the field reproduces the exact binary mask.
- `the_field_is_zero_distance_at_the_contour_midpoint`: bilinear sample of the
  normalized field at the pixel edge between a covered and an uncovered texel ≈
  `0.5` (the AA band straddles the contour).
- `sdf_is_translation_and_rotation_consistent`: the field of a mask shifted by an
  integer offset is the shifted field (determinism of the EDT, not of the raster).
- `quantization_is_deterministic`: two runs of `sdf_field` over the same mask are
  byte-identical, and a re-generate (`--verify`) matches.

### 4.2 Golden — `qa/tools/sdfgen/tests/reproduce.rs` (integration)

- A fixed golden set of class-A frames (`TANK`, `COMMTWR`, `CONSTRCT`, a connector
  frame, `BOMBER`) re-derived byte-for-byte; the SHA-256 matches the frozen manifest.
- **Scale-invariance golden:** the SDF rendered at ×1/×2/×3/×4 (hard threshold at
  texel centres) must reproduce the same binary silhouette the ordinary coverage
  draw produces at each scale — the "SDF vs the ordinary draw" A/B is byte-identical at
  integer zoom, and only the fractional path is allowed to differ (smoothly, within
  the one-source-texel band).

### 4.3 Perf — `examples/` (a future `hd_sdf_bench`, measured, not guessed)

- `100+ units` on screen (the heaviest class-A set) with the SDF silhouette/colour
  path: FPS **not worse** than the existing HD sprite path at the same `S`. The
  measurement uses `examples/hd_frame_bench`'s methodology (`cargo run -p max_app
  --no-default-features --release --example hd_frame_bench -- --scale 2`), and the
  result is recorded in `docs/development/profiling.md` (HR-5.3: a performance
  change requires a measurement).

---

## 5. G5 — what goes into `docs/graphics/sdf-pipeline.md`

The runtime-facing companion doc (written by the Technical Writer/Developer after
this design lands) records **only** the settled contract, no design discussion:

1. **What the field is** — monochrome R8 UNORM, `0.5` = contour, inside `> 0.5`,
   spread 8 px, 1:1 resolution, one tag per frame (`sdf_sprite_<RES>_<FRAME:03>_x1`).
2. **Tag + transport** — the `sdf_sprite_tag` grammar, the R8 UNORM + Zstd KTX2
   layout (the §1.3 table), lossless-only, per-asset fallback.
3. **Shader contract** — `sdf_sprite.vert/frag`, the `SdfSpriteParams` uniform
   layout, the hard/smooth modes, the silhouette/colour-source modes, the MSDF
   forward-compat hook.
4. **Integration** — `HdSdfFrame`/`HdSdfBank` fields, `RemasterCache::resolve_field`,
   `SdfTextureCache` upload-once, VRAM accounting in `HdStats`.
5. **Gates** — the `sdfgen check`/`reproduce`/`--verify` determinism gates, the
   golden invariant, the perf gate.
6. **Non-goals** — no MSDF, no outlines/glow, no runtime booleans/hole masks, no
   class-B/C SDF, no `×2/×4` field duplication.

---

## 6. File list the Developer creates

| File | What |
|---|---|
| `qa/tools/sdfgen/Cargo.toml` + `Cargo.lock` | the generator crate (pinned) |
| `qa/tools/sdfgen/src/main.rs`, `field.rs`, `sample.rs`, `manifest.rs`, `check.rs`, `freeze.rs` | CLI + algorithm + gates |
| `qa/tools/sdfgen/tests/reproduce.rs` | golden determinism |
| `game-client/crates/max_assets/src/remaster.rs` (edit) | `sdf_sprite_tag`, `SdfField`, `decode_r8_ktx2`, `resolve_field` |
| `game-client/crates/max_render/src/hd_sprites/field.rs` + `bank.rs` (edit) | `HdSdfFrame`, the `sdfs` vector |
| `game-client/crates/max_render/src/gpu_present/sdf.rs` (new child module) | `SdfTextureCache`, `SdfTextureKey` |
| `game-client/crates/max_render/shaders/sdf_sprite.vert` / `.frag` + `.spv` | G2 shaders |
| `game-client/crates/max_app/src/hd.rs` (edit) | `HdStats.sdf_bytes`, stats reporting |
| `cicd/ci.sh` (edit) + `cicd/scripts/nightly.sh` (edit) | SDF CI stage |

---

## 7. Commit

One commit, one task, Conventional Commits, EN imperative (HR-4.4/HR-5.4):

```
feat(graphics): add SDF generator, field loader and sprite shader design
```

(If the Developer lands it in stages: `feat(sdf): add sdfgen build-time generator`,
then `feat(sdf): decode R8 SDF fields in remaster loader`, then `feat(sdf): add SDF
sprite shader and VRAM cache` — each a single task.)

---

## 8. Open items for the owner (do not decide silently)

1. **`x1`-only emission (D5)** — confirm the field is not triplicated at
   `x1/x2/x4`; this deviates from a literal reading of `sdf-asset-spec.md` §3's
   "`<S>` kept for a uniform namespace" but honors its "authored at 1:1" and avoids
   3× duplicate bytes.
2. **Field bank location** — committed `game-assets/hd/sdf/` vs. generated
   `target/remaster/`. This design commits the deterministic (small) field bank and
   stages it into the remaster root for runtime resolution; the Release Engineer
   should confirm the distribution layout.
3. **The raw-GPU fractional path** remains a post-R7 phase (`remaster-hd.md` fork 2);
   this design only supplies its asset/loader/cache/shader seam.
