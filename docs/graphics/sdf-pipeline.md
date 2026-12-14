# SDF pipeline — runtime contract, golden frames and bench

Version 0.1 (Developer, implementation of G3–G5) · 2026-12-14. The runtime-facing
companion of [`sdf-pipeline-design.md`](sdf-pipeline-design.md): **only the settled
contract** — how the field is generated, loaded, cached, checked and extended.
The design and the four source documents (`sdf-asset-spec.md`,
`sdf-sprite-classification.md`, `sdf-tooling-analysis.md`,
`sdf-integration-impact.md`) remain the rationale.

## 1. What the field is

A class-A sprite signature is a **monochrome signed-distance field**:

| Property | Value |
|---|---|
| Channels / format | one channel, `R8 UNORM`, one byte per texel |
| Signed distance | `inside > 0`, `outside < 0`, contour at `0.5` (`128/255` is the nearest byte) |
| Resolution | **1:1 source frame** (one field texel per source pixel) |
| Spread | 8 source pixels (`sd ∈ [-8, +8]` normalized to `[0, 1]`) |
| Scope | the 1354 class-A hull/turret/firing/connector frames (81 `UnitType`s; `MASTER` has no body resource, so 80 resources); shadows and class-B/C assets are excluded |
| Tag | `sdf_sprite_<RES>_<FRAME:03>_x1` (one field per frame, at `x1`; the `<S>` slot is reserved for a future per-scale field) |

The field carries **coverage only**. The palette index, the team/brightness/cycle
recolor and the shadow masks stay exactly where they were
(`docs/graphics/sdf-integration-impact.md` §2). The field is **additive**: a
missing, foreign or undecodable field is a per-asset fallback, never an error.

**Guardrail.** `RenderScale::PixelPerfect` (`S = 1`) never constructs a sprite
bank and never reads the field. The shipped integer `×S` HD draw path
(`HdSpriteRenderer`) does not sample the field either; the current integration
supplies the asset, loader, bank, VRAM cache and shader seam for the future
raw-GPU fractional pass and the silhouette mode. The PixelPerfect frame and the
`HD frame == nearest ×S upscale of the 1:1 frame` invariant are unchanged.

## 2. Tag and transport

- Manifest key: `sdf_sprite_<RES>_<FRAME:03>_x1`; the tag is the `.ktx2` file
  stem and an ordinary `remaster-manifest.json` entry. The manifest schema does
  not change.
- Container: an **R8 UNORM KTX2** (`vkFormat = 9`) with a Zstandard-supercompressed
  level (lossless; `KTX_SS_ZSTD`, level 19). It is the one-channel form of the
  RGBA8 index-map transport; the reader inflates the level directly, without
  the Basis transcoder. An RGBA8 or Basis container is not an SDF field.
- Committed storage: `game-assets/hd/sdf/` holds the fields and
  `sdf-manifest.json`; the frozen coverage masks are
  `game-assets/hd/sdf-sources/*.png`; the freeze list and recipe are in
  `game-assets/hd/meta/`.
- **Runtime staging (one root, one manifest).**
  `sdfgen stage` copies the committed fields into the runtime remaster root
  (`target/remaster/` by default, or the portable `<game root>/remaster/`) and
  merges their entries into that root's single `remaster-manifest.json`,
  replacing the previous `sdf_sprite_*` entries and preserving every other
  asset and the encoder block.

```sh
cd qa/tools/sdfgen
cargo run --release -- stage
# target/remaster/sdf_sprite_TANK_000_x1.ktx2 + remaster-manifest.json entry
```

- Loader: `max_assets::remaster::RemasterCache::resolve_field(tag) -> Option<SdfField>`
  resolves the tag through the same root and manifest as the RGBA8 assets;
  `max_assets::remaster::sdf_sprite_tag(resource, frame)` is the tag function.
  Tests cover the direct R8 level decode, a raw KTX2, a foreign container and the
  missing-file fallback.

## 3. Shader contract

Sources and compiled SPIR-V: `game-client/crates/max_render/shaders/sdf_sprite.vert`
and `sdf_sprite.frag` (`shaders/README.md` has the regeneration commands). The
layout follows the rest of the GPU presentation: set 0 vertex uniform, set 2
fragment samplers (`u_sdf` at binding 0, `u_color` at binding 1), set 3 fragment
uniform `SdfSpriteParams`.

`SdfSpriteParams` (four `vec4`s):

| Field | Meaning |
|---|---|
| `silhouette` | rgb = solid color for the silhouette mode; a = global alpha |
| `mode.x` | color source: `0` = silhouette uniform, `1` = recolored color texture |
| `mode.y` | edge mode: `0` = hard, `1` = smooth |
| `mode.z` | edge threshold (`0.5`) |
| `mode.w` | spread in source pixels (`8.0`) |
| `width.x` | maximum smoothing width in normalized units (`0` = derive `1 / (2·spread)`) |

- **Hard mode (integer zoom).** `step(0.5, sd)` at the texel centres: the linear
  sampler returns the texel verbatim at a centre, so the result is the exact
  binary coverage silhouette.
- **Smooth mode (fractional zoom).** `width = max(fwidth(sd), 1/255)`, capped at
  one source texel (`1/16` normalized at spread 8); the coverage is
  `clamp((sd - 0.5 + 0.5·width) / width, 0, 1)`. The band never rounds off a
  1-px feature and is never wider than one source texel.
- **Sampler.** `u_sdf` is the presenter's linear `ClampToEdge` sampler; `u_color`
  is the existing color texture (point for the integer path, linear for the
  fractional path). At `zoom = 64·S` the CPU passes a UV rect that lands on
  texel centres for the hard mode.
- **Contour and spread constants** of the CPU reference:
  `SDF_CONTOUR = 0.5`, `SDF_SPREAD = 8.0`, `SDF_MIN_WIDTH = 1/255`,
  `SDF_MAX_WIDTH = 1/16`, and `sdf_sample`/`sdf_hard_coverage`/
  `sdf_smooth_coverage`/`sdf_coverage` in `max_render::hd_sprites`. The reference
  is what the golden and bench harnesses use; the shipped HD path does not call
  it.
- **MSDF forward-compatibility.** The shader reads a single `.r`; a future
  3-channel field changes only that read to `median(texture(u_sdf, uv).rgb)`.
  Nothing else in the uniform block is field-shape-specific.

## 4. Integration

### 4.1 `max_assets`

- `sdf_sprite_tag(resource, frame)` — the `_x1` tag.
- `SdfField` — validated R8 field (`width`, `height`, row-major `distance`,
  `sample(x, y)`); `from_distance` returns `None` on an empty/mismatched buffer.
- `RemasterCache::resolve_field` — direct R8 KTX2 decode, `None` on any miss.

### 4.2 `max_render::hd_sprites`

- `HdSdfFrame` — the field plus the **original** hot spot verbatim (the field is
  1:1, unlike the ×S index map whose hot spot is scaled); `width`, `height`,
  `hot_spot`, `field`.
- `HdSpriteBank::load` resolves `sdf_sprite_tag(resource, frame)` for every
  frame next to the HD index frame and shadow. The field is decoded **once**
  (it has no recolor dependency) and held in `sdfs`; `sdf_frame(index)` and
  `sdf_frame_count()` expose it, `sdf_bytes()` reports its resident size, and
  `is_hd()` is true for a bank that carries any HD layer. A frame without a
  field stays on the original/HD path (`sdf_frame = None`) — the per-asset
  fallback. `with_sdf_frames` lets callers inject fields for tests.
- Passing the tag to `HdSpriteBank::load` is the whole switch: the bank only
  exists in HD mode (`HdPresenter::load` returns early for `PixelPerfect`).

### 4.3 `GpuPresenter` and `SdfTextureCache`

`gpu_present/sdf.rs` (compiled only with the `sdl` feature) adds the VRAM seam:

- `SdfTextureKey { sprite, frame }`.
- `SdfTextureCache`: bounded (default 256 entries), FIFO eviction, `ensure`
  uploads an **R8 UNORM** texture once per key and returns the cached `Texture`;
  `resident_bytes()` accounts one byte per texel.
- `GpuPresenter` owns the cache (`sdf_cache()`, `sdf_bytes()`,
  `ensure_sdf_texture`); `sdf_sprite.frag` binds the returned texture to
  binding 0. Without the `sdl` feature the cache does not exist and the pure
  loader/bank still build.

### 4.4 VRAM and statistics

`HdStats` gains `sdf_frames` and `sdf_bytes`; `total_bytes()` includes the SDF
bytes, so the R0 quota gate (`105 MiB` at `S = 2`, `420 MiB` at `S = 4`) stays the
single check. The fields are additive: they are counted toward the quota and
reported separately, not as a substituted sprite count. `HdPresenter::stats()`
fills both.

## 5. Golden frames

The committed set is `qa/golden/sdf/`: **50 PNG frames** (five tags × five zooms
× two draws): `TANK_000`, `COMMTWR_000`, `CONSTRCT_000`, `CNCT_4W_000`, `BOMBER_000` at
`×1/×2/×3/×4` and fractional `×2.5`, once through the ordinary binary-coverage
draw and once through the SDF path. The frame is a flat foreground over a flat
background: this is a coverage A/B, not a color asset.

The gate (`tests/sdf_golden.rs` and `sdfgen golden`):

- at **integer zoom**, the SDF hard threshold and the ordinary coverage draw are
  **pixel-identical** — 20/20 pairs; the pixel style and the golden invariant
  hold (the hard threshold reproduces the exact mask at every scale);
- at **fractional ×2.5**, the smooth mode has partial-coverage pixels (2628 in
  the committed set) and differs from the nearest draw only in the one-source-texel
  edge band — the staircase is anti-aliased, the interior is unchanged. A fully
  covered frame (the solid connector rectangle) has no contour and no partial
  band; the gate skips the "partial" assertion for it;
- every committed PNG matches a fresh render, and an unexpected frame is an
  error. Regenerate deliberately with `cargo run --release -- golden --update`
  and record the reason in `qa/plans/golden-triage.md`.

## 6. Performance

`examples/hd_sdf_bench.rs` (release, headless) times 108 unit sprites drawn at
the same scale through the SDF silhouette reference and through the existing HD
index-map silhouette path; the two outputs are asserted pixel-identical first.
Methodology is `hd_frame_bench`'s: warm-up, median/mean of 30 frames, the 60 Hz
budget, release build.

```sh
(cd qa/tools/sdfgen && cargo run --release -- stage)
cd game-client
cargo run -p max_app --no-default-features --release --example hd_sdf_bench -- \
    --scale 2 --units 108 --frames 30
cargo run -p max_app --no-default-features --release --example hd_sdf_bench -- \
    --scale 4 --units 108 --frames 30
```

Measurement 2026-12-14, Intel Core i9-9900K (16 logical CPUs), Windows 10 x64,
release build:

| Scale | Units | Ordinary median | SDF median | Ratio (SDF / ordinary) | FPS ordinary / SDF |
|---|---:|---:|---:|---:|---:|
| `S = 2` | 108 | 7.39 ms | 4.95 ms | 0.670 | 135.3 / 201.9 |
| `S = 4` | 108 | 28.73 ms | 19.32 ms | 0.672 | 34.8 / 51.8 |

The SDF silhouette is not slower than the ordinary HD silhouette (the field is
one byte per source texel versus the ×S RGBA8 recolored texture, hence the lower
bandwidth). The numbers are the CPU reference of the seam, not a GPU pass
measurement: the raw-GPU fractional sprite pass remains a post-R7 phase. The
full table is kept in `docs/development/profiling.md`.

## 7. How to generate, render and add sprites

### Generate / change a field

1. Local/dev, with the licensed `origins/max-original/MAX.RES`:
   `cd qa/tools/sdfgen && cargo run --release -- sample` decodes the class-A
   masks to `game-assets/hd/sdf-sources/` and writes `meta/sdf-recipe.json`.
2. Hand edits to a mask are accepted after `cargo run --release -- freeze`.
3. `cargo run --release -- generate --verify` re-derives the R8 KTX2 bank and
   `sdf-manifest.json`, re-encoding every field in-process.
4. `check` (freeze + derive + transport + inventory) and `reproduce` (fresh bank
   vs committed, byte for byte) are the determinism gates; `golden` checks the
   coverage A/B.
5. `stage` copies the bank into the runtime root and merges the tags into the
   runtime manifest; the client then resolves them through
   `RemasterCache::resolve_field`.

### Render (current runtime)

- HD mode (`S = 2` or `S = 4`): `HdPresenter::load` loads the field with the
  bank; `HdSpriteBank::sdf_frame(i)` returns it, `GpuPresenter::ensure_sdf_texture`
  uploads it once. The integer draw path does not sample the field yet; the
  shader seam and the cache are ready for the raw-GPU pass.
- PixelPerfect (`S = 1`): nothing is loaded; the frame stays byte-for-byte the
  original.
- Per-asset fallback: any frame whose tag does not resolve keeps the original/HD
  index path; `HdStats.sdf_bytes` counts only the resident fields.

### Add a sprite

A new class-A frame is supported without editing the loader:

1. Add the frame to the resource inventory (`sample` uses the client's own
   `SC_UNITS`/`D_*` frame ranges; a hand-authored mask goes straight into
   `game-assets/hd/sdf-sources/sdf_sprite_<RES>_<FRAME:03>_x1.png`, `255` =
   covered, `0` = transparent).
2. `freeze` → `generate --verify` → `golden --update` (the new tag joins the
   fixed set if it is a golden tag, otherwise only the bank grows) → `stage`.
3. No runtime code change: the bank asks for `sdf_sprite_tag(resource, frame)`
   for every loaded frame. A frame without a field falls back per asset, so a
   partial bank is a valid state.
4. Keep the source PNG, the field, the recipe and the freeze list in the same
   change; the field is frozen and SHA-256-checked.

## 8. Gates and non-goals

Gates: `sdfgen check` (freeze/derive/transport/inventory), `sdfgen reproduce`
(byte-identical fresh bank), `sdfgen golden` (50 frames, 20/20 integer pairs
identical, smooth band present and committed), `cargo test --release` in
`qa/tools/sdfgen` (field/encode/stage/golden/reproduce), the game-client
`max_assets`/`max_render`/`max_app` unit and integration tests, and
`hd_sdf_bench` (SDF silhouette not slower). CI stage 5/5 runs check, reproduce
and golden; the nightly lane runs the tool's tests.

Non-goals (v1): MSDF/RGB fields; outlines or glow; 32 px spreads; runtime SDF
boolean operations/hole masks (destruction stays a sprite swap); class-B/C SDF;
`×2`/`×4` field duplication; any SDF sampling in PixelPerfect or the shipped
integer `×S` draw path.
